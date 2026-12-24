//! Verzeichnisse auf dem Gerät.
//!
//! ```text
//! /opt/cassetto/releases/<version>/   bin/, system/, migrations/, VERSION
//! /opt/cassetto/current  -> releases/<aktive Version>
//! /opt/cassetto/previous -> releases/<Reserve-Version>
//! /var/lib/cassetto/                  Daten (App-Daten, Status des Updaters)
//! /etc/cassetto/                      Konfiguration (updater.toml, github-token)
//! /run/cassetto/                      Laufzeit der App (healthy, update-request), von systemd angelegt
//! ```
//!
//! Für Tests lässt sich alles unter ein Wurzelverzeichnis legen
//! ([`Paths::under`]).

use std::path::{Path, PathBuf};

/// Unterordner von `app/`, die nicht gesichert werden: große Medien, die sich
/// neu laden lassen (Cover, später Hörspiel-Dateien). Beim Rückfall bleiben
/// sie, wie sie sind (sie wandern in den zurückgespielten Ordner mit).
pub const BACKUP_EXCLUDE: &[&str] = &["covers", "media", "cache"];

#[derive(Debug, Clone)]
pub struct Paths {
    /// `/opt/cassetto`
    pub opt: PathBuf,
    /// `/var/lib/cassetto`
    pub data: PathBuf,
    /// `/etc/cassetto`
    pub etc: PathBuf,
    /// `/run/cassetto` (RuntimeDirectory von cassetto.service, gehört der App)
    pub run_app: PathBuf,
    /// `/run/cassetto-update` (Lock, Neustart-Marker; gehört dem Updater)
    pub run_updater: PathBuf,
}

impl Default for Paths {
    fn default() -> Self {
        Self::under(Path::new("/"))
    }
}

impl Paths {
    /// Alle Pfade unter `root` (Tests: ein Temp-Ordner; Gerät: `/`).
    pub fn under(root: &Path) -> Self {
        Self {
            opt: root.join("opt/cassetto"),
            data: root.join("var/lib/cassetto"),
            etc: root.join("etc/cassetto"),
            run_app: root.join("run/cassetto"),
            run_updater: root.join("run/cassetto-update"),
        }
    }

    pub fn releases(&self) -> PathBuf {
        self.opt.join("releases")
    }
    pub fn release(&self, version: &str) -> PathBuf {
        self.releases().join(version)
    }
    pub fn current(&self) -> PathBuf {
        self.opt.join("current")
    }
    pub fn previous(&self) -> PathBuf {
        self.opt.join("previous")
    }

    pub fn state_file(&self) -> PathBuf {
        self.data.join("update-state.json")
    }
    pub fn status_file(&self) -> PathBuf {
        self.data.join("update-status.json")
    }
    pub fn migrations_applied(&self) -> PathBuf {
        self.data.join("migrations-applied")
    }
    /// Zwischenordner für Downloads
    pub fn downloads(&self) -> PathBuf {
        self.data.join("downloads")
    }
    pub fn backup(&self, version: &str) -> PathBuf {
        self.data.join(format!("backup-{version}"))
    }

    pub fn config_file(&self) -> PathBuf {
        self.etc.join("updater.toml")
    }
    pub fn token_file(&self) -> PathBuf {
        self.etc.join("github-token")
    }

    /// Von der App nach dem ersten Frame geschrieben, Inhalt: ihre Version.
    pub fn healthy_file(&self) -> PathBuf {
        self.run_app.join("healthy")
    }
    /// „Jetzt aktualisieren“ aus der Eltern-App: Die App legt die Datei an,
    /// `cassetto-update.path` startet daraufhin `cassetto-update.service`; der
    /// Updater löscht sie beim Start von `check-and-apply`.
    pub fn update_request(&self) -> PathBuf {
        self.run_app.join("update-request")
    }
    pub fn lock_file(&self) -> PathBuf {
        self.run_updater.join("lock")
    }
    /// Legt eine Migration an, wenn sie einen Neustart braucht.
    pub fn reboot_marker(&self) -> PathBuf {
        self.run_updater.join("reboot-required")
    }

    /// App-Daten (`/var/lib/cassetto/app`, gehört dem Benutzer cassetto). Nur
    /// dieser Ordner wird vor einem Update gesichert und beim Rückfall
    /// zurückgespielt.
    pub fn app_data(&self) -> PathBuf {
        self.data.join("app")
    }

    /// Spotify Soloist (Phase 5, Migration 0008): Heimatordner des Benutzers
    /// `soloist` (gehört root, 755). Schreibbar für `soloist` sind nur
    /// `bin/` (Programmdatei, `soloist.prev`), `data/` (Anmeldung,
    /// Schlüssel), `cache/` und `state/` (Status, Marker, Lock, Download).
    /// Liegt neben `app/` und wird nicht gesichert: Die Programmdatei lädt der
    /// Cassetto selbst von Spotify, die Anmeldung soll einen Rückfall überstehen.
    pub fn soloist_home(&self) -> PathBuf {
        self.data.join("soloist")
    }
    pub fn soloist_bin(&self) -> PathBuf {
        self.soloist_home().join("bin/soloist")
    }
    /// Vorige Programmdatei (Rückweg, wenn ein neuer Build nicht startet)
    pub fn soloist_prev(&self) -> PathBuf {
        self.soloist_home().join("bin/soloist.prev")
    }
    /// Zustand der Erneuerung und des Dienstes (755, lesbar für die App)
    pub fn soloist_state(&self) -> PathBuf {
        self.soloist_home().join("state")
    }
    /// Ergebnis der letzten Prüfung/Erneuerung (lesbar für die App)
    pub fn soloist_status(&self) -> PathBuf {
        self.soloist_state().join("status.json")
    }
    /// Soloist-API-Schlüssel des Besitzers (root:root 600; der Dienst bekommt
    /// ihn per `LoadCredential=`)
    pub fn soloist_key(&self) -> PathBuf {
        self.etc.join("soloist-key")
    }
    /// Zugang zur Spotify Web-API (Suche/Import, root:cassetto 640)
    pub fn spotify_client(&self) -> PathBuf {
        self.etc.join("spotify-client.toml")
    }
    /// Gerätekonfiguration der App
    pub fn app_config(&self) -> PathBuf {
        self.etc.join("cassetto.toml")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout() {
        let p = Paths::default();
        assert_eq!(
            p.release("0.1.0"),
            Path::new("/opt/cassetto/releases/0.1.0")
        );
        assert_eq!(p.current(), Path::new("/opt/cassetto/current"));
        assert_eq!(
            p.state_file(),
            Path::new("/var/lib/cassetto/update-state.json")
        );
        assert_eq!(p.healthy_file(), Path::new("/run/cassetto/healthy"));
        assert_eq!(
            p.update_request(),
            Path::new("/run/cassetto/update-request")
        );
        assert_eq!(p.app_data(), Path::new("/var/lib/cassetto/app"));
        assert_eq!(
            p.soloist_status(),
            Path::new("/var/lib/cassetto/soloist/state/status.json")
        );
        assert_eq!(
            p.spotify_client(),
            Path::new("/etc/cassetto/spotify-client.toml")
        );
        let t = Paths::under(Path::new("/tmp/x"));
        assert_eq!(t.etc, Path::new("/tmp/x/etc/cassetto"));
    }
}
