//! Einstellungen der Eltern (Tabelle `settings`, Schlüssel/Wert als Text).
//! Fehlende oder ungültige Werte gelten als Standard; gespeichert wird nur,
//! was jemand ändert.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::light::LightSettings;

pub const KEY_AUTO_PAUSE_MINUTES: &str = "auto_pause_minutes";
pub const KEY_RESUME_HOURS: &str = "resume_hours";
pub const KEY_VOLUME_LEVELS: &str = "volume_levels";
pub const KEY_VOLUME_LEVEL: &str = "volume_level";
pub const KEY_HOME_LAYOUT: &str = "home_layout";
pub const KEY_WAKE_LOOK: &str = "wake_look";
pub const KEY_WAKE_ENABLED: &str = "wake_enabled";
pub const KEY_WAKE_TIME: &str = "wake_time";
pub const KEY_WAKE_WEEKEND_TIME: &str = "wake_weekend_time";
pub const KEY_WAKE_RED_MINUTES: &str = "wake_red_minutes";
pub const KEY_WAKE_GREEN_MINUTES: &str = "wake_green_minutes";
pub const KEY_WAKE_SKIP: &str = "wake_skip";
pub const KEY_WAKE_START: &str = "wake_start";
/// Einschlafhörbuch: zuletzt gewählte Folge (leer = „Ohne Hörbuch“)
pub const KEY_SLEEP_EPISODE: &str = "sleep_episode";
/// Einschlafhörbuch: Stopp nach N Minuten, 0 = am Ende des Hörbuchs
/// (bis 2026-12: am Kapitelende)
pub const KEY_SLEEP_STOP: &str = "sleep_stop";
/// Einschlafhörbuch: laufende bzw. letzte Nacht ([`SleepSession`]); schreibt
/// nur das Gerät
pub const KEY_SLEEP_SESSION: &str = "sleep_session";

/// Stopp des Einschlafhörbuchs: Minuten oder [`SLEEP_STOP_END`] (das
/// gewählte Hörbuch ganz abspielen).
pub const SLEEP_STOP_END: u32 = 0;
pub const SLEEP_STOP_OPTIONS: [u32; 5] = [15, 30, 45, 60, SLEEP_STOP_END];

/// Aufstehlicht: Rot-Vorlauf (0 = kein Rot) und Grün-Dauer in Minuten
pub const WAKE_RED_OPTIONS: [u32; 7] = [0, 30, 60, 90, 120, 150, 180];
pub const WAKE_GREEN_OPTIONS: [u32; 4] = [15, 30, 60, 120];
pub const WAKE_RED_MAX: u32 = 180;
pub const WAKE_GREEN_MAX: u32 = 120;

/// Auto-Pause „Unbegrenzt“: hält nicht von selbst an.
pub const AUTO_PAUSE_UNLIMITED: u32 = 0;
/// Erlaubte Werte (wie in der alten Mello, dazu „Unbegrenzt“ als letzte Wahl).
pub const AUTO_PAUSE_OPTIONS: [u32; 5] = [15, 30, 60, 120, AUTO_PAUSE_UNLIMITED];
pub const RESUME_HOURS_OPTIONS: [u32; 4] = [12, 24, 48, 96];

/// Eine Lautstärkestufe je Ausgang, in Prozent des Mixer-Reglers.
/// `speaker`: WM8960 `Speaker`, `bt`: Bluetooth (Phase 4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct VolumeLevel {
    pub speaker: u8,
    pub bt: u8,
}

/// Stufen der alten Mello (config.py `DEFAULT_VOLUME_LEVELS`).
pub const DEFAULT_VOLUME_LEVELS: [VolumeLevel; 3] = [
    VolumeLevel {
        speaker: 88,
        bt: 20,
    },
    VolumeLevel {
        speaker: 94,
        bt: 40,
    },
    VolumeLevel {
        speaker: 98,
        bt: 65,
    },
];
/// Gültige Bereiche (alte Mello `VOLUME_RANGE`).
pub const SPEAKER_RANGE: (u8, u8) = (50, 100);
pub const BT_RANGE: (u8, u8) = (5, 100);

/// Anordnung der Figuren auf der Startseite (Einstellungen am Gerät).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HomeLayout {
    /// wenige Figuren eine Reihe großer Kacheln, sonst zwei Reihen
    /// (Grenze in cassetto-core, `HOME_LARGE_MAX`)
    #[default]
    Auto,
    /// immer eine Reihe großer Kacheln
    OneRow,
    /// immer zwei Reihen
    TwoRows,
}

impl HomeLayout {
    pub const ALL: [HomeLayout; 3] = [HomeLayout::Auto, HomeLayout::OneRow, HomeLayout::TwoRows];

    /// Wert in der Tabelle `settings`
    pub fn as_str(self) -> &'static str {
        match self {
            HomeLayout::Auto => "auto",
            HomeLayout::OneRow => "one_row",
            HomeLayout::TwoRows => "two_rows",
        }
    }

    pub fn parse(v: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|l| l.as_str() == v.trim())
    }
}

// ---------- Aussehen des Aufstehlichts (Lichtlabor am Gerät) ----------

/// Formen, Farben, Größen und Effekte als Schlüssel im gespeicherten JSON.
/// Reihenfolge = Tabellen in cassetto-core `lightlab.rs` (dort die Anzeige-
/// namen und Farbwerte); gespeichert wird der Name, nicht die Stelle, damit
/// eine spätere Umsortierung alte Werte nicht verschiebt.
pub const WAKE_SHAPES: [&str; 6] = [
    "flaeche", "rahmen", "streifen", "verlauf", "punkt", "himmel",
];
pub const WAKE_COLORS: [&str; 8] = [
    "gruen",
    "mint",
    "gelbgruen",
    "gelb",
    "orange",
    "rot",
    "rosa",
    "lila",
];
pub const WAKE_SIZES: [&str; 3] = ["klein", "mittel", "gross"];
pub const WAKE_EFFECTS: [&str; 2] = ["ruhig", "atmen"];

/// Farbstärke in Prozent
pub const WAKE_STRENGTH: (u32, u32) = (1, 100);
/// Beleuchtung: kleinste Stufe (0 wäre ganz aus) und Bezug der Vorgaben
/// (Touch Display 2, `max_brightness` 31)
pub const WAKE_LEVEL_MIN: u32 = 1;
pub const WAKE_LEVEL_REF: u32 = 31;

/// Beleuchtung auf 1..`max` (nie 0; ohne gültiges max bleibt 1).
pub fn clamp_level(v: i64, max: u32) -> u32 {
    v.clamp(WAKE_LEVEL_MIN as i64, max.max(WAKE_LEVEL_MIN) as i64) as u32
}

/// Stufe von einem Panel mit `from` Stufen auf eins mit `to` umrechnen:
/// proportional, gerundet, mindestens 1, höchstens `to`.
pub fn rescale_level(level: u32, from: u32, to: u32) -> u32 {
    if from == to || from == 0 {
        return clamp_level(level as i64, to);
    }
    let v = (level as u64 * to as u64 + from as u64 / 2) / from as u64;
    clamp_level(v as i64, to)
}

/// Ein Zustand des Aufstehlichts. Chips als Index in die Tabellen oben,
/// Farbstärke in Prozent, Beleuchtung als Stufe bezogen auf
/// [`WakeLook::level_max`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WakeSlot {
    pub shape: usize,
    pub color: usize,
    pub strength: u32,
    pub size: usize,
    pub level: u32,
    pub effect: usize,
}

/// Aussehen des Aufstehlichts (`wake_look`): „Zu früh“ und „Aufstehen“,
/// eingestellt im Lichtlabor am Gerät (nur dort, wie `home_layout`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WakeLook {
    /// [0] „Zu früh“, [1] „Aufstehen“
    pub slots: [WakeSlot; 2],
    /// `max_brightness` des Panels, auf das sich `level` bezieht
    pub level_max: u32,
}

impl WakeSlot {
    /// Vorgaben (im dunklen Zimmer am Gerät gewählt, bezogen auf [`WAKE_LEVEL_REF`]):
    /// „Zu früh“ Mond, Rot, 66 %, Groß, Beleuchtung 7, Ruhig; „Aufstehen“
    /// Verlauf, Grün, 73 %, Mittel, Beleuchtung 10, Atmen.
    pub const fn default_for(slot: usize) -> Self {
        if slot == 0 {
            Self {
                shape: 5,
                color: 5,
                strength: 66,
                size: 2,
                level: 7,
                effect: 0,
            }
        } else {
            Self {
                shape: 3,
                color: 0,
                strength: 73,
                size: 1,
                level: 10,
                effect: 1,
            }
        }
    }

    fn to_json(self) -> serde_json::Value {
        serde_json::json!({
            "shape": WAKE_SHAPES[self.shape.min(WAKE_SHAPES.len() - 1)],
            "color": WAKE_COLORS[self.color.min(WAKE_COLORS.len() - 1)],
            "strength": self.strength,
            "size": WAKE_SIZES[self.size.min(WAKE_SIZES.len() - 1)],
            "level": self.level,
            "effect": WAKE_EFFECTS[self.effect.min(WAKE_EFFECTS.len() - 1)],
        })
    }

    /// Tolerant lesen: Fehlt ein Feld oder ist es ungültig, gilt die
    /// Vorgabe dieses Felds; Zahlen werden in ihren Bereich geklemmt.
    fn from_json(v: Option<&serde_json::Value>, slot: usize, level_max: u32) -> Self {
        let d = Self::default_for(slot);
        let name = |k: &str, table: &[&str], dflt: usize| {
            v.and_then(|v| v.get(k))
                .and_then(|v| v.as_str())
                .and_then(|s| table.iter().position(|t| *t == s.trim()))
                .unwrap_or(dflt)
        };
        let num = |k: &str| {
            v.and_then(|v| v.get(k)).and_then(|v| {
                v.as_i64().or_else(|| {
                    v.as_f64()
                        .filter(|f| f.is_finite())
                        .map(|f| f.round() as i64)
                })
            })
        };
        Self {
            shape: name("shape", &WAKE_SHAPES, d.shape),
            color: name("color", &WAKE_COLORS, d.color),
            strength: num("strength").map_or(d.strength, |s| {
                s.clamp(WAKE_STRENGTH.0 as i64, WAKE_STRENGTH.1 as i64) as u32
            }),
            size: name("size", &WAKE_SIZES, d.size),
            // außerhalb 1..level_max: Vorgabe, nicht geklemmt (sonst würde
            // aus Unsinn die hellste Stufe – nachts im Kinderzimmer)
            level: num("level")
                .filter(|l| (WAKE_LEVEL_MIN as i64..=level_max as i64).contains(l))
                .map_or_else(
                    || rescale_level(d.level, WAKE_LEVEL_REF, level_max),
                    |l| l as u32,
                ),
            effect: name("effect", &WAKE_EFFECTS, d.effect),
        }
    }
}

impl Default for WakeLook {
    fn default() -> Self {
        Self {
            slots: [WakeSlot::default_for(0), WakeSlot::default_for(1)],
            level_max: WAKE_LEVEL_REF,
        }
    }
}

impl WakeLook {
    /// Wert in der Tabelle `settings`, z. B.
    /// `{"level_max":31,"early":{"shape":"himmel",…},"wake":{…}}`
    pub fn to_json(&self) -> String {
        serde_json::json!({
            "level_max": self.level_max,
            "early": self.slots[0].to_json(),
            "wake": self.slots[1].to_json(),
        })
        .to_string()
    }

    /// Tolerant: kein JSON-Objekt → Vorgabe; einzelne Felder siehe
    /// [`WakeSlot`]. Ohne gültiges `level_max` gilt [`WAKE_LEVEL_REF`].
    pub fn parse(v: &str) -> Self {
        let Ok(serde_json::Value::Object(o)) = serde_json::from_str::<serde_json::Value>(v) else {
            return Self::default();
        };
        let level_max = o
            .get("level_max")
            .and_then(|v| v.as_u64())
            .filter(|m| (WAKE_LEVEL_MIN as u64..=u32::MAX as u64).contains(m))
            .map_or(WAKE_LEVEL_REF, |m| m as u32);
        Self {
            slots: [
                WakeSlot::from_json(o.get("early"), 0, level_max),
                WakeSlot::from_json(o.get("wake"), 1, level_max),
            ],
            level_max,
        }
    }
}

// ---------- Aufstehlicht: Zeiten (Gerät und Eltern-App) ----------

/// Zeiten des Aufstehlichts (Zeitlogik in [`crate::wake`]). Zeiten als
/// Minuten seit Mitternacht; beim Lesen kein 5-min-Raster (die Eltern-App
/// darf jede Minute).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WakeSettings {
    /// `wake_enabled`: Standard aus (Geräte ändern sich nach dem Update nicht)
    pub enabled: bool,
    /// `wake_time`: Aufstehzeit Mo–Fr-Morgen
    pub time: u32,
    /// `wake_weekend_time`: Aufstehzeit Sa/So-Morgen
    pub weekend_time: u32,
    /// `wake_red_minutes`: so lange vorher Rot ([`WAKE_RED_OPTIONS`]); 0 =
    /// „Ab Start“: Rot nur nach dem Start von Hand (`start`)
    pub red_minutes: u32,
    /// `wake_green_minutes`: so lange ab der Aufstehzeit Grün
    pub green_minutes: u32,
    /// `wake_skip`: dieser Morgen ist ausgesetzt („Heute aus“)
    pub skip: Option<crate::wake::Date>,
    /// `wake_start`: für diesen Morgen von Hand gestartet („Jetzt starten“):
    /// Rot ab dem Start bis zur Aufstehzeit
    pub start: Option<crate::wake::Date>,
}

impl Default for WakeSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            time: 7 * 60,
            weekend_time: 8 * 60,
            red_minutes: 0,
            green_minutes: 60,
            skip: None,
            start: None,
        }
    }
}

/// `HH:MM` (Stunde auch einstellig) → Minuten seit Mitternacht.
pub fn parse_hm(v: &str) -> Option<u32> {
    let (h, m) = v.trim().split_once(':')?;
    let digits = |s: &str, n: std::ops::RangeInclusive<usize>| {
        n.contains(&s.len()) && s.bytes().all(|c| c.is_ascii_digit())
    };
    if !digits(h, 1..=2) || !digits(m, 2..=2) {
        return None;
    }
    let (h, m) = (h.parse::<u32>().ok()?, m.parse::<u32>().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

/// Minuten seit Mitternacht → `HH:MM`.
pub fn format_hm(min: u32) -> String {
    crate::wake::hm(min)
}

/// `true`/`1` bzw. `false`/`0`
fn parse_bool(v: &str) -> Option<bool> {
    match v.trim() {
        "1" | "true" => Some(true),
        "0" | "false" => Some(false),
        _ => None,
    }
}

impl WakeSettings {
    fn from_map(map: &HashMap<String, String>) -> Self {
        let mut s = Self::default();
        let get = |k: &str| map.get(k).map(String::as_str);
        if let Some(v) = get(KEY_WAKE_ENABLED).and_then(parse_bool) {
            s.enabled = v;
        }
        if let Some(v) = get(KEY_WAKE_TIME).and_then(parse_hm) {
            s.time = v;
        }
        if let Some(v) = get(KEY_WAKE_WEEKEND_TIME).and_then(parse_hm) {
            s.weekend_time = v;
        }
        let num = |k: &str| get(k).and_then(|v| v.trim().parse::<u32>().ok());
        if let Some(v) = num(KEY_WAKE_RED_MINUTES).filter(|v| WAKE_RED_OPTIONS.contains(v)) {
            s.red_minutes = v;
        }
        if let Some(v) = num(KEY_WAKE_GREEN_MINUTES).filter(|v| WAKE_GREEN_OPTIONS.contains(v)) {
            s.green_minutes = v;
        }
        s.skip = get(KEY_WAKE_SKIP).and_then(crate::wake::Date::parse);
        s.start = get(KEY_WAKE_START).and_then(crate::wake::Date::parse);
        s
    }

    /// Alle Werte als Schlüssel/Wert für die Tabelle `settings`.
    pub fn to_pairs(&self) -> [(&'static str, String); 7] {
        [
            (
                KEY_WAKE_ENABLED,
                if self.enabled { "1" } else { "0" }.into(),
            ),
            (KEY_WAKE_TIME, format_hm(self.time)),
            (KEY_WAKE_WEEKEND_TIME, format_hm(self.weekend_time)),
            (KEY_WAKE_RED_MINUTES, self.red_minutes.to_string()),
            (KEY_WAKE_GREEN_MINUTES, self.green_minutes.to_string()),
            (
                KEY_WAKE_SKIP,
                self.skip.map(|d| d.to_string()).unwrap_or_default(),
            ),
            (
                KEY_WAKE_START,
                self.start.map(|d| d.to_string()).unwrap_or_default(),
            ),
        ]
    }
}

/// Geänderte Felder des Aufstehlichts (nur was jemand gesetzt hat). Gerät und
/// Eltern-App schreiben nur ihre geänderten Schlüssel und übernehmen vom
/// anderen nur dessen geänderte Felder: So überschreibt keiner den anderen
/// mit einem älteren Stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WakePatch {
    pub enabled: Option<bool>,
    pub time: Option<u32>,
    pub weekend_time: Option<u32>,
    pub red_minutes: Option<u32>,
    pub green_minutes: Option<u32>,
    /// `Some(None)`: „Heute aus“ zurücknehmen
    pub skip: Option<Option<crate::wake::Date>>,
    /// `Some(None)`: Start zurücknehmen
    pub start: Option<Option<crate::wake::Date>>,
}

impl WakePatch {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    pub fn apply(&self, s: &mut WakeSettings) {
        if let Some(v) = self.enabled {
            s.enabled = v;
        }
        if let Some(v) = self.time {
            s.time = v;
        }
        if let Some(v) = self.weekend_time {
            s.weekend_time = v;
        }
        if let Some(v) = self.red_minutes {
            s.red_minutes = v;
        }
        if let Some(v) = self.green_minutes {
            s.green_minutes = v;
        }
        if let Some(v) = self.skip {
            s.skip = v;
        }
        if let Some(v) = self.start {
            s.start = v;
        }
    }

    /// Schlüssel/Wert der gesetzten Felder (Werte wie in [`WakeSettings::to_pairs`]).
    pub fn pairs(&self) -> Vec<(&'static str, String)> {
        let mut s = WakeSettings::default();
        self.apply(&mut s);
        let set = [
            self.enabled.is_some(),
            self.time.is_some(),
            self.weekend_time.is_some(),
            self.red_minutes.is_some(),
            self.green_minutes.is_some(),
            self.skip.is_some(),
            self.start.is_some(),
        ];
        s.to_pairs()
            .into_iter()
            .zip(set)
            .filter_map(|(p, on)| on.then_some(p))
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// Minuten Wiedergabe bis „Gute Nacht“; [`AUTO_PAUSE_UNLIMITED`] (0) = nie
    pub auto_pause_minutes: u32,
    pub resume_hours: u32,
    pub volume_levels: [VolumeLevel; 3],
    /// Gewählte Stufe 0..=2 (Knopf am Gerät)
    pub volume_level: u8,
    /// Startseite: eine oder zwei Reihen (nur am Gerät einstellbar)
    pub home_layout: HomeLayout,
    /// Aussehen des Aufstehlichts (nur am Gerät einstellbar, Lichtlabor)
    pub wake_look: WakeLook,
    /// Zeiten des Aufstehlichts (Gerät und Eltern-App)
    pub wake: WakeSettings,
    /// Einschlafhörbuch der letzten Wahl (`None` = ohne Hörbuch). Ob die
    /// Folge noch in der Liste steht, prüft, wer sie verwendet.
    pub sleep_episode: Option<i64>,
    /// Stopp nach Minuten, [`SLEEP_STOP_END`] (0) = am Ende des Hörbuchs
    pub sleep_stop: u32,
    /// Sockellicht (nur in der Eltern-App einstellbar)
    pub light: LightSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            auto_pause_minutes: 30,
            resume_hours: 96,
            volume_levels: DEFAULT_VOLUME_LEVELS,
            // mittlere Stufe = 94 %, wie cassetto-audio.sh beim Start
            volume_level: 1,
            home_layout: HomeLayout::Auto,
            wake_look: WakeLook::default(),
            wake: WakeSettings::default(),
            sleep_episode: None,
            sleep_stop: 30,
            light: LightSettings::default(),
        }
    }
}

impl Settings {
    pub fn from_map(map: &HashMap<String, String>) -> Self {
        let mut s = Settings::default();
        let num = |k: &str| map.get(k).and_then(|v| v.trim().parse::<u32>().ok());
        if let Some(v) = num(KEY_AUTO_PAUSE_MINUTES).filter(|v| AUTO_PAUSE_OPTIONS.contains(v)) {
            s.auto_pause_minutes = v;
        }
        if let Some(v) = num(KEY_RESUME_HOURS).filter(|v| RESUME_HOURS_OPTIONS.contains(v)) {
            s.resume_hours = v;
        }
        if let Some(v) = num(KEY_VOLUME_LEVEL).filter(|v| *v <= 2) {
            s.volume_level = v as u8;
        }
        if let Some(v) = map.get(KEY_HOME_LAYOUT).and_then(|v| HomeLayout::parse(v)) {
            s.home_layout = v;
        }
        if let Some(v) = map.get(KEY_WAKE_LOOK) {
            s.wake_look = WakeLook::parse(v);
        }
        s.wake = WakeSettings::from_map(map);
        s.light = LightSettings::from_map(map);
        s.sleep_episode = map
            .get(KEY_SLEEP_EPISODE)
            .and_then(|v| v.trim().parse::<i64>().ok())
            .filter(|v| *v > 0);
        if let Some(v) = num(KEY_SLEEP_STOP).filter(|v| SLEEP_STOP_OPTIONS.contains(v)) {
            s.sleep_stop = v;
        }
        if let Some(levels) = map
            .get(KEY_VOLUME_LEVELS)
            .and_then(|v| serde_json::from_str::<Vec<VolumeLevel>>(v).ok())
            .filter(|l| l.len() == 3)
        {
            for (dst, src) in s.volume_levels.iter_mut().zip(levels) {
                *dst = VolumeLevel {
                    speaker: src.speaker.clamp(SPEAKER_RANGE.0, SPEAKER_RANGE.1),
                    bt: src.bt.clamp(BT_RANGE.0, BT_RANGE.1),
                };
            }
        }
        s
    }

    pub fn volume_levels_json(levels: &[VolumeLevel; 3]) -> String {
        serde_json::to_string(levels).unwrap_or_default()
    }
}

// ---------- Einschlafhörbuch: Nacht-Zustand (nur Gerät) ----------

/// Eine Nacht mit Einschlafhörbuch (`sleep_session`), damit ein Neustart der
/// App weiß, dass ein Hörbuch lief: Dann bleibt es pausiert und der Stopp
/// gilt als erreicht (nach einem Absturz nie plötzlich laut). Schreibt nur
/// das Gerät; die Eltern-App darf sie lesen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SleepSession {
    /// Morgen, für den das Aufstehlicht gestartet wurde
    pub morning: crate::wake::Date,
    pub episode: i64,
    /// Stopp (Beginn des Ausblendens) in Unix-Sekunden; bei „Hörbuchende“
    /// geschätzt
    pub stop_at: i64,
    /// Stopp am Ende des Hörbuchs statt nach Minuten (Eltern-App zeigt dann
    /// „Bis zum Hörbuchende“ statt einer Uhrzeit)
    pub book_end: bool,
    /// Stopp erreicht bzw. Hörbuch aus (für diese Nacht vorbei)
    pub ended: bool,
}

impl SleepSession {
    /// Wert in der Tabelle `settings`, z. B.
    /// `{"morning":"2026-12-08","episode":12,"stop_at":1796673600,"book_end":false,"ended":false}`
    pub fn to_json(&self) -> String {
        serde_json::json!({
            "morning": self.morning.to_string(),
            "episode": self.episode,
            "stop_at": self.stop_at,
            "book_end": self.book_end,
            "ended": self.ended,
        })
        .to_string()
    }

    /// `None` bei leerem oder unlesbarem Wert (dann gab es keine Nacht).
    pub fn parse(v: &str) -> Option<Self> {
        let o = serde_json::from_str::<serde_json::Value>(v).ok()?;
        Some(Self {
            morning: crate::wake::Date::parse(o.get("morning")?.as_str()?)?,
            episode: o.get("episode")?.as_i64().filter(|e| *e > 0)?,
            stop_at: o.get("stop_at")?.as_i64()?,
            // ohne Angabe (Stand vor PR 3): Stopp nach Minuten; „chapter_end“
            // (bis 2026-12) zeigt ebenfalls keine Uhrzeit
            book_end: o
                .get("book_end")
                .or_else(|| o.get("chapter_end"))
                .and_then(|e| e.as_bool())
                .unwrap_or(false),
            // ohne Angabe: nicht beendet – der Neustart hält die Quelle an
            // und lässt den Ausgang still (lieber still als laut)
            ended: o.get("ended").and_then(|e| e.as_bool()).unwrap_or(false),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(k: &str, v: &str) -> HashMap<String, String> {
        HashMap::from([(k.to_owned(), v.to_owned())])
    }

    #[test]
    fn sleep_session_round_trip_and_tolerant_parse() {
        let s = SleepSession {
            morning: crate::wake::Date::parse("2026-12-08").unwrap(),
            episode: 12,
            stop_at: 1_796_673_600,
            book_end: false,
            ended: false,
        };
        assert_eq!(SleepSession::parse(&s.to_json()), Some(s));
        let c = SleepSession {
            book_end: true,
            ended: true,
            ..s
        };
        assert_eq!(SleepSession::parse(&c.to_json()), Some(c));
        assert_eq!(SleepSession::parse(""), None);
        assert_eq!(SleepSession::parse("{}"), None);
        assert_eq!(
            SleepSession::parse(r#"{"morning":"2026-12-08","episode":0,"stop_at":1}"#),
            None
        );
        // ohne „ended“: nicht beendet (Neustart hält an, Ausgang still)
        let p = SleepSession::parse(r#"{"morning":"2026-12-08","episode":3,"stop_at":1}"#).unwrap();
        assert!(!p.ended);
        assert!(!p.book_end);
        // Stand bis 2026-12: „chapter_end“
        let old = SleepSession::parse(
            r#"{"morning":"2026-12-08","episode":3,"stop_at":1,"chapter_end":true,"ended":true}"#,
        )
        .unwrap();
        assert!(old.book_end);
    }

    #[test]
    fn auto_pause_accepts_unlimited_and_falls_back_to_30() {
        for v in AUTO_PAUSE_OPTIONS {
            assert_eq!(
                Settings::from_map(&map(KEY_AUTO_PAUSE_MINUTES, &v.to_string())).auto_pause_minutes,
                v
            );
        }
        assert_eq!(
            Settings::from_map(&map(KEY_AUTO_PAUSE_MINUTES, "0")).auto_pause_minutes,
            AUTO_PAUSE_UNLIMITED
        );
        for bad in ["", "45", "-1", "unbegrenzt", "1e9"] {
            assert_eq!(
                Settings::from_map(&map(KEY_AUTO_PAUSE_MINUTES, bad)).auto_pause_minutes,
                30,
                "{bad:?}"
            );
        }
    }

    #[test]
    fn home_layout_parses_and_falls_back_to_auto() {
        assert_eq!(
            Settings::from_map(&HashMap::new()).home_layout,
            HomeLayout::Auto
        );
        for l in HomeLayout::ALL {
            assert_eq!(HomeLayout::parse(l.as_str()), Some(l));
            assert_eq!(
                Settings::from_map(&map(KEY_HOME_LAYOUT, l.as_str())).home_layout,
                l
            );
        }
        assert_eq!(
            Settings::from_map(&map(KEY_HOME_LAYOUT, " two_rows\n")).home_layout,
            HomeLayout::TwoRows
        );
        for bad in ["", "one-row", "ONE_ROW", "3"] {
            assert_eq!(
                Settings::from_map(&map(KEY_HOME_LAYOUT, bad)).home_layout,
                HomeLayout::Auto,
                "{bad:?}"
            );
        }
    }

    #[test]
    fn wake_look_defaults_and_roundtrip() {
        let d = Settings::from_map(&HashMap::new()).wake_look;
        assert_eq!(d, WakeLook::default());
        assert_eq!(d.level_max, 31);
        assert_eq!(
            d.to_json(),
            r#"{"early":{"color":"rot","effect":"ruhig","level":7,"shape":"himmel","size":"gross","strength":66},"level_max":31,"wake":{"color":"gruen","effect":"atmen","level":10,"shape":"verlauf","size":"mittel","strength":73}}"#
        );
        let look = WakeLook {
            slots: [
                WakeSlot {
                    shape: 0,
                    color: 7,
                    strength: 1,
                    size: 0,
                    level: 1,
                    effect: 1,
                },
                WakeSlot {
                    shape: 4,
                    color: 3,
                    strength: 100,
                    size: 2,
                    level: 200,
                    effect: 0,
                },
            ],
            level_max: 255,
        };
        assert_eq!(WakeLook::parse(&look.to_json()), look);
        assert_eq!(
            Settings::from_map(&map(KEY_WAKE_LOOK, &look.to_json())).wake_look,
            look
        );
    }

    #[test]
    fn wake_look_falls_back_per_field() {
        // kein JSON-Objekt: alles Vorgabe
        for bad in ["", "null", "[]", "42", "\"rot\"", "{kaputt"] {
            assert_eq!(
                Settings::from_map(&map(KEY_WAKE_LOOK, bad)).wake_look,
                WakeLook::default(),
                "{bad:?}"
            );
        }
        // einzelne Felder ungültig, fehlend oder außerhalb: Vorgabe bzw. geklemmt
        let l = WakeLook::parse(
            r#"{"level_max":31,
                "early":{"shape":"stern","color":"lila","strength":0,"size":7,"level":99,"effect":"atmen"},
                "wake":{"shape":" punkt ","strength":250.4,"level":-3,"effect":null}}"#,
        );
        let e = l.slots[0];
        assert_eq!(e.shape, 5, "unbekannte Form → Vorgabe");
        assert_eq!(e.color, 7);
        assert_eq!(e.strength, 1, "nie 0 %");
        assert_eq!(e.size, 2, "Zahl statt Name → Vorgabe");
        assert_eq!(
            e.level, 7,
            "über level_max → Vorgabe, nicht die hellste Stufe"
        );
        assert_eq!(e.effect, 1);
        let w = l.slots[1];
        assert_eq!(w.shape, 4);
        assert_eq!(w.color, 0, "fehlt → Vorgabe");
        assert_eq!(w.strength, 100);
        assert_eq!(w.size, 1);
        assert_eq!(w.level, 10, "unter 1 → Vorgabe");
        assert_eq!(w.effect, 1, "null → Vorgabe");
        // Zustand fehlt ganz: Vorgabe dieses Zustands
        let l = WakeLook::parse(r#"{"level_max":31,"early":{"color":"gelb"}}"#);
        assert_eq!(l.slots[0].color, 3);
        assert_eq!(l.slots[0].shape, 5);
        assert_eq!(l.slots[1], WakeSlot::default_for(1));
        // level_max ungültig: Bezug 31; fehlende Stufe auf ein anderes
        // Panel umgerechnet
        for m in ["0", "-1", "\"31\"", "1e12", "5000000000"] {
            let l = WakeLook::parse(&format!(r#"{{"level_max":{m},"early":{{"level":40}}}}"#));
            assert_eq!(l.level_max, 31, "{m}");
            assert_eq!(l.slots[0].level, 7, "{m}: 40 > 31 → Vorgabe");
        }
        // großes level_max (manche Panels haben sehr viele Stufen) bleibt gültig
        let l = WakeLook::parse(r#"{"level_max":120000,"early":{"level":40}}"#);
        assert_eq!(l.level_max, 120_000);
        assert_eq!(l.slots[0].level, 40);
        let l = WakeLook::parse(r#"{"level_max":255}"#);
        assert_eq!(l.slots[0].level, 58, "7/31 auf 255");
        assert_eq!(l.slots[1].level, 82, "10/31 auf 255");
    }

    fn w_start(v: &str) -> Option<crate::wake::Date> {
        Settings::from_map(&map(KEY_WAKE_START, v)).wake.start
    }

    #[test]
    fn wake_settings_defaults_and_roundtrip() {
        let d = Settings::from_map(&HashMap::new()).wake;
        assert_eq!(d, WakeSettings::default());
        assert!(!d.enabled, "Standard aus");
        assert_eq!((d.time, d.weekend_time), (420, 480));
        assert_eq!(
            (d.red_minutes, d.green_minutes, d.skip, d.start),
            (0, 60, None, None),
            "Standard: Rot ab Start"
        );
        let s = WakeSettings {
            enabled: true,
            time: 6 * 60 + 47,
            weekend_time: 9 * 60 + 5,
            red_minutes: 90,
            green_minutes: 15,
            skip: crate::wake::Date::parse("2026-12-24"),
            start: crate::wake::Date::parse("2026-12-23"),
        };
        let pairs: HashMap<String, String> = s
            .to_pairs()
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v))
            .collect();
        assert_eq!(pairs[KEY_WAKE_TIME], "06:47", "jede Minute, kein Raster");
        assert_eq!(pairs[KEY_WAKE_SKIP], "2026-12-24");
        assert_eq!(pairs[KEY_WAKE_START], "2026-12-23");
        assert_eq!(Settings::from_map(&pairs).wake, s);
        assert_eq!(
            w_start(""),
            None,
            "leer = kein Start (Zurücknehmen schreibt \"\")"
        );
        assert_eq!(w_start("2026-12-32"), None);
        for r in WAKE_RED_OPTIONS {
            assert_eq!(
                Settings::from_map(&map(KEY_WAKE_RED_MINUTES, &r.to_string()))
                    .wake
                    .red_minutes,
                r
            );
        }
    }

    #[test]
    fn wake_settings_fall_back_per_field() {
        let w = |k: &str, v: &str| Settings::from_map(&map(k, v)).wake;
        let d = WakeSettings::default();
        assert!(w(KEY_WAKE_ENABLED, "1").enabled);
        assert!(w(KEY_WAKE_ENABLED, " true ").enabled);
        assert!(!w(KEY_WAKE_ENABLED, "0").enabled);
        for bad in ["", "ja", "2", "TRUE"] {
            assert_eq!(w(KEY_WAKE_ENABLED, bad), d, "{bad:?}");
        }
        assert_eq!(w(KEY_WAKE_TIME, "6:05").time, 365);
        assert_eq!(w(KEY_WAKE_TIME, "00:00").time, 0);
        assert_eq!(w(KEY_WAKE_WEEKEND_TIME, "23:59").weekend_time, 1439);
        for bad in [
            "", "7", "24:00", "07:60", "07:5", "7.00", "-1:00", "07:00:00", "ab:cd",
        ] {
            assert_eq!(w(KEY_WAKE_TIME, bad).time, 420, "{bad:?}");
            assert_eq!(w(KEY_WAKE_WEEKEND_TIME, bad).weekend_time, 480, "{bad:?}");
        }
        for bad in ["45", "-30", "200", "x", ""] {
            assert_eq!(w(KEY_WAKE_RED_MINUTES, bad).red_minutes, 0, "{bad:?}");
        }
        assert_eq!(w(KEY_WAKE_GREEN_MINUTES, "120").green_minutes, 120);
        for bad in ["0", "45", "240", "x"] {
            assert_eq!(w(KEY_WAKE_GREEN_MINUTES, bad).green_minutes, 60, "{bad:?}");
        }
        assert_eq!(w(KEY_WAKE_SKIP, "").skip, None);
        assert_eq!(w(KEY_WAKE_SKIP, "morgen").skip, None);
        assert_eq!(w(KEY_WAKE_SKIP, "2026-02-30").skip, None);
        assert_eq!(
            w(KEY_WAKE_SKIP, "2026-12-07").skip.map(|d| d.to_string()),
            Some("2026-12-07".into())
        );
        assert_eq!(parse_hm(" 7:30 "), Some(450));
        assert_eq!(format_hm(450), "07:30");
    }

    #[test]
    fn wake_patch_touches_only_its_fields() {
        let mut s = WakeSettings {
            time: 400,
            ..WakeSettings::default()
        };
        let p = WakePatch {
            red_minutes: Some(30),
            skip: Some(crate::wake::Date::parse("2026-12-08")),
            ..WakePatch::default()
        };
        assert!(!p.is_empty() && WakePatch::default().is_empty());
        p.apply(&mut s);
        assert_eq!(s.time, 400, "nicht gesetzt: bleibt");
        assert_eq!(s.red_minutes, 30);
        assert_eq!(
            p.pairs(),
            vec![
                (KEY_WAKE_RED_MINUTES, "30".to_string()),
                (KEY_WAKE_SKIP, "2026-12-08".to_string())
            ]
        );
        let clear = WakePatch {
            skip: Some(None),
            ..WakePatch::default()
        };
        clear.apply(&mut s);
        assert_eq!(s.skip, None);
        assert_eq!(clear.pairs(), vec![(KEY_WAKE_SKIP, String::new())]);
        let start = WakePatch {
            start: Some(crate::wake::Date::parse("2026-12-09")),
            ..WakePatch::default()
        };
        start.apply(&mut s);
        assert_eq!(s.start, crate::wake::Date::parse("2026-12-09"));
        assert_eq!(start.pairs(), vec![(KEY_WAKE_START, "2026-12-09".into())]);
    }

    #[test]
    fn levels_rescale() {
        assert_eq!(rescale_level(2, 31, 31), 2);
        assert_eq!(rescale_level(1, 31, 255), 8);
        assert_eq!(rescale_level(31, 31, 255), 255);
        assert_eq!(rescale_level(1, 31, 7), 1, "mindestens 1");
        assert_eq!(rescale_level(40, 31, 31), 31, "höchstens max");
        assert_eq!(rescale_level(5, 0, 31), 5);
        assert_eq!(clamp_level(5, 0), 1, "ohne gültiges max");
    }
}
