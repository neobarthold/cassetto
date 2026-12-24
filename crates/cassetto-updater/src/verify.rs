//! Signaturen (minisign, Ed25519) und Prüfsummen.
//!
//! Eine Release trägt zwei Signaturen: für `manifest.json` und für den
//! Tarball. Das Manifest nennt zusätzlich die sha256 des Tarballs. Ohne
//! gültige Signatur mit dem eingebauten Schlüssel installiert der Updater
//! nichts.

use std::io::Read;
use std::path::Path;

use minisign_verify::{PublicKey, Signature};
use serde::Deserialize;
use sha2::{Digest, Sha256};

/// Öffentlicher Schlüssel der Releases (GitHub Actions signiert mit dem
/// passenden privaten Schlüssel aus dem Secret `CASSETTO_SIGNING_KEY`).
pub const RELEASE_PUBKEY: &str = include_str!("../../../keys/cassetto-release.pub");

pub fn release_key() -> PublicKey {
    PublicKey::decode(RELEASE_PUBKEY).expect("keys/cassetto-release.pub ist ein minisign-Schlüssel")
}

#[cfg_attr(not(any(test, feature = "test-keys")), allow(dead_code))]
pub fn load_key(path: &Path) -> Result<PublicKey, String> {
    PublicKey::from_file(path).map_err(|e| format!("Schlüssel {}: {e}", path.display()))
}

/// Prüft die Signatur `sig_text` (Inhalt der `.minisig`) über die Datei `path`.
pub fn verify_file(key: &PublicKey, path: &Path, sig_text: &str) -> Result<(), String> {
    let sig = Signature::decode(sig_text).map_err(|e| format!("Signatur unlesbar: {e}"))?;
    let mut v = key
        .verify_stream(&sig)
        .map_err(|e| format!("Signatur passt nicht zum Schlüssel: {e}"))?;
    let mut f = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = f
            .read(&mut buf)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        if n == 0 {
            break;
        }
        v.update(&buf[..n]);
    }
    v.finalize()
        .map_err(|e| format!("Signatur ungültig für {}: {e}", file_name(path)))
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

pub fn sha256_file(path: &Path) -> Result<String, String> {
    let mut f = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = f
            .read(&mut buf)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// `manifest.json` einer Release.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Manifest {
    pub version: String,
    /// Dateiname des Tarballs (`cassetto-<version>-aarch64.tar.zst`)
    pub tarball: String,
    pub sha256: String,
    pub size: u64,
    /// Ältere Updater dürfen diese Release nicht installieren
    pub min_updater_version: String,
    #[serde(default)]
    pub channel: Option<String>,
    #[serde(default)]
    pub prerelease: bool,
}

impl Manifest {
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let m: Self =
            serde_json::from_slice(bytes).map_err(|e| format!("manifest.json unlesbar: {e}"))?;
        cassetto_common::parse_version(&m.version)
            .map_err(|e| format!("manifest.json: Version {:?}: {e}", m.version))?;
        cassetto_common::parse_version(&m.min_updater_version).map_err(|e| {
            format!(
                "manifest.json: min_updater_version {:?}: {e}",
                m.min_updater_version
            )
        })?;
        let expected = format!("cassetto-{}-aarch64.tar.zst", m.version);
        if m.tarball != expected {
            return Err(format!(
                "manifest.json: Tarball heißt {:?}, erwartet {expected:?}",
                m.tarball
            ));
        }
        if m.sha256.len() != 64 || !m.sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("manifest.json: sha256 ist keine Prüfsumme".into());
        }
        Ok(m)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Feste Testdaten (nur Tests): `test.pub` aus einem Wegwerf-Schlüsselpaar
    /// (`minisign -G -W`, privater Teil verworfen), `data.txt.minisig` damit
    /// signiert (`minisign -S`). `other-same-id.pub` ist ein anderer Schlüssel
    /// mit künstlich gleicher Schlüssel-ID.
    const FIX: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");

    fn fixture(name: &str) -> std::path::PathBuf {
        Path::new(FIX).join(name)
    }

    fn read(name: &str) -> String {
        std::fs::read_to_string(fixture(name)).unwrap()
    }

    #[test]
    fn release_key_is_valid() {
        let _ = release_key();
    }

    #[test]
    fn valid_signature() {
        let key = load_key(&fixture("test.pub")).unwrap();
        verify_file(&key, &fixture("data.txt"), &read("data.txt.minisig")).unwrap();
    }

    #[test]
    fn tampered_data_rejected() {
        let key = load_key(&fixture("test.pub")).unwrap();
        let tmp = std::env::temp_dir().join(format!("cassetto-tampered-{}", std::process::id()));
        let mut data = std::fs::read(fixture("data.txt")).unwrap();
        data[0] ^= 1;
        std::fs::write(&tmp, data).unwrap();
        let err = verify_file(&key, &tmp, &read("data.txt.minisig")).unwrap_err();
        assert!(err.contains("ungültig"), "{err}");
        std::fs::remove_file(tmp).unwrap();
    }

    #[test]
    fn wrong_key_rejected() {
        // Der echte Release-Schlüssel hat eine andere Schlüssel-ID
        let err = verify_file(
            &release_key(),
            &fixture("data.txt"),
            &read("data.txt.minisig"),
        )
        .unwrap_err();
        assert!(err.contains("Schlüssel"), "{err}");
        // Anderer Schlüssel mit (erzwungen) gleicher ID: Signatur ungültig
        let other = load_key(&fixture("other-same-id.pub")).unwrap();
        let err = verify_file(&other, &fixture("data.txt"), &read("data.txt.minisig")).unwrap_err();
        assert!(err.contains("ungültig"), "{err}");
    }

    #[test]
    fn garbage_signature_rejected() {
        let key = load_key(&fixture("test.pub")).unwrap();
        assert!(verify_file(&key, &fixture("data.txt"), "nonsense").is_err());
    }

    #[test]
    fn sha256_known_value() {
        let tmp = std::env::temp_dir().join(format!("cassetto-sha-{}", std::process::id()));
        std::fs::write(&tmp, b"abc").unwrap();
        assert_eq!(
            sha256_file(&tmp).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        std::fs::remove_file(tmp).unwrap();
    }

    #[test]
    fn manifest_checks() {
        let ok = br#"{"version":"0.1.1","tarball":"cassetto-0.1.1-aarch64.tar.zst",
            "sha256":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            "size":3,"min_updater_version":"0.1.0","channel":"stable","prerelease":false}"#;
        let m = Manifest::parse(ok).unwrap();
        assert_eq!(m.version, "0.1.1");
        let bad_name = String::from_utf8_lossy(ok).replace("cassetto-0.1.1-", "cassetto-0.1.0-");
        assert!(Manifest::parse(bad_name.as_bytes()).is_err());
        let bad_sha = String::from_utf8_lossy(ok).replace("ba78", "zz78");
        assert!(Manifest::parse(bad_sha.as_bytes()).is_err());
    }
}
