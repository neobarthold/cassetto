//! Dateisystem-Helfer: Symlinks atomar umschalten, Ordner kopieren und
//! tauschen (Daten-Sicherung), entfernen, alles auf die Karte bringen.

use std::path::Path;

/// Alles Geschriebene auf die Karte bringen (`sync(2)`, alle Dateisysteme,
/// auch `/boot/firmware`).
///
/// ext4 schreibt neue Dateien mit delalloc erst nach bis zu ~30 s. Der
/// Updater macht `current`, `update-state.json` und `migrations-applied`
/// dagegen sofort per fsync dauerhaft. Ohne `sync` dazwischen hinterlässt ein
/// Stromausfall in diesem Fenster Units und Programme mit Länge 0, auf die
/// schon ein Symlink zeigt (systemd behandelt leere Units als maskiert).
/// Regel: Vor jedem Schritt, der sich auf frisch geschriebene Dateien
/// verlässt, `sync_all()`.
pub fn sync_all() {
    // SAFETY: sync(2) hat keine Vorbedingungen und kann nicht scheitern
    unsafe { libc::sync() };
}

/// fsync auf einen Ordner (macht Einträge darin – rename, neue Datei – dauerhaft).
pub fn sync_dir(dir: &Path) {
    if let Ok(d) = std::fs::File::open(dir) {
        let _ = d.sync_all();
    }
}

/// `link` zeigt danach auf `target` (relativ angegeben, z. B.
/// `releases/0.1.1`). Neuer Link unter Hilfsnamen, dann `rename` darüber:
/// Zu jedem Zeitpunkt zeigt `link` auf die alte oder die neue Version.
pub fn switch_symlink(link: &Path, target: &Path) -> Result<(), String> {
    let tmp = link.with_file_name(format!(
        ".{}.new",
        link.file_name().unwrap_or_default().to_string_lossy()
    ));
    let _ = std::fs::remove_file(&tmp);
    std::os::unix::fs::symlink(target, &tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, link).map_err(|e| format!("{}: {e}", link.display()))?;
    if let Some(dir) = link.parent() {
        sync_dir(dir);
    }
    Ok(())
}

/// Letzter Pfadteil des Link-Ziels (= Version), wenn `link` ein Symlink ist.
pub fn link_version(link: &Path) -> Option<String> {
    let t = std::fs::read_link(link).ok()?;
    Some(t.file_name()?.to_string_lossy().into_owned())
}

/// Datei, Symlink oder Ordner entfernen; fehlt er, ist das kein Fehler.
pub fn remove(p: &Path) -> Result<(), String> {
    let meta = match std::fs::symlink_metadata(p) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(format!("{}: {e}", p.display())),
    };
    let r = if meta.is_dir() {
        std::fs::remove_dir_all(p)
    } else {
        std::fs::remove_file(p)
    };
    r.map_err(|e| format!("{} entfernen: {e}", p.display()))
}

/// Gibt es `p` (auch als Symlink, der ins Leere zeigt)?
pub fn present(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok()
}

/// Nur für Tests: simulierter Stromausfall (Panic) oder Fehler an einer
/// benannten Stelle, je Test-Thread.
#[cfg(test)]
pub mod fault {
    use std::cell::Cell;
    thread_local! {
        /// An dieser Stelle „fällt der Strom aus“ (Panic, keine Aufräumarbeit)
        pub static CRASH_AT: Cell<Option<&'static str>> = const { Cell::new(None) };
        /// An dieser Stelle scheitert der Schritt mit einem Fehler
        pub static FAIL_AT: Cell<Option<&'static str>> = const { Cell::new(None) };
        /// `exchange` tut so, als könne das Dateisystem kein RENAME_EXCHANGE
        pub static NO_RENAME_EXCHANGE: Cell<bool> = const { Cell::new(false) };
    }
}

/// Testpunkt (siehe [`fault`]); im echten Programm wirkungslos.
#[inline]
pub fn checkpoint(name: &str) -> Result<(), String> {
    #[cfg(test)]
    {
        if fault::CRASH_AT.get() == Some(name) {
            panic!("simulierter Stromausfall bei {name}");
        }
        if fault::FAIL_AT.get() == Some(name) {
            return Err(format!("simulierter Fehler bei {name}"));
        }
    }
    let _ = name;
    Ok(())
}

/// Hilfsname für `b` beim Tausch über `rename` (`.<name>.old` daneben).
fn exchange_aside(b: &Path) -> std::path::PathBuf {
    b.with_file_name(format!(
        ".{}.old",
        b.file_name().unwrap_or_default().to_string_lossy()
    ))
}

/// Tauscht zwei vorhandene Ordner `a` und `b`.
///
/// Unter Linux atomar (`renameat2(RENAME_EXCHANGE)`): Nach einem Stromausfall
/// gibt es beide Namen, mit altem oder neuem Inhalt. Kann das Dateisystem das
/// nicht (`EINVAL`, `ENOSYS`, `EOPNOTSUPP`; ext4 auf dem Pi kann es) und auf
/// anderen Systemen (macOS, Tests): [`exchange_by_rename`]. Vor einem Tausch
/// muss der Aufrufer [`finish_exchange`] für dieselben Pfade aufrufen.
pub fn exchange(a: &Path, b: &Path) -> Result<(), String> {
    checkpoint("exchange")?;
    #[cfg(target_os = "linux")]
    {
        #[cfg(test)]
        let skip = fault::NO_RENAME_EXCHANGE.get();
        #[cfg(not(test))]
        let skip = false;
        if !skip {
            use std::os::unix::ffi::OsStrExt;
            let ca = std::ffi::CString::new(a.as_os_str().as_bytes()).map_err(|e| e.to_string())?;
            let cb = std::ffi::CString::new(b.as_os_str().as_bytes()).map_err(|e| e.to_string())?;
            // SAFETY: zwei gültige, nullterminierte Pfade
            let r = unsafe {
                libc::renameat2(
                    libc::AT_FDCWD,
                    ca.as_ptr(),
                    libc::AT_FDCWD,
                    cb.as_ptr(),
                    libc::RENAME_EXCHANGE,
                )
            };
            if r == 0 {
                for d in [a.parent(), b.parent()].into_iter().flatten() {
                    sync_dir(d);
                }
                return Ok(());
            }
            let e = std::io::Error::last_os_error();
            match e.raw_os_error() {
                Some(libc::EINVAL | libc::ENOSYS | libc::EOPNOTSUPP) => {
                    crate::log!(
                        "RENAME_EXCHANGE nicht unterstützt ({e}), tausche {} ⇄ {} über rename",
                        a.display(),
                        b.display()
                    );
                }
                _ => return Err(format!("{} ⇄ {}: {e}", a.display(), b.display())),
            }
        }
    }
    exchange_by_rename(a, b)
}

/// Tausch ohne RENAME_EXCHANGE: drei `rename` über den Hilfsnamen
/// `.<b>.old`, jedes mit fsync des Ordners. Zustände nach einem Stromausfall
/// (`A`, `B` = alter Inhalt von `a`, `b`):
///
/// ```text
///   0. a = A, b = B                         nichts geschehen
///   1. a = A, .b.old = B, b fehlt           (b → .b.old)
///   2. b = A, .b.old = B, a fehlt           (a → b)
///   3. a = B, b = A                         (.b.old → a) fertig
/// ```
///
/// Kein Inhalt geht verloren; [`finish_exchange`] führt 1 und 2 zu Ende.
pub fn exchange_by_rename(a: &Path, b: &Path) -> Result<(), String> {
    let aside = exchange_aside(b);
    if present(&aside) {
        return Err(format!(
            "{} gibt es schon (unterbrochener Tausch?)",
            aside.display()
        ));
    }
    let err = |e: std::io::Error| format!("{} ⇄ {}: {e}", a.display(), b.display());
    let sync_parent = |p: &Path| {
        if let Some(d) = p.parent() {
            sync_dir(d);
        }
    };
    std::fs::rename(b, &aside).map_err(err)?;
    sync_parent(b);
    checkpoint("exchange:1")?;
    if let Err(e) = std::fs::rename(a, b) {
        // zurück in Zustand 0
        let _ = std::fs::rename(&aside, b);
        sync_parent(b);
        return Err(err(e));
    }
    sync_parent(b);
    sync_parent(a);
    checkpoint("exchange:2")?;
    std::fs::rename(&aside, a).map_err(err)?;
    sync_parent(a);
    Ok(())
}

/// Führt einen unterbrochenen [`exchange_by_rename`] von `a` und `b` zu Ende
/// (Zustand 1 oder 2 → 3). Ohne Hilfsnamen: nichts zu tun.
pub fn finish_exchange(a: &Path, b: &Path) -> Result<(), String> {
    let aside = exchange_aside(b);
    if !present(&aside) {
        return Ok(());
    }
    let err = |e: std::io::Error| format!("Tausch {} ⇄ {} beenden: {e}", a.display(), b.display());
    if !present(b) {
        // Zustand 1
        std::fs::rename(a, b).map_err(err)?;
    } else if present(a) {
        return Err(format!(
            "{}, {} und {} gibt es alle: unklarer Zustand",
            a.display(),
            b.display(),
            aside.display()
        ));
    }
    // Zustand 2
    std::fs::rename(&aside, a).map_err(err)?;
    for d in [a.parent(), b.parent()].into_iter().flatten() {
        sync_dir(d);
    }
    Ok(())
}

/// Verschiebt `from` nach `to`. Gibt es `to` schon und sind beide Ordner,
/// wird jeder Eintrag einzeln verschoben, der in `to` fehlt (rekursiv);
/// Einträge, die es in `to` schon gibt, bleiben in `from` liegen.
pub fn move_missing(from: &Path, to: &Path) -> Result<(), String> {
    if !present(to) {
        return std::fs::rename(from, to).map_err(|e| format!("{}: {e}", from.display()));
    }
    let is_dir = |p: &Path| std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir());
    if !(is_dir(from) && is_dir(to)) {
        return Ok(());
    }
    for e in std::fs::read_dir(from).map_err(|e| format!("{}: {e}", from.display()))? {
        let e = e.map_err(|e| format!("{}: {e}", from.display()))?;
        move_missing(&e.path(), &to.join(e.file_name()))?;
    }
    Ok(())
}

/// Freier Platz (Bytes) für root im Dateisystem von `p`.
pub fn free_space(p: &Path) -> Result<u64, String> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(p.as_os_str().as_bytes()).map_err(|e| e.to_string())?;
    // SAFETY: statvfs ist ein POD-Struct, c ist ein gültiger Pfad
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut st) } != 0 {
        return Err(format!(
            "{}: {}",
            p.display(),
            std::io::Error::last_os_error()
        ));
    }
    #[allow(clippy::unnecessary_cast)] // Typen je Plattform verschieden
    Ok(st.f_bfree as u64 * st.f_frsize as u64)
}

/// Größe aller Dateien unter `p` (Bytes), ohne die Einträge der obersten Ebene
/// in `exclude`.
pub fn tree_size(p: &Path, exclude: &[&str]) -> Result<u64, String> {
    let meta = match std::fs::symlink_metadata(p) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(e) => return Err(format!("{}: {e}", p.display())),
    };
    if !meta.is_dir() {
        return Ok(meta.len());
    }
    let mut total = 0;
    for e in std::fs::read_dir(p).map_err(|e| format!("{}: {e}", p.display()))? {
        let e = e.map_err(|e| format!("{}: {e}", p.display()))?;
        if exclude.contains(&e.file_name().to_string_lossy().as_ref()) {
            continue;
        }
        total += tree_size(&e.path(), &[])?;
    }
    Ok(total)
}

/// Kopiert `src` nach `dst` (rekursiv), mit Rechten, Besitzer (wenn root) und
/// Symlinks. `dst` darf noch nicht existieren. Einträge der obersten Ebene in
/// `exclude` werden ausgelassen.
pub fn copy_tree(src: &Path, dst: &Path, exclude: &[&str]) -> Result<(), String> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
    let err = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    let meta = std::fs::symlink_metadata(src).map_err(|e| err(src, e))?;
    let ft = meta.file_type();
    if ft.is_symlink() {
        let t = std::fs::read_link(src).map_err(|e| err(src, e))?;
        std::os::unix::fs::symlink(t, dst).map_err(|e| err(dst, e))?;
    } else if ft.is_dir() {
        // Erst nur für root (700), die eigentlichen Rechte am Ende: Während
        // des Kopierens liest niemand die halbe Sicherung mit
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(dst)
            .map_err(|e| err(dst, e))?;
        for e in std::fs::read_dir(src).map_err(|e| err(src, e))? {
            let e = e.map_err(|e| err(src, e))?;
            if exclude.contains(&e.file_name().to_string_lossy().as_ref()) {
                continue;
            }
            copy_tree(&e.path(), &dst.join(e.file_name()), &[])?;
        }
        std::fs::set_permissions(dst, std::fs::Permissions::from_mode(meta.mode() & 0o7777))
            .map_err(|e| err(dst, e))?;
    } else if ft.is_file() {
        std::fs::copy(src, dst).map_err(|e| err(dst, e))?;
        std::fs::set_permissions(dst, std::fs::Permissions::from_mode(meta.mode() & 0o7777))
            .map_err(|e| err(dst, e))?;
    } else {
        // Sockets, FIFOs, Geräte: gehören nicht in App-Daten
        return Ok(());
    }
    // Besitzer übernehmen; klappt nur als root, in Tests egal
    let _ = std::os::unix::fs::lchown(dst, Some(meta.uid()), Some(meta.gid()));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symlink_switch_and_copy() {
        let d = std::env::temp_dir().join(format!("cassetto-fs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("releases/0.1.0")).unwrap();
        std::fs::create_dir_all(d.join("releases/0.1.1")).unwrap();
        let link = d.join("current");
        switch_symlink(&link, Path::new("releases/0.1.0")).unwrap();
        assert_eq!(link_version(&link).as_deref(), Some("0.1.0"));
        switch_symlink(&link, Path::new("releases/0.1.1")).unwrap();
        assert_eq!(link_version(&link).as_deref(), Some("0.1.1"));
        assert!(link.join(".").is_dir());

        std::fs::create_dir_all(d.join("src/sub")).unwrap();
        std::fs::create_dir_all(d.join("src/covers")).unwrap();
        std::fs::write(d.join("src/sub/f"), b"x").unwrap();
        std::fs::write(d.join("src/covers/big"), [0u8; 100]).unwrap();
        std::os::unix::fs::symlink("sub/f", d.join("src/l")).unwrap();
        assert_eq!(tree_size(&d.join("src"), &[]).unwrap(), 101 + 5);
        assert_eq!(tree_size(&d.join("src"), &["covers"]).unwrap(), 1 + 5);
        copy_tree(&d.join("src"), &d.join("dst"), &["covers"]).unwrap();
        assert_eq!(std::fs::read(d.join("dst/sub/f")).unwrap(), b"x");
        assert_eq!(std::fs::read(d.join("dst/l")).unwrap(), b"x");
        assert!(!d.join("dst/covers").exists());

        // tauschen
        exchange(&d.join("src"), &d.join("dst")).unwrap();
        assert!(d.join("dst/covers").exists());
        assert!(!d.join("src/covers").exists());

        assert!(free_space(&d).unwrap() > 0);
        sync_all();
        remove(&d.join("dst")).unwrap();
        remove(&d.join("dst")).unwrap();
        std::fs::remove_dir_all(&d).unwrap();
    }

    fn two_dirs(name: &str) -> (std::path::PathBuf, std::path::PathBuf, std::path::PathBuf) {
        let d = std::env::temp_dir().join(format!("cassetto-fsx-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (a, b) = (d.join("a"), d.join("b"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        std::fs::write(a.join("f"), b"A").unwrap();
        std::fs::write(b.join("f"), b"B").unwrap();
        (d, a, b)
    }

    fn content(p: &Path) -> String {
        std::fs::read_to_string(p.join("f")).unwrap()
    }

    #[test]
    fn exchange_without_rename_exchange() {
        // Fallback, wenn das Dateisystem kein RENAME_EXCHANGE kann
        fault::NO_RENAME_EXCHANGE.set(true);
        let (d, a, b) = two_dirs("fallback");
        exchange(&a, &b).unwrap();
        assert_eq!((content(&a), content(&b)), ("B".into(), "A".into()));
        assert!(!present(&exchange_aside(&b)));
        // ohne unterbrochenen Tausch macht finish_exchange nichts
        finish_exchange(&a, &b).unwrap();
        assert_eq!((content(&a), content(&b)), ("B".into(), "A".into()));
        fault::NO_RENAME_EXCHANGE.set(false);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn exchange_by_rename_interrupted_anywhere_completes() {
        for point in ["exchange:1", "exchange:2"] {
            let (d, a, b) = two_dirs(point.trim_start_matches("exchange:"));
            fault::CRASH_AT.set(Some(point));
            let r = std::panic::catch_unwind(|| exchange_by_rename(&a, &b));
            fault::CRASH_AT.set(None);
            assert!(r.is_err(), "{point}: Stromausfall simuliert");
            // nichts verloren: beide Inhalte sind irgendwo
            assert!(present(&exchange_aside(&b)));
            // neuer Tausch verweigert, bis der alte beendet ist
            assert!(exchange_by_rename(&a, &b).is_err());
            finish_exchange(&a, &b).unwrap();
            assert_eq!(
                (content(&a), content(&b)),
                ("B".into(), "A".into()),
                "{point}"
            );
            assert!(!present(&exchange_aside(&b)));
            std::fs::remove_dir_all(d).unwrap();
        }
    }

    #[test]
    fn exchange_error_before_any_rename_changes_nothing() {
        let (d, a, b) = two_dirs("err");
        fault::FAIL_AT.set(Some("exchange"));
        assert!(exchange(&a, &b).is_err());
        fault::FAIL_AT.set(None);
        assert_eq!((content(&a), content(&b)), ("A".into(), "B".into()));
        // a fehlt: Tausch scheitert, b bleibt, wo es war
        std::fs::remove_dir_all(&a).unwrap();
        assert!(exchange_by_rename(&a, &b).is_err());
        assert_eq!(content(&b), "B");
        assert!(!present(&exchange_aside(&b)));
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn move_missing_merges() {
        let d = std::env::temp_dir().join(format!("cassetto-fsm-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("from/sub")).unwrap();
        std::fs::create_dir_all(d.join("to/sub")).unwrap();
        std::fs::write(d.join("from/a"), b"neu").unwrap();
        std::fs::write(d.join("from/sub/b"), b"b").unwrap();
        std::fs::write(d.join("from/dup"), b"alt").unwrap();
        std::fs::write(d.join("to/dup"), b"bleibt").unwrap();
        move_missing(&d.join("from"), &d.join("to")).unwrap();
        assert_eq!(std::fs::read(d.join("to/a")).unwrap(), b"neu");
        assert_eq!(std::fs::read(d.join("to/sub/b")).unwrap(), b"b");
        assert_eq!(std::fs::read(d.join("to/dup")).unwrap(), b"bleibt");
        // ganz fehlendes Ziel: einfach umbenannt
        move_missing(&d.join("to"), &d.join("neu")).unwrap();
        assert!(d.join("neu/sub/b").exists());
        std::fs::remove_dir_all(d).unwrap();
    }
}
