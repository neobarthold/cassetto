//! Fertiges Bild für einen Streifen aus SK9822 und seine Stromgrenze. Jedes Bild
//! geht durch [`limit`], es gibt keinen anderen Weg zu den LEDs.

use libm::{ceil, floor, rint};

use crate::scene::Rgb;

/// mA je LED, auch dunkel
pub const IDLE_MA: f64 = 1.0;
/// mA je Farbe und LED bei voller Helligkeit
pub const CHANNEL_MA: f64 = 20.0;

/// Fertiges Bild: Farbwerte je LED und die Helligkeitsstufe (0..=31) aller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Output<const N: usize> {
    pub leds: [[u8; 3]; N],
    pub step: u8,
}

/// Länge der Übertragung für `leds` LEDs: Start (4), je LED 4, Ende (4 und ein
/// halber Takt je LED)
pub const fn frame_bytes(leds: usize) -> usize {
    4 + 4 * leds + 4 + leds.div_ceil(16)
}

impl<const N: usize> Output<N> {
    pub const DARK: Self = Self {
        leds: [[0; 3]; N],
        step: 0,
    };

    /// geschätzter mittlerer Strom des Streifens
    pub fn milliamps(&self) -> f64 {
        let sum: u32 = self.leds.iter().flatten().map(|v| *v as u32).sum();
        N as f64 * IDLE_MA + CHANNEL_MA * self.step as f64 / 31.0 * sum as f64 / 255.0
    }

    /// Bytes für den Streifen (`BYTES` = [`frame_bytes`]): Start, je LED Stufe
    /// und Blau, Grün, Rot, dann Nullen, damit alle LEDs das Bild übernehmen.
    pub fn bytes<const BYTES: usize>(&self) -> [u8; BYTES] {
        const { assert!(BYTES == frame_bytes(N)) };
        let mut out = [0; BYTES];
        for (dst, [r, g, b]) in out[4..].as_chunks_mut::<4>().0.iter_mut().zip(self.leds) {
            dst.copy_from_slice(&[0xE0 | self.step, b, g, r]);
        }
        out
    }
}

/// Was „voll“ heißt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Full {
    /// Alle LEDs in einer Farbe füllen das Budget gerade (Sockellicht: alle
    /// leuchten gleich, so ist 100 % bei jeder Farbe erreichbar)
    Strip,
    /// eine LED mit vollem Strom (Nachtlicht: die LEDs sind verschieden hell,
    /// siehe [`crate::lamp::SHARE`])
    Led,
}

/// Bild unter die Stromgrenze `max_ma` bringen (mittlerer Strom des Streifens).
pub fn limit<const N: usize>(frame: &[Rgb; N], max_ma: f64, full: Full) -> Output<N> {
    let free = max_ma - N as f64 * IDLE_MA;
    if free <= 0.0 || free.is_nan() {
        return Output::DARK;
    }
    // Stufe für den Farbwert 1 und höchste Summe aller Farbwerte
    let (full, most) = match full {
        Full::Strip => (free * 31.0 / (N as f64 * CHANNEL_MA), N as f64),
        Full::Led => (31.0, free / CHANNEL_MA),
    };
    let values = frame.map(|c| c.map(|w| if w > 0.0 { w.min(1.0) } else { 0.0 }));
    let sum: f64 = values.iter().flatten().sum();
    let k = if sum > most { most / sum } else { 1.0 };
    let peak = k * values.iter().flatten().copied().fold(0.0, f64::max);
    // kleinste Stufe, die reicht: Farben bleiben auch dunkel fein abgestuft,
    // Stromspitzen klein
    let step = ceil(full * peak).clamp(1.0, 31.0);
    let exact = values.map(|c| c.map(|w| 255.0 * (w * k * full / step).min(1.0)));
    let out = Output {
        leds: exact.map(|c| c.map(|v| rint(v) as u8)),
        step: step as u8,
    };
    if out.milliamps() <= max_ma {
        return out;
    }
    // Runden darf die Grenze nie reißen
    Output {
        leds: exact.map(|c| c.map(|v| floor(v) as u8)),
        ..out
    }
}
