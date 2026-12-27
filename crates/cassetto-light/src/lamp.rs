//! Das Nachtlicht: was es zeigt und was es sich merkt. Derselbe Code läuft in
//! der virtuellen Lampe auf dem Mac und später auf dem Funkchip.
//!
//! Was vorgeht, von oben nach unten:
//!
//! 1. Störung, zu warm: aus
//! 2. nicht gekoppelt: atmet weiß, nach [`PAIR_WAIT_S`] aus
//! 3. Uhrzeit unsicher, kein Plan oder Plan abgelaufen: aus
//! 4. der Plan ([`crate::plan`]). Die Reihenfolge von Nacht, Grün, eigenem Licht
//!    und „von Hand aus“ steckt schon darin
//!
//! **Zwei Zeiten:** `beat` treibt die Bewegung (Atmen), `osc` die Uhr. Auf der
//! Lampe ist es dieselbe Zahl, nämlich Sekunden seit dem Einschalten. Im
//! Zeitraffer am Mac läuft nur `osc` schneller, sonst würde das Atmen blinken.

use alloc::vec;

use serde::{Deserialize, Serialize};

use crate::link::Key;
use crate::plan::{Plan, Step};
use crate::scene::{Effect, Mixer, Scene, brightness};
use crate::sk9822::{self, Full, Output};

/// Reihenfolge der Daten: rechts 6, oben 3, links 6, unten 3, vorn 4, vorn
/// oben 3 (von vorn gesehen, einmal gegen den Uhrzeigersinn)
pub const LEDS: usize = 25;
/// höchster mittlerer Strom aller LEDs in mA
pub const LIMIT_MA: f64 = 350.0;
/// So hell leuchtet jede LED im Verhältnis zur hellsten, damit die Kugel
/// gleichmäßig aussieht: Vorn liegen die LEDs viel näher an der Haube.
/// Gerechnet (`hardware/nachtlicht/nachtlicht.py`), noch nicht gemessen.
pub const SHARE: [f64; LEDS] = {
    const R: f64 = 0.70;
    const U: f64 = 0.45;
    const V: f64 = 0.14;
    const VO: f64 = 0.08;
    [
        R, R, R, R, R, R, 1.0, 1.0, 1.0, R, R, R, R, R, R, U, U, U, V, V, V, V, VO, VO, VO,
    ]
};
/// Ort jeder LED auf der Kugel, von vorn gesehen im Uhrzeigersinn: 0 oben,
/// 0,25 rechts, 0,5 unten
pub const PLACE: [f64; LEDS] = [
    0.374, 0.335, 0.281, 0.219, 0.165, 0.126, // rechts, von unten nach oben
    0.039, 0.0, 0.961, // oben
    0.874, 0.835, 0.781, 0.719, 0.665, 0.626, // links, von oben nach unten
    0.539, 0.5, 0.461, // unten
    0.646, 0.566, 0.434, 0.354, // vorn
    0.083, 0.0, 0.917, // vorn oben
];

/// Nach dem Einstecken so lange auf den Cassetto warten (Sekunden)
pub const PAIR_WAIT_S: f64 = 300.0;
/// Geht die Uhr so weit vor dem Plan (Sekunden), stimmt sie nicht
const CLOCK_SLACK_S: f64 = 120.0;
/// Während des Übergangs so oft eine neue Mischung (Sekunden)
const RISE_EVERY_S: f64 = 0.25;

/// Grenzen des Wärmeschutzes in °C, vorläufig bis zum Wärmetest
pub const TOO_WARM_PSU: f32 = 60.0;
pub const TOO_WARM_CHIP: f32 = 95.0;

/// Temperatur am Netzteil in °C: Fühler 10 kΩ (B 3950) gegen 10 kΩ, `v` ist der
/// Anteil der Spannung in der Mitte (0 bis 1). `None`: abgerissen oder Kurzschluss.
pub fn celsius(v: f32) -> Option<f32> {
    if !(0.03..0.92).contains(&v) {
        return None;
    }
    Some(1.0 / (1.0 / 298.15 + libm::logf(v / (1.0 - v)) / 3950.0) - 273.15)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    TooWarm,
    /// Temperaturfühler fehlt, ist abgerissen oder kurzgeschlossen
    NoSensor,
}

impl Fault {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::TooWarm => "zu_warm",
            Self::NoSensor => "fuehler",
        }
    }
}

/// Wärmeschutz: einmal je Sekunde messen. Licht gibt es erst nach drei guten
/// Messungen, bei der ersten schlechten ist es aus. Nach drei schlechten in Folge
/// bleibt es aus, bis die Lampe neu startet.
#[derive(Debug, Clone, Default)]
pub struct Guard {
    good: u8,
    bad: u8,
    free: bool,
    now: Option<Fault>,
    locked: Option<Fault>,
}

impl Guard {
    pub fn measure(&mut self, psu: Option<f32>, chip: Option<f32>) {
        self.now = match (psu, chip) {
            (Some(p), Some(c)) if p.is_finite() && c.is_finite() => {
                (p >= TOO_WARM_PSU || c >= TOO_WARM_CHIP).then_some(Fault::TooWarm)
            }
            _ => Some(Fault::NoSensor),
        };
        if self.now.is_some() {
            self.good = 0;
            self.free = false;
            self.bad = (self.bad + 1).min(3);
            if self.bad == 3 {
                self.locked = self.locked.or(self.now);
            }
        } else {
            self.bad = 0;
            self.good = (self.good + 1).min(3);
            self.free = self.free || self.good == 3;
        }
    }

    /// darf es leuchten?
    pub fn free(&self) -> bool {
        self.free && self.locked.is_none()
    }

    pub fn fault(&self) -> Option<Fault> {
        self.locked.or(self.now)
    }

    /// bis zum Neustart gesperrt
    pub fn locked(&self) -> bool {
        self.locked.is_some()
    }
}

/// Bleibt ohne Strom erhalten.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Memory {
    /// gemeinsamer Schlüssel mit dem Cassetto; ohne: nicht gekoppelt
    #[serde(default)]
    pub key: Option<Key>,
    /// höchste angenommene Nummer
    #[serde(default)]
    pub revision: u64,
    #[serde(default)]
    pub plan: Option<Plan>,
}

/// Warum ein Plan nicht angenommen wird
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// Nummer nicht höher als die letzte
    Old,
    Broken(&'static str),
}

/// Was die Lampe zeigt und warum
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Show<'a> {
    /// kurz nach dem Einschalten, bis der Wärmeschutz frei gibt
    Starting,
    Fault(Fault),
    /// `waiting`: atmet weiß (oder wartet dunkel, `quiet`), danach aus
    Unpaired {
        waiting: bool,
        quiet: bool,
    },
    /// Uhrzeit nach einem Stromausfall noch nicht sicher
    NoClock,
    NoPlan,
    Expired,
    Step(&'a Step),
}

impl Show<'_> {
    /// Wert in der Meldung an den Cassetto
    pub fn code(&self) -> &'static str {
        use crate::plan::Kind;
        match self {
            Self::Starting => "start",
            Self::Fault(f) => f.as_str(),
            Self::Unpaired { .. } => "ungekoppelt",
            Self::NoClock => "uhr",
            Self::NoPlan => "kein_plan",
            Self::Expired => "abgelaufen",
            Self::Step(s) => match s.kind {
                Kind::Off => "aus",
                Kind::Red => "rot",
                Kind::Dark => "dunkel",
                Kind::Rise => "uebergang",
                Kind::Green => "gruen",
                Kind::Own => "eigen",
            },
        }
    }
}

/// Zuletzt gezeigtes Licht (um nur Änderungen zu mischen)
#[derive(Debug, Clone, Copy, PartialEq)]
struct Shown {
    revision: u64,
    at: i64,
    /// Übergang: Zeit der letzten Mischung
    rise: Option<f64>,
}

pub struct Lamp {
    memory: Memory,
    /// Uhrzeit minus `osc`; ohne: unsicher
    clock: Option<f64>,
    started: f64,
    /// wartet, ohne zu atmen
    quiet: bool,
    pub guard: Guard,
    mixer: Mixer<LEDS>,
    shown: Option<Shown>,
}

impl Lamp {
    /// Einschalten. Die Uhr steht ohne Strom, deshalb ist die Zeit erst einmal
    /// unsicher.
    pub fn new(memory: Memory, beat: f64) -> Self {
        Self {
            memory,
            clock: None,
            started: beat,
            quiet: false,
            guard: Guard::default(),
            mixer: Mixer::with_places(|i| PLACE[i]),
            shown: None,
        }
    }

    /// Nach jeder Änderung speichern.
    pub fn memory(&self) -> &Memory {
        &self.memory
    }

    /// Uhrzeit vom Cassetto (Unix-Sekunden)
    pub fn hear_time(&mut self, unix: f64, osc: f64) {
        self.clock = Some(unix - osc);
    }

    pub fn clock(&self, osc: f64) -> Option<f64> {
        self.clock.map(|c| c + osc)
    }

    /// Neuer Schlüssel: Der alte Plan gilt nicht mehr, die Zählung beginnt neu.
    pub fn pair(&mut self, key: Key) {
        self.memory = Memory {
            key: Some(key),
            ..Memory::default()
        };
    }

    /// „Entfernen“ in der Eltern-App: alles vergessen und wieder auf einen
    /// Cassetto warten. Dabei bleibt es dunkel, denn das kann mitten in der Nacht
    /// ankommen. Weiß atmet sie erst wieder nach dem Einstecken.
    pub fn forget(&mut self, beat: f64) {
        self.reset(beat);
        self.quiet = true;
    }

    /// Taste an der Lampe: ebenso, aber es steht jemand davor
    pub fn reset(&mut self, beat: f64) {
        self.memory = Memory::default();
        self.clock = None;
        self.started = beat;
        self.quiet = false;
    }

    /// Plan annehmen: nur mit höherer Nummer und nur ganz.
    pub fn take(&mut self, plan: Plan) -> Result<(), Refused> {
        if plan.revision <= self.memory.revision {
            return Err(Refused::Old);
        }
        plan.check().map_err(Refused::Broken)?;
        self.memory.revision = plan.revision;
        self.memory.plan = Some(plan);
        Ok(())
    }

    pub fn show(&self, beat: f64, osc: f64) -> Show<'_> {
        if let Some(f) = self.guard.fault() {
            return Show::Fault(f);
        }
        if !self.guard.free() {
            return Show::Starting;
        }
        if self.memory.key.is_none() {
            return Show::Unpaired {
                waiting: beat - self.started < PAIR_WAIT_S,
                quiet: self.quiet,
            };
        }
        let Some(clock) = self.clock(osc) else {
            return Show::NoClock;
        };
        let Some(plan) = &self.memory.plan else {
            return Show::NoPlan;
        };
        if clock >= plan.expires as f64 {
            return Show::Expired;
        }
        if clock < plan.created as f64 - CLOCK_SLACK_S {
            return Show::NoClock;
        }
        // `check` verlangt einen Schritt, der beim Erstellen schon gilt
        plan.step(clock.max(plan.created as f64))
            .map_or(Show::NoPlan, Show::Step)
    }

    /// Bild für die LEDs. Rund 40-mal je Sekunde aufrufen.
    pub fn frame(&mut self, beat: f64, osc: f64) -> Output<LEDS> {
        let (scene, shown) = match self.show(beat, osc) {
            // hier zählt jede Sekunde: sofort dunkel, ohne Überblenden
            Show::Fault(_) => (Some(Scene::off(0.0)), None),
            Show::Unpaired {
                waiting: true,
                quiet: false,
            } => (
                Some(Scene {
                    effect: Effect::Pulse,
                    colors: vec![[1.0, 0.9, 0.75]],
                    level: brightness(20.0),
                    seconds: 4.0,
                    blend: 1.0,
                }),
                None,
            ),
            Show::Step(step) => {
                let clock = self.clock(osc).unwrap_or_default();
                let rising = step.progress(clock) < 1.0;
                let before = self
                    .shown
                    .filter(|s| s.revision == self.memory.revision && s.at == step.at);
                let due = match before {
                    None => true,
                    Some(Shown { rise: Some(t), .. }) => beat - t >= RISE_EVERY_S,
                    Some(_) => false,
                };
                if due {
                    let shown = Shown {
                        revision: self.memory.revision,
                        at: step.at,
                        rise: rising.then_some(beat),
                    };
                    (Some(step.scene(clock)), Some(shown))
                } else {
                    (None, before)
                }
            }
            _ => (Some(Scene::off(1.0)), None),
        };
        if let Some(scene) = scene
            && *self.mixer.scene() != scene
        {
            self.mixer.set(scene, beat);
        }
        self.shown = shown;
        let mut frame = self.mixer.frame(beat);
        for (led, share) in frame.iter_mut().zip(SHARE) {
            *led = led.map(|w| w * share);
        }
        sk9822::limit(&frame, LIMIT_MA, Full::Led)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::{Fade, HOURS, Kind, Look};

    const T0: i64 = 1_800_000_000;

    fn plan(revision: u64) -> Plan {
        let red = Look::still([255, 0, 0], 10);
        let green = Look::still([0, 255, 0], 40);
        Plan {
            revision,
            created: T0,
            expires: T0 + HOURS * 3600,
            steps: vec![
                Step {
                    look: Some(red.clone()),
                    ..Step::dark(T0 - 10, Kind::Red)
                },
                Step {
                    look: Some(green.clone()),
                    fade: Some(Fade {
                        from: Some(red),
                        seconds: 300,
                    }),
                    ..Step::dark(T0 + 1000, Kind::Rise)
                },
                Step {
                    look: Some(Look {
                        effect: Effect::Pulse,
                        seconds: 6,
                        ..green
                    }),
                    ..Step::dark(T0 + 1300, Kind::Green)
                },
                Step::dark(T0 + 4600, Kind::Off),
            ],
        }
    }

    /// eingeschaltet, Wärmeschutz frei
    fn warm(memory: Memory) -> Lamp {
        let mut l = Lamp::new(memory, 0.0);
        for _ in 0..3 {
            l.guard.measure(Some(35.0), Some(45.0));
        }
        l
    }

    fn paired() -> Lamp {
        let mut l = warm(Memory::default());
        l.pair(Key([7; 32]));
        l.hear_time(T0 as f64, 0.0);
        l.take(plan(1)).unwrap();
        l
    }

    fn led(o: &Output<LEDS>, i: usize) -> [u8; 3] {
        o.leds[i]
    }

    /// Bild, nachdem alles übergeblendet ist
    fn settled(l: &mut Lamp, t: f64) -> Output<LEDS> {
        l.frame(t, t);
        l.frame(t + 2.0, t)
    }

    #[test]
    fn follows_the_plan_through_the_night() {
        let mut l = paired();
        let red = settled(&mut l, 5.0);
        // 10 %: oben 49 feine Stufen, an den Seiten 34, vorn oben 4 (Konzept)
        assert_eq!((led(&red, 6), led(&red, 0)), ([50, 0, 0], [35, 0, 0]));
        assert_eq!(red.step, 1);
        assert!(red.milliamps() < 30.0, "{}", red.milliamps());
        let rise = settled(&mut l, 1150.0);
        assert!(led(&rise, 6)[0] > 0 && led(&rise, 6)[1] > 0, "{rise:?}");
        l.frame(1300.0, 1300.0);
        let green = l.frame(1306.0, 1306.0);
        assert!(led(&green, 6)[0] == 0 && led(&green, 6)[1] > 0);
        assert_eq!(settled(&mut l, 4601.0).leds, [[0; 3]; LEDS]);
    }

    #[test]
    fn nothing_shines_without_certain_time() {
        let l = paired();
        // Stromausfall: Plan noch da, Uhr weg
        let mut l = warm(l.memory().clone());
        assert_eq!(l.show(0.0, 0.0), Show::NoClock);
        assert_eq!(settled(&mut l, 1.0).leds, [[0; 3]; LEDS]);
        l.hear_time(T0 as f64 + 60.0, 5.0);
        assert!(matches!(l.show(5.0, 5.0), Show::Step(s) if s.kind == Kind::Red));
        // Uhr weit vor dem Plan: stimmt nicht
        l.hear_time(T0 as f64 - 500.0, 5.0);
        assert_eq!(l.show(5.0, 5.0), Show::NoClock);
        l.hear_time(T0 as f64 - 60.0, 5.0);
        assert!(matches!(l.show(5.0, 5.0), Show::Step(_)));
    }

    #[test]
    fn an_old_plan_runs_out_even_across_restarts() {
        let end = (HOURS * 3600) as f64;
        let mut l = paired();
        assert!(matches!(l.show(0.0, end - 1.0), Show::Step(_)));
        assert_eq!(l.show(0.0, end), Show::Expired);
        assert_eq!(settled(&mut l, end).leds, [[0; 3]; LEDS]);
        let mut l = warm(l.memory().clone());
        l.hear_time(T0 as f64 + end, 0.0);
        assert_eq!(l.show(0.0, 0.0), Show::Expired);
    }

    #[test]
    fn only_higher_numbers_are_taken() {
        let mut l = paired();
        assert_eq!(l.take(plan(1)), Err(Refused::Old));
        assert_eq!(l.take(plan(5)), Ok(()));
        assert_eq!(l.take(plan(4)), Err(Refused::Old));
        let mut broken = plan(6);
        broken.steps.clear();
        assert!(matches!(l.take(broken), Err(Refused::Broken(_))));
        assert_eq!(l.memory().revision, 5, "ein kaputter Plan ändert nichts");
        // neu gekoppelt: Zählung von vorn, alter Plan weg
        l.pair(Key([8; 32]));
        assert_eq!(l.memory().revision, 0);
        assert_eq!(l.show(0.0, 5.0), Show::NoPlan);
        assert_eq!(l.take(plan(1)), Ok(()));
    }

    #[test]
    fn unpaired_breathes_white_for_five_minutes() {
        let mut l = warm(Memory::default());
        let unpaired = |waiting, quiet| Show::Unpaired { waiting, quiet };
        assert_eq!(l.show(299.0, 0.0), unpaired(true, false));
        assert!(led(&settled(&mut l, 10.0), 7).iter().all(|v| *v > 0));
        assert_eq!(l.show(300.0, 0.0), unpaired(false, false));
        assert_eq!(settled(&mut l, 301.0).leds, [[0; 3]; LEDS]);
        let mut l = paired();
        l.forget(1000.0);
        assert_eq!(l.memory(), &Memory::default());
        // entfernt: wartet, aber dunkel
        assert_eq!(l.show(1001.0, 1.0), unpaired(true, true));
        assert_eq!(settled(&mut l, 1001.0).leds, [[0; 3]; LEDS]);
        l.reset(1004.0);
        assert_eq!(l.show(1004.0, 1.0), unpaired(true, false));
    }

    #[test]
    fn the_sensor_reads_right_and_notices_when_it_is_torn_off() {
        // Widerstände aus der Tabelle eines 10-kΩ-Fühlers mit B 3950
        for (ohm, want) in [
            (27_600.0, 5.0),
            (10_000.0, 25.0),
            (3_588.0, 50.0),
            (2_472.0, 60.0),
        ] {
            let t = celsius(ohm / (ohm + 10_000.0)).unwrap();
            assert!((t - want).abs() < 1.5, "{ohm}: {t}");
        }
        for v in [0.0, 0.029, 0.93, 1.0, f32::NAN, -1.0] {
            assert_eq!(celsius(v), None, "{v}");
        }
    }

    #[test]
    fn heat_switches_off_at_once_and_locks_after_three() {
        let mut l = paired();
        assert!(settled(&mut l, 5.0).milliamps() > 25.0);
        l.guard.measure(Some(60.0), Some(50.0));
        assert_eq!(l.show(8.0, 8.0), Show::Fault(Fault::TooWarm));
        assert_eq!(l.frame(8.0, 8.0).leds, [[0; 3]; LEDS], "sofort dunkel");
        // erholt sich: erst nach drei guten Messungen wieder Licht
        for _ in 0..2 {
            l.guard.measure(Some(50.0), Some(50.0));
            assert_eq!(l.show(9.0, 9.0), Show::Starting);
        }
        l.guard.measure(Some(50.0), Some(50.0));
        assert!(matches!(l.show(9.0, 9.0), Show::Step(_)));
        for _ in 0..3 {
            l.guard.measure(None, Some(50.0));
        }
        assert!(l.guard.locked());
        for _ in 0..10 {
            l.guard.measure(Some(30.0), Some(40.0));
        }
        assert_eq!(l.show(9.0, 9.0), Show::Fault(Fault::NoSensor));
    }

    #[test]
    fn full_white_stays_below_the_limit() {
        let mut p = plan(1);
        for effect in Effect::ALL {
            p.revision += 1;
            p.steps = vec![Step {
                look: Some(Look {
                    effect,
                    colors: vec![[255; 3], [255, 255, 0]],
                    level: 100,
                    seconds: 2,
                }),
                ..Step::dark(T0, Kind::Own)
            }];
            let mut l = warm(Memory::default());
            l.pair(Key([1; 32]));
            l.hear_time(T0 as f64, 0.0);
            l.take(p.clone()).unwrap();
            let mut most: f64 = 0.0;
            for i in 0..400 {
                let t = i as f64 * 0.025;
                most = most.max(l.frame(t, t).milliamps());
            }
            assert!(most <= LIMIT_MA && most > 60.0, "{effect:?} {most}");
        }
    }

    #[test]
    fn a_new_plan_with_the_same_light_does_not_flicker() {
        let mut l = paired();
        l.frame(1400.0, 1400.0);
        let before = l.frame(1403.0, 1403.0);
        let mut next = plan(2);
        next.created += 1403;
        next.expires += 1403;
        l.take(next).unwrap();
        assert_eq!(l.frame(1403.0, 1403.0), before);
        let a = l.frame(1406.0, 1406.0);
        assert_ne!(a, before, "atmet weiter");
    }
}
