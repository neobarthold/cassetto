//! Aufstehlicht am Gerät: vor der Aufstehzeit „Zu früh“ (Rot), ab der
//! Aufstehzeit 5 min Übergang, dann „Aufstehen“ (Grün). Zeitlogik in
//! [`cassetto_library::wake`], Aussehen aus `wake_look` (Lichtlabor), gezeichnet
//! wie im Lichtlabor (`ui/wakelight.slint` nutzt `LightView`).
//!
//! Anzeige ([`Show`]):
//! - **Rot** sperrt: Beginnt Rot, wechselt die Oberfläche sofort zum Licht
//!   (auch aus dem Display-Schlaf). Berührung zeigt 10 s den dunklen Hinweis
//!   „Noch schlafen · Aufstehen ab 07:00“, dann wieder das Licht; keine
//!   Startseite, keine neue Wiedergabe ([`App::playback_locked`]). Eine schon
//!   laufende Wiedergabe läuft bis Auto-Pause oder Folgenende weiter. Einzige
//!   Ausnahme: das Einschlafhörbuch aus „Rot starten“ (`night.rs`); es endet
//!   zur Aufstehzeit (Ausblenden) bzw. sofort, wenn der Start zurückgenommen,
//!   der Morgen ausgesetzt oder das Aufstehlicht ausgeschaltet wird.
//! - **Grün** ersetzt den schwarzen Schlafbildschirm: Wach bleibt die
//!   Oberfläche wie immer; schläft das Display ein, erscheint das Licht.
//!   Berührung weckt in die Oberfläche (die Berührung löst nichts aus). Läuft
//!   beim Beginn von Grün das Licht (Rot), geht es per Übergang hinein.
//! - Endet das Fenster (oder wird es ausgeschaltet/ausgesetzt), während das
//!   Licht zu sehen ist: Display-Schlaf wie heute (Beleuchtung aus).
//!
//! Ausweg für Eltern: Im Rot irgendwo [`END_HOLD`] (5 s) halten setzt den
//! Morgen aus wie „Heute aus“ (auch ein Start von Hand entfällt) und zeigt die
//! Oberfläche (wie vor dem Rot). Nichts davon ist zu sehen, auch kein Fortschritt beim Halten;
//! kürzer gehalten ist es ein Tippen (Hinweis). „Wieder an“ (Einstellungen,
//! Eltern-App) bringt den Zeitplan zurück; ein Start von Hand läuft neu über
//! „Ohne Hörbuch“ bzw. „Mit Hörbuch …“. Solange die Einstellungen
//! offen sind (auch das Lichtlabor), gibt es kein Licht.
//!
//! Start von Hand: Einstellungen → Seite „Aufstehlicht“ (zeigt, was gilt,
//! und startet; Zeiten, An/Aus und „Heute aus“ auf der Unterseite
//! „Einstellungen“). „Ohne Hörbuch“ startet sofort; „Mit Hörbuch …“ öffnet
//! die Seite „Gute Nacht“ (Hörbuch und Stopp wählen, `night.rs`), dort
//! „Rot starten“. Start schaltet an, setzt `wake_start` auf den nächsten
//! Morgen ([`wake::start_state`]), schließt die Einstellungen und geht sofort
//! ins Rot; zur Aufstehzeit Übergang und Grün wie immer.
//!
//! Licht nur mit sicherer Uhrzeit ([`cassetto_library::wake::time_synced`]).
//! Beleuchtung auf die Stufen aus `wake_look` (umgerechnet auf
//! `max_brightness`), gemerkt und gesichert über [`crate::dimmer::Dimmer`]
//! wie im Lichtlabor. Lässt sich die Stufe nicht sichern (Datei nicht
//! schreibbar, Stufe unlesbar), gibt es kein Licht in voller Helligkeit: Die
//! Sperre bleibt, der Bildschirm ist dunkel wie im Schlaf ([`Wake::dark`]);
//! nur der Hinweis „Noch schlafen“ erscheint dann in der jetzigen Stufe.
//!
//! Neustart im Fenster ([`start_in_light`], [`keep_light_on_exit`]): Das
//! Programmende lässt sichtbares Licht in seiner Stufe (die Datei
//! `backlight-restore` bleibt die Sicherung), der Start geht direkt in die
//! Lichtstufe statt erst voll an. Takt: alle 15 s, im Übergang jede Sekunde
//! (wenn das Licht zu sehen oder das Sockellicht eingebaut ist), in der
//! Vorschau der Eltern-App alle 100 ms; ruhiges Licht zeichnet zwischen den
//! Takten nichts neu (unveränderte Ansicht wird nicht gesetzt).

use std::time::Duration;

use cassetto_library::settings::{WakePatch, WakeSettings, rescale_level};
use cassetto_library::wake::{self, LocalTime, StartState, WakeNow, WakeState, WakeStatus};
use slint::TimerMode;

use crate::dimmer::After;
use crate::lightlab::{self, LEVEL_REF, Slot};
use crate::menu::Page;
use crate::{App, WakeView};

/// Takt außerhalb des Übergangs
pub const TICK: Duration = Duration::from_secs(15);
/// Takt im Übergang (Form und Beleuchtung schrittweise)
const FADE_TICK: Duration = Duration::from_secs(1);
/// Takt der Vorschau (wie das Lichtlabor-„Ablauf“)
const PREVIEW_TICK: Duration = Duration::from_millis(100);
/// Hinweis „Noch schlafen“ so lange nach der letzten Berührung
pub const HINT: Duration = Duration::from_secs(10);
/// Rot beenden (Morgen aussetzen): so lange irgendwo aufs Licht halten
pub const END_HOLD: Duration = Duration::from_secs(5);
/// Vorschau: „Zu früh“ und Übergang wie das Lichtlabor-„Ablauf“, dann
/// „Aufstehen“ bis zum Ende (zusammen ≈ 13 s)
pub const PREVIEW: Duration = Duration::from_secs(13);
/// Schrittweite der Uhrzeiten am Gerät
pub const STEP_MIN: i32 = 5;

/// Was das Display zeigt (zusätzlich zu Oberfläche bzw. Schlaf).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Show {
    #[default]
    None = 0,
    Light = 1,
    /// dunkler Hinweis „Noch schlafen“ (nur Rot)
    Hint = 2,
}

/// Zustand vor der Vorschau (dorthin geht es danach zurück).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Before {
    Awake,
    Asleep,
    Light,
}

/// Zustand des Aufstehlichts im UI-Thread.
#[derive(Debug)]
pub struct Wake {
    /// zuletzt berechnet (ohne sichere Uhrzeit: aus)
    pub now: WakeNow,
    /// zuletzt geloggter Stand der Uhrzeit-Synchronisation
    pub synced: Option<bool>,
    pub show: Show,
    /// Hinweis bis (ms, `App::mono_ms`)
    pub hint_until: u64,
    /// Vorschau (Eltern-App) seit (ms), Zustand davor
    preview: Option<(u64, Before)>,
    /// laufendes Intervall des Takts
    tick: Duration,
    /// abgewiesene Starts der Wiedergabe (Test-Ablauf)
    pub blocked: u32,
    /// Licht nicht gesichert ([`crate::dimmer::Dimmer::begin`] gescheitert):
    /// Sperre ja, aber schwarz und Beleuchtung aus (Hinweis: an)
    pub dark: bool,
    /// zuletzt geschaltet im Dunkel-Fall (nur Änderungen schreiben)
    dark_lit: Option<bool>,
    /// Halten im Rot seit (ms, `App::mono_ms`), siehe [`END_HOLD`]
    hold_since: Option<u64>,
}

impl Default for Wake {
    fn default() -> Self {
        Self {
            now: off(),
            synced: None,
            show: Show::None,
            hint_until: 0,
            preview: None,
            tick: Duration::ZERO,
            blocked: 0,
            dark: false,
            dark_lit: None,
            hold_since: None,
        }
    }
}

fn off() -> WakeNow {
    WakeNow {
        state: WakeState::Off,
        morning: None,
        skipped: false,
        wake_min: 0,
        green_end_min: 0,
    }
}

/// Anteil „Aufstehen“ der Vorschau nach `t_ms` (wie das Lichtlabor-„Ablauf“).
pub fn preview_mix(t_ms: u64) -> f32 {
    let first = lightlab::SEQ_FIRST.as_millis() as u64;
    let fade = lightlab::SEQ_FADE.as_millis() as u64;
    if t_ms < first {
        0.0
    } else {
        ((t_ms - first) as f32 / fade as f32).min(1.0)
    }
}

/// Beleuchtung zwischen „Zu früh“ (`a`) und „Aufstehen“ (`b`), in ganzen
/// Stufen (gerundet).
pub fn level_at(a: u32, b: u32, mix: f32) -> u32 {
    let v = a as f32 + (b as f32 - a as f32) * mix.clamp(0.0, 1.0);
    v.round().max(1.0) as u32
}

/// Uhrzeit um ±5 min auf das 5-min-Raster (06:47 + 5 → 06:50), über
/// Mitternacht weiter.
pub fn step_time(min: u32, delta: i32) -> u32 {
    let m = min as i32;
    let step = STEP_MIN;
    let next = if delta >= 0 {
        (m / step + 1) * step
    } else {
        (m + step - 1) / step * step - step
    };
    next.rem_euclid(1440) as u32
}

/// Start: Liegt die Uhrzeit im Fenster, gleich ins Licht (Beleuchtung nicht
/// erst voll an)? Rot immer (sperrt ohnehin); Übergang/Grün nur, wenn das
/// Licht vor dem Ende zu sehen war (`restore_pending`: Datei
/// `backlight-restore` liegt) – sonst normale Oberfläche wie bisher.
pub fn start_in_light(state: WakeState, restore_pending: bool) -> bool {
    match state {
        WakeState::Red => true,
        WakeState::Fade(_) | WakeState::Green => restore_pending,
        WakeState::Off => false,
    }
}

/// Zustand beim Start, bevor es die App gibt (gleiche Regeln: nur mit
/// sicherer Uhrzeit).
pub fn state_at_start(s: &WakeSettings) -> WakeState {
    if !wake::time_synced() {
        return WakeState::Off;
    }
    wake::now_local().map_or(WakeState::Off, |n| wake::wake_state(&n, s))
}

/// Programmende: Licht so lassen (kein Zurück auf volle Stufe, kein
/// Aufblitzen vor dem Neustart)? Nur echtes, gesichertes Licht; eine
/// Vorschau oder das dunkle Ersatzbild enden wie bisher.
pub fn keep_light_on_exit(show: Show, preview: bool, secured: bool) -> bool {
    show != Show::None && !preview && secured
}

/// Text für das Gerät: „Jetzt: Rot bis 07:00“, „Aus“, „Uhrzeit noch nicht sicher“
pub fn device_status(st: &WakeStatus) -> String {
    match st {
        WakeStatus::Disabled => "Aus".into(),
        WakeStatus::Unsynced => "Uhrzeit noch nicht sicher".into(),
        other => format!("Jetzt: {}", other.text()),
    }
}

/// Felder der Seiten „Aufstehlicht“ und „Einstellungen“ (Aufstehlicht)
pub struct PageFields {
    pub on: bool,
    pub time: String,
    pub weekend: String,
    pub status: String,
    pub sub: String,
    /// Was gilt: „Aufstehen · Di 15.12.“, Uhrzeit dieses Morgens, beide Zeiten
    pub morning: String,
    pub morning_time: String,
    /// Aufstehzeit gilt (an und dieser Morgen nicht ausgesetzt)
    pub active: bool,
    pub plan: String,
    pub skipped: bool,
    pub can_skip: bool,
    /// Knopf „Heute aus“ / „Morgen früh aus“ / „Wieder an“ und Zeile darunter
    pub skip_title: String,
    pub skip_sub: String,
    /// Start: „Ohne Hörbuch“ bzw. „Start zurücknehmen“ und Zeile darunter
    pub started: bool,
    pub can_start: bool,
    pub start_title: String,
    pub start_sub: String,
    /// „Mit Hörbuch …“: antippbar (startbar und Liste nicht leer), Zeile
    pub book_ok: bool,
    pub book_sub: String,
}

/// „Heute aus“ für `morning` (Knopf, Eltern-App, Halten im Rot): ein Start
/// für denselben Morgen entfällt mit.
pub fn skip_patch(s: &WakeSettings, morning: wake::Date) -> WakePatch {
    WakePatch {
        skip: Some(Some(morning)),
        start: (s.start == Some(morning)).then_some(None),
        ..WakePatch::default()
    }
}

/// Start am Gerät: Titel und Zeile des ersten Knopfs („Ohne Hörbuch“ bzw.
/// gestartet „Start zurücknehmen“), antippbar. Ohne sichere Uhrzeit nicht.
pub fn start_texts(st: Option<StartState>) -> (String, String, bool) {
    match st {
        Some(st @ StartState::Started { .. }) => {
            let (title, sub) = st.texts();
            (title.into(), sub, true)
        }
        Some(st) => (
            "Ohne Hörbuch".into(),
            st.texts().1,
            matches!(st, StartState::Ready { .. }),
        ),
        None => (
            "Ohne Hörbuch".into(),
            "Erst mit sicherer Uhrzeit".into(),
            false,
        ),
    }
}

/// Knopf „Mit Hörbuch …“: Zeile und antippbar. Startbar: letzte Wahl der
/// Seite „Gute Nacht“ (`choice`, z. B. „Mondbär · Stopp nach 30 Min“) bzw.
/// Hinweis auf die leere Liste; sonst derselbe Grund wie „Ohne Hörbuch“.
pub fn book_texts(
    start: &(String, String, bool),
    started: bool,
    choice: &str,
    has_books: bool,
) -> (String, bool) {
    if started || !start.2 {
        (start.1.clone(), false)
    } else if !has_books {
        ("Erst Hörbücher in der Eltern-App hinzufügen".into(), false)
    } else {
        (choice.into(), true)
    }
}

/// Knopf „Heute aus“ am Gerät: Titel und Zeile (gleiche Wörter wie die
/// Eltern-App). Ohne sichere Uhrzeit kein Morgen.
pub fn skip_texts(
    now: Option<&LocalTime>,
    morning: Option<wake::Date>,
    skipped: bool,
) -> (String, String) {
    match (now, morning) {
        (Some(n), Some(m)) => {
            let day = wake::day_label(m);
            (
                wake::skip_button(n, m, skipped).into(),
                if skipped {
                    format!("Aus für {day}")
                } else {
                    format!("Nur {day}, danach wieder an")
                },
            )
        }
        _ => ("Heute aus".into(), "Erst mit sicherer Uhrzeit".into()),
    }
}

impl App {
    pub(crate) fn wake_settings(&self) -> WakeSettings {
        self.lib.borrow().settings.wake
    }

    /// Jetzt (nur mit sicherer Uhrzeit) und Zustand; Wechsel der
    /// Synchronisation einmal loggen.
    pub(crate) fn wake_compute(&self) -> (Option<LocalTime>, WakeNow) {
        let s = self.wake_settings();
        let synced = wake::time_synced();
        let now = if synced { wake::now_local() } else { None };
        if s.enabled {
            let before = self.wake.borrow_mut().synced.replace(synced);
            if before != Some(synced) {
                if synced {
                    log::info!(
                        "AUFSTEHLICHT Uhrzeit synchronisiert ({})",
                        now.map(|n| n.to_string()).unwrap_or_default()
                    );
                } else {
                    log::warn!(
                        "AUFSTEHLICHT Uhrzeit nicht synchronisiert ({}) – kein Licht, keine Sperre",
                        wake::timesync_file()
                            .map(|f| f.display().to_string())
                            .unwrap_or_default()
                    );
                }
            }
        }
        let w = now.map_or_else(off, |n| wake::wake_now(&n, &s));
        (now, w)
    }

    /// Rot gerade jetzt? Dann keine neue Wiedergabe (alle Wege: Tippen,
    /// Test-Abläufe). `what` steht im Log. Einzige Ausnahme, die hier gar
    /// nicht vorbeikommt: der Start des Einschlafhörbuchs
    /// ([`App::sleep_start`], nur nach „Jetzt starten“).
    pub fn playback_locked(&self, what: &str) -> bool {
        if self.wake_compute().1.state != WakeState::Red {
            return false;
        }
        self.wake.borrow_mut().blocked += 1;
        log::info!("AUFSTEHLICHT Rot: {what} abgewiesen (Wiedergabe gesperrt)");
        true
    }

    /// Takt starten (einmal nach dem Start). `light`: im Fenster gleich ins
    /// Licht (siehe [`start_in_light`]; die Beleuchtung ist dann noch nicht
    /// eingeschaltet worden).
    pub fn wake_start(&self, light: bool) {
        let s = self.wake_settings();
        log::info!(
            "AUFSTEHLICHT {} (wochentags {}, Wochenende {}, Rot {}, Grün {} min{})",
            if s.enabled { "an" } else { "aus" },
            wake::hm(s.time),
            wake::hm(s.weekend_time),
            if s.red_minutes == 0 {
                "ab Start".to_string()
            } else {
                format!("{} min vorher", s.red_minutes)
            },
            s.green_minutes,
            s.start
                .map(|d| format!(", gestartet für {d}"))
                .unwrap_or_default()
        );
        if light {
            let (_, w) = self.wake_compute();
            self.wake.borrow_mut().now = w;
            if w.state.is_on() {
                log::info!(
                    "AUFSTEHLICHT Start im Fenster ({}): direkt ins Licht",
                    w.state.name()
                );
                // Beleuchtung aus oder noch in der Lichtstufe: von dort aus
                self.light_enter(true);
            }
        }
        self.wake_tick();
    }

    /// Licht sichtbar (auch Hinweis, Vorschau)?
    pub fn wake_light_visible(&self) -> bool {
        self.wake.borrow().show != Show::None
    }

    /// Programmende: Licht stehen lassen? (siehe [`keep_light_on_exit`])
    pub fn wake_keep_on_exit(&self) -> bool {
        let (show, preview, dark) = {
            let wk = self.wake.borrow();
            (wk.show, wk.preview.is_some(), wk.dark)
        };
        keep_light_on_exit(show, preview, !dark && self.dimmer.borrow().controllable())
    }

    /// Zustand neu bestimmen und die Anzeige anpassen (Takt, Einstellungen
    /// geändert, Einstellungen geschlossen).
    pub fn wake_tick(&self) {
        let (_, w) = self.wake_compute();
        let prev = std::mem::replace(&mut self.wake.borrow_mut().now, w);
        log_change(prev.state, &w);
        // Einschlafhörbuch nur im Rot
        self.night_on_wake_state(w.state);
        let (show, preview, hint_until) = {
            let wk = self.wake.borrow();
            (wk.show, wk.preview, wk.hint_until)
        };
        if let Some((start, _)) = preview {
            if self.mono_ms().saturating_sub(start) >= PREVIEW.as_millis() as u64 {
                self.wake_preview_end("fertig");
                return;
            }
            self.light_refresh(false);
            self.wake_schedule();
            self.light_update();
            return;
        }
        // Einstellungen offen (auch Lichtlabor): kein Licht
        let blocked = self.menu.borrow().is_open();
        match w.state {
            WakeState::Off if show != Show::None => {
                self.light_to_sleep(if w.skipped { "ausgesetzt" } else { "Ende" })
            }
            WakeState::Red if !blocked && show == Show::None => {
                let asleep = self.sleep.borrow().asleep();
                self.light_enter(asleep);
            }
            WakeState::Fade(_) | WakeState::Green
                if !blocked && show == Show::None && self.sleep.borrow().asleep() =>
            {
                // Grün ersetzt den schwarzen Schlafbildschirm
                self.light_enter(true);
            }
            _ => {}
        }
        let show = self.wake.borrow().show;
        if show == Show::Hint && (w.state != WakeState::Red || self.mono_ms() >= hint_until) {
            self.wake.borrow_mut().show = Show::Light;
            log::info!("AUFSTEHLICHT Hinweis aus, wieder Licht");
        }
        if self.wake.borrow().show != Show::None {
            self.light_refresh(false);
        }
        if self.menu.borrow().is_open()
            && matches!(self.menu.borrow().page(), Page::Wake | Page::WakeSetup)
        {
            self.refresh_settings();
        }
        self.wake_schedule();
        self.light_update();
    }

    /// Für das Sockellicht: Zustand wie auf dem Display und, solange die
    /// Vorschau läuft, deren Anteil „Aufstehen“.
    pub fn wake_light(&self) -> (WakeNow, Option<f32>) {
        let wk = self.wake.borrow();
        let mix = wk
            .preview
            .map(|(start, _)| preview_mix(self.mono_ms().saturating_sub(start)));
        (wk.now, mix)
    }

    /// Intervall des Takts passend zum Zustand.
    fn wake_schedule(&self) {
        let want = {
            let wk = self.wake.borrow();
            if wk.preview.is_some() {
                PREVIEW_TICK
            } else if matches!(wk.now.state, WakeState::Fade(_))
                && (wk.show != Show::None || self.light.strip.link().available())
            {
                // auch bei wacher Oberfläche: Das Sockellicht blendet mit
                FADE_TICK
            } else {
                TICK
            }
        };
        let restart = {
            let mut wk = self.wake.borrow_mut();
            std::mem::replace(&mut wk.tick, want) != want
        };
        if restart || !self.wake_timer.running() {
            self.wake_timer.start(TimerMode::Repeated, want, || {
                crate::with_app(|a| a.wake_tick())
            });
        }
    }

    /// Licht zeigen. `from_sleep`: Beleuchtung ist gerade aus (Display-Schlaf).
    fn light_enter(&self, from_sleep: bool) {
        if self.wake.borrow().show != Show::None {
            return;
        }
        let ui = self.ui();
        {
            let mut sleep = self.sleep.borrow_mut();
            if !sleep.asleep() {
                sleep.sleep_now();
            }
        }
        // Oberfläche zeichnet nichts mehr, Berührungen nimmt das Licht
        self.player
            .send(cassetto_player::player::Command::Quiet(true));
        self.asleep_flag
            .store(false, std::sync::atomic::Ordering::SeqCst);
        ui.set_asleep(false);
        ui.set_wake_guard(false);
        self.frames_asleep.set(0);
        let secured = self.dimmer.borrow_mut().begin(
            "AUFSTEHLICHT",
            self.backlight.borrow().as_ref(),
            self.backlight_restore_file.as_deref(),
        );
        // ohne Beleuchtung (Mac) gibt es nichts zu schützen: Licht zeigen
        let dark = secured.is_err() && self.backlight.borrow().is_some();
        {
            let mut wk = self.wake.borrow_mut();
            wk.show = Show::Light;
            wk.dark = dark;
            wk.dark_lit = None;
        }
        if let Err(e) = &secured
            && dark
        {
            log::warn!(
                "AUFSTEHLICHT Beleuchtung nicht gesichert ({e}): kein Licht, Bildschirm dunkel wie im Schlaf, Sperre bleibt"
            );
        }
        self.light_refresh(from_sleep);
        log::info!(
            "AUFSTEHLICHT {} ({}{})",
            if dark { "dunkel" } else { "Licht an" },
            if from_sleep { "aus dem Schlaf, " } else { "" },
            self.backlight_text()
        );
        self.snapshot_later("wl-light", Duration::from_millis(400));
    }

    /// Ansicht und Beleuchtung nachführen (nur Änderungen).
    fn light_refresh(&self, wake_backlight: bool) {
        let (show, mix, until, dark) = {
            let wk = self.wake.borrow();
            let mix = match wk.preview {
                Some((start, _)) => preview_mix(self.mono_ms().saturating_sub(start)),
                None => wk.now.state.mix(),
            };
            let until = if wk.now.morning.is_some() {
                format!("Aufstehen ab {}", wake::hm(wk.now.wake_min))
            } else {
                String::new()
            };
            (wk.show, mix, until, wk.dark)
        };
        if show == Show::None {
            return;
        }
        let look = self.lib.borrow().settings.wake_look;
        let max = self
            .backlight
            .borrow()
            .as_ref()
            .and_then(|b| b.max_level())
            .unwrap_or(LEVEL_REF);
        let level = |i: usize| rescale_level(look.slots[i].level, look.level_max, max);
        let (la, lb) = (level(0), level(1));
        let level = if show == Show::Hint {
            la
        } else {
            level_at(la, lb, mix)
        };
        let view = WakeView {
            // 3: dunkel (Licht nicht gesichert), nur Berührung
            show: if dark && show == Show::Light {
                3
            } else {
                show as i32
            },
            a: lightlab::slot_view(&Slot::from(look.slots[0])),
            b: lightlab::slot_view(&Slot::from(look.slots[1])),
            mix: if show == Show::Hint { 0.0 } else { mix },
            until: until.into(),
        };
        let ui = self.ui();
        if ui.get_wake_light() != view {
            ui.set_wake_light(view);
        }
        if dark {
            self.dark_backlight(show == Show::Hint);
            return;
        }
        self.dimmer
            .borrow_mut()
            .set(self.backlight.borrow_mut().as_mut(), level, wake_backlight);
    }

    /// Licht nicht gesichert: Beleuchtung aus, nur für den Hinweis an (in
    /// der jetzigen Stufe). Nur Änderungen schreiben.
    fn dark_backlight(&self, on: bool) {
        if self.wake.borrow().dark_lit == Some(on) {
            return;
        }
        self.wake.borrow_mut().dark_lit = Some(on);
        if let Some(b) = self.backlight.borrow_mut().as_mut() {
            match b.set_on(on) {
                Ok(()) => log::info!(
                    "AUFSTEHLICHT dunkel: Beleuchtung {} ({})",
                    if on { "an für den Hinweis" } else { "aus" },
                    b.describe()
                ),
                Err(e) => log::warn!("AUFSTEHLICHT dunkel: Beleuchtung nicht schaltbar: {e}"),
            }
        }
    }

    /// Licht endet: Zustand des Lichts und ein angefangenes Halten
    /// zurücksetzen (das Loslassen kommt nicht mehr an, wenn die Fläche
    /// verschwindet; sonst endete ein späteres Rot ohne volles Halten bzw.
    /// öffneten die Einstellungen 3 s später).
    fn light_reset(&self) {
        {
            let mut wk = self.wake.borrow_mut();
            wk.show = Show::None;
            wk.dark = false;
            wk.dark_lit = None;
            wk.hold_since = None;
        }
        self.wake_hold_timer.stop();
        self.hold_timer.stop();
        *self.hold.borrow_mut() = crate::menu::Hold::default();
    }

    /// Licht endet im Schlaf: schwarz, Beleuchtung aus wie heute.
    fn light_to_sleep(&self, why: &str) {
        self.light_reset();
        let ui = self.ui();
        ui.set_wake_light(WakeView::default());
        ui.set_wake_guard(true);
        ui.set_asleep(true);
        self.asleep_flag
            .store(true, std::sync::atomic::Ordering::SeqCst);
        self.dimmer.borrow_mut().end(
            self.backlight.borrow_mut().as_mut(),
            self.backlight_restore_file.as_deref(),
            After::Sleep,
            why,
        );
        log::info!(
            "AUFSTEHLICHT Licht aus ({why}), Display schläft ({})",
            self.backlight_text()
        );
    }

    /// Licht endet in die Oberfläche (Berührung im Grün, Einstellungen).
    fn light_to_awake(&self, why: &str) {
        self.light_reset();
        let now = self.mono_ms();
        self.last_input
            .store(now, std::sync::atomic::Ordering::SeqCst);
        self.sleep.borrow_mut().activity(now);
        let ui = self.ui();
        ui.set_wake_light(WakeView::default());
        ui.set_asleep(false);
        self.asleep_flag
            .store(false, std::sync::atomic::Ordering::SeqCst);
        self.dimmer.borrow_mut().end(
            self.backlight.borrow_mut().as_mut(),
            self.backlight_restore_file.as_deref(),
            After::On,
            why,
        );
        log::info!(
            "AUFSTEHLICHT Licht aus ({why}), Oberfläche; im Licht {} Frames gezeichnet ({})",
            self.frames_asleep.get(),
            self.backlight_text()
        );
        self.player
            .send(cassetto_player::player::Command::Quiet(false));
        self.apply_snapshot();
    }

    fn backlight_text(&self) -> String {
        self.backlight
            .borrow()
            .as_ref()
            .map(|b| b.describe())
            .unwrap_or_else(|| "ohne Beleuchtung".into())
    }

    /// Display schläft ein: im Fenster des Aufstehlichts (Grün, auch Rot)
    /// Licht statt Schwarz. `true`: übernommen.
    pub fn wake_on_fall_asleep(&self) -> bool {
        let (_, w) = self.wake_compute();
        self.wake.borrow_mut().now = w;
        if !w.state.is_on() || self.menu.borrow().is_open() {
            return false;
        }
        self.light_enter(false);
        self.wake_schedule();
        true
    }

    /// `App::wake` (Kopplungscode, WLAN-Einrichtung) bei sichtbarem Licht:
    /// im Rot bleibt es, sonst in die Oberfläche. `true`: erledigt.
    pub fn wake_on_wake(&self) -> bool {
        let show = self.wake.borrow().show;
        if show == Show::None {
            return false;
        }
        if self.wake.borrow().preview.is_some() {
            self.wake_preview_end("geweckt");
        } else if self.wake.borrow().now.state == WakeState::Red {
            self.note_activity();
        } else {
            self.light_to_awake("geweckt");
        }
        true
    }

    /// Berührung des Lichts (beim Loslassen).
    pub fn wake_touch(&self) {
        if self.menu.borrow().is_open() || self.wake.borrow().show == Show::None {
            // Einstellungen offen (Eltern-App, Test) bzw. Licht schon weg
            return;
        }
        if self.wake.borrow().preview.is_some() {
            self.wake_preview_end("Berührung");
            return;
        }
        let (_, w) = self.wake_compute();
        self.wake.borrow_mut().now = w;
        match w.state {
            WakeState::Red => {
                let first = {
                    let mut wk = self.wake.borrow_mut();
                    wk.hint_until = self.mono_ms() + HINT.as_millis() as u64;
                    std::mem::replace(&mut wk.show, Show::Hint) != Show::Hint
                };
                if first {
                    log::info!(
                        "AUFSTEHLICHT Hinweis „Noch schlafen · Aufstehen ab {}“",
                        wake::hm(w.wake_min)
                    );
                }
                self.light_refresh(false);
                self.wake_hint_timer.start(
                    TimerMode::SingleShot,
                    HINT + Duration::from_millis(50),
                    || crate::with_app(|a| a.wake_tick()),
                );
            }
            _ => self.light_to_awake("Berührung"),
        }
    }

    /// Licht gedrückt (`down`) bzw. losgelassen. Im Rot beendet
    /// [`END_HOLD`] Halten den Morgen ([`App::wake_hold_elapsed`]); sonst
    /// zählt nur das Loslassen als Tippen ([`App::wake_touch`]).
    pub fn wake_hold(&self, down: bool) {
        self.wake_hold_timer.stop();
        if !down {
            self.wake.borrow_mut().hold_since = None;
            return;
        }
        let red = {
            let wk = self.wake.borrow();
            wk.show != Show::None && wk.preview.is_none() && wk.now.state == WakeState::Red
        };
        if !red || self.menu.borrow().is_open() {
            return;
        }
        self.wake.borrow_mut().hold_since = Some(self.mono_ms());
        self.wake_hold_timer.start(
            TimerMode::SingleShot,
            END_HOLD + Duration::from_millis(20),
            || crate::with_app(|a| a.wake_hold_elapsed()),
        );
    }

    /// Lange genug im Rot gehalten: Morgen aussetzen („Heute aus“),
    /// Oberfläche statt Licht (sichtbar, dass es geklappt hat).
    fn wake_hold_elapsed(&self) {
        let Some(since) = self.wake.borrow_mut().hold_since.take() else {
            return;
        };
        if self.mono_ms().saturating_sub(since) < END_HOLD.as_millis() as u64 {
            return;
        }
        let s = self.wake_settings();
        let (_, w) = self.wake_compute();
        let why = {
            let wk = self.wake.borrow();
            if w.state != WakeState::Red {
                Some("kein Rot mehr")
            } else if wk.show == Show::None {
                Some("Licht schon aus")
            } else if wk.preview.is_some() {
                Some("Vorschau")
            } else if self.menu.borrow().is_open() {
                Some("Einstellungen offen")
            } else {
                None
            }
        };
        // im Rot genau der rote Morgen (nicht `current_morning`: das wäre
        // ein früheres, noch nicht begonnenes Fenster, falls es eins gibt)
        let morning = match (why, w.morning) {
            (None, Some(m)) => m,
            (why, _) => {
                log::info!(
                    "AUFSTEHLICHT Halten übergangen: {} ({:?})",
                    why.unwrap_or("kein Morgen"),
                    w.state
                );
                return;
            }
        };
        log::info!(
            "AUFSTEHLICHT Rot beendet ({} s gehalten): {} ausgesetzt",
            END_HOLD.as_secs(),
            wake::day_label(morning)
        );
        self.note_activity();
        self.light_to_awake("gehalten");
        self.wake_change(skip_patch(&s, morning));
    }

    /// Einstellungen öffnen (Logo auf der Startseite, Eltern-App, Test):
    /// Licht aus, Beleuchtung zurück.
    pub fn wake_settings_opened(&self) {
        if self.wake.borrow().preview.is_some() {
            self.wake.borrow_mut().preview = None;
        }
        if self.wake.borrow().show != Show::None {
            self.light_to_awake("Einstellungen");
        }
    }

    // ---------- Vorschau (Eltern-App „10 s am Cassetto zeigen“) ----------

    pub fn wake_preview(&self) {
        if self.menu.borrow().is_open() {
            log::info!("AUFSTEHLICHT Vorschau übergangen: Einstellungen am Gerät offen");
            return;
        }
        // läuft schon eine: von vorn, Zustand davor bleibt (sonst ginge es
        // danach ins Licht statt zurück in Schlaf bzw. Oberfläche)
        let running = self.wake.borrow().preview.map(|(_, b)| b);
        if let Some(before) = running {
            self.wake.borrow_mut().preview = Some((self.mono_ms(), before));
            log::info!("AUFSTEHLICHT Vorschau (Eltern-App) erneut: von vorn, danach {before:?}");
            self.light_refresh(false);
            self.wake_schedule();
            return;
        }
        let show = self.wake.borrow().show;
        let before = match show {
            Show::None if self.sleep.borrow().asleep() => Before::Asleep,
            Show::None => Before::Awake,
            _ => Before::Light,
        };
        log::info!("AUFSTEHLICHT Vorschau (Eltern-App): „Zu früh“ → Übergang → „Aufstehen“");
        if before == Before::Light {
            self.wake.borrow_mut().show = Show::Light;
        }
        self.wake.borrow_mut().preview = Some((self.mono_ms(), before));
        if before != Before::Light {
            self.light_enter(before == Before::Asleep);
        }
        self.light_refresh(false);
        self.wake_schedule();
    }

    fn wake_preview_end(&self, why: &str) {
        let Some((_, before)) = self.wake.borrow_mut().preview.take() else {
            return;
        };
        log::info!("AUFSTEHLICHT Vorschau beendet ({why})");
        match before {
            Before::Light => {}
            Before::Asleep => self.light_to_sleep("Vorschau"),
            Before::Awake => self.light_to_awake("Vorschau"),
        }
        self.wake_tick();
    }

    // ---------- Einstellungen ----------

    /// Änderung am Gerät: sofort im Speicher, nur geänderte Schlüssel über
    /// den Wiedergabe-Thread speichern (wie `home_layout`).
    pub fn wake_change(&self, patch: WakePatch) {
        if patch.is_empty() {
            return;
        }
        patch.apply(&mut self.lib.borrow_mut().settings.wake);
        for (k, v) in patch.pairs() {
            self.player
                .send(cassetto_player::player::Command::SaveSetting(k.into(), v));
        }
        log::info!("AUFSTEHLICHT am Gerät geändert: {}", patch_text(&patch));
        self.night_after_wake_patch(&patch);
        self.refresh_settings();
        self.wake_tick();
    }

    /// Änderung aus der Eltern-App (dort schon gespeichert): nur die
    /// geänderten Felder übernehmen und dieselben Werte noch einmal über den
    /// Wiedergabe-Thread speichern. So gilt für Speicher und Datenbank die
    /// Reihenfolge des UI-Threads: Eine ältere Änderung am Gerät, die noch in
    /// der Warteschlange liegt, überschreibt die neuere aus der Eltern-App
    /// nicht.
    pub fn wake_changed_from_web(&self, patch: WakePatch) {
        patch.apply(&mut self.lib.borrow_mut().settings.wake);
        for (k, v) in patch.pairs() {
            self.player
                .send(cassetto_player::player::Command::SaveSetting(k.into(), v));
        }
        log::info!("AUFSTEHLICHT aus der Eltern-App: {}", patch_text(&patch));
        self.night_after_wake_patch(&patch);
        // Start aus der Eltern-App, während am Gerät „Gute Nacht“ offen ist:
        // zurück auf die Aufstehlicht-Seite (dort „Start zurücknehmen“), damit
        // „Rot starten“ nicht eine zweite, andere Wahl startet. Nicht
        // schließen: Wer gerade am Gerät steht, verliert sonst die Seite unter
        // dem Finger; das Rot kommt wie immer nach dem Schließen.
        if matches!(patch.start, Some(Some(_)))
            && self.menu.borrow().is_open()
            && self.menu.borrow().page() == crate::menu::Page::Night
        {
            log::info!(
                "AUFSTEHLICHT Gute Nacht: aus der Eltern-App gestartet, zurück zur Aufstehlicht-Seite"
            );
            self.menu.borrow_mut().go(crate::menu::Page::Wake);
        }
        if self.menu.borrow().is_open() {
            self.refresh_settings();
        }
        self.wake_tick();
    }

    pub fn wake_toggle(&self) {
        self.note_activity();
        let s = self.wake_settings();
        let on = !s.enabled;
        self.wake_change(WakePatch {
            enabled: Some(on),
            // aus: ein Start entfällt (sonst käme beim Wiedereinschalten
            // sofort Rot)
            start: (!on && s.start.is_some()).then_some(None),
            ..WakePatch::default()
        });
    }

    /// −/+ an einer Uhrzeit (0 wochentags, 1 Wochenende).
    pub fn wake_step(&self, which: i32, delta: i32) {
        self.note_activity();
        let s = self.wake_settings();
        let patch = if which == 0 {
            WakePatch {
                time: Some(step_time(s.time, delta)),
                ..WakePatch::default()
            }
        } else {
            WakePatch {
                weekend_time: Some(step_time(s.weekend_time, delta)),
                ..WakePatch::default()
            }
        };
        self.wake_change(patch);
    }

    /// „Heute aus“ bzw. „Heute wieder an“ (nur mit sicherer Uhrzeit).
    pub fn wake_skip(&self) {
        self.note_activity();
        let s = self.wake_settings();
        let Some(now) = self.wake_compute().0 else {
            return;
        };
        let morning = wake::current_morning(&now, &s);
        self.wake_change(if s.skip == Some(morning) {
            WakePatch {
                skip: Some(None),
                ..WakePatch::default()
            }
        } else {
            skip_patch(&s, morning)
        });
    }

    /// Knopf „Ohne Hörbuch“ (startbar): sofort starten, Rot ohne Hörbuch;
    /// schon gestartet („Start zurücknehmen“ an derselben Stelle):
    /// zurücknehmen (Seite bleibt offen, ein Hörbuch pausiert sofort).
    pub fn wake_start_now(&self) {
        self.note_activity();
        let s = self.wake_settings();
        let Some(now) = self.wake_compute().0 else {
            return;
        };
        match wake::start_state(&now, &s) {
            StartState::Ready { .. } => {
                log::info!("AUFSTEHLICHT Start ohne Hörbuch");
                self.wake_start_ready();
            }
            StartState::Started { morning, .. } => {
                log::info!(
                    "AUFSTEHLICHT Start für {} zurückgenommen",
                    wake::day_label(morning)
                );
                self.wake_change(WakePatch {
                    start: Some(None),
                    ..WakePatch::default()
                });
            }
            other => log::info!("AUFSTEHLICHT Start übergangen: {other:?}"),
        }
    }

    /// Knopf „Mit Hörbuch …“ (startbar, Liste nicht leer): Seite „Gute
    /// Nacht“ (Hörbuch und Stopp wählen, `night.rs`); nichts startet.
    pub fn wake_start_book(&self) {
        self.note_activity();
        let s = self.wake_settings();
        let Some(now) = self.wake_compute().0 else {
            return;
        };
        match wake::start_state(&now, &s) {
            StartState::Ready { .. } if self.menu.borrow().is_open() && self.night_has_books() => {
                self.night_open()
            }
            other => log::info!("AUFSTEHLICHT „Mit Hörbuch“ übergangen: {other:?}"),
        }
    }

    /// Start („Ohne Hörbuch“, „Rot starten“, Eltern-App): an, Rot ab jetzt
    /// bis zur Aufstehzeit des nächsten Morgens, Einstellungen zu und gleich
    /// ins Licht. `true`: gestartet.
    pub fn wake_start_ready(&self) -> bool {
        let s = self.wake_settings();
        let Some(now) = self.wake_compute().0 else {
            return false;
        };
        match wake::start_state(&now, &s) {
            StartState::Ready { morning, wake_min } => {
                log::info!(
                    "AUFSTEHLICHT von Hand gestartet für {}: Rot bis {}",
                    wake::day_label(morning),
                    wake::hm(wake_min)
                );
                self.wake_change(WakePatch {
                    enabled: (!s.enabled).then_some(true),
                    start: Some(Some(morning)),
                    skip: (s.skip == Some(morning)).then_some(None),
                    ..WakePatch::default()
                });
                if self.menu.borrow().is_open() {
                    // schließt und geht im Rot gleich ins Licht (wake_tick)
                    self.close_settings();
                }
                true
            }
            other => {
                log::info!("AUFSTEHLICHT Start übergangen: {other:?}");
                false
            }
        }
    }

    /// Felder der Seite „Aufstehlicht“.
    pub fn wake_page(&self) -> PageFields {
        let s = self.wake_settings();
        let (now, _) = self.wake_compute();
        let status = WakeStatus::of(now.as_ref(), &s);
        let morning = now.as_ref().map(|n| wake::current_morning(n, &s));
        let skipped = s.enabled && morning.is_some() && s.skip == morning;
        let (skip_title, skip_sub) = skip_texts(now.as_ref(), morning, skipped);
        let start = now.as_ref().map(|n| wake::start_state(n, &s));
        let started = matches!(start, Some(StartState::Started { .. }));
        let (choice, has_books) = (self.night_choice(), self.night_has_books());
        let texts = start_texts(start);
        let (book_sub, book_ok) = book_texts(&texts, started, &choice, has_books);
        let (start_title, start_sub, can_start) = texts;
        PageFields {
            on: s.enabled,
            time: wake::hm(s.time),
            weekend: wake::hm(s.weekend_time),
            status: device_status(&status),
            morning: morning.map_or_else(
                || "Aufstehen".to_string(),
                |m| format!("Aufstehen · {}", wake::day_label(m)),
            ),
            morning_time: wake::hm(morning.map_or(s.time, |m| wake::wake_minute(&s, m))),
            active: s.enabled && !skipped,
            plan: format!(
                "Mo–Fr {} · Sa, So {}",
                wake::hm(s.time),
                wake::hm(s.weekend_time)
            ),
            sub: if s.enabled {
                format!("An · {}", wake::hm(s.time))
            } else {
                "Aus".into()
            },
            skipped,
            can_skip: s.enabled && now.is_some(),
            skip_title,
            skip_sub,
            started,
            can_start,
            start_title,
            start_sub,
            book_ok,
            book_sub,
        }
    }
}

fn patch_text(p: &WakePatch) -> String {
    p.pairs()
        .iter()
        .map(|(k, v)| format!("{k}={v:?}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Wechsel des Zustands loggen (Übergang nur einmal).
fn log_change(prev: WakeState, w: &WakeNow) {
    if std::mem::discriminant(&prev) == std::mem::discriminant(&w.state) {
        return;
    }
    match w.state {
        WakeState::Red => log::info!("AUFSTEHLICHT Rot bis {}", wake::hm(w.wake_min)),
        WakeState::Fade(_) => log::info!(
            "AUFSTEHLICHT Übergang zu Grün ({} min)",
            wake::FADE_SECS / 60
        ),
        WakeState::Green => log::info!("AUFSTEHLICHT Grün bis {}", wake::hm(w.green_end_min)),
        WakeState::Off if w.skipped => log::info!("AUFSTEHLICHT aus (heute ausgesetzt)"),
        WakeState::Off => log::info!("AUFSTEHLICHT aus"),
    }
}

/// Slint-Callbacks des Aufstehlichts anbinden.
pub fn connect(ui: &crate::MainWindow) {
    ui.on_wake_touch(|| crate::with_app(|a| a.wake_touch()));
    ui.on_wake_hold(|d| crate::with_app(|a| a.wake_hold(d)));
    ui.on_wake_toggle(|| crate::with_app(|a| a.wake_toggle()));
    ui.on_wake_step(|w, d| crate::with_app(|a| a.wake_step(w, d)));
    ui.on_wake_skip(|| crate::with_app(|a| a.wake_skip()));
    ui.on_wake_start_now(|| crate::with_app(|a| a.wake_start_now()));
    ui.on_wake_start_book(|| crate::with_app(|a| a.wake_start_book()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skip_patch_drops_start_of_same_morning_only() {
        let mon = wake::Date::new(2026, 12, 7).unwrap();
        let tue = mon.add_days(1);
        let mut s = WakeSettings::default();
        let p = skip_patch(&s, tue);
        assert_eq!((p.skip, p.start), (Some(Some(tue)), None), "ohne Start");
        s.start = Some(tue);
        let p = skip_patch(&s, tue);
        assert_eq!(
            (p.skip, p.start),
            (Some(Some(tue)), Some(None)),
            "Start für denselben Morgen entfällt"
        );
        s.start = Some(mon);
        let p = skip_patch(&s, tue);
        assert_eq!(p.start, None, "Start für einen anderen Morgen bleibt");
    }

    #[test]
    fn steps_snap_to_five_minutes_and_wrap() {
        assert_eq!(step_time(420, 5), 425);
        assert_eq!(step_time(420, -5), 415);
        assert_eq!(step_time(407, 5), 410, "06:47 + → 06:50");
        assert_eq!(step_time(407, -5), 405, "06:47 − → 06:45");
        assert_eq!(step_time(1435, 5), 0, "23:55 + → 00:00");
        assert_eq!(step_time(0, -5), 1435, "00:00 − → 23:55");
        assert_eq!(step_time(2, -5), 0);
    }

    #[test]
    fn levels_between_both_states() {
        assert_eq!(level_at(7, 10, 0.0), 7);
        assert_eq!(level_at(7, 10, 0.5), 9);
        assert_eq!(level_at(7, 10, 1.0), 10);
        assert_eq!(level_at(10, 2, 0.5), 6);
        assert_eq!(level_at(1, 1, 0.7), 1);
        assert_eq!(level_at(0, 0, 0.0), 1, "nie 0");
        let mut last = 7;
        for i in 0..=100 {
            let l = level_at(7, 10, i as f32 / 100.0);
            assert!(l >= last && (7..=10).contains(&l));
            last = l;
        }
    }

    #[test]
    fn preview_runs_like_the_lab_sequence() {
        let first = lightlab::SEQ_FIRST.as_millis() as u64;
        let fade = lightlab::SEQ_FADE.as_millis() as u64;
        assert_eq!(preview_mix(0), 0.0);
        assert_eq!(preview_mix(first - 1), 0.0);
        assert_eq!(preview_mix(first + fade / 2), 0.5);
        assert_eq!(preview_mix(first + fade), 1.0);
        assert!(
            PREVIEW.as_millis() as u64 > first + fade,
            "endet auf „Aufstehen“"
        );
    }

    #[test]
    fn start_goes_straight_into_the_light() {
        // Rot: immer gleich ins Licht (keine volle Beleuchtung vorher)
        assert!(start_in_light(WakeState::Red, false));
        assert!(start_in_light(WakeState::Red, true));
        // Grün/Übergang: nur, wenn das Licht vorher zu sehen war
        assert!(start_in_light(WakeState::Green, true));
        assert!(start_in_light(WakeState::Fade(0.3), true));
        assert!(!start_in_light(WakeState::Green, false));
        assert!(
            !start_in_light(WakeState::Off, true),
            "Datei allein: Zurückschreiben"
        );
    }

    #[test]
    fn exit_keeps_only_secured_real_light() {
        assert!(keep_light_on_exit(Show::Light, false, true));
        assert!(keep_light_on_exit(Show::Hint, false, true));
        assert!(!keep_light_on_exit(Show::None, false, true));
        assert!(!keep_light_on_exit(Show::Light, true, true), "Vorschau");
        assert!(
            !keep_light_on_exit(Show::Light, false, false),
            "nicht gesichert"
        );
    }

    #[test]
    fn skip_button_names_the_morning() {
        let at = |s: &str| LocalTime::parse(s).unwrap();
        let d = |s: &str| wake::Date::parse(s);
        let late = at("2026-12-07T21:00");
        assert_eq!(
            skip_texts(Some(&late), d("2026-12-08"), false),
            (
                "Morgen früh aus".into(),
                "Nur Di 08.12., danach wieder an".into()
            )
        );
        assert_eq!(
            skip_texts(Some(&late), d("2026-12-08"), true),
            ("Wieder an".into(), "Aus für Di 08.12.".into())
        );
        let early = at("2026-12-08T05:00");
        assert_eq!(
            skip_texts(Some(&early), d("2026-12-08"), false).0,
            "Heute aus"
        );
        assert_eq!(
            skip_texts(None, None, false),
            ("Heute aus".into(), "Erst mit sicherer Uhrzeit".into())
        );
    }

    #[test]
    fn start_button_texts() {
        let d = wake::Date::parse("2026-12-08").unwrap();
        let ready = start_texts(Some(StartState::Ready {
            morning: d,
            wake_min: 420,
        }));
        assert_eq!(
            ready,
            (
                "Ohne Hörbuch".into(),
                "Rot bis 07:00, dann Grün".into(),
                true
            )
        );
        assert_eq!(
            book_texts(&ready, false, "Mondbär · Stopp nach 30 Min", true),
            ("Mondbär · Stopp nach 30 Min".into(), true)
        );
        assert_eq!(
            book_texts(&ready, false, "Hörbuch und Stopp wählen", false),
            ("Erst Hörbücher in der Eltern-App hinzufügen".into(), false)
        );
        let started = start_texts(Some(StartState::Started {
            morning: d,
            wake_min: 420,
        }));
        assert_eq!(
            started,
            (
                "Start zurücknehmen".into(),
                "Gestartet · Rot bis 07:00".into(),
                true
            )
        );
        assert!(!book_texts(&started, true, "x", true).1);
        let early = start_texts(Some(StartState::TooEarly {
            morning: d,
            from: 1020,
        }));
        assert_eq!(
            early,
            ("Ohne Hörbuch".into(), "Geht ab 17:00".into(), false)
        );
        assert_eq!(
            book_texts(&early, false, "x", true),
            ("Geht ab 17:00".into(), false)
        );
        assert!(!start_texts(Some(StartState::Done { morning: d })).2);
        assert_eq!(
            start_texts(None),
            (
                "Ohne Hörbuch".into(),
                "Erst mit sicherer Uhrzeit".into(),
                false
            )
        );
    }

    #[test]
    fn device_texts() {
        assert_eq!(device_status(&WakeStatus::Disabled), "Aus");
        assert_eq!(
            device_status(&WakeStatus::Unsynced),
            "Uhrzeit noch nicht sicher"
        );
        assert_eq!(
            device_status(&WakeStatus::Red { until: 420 }),
            "Jetzt: Rot bis 07:00"
        );
    }
}
