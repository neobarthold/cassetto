//! Release-Tarball (`tar.zst`) sicher entpacken.
//!
//! Erlaubt sind nur Ordner und normale Dateien mit relativen Pfaden ohne `..`.
//! Alles andere (absolute Pfade, `..`, Symlinks, Hardlinks, Geräte) lässt das
//! ganze Update scheitern, bevor irgendetwas geschrieben wird.

use std::path::{Component, Path, PathBuf};

/// Obergrenze für den entpackten Inhalt (Programmdateien ≈ 15 MB).
pub const MAX_UNPACKED: u64 = 512 * 1024 * 1024;

fn open(tarball: &Path) -> Result<tar::Archive<impl std::io::Read>, String> {
    let f = std::fs::File::open(tarball).map_err(|e| format!("{}: {e}", tarball.display()))?;
    let dec = ruzstd::decoding::StreamingDecoder::new(std::io::BufReader::new(f))
        .map_err(|e| format!("Tarball ist kein zstd: {e}"))?;
    Ok(tar::Archive::new(dec))
}

/// Prüft einen Pfad aus dem Tarball; `None` für `.`.
pub fn safe_path(p: &Path) -> Result<Option<PathBuf>, String> {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::Normal(n) => out.push(n),
            Component::CurDir => {}
            _ => return Err(format!("unsicherer Pfad im Tarball: {}", p.display())),
        }
    }
    Ok(if out.as_os_str().is_empty() {
        None
    } else {
        Some(out)
    })
}

/// Erster Durchgang: alle Einträge prüfen, nichts schreiben.
fn check(tarball: &Path, max: u64) -> Result<(), String> {
    let mut ar = open(tarball)?;
    let mut total = 0u64;
    for entry in ar.entries().map_err(|e| format!("Tarball: {e}"))? {
        let entry = entry.map_err(|e| format!("Tarball: {e}"))?;
        let path = entry.path().map_err(|e| format!("Tarball: {e}"))?;
        safe_path(&path)?;
        let kind = entry.header().entry_type();
        if !(kind.is_file() || kind.is_dir()) {
            return Err(format!(
                "nicht erlaubter Eintrag im Tarball ({kind:?}): {}",
                path.display()
            ));
        }
        total += entry.size();
        if total > max {
            return Err(format!("Tarball entpackt größer als {max} Bytes"));
        }
    }
    Ok(())
}

/// Entpackt `tarball` nach `dest` (wird angelegt, muss leer sein). Bringt
/// danach alles auf die Karte (`sync`), bevor der Aufrufer `dest` umbenennt
/// oder sich darauf verlässt.
pub fn extract(tarball: &Path, dest: &Path, max: u64) -> Result<(), String> {
    check(tarball, max)?;
    std::fs::create_dir_all(dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    let mut ar = open(tarball)?;
    ar.set_preserve_permissions(true);
    ar.set_preserve_ownerships(false);
    ar.set_overwrite(false);
    for entry in ar.entries().map_err(|e| format!("Tarball: {e}"))? {
        let mut entry = entry.map_err(|e| format!("Tarball: {e}"))?;
        let path = entry
            .path()
            .map_err(|e| format!("Tarball: {e}"))?
            .into_owned();
        let Some(rel) = safe_path(&path)? else {
            continue;
        };
        let target = dest.join(&rel);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        entry
            .unpack(&target)
            .map_err(|e| format!("Entpacken {}: {e}", rel.display()))?;
    }
    crate::fsutil::sync_all();
    Ok(())
}

/// Prüft eine entpackte Release: `VERSION` passt, beide Programme da.
pub fn validate_release(dir: &Path, version: &str) -> Result<(), String> {
    let v = std::fs::read_to_string(dir.join("VERSION"))
        .map_err(|e| format!("VERSION fehlt in der Release: {e}"))?;
    if v.trim() != version {
        return Err(format!(
            "VERSION in der Release ist {:?}, erwartet {version}",
            v.trim()
        ));
    }
    for bin in ["bin/cassetto-core", "bin/cassetto-updater"] {
        let p = dir.join(bin);
        let meta = std::fs::metadata(&p).map_err(|_| format!("{bin} fehlt in der Release"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if meta.permissions().mode() & 0o111 == 0 {
                return Err(format!("{bin} ist nicht ausführbar"));
            }
        }
        #[cfg(not(unix))]
        let _ = meta;
    }
    Ok(())
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Baut einen tar.zst im Speicher. `ruzstd` kann auch komprimieren
    /// (unkomprimierte Blöcke reichen für Tests).
    pub fn make_tar_zst(entries: &[(&str, &[u8], u32)], raw_names: bool) -> Vec<u8> {
        let mut b = tar::Builder::new(Vec::new());
        for (name, data, mode) in entries {
            let mut h = tar::Header::new_gnu();
            h.set_size(data.len() as u64);
            h.set_mode(*mode);
            h.set_entry_type(if name.ends_with('/') {
                tar::EntryType::Directory
            } else {
                tar::EntryType::Regular
            });
            if raw_names {
                // Pfad ungeprüft in den Header schreiben (tar::Builder
                // lehnt ".." selbst ab)
                let gnu = h.as_gnu_mut().unwrap();
                gnu.name[..name.len()].copy_from_slice(name.as_bytes());
                h.set_cksum();
                b.append(&h, *data).unwrap();
            } else {
                h.set_cksum();
                b.append_data(&mut h, name, *data).unwrap();
            }
        }
        let tar = b.into_inner().unwrap();
        ruzstd::encoding::compress_to_vec(
            &tar[..],
            ruzstd::encoding::CompressionLevel::Uncompressed,
        )
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cassetto-ar-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn safe_paths() {
        assert_eq!(
            safe_path(Path::new("./bin/x")).unwrap(),
            Some(PathBuf::from("bin/x"))
        );
        assert_eq!(safe_path(Path::new("./")).unwrap(), None);
        assert!(safe_path(Path::new("../etc/passwd")).is_err());
        assert!(safe_path(Path::new("bin/../../x")).is_err());
        assert!(safe_path(Path::new("/etc/passwd")).is_err());
    }

    #[test]
    fn extract_good_release() {
        let d = tmp("good");
        let tz = d.join("r.tar.zst");
        std::fs::write(
            &tz,
            make_tar_zst(
                &[
                    ("./", b"", 0o755),
                    ("./bin/", b"", 0o755),
                    ("./bin/cassetto-core", b"core", 0o755),
                    ("./bin/cassetto-updater", b"upd", 0o755),
                    ("./VERSION", b"0.1.1\n", 0o644),
                ],
                false,
            ),
        )
        .unwrap();
        let out = d.join("out");
        extract(&tz, &out, MAX_UNPACKED).unwrap();
        assert_eq!(
            std::fs::read(out.join("bin/cassetto-core")).unwrap(),
            b"core"
        );
        validate_release(&out, "0.1.1").unwrap();
        assert!(validate_release(&out, "0.1.2").is_err());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn dotdot_rejected_before_writing() {
        let d = tmp("dotdot");
        let tz = d.join("r.tar.zst");
        std::fs::write(
            &tz,
            make_tar_zst(
                &[("ok.txt", b"1", 0o644), ("../evil.txt", b"x", 0o644)],
                true,
            ),
        )
        .unwrap();
        let out = d.join("out");
        let err = extract(&tz, &out, MAX_UNPACKED).unwrap_err();
        assert!(err.contains("unsicher"), "{err}");
        assert!(!out.join("ok.txt").exists(), "nichts darf geschrieben sein");
        assert!(!d.join("evil.txt").exists());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn absolute_rejected() {
        let d = tmp("abs");
        let tz = d.join("r.tar.zst");
        std::fs::write(&tz, make_tar_zst(&[("/tmp/evil", b"x", 0o644)], true)).unwrap();
        assert!(extract(&tz, &d.join("out"), MAX_UNPACKED).is_err());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn symlink_rejected() {
        let d = tmp("sym");
        let mut b = tar::Builder::new(Vec::new());
        let mut h = tar::Header::new_gnu();
        h.set_entry_type(tar::EntryType::Symlink);
        h.set_size(0);
        b.append_link(&mut h, "bin", "/etc").unwrap();
        let tz = d.join("r.tar.zst");
        std::fs::write(
            &tz,
            ruzstd::encoding::compress_to_vec(
                &b.into_inner().unwrap()[..],
                ruzstd::encoding::CompressionLevel::Uncompressed,
            ),
        )
        .unwrap();
        let err = extract(&tz, &d.join("out"), MAX_UNPACKED).unwrap_err();
        assert!(err.contains("nicht erlaubt"), "{err}");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn size_limit() {
        let d = tmp("size");
        let tz = d.join("r.tar.zst");
        std::fs::write(&tz, make_tar_zst(&[("big", &[0u8; 2000], 0o644)], false)).unwrap();
        assert!(extract(&tz, &d.join("out"), 1000).is_err());
        std::fs::remove_dir_all(&d).unwrap();
    }
}
