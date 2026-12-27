//! cassetto-core: Oberfläche, Bibliothek und Wiedergabe des Cassetto. Läuft auf dem
//! Gerät als `cassetto.service` (siehe `service.rs`).
//!
//! Threads: UI (Slint), Player (`cassetto_player`, schreibt den Hörstand),
//! Cover-Dekoder, Audio (Mixer), Eingabe-Beobachter (Display-Schlaf),
//! WLAN und Bluetooth (`cassetto_system`, Einstellungen am Gerät, Phase 4).

mod audio;
mod bench;
mod config;
mod covers;
mod demo;
mod dimmer;
mod grid;
mod light;
mod lightlab;
mod lru;
mod menu;
mod night;
mod power;
mod service;
mod settings;
mod strip;
mod view;
mod wakelight;

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use slint::{
    Color, ComponentHandle, Image, Model, ModelRc, SharedString, Timer, TimerMode, VecModel,
};

use cassetto_library::{Library, ResumeKind, settings as lib_settings};
use cassetto_player::player::{
    self as player_mod, Command, Event, Phase, PlayerSettings, Snapshot,
};
use cassetto_player::source::fake::FakeSource;
use cassetto_player::source::soloist::{SoloistConfig, SoloistSource};
use cassetto_player::{Clock, MusicSource, Player, PlayerHandle, SourceProblem, SystemClock};

use covers::{CoverKey, CoverKind, CoverLoader, LoadResult};
use grid::{EPISODE_GRID, SCREEN_WIDTH, SLOTS};
use view::LibraryView;

slint::include_modules!();

/// Dekodierte Cover, die im Speicher bleiben: Ladefenster (≤ 32) plus
/// Weiterhören und Player plus etwas Rückweg. RGBA: ≈ 38 × 236² × 4 B ≈ 8,5 MB
/// plus wenige 480er.
const COVER_CACHE: usize = 40;
const DECODE_WORKERS: usize = 2;
/// Takt des Player-Threads (Quelle abfragen, Position, Auto-Pause)
const PLAYER_TICK: Duration = Duration::from_millis(250);
/// Beenden: so lange höchstens auf den Player-Thread warten (Hörstand
/// speichern, Quelle anhalten, Soloist-Verbindung schließen ≤ 1 s). Mit dem
/// Signal-Takt (0,2 s) bleibt das unter `TimeoutStopSec=5`.
const PLAYER_STOP_WAIT: Duration = Duration::from_secs(3);

/// Figur fürs Vorwärmen nach dem Start (siehe `App::warm_up`).
const WARM_UP_FIGURE: usize = 0;

const PAGE_HOME: i32 = 0;
const PAGE_FIGURE: i32 = 1;
const PAGE_PLAYER: i32 = 2;
/// Startseite: bis zu so vielen Figuren eine Reihe großer Kacheln
/// (`covers::figure_px`), darüber zwei Reihen à 262 px
const HOME_LARGE_MAX: usize = 6;
/// Bild der Figur im Kopf der Folgen-Ebene (figure.slint, 72 px, Radius 22)
/// und im Player über dem Titel (player.slint, 56 px, Radius 16)
const HEADER_THUMB: (u32, f32) = (72, 22.0);
const PLAYER_THUMB: (u32, f32) = (56, 16.0);

thread_local! {
    static APP: OnceCell<Rc<App>> = const { OnceCell::new() };
}

fn with_app(f: impl FnOnce(&App)) {
    APP.with(|a| {
        if let Some(a) = a.get() {
            f(a);
        }
    });
}

fn color(c: u32) -> Color {
    let (r, g, b) = covers::rgb(c);
    Color::from_rgb_u8(r, g, b)
}

fn unix_now() -> i64 {
    cassetto_library::unix_now()
}

/// m:ss bzw. h:mm:ss
fn fmt_time(ms: u64) -> String {
    let s = ms / 1000;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

#[derive(Default)]
struct DecodeStats {
    count: u32,
    total: Duration,
    max: Duration,
    generated: u32,
}

struct State {
    figure: Option<usize>,
    /// Folgen-Indizes, deren Kachel gerade im Model steht (Slot `i % SLOTS`)
    /// und deren Cover geladen werden soll
    window: Range<usize>,
    /// Folge in Player und „läuft gerade“-Pill
    now_playing: Option<i64>,
    /// letzter Zustand aus dem Player-Thread
    snapshot: Option<Snapshot>,
    /// Nummer des letzten `Play`-Befehls: ältere Snapshots zeigen noch die
    /// vorige Folge und werden verworfen
    play_seq: u64,
    /// Kapitelmarken gehören zu dieser Folge/Dauer
    ticks_for: Option<(i64, u64)>,
    cache: lru::Lru<CoverKey, Image>,
    /// Cover der „läuft gerade“-Pill (68 px, `CoverKind::Pill`), außerhalb
    /// des LRU: Blättern durch viele Folgen verdrängt es nicht, ein Neuladen
    /// der Bibliothek dekodiert es nicht neu
    pill: Option<(CoverKey, Image)>,
    in_flight: HashSet<CoverKey>,
    stats: DecodeStats,
}

pub struct App {
    ui: slint::Weak<MainWindow>,
    /// Virtualisiertes Folgen-Model: genau `SLOTS` Zeilen, siehe `grid::SLOTS`.
    /// Leere Slots haben `n == 0`.
    episodes: Rc<VecModel<EpisodeTile>>,
    jump_marks: Rc<VecModel<i32>>,
    ticks: Rc<VecModel<f32>>,
    loader: CoverLoader,
    state: RefCell<State>,
    lib: RefCell<LibraryView>,
    /// Leseverbindung des UI-Threads (Kapitel für den Fortschritt)
    db: Library,
    player: PlayerHandle,
    /// Auto-Pause in ms (Einstellung oder Test-Vorgabe)
    auto_pause_ms: Cell<u64>,
    /// Test-Vorgabe `CASSETTO_AUTO_PAUSE_S`: Einstellungen aus der Eltern-App
    /// ändern die Auto-Pause dann nicht
    auto_pause_fixed: bool,
    /// Hintergründe der Figuren-Kacheln je Farbpaar und Kachelgröße (px).
    /// Beim Neuladen der Bibliothek bleibt nur die aktuelle Größe.
    figure_art: RefCell<HashMap<(u32, u32, u32), Image>>,
    /// Bilder der Figuren je `image_key` und Kachelgröße (einmal dekodiert;
    /// `None` = unlesbar, Kachel mit Verlauf). Beim Neuladen der Bibliothek
    /// bleiben nur Schlüssel, die noch eine Figur nutzt, in der aktuellen
    /// Größe: Ein Wechsel der Anordnung erzeugt einmal neu, ein Neuladen mit
    /// denselben Figuren nichts. Unlesbare (`None`) werden beim nächsten
    /// Neuladen erneut versucht (Datei inzwischen nachgeladen).
    figure_photos: RefCell<HashMap<(String, u32), Option<Image>>>,
    /// Kleine Bilder der Figuren je `image_key` und Größe ([`HEADER_THUMB`],
    /// [`PLAYER_THUMB`]); aufgeräumt wie `figure_photos`
    figure_thumbs: RefCell<HashMap<(String, u32), Option<Image>>>,
    /// `<app>/covers`
    covers_dir: std::path::PathBuf,
    /// Toast „Neu: …“ ausblenden
    toast_timer: Timer,
    /// Kopplungscode nach 2 min ausblenden
    pair_timer: Timer,
    volume: audio::Volume,
    sleep: RefCell<power::SleepTimer>,
    backlight: RefCell<Option<power::Backlight>>,
    /// geteilt mit dem Eingabe-Beobachter
    asleep_flag: Arc<AtomicBool>,
    last_input: Arc<AtomicU64>,
    started: Instant,
    /// Zeitpunkt des Tippens auf eine Figur, bis der erste Frame gezeichnet ist
    open_started: Cell<Option<Instant>>,
    /// Frames, solange das Display schläft (Log beim Aufwachen)
    frames_asleep: Cell<u32>,
    // ---------- Einstellungen am Gerät (Phase 4, settings.rs) ----------
    /// WLAN/Bluetooth-Threads (`None`: `CASSETTO_SYSTEM=off`)
    system: Option<cassetto_system::SystemHandle>,
    /// Eltern-App (Kopplungscode vom Gerät aus)
    web: RefCell<Option<Arc<cassetto_web::Shared>>>,
    menu: RefCell<menu::Menu>,
    hold: RefCell<menu::Hold>,
    hold_timer: Timer,
    /// QR-Code des Hotspots (Text, Bild)
    hs_qr: RefCell<Option<(String, Image)>>,
    /// Toast „WLAN verbunden“ nur einmal je Einrichtung
    last_joined: RefCell<Option<String>>,
    /// zuletzt gesehene Phase der Einrichtung (Hotspot-Seite folgt Übergängen)
    last_setup_phase: Cell<cassetto_system::SetupPhase>,
    // ---------- Lichtlabor (Aussehen des Aufstehlichts, lightlab.rs) ----------
    lab: RefCell<lightlab::Lab>,
    /// Takt des Ablaufs („Zu früh“ → „Aufstehen“)
    lab_timer: Timer,
    /// Zeilen der Bedienung (einmal angelegt, siehe `lightlab::new_rows`)
    lab_rows: Rc<VecModel<LabRow>>,
    // ---------- Beleuchtung gedimmt (Lichtlabor, Aufstehlicht; dimmer.rs) ----------
    dimmer: RefCell<dimmer::Dimmer>,
    /// `<App-Daten>/backlight-restore` (`None`: App-Daten nicht beschreibbar)
    backlight_restore_file: Option<std::path::PathBuf>,
    /// letzter erneuter Versuch, eine gemerkte Stufe zurückzuschreiben (ms)
    restore_retry: Cell<u64>,
    // ---------- Aufstehlicht (wakelight.rs) ----------
    wake: RefCell<wakelight::Wake>,
    wake_timer: Timer,
    /// Ende des Hinweises „Noch schlafen“
    wake_hint_timer: Timer,
    /// Rot beenden: Halten im Licht ([`wakelight::END_HOLD`])
    wake_hold_timer: Timer,
    // ---------- Einschlafhörbuch (night.rs) ----------
    night: RefCell<night::Night>,
    // ---------- Sockellicht (light.rs, strip.rs) ----------
    light: light::Light,
}

impl App {
    fn ui(&self) -> MainWindow {
        self.ui.upgrade().expect("Fenster lebt so lange wie App")
    }

    pub fn figure_count(&self) -> usize {
        self.lib.borrow().figures.len()
    }

    pub fn figure_name(&self, fi: usize) -> (String, usize) {
        let lib = self.lib.borrow();
        lib.figures
            .get(fi)
            .map(|f| (f.ch.name.clone(), f.episodes.len()))
            .unwrap_or_default()
    }

    fn mono_ms(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }

    /// Startseite: Kacheln und Anordnung setzen. Einstellung „Startseite“
    /// (`home_layout`): automatisch bis [`HOME_LARGE_MAX`] Kacheln eine Reihe
    /// großer Kacheln, sonst zwei Reihen à 262 px; oder fest eine bzw. zwei
    /// Reihen. Hintergründe in der Größe der gewählten Anordnung. Im Benchmark werden
    /// die Figuren wiederholt (`bench::HOME_REPEAT`), damit die Startseite
    /// scrollen kann; die Anordnung folgt der Zahl der Kacheln.
    fn set_home_figures(&self) {
        let repeat = if bench::enabled() {
            bench::HOME_REPEAT
        } else {
            1
        };
        let large = {
            let lib = self.lib.borrow();
            match lib.settings.home_layout {
                lib_settings::HomeLayout::Auto => lib.figures.len() * repeat <= HOME_LARGE_MAX,
                lib_settings::HomeLayout::OneRow => true,
                lib_settings::HomeLayout::TwoRows => false,
            }
        };
        let t0 = Instant::now();
        let tiles = self.figure_tiles(covers::figure_px(large));
        log::debug!(
            "Figuren-Kacheln ({}) in {:.1} ms",
            if large { "eine Reihe" } else { "zwei Reihen" },
            t0.elapsed().as_secs_f64() * 1000.0
        );
        let tiles: Vec<FigureTile> = std::iter::repeat_n(tiles, repeat).flatten().collect();
        let ui = self.ui();
        ui.set_home_large(large);
        ui.set_figures(ModelRc::new(VecModel::from(tiles)));
    }

    fn figure_tiles(&self, px: u32) -> Vec<FigureTile> {
        let lib = self.lib.borrow();
        // Bilder, die keine Figur mehr nutzt, und andere Größen aus dem
        // Speicher; unlesbare noch einmal versuchen (das Nachladen in der
        // Eltern-App ersetzt fehlende Dateien und meldet dann eine Änderung)
        self.figure_photos.borrow_mut().retain(|(k, size), img| {
            img.is_some()
                && *size == px
                && lib
                    .figures
                    .iter()
                    .any(|f| f.ch.image_key.as_deref() == Some(k.as_str()))
        });
        self.figure_thumbs.borrow_mut().retain(|(k, _), img| {
            img.is_some()
                && lib
                    .figures
                    .iter()
                    .any(|f| f.ch.image_key.as_deref() == Some(k.as_str()))
        });
        self.figure_art
            .borrow_mut()
            .retain(|&(_, _, size), _| size == px);
        lib.figures
            .iter()
            .map(|f| {
                let photo =
                    f.ch.image_key
                        .as_deref()
                        .and_then(|k| self.figure_photo(k, px));
                FigureTile {
                    name: f.ch.name.as_str().into(),
                    mono: f.ch.monogram.as_str().into(),
                    c1: color(f.ch.color1),
                    c2: color(f.ch.color2),
                    count: f.episodes.len() as i32,
                    has_image: photo.is_some(),
                    art: photo.unwrap_or_else(|| self.figure_art(f.ch.color1, f.ch.color2, px)),
                }
            })
            .collect()
    }

    /// Bild der Figur als Kachel-Hintergrund, einmal je Schlüssel und Größe
    /// dekodiert (262er-PNG ≈ 3 ms auf dem Pi, große Kachel aus der 480er;
    /// ein Neuladen der Bibliothek mit denselben Figuren dekodiert nichts
    /// neu). `None`: unlesbar → Verlauf.
    fn figure_photo(&self, key: &str, px: u32) -> Option<Image> {
        let cache_key = (key.to_owned(), px);
        if let Some(cached) = self.figure_photos.borrow().get(&cache_key) {
            return cached.clone();
        }
        let t0 = Instant::now();
        let img = match covers::load_figure_photo(&self.covers_dir, key, px) {
            Ok(buf) => {
                log::debug!(
                    "Figurenbild {key} in {:.1} ms",
                    t0.elapsed().as_secs_f64() * 1000.0
                );
                Some(Image::from_rgba8_premultiplied(buf))
            }
            Err(e) => {
                log::warn!("Figurenbild {key} unlesbar ({e}), zeige den Verlauf");
                None
            }
        };
        self.figure_photos
            .borrow_mut()
            .insert(cache_key, img.clone());
        img
    }

    /// Kleines Bild der Figur `fi` (Kopf der Folgen-Ebene, Player), einmal je
    /// Schlüssel und Größe dekodiert. `None`: kein oder unlesbares Bild →
    /// Farbfläche mit Kürzel.
    fn figure_thumb(&self, fi: usize, (px, radius): (u32, f32)) -> Option<Image> {
        let key = self.lib.borrow().figures.get(fi)?.ch.image_key.clone()?;
        let cache_key = (key, px);
        if let Some(cached) = self.figure_thumbs.borrow().get(&cache_key) {
            return cached.clone();
        }
        let img = match covers::load_figure_thumb(&self.covers_dir, &cache_key.0, px, radius) {
            Ok(buf) => Some(Image::from_rgba8_premultiplied(buf)),
            Err(e) => {
                log::warn!(
                    "Figurenbild {} unlesbar ({e}), zeige das Kürzel",
                    cache_key.0
                );
                None
            }
        };
        self.figure_thumbs
            .borrow_mut()
            .insert(cache_key, img.clone());
        img
    }

    fn figure_art(&self, c1: u32, c2: u32, px: u32) -> Image {
        self.figure_art
            .borrow_mut()
            .entry((c1, c2, px))
            .or_insert_with(|| {
                Image::from_rgba8_premultiplied(covers::render_figure_art(c1, c2, px))
            })
            .clone()
    }

    fn now_playing_struct(&self, cover: Option<Image>) -> NowPlaying {
        let Some(id) = self.state.borrow().now_playing else {
            return NowPlaying::default();
        };
        let Some((fi, i)) = self.lib.borrow().locate(id) else {
            return NowPlaying::default();
        };
        let pill = self.pill_cover(id);
        let photo = self.figure_thumb(fi, PLAYER_THUMB);
        let lib = self.lib.borrow();
        let f = &lib.figures[fi];
        let e = &f.episodes[i];
        let (hx, hy) = LibraryView::light(i);
        NowPlaying {
            active: true,
            figure_index: fi as i32,
            figure_name: f.ch.name.as_str().into(),
            mono: f.ch.monogram.as_str().into(),
            c1: color(f.ch.color1),
            c2: color(f.ch.color2),
            n: i as i32 + 1,
            num: LibraryView::display_num(e, i).into(),
            title: e.title.as_str().into(),
            hx,
            hy,
            real_cover: !f.sample,
            has_cover: cover.is_some(),
            cover: cover.unwrap_or_default(),
            has_pill_cover: pill.is_some(),
            pill_cover: pill.unwrap_or_default(),
            has_photo: photo.is_some(),
            photo: photo.unwrap_or_default(),
        }
    }

    /// Pill-Cover der Folge `episode`, falls schon dekodiert.
    fn pill_cover(&self, episode: i64) -> Option<Image> {
        let key = self.lib.borrow().cover_key_of(episode, CoverKind::Pill)?;
        match &self.state.borrow().pill {
            Some((k, img)) if *k == key => Some(img.clone()),
            _ => None,
        }
    }

    fn resume_index(&self, fi: usize) -> Option<(usize, ResumeKind)> {
        let lib = self.lib.borrow();
        let r = lib.resume(fi, unix_now())?;
        lib.locate(r.episode_id).map(|(_, i)| (i, r.kind))
    }

    fn header_struct(&self, fi: usize, resume_cover: Option<Image>) -> FigureHeader {
        let photo = self.figure_thumb(fi, HEADER_THUMB);
        let lib = self.lib.borrow();
        let f = &lib.figures[fi];
        let now = unix_now();
        let mut h = FigureHeader {
            name: f.ch.name.as_str().into(),
            mono: f.ch.monogram.as_str().into(),
            c1: color(f.ch.color1),
            c2: color(f.ch.color2),
            count: f.episodes.len() as i32,
            heard: lib.heard_count(fi) as i32,
            real_covers: !f.sample,
            has_photo: photo.is_some(),
            photo: photo.unwrap_or_default(),
            ..Default::default()
        };
        if let Some(r) = lib.resume(fi, now)
            && let Some((_, i)) = lib.locate(r.episode_id)
        {
            let e = &f.episodes[i];
            let (hx, hy) = LibraryView::light(i);
            h.resume_n = i as i32 + 1;
            h.resume_num = LibraryView::display_num(e, i).into();
            h.resume_title = e.title.as_str().into();
            h.resume_progress = match r.kind {
                ResumeKind::Resume => lib.tile_state(e.id, now).1,
                ResumeKind::Next => 0.0,
            };
            h.resume_hx = hx;
            h.resume_hy = hy;
            h.resume_has_cover = resume_cover.is_some();
            h.resume_cover = resume_cover.unwrap_or_default();
        }
        h
    }

    fn cached(&self, key: CoverKey) -> Option<Image> {
        self.state.borrow_mut().cache.get(&key).cloned()
    }

    fn episode_id(&self, fi: usize, i: usize) -> Option<i64> {
        self.lib.borrow().episode(fi, i).map(|e| e.id)
    }

    fn key(&self, fi: usize, i: usize, kind: CoverKind) -> Option<CoverKey> {
        self.lib
            .borrow()
            .cover_key_of(self.episode_id(fi, i)?, kind)
    }

    /// Player-Cover der Folge `episode` aus dem Cache. Sonst das Cover der
    /// Weiterhören-Kachel derselben Folge: gleiche Datei, Größe und Ecken
    /// (covers.rs `CoverKind::display`). So zeigt der Player nach dem Tippen
    /// auf die Kachel sofort das Bild statt kurz den Verlauf.
    fn player_cover(&self, episode: i64) -> Option<Image> {
        let (player, resume) = {
            let lib = self.lib.borrow();
            (
                lib.cover_key_of(episode, CoverKind::Player)?,
                lib.cover_key_of(episode, CoverKind::Resume),
            )
        };
        self.cached(player)
            .or_else(|| resume.and_then(|k| self.cached(k)))
    }

    fn resume_cover(&self, fi: usize) -> Option<Image> {
        let (i, _) = self.resume_index(fi)?;
        self.cached(self.key(fi, i, CoverKind::Resume)?)
    }

    /// Berührung/Klick (Mac; auf dem Gerät zusätzlich der Eingabe-Beobachter).
    fn note_activity(&self) {
        self.last_input.store(self.mono_ms(), Ordering::SeqCst);
    }

    // ---------- Navigation ----------

    pub fn open_figure(&self, fi: usize) {
        self.note_activity();
        let t0 = Instant::now();
        if fi >= self.figure_count() {
            return;
        }
        let ui = self.ui();
        {
            let mut st = self.state.borrow_mut();
            st.figure = Some(fi);
            st.window = 0..0;
        }
        ui.set_header(self.header_struct(fi, self.resume_cover(fi)));
        let (name, count) = self.figure_name(fi);

        // Alle Slots leeren; apply_window füllt nur die Kacheln im Ladefenster.
        self.episodes.set_vec(vec![EpisodeTile::default(); SLOTS]);
        ui.set_episode_count(count as i32);
        self.jump_marks.set_vec(
            grid::jump_marks(count as u32)
                .into_iter()
                .map(|m| m as i32)
                .collect::<Vec<_>>(),
        );
        ui.invoke_reset_episode_scroll();
        ui.set_page(PAGE_FIGURE);
        self.apply_window(0.0);

        log::info!(
            "Figur öffnen: {name} ({count} Folgen) – Model gesetzt nach {:.3} ms",
            t0.elapsed().as_secs_f64() * 1000.0
        );
        self.open_started.set(Some(t0));
    }

    /// Einmal nach dem ersten Frame: Folgen- und Player-Seite unsichtbar
    /// zeichnen (`take_snapshot` rendert in ein Offscreen-Bild), damit Shader,
    /// Glyphen-Atlas, Verlaufs- und Schattenbilder beim ersten echten Öffnen
    /// schon bereitliegen. Sonst kostet das erste "Figur öffnen" nach dem Start
    /// gut 100 ms mehr als jedes weitere. Ohne Cover, ohne Ladeaufträge; der
    /// Bildschirm zeigt dazwischen nichts davon (kein Frame wird ausgegeben).
    /// Bewusst eine andere Figur als im Benchmark, damit der dort gemessene
    /// erste Öffnungsvorgang ehrlich bleibt (eigene Kürzel und Titel).
    fn warm_up(&self) {
        if self.lib.borrow().figures.get(WARM_UP_FIGURE).is_none() {
            return;
        }
        let t0 = Instant::now();
        let ui = self.ui();
        ui.set_header(self.header_struct(WARM_UP_FIGURE, None));
        let count = self.figure_name(WARM_UP_FIGURE).1;
        let window = EPISODE_GRID.load_window(0.0, SCREEN_WIDTH, count);
        let mut tiles = vec![EpisodeTile::default(); SLOTS];
        for i in window {
            tiles[grid::slot_of(i)] = self.episode_tile(WARM_UP_FIGURE, i, None);
        }
        let page = ui.get_page();
        self.episodes.set_vec(tiles);
        ui.set_episode_count(count as i32);
        ui.set_page(PAGE_FIGURE);
        let figure = ui.window().take_snapshot().map(|_| ());
        // Kopf bleibt gesetzt (wird beim Öffnen einer Figur ersetzt); ein
        // leerer Kopf machte das erste echte Öffnen messbar langsamer.
        self.episodes.set_vec(vec![EpisodeTile::default(); SLOTS]);
        ui.set_page(page);
        self.log_warm_up("Folgen-Seite", t0, figure);

        // Player in einem eigenen Schritt, damit die Ereignisschleife (Touch)
        // nicht eine halbe Sekunde am Stück blockiert.
        let app = self.ui.clone();
        Timer::single_shot(Duration::ZERO, move || {
            let Some(ui) = app.upgrade() else { return };
            let t0 = Instant::now();
            // Zwischen beiden Schritten kann schon getippt worden sein
            let page = ui.get_page();
            ui.set_page(PAGE_PLAYER);
            let player = ui.window().take_snapshot().map(|_| ());
            ui.set_page(page);
            with_app(|a| a.log_warm_up("Player-Seite", t0, player));
        });
    }

    fn log_warm_up(&self, what: &str, t0: Instant, result: Result<(), slint::PlatformError>) {
        match result {
            Ok(()) => log::info!(
                "Vorwärmen {what} (unsichtbar gezeichnet): {:.0} ms",
                t0.elapsed().as_secs_f64() * 1000.0
            ),
            Err(e) => log::warn!("Vorwärmen {what} nicht möglich: {e}"),
        }
    }

    /// Folge antippen (Position `n`, 1-basiert, in der offenen Figur).
    pub fn open_episode(&self, n: u32) {
        self.note_activity();
        if self.playback_locked(&format!("Folge {n} öffnen")) {
            return;
        }
        let Some(fi) = self.state.borrow().figure else {
            return;
        };
        let Some(id) = self.episode_id(fi, n.saturating_sub(1) as usize) else {
            return;
        };
        let same = self.state.borrow().now_playing == Some(id);
        let playing = self
            .state
            .borrow()
            .snapshot
            .as_ref()
            .is_some_and(|s| s.episode_id == Some(id) && s.is_playing());
        if !(same && playing) {
            // Sofort sichtbar: Player zeigt „lädt“, der Player-Thread schaltet
            // den alten Ton im selben Moment stumm.
            let seq = self.player.send(Command::Play(id));
            let mut st = self.state.borrow_mut();
            st.play_seq = seq;
            st.now_playing = Some(id);
            if !same {
                st.snapshot = None;
            }
            drop(st);
            let ui = self.ui();
            ui.set_playing(true);
            // Sofort „lädt“; bei derselben Folge bleiben Leiste und Zeiten stehen
            let base = if same {
                ui.get_player()
            } else {
                self.ticks.set_vec(Vec::new());
                self.state.borrow_mut().ticks_for = None;
                PlayerInfo {
                    ap_text: self.ap_text(None).into(),
                    ..Default::default()
                }
            };
            ui.set_player(PlayerInfo {
                phase: 1,
                chapter_text: "Lädt …".into(),
                ..base
            });
        }
        self.show_player();
    }

    pub fn show_player(&self) {
        self.note_activity();
        let ui = self.ui();
        let Some(id) = self.state.borrow().now_playing else {
            return;
        };
        let cover = self.player_cover(id);
        ui.set_now_playing(self.now_playing_struct(cover));
        self.apply_snapshot();
        ui.set_page(PAGE_PLAYER);
        self.update_wanted();
    }

    pub fn figure_back(&self) {
        self.note_activity();
        {
            let mut st = self.state.borrow_mut();
            st.figure = None;
            st.window = 0..0;
        }
        // Kacheln samt Bildern freigeben (Bilder bleiben im LRU)
        self.episodes.set_vec(vec![EpisodeTile::default(); SLOTS]);
        self.ui().set_page(PAGE_HOME);
        self.update_wanted();
    }

    pub fn player_back(&self) {
        self.note_activity();
        // Wie im Prototyp: zurück zur Figur der laufenden Folge
        let np = self.state.borrow().now_playing;
        let loc = np.and_then(|id| self.lib.borrow().locate(id));
        if let Some((fi, _)) = loc {
            self.open_figure(fi);
        } else {
            self.ui().set_page(PAGE_HOME);
        }
    }

    // ---------- Wiedergabe ----------

    /// Text der Mond-Pill im Player; leer bei „Unbegrenzt“ (Pill ausgeblendet).
    fn ap_text(&self, s: Option<&Snapshot>) -> String {
        match s {
            Some(s) if s.phase == Phase::GoodNight => "Gute Nacht".into(),
            _ if self.auto_pause_ms.get() == 0 => String::new(),
            Some(s) => format!(
                "Pause in {} Min",
                s.auto_pause_left_ms.div_ceil(60_000).max(1)
            ),
            None => match self.state.borrow().snapshot.clone() {
                Some(s) => self.ap_text(Some(&s)),
                None => format!(
                    "Pause in {} Min",
                    self.auto_pause_ms.get().div_ceil(60_000).max(1)
                ),
            },
        }
    }

    fn player_info(&self, s: &Snapshot) -> PlayerInfo {
        let chapters = s.chapter_starts.len();
        let phase = match s.phase {
            Phase::Idle => 0,
            Phase::Loading => 1,
            Phase::Playing => 2,
            Phase::Paused => 3,
            Phase::Ended => 4,
            Phase::GoodNight => 5,
            Phase::Unavailable => 6,
        };
        let chapter_text = match (&s.phase, &s.problem) {
            (Phase::Unavailable, Some(p)) if problem_text(p).is_some() => {
                problem_text(p).unwrap_or_default().to_string()
            }
            (Phase::Unavailable, _) => "Gerade nicht abspielbar".to_string(),
            (Phase::Loading, _) => "Lädt …".to_string(),
            (Phase::Ended, _) => "Zu Ende gehört".to_string(),
            _ if chapters > 1 => format!("Kapitel {} von {chapters}", s.track_index + 1),
            _ => String::new(),
        };
        PlayerInfo {
            phase,
            chapter_text: chapter_text.into(),
            progress: if s.duration_ms > 0 {
                s.position_ms as f32 / s.duration_ms as f32
            } else {
                0.0
            },
            pos_text: fmt_time(s.position_ms).into(),
            rest_text: format!("-{}", fmt_time(s.duration_ms.saturating_sub(s.position_ms))).into(),
            ap_text: self.ap_text(Some(s)).into(),
            good_night: s.phase == Phase::GoodNight,
        }
    }

    /// Letzten Zustand des Players in die Oberfläche übernehmen.
    fn apply_snapshot(&self) {
        let Some(s) = self.state.borrow().snapshot.clone() else {
            return;
        };
        if s.episode_id != self.state.borrow().now_playing {
            return;
        }
        let ui = self.ui();
        ui.set_player(self.player_info(&s));
        let key = s.episode_id.map(|id| (id, s.duration_ms));
        if self.state.borrow().ticks_for != key {
            let total = s.duration_ms.max(1) as f32;
            self.ticks.set_vec(
                s.chapter_starts
                    .iter()
                    .skip(1)
                    .map(|t| *t as f32 / total)
                    .collect::<Vec<_>>(),
            );
            self.state.borrow_mut().ticks_for = key;
        }
    }

    fn on_player_event(&self, e: Event) {
        match e {
            Event::Snapshot(s) => {
                self.night_note_seq(s.seq);
                if s.seq < self.state.borrow().play_seq {
                    // vor dem letzten Antippen entstanden (alte Folge)
                    return;
                }
                self.night_on_snapshot(s.sleep);
                let ui = self.ui();
                let changed_episode =
                    s.episode_id.is_some() && s.episode_id != self.state.borrow().now_playing;
                let playing = s.is_playing();
                {
                    let mut st = self.state.borrow_mut();
                    if changed_episode {
                        // z. B. Folge in der Spotify-App gewechselt
                        st.now_playing = s.episode_id;
                    }
                    st.snapshot = Some(s);
                }
                if ui.get_playing() != playing {
                    ui.set_playing(playing);
                }
                if changed_episode {
                    let id = self.state.borrow().now_playing;
                    let cover = id.and_then(|episode| self.player_cover(episode));
                    ui.set_now_playing(self.now_playing_struct(cover));
                    self.update_wanted();
                }
                // Im Schlaf nichts zeichnen; beim Aufwachen kommt der Stand
                if !self.sleep.borrow().asleep() {
                    self.apply_snapshot();
                }
            }
            Event::Progress(p) => {
                self.lib.borrow_mut().update_progress(p, &self.db);
                self.refresh_progress(p.episode_id);
            }
        }
    }

    /// Kachel und Kopf der offenen Figur nach einer Hörstand-Änderung.
    fn refresh_progress(&self, episode_id: i64) {
        let Some((fi, i)) = self.lib.borrow().locate(episode_id) else {
            return;
        };
        let (figure, window) = {
            let st = self.state.borrow();
            (st.figure, st.window.clone())
        };
        if figure != Some(fi) {
            return;
        }
        if window.contains(&i) {
            let slot = grid::slot_of(i);
            if let Some(old) = self.episodes.row_data(slot)
                && old.n == i as i32 + 1
            {
                let tile = self.episode_tile(fi, i, old.has_cover.then_some(old.cover.clone()));
                if tile != old {
                    self.episodes.set_row_data(slot, tile);
                }
            }
        }
        let ui = self.ui();
        let h = self.header_struct(fi, self.resume_cover(fi));
        if h != ui.get_header() {
            ui.set_header(h);
            self.update_wanted();
        }
    }

    fn on_volume_changed(&self, level: i32) {
        self.note_activity();
        let level = level.clamp(0, 2) as u8;
        if self.volume.state().level == level {
            return;
        }
        self.volume.set_level(level);
        self.player.send(Command::SaveSetting(
            lib_settings::KEY_VOLUME_LEVEL.into(),
            level.to_string(),
        ));
    }

    // ---------- Eltern-App ----------

    fn on_web_event(&self, e: cassetto_web::WebEvent) {
        use cassetto_web::WebEvent;
        match e {
            WebEvent::LibraryChanged { toast } => self.reload_library(toast),
            WebEvent::PairingCode(Some(code)) => self.show_pair_code(&code),
            WebEvent::PairingCode(None) => self.hide_pair_code(),
            WebEvent::SettingsChanged(s) => self.apply_settings(s),
            WebEvent::WakeChanged(p) => self.wake_changed_from_web(p),
            WebEvent::WakePreview => self.wake_preview(),
            // nach `WakeChanged` mit dem Start (gleiche Warteschlange): Der
            // Morgen gilt hier schon als gestartet. Ton sofort, auch bei
            // offenen Einstellungen; das Rot folgt nach dem Schließen.
            WebEvent::SleepStart { episode, stop } => {
                if !self.sleep_start(episode, stop) {
                    log::warn!(
                        "AUFSTEHLICHT Einschlafhörbuch aus der Eltern-App nicht gestartet (Folge {episode})"
                    );
                }
            }
            WebEvent::SleepStop => self.sleep_stop_now(true, "Eltern-App"),
            WebEvent::UpdateRequested => self.light_update_requested(),
            WebEvent::PowerOff => self.show_toast("Fährt herunter …"),
        }
        self.light_update();
    }

    /// Cache- und Ladeeinträge verwerfen, die nicht mehr zur Bibliothek passen
    /// (Folge gelöscht, oder dieselbe ID gehört jetzt zu einer anderen Folge
    /// mit anderem Cover).
    fn drop_stale_covers(&self) {
        let lib = self.lib.borrow();
        let mut st = self.state.borrow_mut();
        let before = st.cache.len();
        st.cache.retain(|k| lib.cover_key_valid(k));
        st.in_flight.retain(|k| lib.cover_key_valid(k));
        if st
            .pill
            .as_ref()
            .is_some_and(|(k, _)| !lib.cover_key_valid(k))
        {
            st.pill = None;
        }
        let dropped = before - st.cache.len();
        if dropped > 0 {
            log::debug!("{dropped} Cover aus dem Speicher verworfen (Bibliothek geändert)");
        }
    }

    /// Bibliothek neu aus SQLite lesen (nach einer Änderung in der
    /// Eltern-App): Figuren-Raster, offene Figur, „läuft gerade“-Pill.
    fn reload_library(&self, toast: Option<String>) {
        let t0 = Instant::now();
        let ui = self.ui();
        let before: HashSet<i64> = self.lib.borrow().figures.iter().map(|f| f.ch.id).collect();
        let (open_id, open_eps) = {
            let lib = self.lib.borrow();
            let f = self
                .state
                .borrow()
                .figure
                .and_then(|fi| lib.figures.get(fi));
            (
                f.map(|f| f.ch.id),
                f.map(|f| f.episodes.iter().map(|e| e.id).collect::<Vec<_>>()),
            )
        };
        let view = match LibraryView::load(&self.db) {
            Ok(v) => v,
            Err(e) => {
                log::error!("Bibliothek nicht neu lesbar: {e}");
                return;
            }
        };
        // Anordnung der Startseite gilt, wie am Gerät gewählt: Der Wiedergabe-
        // Thread speichert sie nebenläufig, die Datenbank kann noch den
        // alten Wert haben
        let mut view = view;
        view.settings.home_layout = self.lib.borrow().settings.home_layout;
        // ebenso das Aussehen des Aufstehlichts (Lichtlabor) und seine Zeiten
        // (Änderungen der Eltern-App kommen als `WakeChanged`)
        view.settings.wake_look = self.lib.borrow().settings.wake_look;
        view.settings.wake = self.lib.borrow().settings.wake;
        // Wahl der Seite „Gute Nacht“: aus der Datenbank (Eltern-App), außer
        // die eigene Speicherung steht noch aus
        self.night_take_settings(&mut view.settings);
        *self.lib.borrow_mut() = view;
        self.drop_stale_covers();
        self.set_home_figures();
        let added = self
            .lib
            .borrow()
            .figures
            .iter()
            .any(|f| !before.contains(&f.ch.id));

        // Offene Figur: gleiche Folgen → nur Kopf und Kacheln auffrischen,
        // sonst neu öffnen; ausgeblendet/gelöscht → zurück zur Startseite.
        let page = ui.get_page();
        let now_fi =
            open_id.and_then(|id| self.lib.borrow().figures.iter().position(|f| f.ch.id == id));
        match now_fi {
            Some(fi) => {
                let same = open_eps.as_deref()
                    == Some(
                        &self.lib.borrow().figures[fi]
                            .episodes
                            .iter()
                            .map(|e| e.id)
                            .collect::<Vec<_>>()[..],
                    );
                self.state.borrow_mut().figure = Some(fi);
                if same {
                    ui.set_header(self.header_struct(fi, self.resume_cover(fi)));
                } else if page == PAGE_FIGURE {
                    self.open_figure(fi);
                } else {
                    // Player offen: beim Zurückgehen wird die Figur neu geöffnet
                    self.state.borrow_mut().window = 0..0;
                }
            }
            None if open_id.is_some() => {
                if page == PAGE_FIGURE {
                    self.figure_back();
                } else {
                    let mut st = self.state.borrow_mut();
                    st.figure = None;
                    st.window = 0..0;
                }
            }
            None => {}
        }
        // „läuft gerade“: Folge ausgeblendet oder gelöscht → Pill weg,
        // Wiedergabe anhalten
        self.night_list_changed();
        let np = self.state.borrow().now_playing;
        // Einschlafhörbuch der Figur „Einschlafen“ steht nie in der Ansicht
        if let Some(id) = np
            && self.lib.borrow().locate(id).is_none()
            && !self.db.is_sleep_item(id).unwrap_or(false)
        {
            log::info!("Folge {id} nicht mehr in der Bibliothek, Wiedergabe gestoppt");
            self.player.send(Command::Stop);
            self.state.borrow_mut().now_playing = None;
            if page == PAGE_PLAYER {
                ui.set_page(PAGE_HOME);
            }
        }
        let np = self.state.borrow().now_playing;
        let cover = np.and_then(|episode| self.player_cover(episode));
        ui.set_now_playing(self.now_playing_struct(cover));
        self.update_wanted();
        log::info!(
            "Bibliothek neu geladen (Eltern-App): {} Figuren in {:.1} ms",
            self.figure_count(),
            t0.elapsed().as_secs_f64() * 1000.0
        );
        // Neue Figur: wie im Prototyp ans Ende der Startseite scrollen
        if added && ui.get_page() == PAGE_HOME && !self.sleep.borrow().asleep() {
            ui.invoke_bench_scroll_home(1.0, 600);
        }
        if let Some(t) = toast {
            self.show_toast(&t);
        }
    }

    /// Nur Tests (`CASSETTO_SNAPSHOT_DIR`): Bildschirm nach `delay` als PNG.
    fn snapshot_later(&self, name: &'static str, delay: Duration) {
        if std::env::var_os("CASSETTO_SNAPSHOT_DIR").is_none() {
            return;
        }
        Timer::single_shot(delay, move || with_app(|a| demo::snapshot(a, name)));
    }

    pub(crate) fn show_toast(&self, text: &str) {
        if self.sleep.borrow().asleep() {
            return;
        }
        let ui = self.ui();
        // erst leeren, damit eine neue Meldung wieder hereinfällt
        ui.set_toast_text(SharedString::new());
        let weak = self.ui.clone();
        let text = SharedString::from(text);
        Timer::single_shot(Duration::from_millis(30), move || {
            if let Some(ui) = weak.upgrade() {
                ui.set_toast_text(text);
            }
        });
        self.snapshot_later("device-toast", Duration::from_millis(1300));
        let weak = self.ui.clone();
        self.toast_timer.start(
            TimerMode::SingleShot,
            Duration::from_millis(3200),
            move || {
                if let Some(ui) = weak.upgrade() {
                    ui.set_toast_text(SharedString::new());
                }
            },
        );
    }

    fn show_pair_code(&self, code: &str) {
        log::info!("Kopplungscode angezeigt");
        // aus dem Display-Schlaf holen und wach halten
        if self.sleep.borrow().asleep() {
            self.wake();
        }
        self.note_activity();
        let digits: Vec<SharedString> = code.chars().map(|c| c.to_string().into()).collect();
        self.ui()
            .set_pair_digits(ModelRc::new(VecModel::from(digits)));
        self.snapshot_later("device-pair-code", Duration::from_millis(800));
        let weak = self.ui.clone();
        self.pair_timer.start(
            TimerMode::SingleShot,
            cassetto_web::pairing::CODE_TTL,
            move || {
                if let Some(ui) = weak.upgrade() {
                    ui.set_pair_digits(ModelRc::default());
                }
            },
        );
    }

    fn hide_pair_code(&self) {
        self.pair_timer.stop();
        let ui = self.ui();
        if ui.get_pair_digits().row_count() > 0 {
            ui.set_pair_digits(ModelRc::default());
        }
    }

    fn apply_settings(&self, mut s: lib_settings::Settings) {
        // nur am Gerät einstellbar; der hier mitgelesene Wert kann älter sein
        // als die gerade gewählte, noch nicht gespeicherte Anordnung bzw. das
        // gerade im Lichtlabor eingestellte Aussehen
        s.home_layout = self.lib.borrow().settings.home_layout;
        s.wake_look = self.lib.borrow().settings.wake_look;
        // Aufstehlicht: Felder der Eltern-App kommen einzeln (`WakeChanged`),
        // damit ein älterer Stand aus der Datenbank keine Änderung am Gerät
        // überschreibt
        s.wake = self.lib.borrow().settings.wake;
        // Wahl der Seite „Gute Nacht“ (Eltern-App: `PUT /api/settings`, oder
        // geleert, weil der Eintrag gelöscht wurde)
        self.night_take_settings(&mut s);
        log::info!(
            "Einstellungen aus der Eltern-App: Auto-Pause {} min, Weiterhören {} h, Stufen {:?}",
            s.auto_pause_minutes,
            s.resume_hours,
            s.volume_levels.map(|l| l.speaker)
        );
        if !self.auto_pause_fixed {
            // 0 = „Unbegrenzt“ (PlayerSettings::auto_pause_ms 0)
            self.auto_pause_ms.set(s.auto_pause_minutes as u64 * 60_000);
        }
        self.volume.set_levels(s.volume_levels);
        self.player.send(Command::Settings(PlayerSettings {
            auto_pause_ms: self.auto_pause_ms.get(),
            resume_hours: s.resume_hours,
            save_every_ms: 10_000,
        }));
        self.lib.borrow_mut().settings = s;
        self.night_list_changed();
        let ui = self.ui();
        if ui.get_player().phase == 0 {
            let mut p = ui.get_player();
            p.ap_text = self.ap_text(None).into();
            ui.set_player(p);
        }
    }

    // ---------- Display-Schlaf ----------

    fn sleep_tick(&self) {
        let now = self.mono_ms();
        // Lichtlabor offen: nicht einschlafen (man schaut vom Bett aus zu)
        if self.lab_is_open() {
            self.note_activity();
        }
        self.backlight_retry_restore(now);
        let input = self.last_input.load(Ordering::SeqCst);
        // Ausleihe endet vor allem Weiteren: `fall_asleep` und `settings_tick`
        // (Schließen → `wake_tick`) lesen `sleep` erneut
        let fell = {
            let mut sleep = self.sleep.borrow_mut();
            if !sleep.asleep() && input > 0 {
                sleep.activity(input);
            }
            sleep.tick(now)
        };
        if fell {
            self.fall_asleep();
        }
        self.settings_tick();
        self.light_update();
    }

    /// Play/Pause-Knopf im Player. Der Knopf hat `playing` schon umgeschaltet
    /// (player.slint), entschieden wird deshalb am echten Zustand des
    /// Players: Läuft nichts, ist es ein Start – im Rot gesperrt, Knopf
    /// zurück auf „Play“. Pause geht immer.
    fn play_pause(&self) {
        self.note_activity();
        let playing = self
            .state
            .borrow()
            .snapshot
            .as_ref()
            .is_some_and(|s| s.is_playing());
        if playing {
            // Pause statt Umschalten: Hat der Player gerade selbst angehalten
            // (Auto-Pause, Folgenende) und der UI-Thread weiß es noch nicht,
            // startete PlayPause sonst die Wiedergabe – auch im Rot
            self.player.send(Command::Pause);
            return;
        }
        if self.playback_locked("Play") {
            self.ui().set_playing(false);
            return;
        }
        self.player.send(Command::PlayPause);
    }

    fn fall_asleep(&self) {
        // im Fenster des Aufstehlichts: Licht statt Schwarz
        if self.wake_on_fall_asleep() {
            return;
        }
        let ui = self.ui();
        ui.set_wake_guard(true);
        ui.set_asleep(true);
        self.asleep_flag.store(true, Ordering::SeqCst);
        self.player.send(Command::Quiet(true));
        self.frames_asleep.set(0);
        let mut bl = self.backlight.borrow_mut();
        match bl.as_mut() {
            Some(b) => match b.set_on(false) {
                Ok(()) => log::info!("Display schläft: Beleuchtung aus ({})", b.describe()),
                Err(e) => log::warn!("Display schläft, Beleuchtung nicht abschaltbar: {e}"),
            },
            None => log::info!("Display schläft (ohne Beleuchtungs-Steuerung)"),
        }
    }

    /// Berührung bei dunklem Display (Slint-Fläche oder Eingabe-Beobachter).
    /// Diese Berührung löst nichts aus.
    pub fn wake(&self) {
        // Aufstehlicht sichtbar: Rot bleibt, sonst in die Oberfläche
        if self.wake_on_wake() {
            return;
        }
        let now = self.mono_ms();
        self.last_input.store(now, Ordering::SeqCst);
        if !self.sleep.borrow_mut().activity(now) {
            return;
        }
        self.asleep_flag.store(false, Ordering::SeqCst);
        if let Some(b) = self.backlight.borrow_mut().as_mut() {
            match b.set_on(true) {
                Ok(()) => log::info!("Display wach: Beleuchtung an ({})", b.describe()),
                Err(e) => log::warn!("Beleuchtung nicht einschaltbar: {e}"),
            }
        }
        log::info!(
            "Display wach nach Berührung; im Schlaf {} Frames gezeichnet",
            self.frames_asleep.get()
        );
        let ui = self.ui();
        ui.set_asleep(false);
        self.player.send(Command::Quiet(false));
        self.apply_snapshot();
        // Sicherheitsnetz: falls das Loslassen nie ankommt
        let weak = self.ui.clone();
        Timer::single_shot(Duration::from_secs(3), move || {
            if let Some(ui) = weak.upgrade()
                && !ui.get_asleep()
            {
                ui.set_wake_guard(false);
            }
        });
    }

    // ---------- Fensterweises Laden ----------

    /// Jede Änderung der Scrollposition: Fenster sofort nachführen, damit die
    /// Kacheln im Sichtbereich existieren (auch beim schnellen Sprung). Das
    /// kostet nur etwas, wenn eine Spaltengrenze überschritten wird.
    fn on_scrolled(&self, x: f32) {
        self.note_activity();
        self.apply_window(x);
    }

    fn episode_tile(&self, fi: usize, i: usize, cover: Option<Image>) -> EpisodeTile {
        let lib = self.lib.borrow();
        let Some(e) = lib.episode(fi, i) else {
            return EpisodeTile::default();
        };
        let (heard, progress) = lib.tile_state(e.id, unix_now());
        let (hx, hy) = LibraryView::light(i);
        EpisodeTile {
            n: i as i32 + 1,
            num: LibraryView::display_num(e, i).into(),
            title: SharedString::from(e.title.as_str()),
            heard,
            progress,
            hx,
            hy,
            has_cover: cover.is_some(),
            cover: cover.unwrap_or_default(),
        }
    }

    fn set_row_cover(&self, i: usize, img: Image) {
        let slot = grid::slot_of(i);
        if let Some(mut t) = self.episodes.row_data(slot)
            && t.n == i as i32 + 1
        {
            t.cover = img;
            t.has_cover = true;
            self.episodes.set_row_data(slot, t);
        }
    }

    fn apply_window(&self, scroll_x: f32) {
        let Some(fi) = self.state.borrow().figure else {
            return;
        };
        let count = self.figure_name(fi).1;
        let new = EPISODE_GRID.load_window(scroll_x, SCREEN_WIDTH, count);
        let old = std::mem::replace(&mut self.state.borrow_mut().window, new.clone());
        if old == new {
            return;
        }

        // Slots der Kacheln, die ins Fenster kommen, neu belegen (Bild aus dem
        // LRU, falls vorhanden); Slots, die frei werden, leeren. Bilder
        // verlassener Kacheln bleiben im LRU.
        for (slot, index) in grid::slot_changes(old, new.clone()) {
            let tile = match index {
                Some(i) => {
                    let cover = self
                        .key(fi, i, CoverKind::Episode)
                        .and_then(|k| self.cached(k));
                    self.episode_tile(fi, i, cover)
                }
                None => EpisodeTile::default(),
            };
            self.episodes.set_row_data(slot, tile);
        }
        self.update_wanted();
        log::debug!("Ladefenster {new:?} bei x = {scroll_x:.0}");
    }

    /// Gebrauchte Cover = Ladefenster + Weiterhören-Kachel + Player. Fehlende werden angefordert.
    fn update_wanted(&self) {
        let mut jobs = Vec::new();
        let (figure, window, np) = {
            let st = self.state.borrow();
            (st.figure, st.window.clone(), st.now_playing)
        };
        {
            let lib = self.lib.borrow();
            if let Some(fi) = figure {
                jobs.extend(window.filter_map(|i| lib.cover_job(fi, i, CoverKind::Episode)));
                if let Some(r) = lib.resume(fi, unix_now())
                    && let Some((rf, ri)) = lib.locate(r.episode_id)
                    && let Some(j) = lib.cover_job(rf, ri, CoverKind::Resume)
                {
                    jobs.push(j);
                }
            }
            if let Some(id) = np
                && let Some((pf, pi)) = lib.locate(id)
            {
                // Player und Pill, unabhängig davon, ob der Player offen ist
                jobs.extend(lib.cover_job(pf, pi, CoverKind::Player));
                jobs.extend(lib.cover_job(pf, pi, CoverKind::Pill));
            }
        }
        // Seite „Gute Nacht“ offen: Cover der Einschlafhörbücher
        jobs.extend(self.night_cover_jobs());
        let wanted: HashSet<CoverKey> = jobs.iter().map(|j| j.key).collect();
        let mut st = self.state.borrow_mut();
        let pill_held = st.pill.as_ref().map(|(k, _)| *k);
        let mut missing: Vec<covers::CoverJob> = jobs
            .into_iter()
            .filter(|j| {
                !st.cache.contains(&j.key)
                    && !st.in_flight.contains(&j.key)
                    && pill_held != Some(j.key)
            })
            .collect();
        // Player, Pill und Weiterhören zuerst, dann sichtbare Kacheln von links
        missing.sort_by_key(|j| (j.key.kind == CoverKind::Episode, j.key.episode));
        self.loader.set_wanted(wanted);
        for j in missing {
            st.in_flight.insert(j.key);
            self.loader.request(j);
        }
    }

    fn on_loaded(&self, result: LoadResult) {
        let d = match result {
            LoadResult::Loaded(d) => d,
            LoadResult::Dropped(key) => {
                self.state.borrow_mut().in_flight.remove(&key);
                self.log_batch_if_done();
                return;
            }
        };
        let key = d.key;
        // Während des Dekodierens hat sich die Bibliothek geändert (z. B. Figur
        // gelöscht und neu importiert, gleiche Folgen-ID): Bild verwerfen.
        // Cover der Seite „Gute Nacht“ prüft deren Liste.
        let night = self.night_wants_cover(&key);
        if !night && !self.lib.borrow().cover_key_valid(&key) {
            self.state.borrow_mut().in_flight.remove(&key);
            self.log_batch_if_done();
            return;
        }
        bench::record_decode(key.kind.size(), d.decode);
        let img = Image::from_rgba8_premultiplied(d.pixels);
        if night {
            self.night_cover_loaded(&key, &img);
        }
        log::debug!(
            "Cover Folge {} {} px dekodiert in {:.2} ms{}",
            key.episode,
            key.kind.size().px(),
            d.decode.as_secs_f64() * 1000.0,
            if d.generated { " (vorher erzeugt)" } else { "" }
        );

        let (figure, window, np) = {
            let mut st = self.state.borrow_mut();
            st.in_flight.remove(&key);
            if key.kind == CoverKind::Pill {
                // nur für die laufende Folge: ein spätes Ergebnis der vorigen
                // Folge darf die neue Pill nicht überschreiben
                if st.now_playing == Some(key.episode) {
                    st.pill = Some((key, img.clone()));
                }
            } else {
                st.cache.insert(key, img.clone());
            }
            let s = &mut st.stats;
            s.count += 1;
            s.total += d.decode;
            s.max = s.max.max(d.decode);
            s.generated += d.generated as u32;
            (st.figure, st.window.clone(), st.now_playing)
        };

        let ui = self.ui();
        let loc = self.lib.borrow().locate(key.episode);
        match key.kind {
            CoverKind::Episode => {
                if let Some((fi, i)) = loc
                    && figure == Some(fi)
                    && window.contains(&i)
                {
                    self.set_row_cover(i, img);
                }
            }
            CoverKind::Resume => {
                if let Some((fi, i)) = loc
                    && figure == Some(fi)
                    && self.resume_index(fi).map(|r| r.0) == Some(i)
                {
                    let mut h = ui.get_header();
                    h.resume_cover = img;
                    h.resume_has_cover = true;
                    ui.set_header(h);
                }
            }
            CoverKind::Player => {
                if np == Some(key.episode) {
                    let mut p = ui.get_now_playing();
                    p.cover = img;
                    p.has_cover = true;
                    ui.set_now_playing(p);
                }
            }
            CoverKind::Pill => {
                if np == Some(key.episode) {
                    let mut p = ui.get_now_playing();
                    p.pill_cover = img;
                    p.has_pill_cover = true;
                    ui.set_now_playing(p);
                }
            }
        }
        self.log_batch_if_done();
    }

    fn log_batch_if_done(&self) {
        let mut st = self.state.borrow_mut();
        if !st.in_flight.is_empty() || st.stats.count == 0 {
            return;
        }
        let s = std::mem::take(&mut st.stats);
        log::info!(
            "Cover dekodiert: {} Bilder, Ø {:.2} ms, max {:.2} ms je Bild{} (Cache {}/{})",
            s.count,
            s.total.as_secs_f64() * 1000.0 / s.count as f64,
            s.max.as_secs_f64() * 1000.0,
            if s.generated > 0 {
                format!(", {} davon erst erzeugt", s.generated)
            } else {
                String::new()
            },
            st.cache.len(),
            COVER_CACHE
        );
    }
}

/// Update-Status für „Info“ (Datei des Updaters), kurz.
fn read_update_status() -> String {
    let paths = cassetto_common::paths::Paths::default();
    match cassetto_common::status::read_json::<cassetto_common::status::UpdateStatus>(
        &paths.status_file(),
    ) {
        Ok(Some(s)) => s.message,
        Ok(None) => "noch nicht geprüft".into(),
        Err(_) => "–".into(),
    }
}

/// WLAN/Bluetooth: `CASSETTO_SYSTEM=real|fake|off`; Standard: echt unter Linux
/// (Gerät), Attrappe am Mac.
fn start_system(app_dir: &Path, writable: bool) -> Option<cassetto_system::SystemHandle> {
    let backend = match std::env::var("CASSETTO_SYSTEM").as_deref() {
        Ok("off") => {
            log::info!("WLAN/Bluetooth aus (CASSETTO_SYSTEM=off)");
            return None;
        }
        Ok("fake") => cassetto_system::Backend::Fake,
        Ok("real") => cassetto_system::Backend::Real,
        _ if cfg!(target_os = "linux") => cassetto_system::Backend::Real,
        _ => cassetto_system::Backend::Fake,
    };
    log::info!("WLAN/Bluetooth: {backend:?}");
    let opts = cassetto_system::Options {
        backend,
        bt_last_file: writable.then(|| app_dir.join("bluetooth-last")),
        hotspot_ttl: std::env::var("CASSETTO_HOTSPOT_S")
            .ok()
            .and_then(|v| v.parse().ok())
            .map(Duration::from_secs)
            .unwrap_or(cassetto_system::wifictl::HOTSPOT_TTL),
        ..Default::default()
    };
    Some(cassetto_system::SystemHandle::start(opts, || {
        let _ = slint::invoke_from_event_loop(|| with_app(|a| a.on_system_changed()));
    }))
}

/// Eltern-App starten: eigener Thread, eigene Verbindung zur Bibliothek.
/// Ereignisse kommen per `invoke_from_event_loop` in den UI-Thread.
fn start_web(
    cfg: &config::Config,
    store: &Store,
    covers_dir: &Path,
    system: Option<&cassetto_system::SystemHandle>,
    soloist: Option<cassetto_player::source::soloist::SoloistMonitor>,
    light: strip::Link,
) -> Option<Arc<cassetto_web::Shared>> {
    let store = store.clone();
    let opener: cassetto_web::Opener = Arc::new(move || match &store {
        Store::File(p) => Library::open(p)
            .map_err(|e| log::error!("Eltern-App: Bibliothek nicht offen: {e}"))
            .ok(),
        // Notbetrieb: Cover-Ordner gehört der eigentlichen Bibliothek, nichts
        // darin aufräumen oder löschen
        Store::Memory => Library::open_shared_memory(MEMORY_LIBRARY)
            .ok()
            .map(Library::into_emergency),
    });
    let app_dir = covers_dir.parent().unwrap_or(covers_dir);
    let provider: Arc<dyn cassetto_catalog::CatalogProvider> = match cfg.source {
        config::SourceKind::Fake => Arc::new(cassetto_catalog::sample::SampleCatalog::default()),
        // Spotify-Grenzen (Retry-After, Seitenbudget) und ganze Albenlisten
        // überstehen Neustarts
        config::SourceKind::Soloist => Arc::new(
            cassetto_catalog::spotify::SpotifyProvider::new()
                .with_limits_file(app_dir.join("spotify-limits.json"))
                .with_album_cache_dir(app_dir.join("spotify-albums")),
        ),
    };
    let mut web =
        cassetto_web::WebConfig::new(cfg.web_port(), covers_dir.to_path_buf(), service::VERSION);
    web.fallback_port = (web.port != 8080).then_some(8080);
    // wartende Importe überstehen Neustarts
    web.pending_file = Some(app_dir.join("pending-imports.json"));
    web.lamps = cfg.lamps;
    let events: cassetto_web::EventSink = Arc::new(|e| {
        let _ = slint::invoke_from_event_loop(move || with_app(|a| a.on_web_event(e)));
    });
    match cassetto_web::Shared::new(web, opener, provider, events) {
        Some(shared) => {
            if let Some(s) = system {
                shared.set_system(s.clone());
            }
            shared.set_light(Arc::new(move || cassetto_web::LightLink {
                available: light.available(),
                problem: light.problem(),
            }));
            if let Some(m) = soloist {
                shared.set_spotify(Arc::new(move || {
                    let l = m.link();
                    cassetto_web::SpotifyLink {
                        connected: l.connected,
                        logged_in: l.logged_in,
                        active: l.active,
                    }
                }));
            }
            if let Err(e) = cassetto_web::spawn(shared.clone()) {
                log::error!("Eltern-App nicht startbar: {e}");
            }
            Some(shared)
        }
        None => {
            log::error!("Eltern-App nicht startbar: Bibliothek nicht offen");
            None
        }
    }
}

/// Text im Player, wenn die Quelle nicht spielen kann (eine Zeile, 24 px).
/// Ohne Anmeldung muss klar sein, was zu tun ist: einmal „Cassetto“ in der
/// Spotify-App wählen (danach merkt Soloist sich das Konto).
fn problem_text(p: &SourceProblem) -> Option<&'static str> {
    match p {
        SourceProblem::NotLoggedIn => {
            Some("Spotify nicht verbunden – wähle in der Spotify-App einmal „Cassetto“")
        }
        SourceProblem::Unreachable => Some("Spotify startet noch …"),
        SourceProblem::OtherDevice | SourceProblem::Failed(_) => None,
    }
}

/// Wo die Bibliothek liegt (UI und Player öffnen je eine Verbindung).
#[derive(Debug, Clone)]
enum Store {
    File(std::path::PathBuf),
    /// Notbetrieb: nur im Speicher, nichts bleibt
    Memory,
}

/// Name der Notbetriebs-Bibliothek im Speicher (UI und Player teilen sie)
const MEMORY_LIBRARY: &str = "cassetto-notbetrieb";

/// Bibliothek im Speicher. Ohne SQLite geht nichts: dann sauber beenden
/// statt einer Panic (systemd startet neu, der Updater sieht den Fehler).
fn memory_library() -> Library {
    match Library::open_shared_memory(MEMORY_LIBRARY).or_else(|e| {
        log::error!("Bibliothek im Speicher (geteilt) nicht möglich: {e}");
        Library::open_in_memory()
    }) {
        // Notbetrieb: Cover-Ordner gehört der eigentlichen Bibliothek
        Ok(lib) => lib.into_emergency(),
        Err(e) => {
            log::error!("SQLite nicht nutzbar: {e}");
            std::process::exit(1);
        }
    }
}

/// Bibliothek öffnen; scheitert das (oder ist der Ordner nicht
/// beschreibbar), läuft die App mit einer leeren Bibliothek nur im Speicher
/// weiter (sie muss starten, sonst nimmt der Updater die Version zurück).
fn open_library(path: &Path, writable: bool) -> (Library, Store) {
    // Reste der früheren Ersatzdatei (Version 0.1.x): eine alte -wal/-shm
    // neben einer neuen Datei gleichen Namens wäre eingespielt worden
    let old = std::env::temp_dir().join("cassetto-fallback.db");
    for suffix in ["", "-wal", "-shm"] {
        let mut p = old.clone().into_os_string();
        p.push(suffix);
        let _ = std::fs::remove_file(p);
    }
    if writable {
        match Library::open(path) {
            Ok(lib) => return (lib, Store::File(path.to_path_buf())),
            Err(e) => log::error!(
                "Bibliothek {} nicht nutzbar ({e}) – Notbetrieb: leere Bibliothek nur im Speicher, nichts wird gespeichert",
                path.display()
            ),
        }
    }
    (memory_library(), Store::Memory)
}

/// Zweite Verbindung (Player-Thread) zur selben Bibliothek.
fn open_again(store: &Store) -> Library {
    match store {
        Store::File(p) => Library::open(p).unwrap_or_else(|e| {
            log::error!(
                "Bibliothek für den Player nicht offen ({e}), Hörstand wird nicht gespeichert"
            );
            memory_library()
        }),
        Store::Memory => memory_library(),
    }
}

/// Beispiel-Bibliothek entfernen, wenn die Quelle Spotify ist und es sonst
/// nichts gibt (ihre Folgen sind dort nicht abspielbar). Auch von Hand:
/// `cassetto-core --reset-sample-library`.
fn remove_sample_library(db: &Library, why: &str) {
    if db.is_read_only() {
        log::warn!("Beispiel-Bibliothek nicht entfernt: Bibliothek nur lesbar");
        return;
    }
    match db.remove_sample_library() {
        Ok(0) => log::info!("Keine Beispiel-Bibliothek vorhanden"),
        Ok(n) => log::info!("Beispiel-Bibliothek entfernt ({n} Figuren): {why}"),
        Err(e) => log::error!("Beispiel-Bibliothek nicht entfernt: {e}"),
    }
}

/// `cassetto-core --reset-sample-library`: Beispiel-Bibliothek aus der
/// Bibliothek des Geräts entfernen (`/var/lib/cassetto/app/library.db`, oder
/// der Ordner aus `CASSETTO_APP_DIR`). Kein Ausweichen in einen anderen Ordner
/// wie beim Programmstart: Sonst räumte der Befehl still eine andere Datei
/// auf. Bricht ab, solange `cassetto.service` läuft (der Dienst hält die
/// Bibliothek offen und zeigte die entfernten Figuren weiter an).
fn reset_sample_library() -> i32 {
    let dir = config::Config::load()
        .app_dir
        .unwrap_or_else(|| cassetto_common::paths::Paths::default().app_data());
    let path = dir.join("library.db");
    println!("Bibliothek: {}", path.display());
    if service_active("cassetto.service") {
        eprintln!(
            "cassetto.service läuft – erst anhalten, dann erneut versuchen:\n  \
             sudo systemctl stop cassetto.service\n  \
             sudo -u cassetto /opt/cassetto/current/bin/cassetto-core --reset-sample-library\n  \
             sudo systemctl start cassetto.service"
        );
        return 1;
    }
    if !path.is_file() {
        eprintln!("{}: nicht vorhanden", path.display());
        return 1;
    }
    let db = match Library::open(&path) {
        Ok(db) => db,
        Err(e) => {
            eprintln!("{}: {e}", path.display());
            return 1;
        }
    };
    if db.is_read_only() {
        eprintln!("{}: nur lesbar, nichts entfernt", path.display());
        return 1;
    }
    match db.remove_sample_library() {
        Ok(0) => println!("Keine Beispiel-Bibliothek vorhanden"),
        Ok(n) => println!("Beispiel-Bibliothek entfernt ({n} Figuren)"),
        Err(e) => {
            eprintln!("Beispiel-Bibliothek nicht entfernt: {e}");
            return 1;
        }
    }
    0
}

/// systemd-Dienst läuft (ohne systemd, z. B. auf dem Mac: nein).
fn service_active(unit: &str) -> bool {
    std::process::Command::new("systemctl")
        .args(["is-active", "--quiet", unit])
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Beleuchtung an (Start und Ende), siehe `power::Backlight::ensure_on`.
fn backlight_on(b: &mut power::Backlight, when: &str) {
    match b.ensure_on() {
        Ok(()) => log::info!("Beleuchtung an ({when}): {}", b.describe()),
        Err(e) => log::error!(
            "Beleuchtung nicht einschaltbar ({when}): {e} – {}",
            b.describe()
        ),
    }
}

fn main() -> Result<(), slint::PlatformError> {
    let started = Instant::now();
    let arg = std::env::args().nth(1);
    if arg
        .as_deref()
        .is_some_and(|a| a == "--version" || a == "-V")
    {
        println!("cassetto-core {}", service::VERSION);
        return Ok(());
    }
    if arg.as_deref() == Some("--reset-sample-library") {
        env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
        std::process::exit(reset_sample_library());
    }
    #[cfg(target_os = "linux")]
    default_rotation();
    #[cfg(target_os = "linux")]
    fixed_mmap_threshold();
    #[cfg(target_os = "linux")]
    stop_on_sigterm::install();
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    log::info!("cassetto-core {}", service::VERSION);
    #[cfg(target_os = "linux")]
    log::info!(
        "Drehung: SLINT_KMS_ROTATION={}",
        std::env::var("SLINT_KMS_ROTATION").unwrap_or_default()
    );

    // ---------- Konfiguration und Bibliothek ----------
    let cfg = config::Config::load();
    let app = cfg.app_dir();
    let app_dir = app.path.clone();
    let covers_dir = app_dir.join("covers");
    if app.writable
        && let Err(e) = std::fs::create_dir_all(&covers_dir)
    {
        log::error!("{}: {e}", covers_dir.display());
    }
    log::info!("Quelle: {:?}, App-Daten: {}", cfg.source, app_dir.display());
    let t_lib = Instant::now();
    let (mut db, store) = open_library(&app_dir.join("library.db"), app.writable);
    log::info!(
        "Bibliothek {:?} (Schema {}{})",
        store,
        db.found_version(),
        if db.is_read_only() {
            ", nur lesend"
        } else {
            ""
        }
    );
    match cfg.source {
        config::SourceKind::Fake => {
            if !db.is_read_only()
                && db.is_empty().unwrap_or(false)
                && let Err(e) = cassetto_library::sample::seed(&mut db, unix_now())
            {
                log::error!("Beispiel-Bibliothek nicht angelegt: {e}");
            }
        }
        config::SourceKind::Soloist => {
            if db.only_sample_data().unwrap_or(false) {
                remove_sample_library(&db, "Quelle ist Spotify");
            }
        }
    }
    let lib_view = LibraryView::load(&db).unwrap_or_else(|e| {
        log::error!("Bibliothek nicht lesbar: {e}");
        LibraryView::empty()
    });
    log::info!(
        "Bibliothek geladen: {} Figuren, {} Folgen in {:.1} ms",
        lib_view.figures.len(),
        lib_view
            .figures
            .iter()
            .map(|f| f.episodes.len())
            .sum::<usize>(),
        t_lib.elapsed().as_secs_f64() * 1000.0
    );
    let settings = lib_view.settings.clone();

    // Fehlende Beispiel-Cover im Hintergrund erzeugen (einmalig).
    {
        let dir = covers_dir.clone();
        let samples = lib_view.sample_covers();
        if !samples.is_empty() {
            std::thread::Builder::new()
                .name("cover-gen".into())
                .spawn(move || {
                    let t0 = Instant::now();
                    match covers::ensure_all(&dir, &samples) {
                        Ok((made, present)) => log::info!(
                            "Beispiel-Cover bereit: {made} erzeugt, {present} vorhanden, {:.1} s",
                            t0.elapsed().as_secs_f64()
                        ),
                        Err(e) => log::error!("Beispiel-Cover erzeugen fehlgeschlagen: {e}"),
                    }
                })
                .map_err(|e| log::error!("Cover-Thread nicht startbar: {e}"))
                .ok();
        }
    }

    // ---------- Lautstärke und Player ----------
    // Neustart mitten in einer Nacht mit Einschlafhörbuch: still starten, bis
    // der Player die Quelle angehalten hat (nie plötzlich laut)
    let night_recover = night::session_to_recover(&db);
    let volume = audio::Volume::start(
        audio::detect_mixer(),
        settings.volume_levels,
        settings.volume_level,
        night_recover.map(|_| 0),
    );
    let clock: Arc<dyn Clock> = Arc::new(SystemClock::default());
    // Zustand der Soloist-Verbindung für die Eltern-App („Gerät“)
    let mut soloist_monitor = None;
    let source: Box<dyn MusicSource> = match cfg.source {
        config::SourceKind::Fake => Box::new(FakeSource::new(
            clock.clone(),
            cfg.fake_load_ms,
            cfg.fake_speed,
        )),
        config::SourceKind::Soloist => {
            let s = SoloistSource::start(SoloistConfig {
                url: cfg.soloist_url.clone(),
                ..Default::default()
            });
            soloist_monitor = Some(s.monitor());
            Box::new(s)
        }
    };
    let player_db = open_again(&store);
    let auto_pause_ms = cfg
        .auto_pause_override_s
        .map(|s| s * 1000)
        .unwrap_or(settings.auto_pause_minutes as u64 * 60_000);
    let player = Player::new(
        source,
        player_db,
        clock,
        volume.gate(),
        PlayerSettings {
            auto_pause_ms,
            resume_hours: settings.resume_hours,
            save_every_ms: 10_000,
        },
    );
    let (player_handle, player_join) = player_mod::spawn(player, PLAYER_TICK, |e| {
        let _ = slint::invoke_from_event_loop(move || with_app(|a| a.on_player_event(e)));
    });

    // ---------- Fenster ----------
    let ui = MainWindow::new()?;
    log::info!(
        "Fenster erstellt nach {:.0} ms",
        started.elapsed().as_secs_f64() * 1000.0
    );
    if cfg!(feature = "test-crash") {
        log::error!("Test-Build (Feature test-crash): beende mich vor dem ersten Frame");
        std::process::exit(3);
    }

    let loader = CoverLoader::new(covers_dir.clone(), DECODE_WORKERS, |result| {
        let _ = slint::invoke_from_event_loop(move || with_app(|app| app.on_loaded(result)));
    });

    let episodes = Rc::new(VecModel::<EpisodeTile>::default());
    let jump_marks = Rc::new(VecModel::<i32>::default());
    let ticks = Rc::new(VecModel::<f32>::default());
    episodes.set_vec(vec![EpisodeTile::default(); SLOTS]);
    ui.set_episodes(ModelRc::from(episodes.clone()));
    ui.set_jump_marks(ModelRc::from(jump_marks.clone()));
    ui.set_chapter_ticks(ModelRc::from(ticks.clone()));
    ui.set_volume(settings.volume_level as i32);

    // CASSETTO_BACKLIGHT_ROOT: nur für Tests (nachgebautes sysfs am Mac)
    let backlight_root = std::env::var_os("CASSETTO_BACKLIGHT_ROOT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| power::BACKLIGHT_ROOT.into());
    let mut backlight = power::Backlight::detect(&backlight_root);
    let backlight_restore_file = Some(dimmer::restore_file(&app_dir));
    // Im Fenster des Aufstehlichts gleich in die Lichtstufe (wake_start),
    // nicht erst voll an: Die gemerkte Stufe bleibt in der Datei, bis das
    // Licht regulär endet (Absturz-Sicherung wie bisher)
    let wake_at_start = wakelight::state_at_start(&settings.wake);
    let start_light = backlight.is_some()
        && wakelight::start_in_light(
            wake_at_start,
            backlight_restore_file.as_ref().is_some_and(|f| f.exists()),
        );
    if let Some(b) = backlight.as_mut() {
        log::info!("Beleuchtung: {} ({})", b.name(), b.describe());
        if start_light {
            log::info!(
                "Beleuchtung bleibt beim Start, wie sie ist (Aufstehlicht {})",
                wake_at_start.name()
            );
        } else {
            // Ein Neustart im Schlaf ließe das Display sonst dunkel
            backlight_on(b, "Start");
        }
    }
    // Absturz oder Neustart im Lichtlabor bzw. mit Aufstehlicht: gemerkte
    // Stufe zurück; auch ohne Schreibrecht lesen (Absturz bei
    // schreibgeschützter SD-Karte)
    if let Some(f) = &backlight_restore_file
        && !start_light
    {
        dimmer::restore_on_start(backlight.as_mut(), f, "Start");
    }
    let start_np = lib_view.last_played();
    let system = start_system(&app_dir, app.writable);
    let app = Rc::new(App {
        ui: ui.as_weak(),
        episodes,
        jump_marks,
        ticks,
        loader,
        state: RefCell::new(State {
            figure: None,
            window: 0..0,
            now_playing: start_np,
            snapshot: None,
            play_seq: 0,
            ticks_for: None,
            cache: lru::Lru::new(COVER_CACHE),
            pill: None,
            in_flight: HashSet::new(),
            stats: DecodeStats::default(),
        }),
        lib: RefCell::new(lib_view),
        db,
        player: player_handle.clone(),
        auto_pause_ms: Cell::new(auto_pause_ms),
        auto_pause_fixed: cfg.auto_pause_override_s.is_some(),
        figure_art: RefCell::new(HashMap::new()),
        figure_photos: RefCell::new(HashMap::new()),
        figure_thumbs: RefCell::new(HashMap::new()),
        covers_dir: covers_dir.clone(),
        toast_timer: Timer::default(),
        pair_timer: Timer::default(),
        volume,
        sleep: RefCell::new(power::SleepTimer::new(cfg.sleep_after_s * 1000, 0)),
        backlight: RefCell::new(backlight),
        asleep_flag: Arc::new(AtomicBool::new(false)),
        last_input: Arc::new(AtomicU64::new(0)),
        started,
        open_started: Cell::new(None),
        frames_asleep: Cell::new(0),
        system,
        web: RefCell::new(None),
        menu: RefCell::new(menu::Menu::default()),
        hold: RefCell::new(menu::Hold::default()),
        hold_timer: Timer::default(),
        hs_qr: RefCell::new(None),
        last_joined: RefCell::new(None),
        last_setup_phase: Cell::new(cassetto_system::SetupPhase::Off),
        // Aussehen des Aufstehlichts aus der Einstellung `wake_look`
        lab: RefCell::new(lightlab::Lab::from_look(&settings.wake_look)),
        lab_timer: Timer::default(),
        lab_rows: lightlab::new_rows(),
        dimmer: RefCell::new(dimmer::Dimmer::default()),
        backlight_restore_file,
        restore_retry: Cell::new(0),
        wake: RefCell::new(wakelight::Wake::default()),
        wake_timer: Timer::default(),
        wake_hint_timer: Timer::default(),
        wake_hold_timer: Timer::default(),
        night: RefCell::new(night::Night::default()),
        light: light::Light::start(cfg.light_max_ma),
    });
    APP.with(|a| {
        let _ = a.set(app.clone());
    });

    let bench = bench::enabled();
    let t_art = Instant::now();
    app.set_home_figures();
    log::info!(
        "Figuren-Hintergründe erzeugt in {:.1} ms",
        t_art.elapsed().as_secs_f64() * 1000.0
    );

    // Zuletzt gehörte Folge in der Pill, pausiert (Play setzt dort fort)
    if let Some(id) = start_np {
        app.player.send(Command::Prepare(id));
        log::info!("Zuletzt gehört: Folge {id} (pausiert bereitgelegt)");
    }
    if let Some(s) = night_recover {
        app.night_recover(s);
    }
    ui.set_now_playing(app.now_playing_struct(None));
    ui.set_player(PlayerInfo {
        ap_text: app.ap_text(None).into(),
        ..Default::default()
    });
    ui.set_playing(false);
    app.update_wanted();

    ui.on_open_figure({
        let app = app.clone();
        // Modulo nur wegen der wiederholten Figuren im Benchmark; sonst wirkungslos.
        // Die Zahl bei jedem Tippen neu lesen: Importe fügen Figuren zur Laufzeit
        // hinzu (vorher beim Start gemerkt → jede neue Figur öffnete die erste).
        move |i| app.open_figure(i as usize % app.figure_count().max(1))
    });
    ui.on_open_episode({
        let app = app.clone();
        move |n| app.open_episode(n as u32)
    });
    ui.on_open_player({
        let app = app.clone();
        move || app.show_player()
    });
    ui.on_figure_back({
        let app = app.clone();
        move || app.figure_back()
    });
    ui.on_player_back({
        let app = app.clone();
        move || app.player_back()
    });
    ui.on_episodes_scrolled({
        let app = app.clone();
        move |x| app.on_scrolled(x)
    });
    ui.on_play_pause({
        let app = app.clone();
        // Pause geht immer, Starten nicht im Rot (Aufstehlicht)
        move || app.play_pause()
    });
    ui.on_prev_chapter({
        let app = app.clone();
        move || {
            app.note_activity();
            app.player.send(Command::Prev);
        }
    });
    ui.on_next_chapter({
        let app = app.clone();
        move || {
            app.note_activity();
            app.player.send(Command::Next);
        }
    });
    ui.on_seek({
        let app = app.clone();
        move |f| {
            app.note_activity();
            app.player.send(Command::SeekFraction(f));
        }
    });
    ui.on_volume_changed({
        let app = app.clone();
        move |l| app.on_volume_changed(l)
    });
    ui.on_wake({
        let app = app.clone();
        move || app.wake()
    });
    ui.on_activity({
        let app = app.clone();
        move || app.note_activity()
    });
    ui.on_pair_close({
        let app = app.clone();
        move || {
            app.note_activity();
            app.hide_pair_code();
        }
    });

    // ---------- Eltern-App (Web-Server im eigenen Thread) ----------
    if std::env::var_os("CASSETTO_NO_WEB").is_none() {
        *app.web.borrow_mut() = start_web(
            &cfg,
            &store,
            &covers_dir,
            app.system.as_ref(),
            soloist_monitor.take(),
            app.light.strip.link(),
        );
    }
    settings::connect(&ui);
    lightlab::connect(&ui);
    wakelight::connect(&ui);
    app.light_start();
    app.wake_start(start_light);
    if start_light && !app.wake_light_visible() {
        // doch kein Licht (Fenster gerade zu Ende): wie ein normaler Start
        if let (Some(f), Some(b)) = (
            &app.backlight_restore_file,
            app.backlight.borrow_mut().as_mut(),
        ) {
            dimmer::restore_on_start(Some(b), f, "Start");
        }
        if let Some(b) = app.backlight.borrow_mut().as_mut() {
            backlight_on(b, "Start");
        }
    }

    // Display-Schlaf: Eingaben mitlesen (Linux), jede Sekunde prüfen
    #[cfg(target_os = "linux")]
    {
        let last = app.last_input.clone();
        let asleep = app.asleep_flag.clone();
        let t0 = app.started;
        let n = power::watch_input(move || {
            last.store(t0.elapsed().as_millis() as u64, Ordering::SeqCst);
            if asleep.swap(false, Ordering::SeqCst) {
                let _ = slint::invoke_from_event_loop(|| with_app(|a| a.wake()));
            }
        });
        log::info!(
            "Display-Schlaf nach {} s, {n} Eingabegeräte beobachtet",
            cfg.sleep_after_s
        );
    }
    let sleep_timer = Timer::default();
    {
        let app = Rc::downgrade(&app);
        sleep_timer.start(TimerMode::Repeated, Duration::from_secs(1), move || {
            if let Some(app) = app.upgrade() {
                app.sleep_tick();
            }
        });
    }
    #[cfg(target_os = "linux")]
    let _sigterm_timer = stop_on_sigterm::watch();

    // Zeit bis zum ersten Frame: beim Start und nach "Figur öffnen"
    let first_frame = Cell::new(true);
    let app_weak = Rc::downgrade(&app);
    if let Err(e) = ui.window().set_rendering_notifier(move |state, _| {
        bench::on_render(&state, started);
        if !matches!(state, slint::RenderingState::AfterRendering) {
            return;
        }
        if let Some(app) = app_weak.upgrade()
            && app.sleep.borrow().asleep()
        {
            app.frames_asleep.set(app.frames_asleep.get() + 1);
        }
        if first_frame.replace(false) {
            log::info!(
                "Start → erster Frame: {:.0} ms",
                started.elapsed().as_secs_f64() * 1000.0
            );
            // Dienst-Betrieb: erst jetzt gilt die App als gestartet/gesund
            service::ready();
            if cfg!(feature = "test-crash-late") {
                log::error!("Test-Build (Feature test-crash-late): Absturz in 20 s");
                Timer::single_shot(Duration::from_secs(20), || std::process::exit(3));
            }
            // Nicht aus dem Rendering-Notifier heraus zeichnen: eigener Schritt
            // in der Ereignisschleife direkt danach.
            let app = app_weak.clone();
            Timer::single_shot(Duration::ZERO, move || {
                if let Some(app) = app.upgrade()
                    && std::env::var_os("CASSETTO_NO_WARMUP").is_none()
                {
                    app.warm_up();
                }
            });
        }
        if let Some(app) = app_weak.upgrade()
            && let Some(t0) = app.open_started.take()
        {
            log::info!(
                "Figur öffnen: Tippen → erster Frame {:.1} ms",
                t0.elapsed().as_secs_f64() * 1000.0
            );
        }
    }) {
        // Ohne Notifier sähe der Updater nie „gesund“ und würde jede neue
        // Version zurücknehmen: READY dann senden, sobald die Ereignisschleife
        // läuft (der erste Frame ist dann zumindest angestoßen).
        log::warn!("Rendering-Notifier nicht verfügbar ({e}), melde READY per Timer");
        Timer::single_shot(Duration::from_millis(500), service::ready);
    }

    if bench {
        bench::start(&app);
    } else if let Some(v) = std::env::var_os("CASSETTO_DEMO") {
        if v == "player" {
            demo::run_player_test(&app);
        } else if v == "settings" {
            demo::run_settings_test(&app);
        } else if v == "spotify" {
            demo::run_spotify_test(&app);
        } else if v == "ui" {
            demo::run_ui_check(&app, cfg.source == config::SourceKind::Fake);
        } else if v == "lightlab" {
            demo::run_lightlab_test(&app);
        } else if v == "wakelight" {
            demo::run_wakelight_test(&app);
        } else {
            demo::run(&app);
        }
    }
    let _watchdog = service::start_watchdog();

    let result = ui.run();
    // zuerst: Die LEDs hielten sonst ihre letzte Farbe, auch nach dem
    // Herunterfahren
    app.light.strip.stop();
    // Lichtlabor offen bzw. Aufstehlicht an: Beleuchtungsstufe von vorher zurück
    app.lab_exit("Programmende");
    if app.wake_keep_on_exit() {
        // Aufstehlicht zu sehen: nicht voll an (Aufblitzen im Kinderzimmer
        // vor dem Neustart). Die Datei bleibt die Sicherung; der nächste
        // Start geht im Fenster direkt ins Licht, sonst schreibt er zurück
        log::info!(
            "AUFSTEHLICHT Programmende bei Licht: Beleuchtung bleibt ({}), Stufe gesichert in {}",
            app.backlight
                .borrow()
                .as_ref()
                .map(|b| b.describe())
                .unwrap_or_default(),
            app.backlight_restore_file
                .as_deref()
                .map(|f| f.display().to_string())
                .unwrap_or_default()
        );
    } else {
        app.dimmer.borrow_mut().end(
            app.backlight.borrow_mut().as_mut(),
            app.backlight_restore_file.as_deref(),
            dimmer::After::On,
            "Programmende",
        );
        if let (Some(f), Some(b)) = (
            &app.backlight_restore_file,
            app.backlight.borrow_mut().as_mut(),
        ) {
            dimmer::restore_on_start(Some(b), f, "Ende");
        }
        // Beleuchtung an lassen: nach dem Ende (Neustart, Update, Rückfall
        // auf eine ältere Version) schaltet sie sonst niemand mehr ein
        if let Some(b) = app.backlight.borrow_mut().as_mut() {
            backlight_on(b, "Ende");
        }
    }
    // Hörstand sichern, bevor das Programm endet; nie unbegrenzt warten
    // (TimeoutStopSec=5 in cassetto.service). WLAN/Bluetooth parallel beenden
    // (laufender Hotspot wird abgebaut).
    // wartende Importe hören auf (bleiben für den nächsten Start gespeichert)
    if let Some(w) = app.web.borrow().as_ref() {
        w.shutdown();
    }
    let system = app.system.clone();
    let system_stop = std::thread::spawn(move || {
        if let Some(s) = system {
            s.shutdown(Duration::from_millis(1500));
        }
    });
    player_handle.send(Command::Shutdown);
    let deadline = Instant::now() + PLAYER_STOP_WAIT;
    while !player_join.is_finished() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    if player_join.is_finished() {
        let _ = player_join.join();
        log::info!("beendet");
    } else {
        log::warn!("Player-Thread endet nicht rechtzeitig, beende ohne ihn");
    }
    let deadline = Instant::now() + Duration::from_millis(1600);
    while !system_stop.is_finished() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    result
}

/// SIGTERM (systemctl stop, Updater): Ereignisschleife sauber beenden, damit
/// der Player den Hörstand speichert. Ohne das endete der Prozess sofort.
#[cfg(target_os = "linux")]
mod stop_on_sigterm {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    static STOP: AtomicBool = AtomicBool::new(false);

    extern "C" fn on_signal(_: libc::c_int) {
        STOP.store(true, Ordering::SeqCst);
    }

    pub fn install() {
        // SAFETY: Der Handler setzt nur ein Atomic (async-signal-safe).
        unsafe {
            libc::signal(libc::SIGTERM, on_signal as *const () as libc::sighandler_t);
            libc::signal(libc::SIGINT, on_signal as *const () as libc::sighandler_t);
        }
    }

    pub fn watch() -> slint::Timer {
        let t = slint::Timer::default();
        t.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(200),
            || {
                if STOP.load(Ordering::SeqCst) {
                    log::info!("Signal zum Beenden: speichere und beende");
                    let _ = slint::quit_event_loop();
                }
            },
        );
        t
    }
}

/// Das Panel des Touch Display 2 ist hochkant (720 × 1280), die App zeichnet quer.
/// Ohne Vorgabe dreht Slint linuxkms das Bild deshalb um 90°; umstellen mit
/// `SLINT_KMS_ROTATION=270` (Touch passend dazu: scripts/pi-rotation.sh).
#[cfg(target_os = "linux")]
fn default_rotation() {
    if std::env::var_os("SLINT_KMS_ROTATION").is_none() {
        // SAFETY: erste Anweisung in main, es läuft noch kein weiterer Thread.
        unsafe { std::env::set_var("SLINT_KMS_ROTATION", "90") };
    }
}

/// Cover-Puffer (236² × 4 B ≈ 220 kB) liegen über der mmap-Schwelle von glibc
/// (128 kB). glibc hebt die Schwelle aber nach jedem freigegebenen großen Block
/// an; danach landen die Puffer im Heap bzw. in den Arenen der Dekodier-Threads
/// und werden nicht zurückgegeben. Mit fester Schwelle gehen große Blöcke immer
/// per mmap/munmap und die RSS folgt den tatsächlich gehaltenen Bildern
/// (Spitze im Benchmark ≈ 3–4 MB niedriger).
#[cfg(target_os = "linux")]
fn fixed_mmap_threshold() {
    // SAFETY: mallopt ändert nur Allokator-Parameter; erste Anweisungen in main.
    unsafe {
        libc::mallopt(libc::M_MMAP_THRESHOLD, 128 * 1024);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_format() {
        assert_eq!(fmt_time(0), "0:00");
        assert_eq!(fmt_time(61_999), "1:01");
        assert_eq!(fmt_time(3_725_000), "1:02:05");
    }

    #[test]
    fn spotify_problems_tell_what_to_do() {
        let t = problem_text(&SourceProblem::NotLoggedIn).unwrap();
        assert!(
            t.contains("Spotify nicht verbunden") && t.contains("„Cassetto“"),
            "{t}"
        );
        assert_eq!(
            problem_text(&SourceProblem::Unreachable),
            Some("Spotify startet noch …")
        );
        assert_eq!(problem_text(&SourceProblem::OtherDevice), None);
        assert_eq!(problem_text(&SourceProblem::Failed("x".into())), None);
    }
}
