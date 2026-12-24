//! Woher Releases kommen: GitHub Releases (Standard) oder ein lokaler Ordner
//! mit derselben Struktur (zum Testen ohne GitHub).
//!
//! Lokaler Ordner (`file:///pfad/`): je Release ein Unterordner mit dem Tag als
//! Namen, darin dieselben Dateien wie die Assets auf GitHub:
//!
//! ```text
//! /pfad/v0.1.1/manifest.json
//! /pfad/v0.1.1/manifest.json.minisig
//! /pfad/v0.1.1/cassetto-0.1.1-aarch64.tar.zst
//! /pfad/v0.1.1/cassetto-0.1.1-aarch64.tar.zst.minisig
//! ```

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use semver::Version;
use serde::Deserialize;

use crate::config::Channel;

pub const MANIFEST: &str = "manifest.json";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    pub name: String,
    /// API-URL (GitHub) bzw. Dateipfad (lokal)
    pub url: String,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub tag: String,
    pub version: Version,
    pub prerelease: bool,
    pub assets: Vec<Asset>,
}

impl Release {
    pub fn asset(&self, name: &str) -> Option<&Asset> {
        self.assets.iter().find(|a| a.name == name)
    }
}

#[derive(Debug)]
pub enum SourceError {
    /// Netz/DNS/Verbindung: „kein Internet“
    Offline(String),
    Other(String),
}

impl std::fmt::Display for SourceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Offline(m) => write!(f, "nicht erreichbar: {m}"),
            Self::Other(m) => f.write_str(m),
        }
    }
}

pub trait Source {
    fn describe(&self) -> String;
    fn list(&self) -> Result<Vec<Release>, SourceError>;
    /// Lädt `asset` nach `dest`; bricht ab, wenn es größer als `limit` ist.
    fn download(&self, asset: &Asset, dest: &Path, limit: u64) -> Result<(), SourceError>;
}

/// Neueste Release für den Kanal: `stable` nur ohne Vorabversionen (weder
/// auf GitHub als Vorabversion markiert noch mit `-…` in der Version), `beta`
/// mit. Entwürfe tauchen gar nicht erst auf (siehe [`GitHub::list`]). Die
/// Markierung auf GitHub ist nicht signiert; nach dem Laden prüft
/// `apply::check_manifest` den Kanal noch einmal am signierten Manifest.
pub fn select(releases: &[Release], channel: Channel) -> Option<&Release> {
    releases
        .iter()
        .filter(|r| channel == Channel::Beta || (!r.prerelease && r.version.pre.is_empty()))
        .max_by(|a, b| a.version.cmp(&b.version))
}

/// Tag → Version; Tags, die keine Version sind, werden ignoriert.
fn tag_version(tag: &str) -> Option<Version> {
    cassetto_common::parse_version(tag).ok()
}

pub(crate) fn copy_limited(
    mut from: impl Read,
    dest: &Path,
    limit: u64,
) -> Result<u64, SourceError> {
    let mut f = std::fs::File::create(dest)
        .map_err(|e| SourceError::Other(format!("{}: {e}", dest.display())))?;
    let mut buf = vec![0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let n = match from.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(SourceError::Offline(format!("Download abgebrochen: {e}"))),
        };
        total += n as u64;
        if total > limit {
            return Err(SourceError::Other(format!(
                "{} größer als erlaubt ({limit} Bytes)",
                dest.display()
            )));
        }
        f.write_all(&buf[..n])
            .map_err(|e| SourceError::Other(format!("{}: {e}", dest.display())))?;
    }
    f.sync_all()
        .map_err(|e| SourceError::Other(format!("{}: {e}", dest.display())))?;
    Ok(total)
}

// ---------------------------------------------------------------- lokal

pub struct LocalDir {
    pub root: PathBuf,
}

impl Source for LocalDir {
    fn describe(&self) -> String {
        format!("file://{}", self.root.display())
    }

    fn list(&self) -> Result<Vec<Release>, SourceError> {
        let rd = std::fs::read_dir(&self.root)
            .map_err(|e| SourceError::Other(format!("{}: {e}", self.root.display())))?;
        let mut out = Vec::new();
        for entry in rd.flatten() {
            let tag = entry.file_name().to_string_lossy().into_owned();
            let Some(version) = tag_version(&tag) else {
                continue;
            };
            if !entry.path().is_dir() {
                continue;
            }
            let mut assets = Vec::new();
            for f in std::fs::read_dir(entry.path())
                .into_iter()
                .flatten()
                .flatten()
            {
                let Ok(meta) = f.metadata() else { continue };
                if meta.is_file() {
                    assets.push(Asset {
                        name: f.file_name().to_string_lossy().into_owned(),
                        url: f.path().to_string_lossy().into_owned(),
                        size: meta.len(),
                    });
                }
            }
            out.push(Release {
                prerelease: !version.pre.is_empty(),
                tag,
                version,
                assets,
            });
        }
        Ok(out)
    }

    fn download(&self, asset: &Asset, dest: &Path, limit: u64) -> Result<(), SourceError> {
        let f = std::fs::File::open(&asset.url)
            .map_err(|e| SourceError::Other(format!("{}: {e}", asset.url)))?;
        copy_limited(f, dest, limit).map(|_| ())
    }
}

// ---------------------------------------------------------------- GitHub

pub struct GitHub {
    pub repo: String,
    /// Lese-Token (Contents: read). Wird nie geloggt.
    token: Option<String>,
    agent: ureq::Agent,
    api: String,
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    url: String,
    size: u64,
}

fn map_ureq(e: ureq::Error) -> SourceError {
    use ureq::Error as E;
    match e {
        E::Io(_) | E::Timeout(_) | E::HostNotFound | E::ConnectionFailed => {
            SourceError::Offline(e.to_string())
        }
        other => SourceError::Other(other.to_string()),
    }
}

impl GitHub {
    pub fn new(repo: &str, token: Option<String>) -> Self {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .user_agent("cassetto-updater")
            .timeout_connect(Some(Duration::from_secs(20)))
            .timeout_per_read(Some(Duration::from_secs(60)))
            .timeout_global(Some(Duration::from_secs(15 * 60)))
            // Standard in ureq 3, hier ausdrücklich: Das Token geht nie an
            // den Download-Server, auf den GitHub umleitet.
            .redirect_auth_headers(ureq::config::RedirectAuthHeaders::Never)
            .build()
            .into();
        Self {
            repo: repo.to_owned(),
            token,
            agent,
            api: "https://api.github.com".into(),
        }
    }

    fn get(
        &self,
        url: &str,
        accept: &str,
    ) -> Result<ureq::http::Response<ureq::Body>, SourceError> {
        let mut req = self
            .agent
            .get(url)
            .header("Accept", accept)
            .header("X-GitHub-Api-Version", "2022-11-28");
        if let Some(t) = &self.token {
            req = req.header("Authorization", format!("Bearer {t}"));
        }
        let resp = req.call().map_err(map_ureq)?;
        let status = resp.status().as_u16();
        match status {
            200..=299 => Ok(resp),
            401 | 403 => Err(SourceError::Other(format!(
                "GitHub verweigert den Zugriff (HTTP {status}): Token prüfen"
            ))),
            404 => Err(SourceError::Other(format!(
                "GitHub: nicht gefunden (HTTP 404), Repo {} oder Token prüfen",
                self.repo
            ))),
            500..=599 => Err(SourceError::Offline(format!("GitHub-Fehler HTTP {status}"))),
            _ => Err(SourceError::Other(format!("GitHub: HTTP {status}"))),
        }
    }
}

impl Source for GitHub {
    fn describe(&self) -> String {
        format!("github:{}", self.repo)
    }

    fn list(&self) -> Result<Vec<Release>, SourceError> {
        let url = format!("{}/repos/{}/releases?per_page=30", self.api, self.repo);
        let mut resp = self.get(&url, "application/vnd.github+json")?;
        let body = resp
            .body_mut()
            .with_config()
            .limit(8 * 1024 * 1024)
            .read_to_vec()
            .map_err(map_ureq)?;
        let list: Vec<GhRelease> = serde_json::from_slice(&body)
            .map_err(|e| SourceError::Other(format!("GitHub-Antwort unlesbar: {e}")))?;
        Ok(list
            .into_iter()
            .filter(|r| !r.draft)
            .filter_map(|r| {
                Some(Release {
                    version: tag_version(&r.tag_name)?,
                    tag: r.tag_name,
                    prerelease: r.prerelease,
                    assets: r
                        .assets
                        .into_iter()
                        .map(|a| Asset {
                            name: a.name,
                            url: a.url,
                            size: a.size,
                        })
                        .collect(),
                })
            })
            .collect())
    }

    fn download(&self, asset: &Asset, dest: &Path, limit: u64) -> Result<(), SourceError> {
        if asset.size > limit {
            return Err(SourceError::Other(format!(
                "{} ist {} Bytes groß, erlaubt sind {limit}",
                asset.name, asset.size
            )));
        }
        let mut resp = self.get(&asset.url, "application/octet-stream")?;
        let reader = resp.body_mut().with_config().limit(limit + 1).reader();
        copy_limited(reader, dest, limit).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rel(tag: &str, pre: bool) -> Release {
        Release {
            tag: tag.into(),
            version: tag_version(tag).unwrap(),
            prerelease: pre,
            assets: vec![],
        }
    }

    #[test]
    fn select_by_channel() {
        let rs = vec![
            rel("v0.1.0", false),
            rel("v0.1.10", false),
            rel("v0.1.9", false),
            rel("v0.2.0-beta.1", true),
        ];
        assert_eq!(select(&rs, Channel::Stable).unwrap().tag, "v0.1.10");
        assert_eq!(select(&rs, Channel::Beta).unwrap().tag, "v0.2.0-beta.1");
        assert!(select(&[], Channel::Stable).is_none());
        // nur Vorabversionen: stable findet nichts
        assert!(select(&[rel("v1.0.0-rc.1", true)], Channel::Stable).is_none());
        // Vorabversion, auf GitHub versehentlich nicht markiert: nicht für stable
        assert!(select(&[rel("v1.0.0-rc.1", false)], Channel::Stable).is_none());
    }

    #[test]
    fn beta_prefers_newer_stable() {
        let rs = vec![rel("v0.2.0-beta.1", true), rel("v0.2.0", false)];
        assert_eq!(select(&rs, Channel::Beta).unwrap().tag, "v0.2.0");
    }

    #[test]
    fn github_json_parsing_skips_drafts_and_odd_tags() {
        let json = r#"[
          {"tag_name":"v0.1.1","draft":false,"prerelease":false,"assets":[{"name":"manifest.json","url":"u","size":3}]},
          {"tag_name":"v0.1.2","draft":true,"prerelease":false,"assets":[]},
          {"tag_name":"nightly","draft":false,"prerelease":true,"assets":[]}
        ]"#;
        let list: Vec<GhRelease> = serde_json::from_str(json).unwrap();
        let rs: Vec<_> = list
            .into_iter()
            .filter(|r| !r.draft)
            .filter_map(|r| tag_version(&r.tag_name))
            .collect();
        assert_eq!(rs, vec![Version::new(0, 1, 1)]);
    }

    #[test]
    fn local_dir_lists_and_limits() {
        let root = std::env::temp_dir().join(format!("cassetto-src-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("v0.1.1")).unwrap();
        std::fs::create_dir_all(root.join("v0.2.0-beta.1")).unwrap();
        std::fs::create_dir_all(root.join("misc")).unwrap();
        std::fs::write(root.join("v0.1.1/manifest.json"), b"{}").unwrap();
        let src = LocalDir { root: root.clone() };
        let mut rs = src.list().unwrap();
        rs.sort_by(|a, b| a.version.cmp(&b.version));
        assert_eq!(rs.len(), 2);
        assert!(!rs[0].prerelease && rs[1].prerelease);
        let a = rs[0].asset(MANIFEST).unwrap();
        let dest = root.join("dl");
        src.download(a, &dest, 10).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), b"{}");
        assert!(src.download(a, &dest, 1).is_err());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
