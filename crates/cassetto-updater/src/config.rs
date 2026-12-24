//! `/etc/cassetto/updater.toml`
//!
//! ```toml
//! channel = "stable"          # oder "beta" (inkl. Vorabversionen)
//! repo = "neobarthold/cassetto"
//! # source = "file:///home/cassetto/releases"   # nur zum Testen ohne GitHub
//! ```
//!
//! Fehlt die Datei, gelten die Standardwerte. Unbekannte Schlüssel (z. B. aus
//! einer neueren Version) werden nur geloggt; ein falscher Wert bei einem
//! bekannten Schlüssel ist ein Konfigurationsfehler (Exit-Code 2, siehe main.rs).

use std::path::Path;

use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    #[default]
    Stable,
    Beta,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub channel: Channel,
    #[serde(default = "default_repo")]
    pub repo: String,
    /// `github` (Standard) oder `file:///pfad/`
    #[serde(default)]
    pub source: Option<String>,
}

fn default_repo() -> String {
    "neobarthold/cassetto".into()
}

impl Default for Config {
    fn default() -> Self {
        Self {
            channel: Channel::Stable,
            repo: default_repo(),
            source: None,
        }
    }
}

impl Config {
    pub fn load(path: &Path) -> Result<Self, String> {
        match std::fs::read_to_string(path) {
            Ok(s) => {
                for k in Self::unknown_keys(&s) {
                    crate::log!(
                        "{}: unbekannter Schlüssel {k:?} (ignoriert)",
                        path.display()
                    );
                }
                Self::parse(&s).map_err(|e| format!("{}: {e}", path.display()))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }

    pub fn parse(s: &str) -> Result<Self, String> {
        toml::from_str(s).map_err(|e| e.to_string())
    }

    /// Schlüssel der obersten Ebene, die der Updater nicht kennt.
    pub fn unknown_keys(s: &str) -> Vec<String> {
        const KNOWN: &[&str] = &["channel", "repo", "source"];
        toml::from_str::<toml::Table>(s)
            .map(|t| {
                t.keys()
                    .filter(|k| !KNOWN.contains(&k.as_str()))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_values() {
        assert_eq!(Config::parse("").unwrap(), Config::default());
        let c =
            Config::parse("channel = \"beta\"\nrepo = \"a/b\"\nsource = \"file:///x\"\n").unwrap();
        assert_eq!(c.channel, Channel::Beta);
        assert_eq!(c.repo, "a/b");
        assert_eq!(c.source.as_deref(), Some("file:///x"));
        assert!(Config::parse("channel = \"nightly\"").is_err());
        // unbekannte Schlüssel: kein Fehler, nur gemeldet
        let c = Config::parse("chanel = \"beta\"\nneu = 1\n").unwrap();
        assert_eq!(c, Config::default());
        assert_eq!(
            Config::unknown_keys("chanel = \"beta\"\nneu = 1\nrepo = \"a/b\"\n"),
            vec!["chanel", "neu"]
        );
        assert!(Config::unknown_keys("channel = \"beta\"").is_empty());
    }
}
