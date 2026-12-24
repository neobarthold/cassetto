//! Migrationen: nummerierte Systemschritte einer Release
//! (`migrations/NNNN-name.sh`), laufen als root mit bash.
//!
//! - Jede Migration muss mehrfach ausführbar sein (idempotent).
//! - Es laufen nur Migrationen mit einer Nummer größer als die zuletzt
//!   angewandte (`/var/lib/cassetto/migrations-applied`), aufsteigend.
//! - Scheitert eine, bricht das Update ab (kein Umschalten); die schon
//!   gelaufenen bleiben vermerkt.
//! - Braucht eine Migration einen Neustart (z. B. config.txt), legt sie die
//!   Datei `$CASSETTO_REBOOT_MARKER` an. Der Probestart beginnt dann erst nach
//!   dem Neustart.
//!
//! - Migrationen ändern nur das System, nie App-Daten (`/var/lib/cassetto/app`).
//!   Die stellt die App beim Start selbst um (docs/entwicklung.md, „Migrationen“).
//! - Nach jeder Migration `sync`, erst dann der Vermerk: Ein Stromausfall
//!   kann keine Migration als erledigt hinterlassen, deren Dateien leer sind.
//!
//! Umgebung: `CASSETTO_RELEASE_DIR`, `CASSETTO_VERSION`, `CASSETTO_REBOOT_MARKER`;
//! Arbeitsordner ist der Release-Ordner.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use cassetto_common::paths::Paths;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Migration {
    pub number: u32,
    /// Dateiname ohne `.sh`, z. B. `0001-base`
    pub name: String,
    pub path: PathBuf,
}

/// `NNNN-name.sh` → (Nummer, Name). Andere Dateien sind ein Fehler, damit
/// ein Tippfehler im Namen nicht still übersprungen wird.
pub fn parse_name(file: &str) -> Result<(u32, String), String> {
    let stem = file
        .strip_suffix(".sh")
        .ok_or_else(|| format!("Migration ohne .sh: {file}"))?;
    let (num, rest) = stem
        .split_once('-')
        .ok_or_else(|| format!("Migration ohne Nummer: {file}"))?;
    if num.len() != 4 || !num.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("Migration braucht 4 Ziffern vorne: {file}"));
    }
    if rest.is_empty()
        || !rest
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err(format!("Migrationsname nur a-z, 0-9, '-': {file}"));
    }
    let n: u32 = num.parse().map_err(|_| format!("Nummer: {file}"))?;
    if n == 0 {
        return Err(format!("Migration 0000 gibt es nicht: {file}"));
    }
    Ok((n, stem.to_owned()))
}

/// Alle Migrationen einer Release, aufsteigend.
pub fn list(release_dir: &Path) -> Result<Vec<Migration>, String> {
    let dir = release_dir.join("migrations");
    let rd = match std::fs::read_dir(&dir) {
        Ok(rd) => rd,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(format!("{}: {e}", dir.display())),
    };
    let mut out = Vec::new();
    for e in rd {
        let e = e.map_err(|e| e.to_string())?;
        let file = e.file_name().to_string_lossy().into_owned();
        let (number, name) = parse_name(&file)?;
        out.push(Migration {
            number,
            name,
            path: e.path(),
        });
    }
    out.sort_by_key(|m| m.number);
    if let Some(w) = out.windows(2).find(|w| w[0].number == w[1].number) {
        return Err(format!(
            "zwei Migrationen mit Nummer {:04}: {}, {}",
            w[0].number, w[0].name, w[1].name
        ));
    }
    Ok(out)
}

/// Höchste angewandte Nummer (0 = noch keine). Datei: eine Zeile je
/// Migration, `NNNN-name version zeit`.
pub fn last_applied(paths: &Paths) -> Result<u32, String> {
    let p = paths.migrations_applied();
    let s = match std::fs::read_to_string(&p) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(e) => return Err(format!("{}: {e}", p.display())),
    };
    Ok(s.lines()
        .filter_map(|l| l.split_whitespace().next())
        .filter_map(|n| parse_name(&format!("{n}.sh")).ok())
        .map(|(n, _)| n)
        .max()
        .unwrap_or(0))
}

pub fn pending(all: &[Migration], last: u32) -> Vec<&Migration> {
    all.iter().filter(|m| m.number > last).collect()
}

#[derive(Debug, Default)]
pub struct Outcome {
    pub ran: Vec<String>,
    /// Neustart-Marker liegt (von dieser oder einer früheren Migration in
    /// diesem Boot)
    pub reboot_required: bool,
}

/// Führt alle ausstehenden Migrationen der Release aus.
pub fn run_pending(
    paths: &Paths,
    release_dir: &Path,
    version: &str,
    now: u64,
) -> Result<Outcome, String> {
    let all = list(release_dir)?;
    let last = last_applied(paths)?;
    let mut out = Outcome::default();
    std::fs::create_dir_all(&paths.run_updater).map_err(|e| e.to_string())?;
    for m in pending(&all, last) {
        crate::log!("Migration {} …", m.name);
        let status = Command::new("/bin/bash")
            .arg(&m.path)
            .current_dir(release_dir)
            .env("CASSETTO_RELEASE_DIR", release_dir)
            .env("CASSETTO_VERSION", version)
            .env("CASSETTO_REBOOT_MARKER", paths.reboot_marker())
            .env_remove("CASSETTO_DATA_DIR")
            .status()
            .map_err(|e| format!("Migration {}: {e}", m.name))?;
        if !status.success() {
            return Err(format!("Migration {} fehlgeschlagen ({status})", m.name));
        }
        crate::fsutil::sync_all();
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(paths.migrations_applied())
            .map_err(|e| e.to_string())?;
        writeln!(f, "{} {version} {now}", m.name).map_err(|e| e.to_string())?;
        f.sync_all().map_err(|e| e.to_string())?;
        out.ran.push(m.name.clone());
    }
    out.reboot_required = paths.reboot_marker().exists();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cassetto-mig-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn names() {
        assert_eq!(parse_name("0001-base.sh").unwrap(), (1, "0001-base".into()));
        assert_eq!(parse_name("0012-wm8960-audio.sh").unwrap().0, 12);
        for bad in [
            "1-x.sh",
            "0001-.sh",
            "0001-Base.sh",
            "0001-base",
            "abcd-x.sh",
            "0000-x.sh",
        ] {
            assert!(parse_name(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn order_and_pending() {
        let rel = tmp("order");
        std::fs::create_dir_all(rel.join("migrations")).unwrap();
        for f in ["0010-c.sh", "0002-b.sh", "0001-a.sh"] {
            std::fs::write(rel.join("migrations").join(f), "true\n").unwrap();
        }
        let all = list(&rel).unwrap();
        let nums: Vec<_> = all.iter().map(|m| m.number).collect();
        assert_eq!(nums, vec![1, 2, 10]);
        let p: Vec<_> = pending(&all, 2).iter().map(|m| m.number).collect();
        assert_eq!(p, vec![10]);
        std::fs::write(rel.join("migrations/0002-dup.sh"), "true\n").unwrap();
        assert!(list(&rel).unwrap_err().contains("zwei"));
        std::fs::remove_dir_all(&rel).unwrap();
    }

    #[test]
    fn run_records_and_stops_on_failure() {
        let root = tmp("run");
        let paths = Paths::under(&root);
        std::fs::create_dir_all(&paths.data).unwrap();
        let rel = root.join("rel");
        std::fs::create_dir_all(rel.join("migrations")).unwrap();
        let log = root.join("log");
        let w = |f: &str, body: &str| std::fs::write(rel.join("migrations").join(f), body).unwrap();
        w("0001-a.sh", &format!("echo a >> {}\n", log.display()));
        w(
            "0002-b.sh",
            &format!(
                "echo b >> {}\ntouch \"$CASSETTO_REBOOT_MARKER\"\n",
                log.display()
            ),
        );
        w("0003-c.sh", "exit 3\n");
        w("0004-d.sh", &format!("echo d >> {}\n", log.display()));

        let err = run_pending(&paths, &rel, "0.1.0", 1).unwrap_err();
        assert!(err.contains("0003-c"), "{err}");
        assert_eq!(std::fs::read_to_string(&log).unwrap(), "a\nb\n");
        assert_eq!(last_applied(&paths).unwrap(), 2);

        // Reparierte Release: nur 3 und 4 laufen, Neustart-Marker gesehen
        w("0003-c.sh", "true\n");
        let out = run_pending(&paths, &rel, "0.1.1", 2).unwrap();
        assert_eq!(out.ran, vec!["0003-c", "0004-d"]);
        assert!(out.reboot_required);
        assert_eq!(std::fs::read_to_string(&log).unwrap(), "a\nb\nd\n");
        assert_eq!(last_applied(&paths).unwrap(), 4);

        // Nochmal: nichts zu tun
        assert!(
            run_pending(&paths, &rel, "0.1.1", 3)
                .unwrap()
                .ran
                .is_empty()
        );
        std::fs::remove_dir_all(&root).unwrap();
    }
}
