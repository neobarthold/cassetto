//! Sockellicht: Was leuchtet wann (Konzept: Branch `gehaeuse-v2`,
//! `docs/konzept.html`, Abschnitt „Sockellicht“). Der Streifen selbst steckt in `strip.rs`.
//!
//! Zwei Schalter in der Eltern-App ([`LightSettings`]):
//! - **Leuchtet von selbst** (`auto`): folgt dem Aufstehlicht und dem
//!   Einschlafhörbuch, siehe [`scene`]. Zu diesen Zeiten geht es dem eigenen
//!   Licht vor, damit Rot und Grün immer dasselbe heißen.
//! - **Eigenes Licht** (`on`): sonst, bis es jemand ausschaltet. Von selbst geht
//!   es nur aus, nie an: Beginnt Rot oder wurde der Cassetto neu eingeschaltet,
//!   ist es aus und bleibt es ([`App::light_own_off`]). Sonst stünde nachts
//!   nach einem Stromausfall oder einem vorzeitig beendeten Rot plötzlich der
//!   Regenbogen neben dem Bett. Ein Neustart nur der App ändert nichts.
//!
//! Die Szene wird jede Sekunde ([`App::light_update`] aus `sleep_tick`) und
//! nach jedem Ereignis neu bestimmt und nur bei Änderung gesendet. Ohne
//! Lichtstreifen läuft alles mit, es kommt nur nichts an.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use cassetto_library::light::{Effect, KEY_ON, LightSettings};
use cassetto_library::settings::{KEY_SLEEP_SESSION, SleepSession};
use cassetto_library::wake::{self, WakeState};
use cassetto_player::player::Command;

use crate::App;
use crate::strip::{self, Rgb, Scene, Strip};

const RED: Rgb = [1.0, 0.0, 0.0];
const ORANGE: Rgb = [1.0, 0.2, 0.0];
const GREEN: Rgb = [0.0, 1.0, 0.0];
const VIOLET: Rgb = [0.5, 0.0, 1.0];

/// Helligkeit von selbst in Prozent (dunkel, mittel, hell): nachts und ab
/// der Aufstehzeit
const NIGHT_LEVEL: [f64; 3] = [5.0, 10.0, 20.0];
const MORNING_LEVEL: [f64; 3] = [20.0, 40.0, 80.0];
/// Grün atmet langsam
const MORNING_BREATH_S: f64 = 6.0;

/// Wechsel zwischen zwei Lichtern
const BLEND_S: f64 = 1.5;
/// Hörbuch wird leiser: Der Player senkt in Stufen von 10 s
const SLEEP_BLEND_S: f64 = 10.0;
/// eigenes Licht: folgt dem Finger in der Eltern-App
const OWN_BLEND_S: f64 = 0.4;

/// Begrüßung nach dem Einschalten: ein Lichtpunkt läuft einmal herum
const GREETING: Duration = Duration::from_secs(3);
/// Nach dem Einschalten startet die App in dieser Zeit. Später ist es ein
/// Neustart der App (Update nachts): keine Begrüßung.
const COLD_BOOT_S: f64 = 120.0;
/// „Jetzt aktualisieren“: so lange höchstens leuchten, falls der Updater nie
/// ein Ergebnis schreibt
const UPDATE_MAX: Duration = Duration::from_secs(15 * 60);

/// Einschlafhörbuch in diesem Rot
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Book {
    /// ohne Hörbuch
    #[default]
    None,
    /// läuft; Lautstärke in Sechsteln (6 = voll, 0 = still)
    Playing(u8),
    /// vorbei: dunkel bis zum Übergang
    Over,
}

/// Alles, wovon das Licht abhängt.
#[derive(Debug, Clone, Copy)]
pub struct Inputs<'a> {
    pub settings: &'a LightSettings,
    pub wake: WakeState,
    /// Vorschau des Aufstehlichts aus der Eltern-App: Anteil „Aufstehen“
    pub preview: Option<f32>,
    pub book: Book,
    /// Begrüßung oder „Jetzt aktualisieren“
    pub busy: bool,
}

/// Was leuchtet:
///
/// | Lage | Licht |
/// |---|---|
/// | Rot, Hörbuch läuft | Orange, wird mit dem Ton dunkler |
/// | Rot nach dem Hörbuch | aus |
/// | Rot ohne Hörbuch | Rot |
/// | Übergang | Rot blendet zu Grün |
/// | Grün | Grün atmet |
/// | Einschalten, Update von Hand | violetter Punkt läuft |
/// | sonst | eigenes Licht oder aus |
pub fn scene(i: &Inputs) -> Scene {
    let s = i.settings;
    let still = |color: Rgb, percent: f64, blend: f64| Scene {
        effect: Effect::Still,
        colors: vec![color],
        level: strip::brightness(percent),
        seconds: 1.0,
        blend,
    };
    if s.auto {
        let step = s.auto_level.min(2) as usize;
        let (night, morning) = (NIGHT_LEVEL[step], MORNING_LEVEL[step]);
        let toward_green = |mix: f32| {
            if mix >= 1.0 {
                return Scene {
                    effect: Effect::Pulse,
                    seconds: MORNING_BREATH_S,
                    ..still(GREEN, morning, BLEND_S)
                };
            }
            // für das Auge gleichmäßig: Rot verschwindet nicht sofort neben dem
            // viel helleren Grün
            let mix = mix.max(0.0) as f64;
            let red = strip::brightness(night * (1.0 - mix));
            let green = strip::brightness(morning * mix);
            Scene {
                level: 1.0,
                ..still([red, green, 0.0], 0.0, BLEND_S)
            }
        };
        if let Some(mix) = i.preview {
            return toward_green(mix);
        }
        match i.wake {
            WakeState::Red => {
                return match i.book {
                    Book::None => still(RED, night, BLEND_S),
                    Book::Playing(6..) => still(ORANGE, night, BLEND_S),
                    Book::Playing(v) => still(ORANGE, night * v as f64 / 6.0, SLEEP_BLEND_S),
                    Book::Over => Scene::off(SLEEP_BLEND_S),
                };
            }
            WakeState::Fade(mix) => return toward_green(mix),
            WakeState::Green => return toward_green(1.0),
            WakeState::Off => {}
        }
        if i.busy {
            return Scene {
                effect: Effect::Run,
                seconds: GREETING.as_secs_f64(),
                ..still(VIOLET, morning, OWN_BLEND_S)
            };
        }
    }
    if !s.on {
        return Scene::off(BLEND_S);
    }
    Scene {
        effect: s.effect,
        colors: s.colors.iter().map(|c| strip::linear(*c)).collect(),
        level: strip::brightness(s.level as f64),
        seconds: s.seconds as f64,
        blend: OWN_BLEND_S,
    }
}

/// Was das Licht über das laufende Rot weiß.
#[derive(Debug, Clone, Copy, Default)]
pub struct Night {
    /// erstes Rot seit dem Start der App schon gesehen
    asked: bool,
    /// in diesem Rot lief ein Hörbuch
    book: bool,
    /// Rot verdeckt das eigene Licht
    covers: bool,
}

impl Night {
    /// Hörbuch dieses Rots weiterverfolgen. `earlier` wird einmal gefragt, beim
    /// ersten Rot seit dem Start der App: Lief für diesen Morgen schon eins?
    /// Nach dem Einschalten ist das erst mit sicherer Uhrzeit so weit.
    pub fn book(&mut self, red: bool, playing: Option<u8>, earlier: impl FnOnce() -> bool) -> Book {
        if !red {
            self.book = false;
            return Book::None;
        }
        if !std::mem::replace(&mut self.asked, true) {
            self.book = earlier();
        }
        match playing {
            Some(step) => {
                self.book = true;
                Book::Playing(step)
            }
            None if self.book => Book::Over,
            None => Book::None,
        }
    }

    /// Soll das eigene Licht jetzt ausgehen? Wenn Rot es verdeckt, und noch
    /// einmal, wenn Rot vorzeitig endet (in der Zwischenzeit eingeschaltet).
    pub fn own_goes_off(&mut self, auto: bool, state: WakeState) -> bool {
        let covers = auto && state == WakeState::Red;
        let before = std::mem::replace(&mut self.covers, covers);
        if covers {
            !before
        } else {
            before && auto && state == WakeState::Off
        }
    }
}

/// Frisch eingeschaltet (nicht nur die App neu gestartet)? `uptime`: Inhalt von
/// `/proc/uptime`.
fn cold_boot(uptime: &str) -> bool {
    uptime
        .split_whitespace()
        .next()
        .and_then(|s| s.parse::<f64>().ok())
        .is_some_and(|s| s < COLD_BOOT_S)
}

/// Zustand im UI-Thread.
pub struct Light {
    pub strip: Strip,
    shown: RefCell<Scene>,
    night: Cell<Night>,
    greeting_until: Cell<Option<Instant>>,
    /// „Jetzt aktualisieren“ seit
    update_since: Cell<Option<SystemTime>>,
}

impl Light {
    pub fn start(max_ma: f64) -> Self {
        // CASSETTO_LIGHT_DEV: Tests und Mac, die Datei sammelt die Bilder
        let path = std::env::var_os("CASSETTO_LIGHT_DEV")
            .map(PathBuf::from)
            .unwrap_or_else(|| strip::DEVICE.into());
        Self {
            strip: Strip::start(path, max_ma),
            shown: RefCell::new(Scene::off(0.0)),
            night: Cell::default(),
            greeting_until: Cell::new(None),
            update_since: Cell::new(None),
        }
    }

    /// Läuft das von Hand gestartete Update noch? Fertig ist es, wenn der
    /// Updater danach sein Ergebnis geschrieben hat; eine neue Version startet
    /// die App ohnehin neu.
    fn updating(&self) -> bool {
        let Some(since) = self.update_since.get() else {
            return false;
        };
        let written = std::fs::metadata(cassetto_common::paths::Paths::default().status_file())
            .and_then(|m| m.modified())
            .is_ok_and(|t| t > since);
        let running = !written && since.elapsed().is_ok_and(|d| d < UPDATE_MAX);
        if !running {
            self.update_since.set(None);
        }
        running
    }
}

impl App {
    /// Einmal beim Start, vor dem ersten Licht: Wurde der Cassetto gerade
    /// eingeschaltet, ist das eigene Licht aus und der Lichtpunkt grüßt.
    pub fn light_start(&self) {
        // CASSETTO_UPTIME_FILE: Tests und Mac
        let file = std::env::var_os("CASSETTO_UPTIME_FILE")
            .map(PathBuf::from)
            .unwrap_or_else(|| "/proc/uptime".into());
        if !std::fs::read_to_string(file).is_ok_and(|t| cold_boot(&t)) {
            return;
        }
        self.light_own_off("eingeschaltet");
        // So kurz nach dem Einschalten ist die Uhrzeit fast nie sicher. Für
        // „nachts nicht grüßen“ reicht die ungefähre: systemd stellt die Uhr
        // beim Hochfahren auf die zuletzt bekannte Zeit.
        let likely = wake::now_local().map_or(WakeState::Off, |n| {
            wake::wake_state(&n, &self.wake_settings())
        });
        if likely == WakeState::Off {
            self.light
                .greeting_until
                .set(Some(Instant::now() + GREETING));
        }
    }

    /// Eigenes Licht ausschalten und das merken.
    fn light_own_off(&self, why: &str) {
        if !std::mem::take(&mut self.lib.borrow_mut().settings.light.on) {
            return;
        }
        log::info!("SOCKELLICHT eigenes Licht aus: {why}");
        self.player
            .send(Command::SaveSetting(KEY_ON.into(), "0".into()));
    }

    /// Lief für `morning` schon ein Hörbuch, bevor die App gestartet ist?
    fn book_before_start(&self, morning: Option<wake::Date>) -> bool {
        self.night.borrow().started == 0
            && self
                .db
                .setting(KEY_SLEEP_SESSION)
                .ok()
                .flatten()
                .and_then(|v| SleepSession::parse(&v))
                .is_some_and(|s| Some(s.morning) == morning)
    }

    pub fn light_update_requested(&self) {
        self.light.update_since.set(Some(SystemTime::now()));
        self.light_update();
    }

    /// Szene neu bestimmen und bei Änderung an den Streifen geben.
    pub fn light_update(&self) {
        let l = &self.light;
        let (now, preview) = self.wake_light();
        let playing = {
            let n = self.night.borrow();
            // noch keine Meldung vom Player: gerade gestartet (voll) oder nach
            // einem Neustart angehalten (still)
            let unknown = if n.started > 0 { 6 } else { 0 };
            // eine hängengebliebene Nacht eines anderen Morgens zählt nicht
            n.session
                .filter(|s| !s.ended && Some(s.morning) == now.morning)
                .map(|_| n.sleep.map_or(unknown, |s| s.step))
        };
        let red = now.state == WakeState::Red;
        let mut night = l.night.get();
        let book = night.book(red, playing, || self.book_before_start(now.morning));
        let auto = self.lib.borrow().settings.light.auto;
        if night.own_goes_off(auto, now.state) {
            self.light_own_off(if red {
                "Rot beginnt"
            } else {
                "Rot endet vorzeitig"
            });
        }
        l.night.set(night);
        let busy = l.greeting_until.get().is_some_and(|t| Instant::now() < t) || l.updating();
        let next = scene(&Inputs {
            settings: &self.lib.borrow().settings.light,
            wake: now.state,
            preview,
            book,
            busy,
        });
        if *l.shown.borrow() == next {
            return;
        }
        log::debug!("SOCKELLICHT {next:?}");
        l.strip.show(next.clone());
        *l.shown.borrow_mut() = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inputs(settings: &LightSettings) -> Inputs<'_> {
        Inputs {
            settings,
            wake: WakeState::Off,
            preview: None,
            book: Book::None,
            busy: false,
        }
    }

    fn color(s: &Scene) -> Rgb {
        s.frame(0.0)[0]
    }

    #[test]
    fn off_by_default() {
        let s = LightSettings::default();
        assert!(scene(&inputs(&s)).is_off());
    }

    #[test]
    fn a_night_with_and_without_book() {
        let s = LightSettings::default();
        let at = |wake, book| {
            scene(&Inputs {
                wake,
                book,
                ..inputs(&s)
            })
        };
        let red = color(&at(WakeState::Red, Book::None));
        assert!(red[0] > 0.0 && red[1] == 0.0 && red[2] == 0.0);
        // Hörbuch: Orange, wird mit dem Ton dunkler und bleibt danach aus
        let mut last = f64::MAX;
        for step in (0..=6).rev() {
            let c = color(&at(WakeState::Red, Book::Playing(step)));
            assert!(c[0] < last, "Stufe {step}");
            assert!((c[1] - c[0] * 0.2).abs() < 1e-9, "bleibt Orange");
            last = c[0];
        }
        assert_eq!(last, 0.0);
        assert!(at(WakeState::Red, Book::Over).is_off());
        // Übergang: Rot nimmt ab, Grün zu
        let a = color(&at(WakeState::Fade(0.0), Book::None));
        let m = color(&at(WakeState::Fade(0.5), Book::None));
        let g = at(WakeState::Green, Book::None);
        assert_eq!(a, red);
        assert!(m[0] < a[0] && m[0] > 0.0 && m[1] > 0.0);
        assert_eq!(color(&g)[0], 0.0);
        assert!(color(&g)[1] > m[1], "Grün ist heller als der Übergang");
        assert_eq!(g.effect, Effect::Pulse);
    }

    #[test]
    fn own_light_waits_for_the_wake_light() {
        let mut s = LightSettings {
            on: true,
            effect: Effect::Rainbow,
            ..LightSettings::default()
        };
        assert_eq!(scene(&inputs(&s)).effect, Effect::Rainbow);
        let red = |s: &LightSettings| {
            scene(&Inputs {
                wake: WakeState::Red,
                busy: true,
                ..inputs(s)
            })
        };
        assert_eq!(color(&red(&s))[1..], [0.0, 0.0], "Rot geht vor");
        // von selbst aus: das eigene Licht bleibt, auch im Rot
        s.auto = false;
        assert_eq!(red(&s).effect, Effect::Rainbow);
        // beide aus: ganz aus, auch Begrüßung und Vorschau
        s.on = false;
        assert!(red(&s).is_off());
        let preview = Inputs {
            preview: Some(1.0),
            ..inputs(&s)
        };
        assert!(scene(&preview).is_off());
    }

    #[test]
    fn preview_and_busy() {
        let s = LightSettings::default();
        let preview = |mix| {
            scene(&Inputs {
                preview: Some(mix),
                ..inputs(&s)
            })
        };
        assert!(color(&preview(0.0))[0] > 0.0);
        assert!(color(&preview(1.0))[1] > 0.0);
        let busy = scene(&Inputs {
            busy: true,
            ..inputs(&s)
        });
        assert_eq!(busy.effect, Effect::Run);
    }

    #[test]
    fn levels_grow() {
        let light = |auto_level| {
            let s = LightSettings {
                auto_level,
                ..LightSettings::default()
            };
            color(&scene(&Inputs {
                wake: WakeState::Red,
                ..inputs(&s)
            }))[0]
        };
        assert!(light(0) < light(1) && light(1) < light(2));
        // auch „dunkel“ ist noch zu sehen
        let dim = strip::limit(&[[light(0), 0.0, 0.0]; strip::LEDS], strip::LIMIT_MA);
        assert!(dim.leds[0][0] > 0);
    }

    #[test]
    fn book_is_remembered_until_the_red_ends() {
        let mut n = Night::default();
        let fresh = || false;
        assert_eq!(n.book(true, None, fresh), Book::None);
        assert_eq!(n.book(true, Some(6), fresh), Book::Playing(6));
        assert_eq!(n.book(true, None, fresh), Book::Over);
        assert_eq!(n.book(false, None, fresh), Book::None);
        // neu gestartet ohne Hörbuch: wieder Rot, auch wenn für diesen Morgen
        // schon ein beendetes gespeichert ist
        assert_eq!(n.book(true, None, || true), Book::None);
    }

    #[test]
    fn stays_dark_after_a_power_cut_at_night() {
        let mut n = Night::default();
        // erst ohne sichere Uhrzeit (kein Rot, nichts zu fragen), dann Rot
        assert_eq!(n.book(false, None, || panic!("zu früh")), Book::None);
        assert_eq!(n.book(true, None, || true), Book::Over);
        assert_eq!(n.book(true, None, || panic!("nur einmal")), Book::Over);
    }

    #[test]
    fn red_switches_the_own_light_off() {
        use WakeState::{Fade, Green, Off, Red};
        let mut n = Night::default();
        let mut run = |auto, states: &[WakeState]| -> Vec<bool> {
            states.iter().map(|s| n.own_goes_off(auto, *s)).collect()
        };
        // ein ganzer Morgen: nur zu Beginn, danach darf es wieder an
        assert_eq!(
            run(true, &[Off, Red, Red, Fade(0.5), Green, Off]),
            [false, true, false, false, false, false]
        );
        // am nächsten Abend wieder; Rot endet nachts vorzeitig
        assert_eq!(run(true, &[Red, Red, Off, Off]), [true, false, true, false]);
        // „Leuchtet von selbst“ aus: eigenes Licht gilt auch im Rot
        assert_eq!(run(false, &[Off, Red, Off]), [false; 3]);
        // mitten im Rot ausgeschaltet: Das eigene Licht darf an sein
        assert_eq!(run(true, &[Red]), [true]);
        assert_eq!(run(false, &[Red, Off]), [false; 2]);
    }

    #[test]
    fn cold_boot_by_uptime() {
        assert!(cold_boot("25.31 80.12\n"));
        assert!(!cold_boot("90061.50 1.00\n"));
        assert!(!cold_boot(""));
    }
}
