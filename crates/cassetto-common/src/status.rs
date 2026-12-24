//! Dateien des Updaters in `/var/lib/cassetto`:
//!
//! - `update-status.json`: Ergebnis des letzten Laufs, für die Eltern-App.
//! - `update-state.json`: laufender Probestart und Versionen, die nicht wieder
//!   automatisch installiert werden.

use std::path::Path;

use serde::{Deserialize, Serialize};

/// Ergebnis eines Updater-Laufs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum UpdateResult {
    /// Neue Version installiert und bestätigt
    Ok,
    /// Nichts Neueres (oder nur eine früher gescheiterte Version)
    UpToDate,
    /// GitHub nicht erreichbar
    NoInternet,
    /// Laden, Prüfen, Entpacken oder Migration fehlgeschlagen; alte Version läuft weiter
    Failed,
    /// Probestart der neuen Version gescheitert, alte Version wiederhergestellt
    RolledBack,
}

impl UpdateResult {
    /// Zählt als „Updates funktionieren“ (für `last_ok`).
    pub fn is_ok(self) -> bool {
        matches!(self, Self::Ok | Self::UpToDate)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateStatus {
    /// Unix-Zeit des Laufs (Sekunden)
    pub time: u64,
    pub result: UpdateResult,
    /// Kurz, auf Deutsch, für Eltern lesbar
    pub message: String,
    /// Aktive Version nach dem Lauf
    pub current: String,
    /// Unix-Zeit des letzten Laufs mit `ok`/`up-to-date` (0 = noch nie)
    pub last_ok: u64,
}

impl UpdateStatus {
    /// Neuer Status; `last_ok` wird aus dem vorherigen übernommen bzw. auf
    /// `time` gesetzt, wenn dieser Lauf geklappt hat.
    pub fn next(
        prev: Option<&UpdateStatus>,
        time: u64,
        result: UpdateResult,
        message: impl Into<String>,
        current: impl Into<String>,
    ) -> Self {
        let last_ok = if result.is_ok() {
            time
        } else {
            prev.map_or(0, |p| p.last_ok)
        };
        Self {
            time,
            result,
            message: message.into(),
            current: current.into(),
            last_ok,
        }
    }
}

/// Ein Probestart, der noch nicht bestätigt ist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Trial {
    /// Neue Version, auf die `current` gerade zeigt
    pub version: String,
    /// Version davor, Ziel eines Rückfalls
    pub previous: String,
    /// Unix-Zeit, zu der der Probestart begonnen hat
    pub started_at: u64,
    /// `/proc/sys/kernel/random/boot_id` beim Start des Probestarts
    pub boot_id: String,
    /// Eine Migration braucht einen Neustart: Der Probestart beginnt erst
    /// nach dem nächsten Boot (boot-check setzt das zurück).
    #[serde(default)]
    pub reboot_pending: bool,
    /// Worauf `previous` vor dem Probestart gezeigt hat. Beim Rückfall
    /// (current = `previous`) zeigt `previous` wieder dorthin, statt auf
    /// dieselbe Version wie `current`; fehlt die Release, gibt es danach
    /// keinen `previous`-Link.
    #[serde(default)]
    pub previous_before: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateState {
    #[serde(default)]
    pub trial: Option<Trial>,
    /// Versionen, deren Probestart gescheitert ist. Sie werden nicht wieder
    /// automatisch installiert; eine neuere Version schon.
    #[serde(default)]
    pub failed: Vec<String>,
}

/// Ergebnis der Soloist-Prüfung (`cassetto-updater soloist-refresh`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SoloistResult {
    /// Programmdatei da und jung genug
    Ok,
    /// neue Programmdatei geladen und eingesetzt
    Renewed,
    /// kein Schlüssel (`/etc/cassetto/soloist-key`): Soloist nicht eingerichtet
    NoKey,
    /// Laden/Prüfen gescheitert (z. B. kein Internet); die alte Datei bleibt
    Failed,
}

/// `/var/lib/cassetto/soloist/state/status.json` (für die Eltern-App, „Gerät“).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SoloistStatus {
    /// Unix-Zeit der Prüfung
    pub time: u64,
    pub result: SoloistResult,
    /// Kurz, auf Deutsch
    pub message: String,
    /// `soloist --version` der eingesetzten Programmdatei (erste Zeile)
    #[serde(default)]
    pub version: Option<String>,
    /// Bauzeit der eingesetzten Programmdatei (Unix-Zeit, aus `--version`);
    /// Spotify-Builds laufen 90 Tage danach ab
    #[serde(default)]
    pub build_time: Option<u64>,
    /// Unix-Zeit der letzten Erneuerung (0 = noch nie)
    #[serde(default)]
    pub renewed: u64,
    /// Unix-Zeit der letzten erfolgreichen Prüfung (0 = noch nie)
    #[serde(default)]
    pub last_ok: u64,
    /// Soloist meldet seinen Build als abgelaufen (Exit 10), der nächste
    /// Download ist aber gedrosselt: Unix-Zeit, ab der er wieder lädt
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry_at: Option<u64>,
}

pub fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> std::io::Result<Option<T>> {
    match std::fs::read(path) {
        Ok(b) => serde_json::from_slice(&b)
            .map(Some)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Größte Status-Datei, die [`read_json_limited`] liest
pub const STATUS_LIMIT: u64 = 64 * 1024;

/// Wie [`read_json`], aber nur eine normale Datei (kein Link, kein Gerät,
/// keine FIFO) bis `limit` Bytes. Für Dateien, die ein anderer Benutzer
/// schreibt (`soloist/state/status.json`, gelesen von App und Updater).
pub fn read_json_limited<T: for<'de> Deserialize<'de>>(
    path: &Path,
    limit: u64,
) -> std::io::Result<Option<T>> {
    use std::io::Read;
    let bad = |m: &str| std::io::Error::new(std::io::ErrorKind::InvalidData, m.to_owned());
    let meta = match std::fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    if !meta.file_type().is_file() {
        return Err(bad("keine normale Datei"));
    }
    if meta.len() > limit {
        return Err(bad("zu groß"));
    }
    // O_NOFOLLOW/O_NONBLOCK: zwischen Prüfung und Öffnen getauschte Datei
    // (Link, FIFO) blockiert oder folgt nicht
    let mut opts = std::fs::OpenOptions::new();
    opts.read(true);
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let f = opts.open(path)?;
    if !f.metadata()?.file_type().is_file() {
        return Err(bad("keine normale Datei"));
    }
    let mut b = Vec::new();
    f.take(limit + 1).read_to_end(&mut b)?;
    if b.len() as u64 > limit {
        return Err(bad("zu groß"));
    }
    serde_json::from_slice(&b)
        .map(Some)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
}

pub fn write_json<T: Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    let mut data = serde_json::to_vec_pretty(value).map_err(std::io::Error::other)?;
    data.push(b'\n');
    crate::write_atomic(path, &data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_json_shape() {
        let s = UpdateStatus::next(None, 100, UpdateResult::RolledBack, "kaputt", "0.1.1");
        let j = serde_json::to_value(&s).unwrap();
        assert_eq!(j["result"], "rolled-back");
        assert_eq!(j["last_ok"], 0);
        assert_eq!(j["current"], "0.1.1");
    }

    #[test]
    fn limited_read_rejects_links_dirs_and_big_files() {
        let d = std::env::temp_dir().join(format!("cassetto-status-lim-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let ok = d.join("ok.json");
        std::fs::write(&ok, b"{\"a\": 1}").unwrap();
        let v: Option<serde_json::Value> = read_json_limited(&ok, 100).unwrap();
        assert_eq!(v.unwrap()["a"], 1);
        // fehlt: None
        let none: Option<serde_json::Value> = read_json_limited(&d.join("x"), 100).unwrap();
        assert!(none.is_none());
        // zu groß
        assert!(read_json_limited::<serde_json::Value>(&ok, 3).is_err());
        // Link und Ordner
        std::os::unix::fs::symlink(&ok, d.join("link.json")).unwrap();
        assert!(read_json_limited::<serde_json::Value>(&d.join("link.json"), 100).is_err());
        assert!(read_json_limited::<serde_json::Value>(&d, 100).is_err());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn last_ok_carried_over() {
        let a = UpdateStatus::next(None, 100, UpdateResult::UpToDate, "", "0.1.0");
        assert_eq!(a.last_ok, 100);
        let b = UpdateStatus::next(Some(&a), 200, UpdateResult::NoInternet, "", "0.1.0");
        assert_eq!(b.last_ok, 100);
        let c = UpdateStatus::next(Some(&b), 300, UpdateResult::Ok, "", "0.1.1");
        assert_eq!(c.last_ok, 300);
    }

    #[test]
    fn state_roundtrip_and_defaults() {
        let s: UpdateState = serde_json::from_str("{}").unwrap();
        assert_eq!(s, UpdateState::default());
        let s = UpdateState {
            trial: Some(Trial {
                version: "0.1.1".into(),
                previous: "0.1.0".into(),
                started_at: 5,
                boot_id: "b".into(),
                reboot_pending: false,
                previous_before: Some("0.0.9".into()),
            }),
            failed: vec!["0.1.2".into()],
        };
        let back: UpdateState = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back, s);
    }
}
