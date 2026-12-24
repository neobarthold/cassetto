//! Einschlafhörbuch am Gerät (Konzept `docs/einschlafhoerbuch.html`):
//! Seite „Gute Nacht“ in den Einstellungen (Seite 8, nur über „Mit
//! Hörbuch …“ auf der Aufstehlicht-Seite), Start und Stopp des Hörbuchs,
//! Nacht-Zustand `sleep_session`.
//!
//! - **Gute Nacht** (nur über „Mit Hörbuch …“; „Ohne Hörbuch“ startet direkt
//!   auf der Seite Aufstehlicht): die Liste der Eltern-App
//!   (`Library::sleep_items`), waagerecht wischbar; vorausgewählt die Wahl vom
//!   letzten Abend (`sleep_episode`, nur wenn sie noch in der Liste steht,
//!   sonst das erste Hörbuch), Stopp 15/30/45/60 min oder Hörbuchende
//!   (`sleep_stop`, das Hörbuch ganz). Antippen wählt nur. „Rot starten“
//!   speichert beides, startet das Aufstehlicht und das Hörbuch. Zurück ‹
//!   startet nichts. Cover über den Cover-Lader (nicht blockierend).
//! - **Rot-Sperre:** Der Start des Hörbuchs ([`App::sleep_start`]) ist die
//!   einzige Wiedergabe, die im Rot durchgeht; nur mit gestartetem
//!   Aufstehlicht für diesen Morgen (das Rot nach Plan startet nie eins).
//! - **Stopp von außen** ([`App::sleep_stop_now`]): Aufstehzeit (Übergang)
//!   blendet aus; „Start zurücknehmen“, „Heute aus“, Aufstehlicht aus
//!   pausieren sofort.
//! - **Nacht-Zustand:** `sleep_session` (Morgen, Folge, Stopp, beendet) wird
//!   beim Start gespeichert und erst als beendet markiert, wenn der Player
//!   den Stopp fertig meldet. Findet ein Neustart eine nicht beendete Nacht,
//!   startet die Lautstärke still und der Player hält das Hörbuch an
//!   (`Command::RecoverSleep`): nach einem Absturz nie plötzlich laut.
//!
//! Eltern-App: `WebEvent::SleepStart` (nach dem `WakeChanged` mit dem Start)
//! → [`App::sleep_start`], Ton sofort, auch bei offenen Einstellungen;
//! `WebEvent::SleepStop` („Hörbuch jetzt stoppen“) → [`App::sleep_stop_now`]
//! mit Ausblenden, das Rot läuft weiter.

use std::sync::Arc;
use std::time::Duration;

use slint::{Color, Image, ModelRc, SharedString, VecModel};

use cassetto_library::settings::{
    KEY_SLEEP_EPISODE, KEY_SLEEP_SESSION, KEY_SLEEP_STOP, SLEEP_STOP_END, SLEEP_STOP_OPTIONS,
    SleepSession,
};
use cassetto_library::wake::{self, StartState};
use cassetto_library::{Library, SleepItem};
use cassetto_player::player::{
    Command, SLEEP_FADE_MS, SleepInfo, SleepPhase, SleepPlan, SleepStop,
};

use crate::covers::{CoverJob, CoverKey, CoverKind};
use crate::menu::Page;
use crate::{App, NightTile};

/// Verläufe der Kacheln ohne Cover (wie im Konzept-Mockup)
const PLACEHOLDER: [(u32, u32); 5] = [
    (0x3a4bb8, 0x15183f),
    (0x2f8a7a, 0x0e2d2a),
    (0xc07a2d, 0x3d1f0b),
    (0x8a3fd6, 0x2a0f45),
    (0xc24a7a, 0x3a0f22),
];

/// Eine Kachel der Seite „Gute Nacht“.
pub struct NightItem {
    pub episode_id: i64,
    pub title: String,
    /// „Weiter bei Kapitel 4“ bzw. Dauer
    pub sub: String,
    /// Dauer: bei „Hörbuchende“ statt `sub` (das Hörbuch beginnt von vorn)
    pub length: String,
    pub progress: f32,
    pub colors: (u32, u32),
    pub job: Option<CoverJob>,
    pub cover: Option<Image>,
}

/// Zustand im UI-Thread.
#[derive(Default)]
pub struct Night {
    /// Liste der offenen Seite „Gute Nacht“
    pub items: Vec<NightItem>,
    /// Auswahl der Seite (`None`: Liste leer) und Stopp
    pub selected: Option<i64>,
    pub stop: u32,
    /// letzter Stand des Einschlafhörbuchs aus dem Player
    pub sleep: Option<SleepInfo>,
    /// Nacht mit Hörbuch (gespeichert als `sleep_session`)
    pub session: Option<SleepSession>,
    /// schon gesendeter Stopp dieser Nacht (`true`: mit Ausblenden)
    stop_sent: Option<bool>,
    /// Unterzeile „Mit Hörbuch …“ je (Folge, Stopp)
    choice: Option<((Option<i64>, u32), String)>,
    /// eigene Wahl (`sleep_episode`/`sleep_stop`) liegt noch in der
    /// Speicher-Warteschlange (Nummer des letzten `SaveSetting`): bis der
    /// Player sie verarbeitet hat, gelten Werte aus der Datenbank als älter
    pub pending_save: Option<u64>,
    /// Test-Abläufe (Zeitraffer): Stopp nach ms statt Minuten, Ausblenden
    pub test_stop_ms: Option<u64>,
    pub test_fade_ms: Option<u64>,
    /// seit dem Start der App gestartete Hörbücher (Sockellicht, Test-Ablauf)
    pub started: u32,
}

impl Night {
    /// Läuft in dieser Nacht ein Hörbuch (Stopp noch nicht fertig)?
    pub fn book_running(&self) -> bool {
        self.session.is_some_and(|s| !s.ended)
    }

    fn wants(&self, key: &CoverKey) -> bool {
        self.items
            .iter()
            .any(|i| i.job.as_ref().is_some_and(|j| j.key == *key))
    }
}

/// „38 Min“, „1 Std 10 Min“
pub fn duration_text(ms: i64) -> String {
    let min = (ms.max(0) as u64).div_ceil(60_000);
    match (min / 60, min % 60) {
        (0, m) => format!("{m} Min"),
        (h, 0) => format!("{h} Std"),
        (h, m) => format!("{h} Std {m} Min"),
    }
}

/// „Stopp nach 30 Min“ bzw. „Bis zum Hörbuchende“
pub fn stop_text(stop: u32) -> String {
    if stop == SLEEP_STOP_END {
        "Bis zum Hörbuchende".into()
    } else {
        format!("Stopp nach {stop} Min")
    }
}

/// Zeile unter dem Cover: angefangen „Weiter bei Kapitel N“, sonst Dauer.
pub fn item_sub(item: &SleepItem) -> String {
    match item.progress {
        Some(p) if !p.finished && (p.track_index > 0 || p.position_ms > 0) => {
            format!("Weiter bei Kapitel {}", p.track_index + 1)
        }
        _ => duration_text(item.episode.duration_ms),
    }
}

/// Unterzeile von „Mit Hörbuch …“: letzte Wahl, wenn sie noch in der
/// Liste steht.
pub fn choice_text(title: Option<&str>, stop: u32) -> String {
    match title {
        Some(t) => format!("{t} · {}", stop_text(stop)),
        None => "Hörbuch und Stopp wählen".into(),
    }
}

/// Nicht beendete Nacht beim Start (Neustart der App in der Nacht)?
pub fn session_to_recover(db: &Library) -> Option<SleepSession> {
    let s = db
        .setting(KEY_SLEEP_SESSION)
        .ok()
        .flatten()
        .and_then(|v| SleepSession::parse(&v))?;
    (!s.ended).then_some(s)
}

fn color(c: u32) -> Color {
    crate::color(c)
}

impl App {
    // ---------- Seite „Gute Nacht“ ----------

    /// „Mit Hörbuch …“ (startbar): Seite „Gute Nacht“ öffnen, nichts startet.
    /// Vorausgewählt das Hörbuch vom letzten Abend, sonst das erste.
    pub fn night_open(&self) {
        let items = self.night_items();
        let (last, stop) = {
            let s = &self.lib.borrow().settings;
            (s.sleep_episode, s.sleep_stop)
        };
        let selected = last
            .filter(|id| items.iter().any(|i| i.episode_id == *id))
            .or_else(|| items.first().map(|i| i.episode_id));
        log::info!(
            "AUFSTEHLICHT Gute Nacht: {} Einschlafhörbücher, gewählt {}, {}",
            items.len(),
            selected.map_or("ohne Hörbuch".to_string(), |id| format!("Folge {id}")),
            stop_text(stop)
        );
        {
            let mut n = self.night.borrow_mut();
            n.items = items;
            n.selected = selected;
            n.stop = stop;
        }
        self.menu.borrow_mut().go(Page::Night);
        self.update_wanted();
        self.refresh_settings();
        self.snapshot_later("wl-night-open", Duration::from_millis(500));
    }

    /// Liste aus der Bibliothek (Leseverbindung des UI-Threads; nur beim
    /// Öffnen der Seite).
    fn night_items(&self) -> Vec<NightItem> {
        let list = match self.db.sleep_items() {
            Ok(l) => l,
            Err(e) => {
                log::warn!("Einschlafhörbücher nicht lesbar: {e}");
                return Vec::new();
            }
        };
        let lib = self.lib.borrow();
        list.iter()
            .enumerate()
            .map(|(n, it)| {
                let e = &it.episode;
                // Folge einer Figur: deren Farben und Cover-Auftrag (erzeugte
                // Beispiel-Cover); eigene Folge: Spotify-Cover
                let (colors, job) = match lib.locate(e.id) {
                    Some((fi, i)) => {
                        let f = &lib.figures[fi];
                        (
                            (f.ch.color1, f.ch.color2),
                            lib.cover_job(fi, i, CoverKind::Episode),
                        )
                    }
                    None => (
                        PLACEHOLDER[n % PLACEHOLDER.len()],
                        e.cover_key.as_deref().map(|k| CoverJob {
                            key: CoverKey::new(e.id, CoverKind::Episode, k),
                            file: Arc::from(k),
                            sample: None,
                        }),
                    ),
                };
                let progress = match it.progress {
                    Some(p) if !p.finished => {
                        let durations: Vec<i64> = self
                            .db
                            .tracks(e.id)
                            .unwrap_or_default()
                            .iter()
                            .map(|t| t.duration_ms)
                            .collect();
                        crate::view::fraction(&durations, p.track_index, p.position_ms)
                    }
                    _ => 0.0,
                };
                let cover = job.as_ref().and_then(|j| self.cached(j.key));
                NightItem {
                    episode_id: e.id,
                    title: e.title.clone(),
                    sub: item_sub(it),
                    length: duration_text(e.duration_ms),
                    progress,
                    colors,
                    job,
                    cover,
                }
            })
            .collect()
    }

    /// Cover-Aufträge der offenen Seite (für `update_wanted`).
    pub fn night_cover_jobs(&self) -> Vec<CoverJob> {
        if !(self.menu.borrow().is_open() && self.menu.borrow().page() == Page::Night) {
            return Vec::new();
        }
        self.night
            .borrow()
            .items
            .iter()
            .filter(|i| i.cover.is_none())
            .filter_map(|i| i.job.clone())
            .collect()
    }

    /// Gehört ein Cover zur Seite „Gute Nacht“?
    pub fn night_wants_cover(&self, key: &CoverKey) -> bool {
        self.night.borrow().wants(key)
    }

    /// Cover geladen: in die Kachel.
    pub fn night_cover_loaded(&self, key: &CoverKey, img: &Image) {
        let mut hit = false;
        for i in self.night.borrow_mut().items.iter_mut() {
            if i.job.as_ref().is_some_and(|j| j.key == *key) {
                i.cover = Some(img.clone());
                hit = true;
            }
        }
        if hit && self.menu.borrow().page() == Page::Night {
            self.refresh_settings();
        }
    }

    /// Kachel `i` (1-basiert) antippen: wählt das Hörbuch.
    pub fn night_pick(&self, i: i32) {
        self.note_activity();
        let Some(id) = (i > 0)
            .then(|| {
                self.night
                    .borrow()
                    .items
                    .get(i as usize - 1)
                    .map(|it| it.episode_id)
            })
            .flatten()
        else {
            return;
        };
        self.night.borrow_mut().selected = Some(id);
        log::info!("AUFSTEHLICHT Gute Nacht: Folge {id} gewählt");
        self.refresh_settings();
    }

    /// Chip „Stopp nach“ (Minuten, 0 = Hörbuchende).
    pub fn night_stop(&self, stop: i32) {
        self.note_activity();
        let stop = stop.max(0) as u32;
        if !SLEEP_STOP_OPTIONS.contains(&stop) || self.night.borrow().selected.is_none() {
            return;
        }
        self.night.borrow_mut().stop = stop;
        log::info!("AUFSTEHLICHT Gute Nacht: {}", stop_text(stop));
        self.refresh_settings();
    }

    /// „Rot starten“: Wahl speichern, Aufstehlicht starten, Hörbuch
    /// abspielen. Ohne gewähltes Hörbuch (Liste leer geworden) nichts.
    pub fn night_start(&self) {
        self.note_activity();
        let (selected, stop) = {
            let n = self.night.borrow();
            (n.selected, n.stop)
        };
        if selected.is_none() {
            log::info!("AUFSTEHLICHT Rot starten übergangen: kein Hörbuch gewählt");
            return;
        }
        // merken für den nächsten Abend (Speicher sofort, SQLite über den
        // Wiedergabe-Thread wie alle Einstellungen am Gerät)
        {
            let mut lib = self.lib.borrow_mut();
            lib.settings.sleep_episode = selected;
            lib.settings.sleep_stop = stop;
        }
        let value = selected.map(|id| id.to_string()).unwrap_or_default();
        self.player
            .send(Command::SaveSetting(KEY_SLEEP_EPISODE.into(), value));
        let seq = self.player.send(Command::SaveSetting(
            KEY_SLEEP_STOP.into(),
            stop.to_string(),
        ));
        {
            let mut n = self.night.borrow_mut();
            n.choice = None;
            n.pending_save = Some(seq);
        }
        log::info!(
            "AUFSTEHLICHT Rot starten: {}",
            selected.map_or("ohne Hörbuch".to_string(), |id| format!(
                "Einschlafhörbuch Folge {id}, {}",
                stop_text(stop)
            ))
        );
        let state = self
            .wake_compute()
            .0
            .map(|now| wake::start_state(&now, &self.wake_settings()));
        match state {
            Some(StartState::Ready { .. }) => {
                self.wake_start_ready();
            }
            // inzwischen schon gestartet (z. B. aus der Eltern-App): Rot
            // läuft, Einstellungen zu, Hörbuch trotzdem
            Some(StartState::Started { .. }) => {
                log::info!("AUFSTEHLICHT Rot starten: schon gestartet, nur noch Hörbuch");
                if self.menu.borrow().is_open() {
                    self.close_settings();
                }
            }
            other => {
                // nicht mehr startbar (z. B. Aufstehzeit vorbei): zurück auf
                // die Aufstehlicht-Seite, dort steht warum
                log::info!("AUFSTEHLICHT Rot starten übergangen: {other:?}");
                self.menu.borrow_mut().go(Page::Wake);
                self.refresh_settings();
                return;
            }
        }
        if let Some(id) = selected {
            self.sleep_start(id, stop);
        }
    }

    /// Hat die Liste Hörbücher? Nicht zwischengespeichert: Aufnehmen und
    /// Importieren in der Eltern-App melden dem Gerät nichts (Seite
    /// Aufstehlicht frischt im Takt des Aufstehlichts auf).
    pub fn night_has_books(&self) -> bool {
        self.db.has_sleep_items().unwrap_or(false)
    }

    /// Unterzeile von „Mit Hörbuch …“ (zwischengespeichert je Wahl).
    pub fn night_choice(&self) -> String {
        let (last, stop) = {
            let s = &self.lib.borrow().settings;
            (s.sleep_episode, s.sleep_stop)
        };
        if let Some((k, t)) = &self.night.borrow().choice
            && *k == (last, stop)
        {
            return t.clone();
        }
        let title = last
            .filter(|id| self.db.is_sleep_item(*id).unwrap_or(false))
            .and_then(|id| self.db.episode(id).ok())
            .map(|e| e.title);
        let text = choice_text(title.as_deref(), stop);
        self.night.borrow_mut().choice = Some(((last, stop), text.clone()));
        text
    }

    /// Unterzeile neu bestimmen (Einstellungen geöffnet, Bibliothek
    /// geändert: Die Liste pflegt die Eltern-App).
    pub fn night_forget_choice(&self) {
        self.night.borrow_mut().choice = None;
    }

    /// Kacheln für `SettingsView`.
    pub fn night_tiles(&self) -> (ModelRc<NightTile>, i32, i32) {
        let n = self.night.borrow();
        // „Hörbuchende“ beginnt von vorn: Dauer statt Hörstand
        let whole = n.stop == SLEEP_STOP_END;
        let tiles: Vec<NightTile> = n
            .items
            .iter()
            .map(|i| NightTile {
                title: SharedString::from(i.title.as_str()),
                sub: SharedString::from(if whole { &i.length } else { &i.sub }.as_str()),
                progress: if whole { 0.0 } else { i.progress },
                c1: color(i.colors.0),
                c2: color(i.colors.1),
                has_cover: i.cover.is_some(),
                cover: i.cover.clone().unwrap_or_default(),
            })
            .collect();
        let selected = n
            .selected
            .and_then(|id| n.items.iter().position(|i| i.episode_id == id))
            .map_or(0, |p| p as i32 + 1);
        (ModelRc::new(VecModel::from(tiles)), selected, n.stop as i32)
    }

    // ---------- Hörbuch starten und stoppen ----------

    /// Einschlafhörbuch starten (Gerät: „Rot starten“; Eltern-App:
    /// `WebEvent::SleepStart` nach „Jetzt starten“). Nur mit gestartetem Aufstehlicht für diesen Morgen
    /// und nur Folgen aus der Liste. Einzige Ausnahme der Rot-Sperre.
    pub fn sleep_start(&self, episode: i64, stop: u32) -> bool {
        let s = self.wake_settings();
        let Some(now) = self.wake_compute().0 else {
            log::info!("AUFSTEHLICHT Einschlafhörbuch übergangen: Uhrzeit nicht sicher");
            return false;
        };
        let StartState::Started { morning, .. } = wake::start_state(&now, &s) else {
            log::info!("AUFSTEHLICHT Einschlafhörbuch übergangen: nur nach „Jetzt starten“");
            return false;
        };
        // läuft oder blendet für diesen Morgen schon eins aus: nicht von vorn
        // (Doppeltipp, zweites Handy, „Rot starten“ am Gerät). Ein sofortiger
        // Stopp (Start zurückgenommen) ist erledigt, auch wenn der Player das
        // Ende noch nicht gemeldet hat: Ein neuer Start löst ihn ab. Eine
        // hängengebliebene Nacht eines anderen Morgens sperrt nicht.
        {
            let n = self.night.borrow();
            if let Some(cur) = n
                .session
                .filter(|c| !c.ended && c.morning == morning && n.stop_sent != Some(false))
            {
                log::info!(
                    "AUFSTEHLICHT Einschlafhörbuch Folge {episode} übergangen: Folge {} läuft bzw. wird ausgeblendet",
                    cur.episode
                );
                return false;
            }
        }
        if !self.db.is_sleep_item(episode).unwrap_or(false) {
            log::warn!(
                "AUFSTEHLICHT Einschlafhörbuch übergangen: Folge {episode} nicht in der Liste"
            );
            return false;
        }
        let stop = if SLEEP_STOP_OPTIONS.contains(&stop) {
            stop
        } else {
            30
        };
        let (test_stop, test_fade) = {
            let n = self.night.borrow();
            (n.test_stop_ms, n.test_fade_ms)
        };
        let fade_ms = test_fade.unwrap_or(SLEEP_FADE_MS);
        let (plan_stop, ahead_ms) = if stop == SLEEP_STOP_END {
            (SleepStop::BookEnd, 0)
        } else {
            let ms = test_stop.unwrap_or(stop as u64 * 60_000);
            (SleepStop::After(ms), ms)
        };
        log::info!(
            "AUFSTEHLICHT Rot: Einschlafhörbuch Folge {episode} erlaubt (Ausnahme der Sperre), {}{}",
            stop_text(stop),
            if test_stop.is_some() || test_fade.is_some() {
                format!(" (Zeitraffer: {ahead_ms} ms, Ausblenden {fade_ms} ms)")
            } else {
                String::new()
            }
        );
        // Nacht zuerst speichern: Stürzt die App gleich nach dem Start ab,
        // weiß der Neustart vom Hörbuch (Ausgang still, Quelle anhalten)
        let session = SleepSession {
            morning,
            episode,
            stop_at: crate::unix_now() + (ahead_ms / 1000) as i64,
            book_end: stop == SLEEP_STOP_END,
            ended: false,
        };
        {
            let mut n = self.night.borrow_mut();
            n.session = Some(session);
            n.stop_sent = None;
            n.sleep = None;
            n.started += 1;
        }
        self.player.send(Command::SaveSetting(
            KEY_SLEEP_SESSION.into(),
            session.to_json(),
        ));
        let seq = self.player.send(Command::PlaySleep(SleepPlan {
            episode,
            stop: plan_stop,
            fade_ms,
        }));
        self.night_now_playing(episode, seq);
        // sofort Orange, nicht erst mit dem nächsten Takt
        self.light_update();
        true
    }

    /// „Läuft gerade“ wie nach dem Antippen einer Folge (ohne Seitenwechsel):
    /// Pill zeigt das Hörbuch bzw. – Figur „Einschlafen“ – nichts, nie die
    /// Folge vom Abend (Play darin startete sonst das Hörbuch).
    fn night_now_playing(&self, episode: i64, seq: u64) {
        {
            let mut st = self.state.borrow_mut();
            st.play_seq = seq;
            st.now_playing = Some(episode);
            st.snapshot = None;
        }
        let ui = self.ui();
        ui.set_now_playing(self.now_playing_struct(self.player_cover(episode)));
        ui.set_playing(false);
        self.update_wanted();
    }

    /// Hörbuch dieser Nacht beenden: `fade` mit Ausblenden (Aufstehzeit,
    /// Eltern-App „Hörbuch jetzt stoppen“), sonst sofort pausiert. Läuft
    /// keins, passiert nichts.
    pub fn sleep_stop_now(&self, fade: bool, why: &str) {
        let send = {
            let n = self.night.borrow();
            // einmal je Art; „sofort“ darf ein laufendes Ausblenden ablösen
            n.book_running() && n.stop_sent.is_none_or(|f| f && !fade)
        };
        if !send {
            return;
        }
        // Stopp beginnt jetzt: sofort speichern, damit die Eltern-App
        // (`sleep_status`) „Wird ausgeblendet …“ zeigt, auch nach Neuladen und
        // auf einem zweiten Handy. „Beendet“ setzt weiter erst die Meldung des
        // Players (`night_on_snapshot`): Ein Absturz während des Ausblendens
        // startet still.
        let saved = {
            let mut n = self.night.borrow_mut();
            n.stop_sent = Some(fade);
            n.session.as_mut().map(|s| {
                s.stop_at = s.stop_at.min(crate::unix_now());
                s.book_end = false;
                s.to_json()
            })
        };
        if let Some(v) = saved {
            self.player
                .send(Command::SaveSetting(KEY_SLEEP_SESSION.into(), v));
        }
        log::info!(
            "AUFSTEHLICHT Einschlafhörbuch {} ({why})",
            if fade {
                "wird ausgeblendet"
            } else {
                "sofort pausiert"
            }
        );
        self.player.send(Command::StopSleep { fade });
    }

    /// Änderung am Aufstehlicht beendet den Start (zurückgenommen, „Heute
    /// aus“ für diesen Morgen, ausgeschaltet): Hörbuch sofort pausieren.
    pub fn night_after_wake_patch(&self, patch: &cassetto_library::settings::WakePatch) {
        // „Heute aus“ nur für den Morgen dieser Nacht (ein anderer Morgen
        // berührt das laufende Hörbuch nicht)
        let skip_this = matches!(patch.skip, Some(Some(day))
            if self.night.borrow().session.is_some_and(|s| s.morning == day));
        let why = if skip_this {
            "Heute aus"
        } else if patch.start == Some(None) {
            "Start zurückgenommen"
        } else if patch.enabled == Some(false) {
            "Aufstehlicht aus"
        } else {
            return;
        };
        self.sleep_stop_now(false, why);
    }

    /// Takt des Aufstehlichts: nicht mehr Rot (Aufstehzeit, Fenster aus) →
    /// Hörbuch beenden; ab der Aufstehzeit mit Ausblenden.
    pub fn night_on_wake_state(&self, state: wake::WakeState) {
        match state {
            wake::WakeState::Red => {}
            wake::WakeState::Fade(_) | wake::WakeState::Green => {
                self.sleep_stop_now(true, "Aufstehzeit")
            }
            wake::WakeState::Off => self.sleep_stop_now(false, "Aufstehlicht nicht mehr an"),
        }
    }

    /// Stand des Players: Stopp fertig → Nacht als beendet speichern.
    pub fn night_on_snapshot(&self, info: Option<SleepInfo>) {
        let ended = {
            let mut n = self.night.borrow_mut();
            let before = std::mem::replace(&mut n.sleep, info);
            if before.map(|b| b.phase) != info.map(|i| i.phase)
                && let Some(i) = info
            {
                log::info!(
                    "AUFSTEHLICHT Einschlafhörbuch Folge {}: {:?}{}",
                    i.episode_id,
                    i.phase,
                    if i.finished { " (zu Ende gehört)" } else { "" }
                );
            }
            let stopped = n.stop_sent.is_some();
            let Some(s) = n.session.as_mut() else {
                return;
            };
            // Stopp-Zeitpunkt vom Player (bei „Hörbuchende“ erst dort bekannt);
            // nach einem Stopp von außen gilt dessen Zeitpunkt
            if let Some(i) = info
                && i.episode_id == s.episode
                && i.phase == SleepPhase::Playing
                && !s.ended
                && !stopped
                && i.stop_at != s.stop_at
            {
                s.stop_at = i.stop_at;
                let v = s.to_json();
                drop(n);
                self.player
                    .send(Command::SaveSetting(KEY_SLEEP_SESSION.into(), v));
                return;
            }
            let done = match info {
                Some(i) if i.episode_id == s.episode => i.phase == SleepPhase::Done,
                // andere Folge gestartet bzw. Player hat es vergessen
                _ => true,
            };
            if s.ended || !done {
                return;
            }
            s.ended = true;
            *s
        };
        log::info!(
            "AUFSTEHLICHT Einschlafhörbuch für diese Nacht vorbei (Folge {})",
            ended.episode
        );
        self.player.send(Command::SaveSetting(
            KEY_SLEEP_SESSION.into(),
            ended.to_json(),
        ));
    }

    /// Start der App: nicht beendete Nacht → Hörbuch angehalten lassen.
    pub fn night_recover(&self, s: SleepSession) {
        log::warn!(
            "AUFSTEHLICHT Neustart in der Nacht (Morgen {}): Einschlafhörbuch Folge {} bleibt angehalten, Stopp gilt als erreicht",
            s.morning,
            s.episode
        );
        self.night.borrow_mut().session = Some(s);
        let seq = self.player.send(Command::RecoverSleep(s.episode));
        self.night_now_playing(s.episode, seq);
    }

    /// Jede Nummer eines verarbeiteten Befehls (`Snapshot::seq`): eigene
    /// Speicherung der Wahl erledigt?
    pub fn night_note_seq(&self, seq: u64) {
        let mut n = self.night.borrow_mut();
        if n.pending_save.is_some_and(|p| seq >= p) {
            n.pending_save = None;
        }
    }

    /// Wahl aus der Datenbank (Eltern-App) übernehmen, solange die eigene
    /// Speicherung nicht mehr aussteht; sonst gilt die eigene (neuer).
    pub fn night_take_settings(&self, db: &mut cassetto_library::Settings) {
        let pending = self.night.borrow().pending_save.is_some();
        let lib = self.lib.borrow();
        if pending {
            db.sleep_episode = lib.settings.sleep_episode;
            db.sleep_stop = lib.settings.sleep_stop;
        } else if (db.sleep_episode, db.sleep_stop)
            != (lib.settings.sleep_episode, lib.settings.sleep_stop)
        {
            log::info!(
                "AUFSTEHLICHT Gute Nacht aus der Eltern-App: {}, {}",
                db.sleep_episode
                    .map_or("ohne Hörbuch".to_string(), |id| format!("Folge {id}")),
                stop_text(db.sleep_stop)
            );
        }
    }

    /// Liste oder Wahl geändert (Eltern-App): Wahl außerhalb der Liste
    /// verwerfen, Unterzeile neu, offene Seite „Gute Nacht“ neu laden; ein
    /// laufendes Hörbuch, das nicht mehr in der Liste steht, sofort stoppen.
    pub fn night_list_changed(&self) {
        self.night_forget_choice();
        let last = self.lib.borrow().settings.sleep_episode;
        if let Some(id) = last
            && !self.db.is_sleep_item(id).unwrap_or(false)
        {
            log::info!(
                "AUFSTEHLICHT Gute Nacht: Folge {id} nicht mehr in der Liste, Wahl verworfen"
            );
            self.lib.borrow_mut().settings.sleep_episode = None;
        }
        let gone = self
            .night
            .borrow()
            .session
            .filter(|s| !s.ended)
            .filter(|s| !self.db.is_sleep_item(s.episode).unwrap_or(false));
        if let Some(s) = gone {
            // still anhalten; „beendet“ setzt erst die Meldung des Players
            // (`night_on_snapshot`), damit ein Absturz dazwischen still startet
            self.sleep_stop_now(false, "aus der Liste entfernt");
            log::info!(
                "AUFSTEHLICHT Einschlafhörbuch Folge {} aus der Liste entfernt: gestoppt",
                s.episode
            );
        }
        if self.menu.borrow().is_open() && self.menu.borrow().page() == Page::Night {
            let items = self.night_items();
            {
                let mut n = self.night.borrow_mut();
                let keep = n
                    .selected
                    .filter(|id| items.iter().any(|i| i.episode_id == *id))
                    .or_else(|| items.first().map(|i| i.episode_id));
                n.selected = keep;
                n.items = items;
            }
            self.update_wanted();
            self.refresh_settings();
        } else if self.menu.borrow().is_open() {
            self.refresh_settings();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts() {
        assert_eq!(duration_text(38 * 60_000), "38 Min");
        assert_eq!(duration_text(70 * 60_000), "1 Std 10 Min");
        assert_eq!(duration_text(120 * 60_000), "2 Std");
        assert_eq!(duration_text(10_000), "1 Min");
        assert_eq!(stop_text(30), "Stopp nach 30 Min");
        assert_eq!(stop_text(0), "Bis zum Hörbuchende");
        assert_eq!(
            choice_text(Some("Mondbär"), 30),
            "Mondbär · Stopp nach 30 Min"
        );
        assert_eq!(choice_text(None, 30), "Hörbuch und Stopp wählen");
    }
}
