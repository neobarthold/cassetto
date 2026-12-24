//! Feste Abläufe ohne Touch (z. B. auf dem Pi per SSH).
//!
//! - `CASSETTO_DEMO=1`: Figur mit 156 Folgen öffnen, springen, Folge öffnen,
//!   zurück (Phase 0).
//! - `CASSETTO_DEMO=player`: Test-Ablauf der Wiedergabe (Phase 2), mit
//!   `CASSETTO_SNAPSHOT_DIR` ein PNG je Schritt. Für verkürzte Zeiten mit
//!   `CASSETTO_AUTO_PAUSE_S=25 CASSETTO_SLEEP_S=40` starten. Jeder Schritt schreibt
//!   eine Zeile `P2TEST …` ins Log (Seite, Zustand, Kapitel, Position,
//!   Beleuchtung).
//! - `CASSETTO_DEMO=settings`: Einstellungen am Gerät (Phase 4): Logo
//!   3 s halten (simulierte Berührung), WLAN, Bluetooth mit Suche, Info,
//!   Kopplungscode, „Neu starten“ nur einmal getippt (Nachfrage, kein
//!   Neustart), Schließen. Zeilen `P4TEST …`, PNGs mit `CASSETTO_SNAPSHOT_DIR`.
//!   Hotspot nur mit `CASSETTO_DEMO_HOTSPOT=1` (echtes WLAN: vorher
//!   Totmannschalter, siehe docs/entwicklung.md) oder mit `CASSETTO_SYSTEM=fake`.
//! - `CASSETTO_DEMO=spotify`: Spotify (Phase 5): Startseite, erste Figur, erste
//!   Folge antippen (ohne Anmeldung: Hinweis „Spotify nicht verbunden …“),
//!   zurück. Zeilen `P5TEST …`, PNGs `p5-*.png` mit `CASSETTO_SNAPSHOT_DIR`.
//! - `CASSETTO_DEMO=ui`: Oberflächen-Check mit der Beispiel-Bibliothek
//!   (`CASSETTO_SOURCE=fake`): Startseite mit allen Figuren (zwei Reihen),
//!   Folgen-Ebene mit erzeugten Covern, dann so, als wären es echte
//!   Albencover (ohne Kürzel, Nummer und Titel), Player mit kurzem und mit
//!   langem Titel (Laufschrift nach 0,5 s und 3 s; Cover als echtes
//!   Albencover, ohne Nummer), dann Startseite mit nur
//!   5 Figuren (eine Reihe großer Kacheln), einmal mit erzeugtem Testbild als
//!   Figurenbild. Dann Einstellungen: Übersicht, Seite „Startseite“, „Zwei
//!   Reihen“ antippen (5 Figuren in zwei Reihen), Bibliothek neu laden und
//!   „Eine Reihe“ (7 Figuren), zum Schluss wieder „Automatisch“. Ändert an
//!   der Bibliothek nur diese Einstellung. PNGs `ui-*.png` mit
//!   `CASSETTO_SNAPSHOT_DIR`, danach Ende.
//! - `CASSETTO_DEMO=lightlab`: Lichtlabor (Aussehen des Aufstehlichts):
//!   Einstellungen öffnen, Kachel „Lichtlabor“ antippen, alle 6 Formen in
//!   „Zu früh“ (Rot) und „Aufstehen“ (Grün), „Atmen“, Regler, einmal
//!   Vorschau, einmal Ablauf (8 s + 3 s Übergang), Zurück, erneut öffnen
//!   (Zustand bleibt, gespeicherter Wert `wake_look` in SQLite stimmt),
//!   „Standard“ zweimal tippen (Nachfrage, dann Vorgabe), Schließen. Zum
//!   Schluss das Aussehen von vorher wieder speichern (keine Spuren). Alles
//!   per simulierter Berührung. Zeilen `LLTEST …`, PNGs `ll-*.png` mit
//!   `CASSETTO_SNAPSHOT_DIR`, danach Ende. Mit `CASSETTO_BACKLIGHT_ROOT` (nachgebautes
//!   sysfs) lässt sich am Mac auch die Beleuchtung mitprüfen.
//! - `CASSETTO_DEMO=wakelight`: Aufstehlicht mit verstellter Uhr (Montag,
//!   Aufstehzeit 07:00, Rot 30 min, Grün 15 min): vor Rot eine Folge starten,
//!   Rot beginnt (Licht, Folge läuft weiter), andere Folge abgewiesen, Play-
//!   Knopf im Player (echte Berührung, Licht dafür kurz ausgeblendet): Pause
//!   erlaubt, Start abgewiesen. Tippen → Hinweis, 10 s → Licht, 3 s oben
//!   links halten öffnet im Rot nichts, Einstellungen direkt, Kachel
//!   „Aufstehlicht“ → „Einstellungen“ (−/+), Schließen → Rot; Einstellungen
//!   per Zeitablauf schließen (Zeitraffer 2 s) → Rot, Übergang,
//!   Grün, kurz oben links tippen → Oberfläche (Einstellungen bleiben zu),
//!   (Mo 20:00) Logo doppelt tippen → Display aus,
//!   Ruhe (Zeitraffer) → Grün-Licht, Grün-Ende → Display-Schlaf, Vorschau,
//!   zum Schluss Rot ohne gesicherte Beleuchtung (dunkel, Hinweis). Danach
//!   das Einschlafhörbuch (`night.rs`, ab `wl-23`): „Mit Hörbuch …“ öffnet
//!   „Gute Nacht“, Zurück startet nichts, Hörbuch und Stopp wählen, „Rot
//!   starten“ → Rot und Wiedergabe in Stufe 1 (laufende Folge angehalten),
//!   andere Folge im Rot abgewiesen, Hinweis, Stopp mit Ausblenden im
//!   Zeitraffer (Mixer-Stufen, danach still), Play danach abgewiesen, „Start
//!   zurücknehmen“, „Heute aus“, „Aufstehlicht aus“ pausieren sofort, Neustart
//!   bei noch spielender Quelle bleibt still, Rot nach Plan mit gespeicherter
//!   Wahl ohne Hörbuch, „Ohne Hörbuch“ sofort nur Rot, Hörbuchende und Aufstehzeit blendet aus,
//!   Eltern-App ändert Liste und Wahl, leere Liste („Mit Hörbuch …“ aus). Dann die Eltern-App über
//!   `WebEvent::SleepStart`/`SleepStop` (ab `wl-34`): Start mit Hörbuch bei
//!   offenen Einstellungen (Ton sofort, Rot nach dem Schließen), Stopp mit
//!   Ausblenden (Rot bleibt), Start zurücknehmen, Start ohne Hörbuch. Erst eine
//!   angetippte Folge gibt den Ausgang frei. Zum Schluss Rot beenden (ab
//!   `wl-40`, Zeilen 51–56): 4,6 s Halten tut nichts, 5 s setzen den Morgen aus und zeigen
//!   die Startseite, das Loslassen tippt dort nichts an, „Wieder an“ → Rot,
//!   kurzes Halten bleibt ein Tippen (Hinweis). Am Ende Wahl, `sleep_session` und Liste zurück
//!   (zweiter Lauf im selben Ordner beginnt gleich). Zeilen
//!   `WLTEST …` (mit Beleuchtung, `richtig`/`FEHLER`), PNGs `wl-*.png`; zum
//!   Schluss die Einstellungen von vorher. Ohne sichere Uhrzeit
//!   (`CASSETTO_TIMESYNC_FILE` fehlt) nur die Prüfung „kein Licht“. Läuft nur mit
//!   eigenem Test-Ordner `CASSETTO_APP_DIR` (verstellt Einstellungen; ein
//!   Abbruch ließe sonst Testwerte in der echten Datenbank).

use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use slint::platform::{PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, Timer};

use crate::App;

type StepFn = Box<dyn Fn(&App)>;
type Step = (u64, StepFn);

fn schedule(app: &Rc<App>, steps: Vec<Step>) {
    for (ms, step) in steps {
        let app = Rc::downgrade(app);
        Timer::single_shot(Duration::from_millis(ms), move || {
            if let Some(app) = app.upgrade() {
                step(&app);
            }
        });
    }
}

pub fn run(app: &Rc<App>) {
    log::info!("CASSETTO_DEMO: automatischer Ablauf aktiv");
    let steps: Vec<Step> = vec![
        (3000, Box::new(|a| a.open_figure(2))),
        (6000, Box::new(|a| a.ui().invoke_jump_to(100))),
        (8000, Box::new(|a| a.ui().invoke_jump_to(150))),
        (10000, Box::new(|a| a.open_episode(101))),
        (13000, Box::new(|a| a.player_back())),
        (15000, Box::new(|a| a.figure_back())),
    ];
    schedule(app, steps);
}

pub fn run_spotify_test(app: &Rc<App>) {
    log::info!("P5TEST Ablauf startet");
    let p5 = |a: &App, what: &str| {
        let ui = a.ui();
        let s = a.state.borrow().snapshot.clone();
        log::info!(
            "P5TEST {what}: Seite={} Figuren={} Phase={:?} Problem={:?} Anzeige=„{}“",
            ui.get_page(),
            a.lib.borrow().figures.len(),
            s.as_ref().map(|s| s.phase),
            s.as_ref().and_then(|s| s.problem.clone()),
            ui.get_player().chapter_text,
        );
    };
    let steps: Vec<Step> = vec![
        (
            2500,
            Box::new(move |a| {
                p5(a, "Start");
                snapshot(a, "p5-home");
            }),
        ),
        (
            3000,
            Box::new(|a| {
                if !a.lib.borrow().figures.is_empty() {
                    a.open_figure(0);
                }
            }),
        ),
        (6500, Box::new(|a| snapshot(a, "p5-figure"))),
        (7000, Box::new(|a| a.open_episode(1))),
        (
            12000,
            Box::new(move |a| {
                p5(a, "Folge 1 angetippt");
                snapshot(a, "p5-player");
            }),
        ),
        (13000, Box::new(|a| a.player_back())),
        (14000, Box::new(|a| a.figure_back())),
        (14500, Box::new(move |a| p5(a, "Ende"))),
    ];
    schedule(app, steps);
}

/// Langer Titel für die Laufschrift im Player (nur `CASSETTO_DEMO=ui`)
const LONG_TITLE: &str =
    "Das Geheimnis der verlorenen Krone und der große Drachenflug über den Nebelwald";

/// `fake`: Quelle ist die simulierte (`CASSETTO_SOURCE=fake`). Nur dann und
/// nur mit der Beispiel-Bibliothek: Der Ablauf schreibt ein Testbild in den
/// Cover-Ordner und ändert kurz die Einstellung „Startseite“ (am Ende beides
/// zurück).
pub fn run_ui_check(app: &Rc<App>, fake: bool) {
    if !fake || !app.db.only_sample_data().unwrap_or(false) {
        log::warn!(
            "UITEST abgelehnt: nur mit CASSETTO_SOURCE=fake und der Beispiel-Bibliothek \
             (schreibt ein Testbild und die Einstellung „Startseite“)"
        );
        return;
    }
    let before = layout_choice(app.lib.borrow().settings.home_layout);
    log::info!("UITEST Ablauf startet");
    let steps: Vec<Step> = vec![
        (1800, Box::new(|a| snapshot(a, "ui-0-home-two-rows"))),
        (2000, Box::new(|a| a.open_figure(0))),
        (4500, Box::new(|a| snapshot(a, "ui-1-figure-sample-covers"))),
        (
            4600,
            Box::new(|a| {
                // so tun, als wären die Cover echte Albencover
                let ui = a.ui();
                let mut h = ui.get_header();
                h.real_covers = true;
                ui.set_header(h);
            }),
        ),
        (5000, Box::new(|a| snapshot(a, "ui-2-figure-real-covers"))),
        (5500, Box::new(|a| a.open_episode(1))),
        (7000, Box::new(|a| snapshot(a, "ui-3-player-short-title"))),
        (
            7500,
            Box::new(|a| {
                let ui = a.ui();
                let mut np = ui.get_now_playing();
                np.title = LONG_TITLE.into();
                // ab hier so, als wäre das Cover ein echtes Albencover
                np.real_cover = true;
                ui.set_now_playing(np);
            }),
        ),
        (
            8000,
            Box::new(|a| snapshot(a, "ui-4-player-long-title-0.5s")),
        ),
        (
            10500,
            Box::new(|a| snapshot(a, "ui-5-player-long-title-3s")),
        ),
        (
            11000,
            Box::new(|a| {
                a.player_back();
                a.figure_back();
                // nur die Anzeige: 5 Figuren → eine Reihe großer Kacheln
                a.lib.borrow_mut().figures.truncate(5);
                a.set_home_figures();
            }),
        ),
        (11800, Box::new(|a| snapshot(a, "ui-6-home-one-row"))),
        (
            12000,
            Box::new(|a| match write_test_photo(&a.covers_dir, TEST_PHOTO) {
                Ok(()) => {
                    if let Some(f) = a.lib.borrow_mut().figures.get_mut(1) {
                        f.ch.image_key = Some(TEST_PHOTO.into());
                    }
                    a.set_home_figures();
                }
                Err(e) => log::warn!("UITEST Testbild nicht geschrieben: {e}"),
            }),
        ),
        (12800, Box::new(|a| snapshot(a, "ui-7-home-one-row-photo"))),
        (13000, Box::new(|a| a.open_settings())),
        (13600, Box::new(|a| snapshot(a, "ui-8-settings-overview"))),
        (13800, Box::new(|a| tap(a, TILE_HOME))),
        (14400, Box::new(|a| snapshot(a, "ui-9-settings-home-page"))),
        (14600, Box::new(|a| tap(a, home_choice(2)))),
        (
            15200,
            Box::new(|a| snapshot(a, "ui-10-settings-two-rows-chosen")),
        ),
        (15400, Box::new(|a| tap(a, CLOSE))),
        (
            16000,
            Box::new(|a| snapshot(a, "ui-11-home-two-rows-5-figures")),
        ),
        (
            16200,
            Box::new(|a| {
                // alle 7 Figuren der Beispiel-Bibliothek, dann „Eine Reihe“
                a.reload_library(None);
                a.settings_home_layout(1);
            }),
        ),
        (
            16800,
            Box::new(|a| snapshot(a, "ui-12-home-one-row-7-figures")),
        ),
        // Weit nach rechts gescrollt, dann zwei Reihen: Kacheln müssen
        // sichtbar sein (Flickable begrenzt content-x nicht selbst)
        (17000, Box::new(|a| a.settings_home_layout(1))),
        (
            17200,
            Box::new(|a| a.ui().invoke_bench_scroll_home(1.0, 300)),
        ),
        (
            17800,
            Box::new(|a| snapshot(a, "ui-13-home-one-row-scrolled-right")),
        ),
        (17900, Box::new(|a| a.settings_home_layout(2))),
        (
            18300,
            Box::new(|a| snapshot(a, "ui-14-home-two-rows-after-setting")),
        ),
        // dasselbe über neue Figuren (5 → 7), während der Folgen-Ebene
        // (dort scrollt das Neuladen die Startseite nicht)
        (
            18400,
            Box::new(|a| {
                a.settings_home_layout(0);
                a.lib.borrow_mut().figures.truncate(5);
                a.set_home_figures();
            }),
        ),
        (
            18600,
            Box::new(|a| a.ui().invoke_bench_scroll_home(1.0, 300)),
        ),
        (
            19200,
            Box::new(|a| snapshot(a, "ui-15-home-5-scrolled-right")),
        ),
        (
            19300,
            Box::new(|a| {
                a.open_figure(0);
                a.reload_library(None);
            }),
        ),
        (19800, Box::new(|a| a.figure_back())),
        (
            20200,
            Box::new(|a| snapshot(a, "ui-16-home-7-after-reload")),
        ),
        // Pill mit echtem Cover (wie oben: Cover als echtes Albencover),
        // Startseite und Folgen-Ebene. Damit es sich vom Verlauf unterscheidet:
        // Cover-Datei der laufenden Folge kurz durch das Testmuster ersetzen
        // (am Ende gelöscht; Beispiel-Cover entstehen dann neu)
        (
            20250,
            Box::new(|a| {
                if let Some(file) = playing_cover_file(a)
                    && write_test_pattern(&a.covers_dir, &file, &[236]).is_ok()
                {
                    a.state.borrow_mut().pill = None;
                    a.update_wanted();
                }
            }),
        ),
        (20400, Box::new(force_real_cover)),
        (20500, Box::new(|a| snapshot(a, "ui-17-home-pill-cover"))),
        (
            20600,
            Box::new(|a| {
                a.open_figure(0);
                force_real_cover(a);
            }),
        ),
        (21000, Box::new(|a| snapshot(a, "ui-18-figure-pill-cover"))),
        // Bild der Figur im Kopf der Folgen-Ebene und im Player
        (
            21100,
            Box::new(|a| {
                if let Some(f) = a.lib.borrow_mut().figures.get_mut(0) {
                    f.ch.image_key = Some(TEST_PHOTO.into());
                }
                a.open_figure(0);
                force_real_cover(a);
            }),
        ),
        (
            21500,
            Box::new(|a| snapshot(a, "ui-19-figure-header-photo")),
        ),
        (
            21600,
            Box::new(|a| {
                a.show_player();
                force_real_cover(a);
            }),
        ),
        (22200, Box::new(|a| snapshot(a, "ui-20-player-photo"))),
        (
            22300,
            Box::new(|a| {
                a.player_back();
                a.figure_back();
            }),
        ),
        (
            22600,
            Box::new(move |a| {
                a.settings_home_layout(before);
                if let Some(file) = playing_cover_file(a) {
                    let _ = std::fs::remove_file(a.covers_dir.join(format!("{file}_236.png")));
                }
                for px in [262, 480] {
                    let _ =
                        std::fs::remove_file(a.covers_dir.join(format!("{TEST_PHOTO}_{px}.png")));
                }
                log::info!(
                    "UITEST Startseite wieder {:?}, Testbild entfernt",
                    a.lib.borrow().settings.home_layout
                );
            }),
        ),
        (
            22800,
            Box::new(|_| {
                log::info!("UITEST Ende");
                let _ = slint::quit_event_loop();
            }),
        ),
    ];
    schedule(app, steps);
}

/// `cover_key` der laufenden Folge (Dateiname im Cover-Ordner ohne Größe)
fn playing_cover_file(a: &App) -> Option<String> {
    let id = a.state.borrow().now_playing?;
    let lib = a.lib.borrow();
    let (fi, i) = lib.locate(id)?;
    lib.episode(fi, i)?.cover_key.clone()
}

/// „Läuft gerade“ so zeigen, als wäre das Cover ein echtes Albencover
/// (Beispiel-Cover zeigen sonst Verlauf und Nummer).
fn force_real_cover(a: &App) {
    let ui = a.ui();
    let mut np = ui.get_now_playing();
    log::info!(
        "UITEST Pill: Cover {} ({} px), Player-Cover {}",
        if np.has_pill_cover { "da" } else { "fehlt" },
        np.pill_cover.size().width,
        if np.has_cover { "da" } else { "fehlt" },
    );
    np.real_cover = true;
    ui.set_now_playing(np);
}

/// Schlüssel des Testbilds (nur `CASSETTO_DEMO=ui`, am Ende gelöscht)
const TEST_PHOTO: &str = "demo-foto";

fn layout_choice(l: cassetto_library::settings::HomeLayout) -> i32 {
    use cassetto_library::settings::HomeLayout;
    match l {
        HomeLayout::Auto => 0,
        HomeLayout::OneRow => 1,
        HomeLayout::TwoRows => 2,
    }
}

/// Testbild als Figurenbild (wie vom Import: `<key>_262.png` und
/// `<key>_480.png`): feine Streifen und Kreise, an denen Unschärfe durch
/// Hochskalieren sofort auffällt.
fn write_test_photo(dir: &std::path::Path, key: &str) -> image::ImageResult<()> {
    write_test_pattern(dir, key, &[262, 480])
}

/// Testmuster als `<key>_<px>.png` je Größe.
fn write_test_pattern(dir: &std::path::Path, key: &str, sizes: &[u32]) -> image::ImageResult<()> {
    std::fs::create_dir_all(dir)?;
    for &px in sizes {
        let s = px as f32;
        let img = image::RgbImage::from_fn(px, px, |x, y| {
            let (u, v) = (x as f32 / s, y as f32 / s);
            let d = ((u - 0.5).powi(2) + (v - 0.4).powi(2)).sqrt();
            let ring = ((d * 40.0) as u32).is_multiple_of(2);
            let stripe = ((x + y) / (px / 60).max(1)).is_multiple_of(2);
            let base = [(40.0 + 160.0 * u) as u8, (70.0 + 120.0 * v) as u8, 150];
            if d < 0.3 && ring {
                image::Rgb([250, 220, 90])
            } else if d >= 0.3 && stripe {
                image::Rgb([base[0] / 2, base[1] / 2, base[2] / 2])
            } else {
                image::Rgb(base)
            }
        });
        img.save(dir.join(format!("{key}_{px}.png")))?;
    }
    Ok(())
}

fn report(a: &App, what: &str) {
    let ui = a.ui();
    let p = ui.get_player();
    let s = a.state.borrow().snapshot.clone();
    let (phase, track, pos) = s
        .map(|s| {
            (
                format!("{:?}", s.phase),
                s.track_index + 1,
                s.position_ms / 1000,
            )
        })
        .unwrap_or_else(|| ("-".into(), 0, 0));
    let bl = a
        .backlight
        .borrow()
        .as_ref()
        .map(|b| b.describe())
        .unwrap_or_else(|| "keine Beleuchtung".into());
    log::info!(
        "P2TEST {what}: Seite={} Phase={phase} playing={} Kapitel={track} Position={pos}s Anzeige=„{}“ ap=„{}“ asleep={} Lautstärke={:?} {bl}",
        ui.get_page(),
        ui.get_playing(),
        p.chapter_text,
        p.ap_text,
        ui.get_asleep(),
        a.volume.state().target(),
    );
}

fn report4(a: &App, what: &str) {
    let ui = a.ui();
    let st = a.system.as_ref().map(|s| s.state()).unwrap_or_default();
    let v = ui.get_settings();
    log::info!(
        "P4TEST {what}: offen={} Seite={} Lautstärke-Stufe={} WLAN=„{}“ gespeichert={} BT=„{}“ BT-Geräte={} Suche={} Einrichtung={:?} Hotspot={}",
        ui.get_settings_open(),
        v.page,
        ui.get_volume(),
        v.wifi_sub,
        st.wifi.saved.len(),
        v.bt_sub,
        st.bt.devices.len(),
        st.bt.scanning,
        st.setup.phase,
        st.wifi.link.hotspot,
    );
}

/// Logo der Startseite (Topbar: links 44 px Rand, Höhe 116 px; Halte-Fläche
/// x 0..230, `Theme.logo-hold`)
const LOGO: (f32, f32) = (44.0 + 60.0, 58.0);
/// Einstellungen (settings.slint): Kacheln 277 × 240 ab (44, 150), Abstand
/// 28, 4 Spalten × 2 Reihen
const fn tile(col: u8, row: u8) -> (f32, f32) {
    (
        44.0 + col as f32 * 305.0 + 138.5,
        150.0 + row as f32 * 268.0 + 120.0,
    )
}
const TILE_WIFI: (f32, f32) = tile(0, 0);
const TILE_BT: (f32, f32) = tile(1, 0);
const TILE_PAIR: (f32, f32) = tile(2, 0);
const TILE_INFO: (f32, f32) = tile(3, 0);
const TILE_RESTART: (f32, f32) = tile(0, 1);
const TILE_HOME: (f32, f32) = tile(1, 1);
const TILE_LIGHT: (f32, f32) = tile(2, 1);

/// Wahl `i` auf der Seite „Startseite“ (Liste ab x 44, y 140 + 44, Zeilen
/// 108 hoch, Abstand 16)
fn home_choice(i: u8) -> (f32, f32) {
    (44.0 + 380.0, 184.0 + i as f32 * 124.0 + 54.0)
}
/// Zurück und ✕ im Kopf (Theme.top-y = 12, mittig in der Topbar)
const BACK: (f32, f32) = (44.0 + 46.0, 12.0 + 46.0);
const CLOSE: (f32, f32) = (1280.0 - 44.0 - 46.0, 12.0 + 46.0);
/// große Taste rechts (Neues Netz / Suchen)
const SIDE_BUTTON: (f32, f32) = (844.0 + 196.0, 140.0 + 44.0 + 60.0);

fn tap(a: &App, p: (f32, f32)) {
    touch(a, p.0, p.1, true);
}

pub fn run_settings_test(app: &Rc<App>) {
    let hotspot = std::env::var_os("CASSETTO_DEMO_HOTSPOT").is_some()
        || app
            .system
            .as_ref()
            .is_some_and(|s| s.backend() == cassetto_system::Backend::Fake);
    log::info!("P4TEST Ablauf startet (Hotspot: {hotspot})");
    let mut steps: Vec<Step> = vec![
        (1500, Box::new(|a| report4(a, "Start"))),
        (
            2000,
            Box::new(|a| {
                // Finger aufs Logo, nicht loslassen
                touch(a, LOGO.0, LOGO.1, false);
            }),
        ),
        (3000, Box::new(|a| report4(a, "1 s gehalten (noch zu)"))),
        (5300, Box::new(|a| report4(a, "3 s gehalten (offen)"))),
        (
            5600,
            Box::new(|a| {
                release_touch(a, LOGO.0, LOGO.1);
            }),
        ),
        (
            6200,
            Box::new(|a| {
                report4(a, "losgelassen");
                snapshot(a, "p4-1-settings");
            }),
        ),
        (6500, Box::new(|a| tap(a, TILE_WIFI))),
        (
            7500,
            Box::new(|a| {
                report4(a, "WLAN");
                snapshot(a, "p4-2-wifi");
            }),
        ),
        (8000, Box::new(|a| tap(a, BACK))),
        (8500, Box::new(|a| tap(a, TILE_BT))),
        (9000, Box::new(|a| tap(a, SIDE_BUTTON))),
        (
            10000,
            Box::new(|a| {
                report4(a, "Bluetooth-Suche läuft");
                snapshot(a, "p4-3-bt-scanning");
            }),
        ),
        (
            22000,
            Box::new(|a| {
                report4(a, "Bluetooth nach 12 s Suche");
                if let Some(s) = &a.system {
                    for d in &s.state().bt.devices {
                        log::info!(
                            "P4TEST BT-Gerät: {} „{}“ audio={} gekoppelt={} rssi={:?}",
                            d.address,
                            d.name,
                            d.audio,
                            d.paired,
                            d.rssi
                        );
                    }
                }
                snapshot(a, "p4-4-bt-found");
            }),
        ),
        (22500, Box::new(|a| tap(a, BACK))),
        (23000, Box::new(|a| tap(a, TILE_INFO))),
        (
            24000,
            Box::new(|a| {
                report4(a, "Info");
                snapshot(a, "p4-5-info");
            }),
        ),
        (24500, Box::new(|a| tap(a, BACK))),
        (25000, Box::new(|a| tap(a, TILE_PAIR))),
        (
            26000,
            Box::new(|a| {
                report4(a, "Kopplungscode");
                snapshot(a, "p4-6-pair-code");
            }),
        ),
        // Code wegtippen (PairOverlay: Antippen schließt)
        (26500, Box::new(|a| tap(a, (640.0, 40.0)))),
        // nur EINMAL: fragt nach, startet nicht neu
        (27500, Box::new(|a| tap(a, TILE_RESTART))),
        (
            28000,
            Box::new(|a| {
                report4(a, "Neu starten einmal getippt (Nachfrage)");
                snapshot(a, "p4-7-restart-armed");
            }),
        ),
        (
            33000,
            Box::new(|a| {
                report4(a, "Nachfrage abgelaufen");
            }),
        ),
    ];
    let mut t = 33500;
    if hotspot {
        let hs: Vec<Step> = vec![
            (t, Box::new(|a| tap(a, TILE_WIFI))),
            (t + 800, Box::new(|a| tap(a, SIDE_BUTTON))),
            (
                t + 20_000,
                Box::new(|a| {
                    report4(a, "Hotspot");
                    snapshot(a, "p4-8-hotspot");
                }),
            ),
        ];
        steps.extend(hs);
        t += 20_500;
        if a_fake(app) {
            // Einrichtungsseite simulieren: falsches, dann richtiges Passwort
            steps.push((
                t,
                Box::new(|a| {
                    if let Some(s) = &a.system {
                        s.wifi(cassetto_system::WifiCmd::TestFailNextJoin);
                        let _ = s.portal_connect("Nachbar", "falsch123");
                    }
                }),
            ));
            // zwei Versuche mit Pause (verlorener Handshake), dann Hotspot
            steps.push((
                t + 7000,
                Box::new(|a| {
                    report4(a, "Passwort falsch, Hotspot wieder da");
                    snapshot(a, "p4-9-hotspot-error");
                    if let Some(s) = &a.system {
                        let _ = s.portal_connect("Nachbar", "geheim123");
                    }
                }),
            ));
            steps.push((
                t + 11_000,
                Box::new(|a| {
                    report4(a, "verbunden");
                    snapshot(a, "p4-10-joined");
                }),
            ));
            t += 11_500;
        } else {
            // echtes WLAN: Hotspot bis zum Zeitlimit (CASSETTO_HOTSPOT_S) laufen
            // lassen; danach zurück ins Heimnetz
            let limit = std::env::var("CASSETTO_HOTSPOT_S")
                .ok()
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(60);
            t += limit * 1000 + 30_000;
            steps.push((t - 500, Box::new(|a| report4(a, "nach Zeitlimit"))));
        }
    }
    steps.push((t, Box::new(|a| tap(a, CLOSE))));
    steps.push((
        t + 800,
        Box::new(|a| {
            report4(a, "geschlossen");
            snapshot(a, "p4-11-closed");
            log::info!("P4TEST Ende");
            let _ = slint::quit_event_loop();
        }),
    ));
    schedule(app, steps);
}

/// Lichtlabor (lightlab.slint): Umschalter, Tasten unten, Chips.
const LAB_PILL_EARLY: (f32, f32) = (420.0 + 148.0, 58.0);
const LAB_PILL_WAKE: (f32, f32) = (736.0 + 148.0, 58.0);
const LAB_PREVIEW: (f32, f32) = (348.0 + 140.0, 630.0 + 38.0);
const LAB_RUN: (f32, f32) = (652.0 + 140.0, 630.0 + 38.0);
const LAB_RESET: (f32, f32) = (1180.0 - 100.0, 630.0 + 38.0);

/// Chip `j` der Zeile `row` (Lage aus lightlab.rs, Chips gleich breit, 10 px
/// Abstand).
fn lab_chip(row: crate::lightlab::Param, j: usize) -> (f32, f32) {
    use crate::lightlab::{CHIPS_X, PANEL, ROW_X};
    let w = row.chip_width();
    let (y, h) = row.row_y_h();
    (
        PANEL.0 + ROW_X + CHIPS_X + j as f32 * (w + 10.0) + w / 2.0,
        PANEL.1 + y + h / 2.0,
    )
}

/// Stelle auf der Spur eines Reglers beim Anteil `frac` (0..1).
fn lab_slider_at(row: crate::lightlab::Param, frac: f32) -> (f32, f32) {
    use crate::lightlab::{PANEL, ROW_X, SLIDER_TRACK};
    let (tx, tw, knob) = SLIDER_TRACK;
    let (y, h) = row.row_y_h();
    (
        PANEL.0 + ROW_X + tx + knob / 2.0 + frac * (tw - knob),
        PANEL.1 + y + h / 2.0,
    )
}

/// −/+ neben einem Regler (64 px rund, bei x 182 bzw. 826 in der Zeile)
fn lab_step(row: crate::lightlab::Param, plus: bool) -> (f32, f32) {
    use crate::lightlab::{PANEL, ROW_X};
    let (y, h) = row.row_y_h();
    (
        PANEL.0 + ROW_X + if plus { 826.0 } else { 182.0 } + 32.0,
        PANEL.1 + y + h / 2.0,
    )
}

/// Finger aufsetzen, in Schritten ziehen (jede Stelle zweimal: gleiche
/// Werte dürfen nicht erneut schreiben), loslassen.
fn drag(a: &App, from: (f32, f32), to: (f32, f32), steps: u32) {
    let ui = a.ui();
    touch(a, from.0, from.1, false);
    for i in 1..=steps {
        let f = i as f32 / steps as f32;
        let position = LogicalPosition::new(from.0 + (to.0 - from.0) * f, from.1);
        for _ in 0..2 {
            ui.window()
                .dispatch_event(WindowEvent::PointerMoved { position });
        }
    }
    release_touch(a, to.0, to.1);
}

/// Dateinamen der Formen (ohne Umlaute)
const LAB_SHAPE_FILES: [&str; 6] = [
    "flaeche", "rahmen", "streifen", "verlauf", "punkt", "himmel",
];

fn report_lab(a: &App, what: &str) {
    let ui = a.ui();
    let lab = a.lab.borrow();
    let bl = a
        .backlight
        .borrow()
        .as_ref()
        .map(|b| b.describe())
        .unwrap_or_else(|| "keine Beleuchtung".into());
    let restore = a
        .backlight_restore_file
        .as_ref()
        .map(|f| match std::fs::read_to_string(f) {
            Ok(v) => format!("Datei {}", v.trim()),
            Err(_) => "keine Datei".into(),
        })
        .unwrap_or_else(|| "ohne Datei".into());
    log::info!(
        "LLTEST {what}: Einstellungen={} Seite={} Labor={} Modus={:?} aktiv=„{}“ {} | {bl} (Schreibvorgänge {}) | Wiederherstellen: {restore} | Schlaf={}",
        ui.get_settings_open(),
        ui.get_settings().page,
        lab.open,
        lab.mode,
        crate::lightlab::SLOT_NAMES[lab.active],
        lab.summary(),
        a.dimmer.borrow().writes,
        ui.get_asleep(),
    );
}

/// Gespeicherter Wert `wake_look` in SQLite (Lesen über die Verbindung der
/// Oberfläche; geschrieben hat der Wiedergabe-Thread).
fn stored_look(a: &App) -> Option<String> {
    match a.db.setting(cassetto_library::settings::KEY_WAKE_LOOK) {
        Ok(v) => v,
        Err(e) => {
            log::error!("LLTEST wake_look nicht lesbar: {e}");
            None
        }
    }
}

/// Gespeicherten Wert mit dem Labor vergleichen und loggen.
fn report_stored(a: &App, what: &str) {
    let want = a.lab.borrow().look();
    let raw = stored_look(a);
    let ok = raw
        .as_deref()
        .is_some_and(|v| cassetto_library::settings::WakeLook::parse(v) == want);
    log::info!(
        "LLTEST gespeichert ({what}): {} → {}",
        raw.as_deref().unwrap_or("nichts"),
        if ok {
            "stimmt mit dem Labor überein"
        } else {
            "ABWEICHUNG vom Labor"
        }
    );
}

pub fn run_lightlab_test(app: &Rc<App>) {
    use crate::lightlab::Param;
    log::info!("LLTEST Ablauf startet");
    // Ausgangszustand, am Ende wieder gespeichert (wie `home_layout` im
    // Oberflächen-Check)
    let before = app.lib.borrow().settings.wake_look;
    log::info!(
        "LLTEST gespeichert vorher: {}",
        stored_look(app).unwrap_or_else(|| "nichts (Vorgabe)".into())
    );
    let mut steps: Vec<Step> = vec![
        (1500, Box::new(|a| report_lab(a, "Start"))),
        (2000, Box::new(|a| a.open_settings())),
        (
            2700,
            Box::new(|a| {
                report_lab(a, "Einstellungen offen");
                snapshot(a, "ll-00-settings");
            }),
        ),
        (3000, Box::new(|a| tap(a, TILE_LIGHT))),
        (
            3600,
            Box::new(|a| {
                report_lab(a, "Lichtlabor offen");
                snapshot(a, "ll-01-lab");
            }),
        ),
    ];
    // alle Formen in „Zu früh“ (Rot), dann in „Aufstehen“ (Grün)
    let mut t = 4000;
    for (slot, pill) in [(0usize, LAB_PILL_EARLY), (1, LAB_PILL_WAKE)] {
        steps.push((t, Box::new(move |a| tap(a, pill))));
        t += 400;
        for (j, file) in LAB_SHAPE_FILES.iter().enumerate() {
            steps.push((t, Box::new(move |a| tap(a, lab_chip(Param::Shape, j)))));
            let name = format!(
                "ll-{:02}-{}-{}",
                2 + slot * 6 + j,
                ["zu-frueh", "aufstehen"][slot],
                if j == 5 {
                    ["mond", "sonne"][slot]
                } else {
                    file
                }
            );
            steps.push((
                t + 500,
                Box::new(move |a| {
                    report_lab(a, &name);
                    snapshot(a, &name);
                }),
            ));
            t += 700;
        }
    }
    // t ≈ 13 200
    let rest: Vec<Step> = vec![
        // Atmen (Sonne): zwei Bilder im Abstand von 3 s (halbe Periode)
        (t, Box::new(|a| tap(a, lab_chip(Param::Effect, 1)))),
        (
            t + 400,
            Box::new(|a| {
                report_lab(a, "Atmen");
                snapshot(a, "ll-14-atmen-a");
            }),
        ),
        (t + 3400, Box::new(|a| snapshot(a, "ll-15-atmen-b"))),
        (t + 3600, Box::new(|a| tap(a, lab_chip(Param::Effect, 0)))),
    ];
    steps.extend(rest);
    // Regler (Aufstehen): Stärke auf 70, dann 25 %, Beleuchtung auf 5, dann
    // ~15 ziehen, dann − an der Stärke und + an der Beleuchtung
    t += 3800;
    let sliders: Vec<Step> = vec![
        (
            t,
            Box::new(|a| {
                drag(
                    a,
                    lab_slider_at(Param::Strength, 0.7),
                    lab_slider_at(Param::Strength, 0.25),
                    12,
                )
            }),
        ),
        (
            t + 500,
            Box::new(|a| {
                report_lab(a, "Stärke gezogen");
                snapshot(a, "ll-15a-staerke-gezogen");
            }),
        ),
        (
            t + 700,
            Box::new(|a| {
                drag(
                    a,
                    lab_slider_at(Param::Level, 4.0 / 30.0),
                    lab_slider_at(Param::Level, 14.0 / 30.0),
                    12,
                )
            }),
        ),
        (
            t + 1200,
            Box::new(|a| {
                report_lab(a, "Beleuchtung gezogen");
                snapshot(a, "ll-15b-beleuchtung-gezogen");
            }),
        ),
        (
            t + 1400,
            Box::new(|a| tap(a, lab_step(Param::Strength, false))),
        ),
        (t + 1600, Box::new(|a| tap(a, lab_step(Param::Level, true)))),
        (
            t + 2100,
            Box::new(|a| {
                report_lab(a, "− Stärke, + Beleuchtung");
                snapshot(a, "ll-15c-minus-plus");
            }),
        ),
    ];
    steps.extend(sliders);
    // die folgenden Schritte 2,2 s später als ohne Regler
    t -= 1600;
    let rest: Vec<Step> = vec![
        // Vorschau: nur das Licht, Berührung zeigt die Bedienung wieder
        (t + 4000, Box::new(|a| tap(a, LAB_PREVIEW))),
        (
            t + 4600,
            Box::new(|a| {
                report_lab(a, "Vorschau");
                snapshot(a, "ll-16-vorschau");
            }),
        ),
        // mitten auf einen Chip: darf nur die Bedienung zeigen
        (t + 5000, Box::new(|a| tap(a, lab_chip(Param::Shape, 0)))),
        (
            t + 5500,
            Box::new(|a| {
                report_lab(a, "nach Berührung in der Vorschau (Form unverändert)");
                snapshot(a, "ll-17-nach-vorschau");
            }),
        ),
        // Ablauf: 8 s „Zu früh“, 3 s Übergang, dann „Aufstehen“
        (t + 6000, Box::new(|a| tap(a, LAB_RUN))),
        (
            t + 8000,
            Box::new(|a| {
                report_lab(a, "Ablauf: Zu früh");
                snapshot(a, "ll-18-ablauf-zu-frueh");
            }),
        ),
        (
            t + 15_500,
            Box::new(|a| {
                report_lab(a, "Ablauf: Übergang");
                snapshot(a, "ll-19-ablauf-uebergang");
            }),
        ),
        (
            t + 18_000,
            Box::new(|a| {
                report_lab(a, "Ablauf: Aufstehen");
                snapshot(a, "ll-20-ablauf-aufstehen");
            }),
        ),
        (t + 18_500, Box::new(|a| tap(a, (640.0, 360.0)))),
        (
            t + 19_000,
            Box::new(|a| {
                report_lab(a, "Ablauf beendet");
                snapshot(a, "ll-21-ablauf-beendet");
            }),
        ),
        // Zurück zur Übersicht: Beleuchtung zurück, Datei weg
        (t + 19_500, Box::new(|a| tap(a, BACK))),
        (
            t + 20_000,
            Box::new(|a| {
                report_lab(a, "zurück zur Übersicht");
                snapshot(a, "ll-22-zurueck");
            }),
        ),
        // erneut öffnen: Zustand bleibt (Mond/Sonne aus dem Durchlauf) und
        // steht so in SQLite
        (t + 20_300, Box::new(|a| tap(a, TILE_LIGHT))),
        (
            t + 20_900,
            Box::new(|a| {
                report_lab(a, "wieder geöffnet");
                snapshot(a, "ll-23-wieder-offen");
                report_stored(a, "nach den Änderungen");
            }),
        ),
        // „Standard“ (Aufstehen): erstes Tippen fragt nach, zweites setzt zurück
        (t + 21_200, Box::new(|a| tap(a, LAB_RESET))),
        (
            t + 21_600,
            Box::new(|a| {
                report_lab(a, "Standard einmal getippt (Wirklich?)");
                snapshot(a, "ll-24-standard-wirklich");
            }),
        ),
        (t + 21_900, Box::new(|a| tap(a, LAB_RESET))),
        (
            t + 22_400,
            Box::new(|a| {
                report_lab(a, "Standard bestätigt");
                snapshot(a, "ll-25-standard");
                report_stored(a, "nach Standard");
            }),
        ),
        (t + 22_700, Box::new(|a| tap(a, CLOSE))),
        (
            t + 23_300,
            Box::new(move |a| {
                report_lab(a, "Einstellungen geschlossen");
                snapshot(a, "ll-26-geschlossen");
                a.lab_set_look(&before);
            }),
        ),
        (
            t + 23_900,
            Box::new(move |a| {
                let now = a.lib.borrow().settings.wake_look;
                log::info!(
                    "LLTEST Ausgangszustand {}: {}",
                    if now == before {
                        "wiederhergestellt"
                    } else {
                        "NICHT wiederhergestellt"
                    },
                    stored_look(a).unwrap_or_else(|| "nichts (Vorgabe)".into())
                );
                log::info!("LLTEST Ende");
                let _ = slint::quit_event_loop();
            }),
        ),
    ];
    steps.extend(rest);
    schedule(app, steps);
}

// ---------- Aufstehlicht (CASSETTO_DEMO=wakelight) ----------

/// Montag (Wochentags-Zeit), Uhrzeit `hms`
fn wl_at(hms: &str) -> cassetto_library::wake::LocalTime {
    cassetto_library::wake::LocalTime::parse(&format!("2026-12-07T{hms}")).expect("Testzeit")
}

/// Uhr stellen und Zustand sofort neu bestimmen
fn wl_jump(a: &App, hms: &str) {
    cassetto_library::wake::set_test_clock(wl_at(hms), 1.0);
    a.wake_tick();
}

/// Wie [`wl_jump`], aber Dienstag (Morgen nach dem Start am Montagabend)
fn wl_jump_tue(a: &App, hms: &str) {
    let at =
        cassetto_library::wake::LocalTime::parse(&format!("2026-12-08T{hms}")).expect("Testzeit");
    cassetto_library::wake::set_test_clock(at, 1.0);
    a.wake_tick();
}

fn report_wl(a: &App, what: &str) {
    let ui = a.ui();
    let wk = a.wake.borrow();
    let v = ui.get_wake_light();
    let restore = a
        .backlight_restore_file
        .as_ref()
        .map(|f| match std::fs::read_to_string(f) {
            Ok(v) => format!("Datei {}", v.trim()),
            Err(_) => "keine Datei".into(),
        })
        .unwrap_or_default();
    log::info!(
        "WLTEST {what}: Uhr={} Zustand={:?} Anzeige={:?} Licht.show={} mix={:.2} „{}“ | {} | Wiederherstellen: {restore} | asleep={} Einstellungen={} Seite={} playing={} abgewiesen={}",
        cassetto_library::wake::now_local()
            .map(|n| n.to_string())
            .unwrap_or_default(),
        wk.now.state,
        wk.show,
        v.show,
        v.mix,
        v.until,
        a.backlight
            .borrow()
            .as_ref()
            .map(|b| b.describe())
            .unwrap_or_else(|| "keine Beleuchtung".into()),
        ui.get_asleep(),
        ui.get_settings_open(),
        ui.get_settings().page,
        ui.get_playing(),
        wk.blocked,
    );
    log::info!(
        "WLTEST   Player={:?} dunkel={}",
        a.state.borrow().snapshot.as_ref().map(|s| s.phase),
        wk.dark
    );
}

/// Prüfung mit eindeutiger Zeile (`richtig` bzw. `FEHLER`)
fn wl_check(ok: bool, what: &str) {
    if ok {
        log::info!("WLTEST richtig: {what}");
    } else {
        log::error!("WLTEST FEHLER: {what}");
    }
}

fn wl_bl(a: &App) -> String {
    a.backlight
        .borrow()
        .as_ref()
        .map(|b| b.describe())
        .unwrap_or_default()
}

fn real_playing(a: &App) -> bool {
    a.state
        .borrow()
        .snapshot
        .as_ref()
        .is_some_and(|s| s.is_playing())
}

/// Kachel „Aufstehlicht“ und −/+ der Uhrzeit wochentags (Seite
/// „Aufstehlicht einstellen“, settings.slint `TimeCard` ab (44, 132), Knöpfe
/// 108 px bei x 28 bzw. rechts, y 72)
const TILE_WAKE: (f32, f32) = tile(3, 1);
const WAKE_MINUS: (f32, f32) = (44.0 + 28.0 + 54.0, 132.0 + 72.0 + 54.0);
const WAKE_PLUS: (f32, f32) = (44.0 + 584.0 - 28.0 - 54.0, 132.0 + 72.0 + 54.0);
/// Seite Aufstehlicht: „Ohne Hörbuch“ bzw. „Start zurücknehmen“ (584 × 196
/// bzw. ganze Breite ab (44, 412)), „Mit Hörbuch …“ (rechts daneben) und
/// „Einstellungen“ (292 × 92 rechts in der Karte ab (44, 132), 1192 × 200)
const WAKE_START: (f32, f32) = (44.0 + 292.0, 412.0 + 98.0);
const WAKE_BOOK: (f32, f32) = (1280.0 - 44.0 - 292.0, 412.0 + 98.0);
const WAKE_SETUP: (f32, f32) = (44.0 + 1192.0 - 32.0 - 146.0, 132.0 + 100.0);
const CENTER: (f32, f32) = (640.0, 400.0);

pub fn run_wakelight_test(app: &Rc<App>) {
    use crate::wakelight::Show;
    use cassetto_library::settings::{WakePatch, WakeSettings};
    // Eigener Test-Ordner Pflicht: Der Ablauf verstellt Einstellungen; wird
    // er abgebrochen, blieben Testwerte sonst in der echten Datenbank.
    // (Einfacher und sicherer als Ausgangswerte in eine Datei zu sichern und
    // beim nächsten Start zurückzuschreiben.)
    if std::env::var_os("CASSETTO_APP_DIR").is_none() {
        log::error!(
            "WLTEST nur mit eigenem Test-Ordner: CASSETTO_APP_DIR=/tmp/… setzen (der Ablauf verstellt Einstellungen)"
        );
        schedule(
            app,
            vec![(
                100,
                Box::new(|_| {
                    let _ = slint::quit_event_loop();
                }),
            )],
        );
        return;
    }
    let before: WakeSettings = app.lib.borrow().settings.wake;
    let sleep_before = app.sleep.borrow().timeout_ms();
    // Einschlafhörbuch: Wahl, Nacht-Zustand und Liste von vorher (ein
    // zweiter Lauf im selben Test-Ordner beginnt wie der erste)
    let night_before = NightBefore::read(app);
    let restore = move |a: &App| {
        night_before.restore(a);
        a.wake_change(WakePatch {
            enabled: Some(before.enabled),
            time: Some(before.time),
            weekend_time: Some(before.weekend_time),
            red_minutes: Some(before.red_minutes),
            green_minutes: Some(before.green_minutes),
            skip: Some(before.skip),
            start: Some(before.start),
        });
        a.sleep.borrow_mut().set_timeout_ms(sleep_before);
    };
    let finish = move |a: &App| {
        let now = a.lib.borrow().settings.wake;
        let stored = |k: &str| a.db.setting(k).ok().flatten().unwrap_or_default();
        log::info!(
            "WLTEST Ausgangszustand {}: wake_enabled={:?} wake_time={:?} wake_red_minutes={:?}",
            if now == before {
                "wiederhergestellt"
            } else {
                "NICHT wiederhergestellt"
            },
            stored(cassetto_library::settings::KEY_WAKE_ENABLED),
            stored(cassetto_library::settings::KEY_WAKE_TIME),
            stored(cassetto_library::settings::KEY_WAKE_RED_MINUTES),
        );
        let n = |k: &str| a.db.setting(k).ok().flatten().unwrap_or_default();
        log::info!(
            "WLTEST Einschlafhörbuch zurückgesetzt: sleep_episode={:?} sleep_stop={:?} sleep_session={:?} Liste={}",
            n(cassetto_library::settings::KEY_SLEEP_EPISODE),
            n(cassetto_library::settings::KEY_SLEEP_STOP),
            n(cassetto_library::settings::KEY_SLEEP_SESSION),
            a.db.sleep_items().map(|l| l.len()).unwrap_or(0),
        );
        log::info!("WLTEST Ende");
        let _ = slint::quit_event_loop();
    };
    let synced = cassetto_library::wake::time_synced();
    log::info!(
        "WLTEST Ablauf startet (Uhrzeit {}; vorher {:?})",
        if synced { "sicher" } else { "NICHT sicher" },
        before
    );
    let setup = |a: &App| {
        cassetto_library::wake::set_test_clock(wl_at("06:29:57"), 1.0);
        a.wake_change(WakePatch {
            enabled: Some(true),
            time: Some(7 * 60),
            weekend_time: Some(8 * 60),
            red_minutes: Some(30),
            green_minutes: Some(15),
            skip: Some(None),
            start: Some(None),
        });
    };
    if !synced {
        // Ohne sichere Uhrzeit: im Rot-Fenster kein Licht, keine Sperre
        schedule(
            app,
            vec![
                (1000, Box::new(setup)),
                (
                    1500,
                    Box::new(|a| {
                        wl_jump(a, "06:40:00");
                        let locked = a.playback_locked("Play (Test)");
                        report_wl(a, "ohne sichere Uhrzeit, 06:40");
                        log::info!(
                            "WLTEST {}",
                            if a.wake.borrow().show == crate::wakelight::Show::None && !locked {
                                "kein Licht und keine Sperre ohne sichere Uhrzeit – richtig"
                            } else {
                                "FEHLER: Licht oder Sperre ohne sichere Uhrzeit"
                            }
                        );
                        snapshot(a, "wl-0-ohne-uhrzeit");
                    }),
                ),
                (2500, Box::new(restore)),
                (3000, Box::new(finish)),
            ],
        );
        return;
    }
    let steps: Vec<Step> = vec![
        (1000, Box::new(setup)),
        (
            1500,
            Box::new(|a| {
                a.wake_tick();
                report_wl(a, "1 vor Rot (06:29:5x, normale Oberfläche)");
                snapshot(a, "wl-1-vor-rot");
            }),
        ),
        (
            2000,
            Box::new(|a| {
                // vor Rot erlaubt: Folge läuft schon, wenn Rot beginnt
                a.open_figure(0);
                a.open_episode(1);
                report_wl(a, "1b Folge 1 vor Rot gestartet");
            }),
        ),
        (
            4200,
            Box::new(|a| {
                // Uhr läuft weiter über 06:30:00; Takt sofort statt nach 15 s
                a.wake_tick();
                report_wl(a, "2 Rot beginnt (Licht, Folge läuft weiter)");
            }),
        ),
        (4800, Box::new(|a| snapshot(a, "wl-2-rot"))),
        (
            5000,
            Box::new(|a| {
                // Wiedergabe-Sperre: andere Folge öffnen
                let before = a.wake.borrow().blocked;
                a.open_episode(2);
                report_wl(a, "3 andere Folge im Rot versucht");
                wl_check(
                    a.wake.borrow().blocked == before + 1,
                    "Folge öffnen im Rot abgewiesen",
                );
                // Nur Test: Licht kurz ausblenden, damit der echte Play-Knopf
                // erreichbar ist (am Gerät liegt das Licht darüber; geprüft
                // wird der Weg über player.slint mit Umschalten von `playing`)
                a.show_player();
                a.ui().set_wake_light(crate::WakeView::default());
                log::info!(
                    "WLTEST Play-Knopf (läuft: {}) – Licht für den Test ausgeblendet",
                    real_playing(a)
                );
                tap(a, PLAY);
            }),
        ),
        (
            5600,
            Box::new(|a| {
                report_wl(a, "3b Play-Knopf bei laufender Folge (Pause)");
                wl_check(
                    !real_playing(a) && !a.ui().get_playing(),
                    "Pause im Rot über den Knopf erlaubt",
                );
                a.wake.borrow_mut().blocked = 0;
                tap(a, PLAY);
            }),
        ),
        (
            6200,
            Box::new(|a| {
                report_wl(a, "3c Play-Knopf bei pausierter Folge (Start)");
                wl_check(
                    a.wake.borrow().blocked == 1 && !real_playing(a) && !a.ui().get_playing(),
                    "Start im Rot über den Knopf abgewiesen, Knopf zeigt wieder Play",
                );
                snapshot(a, "wl-2b-play-abgewiesen");
                // Licht wieder zeigen (Ansicht wird neu gesetzt)
                a.wake_tick();
            }),
        ),
        (7000, Box::new(|a| tap(a, CENTER))),
        (
            7600,
            Box::new(|a| {
                report_wl(a, "4 Tippen → Hinweis");
                snapshot(a, "wl-3-hinweis");
            }),
        ),
        (
            17_800,
            Box::new(|a| {
                report_wl(a, "5 10 s später → wieder Licht");
                snapshot(a, "wl-4-licht-nach-hinweis");
            }),
        ),
        // oben links (früher der Ausweg) öffnet im Rot nichts mehr; Rot
        // endet nur nach 5 s Halten (Abschnitt `wl-40` am Schluss)
        (18_000, Box::new(|a| touch(a, LOGO.0, LOGO.1, false))),
        (
            21_400,
            Box::new(|a| {
                report_wl(a, "6 oben links 3,4 s gehalten");
                wl_check(
                    !a.ui().get_settings_open()
                        && a.wake.borrow().show == Show::Light
                        && a.wake.borrow().now.state == cassetto_library::wake::WakeState::Red,
                    "oben links 3,4 s gehalten: Einstellungen bleiben zu, Rot bleibt",
                );
                release_touch(a, LOGO.0, LOGO.1);
            }),
        ),
        (
            21_600,
            Box::new(|a| {
                // Rest wie bisher mit offenen Einstellungen (direkt geöffnet)
                a.open_settings();
            }),
        ),
        (
            21_900,
            Box::new(|a| {
                report_wl(a, "7 Einstellungen direkt geöffnet");
                snapshot(a, "wl-5-einstellungen");
            }),
        ),
        (22_200, Box::new(|a| tap(a, TILE_WAKE))),
        (
            23_000,
            Box::new(|a| {
                report_wl(a, "8 Kachel Aufstehlicht");
                snapshot(a, "wl-6-seite");
            }),
        ),
        (23_150, Box::new(|a| tap(a, WAKE_SETUP))),
        (
            23_300,
            Box::new(|a| {
                wl_check(
                    a.ui().get_settings().page == 9,
                    "„Einstellungen“ öffnet „Aufstehlicht einstellen“",
                );
                snapshot(a, "wl-6b-einstellen");
            }),
        ),
        (23_400, Box::new(|a| tap(a, WAKE_PLUS))),
        (
            23_900,
            Box::new(|a| {
                log::info!(
                    "WLTEST 9 + getippt: wochentags {}",
                    a.ui().get_settings().wake_time
                );
                snapshot(a, "wl-7-seite-plus");
            }),
        ),
        (24_200, Box::new(|a| tap(a, WAKE_MINUS))),
        (
            24_700,
            Box::new(|a| {
                log::info!(
                    "WLTEST 10 − getippt: wochentags {} (gespeichert: {:?})",
                    a.ui().get_settings().wake_time,
                    a.db.setting(cassetto_library::settings::KEY_WAKE_TIME)
                        .ok()
                        .flatten()
                );
            }),
        ),
        (25_000, Box::new(|a| tap(a, CLOSE))),
        (
            25_600,
            Box::new(|a| {
                report_wl(a, "11 Einstellungen geschlossen → wieder Rot");
                snapshot(a, "wl-8-zurueck-rot");
            }),
        ),
        (
            26_000,
            Box::new(|a| {
                // Schließen per Zeitablauf (sonst 180 s) läuft über den
                // Takt des Display-Schlafs: früher Absturz (doppelte Ausleihe)
                a.open_settings();
                a.menu
                    .borrow_mut()
                    .set_idle_close(Some(Duration::from_secs(2)));
                report_wl(a, "11b Einstellungen offen, Zeitraffer: Schließen nach 2 s");
            }),
        ),
        (
            29_600,
            Box::new(|a| {
                report_wl(a, "11c Einstellungen per Zeitablauf geschlossen");
                wl_check(
                    !a.ui().get_settings_open() && a.wake.borrow().show == Show::Light,
                    "Schließen per Zeitablauf im Rot: kein Absturz, wieder Rot",
                );
                snapshot(a, "wl-8b-zeitablauf-rot");
                a.menu.borrow_mut().set_idle_close(None);
            }),
        ),
        (
            30_000,
            Box::new(|a| {
                wl_jump(a, "07:02:30");
                report_wl(a, "12 Übergang (Mitte)");
            }),
        ),
        (30_500, Box::new(|a| snapshot(a, "wl-9-uebergang"))),
        (
            31_000,
            Box::new(|a| {
                wl_jump(a, "07:05:10");
                report_wl(a, "13 Grün (Licht bleibt)");
            }),
        ),
        (31_600, Box::new(|a| snapshot(a, "wl-10-gruen"))),
        // kurz oben links tippen (früher das Halten für die Eltern)
        (32_000, Box::new(|a| tap(a, LOGO))),
        (
            32_600,
            Box::new(|a| {
                report_wl(a, "14 kurz oben links getippt im Grün → Oberfläche");
                snapshot(a, "wl-11-oberflaeche");
            }),
        ),
        (
            35_600,
            Box::new(|a| {
                report_wl(a, "14b 3,6 s nach dem kurzen Tippen");
                wl_check(
                    !a.ui().get_settings_open(),
                    "kurzes Tippen oben links öffnet die Einstellungen nicht",
                );
                // „2 min Ruhe“ im Zeitraffer: Display-Schlaf nach 4 s
                a.sleep.borrow_mut().set_timeout_ms(4000);
                log::info!("WLTEST Zeitraffer: Display-Schlaf nach 4 s statt 2 min");
            }),
        ),
        (
            42_000,
            Box::new(|a| {
                report_wl(a, "15 Ruhe → Grün-Licht statt Schwarz");
                snapshot(a, "wl-12-gruen-nach-ruhe");
            }),
        ),
        (
            43_000,
            Box::new(|a| {
                wl_jump(a, "07:15:05");
                report_wl(a, "16 Grün-Ende → Display schläft, Beleuchtung aus");
                snapshot(a, "wl-13-schlaf");
            }),
        ),
        (
            44_000,
            Box::new(|a| {
                // Vorschau aus der Eltern-App (aus dem Schlaf)
                a.wake_preview();
                report_wl(a, "17 Vorschau startet (Zu früh)");
            }),
        ),
        (
            46_000,
            Box::new(|a| {
                // zweimal gedrückt: von vorn, danach trotzdem zurück in den Schlaf
                a.wake_preview();
                report_wl(a, "17b Vorschau erneut (von vorn)");
            }),
        ),
        (
            55_500,
            Box::new(|a| {
                report_wl(a, "18 Vorschau Übergang");
                snapshot(a, "wl-14-vorschau-uebergang");
            }),
        ),
        (
            59_800,
            Box::new(|a| {
                report_wl(a, "19 Vorschau vorbei → wieder Schlaf");
                wl_check(
                    a.wake.borrow().show == Show::None && a.ui().get_asleep(),
                    "doppelte Vorschau endet im Schlaf (Zustand davor)",
                );
            }),
        ),
        (
            60_200,
            Box::new(|a| {
                // Sichern unmöglich (Ordner statt Datei): Rot ohne Licht
                if let Some(f) = &a.backlight_restore_file {
                    let _ = std::fs::create_dir(f);
                }
                log::info!("WLTEST Wiederherstellungs-Datei nicht schreibbar (Ordner)");
                wl_jump(a, "06:45:00");
                report_wl(a, "20 Rot ohne gesicherte Beleuchtung");
                wl_check(
                    a.wake.borrow().dark
                        && a.ui().get_wake_light().show == 3
                        && wl_bl(a).starts_with("bl_power=1"),
                    "nicht gesichert: dunkel, Beleuchtung aus, Sperre bleibt",
                );
                wl_check(a.playback_locked("Play (Test)"), "Sperre im Dunkeln");
            }),
        ),
        (60_600, Box::new(|a| snapshot(a, "wl-15-dunkel"))),
        (61_000, Box::new(|a| tap(a, CENTER))),
        (
            61_500,
            Box::new(|a| {
                report_wl(a, "21 Tippen im Dunkeln → Hinweis in der jetzigen Stufe");
                wl_check(
                    a.wake.borrow().show == Show::Hint && wl_bl(a).starts_with("bl_power=0"),
                    "Hinweis mit eingeschalteter Beleuchtung",
                );
                snapshot(a, "wl-16-dunkel-hinweis");
            }),
        ),
        (
            62_000,
            Box::new(|a| {
                wl_jump(a, "07:15:05");
                if let Some(f) = &a.backlight_restore_file {
                    let _ = std::fs::remove_dir(f);
                }
                report_wl(a, "22 Fenster zu Ende → Schlaf");
            }),
        ),
        // Start von Hand: „Ab Start“, Mo 20:00 → Rot bis Di 07:00
        (
            62_400,
            Box::new(|a| {
                a.wake_change(WakePatch {
                    red_minutes: Some(0),
                    ..WakePatch::default()
                });
                a.sleep.borrow_mut().set_timeout_ms(600_000);
                wl_jump(a, "20:00:00");
                a.wake();
                // weckender Finger losgelassen (sonst schluckt die Sperre das
                // nächste Tippen)
                a.ui().set_wake_guard(false);
                a.ui().set_page(0);
                report_wl(a, "23 Mo 20:00, Ab Start, nicht gestartet");
                wl_check(
                    a.wake.borrow().show == Show::None && !a.playback_locked("Play (Test)"),
                    "ohne Start kein Rot",
                );
            }),
        ),
        (
            62_450,
            Box::new(|a| {
                snapshot(a, "wl-17-startseite");
                // kurz tippen wie ein Finger (150 ms), nicht in einem Durchlauf
                touch(a, LOGO.0, LOGO.1, false);
            }),
        ),
        (62_600, Box::new(|a| release_touch(a, LOGO.0, LOGO.1))),
        (
            62_800,
            Box::new(|a| {
                wl_check(
                    !a.ui().get_settings_open() && a.ui().get_toast_text().is_empty(),
                    "kurzes Tippen aufs Logo öffnet nichts, ohne Hinweis (kindersicher)",
                );
            }),
        ),
        // zweimal schnell tippen: Display aus (wie nach 2 min ohne Berührung)
        (63_400, Box::new(|a| touch(a, LOGO.0, LOGO.1, false))),
        (63_520, Box::new(|a| release_touch(a, LOGO.0, LOGO.1))),
        (63_700, Box::new(|a| touch(a, LOGO.0, LOGO.1, false))),
        (63_800, Box::new(|a| release_touch(a, LOGO.0, LOGO.1))),
        (
            64_400,
            Box::new(|a| {
                report_wl(a, "23b Logo doppelt getippt");
                wl_check(
                    a.sleep.borrow().asleep() && a.ui().get_asleep() && !a.ui().get_settings_open(),
                    "Logo doppelt getippt: Display aus, Einstellungen zu",
                );
                snapshot(a, "wl-17b-doppeltipp-aus");
                a.wake();
                a.ui().set_wake_guard(false);
            }),
        ),
        (
            64_800,
            Box::new(|a| {
                wl_check(
                    !a.sleep.borrow().asleep() && !a.ui().get_asleep(),
                    "Berührung weckt nach dem Doppeltippen wie sonst",
                );
            }),
        ),
        (
            66_200,
            Box::new(|a| {
                // länger als das Halten: kein Timer vom kurzen Tippen übrig
                wl_check(
                    !a.ui().get_settings_open(),
                    "3,6 s nach dem kurzen Tippen noch zu",
                );
                touch(a, LOGO.0, LOGO.1, false);
            }),
        ),
        (
            67_200,
            Box::new(|a| {
                wl_check(!a.ui().get_settings_open(), "Logo 1 s gehalten: noch zu");
            }),
        ),
        (69_400, Box::new(|a| release_touch(a, LOGO.0, LOGO.1))),
        (
            69_700,
            Box::new(|a| {
                report_wl(a, "24 Logo 3 s gehalten → Übersicht");
                wl_check(
                    a.ui().get_settings_open() && a.ui().get_settings().page == 0,
                    "Logo öffnet die Übersicht der Einstellungen",
                );
                tap(a, TILE_WAKE);
            }),
        ),
        (
            70_100,
            Box::new(|a| {
                let v = a.ui().get_settings();
                wl_check(
                    v.page == 7
                        && v.wake_can_start
                        && v.wake_start_title == "Ohne Hörbuch"
                        && v.wake_start_sub == "Rot bis 07:00, dann Grün",
                    "Kachel Aufstehlicht: Start möglich („Ohne Hörbuch“)",
                );
                snapshot(a, "wl-18-seite-start");
                tap(a, WAKE_START);
            }),
        ),
        (
            70_500,
            Box::new(|a| {
                report_wl(a, "25 Ohne Hörbuch → Einstellungen zu, Rot");
                wl_check(
                    !a.ui().get_settings_open()
                        && a.wake.borrow().show == Show::Light
                        && a.wake.borrow().now.state == cassetto_library::wake::WakeState::Red
                        && a.db
                            .setting(cassetto_library::settings::KEY_WAKE_START)
                            .ok()
                            .flatten()
                            .as_deref()
                            == Some("2026-12-08"),
                    "Start: sofort Rot, wake_start = Di gespeichert",
                );
                snapshot(a, "wl-19-gestartet-rot");
                // Eltern: zurück auf die Seite (Halten wie oben geprüft; hier direkt)
                a.open_settings();
                a.settings_page(7);
            }),
        ),
        (
            71_000,
            Box::new(|a| {
                let v = a.ui().get_settings();
                wl_check(
                    v.wake_started && v.wake_start_title == "Start zurücknehmen",
                    "Seite zeigt „Start zurücknehmen“",
                );
                snapshot(a, "wl-20-seite-gestartet");
                tap(a, WAKE_START);
            }),
        ),
        (
            71_500,
            Box::new(|a| {
                report_wl(a, "26 Start zurückgenommen");
                wl_check(
                    a.ui().get_settings_open()
                        && a.lib.borrow().settings.wake.start.is_none()
                        && !a.ui().get_settings().wake_started,
                    "Zurücknehmen: Seite bleibt, kein Start mehr",
                );
                tap(a, BACK);
            }),
        ),
        (
            72_000,
            Box::new(|a| {
                report_wl(a, "27 Zurück → Übersicht");
                wl_check(
                    a.ui().get_settings_open() && a.ui().get_settings().page == 0,
                    "Zurück führt in die Übersicht",
                );
                a.close_settings();
                wl_check(
                    a.wake.borrow().show == Show::None && !a.playback_locked("Play (Test)"),
                    "nach dem Schließen ohne Start kein Rot",
                );
                // erneut auf die Seite (Halten wie oben geprüft; hier direkt)
                a.open_settings();
                a.settings_page(7);
            }),
        ),
        (72_500, Box::new(|a| tap(a, WAKE_START))),
        (
            73_000,
            Box::new(|a| {
                wl_jump_tue(a, "06:59:00");
                report_wl(a, "28 erneut gestartet, Di 06:59");
                wl_check(
                    a.wake.borrow().now.state == cassetto_library::wake::WakeState::Red,
                    "Di 06:59 noch Rot",
                );
                wl_jump_tue(a, "07:02:30");
                report_wl(a, "29 Di 07:02:30 Übergang");
                wl_check(
                    matches!(
                        a.wake.borrow().now.state,
                        cassetto_library::wake::WakeState::Fade(_)
                    ) && a.wake.borrow().show == Show::Light,
                    "zur Aufstehzeit Übergang zu Grün",
                );
            }),
        ),
        (73_400, Box::new(|a| snapshot(a, "wl-21-di-uebergang"))),
        (
            73_800,
            Box::new(|a| {
                wl_jump_tue(a, "07:05:10");
                report_wl(a, "30 Di 07:05 Grün");
                wl_check(
                    a.wake.borrow().now.state == cassetto_library::wake::WakeState::Green,
                    "danach Grün",
                );
                snapshot(a, "wl-22-di-gruen");
            }),
        ),
        (
            74_400,
            Box::new(|a| {
                wl_jump_tue(a, "07:15:05");
                report_wl(a, "31 Grün-Ende → Schlaf");
            }),
        ),
    ];
    let mut steps = steps;
    steps.extend(night_steps(75_000));
    steps.extend(hold_end_steps(HOLD_START));
    steps.push((HOLD_START + HOLD_LEN + 500, Box::new(restore)));
    steps.push((HOLD_START + HOLD_LEN + 1500, Box::new(finish)));
    schedule(app, steps);
}

// ---------- Rot beenden durch Halten (wakelight.rs `END_HOLD`) ----------

/// Mo 06:45 im Rot (Vorlauf 30 min): 5 s irgendwo halten setzt den Morgen aus.
fn hold_end_steps(t0: u64) -> Vec<Step> {
    use crate::wakelight::Show;
    use cassetto_library::settings::WakePatch;
    use cassetto_library::wake::{Date, WakeState};
    let monday = Date::new(2026, 12, 7).expect("Testdatum");
    let red =
        |a: &App| a.wake.borrow().now.state == WakeState::Red && a.wake.borrow().show != Show::None;
    let steps: Vec<Step> = vec![
        (
            0,
            Box::new(|a| {
                if a.ui().get_settings_open() {
                    a.close_settings();
                }
                a.wake_change(WakePatch {
                    enabled: Some(true),
                    red_minutes: Some(30),
                    skip: Some(None),
                    start: Some(None),
                    ..WakePatch::default()
                });
                a.ui().set_page(0);
                wl_jump(a, "06:45:00");
                report_wl(a, "51 Mo 06:45 Rot (vor dem Halten)");
                wl_check(
                    a.wake.borrow().now.state == WakeState::Red
                        && a.wake.borrow().show == Show::Light,
                    "Rot vor dem Halten",
                );
            }),
        ),
        (
            400,
            Box::new(|a| {
                snapshot(a, "wl-40-rot-vor-halten");
                touch(a, CENTER.0, CENTER.1, false);
            }),
        ),
        (
            5_000,
            Box::new(move |a| {
                report_wl(a, "52 4,6 s gehalten");
                wl_check(
                    red(a)
                        && a.lib.borrow().settings.wake.skip.is_none()
                        && !a.ui().get_settings_open(),
                    "4,6 s gehalten: noch Rot, nichts ausgesetzt",
                );
            }),
        ),
        (
            5_800,
            Box::new(move |a| {
                report_wl(a, "53 5,4 s gehalten → Morgen ausgesetzt, Startseite");
                wl_check(
                    a.wake.borrow().show == Show::None
                        && a.wake.borrow().now.state == WakeState::Off
                        && a.lib.borrow().settings.wake.skip == Some(monday)
                        && !a.ui().get_asleep()
                        && !a.ui().get_settings_open()
                        && !a.playback_locked("Play (Test)"),
                    "5 s gehalten: Mo ausgesetzt, Licht weg, Startseite, keine Sperre",
                );
                wl_check(
                    a.db.setting(cassetto_library::settings::KEY_WAKE_SKIP)
                        .ok()
                        .flatten()
                        .is_some_and(|v| v.contains("2026-12-07")),
                    "„Heute aus“ gespeichert (wie Knopf und Eltern-App)",
                );
                snapshot(a, "wl-41-gehalten-startseite");
                release_touch(a, CENTER.0, CENTER.1);
            }),
        ),
        (
            6_300,
            Box::new(|a| {
                report_wl(a, "54 losgelassen");
                wl_check(
                    a.ui().get_page() == 0 && !real_playing(a) && !a.ui().get_settings_open(),
                    "Loslassen nach dem Halten tippt auf der Startseite nichts an",
                );
                // „Wieder an“ (Einstellungen bzw. Eltern-App): Rot zurück
                a.wake_skip();
                report_wl(a, "55 Wieder an");
            }),
        ),
        (
            6_700,
            Box::new(move |a| {
                wl_check(
                    red(a) && a.lib.borrow().settings.wake.skip.is_none(),
                    "„Wieder an“: Rot zurück",
                );
                touch(a, CENTER.0, CENTER.1, false);
            }),
        ),
        (7_700, Box::new(|a| release_touch(a, CENTER.0, CENTER.1))),
        (
            7_900,
            Box::new(|a| {
                report_wl(a, "56 1 s gehalten");
                wl_check(
                    a.wake.borrow().show == Show::Hint
                        && a.lib.borrow().settings.wake.skip.is_none(),
                    "kurz gehalten: Hinweis wie beim Tippen, nichts ausgesetzt",
                );
                snapshot(a, "wl-42-kurz-gehalten-hinweis");
            }),
        ),
    ];
    steps.into_iter().map(|(t, f)| (t0 + t, f)).collect()
}

// ---------- Einschlafhörbuch im Ablauf `wakelight` (night.rs) ----------

/// „Rot starten“ (Gute Nacht: 422 × 132 rechts unten ab y 516)
const NIGHT_START: (f32, f32) = (1280.0 - 44.0 - 211.0, 516.0 + 66.0);
/// Hörbuch `i` (1-basiert wie `night-selected`): 236 px ab (44, 124 + 18),
/// Abstand 20
const fn night_tile(i: u8) -> (f32, f32) {
    (
        44.0 + (i as f32 - 1.0) * 256.0 + 118.0,
        124.0 + 18.0 + 118.0,
    )
}
/// Chip „Stopp nach“ `i` (15, 30, 45, 60, Hörbuchende): ab (44, 548), 112 bzw.
/// 184 breit, Abstand 14
const fn night_chip(i: u8) -> (f32, f32) {
    (44.0 + i as f32 * 126.0 + 56.0, 548.0 + 46.0)
}
/// Abschnitt „Eltern-App“ (ab `t0` der Einschlafhörbuch-Schritte) und seine Länge
const NIGHT_WEB: u64 = 73_800;
const NIGHT_WEB_LEN: u64 = 23_300;
/// Ende der Schritte (danach Einstellungen zurück und Ende)
const NIGHT_END: u64 = 75_000 + NIGHT_WEB + NIGHT_WEB_LEN + 3_700;
/// Abschnitt „Rot beenden durch Halten“ (`hold_end_steps`) und seine Länge
const HOLD_START: u64 = NIGHT_END + 500;
const HOLD_LEN: u64 = 8_000;
/// Schalter „Aufstehlicht“ und „Heute aus“ (Seite „Aufstehlicht einstellen“:
/// 584 × 132 ab y 352, links bzw. rechts)
const WAKE_TOGGLE: (f32, f32) = (44.0 + 292.0, 352.0 + 66.0);
const WAKE_SKIP: (f32, f32) = (1280.0 - 44.0 - 292.0, 352.0 + 66.0);
/// Zeitraffer: Stopp nach 8 s, 6 s Ausblenden (1 s je Stufe)
const NIGHT_TEST_STOP_MS: u64 = 8_000;
const NIGHT_TEST_FADE_MS: u64 = 6_000;

/// Gemerkter Stand zwischen den Schritten.
#[derive(Default)]
struct NightTest {
    /// Folgen der Liste: Mondbär (eigene, Kapitel 4 angefangen), Folge einer
    /// Figur, Traumreise (gehört), Sternenschiff
    items: Vec<i64>,
    /// Folge, die vor „Rot starten“ lief, und ihr Hörstand beim Antippen
    before: Option<i64>,
    before_progress: Option<cassetto_library::Progress>,
    started: u32,
    blocked: u32,
    /// Mixer-Werte während des Stopps (Speaker %)
    vols: Vec<u8>,
}

/// Zweite Verbindung zur Test-Bibliothek (Liste anlegen bzw. leeren).
fn night_db() -> Option<cassetto_library::Library> {
    let path = crate::config::Config::load()
        .app_dir()
        .path
        .join("library.db");
    match cassetto_library::Library::open(&path) {
        Ok(l) => Some(l),
        Err(e) => {
            log::error!("WLTEST FEHLER: Test-Bibliothek nicht offen: {e}");
            None
        }
    }
}

/// Liste leeren (eigene Folgen der Figur „Einschlafen“ fallen mit weg).
fn night_clear(db: &mut cassetto_library::Library) {
    for it in db.sleep_items().unwrap_or_default() {
        let _ = db.remove_sleep_item(it.episode.id);
    }
}

/// Liste wie im Mockup anlegen: Mondbär (8 Kapitel à 6,5 min, Kapitel 4
/// angefangen), eine Folge der zweiten Figur, Traumreise (gehört),
/// Sternenschiff (1 Std 10 Min).
fn night_seed(a: &App) -> Vec<i64> {
    use cassetto_library::{NewEpisode, Track};
    let Some(mut db) = night_db() else {
        return Vec::new();
    };
    night_clear(&mut db);
    let now = cassetto_library::unix_now();
    let Ok(ch) = db.ensure_sleep_character() else {
        log::error!("WLTEST FEHLER: Figur „Einschlafen“ nicht anlegbar");
        return Vec::new();
    };
    let add = |db: &mut cassetto_library::Library, title: &str, n: usize, ms: i64| -> Option<i64> {
        let tracks: Vec<Track> = (0..n)
            .map(|i| Track {
                uri: format!("sample:sleep:{title}:{i}"),
                title: format!("Kapitel {}", i + 1),
                duration_ms: ms,
            })
            .collect();
        let id = db
            .add_episode_with_tracks(
                &NewEpisode {
                    character_id: ch,
                    source_uri: format!("sample:sleep:{title}"),
                    title: title.into(),
                    ..Default::default()
                },
                &tracks,
                now,
            )
            .ok()?;
        db.add_sleep_item(id, now).ok()?;
        Some(id)
    };
    let moon = add(&mut db, "Mondbär – Gute-Nacht-Geschichten", 8, 390_000);
    let figure_ep = a
        .lib
        .borrow()
        .figures
        .get(1)
        .and_then(|f| f.episodes.get(4))
        .map(|e| e.id);
    if let Some(id) = figure_ep {
        let _ = db.add_sleep_item(id, now);
    }
    let sea = add(&mut db, "Traumreise ans Meer", 5, 300_000);
    let ship = add(&mut db, "Sternenschiff", 14, 300_000);
    if let Some(id) = moon {
        let _ = db.save_progress(id, 3, 120_000, now);
    }
    if let Some(id) = sea {
        let _ = db.mark_finished(id, now);
    }
    let items: Vec<i64> = [moon, figure_ep, sea, ship].into_iter().flatten().collect();
    log::info!("WLTEST Einschlafhörbücher angelegt: {items:?}");
    items
}

fn night_report(a: &App, what: &str) {
    let snap = a.state.borrow().snapshot.clone();
    let v = a.volume.state();
    let n = a.night.borrow();
    log::info!(
        "WLTEST {what}: Player={:?} Folge={:?} Stelle={} s Hörbuch={:?} Mixer={:?} {} % (Stufe {}, Hörbuch {:?}) Sitzung={:?} gestartet={}",
        snap.as_ref().map(|s| s.phase),
        snap.as_ref().and_then(|s| s.episode_id),
        snap.as_ref().map_or(0, |s| s.position_ms / 1000),
        snap.as_ref().and_then(|s| s.sleep).map(|s| s.phase),
        v.output,
        v.target().1,
        v.level + 1,
        v.sleep,
        n.session,
        n.started,
    );
}

fn stored(a: &App, k: &str) -> Option<String> {
    a.db.setting(k).ok().flatten()
}

fn snap_sleep(a: &App) -> Option<cassetto_player::player::SleepInfo> {
    a.state.borrow().snapshot.as_ref().and_then(|s| s.sleep)
}

/// Stand vor dem Ablauf (Wahl, Nacht, Liste), zum Zurücksetzen am Ende.
struct NightBefore {
    episode: Option<i64>,
    stop: u32,
    session: String,
    list: Vec<i64>,
}

impl NightBefore {
    fn read(a: &App) -> Self {
        let s = &a.lib.borrow().settings;
        Self {
            episode: s.sleep_episode,
            stop: s.sleep_stop,
            session: a
                .db
                .setting(cassetto_library::settings::KEY_SLEEP_SESSION)
                .ok()
                .flatten()
                .unwrap_or_default(),
            list: a
                .db
                .sleep_items()
                .unwrap_or_default()
                .iter()
                .map(|i| i.episode.id)
                .collect(),
        }
    }

    fn restore(&self, a: &App) {
        use cassetto_library::settings::{KEY_SLEEP_EPISODE, KEY_SLEEP_SESSION, KEY_SLEEP_STOP};
        {
            let mut lib = a.lib.borrow_mut();
            lib.settings.sleep_episode = self.episode;
            lib.settings.sleep_stop = self.stop;
        }
        {
            let mut n = a.night.borrow_mut();
            n.test_stop_ms = None;
            n.test_fade_ms = None;
            n.session = cassetto_library::settings::SleepSession::parse(&self.session);
        }
        let save = |k: &str, v: String| {
            a.player
                .send(cassetto_player::player::Command::SaveSetting(k.into(), v))
        };
        save(
            KEY_SLEEP_EPISODE,
            self.episode.map(|e| e.to_string()).unwrap_or_default(),
        );
        save(KEY_SLEEP_STOP, self.stop.to_string());
        save(KEY_SLEEP_SESSION, self.session.clone());
        if let Some(mut db) = night_db() {
            night_clear(&mut db);
            let now = cassetto_library::unix_now();
            for id in &self.list {
                // Folgen der Figur „Einschlafen“ sind mit dem Leeren weg
                if db.add_sleep_item(*id, now).is_err() {
                    log::warn!("WLTEST Einschlafhörbuch {id} nicht wieder in die Liste (gelöscht)");
                }
            }
        }
        a.night_forget_choice();
    }
}

/// Hörbuch über die Seite starten: Aufstehlicht-Seite (Einstellungen offen),
/// „Mit Hörbuch …“, Auswahl wie vorausgewählt, „Rot starten“.
fn night_start_steps(at: &mut dyn FnMut(u64, StepFn), from: u64) {
    at(
        from,
        Box::new(|a| {
            a.wake();
            a.ui().set_wake_guard(false);
            a.open_settings();
            a.settings_page(7);
        }),
    );
    at(from + 400, Box::new(|a| tap(a, WAKE_BOOK)));
    at(from + 800, Box::new(|a| tap(a, NIGHT_START)));
}

/// Wie `PUT /api/settings` mit `wake_start_current: true` (Eltern-App,
/// `cassetto-web` `save_settings`): Wahl und Start in die Datenbank, dann die
/// Ereignisse in derselben Reihenfolge wie der Server: `SettingsChanged`,
/// `WakeChanged`, mit Hörbuch `SleepStart`. `false`: Start nicht möglich.
fn night_web_start(a: &App, episode: Option<i64>, stop: u32) -> bool {
    use cassetto_library::settings::{KEY_SLEEP_EPISODE, KEY_SLEEP_STOP, WakePatch};
    use cassetto_library::wake::{self, StartState};
    use cassetto_web::WebEvent;
    let Some(mut db) = night_db() else {
        return false;
    };
    let Ok(w) = db.settings().map(|s| s.wake) else {
        return false;
    };
    let Some(now) = wake::now_if_synced() else {
        return false;
    };
    let morning = match wake::start_state(&now, &w) {
        StartState::Ready { morning, .. } | StartState::Started { morning, .. } => morning,
        other => {
            log::error!("WLTEST FEHLER: Eltern-App-Start nicht möglich: {other:?}");
            return false;
        }
    };
    let patch = WakePatch {
        enabled: (!w.enabled).then_some(true),
        skip: (w.skip == Some(morning)).then_some(None),
        start: Some(Some(morning)),
        ..WakePatch::default()
    };
    let mut pairs = vec![
        (
            KEY_SLEEP_EPISODE,
            episode.map(|e| e.to_string()).unwrap_or_default(),
        ),
        (KEY_SLEEP_STOP, stop.to_string()),
    ];
    pairs.extend(patch.pairs());
    if db.set_settings(&pairs).is_err() {
        return false;
    }
    let Ok(st) = db.settings() else {
        return false;
    };
    log::info!("WLTEST Eltern-App: Jetzt starten mit {episode:?}, Stopp {stop}");
    a.on_web_event(WebEvent::SettingsChanged(st));
    a.on_web_event(WebEvent::WakeChanged(patch));
    if let Some(id) = episode {
        a.on_web_event(WebEvent::SleepStart { episode: id, stop });
    }
    true
}

/// Wie `PUT /api/settings` mit `wake_start_current: false` (Eltern-App).
fn night_web_take_back(a: &App) {
    use cassetto_library::settings::{KEY_WAKE_START, WakePatch};
    use cassetto_web::WebEvent;
    if let Some(db) = night_db() {
        let _ = db.set_setting(KEY_WAKE_START, "");
    }
    log::info!("WLTEST Eltern-App: Start zurücknehmen");
    if let Ok(st) = a.db.settings() {
        a.on_web_event(WebEvent::SettingsChanged(st));
    }
    a.on_web_event(WebEvent::WakeChanged(WakePatch {
        start: Some(None),
        ..WakePatch::default()
    }));
}

/// Eltern-App über die neuen Ereignisse (PNGs `wl-34`–`wl-38`): Start mit
/// Hörbuch, während am Gerät „Gute Nacht“ offen ist → Seite zurück auf
/// „Aufstehlicht“, Ton sofort, Rot erst nach dem Schließen; ein zweiter
/// Start bei laufendem Hörbuch wird übergangen; „Hörbuch jetzt stoppen“ →
/// Stopp sofort gespeichert, Ausblenden, Rot bleibt, Start während des
/// Ausblendens übergangen; erneuter Start nach dem Stopp und „Start
/// zurücknehmen“ → sofort pausiert; Start ohne Hörbuch → nur Rot.
fn night_web_steps(
    at: &mut dyn FnMut(u64, StepFn),
    t: &std::rc::Rc<std::cell::RefCell<NightTest>>,
    from: u64,
) {
    use crate::menu::Page;
    use crate::wakelight::Show;
    use cassetto_library::settings::{KEY_SLEEP_SESSION, SleepSession};
    use cassetto_library::wake::WakeState;
    use cassetto_player::player::{Phase, SleepPhase};
    fn mixer(a: &App) -> u8 {
        a.volume.state().target().1
    }
    fn session(a: &App) -> Option<SleepSession> {
        stored(a, KEY_SLEEP_SESSION).and_then(|v| SleepSession::parse(&v))
    }
    fn item(t: &std::cell::RefCell<NightTest>, i: usize) -> Option<i64> {
        t.borrow().items.get(i).copied()
    }
    fn playing_now(a: &App) -> Option<i64> {
        a.state.borrow().now_playing
    }
    // Liste wieder wie im Mockup; Einstellungen am Gerät offen
    let tt = t.clone();
    at(
        from,
        Box::new(move |a| {
            let items = night_seed(a);
            tt.borrow_mut().items = items;
            a.night_list_changed();
            a.wake();
            a.ui().set_wake_guard(false);
            a.open_settings();
            a.settings_page(7);
            tt.borrow_mut().started = a.night.borrow().started;
        }),
    );
    // am Gerät „Mit Hörbuch …“: Seite „Gute Nacht“ offen
    at(from + 400, Box::new(|a| tap(a, WAKE_BOOK)));
    let tt = t.clone();
    at(
        from + 800,
        Box::new(move |a| {
            let before = a.lib.borrow().settings.sleep_episode;
            wl_check(
                a.ui().get_settings().page == 8 && before != item(&tt, 0),
                "Gute Nacht offen, gewählt ist noch nicht Mondbär",
            );
            wl_check(
                night_web_start(a, item(&tt, 0), 15),
                "Eltern-App: Jetzt starten mit Mondbär, Stopp nach 15",
            );
        }),
    );
    let tt = t.clone();
    at(
        from + 2_800,
        Box::new(move |a| {
            night_report(a, "43 Eltern-App startet, Gute Nacht war offen");
            report_wl(a, "43 Eltern-App startet, Gute Nacht war offen");
            wl_check(
                a.night.borrow().started == tt.borrow().started + 1
                    && real_playing(a)
                    && mixer(a) == 88,
                "Eltern-App: Ton sofort (Stufe 1), obwohl die Einstellungen offen sind",
            );
            wl_check(
                a.ui().get_settings_open()
                    && a.menu.borrow().page() == Page::Wake
                    && a.ui().get_settings().page == 7
                    && a.ui().get_settings().wake_started
                    && a.wake.borrow().show == Show::None,
                "Gute Nacht → Aufstehlicht-Seite („Start zurücknehmen“), noch kein Rot",
            );
            // vom Gerät übernommen (Speicher) bzw. vom Gerät geschrieben (Nacht)
            let (ep, stop) = {
                let s = &a.lib.borrow().settings;
                (s.sleep_episode, s.sleep_stop)
            };
            wl_check(
                ep == item(&tt, 0)
                    && stop == 15
                    && session(a).is_some_and(|z| Some(z.episode) == item(&tt, 0) && !z.ended),
                "Gerät übernimmt die Wahl der Eltern-App und speichert die Nacht",
            );
            snapshot(a, "wl-34-eltern-start-einstellungen-offen");
            tt.borrow_mut().started = a.night.borrow().started;
            // zweites Handy bzw. Doppeltipp: Start mit anderem Hörbuch
            night_web_start(a, item(&tt, 3), 30);
        }),
    );
    let tt = t.clone();
    at(
        from + 3_100,
        Box::new(move |a| {
            night_report(a, "43b zweiter Start bei laufendem Hörbuch");
            wl_check(
                a.night.borrow().started == tt.borrow().started
                    && playing_now(a) == item(&tt, 0)
                    && real_playing(a),
                "Start bei laufendem Hörbuch: übergangen, Mondbär läuft weiter",
            );
            a.close_settings();
        }),
    );
    at(
        from + 3_500,
        Box::new(|a| {
            report_wl(a, "44 Einstellungen geschlossen");
            wl_check(
                !a.ui().get_settings_open()
                    && a.wake.borrow().show == Show::Light
                    && a.wake.borrow().now.state == WakeState::Red
                    && real_playing(a),
                "Eltern-App: nach dem Schließen Rot, Hörbuch läuft weiter",
            );
            snapshot(a, "wl-35-eltern-start-rot");
        }),
    );
    // „Hörbuch jetzt stoppen“ (vor dem Stopp nach 8 s im Zeitraffer)
    let tt = t.clone();
    at(
        from + 3_900,
        Box::new(move |a| {
            // wie der Server: nur mit laufender Nacht
            wl_check(
                session(a).is_some_and(|s| !s.ended),
                "sleep_session läuft: Eltern-App darf stoppen",
            );
            tt.borrow_mut().vols.clear();
            a.on_web_event(cassetto_web::WebEvent::SleepStop);
        }),
    );
    for k in 0..32u64 {
        let tt = t.clone();
        at(
            from + 3_950 + k * 250,
            Box::new(move |a| tt.borrow_mut().vols.push(mixer(a))),
        );
    }
    let tt = t.clone();
    at(
        from + 5_100,
        Box::new(move |a| {
            night_report(a, "45 Eltern-App stoppt");
            wl_check(
                snap_sleep(a).is_some_and(|s| s.phase == SleepPhase::Fading)
                    && a.wake.borrow().now.state == WakeState::Red,
                "„Hörbuch jetzt stoppen“: wird ausgeblendet, Rot bleibt",
            );
            // vom Gerät gespeichert: Stopp ab jetzt, noch nicht beendet
            wl_check(
                session(a).is_some_and(|s| {
                    s.stop_at <= cassetto_library::unix_now() && !s.book_end && !s.ended
                }),
                "Stopp sofort gespeichert (stop_at = jetzt), beendet erst mit der Meldung des Players",
            );
            snapshot(a, "wl-36-eltern-stopp-ausblenden");
            tt.borrow_mut().started = a.night.borrow().started;
            // zweites Handy während des Ausblendens
            night_web_start(a, item(&tt, 0), 30);
        }),
    );
    let tt = t.clone();
    at(
        from + 5_400,
        Box::new(move |a| {
            wl_check(
                a.night.borrow().started == tt.borrow().started
                    && snap_sleep(a).is_some_and(|s| s.phase == SleepPhase::Fading),
                "Start während des Ausblendens: übergangen, blendet weiter aus",
            );
        }),
    );
    let tt = t.clone();
    at(
        from + 13_300,
        Box::new(move |a| {
            night_report(a, "46 nach dem Stopp aus der Eltern-App");
            let mut v = tt.borrow().vols.clone();
            v.dedup();
            log::info!("WLTEST   Mixer beim Stopp aus der Eltern-App (Speaker %): {v:?}");
            wl_check(
                v.first() == Some(&88)
                    && v.last() == Some(&0)
                    && v.len() >= 5
                    && v.windows(2).all(|w| w[1] < w[0]),
                "„Hörbuch jetzt stoppen“: stufenweise leiser, dann stumm",
            );
            wl_check(
                snap_sleep(a).is_some_and(|s| s.phase == SleepPhase::Done)
                    && !real_playing(a)
                    && mixer(a) == 0
                    && session(a).is_some_and(|s| s.ended),
                "danach Pause, still, sleep_session beendet",
            );
            wl_check(
                a.lib.borrow().settings.wake.start.is_some()
                    && a.wake.borrow().now.state == WakeState::Red
                    && a.wake.borrow().show == Show::Light,
                "Rot läuft weiter (Start bleibt)",
            );
            snapshot(a, "wl-37-eltern-stopp-rot");
            tt.borrow_mut().started = a.night.borrow().started;
            // Nacht beendet: noch einmal mit Hörbuch (schon gestartet)
            wl_check(
                night_web_start(a, item(&tt, 0), 30),
                "Eltern-App: erneut starten (schon gestartet, Nacht beendet)",
            );
        }),
    );
    let tt = t.clone();
    at(
        from + 15_300,
        Box::new(move |a| {
            night_report(a, "47 erneut gestartet");
            wl_check(
                a.night.borrow().started == tt.borrow().started + 1
                    && real_playing(a)
                    && mixer(a) == 88,
                "nach beendeter Nacht: Hörbuch startet wieder",
            );
            night_web_take_back(a);
        }),
    );
    at(
        from + 15_600,
        Box::new(|a| {
            night_report(a, "48 Start zurückgenommen (Eltern-App)");
            let s = a.state.borrow().snapshot.clone();
            wl_check(
                s.as_ref().is_some_and(|s| s.phase == Phase::Paused)
                    && mixer(a) == 0
                    && a.lib.borrow().settings.wake.start.is_none(),
                "Start zurücknehmen aus der Eltern-App: Hörbuch sofort pausiert, still",
            );
        }),
    );
    // sofort wieder starten, bevor der Player den Stopp fertig meldet: der
    // zurückgenommene Start sperrt nicht
    let tt = t.clone();
    at(
        from + 15_700,
        Box::new(move |a| {
            wl_check(
                snap_sleep(a).is_some_and(|s| s.phase != SleepPhase::Done),
                "Stopp nach dem Zurücknehmen noch nicht fertig gemeldet",
            );
            tt.borrow_mut().started = a.night.borrow().started;
            wl_check(
                night_web_start(a, item(&tt, 0), 30),
                "Eltern-App: gleich nach dem Zurücknehmen wieder starten",
            );
        }),
    );
    let tt = t.clone();
    at(
        from + 17_700,
        Box::new(move |a| {
            night_report(a, "48b gleich wieder gestartet");
            wl_check(
                a.night.borrow().started == tt.borrow().started + 1
                    && real_playing(a)
                    && mixer(a) == 88,
                "gleich nach dem Zurücknehmen: Hörbuch startet wieder",
            );
            night_web_take_back(a);
        }),
    );
    let tt = t.clone();
    at(
        from + 21_300,
        Box::new(move |a| {
            wl_check(
                snap_sleep(a).is_some_and(|s| s.phase == SleepPhase::Done) && mixer(a) == 0,
                "Start zurückgenommen: Stopp fertig, still",
            );
            tt.borrow_mut().started = a.night.borrow().started;
            wl_check(
                night_web_start(a, None, 30),
                "Eltern-App: Jetzt starten ohne Hörbuch",
            );
        }),
    );
    let tt = t.clone();
    at(
        from + 22_300,
        Box::new(move |a| {
            night_report(a, "49 Eltern-App startet ohne Hörbuch");
            wl_check(
                a.wake.borrow().now.state == WakeState::Red
                    && a.wake.borrow().show == Show::Light
                    && !real_playing(a)
                    && a.night.borrow().started == tt.borrow().started
                    && a.lib.borrow().settings.sleep_episode.is_none(),
                "Eltern-App ohne Hörbuch: nur Rot, kein Hörbuch",
            );
            snapshot(a, "wl-38-eltern-start-ohne-hoerbuch");
            night_web_take_back(a);
        }),
    );
}

fn night_steps(t0: u64) -> Vec<Step> {
    use crate::wakelight::Show;
    use cassetto_library::settings::{KEY_SLEEP_EPISODE, KEY_SLEEP_SESSION, KEY_SLEEP_STOP};
    use cassetto_library::settings::{SleepSession, WakePatch};
    use cassetto_library::wake::WakeState;
    use cassetto_player::player::{Phase, SleepPhase};
    use slint::Model;
    use std::cell::RefCell;

    let t = Rc::new(RefCell::new(NightTest::default()));
    let mut steps: Vec<Step> = Vec::new();
    let mut at = |ms: u64, f: Box<dyn Fn(&App)>| steps.push((t0 + ms, f));
    fn mixer(a: &App) -> u8 {
        a.volume.state().target().1
    }
    fn session(a: &App) -> Option<SleepSession> {
        stored(a, KEY_SLEEP_SESSION).and_then(|v| SleepSession::parse(&v))
    }

    // ---- Abend: Mo 20:00, „Ab Start“, eine Folge läuft ----
    let tt = t.clone();
    at(
        0,
        Box::new(move |a| {
            a.wake_change(WakePatch {
                red_minutes: Some(0),
                start: Some(None),
                ..WakePatch::default()
            });
            wl_jump(a, "20:00:00");
            a.wake();
            a.ui().set_wake_guard(false);
            let items = night_seed(a);
            let mut n = a.night.borrow_mut();
            n.test_stop_ms = Some(NIGHT_TEST_STOP_MS);
            n.test_fade_ms = Some(NIGHT_TEST_FADE_MS);
            drop(n);
            tt.borrow_mut().items = items;
            // vor dem Abend läuft eine Folge (wird beim Start angehalten):
            // Folge 24, angefangen (eine gehörte behielte ihren Haken 10 s)
            a.open_figure(0);
            a.open_episode(24);
            let before = a.state.borrow().now_playing;
            tt.borrow_mut().before = before;
            tt.borrow_mut().before_progress =
                before.and_then(|id| a.db.progress(id).ok().flatten());
        }),
    );
    at(
        2_500,
        Box::new(|a| {
            night_report(a, "32 Folge läuft vor dem Abend");
            a.open_settings();
            a.settings_page(7);
        }),
    );
    at(
        2_900,
        Box::new(|a| {
            let v = a.ui().get_settings();
            wl_check(
                v.page == 7
                    && v.wake_can_start
                    && v.wake_start_title == "Ohne Hörbuch"
                    && v.wake_book_ok
                    && v.wake_book_sub == "Hörbuch und Stopp wählen",
                "Aufstehlicht-Seite: „Ohne Hörbuch“, „Mit Hörbuch …“ (noch keine Wahl)",
            );
            snapshot(a, "wl-23-seite-jetzt-starten");
            tap(a, WAKE_BOOK);
        }),
    );
    let tt = t.clone();
    at(
        3_300,
        Box::new(move |a| {
            let v = a.ui().get_settings();
            wl_check(
                v.page == 8
                    && v.night_tiles.row_count() == tt.borrow().items.len()
                    && v.night_tiles.row_count() == 4
                    && v.night_selected == 1,
                "„Gute Nacht“: vier Hörbücher, vorausgewählt das erste",
            );
            let subs: Vec<String> = v.night_tiles.iter().map(|t| t.sub.to_string()).collect();
            log::info!("WLTEST   Zeilen: {subs:?}");
            snapshot(a, "wl-24-gute-nacht");
            wl_check(
                subs.first().map(String::as_str) == Some("Weiter bei Kapitel 4")
                    && subs.get(2).map(String::as_str) == Some("25 Min")
                    && subs.get(3).map(String::as_str) == Some("1 Std 10 Min"),
                "Kacheln: „Weiter bei Kapitel 4“ bzw. Dauer",
            );
            // Zurück: nichts gestartet
            tap(a, BACK);
        }),
    );
    at(
        3_700,
        Box::new(|a| {
            let v = a.ui().get_settings();
            wl_check(
                v.page == 7
                    && a.lib.borrow().settings.wake.start.is_none()
                    && a.wake.borrow().show == Show::None
                    && real_playing(a),
                "Zurück ‹ → Aufstehlicht-Seite, nichts gestartet",
            );
            tap(a, WAKE_BOOK);
        }),
    );
    // Mondbär und 15 min wählen
    at(4_100, Box::new(|a| tap(a, night_tile(1))));
    at(4_400, Box::new(|a| tap(a, night_chip(0))));
    at(
        5_200,
        Box::new(|a| {
            let v = a.ui().get_settings();
            wl_check(
                v.night_selected == 1 && v.night_stop == 15,
                "Mondbär gewählt (Haken), Stopp nach 15",
            );
            wl_check(
                v.night_tiles.row_data(1).is_some_and(|t| t.has_cover),
                "Cover der Figurenfolge geladen (Cover-Lader)",
            );
            snapshot(a, "wl-25-gute-nacht-auswahl");
            tap(a, NIGHT_START);
        }),
    );
    // ---- Rot starten mit Hörbuch ----
    let tt = t.clone();
    at(
        5_700,
        Box::new(move |a| {
            night_report(a, "33 Rot starten mit Mondbär");
            let moon = tt.borrow().items.first().copied();
            wl_check(
                !a.ui().get_settings_open()
                    && a.wake.borrow().show == Show::Light
                    && a.wake.borrow().now.state == WakeState::Red,
                "Rot starten: Einstellungen zu, sofort Rot",
            );
            wl_check(
                stored(a, KEY_SLEEP_EPISODE) == moon.map(|m| m.to_string())
                    && stored(a, KEY_SLEEP_STOP).as_deref() == Some("15")
                    && stored(a, cassetto_library::settings::KEY_WAKE_START).as_deref()
                        == Some("2026-12-08"),
                "Wahl gespeichert (sleep_episode, sleep_stop = 15), wake_start = Di",
            );
            wl_check(
                session(a).is_some_and(|s| Some(s.episode) == moon && !s.ended),
                "sleep_session gespeichert (läuft)",
            );
            let before = tt.borrow().before;
            let p = before.and_then(|id| a.db.progress(id).ok().flatten());
            let old = tt.borrow().before_progress;
            log::info!("WLTEST   Hörstand der Folge davor: vorher {old:?}, jetzt {p:?}");
            wl_check(
                p.is_some_and(|p| {
                    old.is_none_or(|o| {
                        (o.track_index, o.position_ms) != (p.track_index, p.position_ms)
                    })
                }),
                "vorher laufende Folge angehalten, Hörstand gespeichert",
            );
            let s = a.state.borrow().snapshot.clone();
            wl_check(
                s.as_ref().is_some_and(|s| {
                    s.episode_id == moon
                        && s.chapter_starts.len() == 8
                        && s.position_ms == s.chapter_starts[3]
                        && s.sleep.is_some_and(|z| z.phase == SleepPhase::Playing)
                }),
                "Mondbär ab Anfang von Kapitel 4",
            );
            wl_check(
                !a.ui().get_now_playing().active,
                "Pill: nicht mehr die Folge vom Abend (Hörbuch der Figur „Einschlafen“)",
            );
            let v = a.volume.state();
            wl_check(
                v.sleep == Some(6) && v.level == 1,
                "Lautstärkestufe 1, gespeicherte Stufe unverändert (2)",
            );
            snapshot(a, "wl-26-rot-mit-hoerbuch");
            tt.borrow_mut().started = a.night.borrow().started;
        }),
    );
    let tt = t.clone();
    at(
        7_000,
        Box::new(move |a| {
            night_report(a, "34 Hörbuch spielt im Rot");
            let v = a.volume.state();
            wl_check(
                real_playing(a) && v.target().1 == v.levels[0].speaker,
                "spielt in Stufe 1 (Mixer 88 %)",
            );
            // andere Folge im Rot: abgewiesen, Hörbuch läuft weiter
            let blocked = a.wake.borrow().blocked;
            a.open_episode(2);
            wl_check(
                a.wake.borrow().blocked == blocked + 1
                    && a.state.borrow().now_playing == tt.borrow().items.first().copied(),
                "andere Folge im Rot abgewiesen, Hörbuch bleibt",
            );
            tap(a, CENTER);
        }),
    );
    at(
        7_500,
        Box::new(|a| {
            report_wl(a, "35 Tippen im Rot → Hinweis, Hörbuch läuft");
            wl_check(
                a.wake.borrow().show == Show::Hint && real_playing(a),
                "Hinweis „Noch schlafen“ wie immer, Hörbuch läuft ungestört",
            );
            snapshot(a, "wl-27-hinweis-hoerbuch-laeuft");
        }),
    );
    // ---- Stopp im Zeitraffer: 8 s nach dem Start 6 s leiser ----
    for k in 0..44u64 {
        let tt = t.clone();
        at(
            12_000 + k * 250,
            Box::new(move |a| tt.borrow_mut().vols.push(mixer(a))),
        );
    }
    let tt = t.clone();
    at(
        23_200,
        Box::new(move |a| {
            night_report(a, "36 Stopp mit Ausblenden");
            let mut v = tt.borrow().vols.clone();
            v.dedup();
            log::info!("WLTEST   Mixer beim Stopp (Speaker %): {v:?}");
            wl_check(
                v == [88, 84, 80, 76, 72, 69, 0],
                "6 Stufen leiser (≈ 24 dB), dann stumm – und es bleibt still",
            );
            let moon = tt.borrow().items.first().copied();
            let p = moon.and_then(|id| a.db.progress(id).ok().flatten());
            wl_check(
                !real_playing(a)
                    && snap_sleep(a).is_some_and(|s| s.phase == SleepPhase::Done)
                    && p.is_some_and(|p| (p.track_index, p.position_ms) == (3, 0)),
                "danach Pause, Hörstand auf den Anfang von Kapitel 4",
            );
            wl_check(
                session(a).is_some_and(|s| s.ended),
                "sleep_session: für diese Nacht vorbei",
            );
            // Play danach: abgewiesen wie jede Wiedergabe im Rot
            let blocked = a.wake.borrow().blocked;
            a.play_pause();
            tt.borrow_mut().blocked = blocked;
        }),
    );
    let tt = t.clone();
    at(
        23_700,
        Box::new(move |a| {
            wl_check(
                a.wake.borrow().blocked == tt.borrow().blocked + 1
                    && !real_playing(a)
                    && mixer(a) == 0,
                "Play nach dem Stopp abgewiesen, Ausgang still",
            );
            snapshot(a, "wl-28-rot-nach-stopp");
        }),
    );
    // ---- Start zurücknehmen pausiert sofort ----
    at(
        24_000,
        Box::new(|a| {
            a.open_settings();
            a.settings_page(7);
        }),
    );
    at(
        24_400,
        Box::new(|a| {
            let v = a.ui().get_settings();
            wl_check(
                v.wake_started && v.wake_start_title == "Start zurücknehmen",
                "gestartet: „Start zurücknehmen“",
            );
            tap(a, WAKE_START);
        }),
    );
    at(24_800, Box::new(|a| tap(a, WAKE_BOOK)));
    at(
        25_200,
        Box::new(|a| {
            let v = a.ui().get_settings();
            wl_check(
                v.page == 8 && v.night_selected == 1 && v.night_stop == 15,
                "nächstes Mal vorausgewählt: Mondbär, 15 (letzte Wahl)",
            );
            wl_check(
                v.night_tiles
                    .row_data(0)
                    .is_some_and(|t| t.sub == "Weiter bei Kapitel 4"),
                "Mondbär: „Weiter bei Kapitel 4“ (Anfang des Kapitels gespeichert)",
            );
            tap(a, NIGHT_START);
        }),
    );
    at(
        27_200,
        Box::new(|a| {
            night_report(a, "37 zweiter Start, spielt");
            wl_check(
                real_playing(a) && mixer(a) == 88,
                "Hörbuch spielt wieder in Stufe 1",
            );
            a.open_settings();
            a.settings_page(7);
        }),
    );
    at(27_600, Box::new(|a| tap(a, WAKE_START)));
    at(
        27_900,
        Box::new(|a| {
            night_report(a, "38 Start zurückgenommen");
            let s = a.state.borrow().snapshot.clone();
            wl_check(
                s.as_ref().is_some_and(|s| s.phase == Phase::Paused)
                    && mixer(a) == 0
                    && a.lib.borrow().settings.wake.start.is_none(),
                "Start zurücknehmen: Hörbuch sofort pausiert (ohne Ausblenden, still)",
            );
        }),
    );
    at(
        30_600,
        Box::new(|a| {
            night_report(a, "39 nach dem Zurücknehmen");
            wl_check(
                snap_sleep(a).is_some_and(|s| s.phase == SleepPhase::Done)
                    && mixer(a) == 0
                    && !real_playing(a),
                "danach Stopp fertig, Ausgang bleibt still, nichts läuft",
            );
            a.close_settings();
        }),
    );
    // ---- „Heute aus“ während das Hörbuch läuft ----
    night_start_steps(&mut at, 31_000);
    at(
        33_800,
        Box::new(|a| {
            wl_check(real_playing(a), "Hörbuch spielt (vor „Heute aus“)");
            a.open_settings();
            a.settings_page(9);
        }),
    );
    at(34_200, Box::new(|a| tap(a, WAKE_SKIP)));
    at(
        34_500,
        Box::new(|a| {
            night_report(a, "39b „Heute aus“");
            let s = a.state.borrow().snapshot.clone();
            wl_check(
                s.as_ref().is_some_and(|s| s.phase == Phase::Paused)
                    && mixer(a) == 0
                    && a.lib.borrow().settings.wake.skip.map(|d| d.to_string())
                        == Some("2026-12-08".into()),
                "„Heute aus“: Hörbuch sofort pausiert, still",
            );
        }),
    );
    at(
        37_000,
        Box::new(|a| {
            wl_check(
                snap_sleep(a).is_some_and(|s| s.phase == SleepPhase::Done) && mixer(a) == 0,
                "„Heute aus“: Stopp fertig, still",
            );
            a.wake_change(WakePatch {
                skip: Some(None),
                start: Some(None),
                ..WakePatch::default()
            });
            a.close_settings();
        }),
    );
    // ---- „Aufstehlicht aus“ während das Hörbuch läuft ----
    night_start_steps(&mut at, 37_400);
    at(
        40_200,
        Box::new(|a| {
            wl_check(real_playing(a), "Hörbuch spielt (vor „Aufstehlicht aus“)");
            a.open_settings();
            a.settings_page(9);
        }),
    );
    at(40_600, Box::new(|a| tap(a, WAKE_TOGGLE)));
    at(
        40_900,
        Box::new(|a| {
            night_report(a, "39c Aufstehlicht aus");
            let s = a.state.borrow().snapshot.clone();
            wl_check(
                s.as_ref().is_some_and(|s| s.phase == Phase::Paused)
                    && mixer(a) == 0
                    && !a.lib.borrow().settings.wake.enabled,
                "Aufstehlicht aus: Hörbuch sofort pausiert, still",
            );
        }),
    );
    at(
        43_500,
        Box::new(|a| {
            wl_check(
                snap_sleep(a).is_some_and(|s| s.phase == SleepPhase::Done) && mixer(a) == 0,
                "Aufstehlicht aus: Stopp fertig, still",
            );
            a.wake_change(WakePatch {
                enabled: Some(true),
                ..WakePatch::default()
            });
            a.close_settings();
        }),
    );
    // ---- Neustart in der Nacht, die Quelle spielt noch ----
    night_start_steps(&mut at, 43_900);
    let tt = t.clone();
    at(
        46_700,
        Box::new(move |a| {
            night_report(a, "39d vor dem Neustart (spielt)");
            wl_check(
                real_playing(a) && mixer(a) == 88,
                "Hörbuch spielt (vor dem Neustart)",
            );
            let Some(moon) = tt.borrow().items.first().copied() else {
                return;
            };
            // wie der Start der App mit nicht beendeter Nacht, während die
            // Quelle noch spielt (Soloist läuft nach einem Absturz weiter)
            a.night_recover(SleepSession {
                morning: cassetto_library::wake::Date::parse("2026-12-08").expect("Datum"),
                episode: moon,
                stop_at: cassetto_library::unix_now(),
                book_end: false,
                ended: false,
            });
            wl_check(mixer(a) == 0, "Neustart: Ausgang sofort still");
        }),
    );
    at(
        47_200,
        Box::new(|a| {
            night_report(a, "39e Neustart, Quelle angehalten");
            wl_check(
                !real_playing(a) && mixer(a) == 0,
                "Neustart: Quelle angehalten, still",
            );
            snapshot(a, "wl-29-neustart-still");
        }),
    );
    let tt = t.clone();
    at(
        50_000,
        Box::new(move |a| {
            night_report(a, "39f nach dem Neustart");
            let moon = tt.borrow().items.first().copied();
            let p = moon.and_then(|id| a.db.progress(id).ok().flatten());
            wl_check(
                snap_sleep(a).is_some_and(|s| s.phase == SleepPhase::Done)
                    && mixer(a) == 0
                    && !real_playing(a)
                    && session(a).is_some_and(|s| s.ended)
                    && p.is_some_and(|p| (p.track_index, p.position_ms) == (3, 0)),
                "Neustart: Stopp gilt als erreicht, still, Hörstand Kapitelanfang",
            );
            a.wake_change(WakePatch {
                start: Some(None),
                ..WakePatch::default()
            });
        }),
    );
    // ---- Rot nach Plan mit gespeicherter Wahl: kein Hörbuch ----
    let tt = t.clone();
    at(
        50_400,
        Box::new(move |a| {
            a.wake_change(WakePatch {
                red_minutes: Some(30),
                start: Some(None),
                ..WakePatch::default()
            });
            wl_jump_tue(a, "06:29:57");
            let moon = tt.borrow().items.first().copied();
            wl_check(
                stored(a, KEY_SLEEP_EPISODE) == moon.map(|m| m.to_string())
                    && a.wake.borrow().now.state == WakeState::Off,
                "vor Rot nach Plan: Mondbär als letzte Wahl gespeichert, noch aus",
            );
            tt.borrow_mut().started = a.night.borrow().started;
        }),
    );
    let tt = t.clone();
    at(
        54_000,
        Box::new(move |a| {
            // Uhr ist über 06:30 gelaufen: Takt wie alle 15 s
            a.wake_tick();
            night_report(a, "40 Rot nach Plan (Di 06:30)");
            wl_check(
                a.wake.borrow().now.state == WakeState::Red
                    && a.wake.borrow().show == Show::Light
                    && !real_playing(a)
                    && a.night.borrow().started == tt.borrow().started
                    && snap_sleep(a).is_some_and(|s| s.phase == SleepPhase::Done),
                "Rot nach Plan (Vorlauf 30 min) mit gespeicherter Wahl: kein Hörbuch",
            );
            snapshot(a, "wl-30-rot-nach-plan");
        }),
    );
    at(
        54_500,
        Box::new(|a| {
            a.wake_change(WakePatch {
                red_minutes: Some(0),
                ..WakePatch::default()
            });
            wl_jump(a, "20:00:00");
        }),
    );
    // ---- „Ohne Hörbuch“: nur Rot ----
    at(
        54_900,
        Box::new(|a| {
            a.wake();
            a.ui().set_wake_guard(false);
            a.open_settings();
            a.settings_page(7);
        }),
    );
    at(
        55_100,
        Box::new(|a| {
            snapshot(a, "wl-31-ohne-hoerbuch");
            tap(a, WAKE_START);
        }),
    );
    let tt = t.clone();
    at(
        56_600,
        Box::new(move |a| {
            night_report(a, "41 Rot starten ohne Hörbuch");
            wl_check(
                !a.ui().get_settings_open()
                    && a.wake.borrow().now.state == WakeState::Red
                    && !real_playing(a)
                    && a.night.borrow().started == tt.borrow().started
                    && stored(a, KEY_SLEEP_EPISODE).is_some_and(|v| !v.is_empty()),
                "„Ohne Hörbuch“: sofort nur Rot, letzte Hörbuch-Wahl bleibt gemerkt",
            );
            a.wake_change(WakePatch {
                start: Some(None),
                ..WakePatch::default()
            });
        }),
    );
    // ---- Aufstehzeit: Hörbuch (Hörbuchende) wird ausgeblendet ----
    at(
        56_900,
        Box::new(|a| {
            a.wake();
            a.ui().set_wake_guard(false);
            a.open_settings();
            a.settings_page(7);
        }),
    );
    at(57_300, Box::new(|a| tap(a, WAKE_BOOK)));
    at(57_700, Box::new(|a| tap(a, night_tile(1))));
    at(58_000, Box::new(|a| tap(a, night_chip(4))));
    at(
        58_400,
        Box::new(|a| {
            let v = a.ui().get_settings();
            wl_check(
                v.night_selected == 1 && v.night_stop == 0,
                "Mondbär, bis zum Hörbuchende gewählt",
            );
            let sub = v.night_tiles.row_data(0).map(|t| t.sub.to_string());
            log::info!("WLTEST   Mondbär bei Hörbuchende: {sub:?}");
            wl_check(
                sub.is_some_and(|s| !s.starts_with("Weiter bei")),
                "Hörbuchende: Kachel zeigt die Dauer statt „Weiter bei Kapitel N“",
            );
            snapshot(a, "wl-31b-hoerbuchende-gewaehlt");
            tap(a, NIGHT_START);
        }),
    );
    at(
        60_500,
        Box::new(|a| {
            night_report(a, "41b Hörbuchende, spielt");
            wl_check(
                real_playing(a)
                    && stored(a, KEY_SLEEP_STOP).as_deref() == Some("0")
                    && snap_sleep(a).is_some_and(|s| s.phase == SleepPhase::Playing),
                "Hörbuch bis zum Hörbuchende spielt",
            );
            wl_check(
                a.state
                    .borrow()
                    .snapshot
                    .as_ref()
                    .is_some_and(|s| s.position_ms < 10_000),
                "Hörbuchende: Hörbuch beginnt von vorn",
            );
            // Morgen: Aufstehzeit erreicht, Übergang beginnt
            wl_jump_tue(a, "07:00:30");
        }),
    );
    at(
        60_900,
        Box::new(|a| {
            night_report(a, "41c Aufstehzeit (Übergang)");
            wl_check(
                matches!(a.wake.borrow().now.state, WakeState::Fade(_))
                    && snap_sleep(a).is_some_and(|s| s.phase == SleepPhase::Fading),
                "Aufstehzeit: Hörbuch wird ausgeblendet",
            );
            snapshot(a, "wl-32-aufstehzeit");
        }),
    );
    let tt = t.clone();
    at(
        69_500,
        Box::new(move |a| {
            night_report(a, "41d nach dem Ausblenden");
            let moon = tt.borrow().items.first().copied();
            let p = moon.and_then(|id| a.db.progress(id).ok().flatten());
            wl_check(
                snap_sleep(a).is_some_and(|s| s.phase == SleepPhase::Done)
                    && !real_playing(a)
                    && mixer(a) == 0
                    && p.is_some_and(|p| (p.track_index, p.position_ms) == (0, 0)),
                "Aufstehzeit: danach Pause, still, Hörstand Kapitelanfang (Hörbuchende: von vorn, Kapitel 1)",
            );
            a.wake_change(WakePatch {
                start: Some(None),
                ..WakePatch::default()
            });
            wl_jump(a, "20:00:00");
        }),
    );
    // ---- Eltern-App ändert Liste und Wahl (W2) ----
    at(
        70_000,
        Box::new(|a| {
            a.wake();
            a.ui().set_wake_guard(false);
            a.open_settings();
            a.settings_page(7);
        }),
    );
    at(70_400, Box::new(|a| tap(a, WAKE_BOOK)));
    let tt = t.clone();
    at(
        70_800,
        Box::new(move |a| {
            let items = tt.borrow().items.clone();
            wl_check(
                a.ui().get_settings().night_tiles.row_count() == 4,
                "Gute Nacht offen mit vier Hörbüchern",
            );
            // wie die Eltern-App: Sternenschiff entfernen, Traumreise und 45
            // wählen (`PUT /api/settings`), dann `LibraryChanged` und
            // `SettingsChanged`
            if let (Some(mut db), Some(ship), Some(sea)) =
                (night_db(), items.get(3).copied(), items.get(2).copied())
            {
                let _ = db.remove_sleep_item(ship);
                let _ = db.set_setting(KEY_SLEEP_EPISODE, &sea.to_string());
                let _ = db.set_setting(KEY_SLEEP_STOP, "45");
            }
            a.reload_library(None);
            if let Ok(s) = a.db.settings() {
                a.apply_settings(s);
            }
        }),
    );
    let tt = t.clone();
    at(
        71_300,
        Box::new(move |a| {
            let v = a.ui().get_settings();
            let sea = tt.borrow().items.get(2).copied();
            let s = &a.lib.borrow().settings;
            wl_check(
                v.page == 8
                    && v.night_tiles.row_count() == 3
                    && s.sleep_episode == sea
                    && s.sleep_stop == 45,
                "Eltern-App: offene Seite neu geladen, Wahl aus der Eltern-App übernommen",
            );
            tap(a, BACK);
        }),
    );
    at(
        71_700,
        Box::new(|a| {
            let sub = a.ui().get_settings().wake_book_sub.to_string();
            log::info!("WLTEST   Zeile nach der Eltern-App: {sub:?}");
            wl_check(
                sub == "Traumreise ans Meer · Stopp nach 45 Min",
                "Zeile „Mit Hörbuch …“ zeigt die Wahl der Eltern-App",
            );
            a.close_settings();
        }),
    );
    // ---- leere Liste ----
    at(
        72_100,
        Box::new(|a| {
            if let Some(mut db) = night_db() {
                night_clear(&mut db);
            }
            a.wake();
            a.ui().set_wake_guard(false);
            a.open_settings();
            a.settings_page(7);
        }),
    );
    at(
        72_500,
        Box::new(|a| {
            let v = a.ui().get_settings();
            wl_check(
                !v.wake_book_ok
                    && v.wake_can_start
                    && v.wake_book_sub == "Erst Hörbücher in der Eltern-App hinzufügen",
                "leere Liste: „Mit Hörbuch …“ ausgegraut mit Hinweis, „Ohne Hörbuch“ geht",
            );
            snapshot(a, "wl-33-liste-leer");
            tap(a, WAKE_BOOK);
        }),
    );
    at(
        73_400,
        Box::new(|a| {
            wl_check(
                a.ui().get_settings().page == 7 && a.lib.borrow().settings.wake.start.is_none(),
                "„Mit Hörbuch …“ bei leerer Liste: bleibt, nichts gestartet",
            );
            a.close_settings();
        }),
    );
    // ---- Eltern-App: Start mit Hörbuch, Stopp, Start ohne ----
    night_web_steps(&mut at, &t, NIGHT_WEB);
    // ---- erst ausdrückliches Abspielen gibt den Ausgang frei ----
    at(
        NIGHT_WEB + NIGHT_WEB_LEN,
        Box::new(|a| {
            wl_check(mixer(a) == 0, "bis hierher still");
            a.open_figure(0);
            a.open_episode(5);
        }),
    );
    at(
        NIGHT_END - t0,
        Box::new(|a| {
            night_report(a, "50 Folge angetippt");
            wl_check(
                real_playing(a) && mixer(a) == 94,
                "Folge angetippt: Ausgang wieder auf der gespeicherten Stufe (94 %)",
            );
            a.play_pause();
        }),
    );
    steps
}

fn a_fake(app: &Rc<App>) -> bool {
    app.system
        .as_ref()
        .is_some_and(|s| s.backend() == cassetto_system::Backend::Fake)
}

pub fn snapshot(a: &App, name: &str) {
    let Some(dir) = std::env::var_os("CASSETTO_SNAPSHOT_DIR").map(PathBuf::from) else {
        return;
    };
    let _ = std::fs::create_dir_all(&dir);
    match a.ui().window().take_snapshot() {
        Ok(buf) => {
            let path = dir.join(format!("{name}.png"));
            let img =
                image::RgbaImage::from_raw(buf.width(), buf.height(), buf.as_bytes().to_vec());
            match img.map(|i| i.save(&path)) {
                Some(Ok(())) => log::info!("P2TEST Snapshot {}", path.display()),
                _ => log::warn!("P2TEST Snapshot {} nicht gespeichert", path.display()),
            }
        }
        Err(e) => log::warn!("P2TEST Snapshot nicht möglich: {e}"),
    }
}

/// Simulierte Berührung über Slints Ereignisweg (wie ein Finger).
fn touch(a: &App, x: f32, y: f32, release: bool) {
    let ui = a.ui();
    let position = LogicalPosition::new(x, y);
    ui.window().dispatch_event(WindowEvent::PointerPressed {
        position,
        button: PointerEventButton::Left,
    });
    if release {
        release_touch(a, x, y);
    }
}

fn release_touch(a: &App, x: f32, y: f32) {
    a.ui()
        .window()
        .dispatch_event(WindowEvent::PointerReleased {
            position: LogicalPosition::new(x, y),
            button: PointerEventButton::Left,
        });
}

/// Spalte rechts vom Cover im Player (player.slint `col-x`, `col-w`:
/// Rand 44 + Cover 492 + Abstand 84, rechts 80 frei bei 1280 px Breite)
const COL_X: f32 = 44.0 + 492.0 + 84.0;
const COL_W: f32 = 1280.0 - COL_X - 80.0;
/// Mitte des Play-Knopfs im Player (Knöpfe mittig in der Spalte, ab y 530,
/// 164 hoch).
const PLAY: (f32, f32) = (COL_X + COL_W / 2.0, 530.0 + 82.0);

pub fn run_player_test(app: &Rc<App>) {
    let ap = std::env::var("CASSETTO_AUTO_PAUSE_S").unwrap_or_default();
    let sl = std::env::var("CASSETTO_SLEEP_S").unwrap_or_default();
    log::info!("P2TEST Ablauf startet (Auto-Pause {ap} s, Schlaf {sl} s)");
    let steps: Vec<Step> = vec![
        (
            2000,
            Box::new(|a| {
                report(a, "Start");
                a.open_figure(0);
            }),
        ),
        (
            3500,
            Box::new(|a| {
                snapshot(a, "p2-1-figure-resume");
                // Folge 24: Weiterhören bei 42 %
                a.open_episode(24);
                report(a, "Folge 24 angetippt (sofort)");
                snapshot(a, "p2-2-loading");
            }),
        ),
        (
            5500,
            Box::new(|a| {
                report(a, "Folge 24 nach 2 s");
                snapshot(a, "p2-3-playing");
            }),
        ),
        (
            6000,
            Box::new(|a| {
                touch(a, PLAY.0 + 82.0 + 44.0 + 56.0, PLAY.1, true);
            }),
        ),
        (6600, Box::new(|a| report(a, "Kapitel vor (Touch)"))),
        (
            7000,
            Box::new(|a| {
                touch(a, PLAY.0 - 82.0 - 44.0 - 56.0, PLAY.1, true);
            }),
        ),
        (
            7600,
            Box::new(|a| report(a, "Kapitel zurück innerhalb 5 s (Touch)")),
        ),
        (
            8000,
            Box::new(|a| {
                // Fortschrittsleiste bei 75 % antippen
                touch(a, COL_X + COL_W * 0.75, 418.0 + 28.0, true);
            }),
        ),
        (
            8600,
            Box::new(|a| {
                report(a, "Leiste bei 75 % (Touch)");
                snapshot(a, "p2-4-seek-75");
            }),
        ),
        (9000, Box::new(|a| a.ui().set_volume(2))),
        (10500, Box::new(|a| report(a, "Lautstärke Stufe 3"))),
        (11000, Box::new(|a| a.ui().set_volume(0))),
        (12500, Box::new(|a| report(a, "Lautstärke Stufe 1"))),
        (13000, Box::new(|a| a.ui().set_volume(1))),
        (14500, Box::new(|a| report(a, "Lautstärke Stufe 2"))),
        (
            15000,
            Box::new(|a| {
                // Wechsel während der Wiedergabe: alter Ton sofort aus
                a.player_back();
                a.open_episode(25);
                report(a, "Wechsel auf Folge 25 (sofort)");
            }),
        ),
        (17000, Box::new(|a| report(a, "Folge 25 nach 2 s"))),
        (
            33000,
            Box::new(|a| {
                report(a, "nach Auto-Pause");
                snapshot(a, "p2-5-good-night");
            }),
        ),
        (
            35000,
            Box::new(|a| {
                a.player_back();
                a.figure_back();
            }),
        ),
        (
            35500,
            Box::new(|a| snapshot(a, "p2-6-home-pill-good-night")),
        ),
        (36000, Box::new(|a| a.show_player())),
        // Schlaf: letzte Aktivität 36 s → Display aus bei 36 s + CASSETTO_SLEEP_S
        (80000, Box::new(|a| report(a, "Display-Schlaf"))),
        (
            81000,
            Box::new(|a| {
                // Finger auf den Play-Knopf: darf nur wecken
                touch(a, PLAY.0, PLAY.1, false);
            }),
        ),
        (
            81300,
            Box::new(|a| {
                report(a, "geweckt, Finger noch drauf");
                release_touch(a, PLAY.0, PLAY.1);
            }),
        ),
        (
            82000,
            Box::new(|a| {
                report(a, "nach dem Loslassen (Play darf nicht ausgelöst sein)");
                snapshot(a, "p2-7-after-wake");
            }),
        ),
        (83000, Box::new(|a| touch(a, PLAY.0, PLAY.1, true))),
        (
            85000,
            Box::new(|a| {
                report(a, "Play nach dem Wecken (startet neu)");
                snapshot(a, "p2-8-resumed");
            }),
        ),
        (
            86000,
            Box::new(|a| {
                a.player_back();
                a.figure_back();
            }),
        ),
        (
            87500,
            Box::new(|a| {
                snapshot(a, "p2-9-home");
                report(a, "Startseite mit Pill");
                log::info!("P2TEST Ende");
                let _ = slint::quit_event_loop();
            }),
        ),
    ];
    schedule(app, steps);
}
