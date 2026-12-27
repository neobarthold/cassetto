//! Aufstehlicht: Zeitlogik ohne Slint (Gerät und Eltern-App rechnen gleich).
//!
//! Ein **Morgen** ist ein Kalendertag `D` mit seiner Aufstehzeit `W` (wochentags
//! Mo–Fr bzw. Wochenende Sa/So, maßgeblich ist der Wochentag von `D`, nicht der
//! des Vorabends). Sein Fenster reicht von `W − Rot-Vorlauf` bis
//! `W + Grün-Dauer` (in Wandzeit relativ zu Mitternacht von `D`, kann also am
//! Vorabend beginnen bzw. nach Mitternacht enden):
//!
//! - vor `W`: **Rot** („Zu früh“), bei Vorlauf 0 gar nicht
//! - `W` bis `W + 5 min`: **Übergang** (0..1, weich zu „Aufstehen“), höchstens
//!   die halbe Grün-Dauer ([`fade_secs`])
//! - danach bis `W + Grün-Dauer`: **Grün** („Aufstehen“)
//!
//! „Heute aus“ (`wake_skip`) nennt das Datum eines Morgens: Dessen Fenster
//! entfällt ganz (auch das Rot am Vorabend), der nächste Morgen gilt wieder.
//!
//! „Jetzt starten“ (`wake_start`) nennt ebenso das Datum eines Morgens: Für
//! ihn gilt Rot ab dem Start (frühestens [`START_LEAD_MIN`] vor der
//! Aufstehzeit) statt erst ab dem Vorlauf. Vorlauf 0 („Ab Start“, Standard)
//! heißt: Rot nur nach dem Start, Grün kommt trotzdem zur Aufstehzeit.
//!
//! Uhrzeit: lokale Wandzeit über `localtime_r` (Zeitzone des Systems, am Gerät
//! Europe/Berlin; Sommer-/Winterzeit macht das System). Der Pi hat keine
//! Echtzeituhr: Licht gibt es nur, wenn die Zeit synchronisiert ist
//! ([`time_synced`]). Für Tests lässt sich die Uhr verstellen
//! (`CASSETTO_FAKE_CLOCK`, `CASSETTO_FAKE_CLOCK_SPEED`, nur mit Env aktiv).
//! Weltzeit braucht nur das Nachtlicht ([`to_unix`], siehe [`crate::lamp`]).

use std::fmt;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Instant;

use crate::settings::WakeSettings;

/// Dauer des Übergangs „Zu früh“ → „Aufstehen“ ab der Aufstehzeit
pub const FADE_SECS: u32 = 5 * 60;

/// Dauer des Übergangs: nie mehr als die halbe Grün-Dauer, sonst würde es bei
/// einer sehr kurzen nie ganz grün.
pub fn fade_secs(green_minutes: u32) -> u32 {
    FADE_SECS.min(green_minutes * 60 / 2)
}

/// „Jetzt starten“ frühestens so lange vor der Aufstehzeit (Minuten): Rot
/// ab 17:00 für 07:00. Mittags gestartet sperrte es sonst bis zum nächsten
/// Morgen.
pub const START_LEAD_MIN: u32 = 14 * 60;
const DAY: i64 = 86_400;

/// Kalenderdatum (proleptisch gregorianisch).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    pub y: i32,
    pub m: u32,
    pub d: u32,
}

impl Date {
    /// Gültiges Datum oder `None`.
    pub fn new(y: i32, m: u32, d: u32) -> Option<Self> {
        let date = Self { y, m, d };
        ((1..=12).contains(&m) && d >= 1 && Self::from_days(date.days()) == date).then_some(date)
    }

    /// `YYYY-MM-DD` (genau so; sonst `None`).
    pub fn parse(s: &str) -> Option<Self> {
        let s = s.trim();
        let b = s.as_bytes();
        if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
            return None;
        }
        let num = |r: std::ops::Range<usize>| {
            s.get(r)
                .filter(|p| p.bytes().all(|c| c.is_ascii_digit()))?
                .parse::<u32>()
                .ok()
        };
        Self::new(num(0..4)? as i32, num(5..7)?, num(8..10)?)
    }

    /// Tage seit 1970-01-01 (H. Hinnant, `days_from_civil`).
    fn days(self) -> i64 {
        let y = self.y as i64 - i64::from(self.m <= 2);
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let m = self.m as i64;
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + self.d as i64 - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }

    fn from_days(z: i64) -> Self {
        let z = z + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        let y = (yoe + era * 400 + i64::from(m <= 2)) as i32;
        Self { y, m, d }
    }

    pub fn add_days(self, n: i64) -> Self {
        Self::from_days(self.days() + n)
    }

    /// 0 = Montag … 6 = Sonntag
    pub fn weekday(self) -> u32 {
        // 1970-01-01 war ein Donnerstag (3)
        (self.days() + 3).rem_euclid(7) as u32
    }

    /// Samstag oder Sonntag
    pub fn is_weekend(self) -> bool {
        self.weekday() >= 5
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.y, self.m, self.d)
    }
}

/// Lokale Wandzeit: Datum und Sekunden seit Mitternacht (0..86399).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalTime {
    pub date: Date,
    pub secs: u32,
}

impl LocalTime {
    pub fn new(date: Date, secs: u32) -> Self {
        Self {
            date,
            secs: secs.min(DAY as u32 - 1),
        }
    }

    /// `YYYY-MM-DDTHH:MM[:SS]` (Test-Uhr, Tests)
    pub fn parse(s: &str) -> Option<Self> {
        let (d, t) = s.trim().split_once(['T', ' '])?;
        let date = Date::parse(d)?;
        let mut parts = t.split(':');
        let mut next = |max: u32| -> Option<u32> {
            let p = parts.next()?;
            (!p.is_empty() && p.len() <= 2 && p.bytes().all(|c| c.is_ascii_digit()))
                .then(|| p.parse::<u32>().ok())
                .flatten()
                .filter(|v| *v <= max)
        };
        let h = next(23)?;
        let m = next(59)?;
        let sec = match parts.next() {
            None => 0,
            Some(p) if p.len() == 2 && p.bytes().all(|c| c.is_ascii_digit()) => {
                p.parse::<u32>().ok().filter(|v| *v <= 59)?
            }
            Some(_) => return None,
        };
        Some(Self::new(date, h * 3600 + m * 60 + sec))
    }

    /// Minuten seit Mitternacht
    pub fn minute(&self) -> u32 {
        self.secs / 60
    }

    /// 0 = Montag … 6 = Sonntag
    pub fn weekday(&self) -> u32 {
        self.date.weekday()
    }

    /// `n` Sekunden später (Wandzeit, ohne Zeitumstellung).
    pub fn add_secs(self, n: i64) -> Self {
        let t = self.secs as i64 + n;
        Self {
            date: self.date.add_days(t.div_euclid(DAY)),
            secs: t.rem_euclid(DAY) as u32,
        }
    }
}

impl fmt::Display for LocalTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} {}:{:02}",
            self.date,
            hm(self.minute()),
            self.secs % 60
        )
    }
}

/// Minuten seit Mitternacht als `HH:MM` (über 24 h: wieder ab 00:00).
pub fn hm(min: u32) -> String {
    let min = min % 1440;
    format!("{:02}:{:02}", min / 60, min % 60)
}

/// Was das Aufstehlicht gerade zeigt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WakeState {
    Off,
    /// „Zu früh“
    Red,
    /// Übergang ab der Aufstehzeit, 0..1 (Anteil „Aufstehen“)
    Fade(f32),
    /// „Aufstehen“
    Green,
}

impl WakeState {
    pub fn is_on(self) -> bool {
        self != Self::Off
    }

    /// Sichtbarer Anteil „Aufstehen“ (Rot 0, Grün 1)
    pub fn mix(self) -> f32 {
        match self {
            Self::Off | Self::Red => 0.0,
            Self::Fade(f) => f.clamp(0.0, 1.0),
            Self::Green => 1.0,
        }
    }

    /// Name fürs Log
    pub fn name(self) -> &'static str {
        match self {
            Self::Off => "Aus",
            Self::Red => "Rot",
            Self::Fade(_) => "Übergang",
            Self::Green => "Grün",
        }
    }
}

/// Fenster eines Morgens in Sekunden relativ zu dessen Mitternacht:
/// Beginn Rot, Aufstehzeit, Ende Grün.
pub(crate) fn window(s: &WakeSettings, morning: Date) -> (i64, i64, i64) {
    let wake = if morning.is_weekend() {
        s.weekend_time
    } else {
        s.time
    }
    .min(1439) as i64
        * 60;
    let red = if s.start == Some(morning) {
        START_LEAD_MIN
    } else {
        s.red_minutes.min(crate::settings::WAKE_RED_MAX)
    } as i64
        * 60;
    let green = s.green_minutes.clamp(1, crate::settings::WAKE_GREEN_MAX) as i64 * 60;
    (wake - red, wake, wake + green)
}

/// Aufstehzeit eines Morgens (Minuten seit Mitternacht)
pub fn wake_minute(s: &WakeSettings, morning: Date) -> u32 {
    (window(s, morning).1 / 60) as u32
}

/// Zeit `now` relativ zur Mitternacht von `now.date + k` (Sekunden)
fn rel(now: &LocalTime, k: i64) -> i64 {
    now.secs as i64 - k * DAY
}

/// Der Morgen, dessen Fenster gerade läuft oder als nächstes kommt
/// (ohne „Heute aus“): Ziel von „Heute aus“ am Gerät und in der Eltern-App.
pub fn current_morning(now: &LocalTime, s: &WakeSettings) -> Date {
    (-1..=2)
        .map(|k| (k, now.date.add_days(k)))
        .find(|&(k, d)| rel(now, k) < window(s, d).2)
        .map_or(now.date.add_days(1), |(_, d)| d)
}

/// Morgen kurz für Texte: „Di 08.12.“
pub fn day_label(d: Date) -> String {
    const DAYS: [&str; 7] = ["Mo", "Di", "Mi", "Do", "Fr", "Sa", "So"];
    format!("{} {:02}.{:02}.", DAYS[d.weekday() as usize], d.d, d.m)
}

/// Knopf für „Heute aus“ (Gerät und Eltern-App): Kommt der Morgen erst nach
/// Mitternacht, „Morgen früh aus“; ausgesetzt „Wieder an“.
pub fn skip_button(now: &LocalTime, morning: Date, skipped: bool) -> &'static str {
    if skipped {
        "Wieder an"
    } else if morning > now.date {
        "Morgen früh aus"
    } else {
        "Heute aus"
    }
}

/// Knopf „Jetzt starten“ (Gerät und Eltern-App).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartState {
    /// Starten geht: Rot ab jetzt bis `wake_min` des Morgens `morning`
    Ready { morning: Date, wake_min: u32 },
    /// schon gestartet (und an, nicht ausgesetzt), Rot bis `wake_min`
    Started { morning: Date, wake_min: u32 },
    /// noch zu früh: geht ab `from` (Minuten seit Mitternacht)
    TooEarly { morning: Date, from: u32 },
    /// Aufstehzeit dieses Morgens ist durch
    Done { morning: Date },
}

impl StartState {
    /// Morgen, um den es geht (laufendes bzw. nächstes Fenster)
    pub fn morning(&self) -> Date {
        match *self {
            Self::Ready { morning, .. }
            | Self::Started { morning, .. }
            | Self::TooEarly { morning, .. }
            | Self::Done { morning } => morning,
        }
    }

    /// Knopf: Titel und Zeile darunter (Gerät und Eltern-App gleich)
    pub fn texts(&self) -> (&'static str, String) {
        match *self {
            Self::Ready { wake_min, .. } => (
                "Jetzt starten",
                format!("Rot bis {}, dann Grün", hm(wake_min)),
            ),
            Self::Started { wake_min, .. } => (
                "Start zurücknehmen",
                format!("Gestartet · Rot bis {}", hm(wake_min)),
            ),
            Self::TooEarly { from, .. } => ("Jetzt starten", format!("Geht ab {}", hm(from))),
            Self::Done { .. } => ("Jetzt starten", "Aufstehzeit schon vorbei".into()),
        }
    }
}

/// Lässt sich das Rot jetzt von Hand starten? Es gilt für den laufenden bzw.
/// nächsten Morgen ([`current_morning`]), ab [`START_LEAD_MIN`] vor dessen
/// Aufstehzeit bis zur Aufstehzeit. Unabhängig von `enabled` (Starten
/// schaltet an).
pub fn start_state(now: &LocalTime, s: &WakeSettings) -> StartState {
    let morning = current_morning(now, s);
    let k = morning.days() - now.date.days();
    let t = rel(now, k);
    let (_, wake, _) = window(s, morning);
    let wake_min = (wake / 60) as u32;
    let from = wake - START_LEAD_MIN as i64 * 60;
    if t >= wake {
        StartState::Done { morning }
    } else if s.start == Some(morning) && s.enabled && s.skip != Some(morning) {
        StartState::Started { morning, wake_min }
    } else if t < from {
        StartState::TooEarly {
            morning,
            from: (from.rem_euclid(DAY) / 60) as u32,
        }
    } else {
        StartState::Ready { morning, wake_min }
    }
}

/// Zustand und Bezug: welcher Morgen, Aufstehzeit, Ende Grün.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WakeNow {
    pub state: WakeState,
    /// Morgen, dessen Fenster gerade läuft (auch wenn ausgesetzt)
    pub morning: Option<Date>,
    /// Fenster läuft, aber dieser Morgen ist ausgesetzt („Heute aus“)
    pub skipped: bool,
    /// Aufstehzeit bzw. Ende Grün dieses Morgens (Minuten, Ende kann ≥ 1440 sein)
    pub wake_min: u32,
    pub green_end_min: u32,
}

/// Zustand des Aufstehlichts zur lokalen Zeit `now`.
pub fn wake_now(now: &LocalTime, s: &WakeSettings) -> WakeNow {
    let off = WakeNow {
        state: WakeState::Off,
        morning: None,
        skipped: false,
        wake_min: 0,
        green_end_min: 0,
    };
    if !s.enabled {
        return off;
    }
    for k in -1..=1 {
        let d = now.date.add_days(k);
        let t = rel(now, k);
        let (start, wake, end) = window(s, d);
        if !(start..end).contains(&t) {
            continue;
        }
        let skipped = s.skip == Some(d);
        let fade = fade_secs(((end - wake) / 60) as u32) as i64;
        let state = if skipped {
            WakeState::Off
        } else if t < wake {
            WakeState::Red
        } else if t - wake < fade {
            WakeState::Fade((t - wake) as f32 / fade as f32)
        } else {
            WakeState::Green
        };
        return WakeNow {
            state,
            morning: Some(d),
            skipped,
            wake_min: (wake / 60) as u32,
            green_end_min: (end / 60) as u32,
        };
    }
    off
}

/// Nur der Zustand (siehe [`wake_now`]).
pub fn wake_state(now: &LocalTime, s: &WakeSettings) -> WakeState {
    wake_now(now, s).state
}

/// Anzeige des Zustands (Gerät „Jetzt: …“, Eltern-App `wake_status`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WakeStatus {
    /// `wake_enabled` aus
    Disabled,
    /// Uhrzeit (noch) nicht synchronisiert: kein Licht
    Unsynced,
    /// „Heute aus“ gilt für den laufenden bzw. nächsten Morgen (`morning`)
    Skipped { morning: Date },
    /// Rot bis zur Aufstehzeit
    Red { until: u32 },
    /// Übergang oder Grün bis Ende Grün
    Green { until: u32 },
    /// außerhalb des Fensters: nächster Beginn (Rot, bei Vorlauf 0 Grün)
    Idle { next: u32, red: bool },
}

impl WakeStatus {
    /// `now`: lokale Zeit, `None` = nicht synchronisiert.
    pub fn of(now: Option<&LocalTime>, s: &WakeSettings) -> Self {
        if !s.enabled {
            return Self::Disabled;
        }
        let Some(now) = now else {
            return Self::Unsynced;
        };
        let morning = current_morning(now, s);
        if s.skip == Some(morning) {
            return Self::Skipped { morning };
        }
        let w = wake_now(now, s);
        match w.state {
            WakeState::Red => Self::Red { until: w.wake_min },
            WakeState::Fade(_) | WakeState::Green => Self::Green {
                until: w.green_end_min,
            },
            WakeState::Off => {
                let (start, _, _) = window(s, morning);
                Self::Idle {
                    next: start.rem_euclid(DAY) as u32 / 60,
                    red: s.red_minutes > 0 || s.start == Some(morning),
                }
            }
        }
    }

    /// Text, z. B. „Rot bis 07:00“, „Grün bis 08:00“, „Aus“
    pub fn text(&self) -> String {
        match self {
            Self::Disabled => "Aus".into(),
            Self::Unsynced => "Uhrzeit nicht synchronisiert".into(),
            Self::Skipped { morning } => {
                format!("Aus für {} – danach wieder an", day_label(*morning))
            }
            Self::Red { until } => format!("Rot bis {}", hm(*until)),
            Self::Green { until } => format!("Grün bis {}", hm(*until)),
            Self::Idle { next, red: true } => format!("An · Rot ab {}", hm(*next)),
            Self::Idle { next, red: false } => format!("An · Grün ab {}", hm(*next)),
        }
    }
}

// ---------- Uhr ----------

/// Lokale Wandzeit zur Unix-Zeit `unix` (Zeitzone des Systems).
pub fn local_at(unix: i64) -> Option<LocalTime> {
    // POSIX, steht nicht im libc-Crate
    unsafe extern "C" {
        fn tzset();
    }
    static TZ: OnceLock<()> = OnceLock::new();
    TZ.get_or_init(|| {
        // SAFETY: liest nur die Zeitzone (TZ, /etc/localtime) einmal ein
        unsafe { tzset() }
    });
    let t = unix as libc::time_t;
    // SAFETY: localtime_r schreibt nur in das übergebene `tm` (thread-sicher)
    let tm = unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&t, &mut tm).is_null() {
            return None;
        }
        tm
    };
    let date = Date::new(tm.tm_year + 1900, (tm.tm_mon + 1) as u32, tm.tm_mday as u32)?;
    // Schaltsekunde (60) auf 59
    let secs = tm.tm_hour as u32 * 3600 + tm.tm_min as u32 * 60 + (tm.tm_sec as u32).min(59);
    Some(LocalTime::new(date, secs))
}

/// Zeitzone: lokale Wandzeit zu einer Unix-Zeit ([`local_at`], Tests: eine feste)
pub type Zone<'a> = &'a dyn Fn(i64) -> Option<LocalTime>;

/// Welche von zwei gleichen Uhrzeiten, wenn im Herbst eine Stunde doppelt kommt
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Twice {
    First,
    Second,
}

/// Unix-Zeit einer lokalen Wandzeit. Fehlt sie im Frühjahr, zählt der erste
/// Moment danach.
pub fn to_unix(zone: Zone, t: LocalTime, twice: Twice) -> Option<i64> {
    // Wandzeit gezählt, als gäbe es keine Zeitzone; der Abstand zur Weltzeit
    // davor und danach ist nur an den beiden Umstellungen verschieden
    let wall = |t: LocalTime| t.date.days() * DAY + t.secs as i64;
    let offset = |u: i64| zone(u).map(|l| wall(l) - u);
    let want = wall(t);
    let (before, after) = (offset(want - DAY)?, offset(want + DAY)?);
    let (a, b) = (want - before, want - after);
    let hits = |u: i64| offset(u) == Some(want - u);
    Some(match (hits(a), hits(b)) {
        (true, true) if twice == Twice::First => a.min(b),
        (true, true) => a.max(b),
        (true, false) => a,
        (false, true) => b,
        (false, false) => {
            // gibt es nicht: Moment der Umstellung suchen
            let (mut lo, mut hi) = (a.min(b), a.max(b));
            while hi - lo > 1 {
                let mid = lo + (hi - lo) / 2;
                if offset(mid)? == before {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            hi
        }
    })
}

/// Test-Uhr: Startzeit (Unix), Beginn (monoton), Faktor.
type TestClock = (f64, Instant, f64);

/// Test-Uhr in Weltzeit: So kommt auch im Zeitraffer die Zeitumstellung.
fn test_start(at: LocalTime) -> f64 {
    to_unix(&local_at, at, Twice::First).unwrap_or_default() as f64
}

/// Test-Uhr: `CASSETTO_FAKE_CLOCK="2026-12-05T04:29:30"` (lokale Startzeit),
/// `CASSETTO_FAKE_CLOCK_SPEED=<faktor>` (Standard 1); Test-Abläufe stellen sie
/// mit [`set_test_clock`]. Ohne beides: Systemuhr.
fn test_clock() -> &'static std::sync::Mutex<Option<TestClock>> {
    static CLOCK: OnceLock<std::sync::Mutex<Option<TestClock>>> = OnceLock::new();
    CLOCK.get_or_init(|| {
        let from_env = (|| {
            let v = std::env::var("CASSETTO_FAKE_CLOCK").ok()?;
            let Some(start) = LocalTime::parse(&v) else {
                log::warn!("CASSETTO_FAKE_CLOCK={v:?} unlesbar (YYYY-MM-DDTHH:MM:SS), echte Uhr");
                return None;
            };
            let speed = std::env::var("CASSETTO_FAKE_CLOCK_SPEED")
                .ok()
                .and_then(|v| v.parse::<f64>().ok())
                .filter(|v| v.is_finite() && *v > 0.0)
                .unwrap_or(1.0);
            log::warn!("Test-Uhr aktiv: Start {start}, Faktor {speed}");
            Some((test_start(start), Instant::now(), speed))
        })();
        std::sync::Mutex::new(from_env)
    })
}

/// Uhr verstellen (nur Test-Abläufe, z. B. `CASSETTO_DEMO=wakelight`): ab jetzt
/// gilt `at`, weiter mit Faktor `speed`.
pub fn set_test_clock(at: LocalTime, speed: f64) {
    log::warn!("Test-Uhr gestellt: {at} (Faktor {speed})");
    *test_clock().lock().unwrap_or_else(|e| e.into_inner()) =
        Some((test_start(at), Instant::now(), speed));
}

/// Jetzt in Weltzeit (oder Test-Uhr), Unix-Sekunden mit Bruchteilen.
pub fn now_unix() -> Option<f64> {
    if let Some((start, t0, speed)) = *test_clock().lock().unwrap_or_else(|e| e.into_inner()) {
        return Some(start + t0.elapsed().as_secs_f64() * speed);
    }
    let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    d.ok().map(|d| d.as_secs_f64())
}

/// Jetzt in lokaler Wandzeit (oder Test-Uhr).
pub fn now_local() -> Option<LocalTime> {
    local_at(now_unix()? as i64)
}

/// Datei, deren Dasein „Zeit synchronisiert“ heißt: `CASSETTO_TIMESYNC_FILE`,
/// sonst unter Linux die von systemd-timesyncd. `None`: ohne Prüfung
/// sicher (Mac).
pub fn timesync_file() -> Option<PathBuf> {
    match std::env::var_os("CASSETTO_TIMESYNC_FILE") {
        Some(f) => Some(f.into()),
        None if cfg!(target_os = "linux") => Some("/run/systemd/timesync/synchronized".into()),
        None => None,
    }
}

/// Ist die Uhrzeit sicher (synchronisiert)?
pub fn time_synced() -> bool {
    timesync_file().is_none_or(|f| f.exists())
}

/// Jetzt, aber nur mit sicherer Uhrzeit.
pub fn now_if_synced() -> Option<LocalTime> {
    if time_synced() { now_local() } else { None }
}

/// Zeitzonen für Tests, unabhängig vom Rechner
#[cfg(test)]
pub(crate) mod zones {
    use super::*;

    /// Letzter Sonntag eines Monats mit 31 Tagen, 01:00 Weltzeit
    fn change(y: i32, m: u32) -> i64 {
        let last = Date::new(y, m, 31).unwrap();
        last.add_days(-((last.weekday() as i64 + 1) % 7)).days() * DAY + 3600
    }

    /// Europe/Berlin nach der heutigen Regel
    pub fn berlin(unix: i64) -> Option<LocalTime> {
        let y = Date::from_days(unix.div_euclid(DAY)).y;
        let summer = (change(y, 3)..change(y, 10)).contains(&unix);
        let local = unix + if summer { 7200 } else { 3600 };
        Some(LocalTime::new(
            Date::from_days(local.div_euclid(DAY)),
            local.rem_euclid(DAY) as u32,
        ))
    }

    pub fn at(s: &str, twice: Twice) -> i64 {
        to_unix(&berlin, LocalTime::parse(s).unwrap(), twice).unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> LocalTime {
        LocalTime::parse(s).unwrap_or_else(|| panic!("{s}"))
    }

    /// an, mit festem Vorlauf 2,5 h (Standard ist „Ab Start“, siehe
    /// [`start_by_hand`])
    fn on() -> WakeSettings {
        WakeSettings {
            enabled: true,
            red_minutes: 150,
            ..WakeSettings::default()
        }
    }

    fn state(s: &WakeSettings, t: &str) -> WakeState {
        wake_state(&at(t), s)
    }

    // 2026-12-04 ist ein Freitag, 12-05 Samstag, 12-06 Sonntag, 12-07 Montag
    const FR: &str = "2026-12-04";

    #[test]
    fn dates_and_weekdays() {
        let d = Date::parse(FR).unwrap();
        assert_eq!(d.weekday(), 4);
        assert!(!d.is_weekend());
        assert!(d.add_days(1).is_weekend() && d.add_days(2).is_weekend());
        assert_eq!(d.add_days(3).weekday(), 0);
        assert_eq!(Date::parse("1970-01-01").unwrap().weekday(), 3);
        assert_eq!(d.add_days(28).to_string(), "2027-01-01");
        assert_eq!(
            Date::parse("2028-02-28").unwrap().add_days(1).to_string(),
            "2028-02-29"
        );
        assert_eq!(
            Date::parse("2028-03-01").unwrap().add_days(-1).to_string(),
            "2028-02-29"
        );
        for bad in [
            "",
            "2026-13-01",
            "2026-02-30",
            "2027-02-29",
            "26-12-04",
            "2026-1-04",
            "2026-12-04x",
            "2026/12/04",
            "+026-12-04",
        ] {
            assert_eq!(Date::parse(bad), None, "{bad:?}");
        }
        assert_eq!(
            Date::parse(" 2026-12-04 "),
            Some(d),
            "Leerraum außen zählt nicht"
        );
    }

    #[test]
    fn local_time_parse_and_add() {
        let t = at("2026-12-04T23:59:30");
        assert_eq!(t.minute(), 23 * 60 + 59);
        let u = t.add_secs(45);
        assert_eq!(u.to_string(), "2026-12-05 00:00:15");
        assert_eq!(u.add_secs(-45), t);
        assert_eq!(at("2026-12-04T07:00").secs, 7 * 3600);
        assert_eq!(at("2026-12-04 7:05").secs, 7 * 3600 + 300);
        for bad in [
            "2026-12-04",
            "2026-12-04T24:00",
            "2026-12-04T07:60",
            "2026-12-04T07:00:61",
            "2026-12-04T07",
            "2026-12-04T07:00:5",
            "2026-12-04Tab:cd",
        ] {
            assert_eq!(LocalTime::parse(bad), None, "{bad:?}");
        }
        assert_eq!(hm(0), "00:00");
        assert_eq!(hm(1439), "23:59");
        assert_eq!(hm(1440 + 75), "01:15", "nach Mitternacht");
    }

    #[test]
    fn red_fade_green_on_a_weekday() {
        let s = on(); // 07:00, Rot 150 min, Grün 60 min
        let t = |hms: &str| state(&s, &format!("2026-12-07T{hms}")); // Montag
        assert_eq!(t("04:29:59"), WakeState::Off, "vor Rot-Beginn");
        assert_eq!(t("04:30:00"), WakeState::Red, "Rot beginnt 2,5 h vorher");
        assert_eq!(
            t("06:59:59"),
            WakeState::Red,
            "vor der Aufstehzeit kein Grün"
        );
        assert_eq!(t("07:00:00"), WakeState::Fade(0.0), "genau Aufstehzeit");
        assert_eq!(t("07:02:30"), WakeState::Fade(0.5));
        match t("07:04:59") {
            WakeState::Fade(f) => assert!(f > 0.99 && f < 1.0, "{f}"),
            other => panic!("{other:?}"),
        }
        assert_eq!(t("07:05:00"), WakeState::Green, "Übergang 5 min");
        assert_eq!(t("07:59:59"), WakeState::Green);
        assert_eq!(t("08:00:00"), WakeState::Off, "Grün-Ende");
        assert_eq!(t("12:00:00"), WakeState::Off);
        assert_eq!(t("23:59:59"), WakeState::Off);
        let mut prev = -1.0;
        for sec in 0..FADE_SECS {
            let m = wake_state(&at("2026-12-07T07:00:00").add_secs(sec as i64), &s).mix();
            assert!(m >= prev && (0.0..1.0).contains(&m), "{sec}: {m}");
            prev = m;
        }
        assert_eq!(WakeState::Red.mix(), 0.0);
        assert_eq!(WakeState::Green.mix(), 1.0);
    }

    #[test]
    fn red_across_midnight() {
        let s = WakeSettings {
            time: 60, // 01:00
            red_minutes: 180,
            ..on()
        };
        // Di-Morgen 01:00, Rot ab Mo 22:00
        assert_eq!(state(&s, "2026-12-07T21:59:59"), WakeState::Off);
        assert_eq!(state(&s, "2026-12-07T22:00:00"), WakeState::Red);
        assert_eq!(state(&s, "2026-12-07T23:59:59"), WakeState::Red);
        assert_eq!(state(&s, "2026-12-08T00:00:00"), WakeState::Red);
        assert_eq!(state(&s, "2026-12-08T01:00:00"), WakeState::Fade(0.0));
        assert_eq!(state(&s, "2026-12-08T01:30:00"), WakeState::Green);
        assert_eq!(state(&s, "2026-12-08T02:00:00"), WakeState::Off);
        let w = wake_now(&at("2026-12-07T23:00"), &s);
        assert_eq!(w.morning, Date::parse("2026-12-08"));
        assert_eq!(w.wake_min, 60);
        assert_eq!(
            WakeStatus::of(Some(&at("2026-12-07T23:00")), &s).text(),
            "Rot bis 01:00"
        );
        // Grün über Mitternacht (Aufstehzeit 23:30, Grün 2 h)
        let s = WakeSettings {
            time: 23 * 60 + 30,
            green_minutes: 120,
            ..on()
        };
        assert_eq!(state(&s, "2026-12-08T01:29:59"), WakeState::Green);
        assert_eq!(state(&s, "2026-12-08T01:30:00"), WakeState::Off);
        assert_eq!(
            WakeStatus::of(Some(&at("2026-12-08T00:10")), &s).text(),
            "Grün bis 01:30"
        );
    }

    #[test]
    fn the_morning_decides_weekday_or_weekend() {
        let s = WakeSettings {
            time: 7 * 60,
            weekend_time: 9 * 60,
            red_minutes: 180,
            ..on()
        };
        // Fr-Abend/Sa-Morgen: Wochenendzeit 09:00, Rot ab 06:00
        assert_eq!(
            state(&s, &format!("{FR}T06:30")),
            WakeState::Red,
            "Fr-Morgen"
        );
        assert_eq!(state(&s, &format!("{FR}T07:10")), WakeState::Green);
        assert_eq!(state(&s, "2026-12-05T05:59"), WakeState::Off, "Sa");
        assert_eq!(state(&s, "2026-12-05T06:00"), WakeState::Red);
        assert_eq!(state(&s, "2026-12-05T08:59"), WakeState::Red);
        assert_eq!(state(&s, "2026-12-05T09:06"), WakeState::Green);
        // So-Morgen ebenso, So-Abend → Mo-Morgen wieder wochentags
        assert_eq!(state(&s, "2026-12-06T08:00"), WakeState::Red);
        assert_eq!(state(&s, "2026-12-06T22:00"), WakeState::Off, "So-Abend");
        assert_eq!(state(&s, "2026-12-07T04:00"), WakeState::Red, "Mo-Morgen");
        assert_eq!(state(&s, "2026-12-07T07:06"), WakeState::Green);
        // Vorlauf reicht über Mitternacht: Fr-Abend gehört schon zum Sa-Morgen
        let s = WakeSettings {
            time: 60,
            weekend_time: 2 * 60,
            red_minutes: 180,
            ..on()
        };
        assert_eq!(state(&s, &format!("{FR}T22:30")), WakeState::Off);
        assert_eq!(
            state(&s, &format!("{FR}T23:00")),
            WakeState::Red,
            "Sa 02:00 − 3 h"
        );
        assert_eq!(
            state(&s, "2026-12-06T22:00"),
            WakeState::Red,
            "Mo 01:00 − 3 h"
        );
        assert_eq!(state(&s, "2026-12-06T21:59"), WakeState::Off);
    }

    #[test]
    fn no_lead_time_means_no_red() {
        let s = WakeSettings {
            red_minutes: 0,
            ..on()
        };
        assert_eq!(state(&s, "2026-12-07T06:59:59"), WakeState::Off);
        assert_eq!(state(&s, "2026-12-07T07:00:00"), WakeState::Fade(0.0));
        assert_eq!(state(&s, "2026-12-07T07:30:00"), WakeState::Green);
        assert_eq!(
            WakeStatus::of(Some(&at("2026-12-07T05:00")), &s).text(),
            "An · Grün ab 07:00"
        );
    }

    #[test]
    fn skip_covers_the_evening_before_and_the_morning_only() {
        // Di-Morgen 01:00 mit Rot ab Mo 22:00, Di ausgesetzt
        let s = WakeSettings {
            time: 60,
            red_minutes: 180,
            skip: Date::parse("2026-12-08"),
            ..on()
        };
        assert_eq!(
            state(&s, "2026-12-07T23:00"),
            WakeState::Off,
            "Rot am Vorabend"
        );
        assert_eq!(state(&s, "2026-12-08T00:30"), WakeState::Off);
        assert_eq!(state(&s, "2026-12-08T01:30"), WakeState::Off, "Grün");
        let w = wake_now(&at("2026-12-07T23:00"), &s);
        assert!(w.skipped);
        assert_eq!(w.morning, Date::parse("2026-12-08"));
        // nächster Tag gilt wieder
        assert_eq!(state(&s, "2026-12-08T23:00"), WakeState::Red);
        assert_eq!(state(&s, "2026-12-09T01:10"), WakeState::Green);
        // Montag (Tag davor) bleibt unberührt
        assert_eq!(state(&s, "2026-12-07T00:30"), WakeState::Red);
        // Status
        assert_eq!(
            WakeStatus::of(Some(&at("2026-12-07T12:00")), &s),
            WakeStatus::Skipped {
                morning: Date::parse("2026-12-08").unwrap()
            },
            "mittags Mo: nächster Morgen ist Di"
        );
        assert_eq!(
            WakeStatus::of(Some(&at("2026-12-08T12:00")), &s),
            WakeStatus::Idle {
                next: 22 * 60,
                red: true
            },
            "Di mittags: nächster Morgen Mi"
        );
    }

    #[test]
    fn current_morning_is_running_or_next() {
        let s = on(); // Mo–Fr 07:00, Sa/So 08:00, Rot ab −2,5 h, Grün bis +1 h
        let m = |t: &str| current_morning(&at(t), &s).to_string();
        assert_eq!(m("2026-12-07T03:00"), "2026-12-07", "vor dem Fenster");
        assert_eq!(m("2026-12-07T05:00"), "2026-12-07", "im Rot");
        assert_eq!(m("2026-12-07T07:30"), "2026-12-07", "im Grün");
        assert_eq!(m("2026-12-07T08:00"), "2026-12-08", "nach dem Grün");
        assert_eq!(m("2026-12-04T20:00"), "2026-12-05", "Fr-Abend → Sa-Morgen");
        // Grün über Mitternacht: kurz danach gilt noch der Vortag
        let s = WakeSettings {
            time: 23 * 60 + 30,
            green_minutes: 120,
            ..on()
        };
        assert_eq!(
            current_morning(&at("2026-12-08T00:30"), &s).to_string(),
            "2026-12-07"
        );
    }

    #[test]
    fn disabled_or_nonsense_values() {
        let s = WakeSettings::default();
        assert!(!s.enabled, "Standard aus");
        assert_eq!(state(&s, "2026-12-07T05:00"), WakeState::Off);
        assert_eq!(
            WakeStatus::of(Some(&at("2026-12-07T05:00")), &s).text(),
            "Aus"
        );
        assert_eq!(WakeStatus::of(None, &s).text(), "Aus", "aus gewinnt");
        assert_eq!(
            WakeStatus::of(None, &on()).text(),
            "Uhrzeit nicht synchronisiert"
        );
        // direkt gesetzte Unsinnswerte: geklemmt, kein Absturz
        let s = WakeSettings {
            time: 5000,
            weekend_time: 99_999,
            red_minutes: 10_000,
            green_minutes: 0,
            ..on()
        };
        for h in 0..24 {
            let _ = state(&s, &format!("2026-12-07T{h:02}:00"));
        }
        assert_eq!(wake_minute(&s, Date::parse("2026-12-07").unwrap()), 1439);
        assert_eq!(
            state(&s, "2026-12-07T20:58"),
            WakeState::Off,
            "Rot höchstens 3 h"
        );
        assert_eq!(state(&s, "2026-12-07T20:59"), WakeState::Red);
        // Übergang höchstens die halbe Grün-Dauer
        assert_eq!(state(&s, "2026-12-07T23:59:15"), WakeState::Fade(0.5));
        assert_eq!(state(&s, "2026-12-07T23:59:30"), WakeState::Green);
        assert_eq!(
            state(&s, "2026-12-08T00:00:30"),
            WakeState::Off,
            "Grün mind. 1 min"
        );
    }

    #[test]
    fn status_texts() {
        let s = on();
        let st = |t: &str| WakeStatus::of(Some(&at(t)), &s).text();
        assert_eq!(st("2026-12-07T05:00"), "Rot bis 07:00");
        assert_eq!(st("2026-12-07T07:01"), "Grün bis 08:00");
        assert_eq!(st("2026-12-07T07:30"), "Grün bis 08:00");
        assert_eq!(st("2026-12-07T09:00"), "An · Rot ab 04:30");
        assert_eq!(st("2026-12-04T21:00"), "An · Rot ab 05:30", "Sa 08:00");
        let skipped = WakeSettings {
            skip: Date::parse("2026-12-07"),
            ..on()
        };
        assert_eq!(
            WakeStatus::of(Some(&at("2026-12-07T05:00")), &skipped).text(),
            "Aus für Mo 07.12. – danach wieder an"
        );
    }

    #[test]
    fn skip_texts_name_the_morning() {
        let d = |s: &str| Date::parse(s).unwrap();
        assert_eq!(day_label(d("2026-12-08")), "Di 08.12.");
        assert_eq!(day_label(d("2027-01-03")), "So 03.01.");
        let s = on();
        // 05:00: Morgen läuft (heute); 21:00: der nächste kommt erst morgen
        let early = at("2026-12-07T05:00");
        let m = current_morning(&early, &s);
        assert_eq!(skip_button(&early, m, false), "Heute aus");
        let late = at("2026-12-07T21:00");
        let m = current_morning(&late, &s);
        assert_eq!(m, d("2026-12-08"));
        assert_eq!(skip_button(&late, m, false), "Morgen früh aus");
        assert_eq!(skip_button(&late, m, true), "Wieder an");
    }

    #[test]
    fn start_by_hand() {
        // Standard: an, „Ab Start“ (Vorlauf 0), Mo–Fr 07:00, Grün 60 min
        let s = WakeSettings {
            enabled: true,
            ..WakeSettings::default()
        };
        assert_eq!(s.red_minutes, 0);
        // ohne Start kein Rot, Grün trotzdem zur Aufstehzeit
        assert_eq!(state(&s, "2026-12-07T20:00"), WakeState::Off);
        assert_eq!(state(&s, "2026-12-08T06:59"), WakeState::Off);
        assert_eq!(state(&s, "2026-12-08T07:00"), WakeState::Fade(0.0));
        assert_eq!(
            WakeStatus::of(Some(&at("2026-12-07T20:00")), &s).text(),
            "An · Grün ab 07:00"
        );
        // Start Mo 20:00 für Di
        let st = start_state(&at("2026-12-07T20:00"), &s);
        let di = Date::parse("2026-12-08").unwrap();
        assert_eq!(
            st,
            StartState::Ready {
                morning: di,
                wake_min: 420
            }
        );
        assert_eq!(
            st.texts(),
            ("Jetzt starten", "Rot bis 07:00, dann Grün".into())
        );
        let started = WakeSettings {
            start: Some(di),
            ..s
        };
        assert_eq!(state(&started, "2026-12-07T20:00"), WakeState::Red);
        assert_eq!(state(&started, "2026-12-07T23:59"), WakeState::Red);
        assert_eq!(state(&started, "2026-12-08T06:59:59"), WakeState::Red);
        assert_eq!(state(&started, "2026-12-08T07:00"), WakeState::Fade(0.0));
        assert_eq!(state(&started, "2026-12-08T07:05"), WakeState::Green);
        assert_eq!(state(&started, "2026-12-08T08:00"), WakeState::Off);
        assert_eq!(
            WakeStatus::of(Some(&at("2026-12-07T20:00")), &started).text(),
            "Rot bis 07:00"
        );
        assert_eq!(
            start_state(&at("2026-12-07T20:00"), &started),
            StartState::Started {
                morning: di,
                wake_min: 420
            }
        );
        assert_eq!(
            start_state(&at("2026-12-07T20:00"), &started).texts().0,
            "Start zurücknehmen"
        );
        assert_eq!(
            start_state(&at("2026-12-08T07:30"), &started),
            StartState::Done { morning: di }
        );
        // gilt nur für diesen Morgen: Mi wieder ohne Rot
        assert_eq!(state(&started, "2026-12-08T22:00"), WakeState::Off);
        assert_eq!(state(&started, "2026-12-09T06:00"), WakeState::Off);
        // „Heute aus“ gewinnt
        let skipped = WakeSettings {
            skip: Some(di),
            ..started
        };
        assert_eq!(state(&skipped, "2026-12-07T22:00"), WakeState::Off);
        // aus: kein Licht, Start schaltet erst an
        let off = WakeSettings {
            enabled: false,
            ..started
        };
        assert_eq!(state(&off, "2026-12-07T22:00"), WakeState::Off);
        // aus bzw. ausgesetzt: Knopf heißt wieder „Jetzt starten“
        assert!(matches!(
            start_state(&at("2026-12-07T22:00"), &off),
            StartState::Ready { .. }
        ));
        assert!(matches!(
            start_state(&at("2026-12-07T22:00"), &skipped),
            StartState::Ready { .. }
        ));
    }

    #[test]
    fn start_for_a_saturday_and_status_before_the_window() {
        let fr = "2026-12-04";
        let sa = Date::parse("2026-12-05").unwrap();
        let s = WakeSettings {
            enabled: true,
            ..WakeSettings::default()
        };
        // Fr 20:00: Sa-Morgen 08:00 (Wochenendzeit)
        assert_eq!(
            start_state(&at(&format!("{fr}T20:00")), &s),
            StartState::Ready {
                morning: sa,
                wake_min: 480
            }
        );
        let started = WakeSettings {
            start: Some(sa),
            ..s
        };
        assert_eq!(state(&started, &format!("{fr}T20:00")), WakeState::Red);
        assert_eq!(state(&started, "2026-12-05T07:59"), WakeState::Red);
        assert_eq!(state(&started, "2026-12-05T08:06"), WakeState::Green);
        // gestartet, dann Aufstehzeit verschoben: Fenster beginnt später,
        // Zustand nennt dann Rot (nicht Grün) als Nächstes
        let later = WakeSettings {
            weekend_time: 11 * 60,
            ..started
        };
        assert_eq!(
            WakeStatus::of(Some(&at(&format!("{fr}T20:00"))), &later).text(),
            "An · Rot ab 21:00"
        );
    }

    #[test]
    fn start_window_and_times() {
        let s = WakeSettings {
            enabled: true,
            ..WakeSettings::default()
        };
        let st = |t: &str| start_state(&at(t), &s);
        let di = Date::parse("2026-12-08").unwrap();
        // Mo nach Grün-Ende: nächster Morgen Di, frühestens 14 h vorher
        assert_eq!(
            st("2026-12-07T08:00"),
            StartState::TooEarly {
                morning: di,
                from: 17 * 60
            }
        );
        assert_eq!(st("2026-12-07T16:59").texts().1, "Geht ab 17:00");
        assert!(matches!(st("2026-12-07T17:00"), StartState::Ready { .. }));
        assert!(matches!(st("2026-12-08T06:59"), StartState::Ready { .. }));
        // ab der Aufstehzeit: zu spät für diesen Morgen
        assert_eq!(st("2026-12-08T07:00"), StartState::Done { morning: di });
        assert_eq!(st("2026-12-08T07:59").texts().1, "Aufstehzeit schon vorbei");
        // Wochenende: Sa 08:00 → ab Fr 18:00
        assert_eq!(
            st("2026-12-04T17:00"),
            StartState::TooEarly {
                morning: Date::parse("2026-12-05").unwrap(),
                from: 18 * 60
            }
        );
        // Aufstehzeit kurz nach Mitternacht: Start am Vortag mittags
        let s = WakeSettings { time: 60, ..s };
        assert_eq!(
            start_state(&at("2026-12-07T10:00"), &s),
            StartState::TooEarly {
                morning: di,
                from: 11 * 60
            }
        );
        let started = WakeSettings {
            start: Some(di),
            ..s
        };
        assert_eq!(state(&started, "2026-12-07T11:00"), WakeState::Red);
        assert_eq!(state(&started, "2026-12-08T00:59"), WakeState::Red);
        assert_eq!(state(&started, "2026-12-08T01:10"), WakeState::Green);
        // fester Vorlauf und Start: Start reicht weiter zurück
        let s = WakeSettings {
            red_minutes: 60,
            start: Some(di),
            ..on()
        };
        assert_eq!(state(&s, "2026-12-07T21:00"), WakeState::Red);
        assert_eq!(state(&s, "2026-12-08T05:30"), WakeState::Red);
        // Grün des Vormorgens bleibt, Start-Fenster beginnt erst 14 h vorher
        let s = WakeSettings {
            time: 9 * 60,
            green_minutes: 120,
            start: Some(di),
            ..on()
        };
        assert_eq!(
            state(&s, "2026-12-07T10:30"),
            WakeState::Green,
            "Mo bis 11:00"
        );
        assert_eq!(state(&s, "2026-12-07T18:59"), WakeState::Off);
        assert_eq!(
            state(&s, "2026-12-07T19:00"),
            WakeState::Red,
            "Di 09:00 − 14 h"
        );
    }

    #[test]
    fn system_clock_gives_a_plausible_local_time() {
        let t = local_at(0).unwrap();
        assert!(t.date.y == 1970 || t.date.y == 1969, "{t}");
        let now = now_local().unwrap();
        assert!(now.date.y >= 2024, "{now}");
    }

    #[test]
    fn a_very_short_green_still_gets_green() {
        assert_eq!((fade_secs(1), fade_secs(9)), (30, 270));
        assert_eq!((fade_secs(10), fade_secs(120)), (300, 300));
        let s = WakeSettings {
            green_minutes: 2,
            ..on()
        };
        assert_eq!(state(&s, "2026-12-07T07:00:30"), WakeState::Fade(0.5));
        assert_eq!(state(&s, "2026-12-07T07:01:00"), WakeState::Green);
        assert_eq!(state(&s, "2026-12-07T07:02:00"), WakeState::Off);
    }

    #[test]
    fn wall_time_to_world_time_across_both_changes() {
        use super::zones::{at, berlin};
        let show = |u: i64| berlin(u).unwrap().to_string();
        // Winter +1, Sommer +2
        let w = at("2026-12-27T07:00", Twice::First);
        assert_eq!(w % DAY, 6 * 3600);
        assert_eq!(at("2026-07-01T07:00", Twice::Second) % DAY, 5 * 3600);
        // 28.03.2027: 02:00 springt auf 03:00, alles dazwischen gilt ab 03:00
        for t in ["02:00", "02:30", "02:59:59", "03:00"] {
            let u = at(&format!("2027-03-28T{t}"), Twice::First);
            assert_eq!(show(u), "2027-03-28 03:00:00", "{t}");
            assert_eq!(show(u - 1), "2027-03-28 01:59:59");
        }
        // 31.10.2027: 02:00 bis 03:00 gibt es zweimal
        let (a, b) = (
            at("2027-10-31T02:30", Twice::First),
            at("2027-10-31T02:30", Twice::Second),
        );
        assert_eq!((b - a, show(a)), (3600, show(b)));
        for t in ["01:59:59", "03:00"] {
            let t = format!("2027-10-31T{t}");
            assert_eq!(at(&t, Twice::First), at(&t, Twice::Second), "{t}");
        }
        // hin und zurück an jeder halben Stunde des Jahres
        let start = at("2027-01-01T00:00", Twice::First);
        for i in 0..366 * 48 {
            let u = start + i * 1800;
            let l = berlin(u).unwrap();
            let back = [Twice::First, Twice::Second].map(|w| to_unix(&berlin, l, w).unwrap());
            assert!(back.contains(&u), "{l}");
        }
        // Zeitzone des Rechners
        let l = local_at(1_800_000_000).unwrap();
        assert_eq!(to_unix(&local_at, l, Twice::First), Some(1_800_000_000));
    }
}
