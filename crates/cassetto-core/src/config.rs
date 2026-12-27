//! Gerätekonfiguration `/etc/cassetto/cassetto.toml` (fehlt sie: Standardwerte).
//!
//! ```toml
//! source = "fake"                       # "fake" (simuliert) oder "soloist"; fehlt: siehe unten
//! soloist_url = "ws://127.0.0.1:9090"   # WebSocket von Spotify Soloist
//! web_port = 80                         # Eltern-App (Standard: 80 im Dienst, sonst 8080)
//! light_max_ma = 150                    # Sockellicht: Stromgrenze, höchstens 150
//! lamps = false                         # Nachtlicht in der Eltern-App (Entwurf)
//! ```
//!
//! Quelle ohne Eintrag ([`resolve_source`]): Soloist, wenn
//! `/etc/cassetto/soloist-key` UND `/etc/cassetto/spotify-client.toml` da sind
//! (Spotify spielen und Figuren suchen), sonst die simulierte Quelle. Ein
//! bewusst eingetragenes `source` (oder `CASSETTO_SOURCE`) gewinnt immer. Keine
//! Migration schreibt deshalb `cassetto.toml`; eine ältere Version nach einem
//! Rückfall sieht ohne Eintrag ihre Standardquelle.
//!
//! Spotify-Zugang für Suche/Import: `/etc/cassetto/spotify-client.toml`
//! (siehe `cassetto_catalog::spotify`).
//!
//! Einstellungen, die Eltern ändern (Auto-Pause, Weiterhören-Dauer,
//! Lautstärkestufen), liegen nicht hier, sondern in der Bibliothek
//! (Tabelle `settings`).
//!
//! Für Entwicklung und Test-Abläufe überschreiben Umgebungsvariablen:
//! `CASSETTO_CONFIG` (Pfad der Datei), `CASSETTO_APP_DIR` (App-Daten),
//! `CASSETTO_SOURCE`, `CASSETTO_FAKE_SPEED` (Zeitraffer der simulierten Quelle),
//! `CASSETTO_AUTO_PAUSE_S`, `CASSETTO_SLEEP_S` (verkürzte Zeiten).

use std::path::{Path, PathBuf};

use serde::Deserialize;

pub const DEFAULT_PATH: &str = "/etc/cassetto/cassetto.toml";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SourceKind {
    #[default]
    Fake,
    Soloist,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct Config {
    /// wirksame Quelle (eingetragen oder abgeleitet, siehe [`resolve_source`])
    #[serde(skip)]
    pub source: SourceKind,
    /// `source` aus der Datei bzw. `CASSETTO_SOURCE` (None = ableiten)
    #[serde(rename = "source")]
    pub source_set: Option<SourceKind>,
    pub soloist_url: String,
    /// Zeitraffer der simulierten Quelle (1 = Echtzeit)
    pub fake_speed: f64,
    /// Ladezeit der simulierten Quelle (ms), damit „lädt“ sichtbar wird
    pub fake_load_ms: u64,
    /// Display aus nach so vielen Sekunden ohne Berührung
    pub sleep_after_s: u64,
    /// Port der Eltern-App; `None` = 80 im Dienst, sonst 8080
    pub web_port: Option<u16>,
    /// Sockellicht: höchster Strom in mA. Mehr als `strip::LIMIT_MA` gilt nie;
    /// kleiner, wenn die gemessene Grundlast hoch ist (Bauanleitung)
    pub light_max_ma: f64,
    /// Nachtlicht für die Steckdose in der Eltern-App zeigen. Aus, solange es
    /// noch keine gebaute Lampe gibt.
    pub lamps: bool,
    /// nur Tests: Auto-Pause in Sekunden statt der Einstellung in Minuten
    #[serde(skip)]
    pub auto_pause_override_s: Option<u64>,
    #[serde(skip)]
    pub app_dir: Option<PathBuf>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            source: SourceKind::Fake,
            source_set: None,
            soloist_url: "ws://127.0.0.1:9090".into(),
            fake_speed: 1.0,
            fake_load_ms: 700,
            sleep_after_s: 120,
            web_port: None,
            light_max_ma: crate::strip::LIMIT_MA,
            lamps: false,
            auto_pause_override_s: None,
            app_dir: None,
        }
    }
}

/// Stromgrenze des Sockellichts, solange unklar ist, was eingetragen war
const LIGHT_CAREFUL_MA: f64 = 50.0;

impl Config {
    /// Datei da, aber fehlerhaft oder nicht lesbar: Standard, das Sockellicht
    /// vorsichtig (eine gesenkte Grenze stiege sonst wieder). Ein falsch
    /// geschriebener Schlüssel fällt nur im Log auf („höchstens … mA“).
    fn unreadable() -> Self {
        Self {
            light_max_ma: LIGHT_CAREFUL_MA,
            ..Self::default()
        }
    }

    /// Datei lesen; die Quelle ist danach die eingetragene oder `fake`
    /// (abgeleitet wird erst in [`Config::load`]).
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut c: Self = toml::from_str(text).map_err(|e| e.to_string())?;
        c.source = c.source_set.unwrap_or_default();
        if c.light_max_ma.is_nan() {
            c.light_max_ma = LIGHT_CAREFUL_MA;
        }
        Ok(c)
    }

    /// Datei lesen (fehlt sie: Standard), dann Umgebungsvariablen.
    pub fn load() -> Self {
        let path = std::env::var_os("CASSETTO_CONFIG")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(DEFAULT_PATH));
        let mut cfg = match std::fs::read_to_string(&path) {
            Ok(text) => match Self::parse(&text) {
                Ok(c) => {
                    log::info!("Konfiguration aus {}", path.display());
                    c
                }
                Err(e) => {
                    log::error!("{} fehlerhaft ({e}), nehme Standardwerte", path.display());
                    Self::unreadable()
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                log::error!(
                    "{}: KEINE LESERECHTE – nehme Standardwerte (z. B. source = fake). \
                     Erwartet: /etc/cassetto 0711, cassetto.toml 0644 (Migration 0006)",
                    path.display()
                );
                Self::unreadable()
            }
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                log::error!("{} nicht lesbar ({e})", path.display());
                Self::unreadable()
            }
            Err(_) => Self::default(),
        };
        cfg.apply_env(|k| std::env::var(k).ok());
        let p = cassetto_common::paths::Paths::default();
        cfg.source = resolve_source(
            cfg.source_set,
            p.soloist_key().exists(),
            p.spotify_client().exists(),
        );
        if cfg.source_set.is_none() {
            log::info!(
                "Quelle {:?} abgeleitet (soloist-key und spotify-client.toml {})",
                cfg.source,
                if cfg.source == SourceKind::Soloist {
                    "vorhanden"
                } else {
                    "nicht beide vorhanden"
                }
            );
        }
        cfg
    }

    pub fn apply_env(&mut self, get: impl Fn(&str) -> Option<String>) {
        if let Some(v) = get("CASSETTO_SOURCE") {
            let kind = match v.as_str() {
                "fake" => Some(SourceKind::Fake),
                "soloist" => Some(SourceKind::Soloist),
                _ => {
                    log::warn!("CASSETTO_SOURCE={v} unbekannt");
                    None
                }
            };
            if let Some(k) = kind {
                self.source = k;
                self.source_set = Some(k);
            }
        }
        if let Some(v) = get("CASSETTO_FAKE_SPEED").and_then(|v| v.parse().ok()) {
            self.fake_speed = v;
        }
        // 0 = unbegrenzt (wie die Einstellung „Unbegrenzt“)
        if let Some(v) = get("CASSETTO_AUTO_PAUSE_S").and_then(|v| v.parse().ok()) {
            self.auto_pause_override_s = Some(v);
        }
        if let Some(v) = get("CASSETTO_SLEEP_S").and_then(|v| v.parse().ok()) {
            self.sleep_after_s = v;
        }
        if let Some(v) = get("CASSETTO_APP_DIR") {
            self.app_dir = Some(PathBuf::from(v));
        }
        if let Some(v) = get("CASSETTO_WEB_PORT").and_then(|v| v.parse().ok()) {
            self.web_port = Some(v);
        }
    }

    /// Port der Eltern-App: Vorgabe, sonst 80 im Dienst (`NOTIFY_SOCKET`,
    /// `CAP_NET_BIND_SERVICE` aus cassetto.service), sonst 8080.
    pub fn web_port(&self) -> u16 {
        self.web_port
            .unwrap_or(if std::env::var_os("NOTIFY_SOCKET").is_some() {
                80
            } else {
                8080
            })
    }

    /// App-Daten: `CASSETTO_APP_DIR`, sonst `/var/lib/cassetto/app` (Gerät, wenn
    /// beschreibbar), sonst `<Datenordner>/cassetto` (Mac, Entwicklung).
    ///
    /// Im Dienstbetrieb (`NOTIFY_SOCKET` gesetzt) gibt es kein stilles
    /// Ausweichen: Ist der Geräteordner nicht beschreibbar, meldet das ein
    /// Fehler im Log, und die App läuft ohne Speichern (Bibliothek nur im
    /// Speicher, [`AppDir::writable`] = false). Ein Hörstand in
    /// `~/.local/share` fände nach dem nächsten Start niemand wieder.
    pub fn app_dir(&self) -> AppDir {
        resolve_app_dir(
            self.app_dir.as_deref(),
            &cassetto_common::paths::Paths::default().app_data(),
            std::env::var_os("NOTIFY_SOCKET").is_some(),
        )
    }
}

/// Quelle: eingetragen gewinnt; sonst Soloist nur mit Soloist-Schlüssel UND
/// Spotify-Zugang (ohne Zugang ließen sich keine Figuren suchen, und die
/// Beispiel-Bibliothek wäre schon entfernt), sonst simuliert.
pub fn resolve_source(set: Option<SourceKind>, key: bool, client: bool) -> SourceKind {
    match set {
        Some(k) => k,
        None if key && client => SourceKind::Soloist,
        None => SourceKind::Fake,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppDir {
    pub path: PathBuf,
    /// false: nichts dort schreiben (Bibliothek nur im Speicher)
    pub writable: bool,
}

fn resolve_app_dir(explicit: Option<&Path>, device: &Path, service: bool) -> AppDir {
    if let Some(d) = explicit {
        return AppDir {
            path: d.to_path_buf(),
            writable: true,
        };
    }
    if is_writable_dir(device) {
        return AppDir {
            path: device.to_path_buf(),
            writable: true,
        };
    }
    if service {
        log::error!(
            "App-Daten {} fehlen oder sind nicht beschreibbar – Dienstbetrieb ohne Speichern (Bibliothek nur im Speicher)",
            device.display()
        );
        return AppDir {
            path: device.to_path_buf(),
            writable: false,
        };
    }
    AppDir {
        path: dirs::data_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("cassetto"),
        writable: true,
    }
}

fn is_writable_dir(p: &Path) -> bool {
    p.is_dir() && std::fs::metadata(p).is_ok_and(|m| !m.permissions().readonly()) && {
        let probe = p.join(".write-test");
        let ok = std::fs::write(&probe, b"").is_ok();
        let _ = std::fs::remove_file(&probe);
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_without_file() {
        let c = Config::parse("").unwrap();
        assert_eq!(c, Config::default());
        assert_eq!(c.source, SourceKind::Fake);
    }

    #[test]
    fn parses_source_and_url() {
        let c = Config::parse(
            "source = \"soloist\"\nsoloist_url = \"ws://x:1\"\nunknown = 1\nweb_port = 81\n",
        );
        // Unbekannte Schlüssel sind kein Fehler (spätere Versionen)
        let c = c.unwrap();
        assert_eq!(c.source, SourceKind::Soloist);
        assert_eq!(c.soloist_url, "ws://x:1");
        assert_eq!(c.web_port(), 81);
        assert!(Config::parse("source = \"radio\"").is_err());
    }

    #[test]
    fn light_limit_is_never_raised_by_mistake() {
        let ma = |t: &str| Config::parse(t).map(|c| c.light_max_ma);
        assert_eq!(ma(""), Ok(crate::strip::LIMIT_MA));
        assert_eq!(ma("light_max_ma = 50\n"), Ok(50.0));
        assert_eq!(ma("light_max_ma = nan\n"), Ok(LIGHT_CAREFUL_MA));
        assert!(ma("light_max_ma = \"50\"\n").is_err());
        assert_eq!(Config::unreadable().light_max_ma, LIGHT_CAREFUL_MA);
    }

    #[test]
    fn source_is_derived_unless_set() {
        use SourceKind::*;
        // nichts eingetragen: nur mit beiden Dateien Soloist
        assert_eq!(resolve_source(None, true, true), Soloist);
        assert_eq!(resolve_source(None, true, false), Fake);
        assert_eq!(resolve_source(None, false, true), Fake);
        assert_eq!(resolve_source(None, false, false), Fake);
        // eingetragen gewinnt
        assert_eq!(resolve_source(Some(Fake), true, true), Fake);
        assert_eq!(resolve_source(Some(Soloist), false, false), Soloist);
        // Datei ohne Quelle: nichts eingetragen
        let c = Config::parse("web_port = 81\n").unwrap();
        assert_eq!(c.source_set, None);
        let c = Config::parse("source = \"fake\"\n").unwrap();
        assert_eq!(c.source_set, Some(Fake));
        // CASSETTO_SOURCE zählt als eingetragen
        let mut c = Config::default();
        c.apply_env(|k| (k == "CASSETTO_SOURCE").then(|| "soloist".into()));
        assert_eq!(c.source_set, Some(Soloist));
    }

    #[test]
    fn env_overrides() {
        let mut c = Config::default();
        c.apply_env(|k| match k {
            "CASSETTO_SOURCE" => Some("soloist".into()),
            "CASSETTO_AUTO_PAUSE_S" => Some("20".into()),
            "CASSETTO_SLEEP_S" => Some("15".into()),
            "CASSETTO_APP_DIR" => Some("/tmp/x".into()),
            "CASSETTO_WEB_PORT" => Some("8081".into()),
            _ => None,
        });
        assert_eq!(c.web_port(), 8081);
        assert_eq!(c.source, SourceKind::Soloist);
        assert_eq!(c.auto_pause_override_s, Some(20));
        assert_eq!(c.sleep_after_s, 15);
        assert_eq!(c.app_dir().path, PathBuf::from("/tmp/x"));
    }

    #[test]
    fn service_without_writable_dir_does_not_fall_back_silently() {
        let missing = Path::new("/does/not/exist/cassetto-app");
        let d = resolve_app_dir(None, missing, true);
        assert_eq!(d.path, missing);
        assert!(!d.writable);
        // von Hand gestartet (Entwicklung): Datenordner des Benutzers
        let d = resolve_app_dir(None, missing, false);
        assert!(d.writable);
        assert!(d.path.ends_with("cassetto"));
        // beschreibbarer Geräteordner
        let tmp = std::env::temp_dir().join(format!("cassetto-appdir-{}", std::process::id()));
        std::fs::create_dir_all(&tmp).unwrap();
        let d = resolve_app_dir(None, &tmp, true);
        assert_eq!((d.path.as_path(), d.writable), (tmp.as_path(), true));
        let _ = std::fs::remove_dir_all(tmp);
    }
}
