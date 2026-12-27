//! Farben, Bewegungen und weiches Überblenden. Kennt nur Licht, nicht den Anlass.

use alloc::vec::Vec;

use libm::{cos, exp, floor, pow};

/// Bewegung des Lichts
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Effect {
    /// steht still
    #[default]
    Still,
    /// atmet
    Pulse,
    /// blendet reihum durch die Farben
    Change,
    /// ein Lichtpunkt wandert
    Run,
    /// alle Farben, ohne eigene Farbwahl
    Rainbow,
}

impl Effect {
    pub const ALL: [Effect; 5] = [
        Effect::Still,
        Effect::Pulse,
        Effect::Change,
        Effect::Run,
        Effect::Rainbow,
    ];

    /// Wert in der Tabelle `settings`, in der Eltern-App und im Plan
    pub fn as_str(self) -> &'static str {
        match self {
            Effect::Still => "ruhig",
            Effect::Pulse => "puls",
            Effect::Change => "wechsel",
            Effect::Run => "lauf",
            Effect::Rainbow => "regenbogen",
        }
    }

    pub fn parse(v: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|e| e.as_str() == v.trim())
    }
}

/// Farbe wie im Browser (sRGB)
pub type Color = [u8; 3];

/// `#rrggbb`
pub fn parse_color(v: &str) -> Option<Color> {
    let h = v.trim().strip_prefix('#')?;
    if h.len() != 6 || !h.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let part = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    Some([part(0)?, part(2)?, part(4)?])
}

pub fn format_color(c: Color) -> alloc::string::String {
    alloc::format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

/// Rot, Grün, Blau als Lichtmenge von 0 bis 1
pub type Rgb = [f64; 3];

/// Farbe aus dem Browser als Lichtmenge
pub fn linear(c: Color) -> Rgb {
    c.map(|v| pow(v as f64 / 255.0, 2.2))
}

/// Prozent, wie das Auge sie sieht, als Lichtmenge
pub fn brightness(percent: f64) -> f64 {
    pow((percent / 100.0).clamp(0.0, 1.0), 2.2)
}

pub fn mix(a: Rgb, b: Rgb, t: f64) -> Rgb {
    core::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

/// Übergang von einem Licht (`percent` hell) zum nächsten, `t` von 0 bis 1.
/// Für das Auge gleichmäßig: Rot verschwindet nicht sofort neben dem viel
/// helleren Grün.
pub fn crossfade(from: (Rgb, f64), to: (Rgb, f64), t: f64) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    let (a, b) = (brightness(from.1 * (1.0 - t)), brightness(to.1 * t));
    core::array::from_fn(|i| from.0[i] * a + to.0[i] * b)
}

fn fract(v: f64) -> f64 {
    v - floor(v)
}

/// Was leuchten soll.
#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    pub effect: Effect,
    pub colors: Vec<Rgb>,
    /// Lichtmenge von 0 (aus) bis 1, siehe [`brightness`]
    pub level: f64,
    /// Sekunden je Durchgang
    pub seconds: f64,
    /// von der vorigen Szene so viele Sekunden überblenden
    pub blend: f64,
}

impl Scene {
    pub fn off(blend: f64) -> Self {
        Self {
            effect: Effect::Still,
            colors: Vec::new(),
            level: 0.0,
            seconds: 1.0,
            blend,
        }
    }

    pub fn is_off(&self) -> bool {
        self.level <= 0.0
    }

    /// Bild nach `t` Sekunden. `place`: Ort einer LED auf dem Ring (0 bis 1).
    pub fn frame_at<const N: usize>(&self, t: f64, place: impl Fn(usize) -> f64) -> [Rgb; N] {
        use core::f64::consts::TAU;
        let first = self.colors.first().copied().unwrap_or_default();
        // nie schneller als 1 s je Durchgang: kein Blinken
        let pass = t / self.seconds.max(1.0);
        let scale = |c: Rgb, v: f64| c.map(|w| w * v * self.level);
        match self.effect {
            Effect::Still => [scale(first, 1.0); N],
            // beginnt hell, wird dunkel und wieder hell
            Effect::Pulse => {
                let v = 0.03 + 0.97 * pow(0.5 + 0.5 * cos(TAU * pass), 2.2);
                [scale(first, v); N]
            }
            Effect::Change if self.colors.is_empty() => [[0.0; 3]; N],
            // jede Farbe die halbe Zeit halten, dann überblenden
            Effect::Change => {
                let n = self.colors.len();
                let i = floor(pass) as usize;
                let v = (fract(pass) * 2.0 - 1.0).max(0.0);
                let c = mix(self.colors[i % n], self.colors[(i + 1) % n], v);
                [scale(c, 1.0); N]
            }
            Effect::Run => core::array::from_fn(|i| {
                let way = fract(place(i) - pass + 0.5) - 0.5;
                scale(first, 0.02 + 0.98 * exp(-way * way * 90.0))
            }),
            Effect::Rainbow => core::array::from_fn(|i| {
                let h = pass + place(i) * 0.25;
                let part = |n: f64| {
                    let v = libm::fabs(fract(h + n / 3.0) * 6.0 - 3.0) - 1.0;
                    let v = v.clamp(0.0, 1.0);
                    v * v
                };
                scale([part(0.0), part(2.0), part(1.0)], 1.0)
            }),
        }
    }

    /// Wie [`Self::frame_at`], LEDs gleichmäßig rundherum
    pub fn frame<const N: usize>(&self, t: f64) -> [Rgb; N] {
        self.frame_at(t, |i| i as f64 / N as f64)
    }
}

/// Szenen über die Zeit (Sekunden einer Uhr, die nie zurückgeht).
pub struct Mixer<const N: usize> {
    scene: Scene,
    /// Beginn der Bewegung
    since: f64,
    /// Bild beim Wechsel der Szene und Zeitpunkt
    from: [Rgb; N],
    changed: f64,
    place: fn(usize) -> f64,
}

impl<const N: usize> Default for Mixer<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> Mixer<N> {
    pub fn new() -> Self {
        Self::with_places(|i| i as f64 / N as f64)
    }

    /// `place`: Ort jeder LED auf dem Ring (0 bis 1)
    pub fn with_places(place: fn(usize) -> f64) -> Self {
        Self {
            scene: Scene::off(0.0),
            since: 0.0,
            from: [[0.0; 3]; N],
            changed: 0.0,
            place,
        }
    }

    pub fn scene(&self) -> &Scene {
        &self.scene
    }

    pub fn set(&mut self, scene: Scene, now: f64) {
        self.from = self.frame(now);
        self.changed = now;
        // gleiche Bewegung (nur Farbe, Helligkeit): läuft ohne Sprung weiter
        if scene.effect != self.scene.effect || scene.seconds != self.scene.seconds {
            self.since = now;
        }
        self.scene = scene;
    }

    pub fn blending(&self, now: f64) -> bool {
        now - self.changed < self.scene.blend
    }

    pub fn moving(&self, now: f64) -> bool {
        self.blending(now) || (!self.scene.is_off() && self.scene.effect != Effect::Still)
    }

    pub fn dark(&self, now: f64) -> bool {
        self.scene.is_off() && !self.blending(now)
    }

    pub fn frame(&self, now: f64) -> [Rgb; N] {
        let to = self.scene.frame_at(now - self.since, self.place);
        if !self.blending(now) {
            return to;
        }
        let t = (now - self.changed) / self.scene.blend;
        core::array::from_fn(|i| mix(self.from[i], to[i], t))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors() {
        assert_eq!(parse_color("#FF8800"), Some([255, 136, 0]));
        assert_eq!(format_color([255, 136, 0]), "#ff8800");
        for bad in ["ff8800", "#ff880", "#ff88000", "#gg8800", "#ä8800", ""] {
            assert_eq!(parse_color(bad), None, "{bad}");
        }
    }

    #[test]
    fn crossfade_ends_exactly_at_both_lights() {
        let (red, green) = (([1.0, 0.0, 0.0], 10.0), ([0.0, 1.0, 0.0], 40.0));
        assert_eq!(crossfade(red, green, 0.0), [brightness(10.0), 0.0, 0.0]);
        assert_eq!(crossfade(red, green, 1.0), [0.0, brightness(40.0), 0.0]);
        let half = crossfade(red, green, 0.5);
        assert_eq!(half, [brightness(5.0), brightness(20.0), 0.0]);
        // ohne Rot blendet Grün aus dem Dunkeln auf
        assert_eq!(crossfade(([0.0; 3], 0.0), green, 0.0), [0.0; 3]);
    }

    #[test]
    fn places_move_the_point_of_light() {
        let s = Scene {
            effect: Effect::Run,
            colors: alloc::vec![[1.0, 0.0, 0.0]],
            level: 1.0,
            seconds: 4.0,
            blend: 0.0,
        };
        // alle LEDs am selben Ort leuchten gleich
        let f: [Rgb; 3] = s.frame_at(1.0, |_| 0.25);
        assert!(f.iter().all(|c| *c == f[0] && c[0] > 0.99));
        let f: [Rgb; 3] = s.frame_at(1.0, |i| [0.25, 0.5, 0.75][i]);
        assert!(f[0][0] > 0.99 && f[2][0] < 0.03);
    }
}
