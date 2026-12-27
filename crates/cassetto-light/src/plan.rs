//! Plan des Nachtlichts: Der Cassetto rechnet ihn aus, die Lampe führt ihn mit
//! eigener Uhr aus, auch ohne WLAN.
//!
//! - Alle Zeitpunkte in Weltzeit (Unix-Sekunden). Sommer- und Winterzeit kennt
//!   nur der Cassetto.
//! - `revision` steigt mit jedem Plan. Die Lampe nimmt nur höhere an.
//! - Nach `expires` ([`HOURS`] nach dem Erstellen) bleibt die Lampe dunkel. Ein
//!   Neustart ändert daran nichts.

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};

use crate::scene::{self, Color, Effect, Rgb, Scene};

/// So lange gilt ein Plan
pub const HOURS: i64 = 48;
/// Mehr Wechsel nimmt die Lampe nicht an (zwei Tage haben rund 15)
pub const STEPS_MAX: usize = 64;
/// Wechsel zwischen zwei Lichtern
const BLEND_S: f64 = 1.5;
/// Eigenes Licht: folgt dem Finger in der Eltern-App
const OWN_BLEND_S: f64 = 0.4;

/// Anlass eines Lichts
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    #[serde(rename = "aus")]
    Off,
    /// noch Nacht: rot
    #[serde(rename = "rot")]
    Red,
    /// noch Nacht, „Rot in der Nacht“ ist aus: dunkel
    #[serde(rename = "dunkel")]
    Dark,
    /// Übergang ab der Aufstehzeit
    #[serde(rename = "uebergang")]
    Rise,
    #[serde(rename = "gruen")]
    Green,
    #[serde(rename = "eigen")]
    Own,
}

impl Kind {
    pub fn is_lit(self) -> bool {
        !matches!(self, Self::Off | Self::Dark)
    }
}

/// Ein Licht, wie es die Eltern einstellen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Look {
    #[serde(serialize_with = "effect_out", deserialize_with = "effect_in")]
    pub effect: Effect,
    #[serde(serialize_with = "colors_out", deserialize_with = "colors_in")]
    pub colors: Vec<Color>,
    /// Prozent, wie das Auge sie sieht
    pub level: u32,
    /// Sekunden je Durchgang
    pub seconds: u32,
}

impl Look {
    pub fn still(color: Color, level: u32) -> Self {
        Self {
            effect: Effect::Still,
            colors: vec![color],
            level,
            seconds: 1,
        }
    }

    fn first(&self) -> (Rgb, f64) {
        let c = self.colors.first().copied().unwrap_or_default();
        (scene::linear(c), self.level as f64)
    }

    fn scene(&self, blend: f64) -> Scene {
        Scene {
            effect: self.effect,
            colors: self.colors.iter().map(|c| scene::linear(*c)).collect(),
            level: scene::brightness(self.level as f64),
            seconds: self.seconds as f64,
            blend,
        }
    }
}

/// Langsamer Übergang zum Licht eines Schritts
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fade {
    /// Licht davor; ohne: aus dem Dunkeln
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<Look>,
    /// Sekunden ab dem Beginn des Schritts
    pub seconds: u32,
}

/// Ab `at` gilt dieses Licht, bis zum nächsten Schritt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    pub at: i64,
    pub kind: Kind,
    /// ohne: dunkel
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<Look>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fade: Option<Fade>,
}

impl Step {
    pub fn dark(at: i64, kind: Kind) -> Self {
        Self {
            at,
            kind,
            look: None,
            fade: None,
        }
    }

    /// Anteil des Übergangs (0 bis 1), ohne Übergang 1
    pub fn progress(&self, clock: f64) -> f64 {
        match &self.fade {
            Some(f) if f.seconds > 0 => {
                ((clock - self.at as f64) / f.seconds as f64).clamp(0.0, 1.0)
            }
            _ => 1.0,
        }
    }

    /// Szene zur Uhrzeit `clock`
    pub fn scene(&self, clock: f64) -> Scene {
        let Some(look) = &self.look else {
            return Scene::off(BLEND_S);
        };
        if let Some(f) = &self.fade {
            let from = f.from.as_ref().map_or(([0.0; 3], 0.0), Look::first);
            return Scene {
                effect: Effect::Still,
                colors: vec![scene::crossfade(from, look.first(), self.progress(clock))],
                level: 1.0,
                seconds: 1.0,
                blend: BLEND_S,
            };
        }
        look.scene(if self.kind == Kind::Own {
            OWN_BLEND_S
        } else {
            BLEND_S
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    pub revision: u64,
    pub created: i64,
    pub expires: i64,
    /// nach Zeit geordnet; der erste gilt beim Erstellen schon
    pub steps: Vec<Step>,
}

impl Plan {
    /// Brauchbar? Sonst nimmt die Lampe ihn nicht an.
    pub fn check(&self) -> Result<(), &'static str> {
        let n = self.steps.len();
        if n == 0 || n > STEPS_MAX {
            return Err("Zahl der Schritte");
        }
        if self.steps[0].at > self.created {
            return Err("Beginn fehlt");
        }
        if self.steps.windows(2).any(|w| w[0].at >= w[1].at) {
            return Err("Reihenfolge");
        }
        if self.expires <= self.created || self.expires > self.created + HOURS * 3600 {
            return Err("Ablauf");
        }
        Ok(())
    }

    /// Schritt zur Uhrzeit `clock`
    pub fn step(&self, clock: f64) -> Option<&Step> {
        self.steps.iter().rev().find(|s| s.at as f64 <= clock)
    }

    /// Nächster Wechsel nach `clock`
    pub fn next(&self, clock: f64) -> Option<&Step> {
        self.steps.iter().find(|s| s.at as f64 > clock)
    }
}

fn effect_out<S: Serializer>(e: &Effect, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(e.as_str())
}

fn effect_in<'de, D: Deserializer<'de>>(d: D) -> Result<Effect, D::Error> {
    let v = String::deserialize(d)?;
    Effect::parse(&v).ok_or_else(|| D::Error::custom("unbekannte Bewegung"))
}

fn colors_out<S: Serializer>(c: &[Color], s: S) -> Result<S::Ok, S::Error> {
    s.collect_seq(c.iter().map(|c| scene::format_color(*c)))
}

fn colors_in<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Color>, D::Error> {
    Vec::<String>::deserialize(d)?
        .iter()
        .map(|c| scene::parse_color(c).ok_or_else(|| D::Error::custom("Farbe als #rrggbb")))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan() -> Plan {
        let red = Look::still([255, 0, 0], 10);
        Plan {
            revision: 3,
            created: 1000,
            expires: 1000 + HOURS * 3600,
            steps: vec![
                Step {
                    look: Some(red.clone()),
                    ..Step::dark(900, Kind::Red)
                },
                Step {
                    look: Some(Look::still([0, 255, 0], 40)),
                    fade: Some(Fade {
                        from: Some(red),
                        seconds: 300,
                    }),
                    ..Step::dark(2000, Kind::Rise)
                },
                Step::dark(6000, Kind::Off),
            ],
        }
    }

    #[test]
    fn finds_the_step_for_every_moment() {
        let p = plan();
        assert_eq!(p.check(), Ok(()));
        assert!(p.step(899.9).is_none());
        for (t, kind) in [
            (900.0, Kind::Red),
            (1999.9, Kind::Red),
            (2000.0, Kind::Rise),
            (6000.0, Kind::Off),
            (9e9, Kind::Off),
        ] {
            assert_eq!(p.step(t).unwrap().kind, kind, "{t}");
        }
        assert_eq!(p.next(1000.0).unwrap().at, 2000);
        assert!(p.next(6000.0).is_none());
    }

    #[test]
    fn rise_goes_from_red_to_green() {
        let p = plan();
        let color = |t: f64| p.step(t).unwrap().scene(t).colors[0];
        assert_eq!(color(2000.0), [scene::brightness(10.0), 0.0, 0.0]);
        assert_eq!(color(2300.0), [0.0, scene::brightness(40.0), 0.0]);
        assert_eq!(color(5000.0), color(2300.0), "danach bleibt es grün");
        let half = color(2150.0);
        assert!(half[0] > 0.0 && half[1] > 0.0);
    }

    #[test]
    fn broken_plans_are_refused() {
        let bad = |f: fn(&mut Plan)| {
            let mut p = plan();
            f(&mut p);
            assert!(p.check().is_err());
        };
        bad(|p| p.steps.clear());
        bad(|p| p.steps.swap(1, 2));
        bad(|p| p.steps[0].at = 1001);
        bad(|p| p.expires += 1);
        bad(|p| p.expires = p.created);
        bad(|p| p.steps = (0..65).map(|i| Step::dark(900 + i, Kind::Off)).collect());
    }

    #[test]
    fn wire_format_is_fixed() {
        // Lampen im Feld lesen genau das; eine Änderung braucht eine neue Fassung
        let p = plan();
        let text = serde_json::to_string(&p).unwrap();
        assert_eq!(
            text,
            r##"{"revision":3,"created":1000,"expires":173800,"steps":[{"at":900,"kind":"rot","look":{"effect":"ruhig","colors":["#ff0000"],"level":10,"seconds":1}},{"at":2000,"kind":"uebergang","look":{"effect":"ruhig","colors":["#00ff00"],"level":40,"seconds":1},"fade":{"from":{"effect":"ruhig","colors":["#ff0000"],"level":10,"seconds":1},"seconds":300}},{"at":6000,"kind":"aus"}]}"##
        );
        assert_eq!(serde_json::from_str::<Plan>(&text).unwrap(), p);
        assert!(serde_json::from_str::<Plan>(&text.replace("ruhig", "blitz")).is_err());
        assert!(serde_json::from_str::<Plan>(&text.replace("#ff0000", "rot")).is_err());
    }
}
