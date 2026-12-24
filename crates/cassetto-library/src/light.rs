//! Sockellicht: Einstellungen der Eltern (nur in der Eltern-App, das Gerät
//! liest sie). Zwei Schalter: „Leuchtet von selbst“ (`light_auto`, folgt
//! Einschlafhörbuch und Aufstehlicht) und „Eigenes Licht“ (`light_on` mit
//! Bewegung, Farben, Helligkeit und Tempo). Beide aus = Licht ganz aus.
//! Was wann leuchtet, entscheidet cassetto-core (`light.rs`).

use std::collections::HashMap;

pub const KEY_AUTO: &str = "light_auto";
pub const KEY_AUTO_LEVEL: &str = "light_auto_level";
pub const KEY_ON: &str = "light_on";
pub const KEY_EFFECT: &str = "light_effect";
pub const KEY_COLORS: &str = "light_colors";
pub const KEY_LEVEL: &str = "light_level";
pub const KEY_SECONDS: &str = "light_seconds";

/// Höchste Stufe von `auto_level` (0 dunkel, 1 mittel, 2 hell)
pub const AUTO_LEVEL_MAX: u8 = 2;
/// Helligkeit des eigenen Lichts in Prozent
pub const LEVEL_RANGE: (u32, u32) = (5, 100);
/// Tempo: Sekunden je Durchgang. Nie unter 1 s: kein Blinken, das Kindern
/// schaden könnte.
pub const SECONDS_RANGE: (u32, u32) = (1, 30);
/// So viele Farben höchstens (nur der Farbwechsel nutzt mehr als eine)
pub const COLORS_MAX: usize = 6;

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

    /// Wert in der Tabelle `settings` und in der Eltern-App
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

pub fn format_color(c: Color) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LightSettings {
    /// Leuchtet von selbst (Einschlafhörbuch, Aufstehlicht, Start, Update)
    pub auto: bool,
    /// 0 dunkel, 1 mittel, 2 hell
    pub auto_level: u8,
    /// Eigenes Licht an
    pub on: bool,
    pub effect: Effect,
    /// 1..=[`COLORS_MAX`]
    pub colors: Vec<Color>,
    /// Prozent ([`LEVEL_RANGE`])
    pub level: u32,
    /// Sekunden je Durchgang ([`SECONDS_RANGE`])
    pub seconds: u32,
}

impl Default for LightSettings {
    fn default() -> Self {
        Self {
            auto: true,
            auto_level: 1,
            on: false,
            effect: Effect::Still,
            // warmes Weiß
            colors: vec![[0xff, 0xac, 0x5a]],
            level: 40,
            seconds: 6,
        }
    }
}

impl LightSettings {
    /// Fehlende oder ungültige Werte: Vorgabe, je Feld.
    pub fn from_map(map: &HashMap<String, String>) -> Self {
        let mut s = Self::default();
        let get = |k: &str| map.get(k).map(|v| v.trim());
        let num = |k: &str| get(k).and_then(|v| v.parse::<u32>().ok());
        let flag = |k: &str| match get(k) {
            Some("1") => Some(true),
            Some("0") => Some(false),
            _ => None,
        };
        let within = |r: (u32, u32)| move |v: &u32| (r.0..=r.1).contains(v);
        if let Some(v) = flag(KEY_AUTO) {
            s.auto = v;
        }
        if let Some(v) = num(KEY_AUTO_LEVEL).filter(|v| *v <= AUTO_LEVEL_MAX as u32) {
            s.auto_level = v as u8;
        }
        if let Some(v) = flag(KEY_ON) {
            s.on = v;
        }
        if let Some(v) = get(KEY_EFFECT).and_then(Effect::parse) {
            s.effect = v;
        }
        if let Some(v) = get(KEY_COLORS)
            .and_then(|v| v.split(',').map(parse_color).collect::<Option<Vec<_>>>())
            .filter(|v| (1..=COLORS_MAX).contains(&v.len()))
        {
            s.colors = v;
        }
        if let Some(v) = num(KEY_LEVEL).filter(within(LEVEL_RANGE)) {
            s.level = v;
        }
        if let Some(v) = num(KEY_SECONDS).filter(within(SECONDS_RANGE)) {
            s.seconds = v;
        }
        s
    }

    /// Alle Werte als Schlüssel/Wert für die Tabelle `settings`.
    pub fn to_pairs(&self) -> [(&'static str, String); 7] {
        let flag = |v: bool| if v { "1" } else { "0" }.to_string();
        let colors: Vec<_> = self.colors.iter().map(|c| format_color(*c)).collect();
        [
            (KEY_AUTO, flag(self.auto)),
            (KEY_AUTO_LEVEL, self.auto_level.to_string()),
            (KEY_ON, flag(self.on)),
            (KEY_EFFECT, self.effect.as_str().into()),
            (KEY_COLORS, colors.join(",")),
            (KEY_LEVEL, self.level.to_string()),
            (KEY_SECONDS, self.seconds.to_string()),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn round_trip() {
        let s = LightSettings {
            auto: false,
            auto_level: 2,
            on: true,
            effect: Effect::Change,
            colors: vec![[255, 0, 0], [0, 18, 255]],
            level: 75,
            seconds: 3,
        };
        let m: HashMap<_, _> = s
            .to_pairs()
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect();
        assert_eq!(m[KEY_COLORS], "#ff0000,#0012ff");
        assert_eq!(LightSettings::from_map(&m), s);
    }

    #[test]
    fn missing_and_broken_values_keep_the_default() {
        let d = LightSettings::default();
        assert!(d.auto && !d.on, "von selbst an, eigenes Licht aus");
        assert_eq!(LightSettings::from_map(&HashMap::new()), d);
        for (k, v) in [
            (KEY_AUTO, "vielleicht"),
            (KEY_AUTO_LEVEL, "3"),
            (KEY_EFFECT, "blitz"),
            (KEY_COLORS, "#ff0000,rot"),
            (KEY_COLORS, ""),
            (
                KEY_COLORS,
                "#000000,#000000,#000000,#000000,#000000,#000000,#000000",
            ),
            (KEY_LEVEL, "0"),
            (KEY_LEVEL, "101"),
            (KEY_SECONDS, "0"),
        ] {
            assert_eq!(LightSettings::from_map(&map(&[(k, v)])), d, "{k}={v}");
        }
    }

    #[test]
    fn colors() {
        assert_eq!(parse_color("#FF8800"), Some([255, 136, 0]));
        assert_eq!(format_color([255, 136, 0]), "#ff8800");
        for bad in ["ff8800", "#ff880", "#ff88000", "#gg8800", "#ä8800", ""] {
            assert_eq!(parse_color(bad), None, "{bad}");
        }
    }
}
