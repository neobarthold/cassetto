//! Gemeinsames für cassetto-core und cassetto-updater: Version, Pfade auf dem Gerät,
//! Status-Dateien des Updaters.
//!
//! Absichtlich klein und ohne Slint/Netzwerk, damit der Updater nicht von der
//! App abhängt.

pub mod paths;
pub mod status;

use std::io::Write;
use std::path::Path;

pub use semver::Version;

/// Version der Programmdatei, die dieses Makro aufruft: `CASSETTO_VERSION` beim
/// Build (CI setzt sie aus dem Tag, ohne führendes `v`), sonst die Version aus
/// der Cargo.toml des aufrufenden Crates.
#[macro_export]
macro_rules! build_version {
    () => {
        match option_env!("CASSETTO_VERSION") {
            Some(v) if !v.is_empty() => v,
            _ => env!("CARGO_PKG_VERSION"),
        }
    };
}

/// Versionsangabe aus Tag oder Datei: führendes `v` und Leerraum werden
/// ignoriert (`v0.1.2` == `0.1.2`).
pub fn parse_version(s: &str) -> Result<Version, semver::Error> {
    let s = s.trim();
    Version::parse(s.strip_prefix('v').unwrap_or(s))
}

/// Datei atomar ersetzen: erst `<name>.tmp` schreiben und auf die Karte
/// bringen, dann umbenennen. Ein Stromausfall hinterlässt entweder die alte
/// oder die neue Datei, nie eine halbe.
pub fn write_atomic(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension(match path.extension() {
        Some(e) => format!("{}.tmp", e.to_string_lossy()),
        None => "tmp".into(),
    });
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, path)?;
    if let Some(dir) = path.parent()
        && let Ok(d) = std::fs::File::open(dir)
    {
        let _ = d.sync_all();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_with_and_without_v() {
        assert_eq!(parse_version("v0.1.2").unwrap(), Version::new(0, 1, 2));
        assert_eq!(parse_version(" 0.1.2\n").unwrap(), Version::new(0, 1, 2));
        assert!(parse_version("0.1").is_err());
    }

    #[test]
    fn version_order_semver() {
        let v = |s| parse_version(s).unwrap();
        assert!(v("0.1.10") > v("0.1.9"));
        assert!(v("0.2.0-beta.1") > v("0.1.9"));
        assert!(v("0.2.0-beta.1") < v("0.2.0"));
        assert!(v("0.2.0-beta.2") > v("0.2.0-beta.1"));
        assert!(v("1.0.0") > v("0.99.99"));
    }

    #[test]
    fn build_version_falls_back_to_cargo() {
        let v = build_version!();
        assert!(parse_version(v).is_ok(), "{v}");
    }

    #[test]
    fn write_atomic_replaces() {
        let dir = std::env::temp_dir().join(format!("cassetto-common-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("a.json");
        write_atomic(&p, b"1").unwrap();
        write_atomic(&p, b"22").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"22");
        assert!(!dir.join("a.json.tmp").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
