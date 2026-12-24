//! Spotify Soloist auf dem Cassetto (Phase 5): Programmdatei laden, prüfen,
//! erneuern.
//!
//! ```text
//! cassetto-updater soloist-refresh [--force]   als Benutzer soloist (cassetto-soloist-refresh.service,
//!                                           cassetto-soloist.sh beim ersten Start / nach Exit 10)
//! ```
//!
//! Spotify erlaubt nicht, Soloist weiterzugeben (nicht in der Release), und
//! jeder Build läuft 90 Tage nach dem Bauen ab (Exit-Code 10). Deshalb lädt
//! der Cassetto ihn selbst von `soloist-builds.spotifycdn.com` (nur HTTPS), prüft
//! ihn (`--version` läuft – im Sandkasten des aufrufenden Dienstes –, nennt
//! eine Bauzeit, ist nicht schon abgelaufen, wurde nicht schon einmal
//! zurückgenommen) und tauscht ihn atomar aus (umbenennen im selben Ordner: ein
//! laufender Dienst behält seine alte Datei bis zum Neustart, ein Stromausfall
//! hinterlässt nie eine halbe). Erneuert wird ab 45 Tagen Alter – so bleiben
//! einem Gerät, das wochenlang offline war, noch 45 Tage Luft.
//!
//! Rückweg: Die vorige Datei bleibt als `bin/soloist.prev`, die Bauzeit des
//! neuen Builds steht in `state/pending-build`. `cassetto-soloist.sh` startet den
//! neuen Build, sobald nichts spielt (`state/restart-needed`), und prüft ihn
//! (Probestart: `ctl status` antwortet binnen 60 s, kein wiederholter Absturz).
//! Scheitert das, setzt das Skript `soloist.prev` zurück und trägt die Bauzeit
//! in `state/bad-builds` ein; dieser Build wird nie wieder automatisch
//! eingesetzt.
//!
//! `--force` (nach Exit 10) lädt höchstens alle 6 h wirklich neu
//! (`state/force-at`); dazwischen gilt die normale Altersregel. Mit
//! `--expired` (nur `cassetto-soloist.sh` nach Exit 10) meldet der Status ohne
//! neuen Build „abgelaufen“ statt „aktuell“.
//!
//! Ergebnis jeder Prüfung: `state/status.json` (für die Eltern-App, „Gerät“).
//! Ohne Schlüssel (`/etc/cassetto/soloist-key`) passiert nichts.

use std::io::Read;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use cassetto_common::paths::Paths;
use cassetto_common::status::{
    STATUS_LIMIT, SoloistResult, SoloistStatus, read_json_limited, write_json,
};

use crate::log;

pub const DOWNLOAD_URL: &str = "https://soloist-builds.spotifycdn.com/soloist_release_arm64.tar.gz";
/// Builds laufen so viele Tage nach dem Bauen ab (Spotify)
pub const EXPIRES_AFTER_DAYS: u64 = 90;
/// ab diesem Alter wird erneuert
pub const RENEW_AFTER_DAYS: u64 = 45;
/// Archiv (heute ≈ 13 MB)
const ARCHIVE_LIMIT: u64 = 200 * 1024 * 1024;
/// Programmdatei im Archiv (heute ≈ 34 MB)
const BINARY_LIMIT: u64 = 400 * 1024 * 1024;
const DAY: u64 = 86_400;
/// `--force` höchstens so oft (Sekunden)
pub const FORCE_EVERY: u64 = 6 * 3600;

/// Was die Erneuerung von außen braucht (Tests: Attrappe).
pub trait Env {
    fn now(&self) -> u64;
    /// `url` nach `dest` laden (höchstens `limit` Bytes).
    fn download(&self, url: &str, dest: &Path, limit: u64) -> Result<(), String>;
    /// `<binary> --version` (stdout); Fehler, wenn es nicht läuft.
    fn version_of(&self, binary: &Path) -> Result<String, String>;
}

#[derive(Debug, Clone)]
pub struct Options {
    pub force: bool,
    /// Soloist hat seinen Build abgelehnt (Exit 10): ohne neuen Build den
    /// Status „abgelaufen“ melden (siehe `expired_status`)
    pub expired: bool,
    /// gar nicht laden (gedrosseltes `--force`): nur die vorhandene Datei prüfen
    pub no_download: bool,
    pub url: String,
    pub renew_after_days: u64,
    pub expires_after_days: u64,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            force: false,
            expired: false,
            no_download: false,
            url: DOWNLOAD_URL.into(),
            renew_after_days: RENEW_AFTER_DAYS,
            expires_after_days: EXPIRES_AFTER_DAYS,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// vorhandene Datei ist jung genug
    Current { version: String, build: u64 },
    /// neue Datei eingesetzt
    Renewed { version: String, build: u64 },
    /// kein Schlüssel: Soloist ist nicht eingerichtet
    NoKey,
    /// gescheitert; `current` = die weiter benutzte alte Datei (falls brauchbar)
    Failed {
        message: String,
        current: Option<(String, u64)>,
    },
}

/// Bauzeit aus `soloist --version`, z. B.
/// `soloist 1.4.0.5 build 1795413686 (20261123) (gcedbef4d51) (linux/aarch64)`.
pub fn parse_build_time(version: &str) -> Option<u64> {
    let mut words = version.split_whitespace();
    while let Some(w) = words.next() {
        if w == "build" {
            let n = words.next()?;
            if n.len() >= 9 && n.bytes().all(|b| b.is_ascii_digit()) {
                return n.parse().ok();
            }
            return None;
        }
    }
    None
}

/// erste Zeile mit „build“ (die Versionszeile)
fn version_line(out: &str) -> String {
    out.lines()
        .find(|l| l.contains(" build "))
        .or_else(|| out.lines().next())
        .unwrap_or("")
        .trim()
        .to_owned()
}

pub fn age_days(build: u64, now: u64) -> u64 {
    now.saturating_sub(build) / DAY
}

/// Version und Bauzeit einer Programmdatei (läuft sie nicht: Fehler).
fn inspect(env: &dyn Env, bin: &Path) -> Result<(String, u64), String> {
    let out = env.version_of(bin)?;
    let line = version_line(&out);
    let build = parse_build_time(&line).ok_or_else(|| format!("keine Bauzeit in „{line}“"))?;
    Ok((line, build))
}

/// Nur die Datei `soloist` aus dem Archiv (tar.gz) nach `dest` holen.
/// Andere Einträge (Changelog, Lizenzen) werden übersprungen; Links,
/// Geräte, absolute Pfade oder `..` werden nie angelegt.
pub fn extract_binary(archive: &Path, dest: &Path) -> Result<u64, String> {
    let f = std::fs::File::open(archive).map_err(|e| format!("{}: {e}", archive.display()))?;
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(f));
    let entries = tar.entries().map_err(|e| format!("Archiv: {e}"))?;
    for entry in entries {
        let mut entry = entry.map_err(|e| format!("Archiv: {e}"))?;
        let path = entry
            .path()
            .map_err(|e| format!("Archiv: {e}"))?
            .into_owned();
        let name = path.strip_prefix("./").unwrap_or(&path);
        if name != Path::new("soloist") {
            continue;
        }
        if !entry.header().entry_type().is_file() {
            return Err("„soloist“ im Archiv ist keine Datei".into());
        }
        if entry.size() > BINARY_LIMIT {
            return Err(format!("„soloist“ größer als {BINARY_LIMIT} Bytes"));
        }
        let mut out =
            std::fs::File::create(dest).map_err(|e| format!("{}: {e}", dest.display()))?;
        let n = std::io::copy(&mut (&mut entry).take(BINARY_LIMIT + 1), &mut out)
            .map_err(|e| format!("Entpacken: {e}"))?;
        if n > BINARY_LIMIT {
            return Err(format!("„soloist“ größer als {BINARY_LIMIT} Bytes"));
        }
        out.sync_all()
            .map_err(|e| format!("{}: {e}", dest.display()))?;
        set_mode(dest, 0o755)?;
        return Ok(n);
    }
    Err("kein Soloist-Archiv (Datei „soloist“ fehlt)".into())
}

fn set_mode(p: &Path, mode: u32) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(mode))
        .map_err(|e| format!("{}: {e}", p.display()))
}

fn sync_dir(dir: &Path) {
    if let Ok(d) = std::fs::File::open(dir) {
        let _ = d.sync_all();
    }
}

/// Neuer Build liegt bereit: Der Dienst startet ihn, sobald nichts spielt.
pub fn restart_marker(paths: &Paths) -> PathBuf {
    paths.soloist_state().join("restart-needed")
}

/// Bauzeit des neuen, noch nicht bestätigten Builds (Probestart im Dienst)
pub fn pending_marker(paths: &Paths) -> PathBuf {
    paths.soloist_state().join("pending-build")
}

/// Bauzeiten zurückgenommener Builds, eine je Zeile (schreibt der Dienst)
pub fn bad_builds_file(paths: &Paths) -> PathBuf {
    paths.soloist_state().join("bad-builds")
}

/// Zeitpunkt des letzten erzwungenen Downloads
fn force_marker(paths: &Paths) -> PathBuf {
    paths.soloist_state().join("force-at")
}

/// Zurückgenommene Builds (höchstens 64 KiB lesen; Unlesbares zählt nicht).
pub fn bad_builds(paths: &Paths) -> Vec<u64> {
    let Ok(f) = std::fs::File::open(bad_builds_file(paths)) else {
        return Vec::new();
    };
    let mut text = String::new();
    let _ = f.take(64 * 1024).read_to_string(&mut text);
    text.lines()
        .filter_map(|l| l.trim().parse::<u64>().ok())
        .collect()
}

/// Darf `--force` jetzt wirklich laden? (höchstens alle [`FORCE_EVERY`]
/// Sekunden; ein Zeitpunkt in der Zukunft – Uhr zurückgestellt – zählt nicht)
pub fn force_allowed(last: Option<u64>, now: u64) -> bool {
    match last {
        Some(t) if t <= now => now - t >= FORCE_EVERY,
        _ => true,
    }
}

/// Prüfen und bei Bedarf erneuern. Schreibt nichts außer in `bin/` und
/// `state/`.
pub fn refresh(env: &dyn Env, paths: &Paths, opts: &Options) -> Outcome {
    if !paths.soloist_key().exists() {
        return Outcome::NoKey;
    }
    let bin = paths.soloist_bin();
    let now = env.now();
    let current = if bin.exists() {
        match inspect(env, &bin) {
            Ok(v) => Some(v),
            Err(e) => {
                log!("Soloist: vorhandene Programmdatei unbrauchbar ({e}), lade neu");
                None
            }
        }
    } else {
        None
    };
    if let Some((version, build)) = &current {
        let age = age_days(*build, now);
        if !opts.force && age < opts.renew_after_days {
            return Outcome::Current {
                version: version.clone(),
                build: *build,
            };
        }
        log!("Soloist: Build {age} Tage alt, erneuere");
    }
    let usable = current
        .clone()
        .filter(|(_, b)| age_days(*b, now) < opts.expires_after_days);
    let fail = |message: String| Outcome::Failed {
        message,
        current: usable.clone(),
    };
    if opts.no_download {
        return match &usable {
            Some((version, build)) => Outcome::Current {
                version: version.clone(),
                build: *build,
            },
            None => fail(format!(
                "erzwungener Download höchstens alle {} h",
                FORCE_EVERY / 3600
            )),
        };
    }
    let tmp = paths.soloist_state().join("download");
    let _ = std::fs::remove_dir_all(&tmp);
    if let Err(e) = std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&tmp)
    {
        return fail(format!("{}: {e}", tmp.display()));
    }
    let bad = bad_builds(paths);
    let fetched = env
        .download(&opts.url, &tmp.join("soloist.tar.gz"), ARCHIVE_LIMIT)
        .map_err(|e| format!("Download gescheitert: {e}"))
        .and_then(|()| {
            // erzwungener Download hat stattgefunden: die nächsten 6 h nicht wieder
            if opts.force {
                let _ = std::fs::write(force_marker(paths), format!("{now}\n"));
            }
            check_download(env, &tmp, opts, now)
        });
    let out = match fetched {
        Ok((_, build)) if bad.contains(&build) => fail(format!(
            "Spotify bietet nur Build {build} an, der schon einmal nicht startete (zurückgenommen)"
        )),
        Ok((version, build)) => {
            if let Some((cv, cb)) = &usable
                && *cb >= build
            {
                // Spotify liefert nichts Neueres: die vorhandene bleibt
                log!("Soloist: geladener Build nicht neuer als der vorhandene, behalte ihn");
                Outcome::Current {
                    version: cv.clone(),
                    build: *cb,
                }
            } else {
                // Rückweg nur zu einem Build, der noch läuft
                let keep_prev = usable.is_some();
                match install(
                    &tmp.join("soloist"),
                    &bin,
                    keep_prev.then(|| paths.soloist_prev()),
                ) {
                    Ok(()) => {
                        if keep_prev {
                            let _ = std::fs::write(pending_marker(paths), format!("{build}\n"));
                        } else {
                            let _ = std::fs::remove_file(pending_marker(paths));
                        }
                        let _ = std::fs::write(restart_marker(paths), b"");
                        Outcome::Renewed { version, build }
                    }
                    Err(e) => fail(e),
                }
            }
        }
        Err(e) => fail(e),
    };
    let _ = std::fs::remove_dir_all(&tmp);
    out
}

/// Geladenes Archiv (`tmp/soloist.tar.gz`) entpacken und prüfen.
fn check_download(
    env: &dyn Env,
    tmp: &Path,
    opts: &Options,
    now: u64,
) -> Result<(String, u64), String> {
    let archive = tmp.join("soloist.tar.gz");
    let new = tmp.join("soloist");
    extract_binary(&archive, &new)?;
    let (version, build) =
        inspect(env, &new).map_err(|e| format!("geladene Programmdatei läuft nicht: {e}"))?;
    let age = age_days(build, now);
    if age >= opts.expires_after_days {
        return Err(format!(
            "geladener Build ist schon {age} Tage alt (abgelaufen)"
        ));
    }
    Ok((version, build))
}

/// `new` atomar als `bin` einsetzen (gleiches Dateisystem). Mit `prev`: die
/// bisherige Datei vorher dorthin (harter Link, ebenfalls atomar).
fn install(new: &Path, bin: &Path, prev: Option<PathBuf>) -> Result<(), String> {
    let dir = bin.parent().ok_or("kein Ordner für die Programmdatei")?;
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let staged = dir.join(".soloist.new");
    std::fs::copy(new, &staged).map_err(|e| format!("{}: {e}", staged.display()))?;
    std::fs::File::open(&staged)
        .and_then(|f| f.sync_all())
        .map_err(|e| format!("{}: {e}", staged.display()))?;
    set_mode(&staged, 0o755)?;
    if let Some(prev) = prev
        && bin.exists()
    {
        let tmp = dir.join(".soloist.prev.new");
        let _ = std::fs::remove_file(&tmp);
        std::fs::hard_link(bin, &tmp)
            .and_then(|_| std::fs::rename(&tmp, &prev))
            .map_err(|e| format!("{}: {e}", prev.display()))?;
    }
    std::fs::rename(&staged, bin).map_err(|e| format!("{}: {e}", bin.display()))?;
    sync_dir(dir);
    Ok(())
}

/// Status aus dem Ergebnis (übernimmt `renewed`/`last_ok` des vorigen).
pub fn status_for(prev: Option<&SoloistStatus>, now: u64, out: &Outcome) -> SoloistStatus {
    let renewed = prev.map_or(0, |p| p.renewed);
    let last_ok = prev.map_or(0, |p| p.last_ok);
    let days = |b: u64| age_days(b, now);
    match out {
        Outcome::Current { version, build } => SoloistStatus {
            time: now,
            result: SoloistResult::Ok,
            message: format!("Soloist aktuell (Build {} Tage alt)", days(*build)),
            version: Some(version.clone()),
            build_time: Some(*build),
            renewed,
            last_ok: now,
            retry_at: None,
        },
        Outcome::Renewed { version, build } => SoloistStatus {
            time: now,
            result: SoloistResult::Renewed,
            message: format!("Soloist erneuert (Build {} Tage alt)", days(*build)),
            version: Some(version.clone()),
            build_time: Some(*build),
            renewed: now,
            last_ok: now,
            retry_at: None,
        },
        Outcome::NoKey => SoloistStatus {
            time: now,
            result: SoloistResult::NoKey,
            message: "Kein Soloist-Schlüssel, Soloist nicht eingerichtet".into(),
            version: None,
            build_time: None,
            renewed,
            last_ok,
            retry_at: None,
        },
        Outcome::Failed { message, current } => SoloistStatus {
            time: now,
            result: SoloistResult::Failed,
            message: match current {
                Some((_, b)) => format!(
                    "Erneuerung gescheitert: {message}. Vorhandener Build ({} Tage alt) läuft weiter",
                    days(*b)
                ),
                None => format!("Soloist fehlt: {message}"),
            },
            version: current.as_ref().map(|(v, _)| v.clone()),
            build_time: current.as_ref().map(|(_, b)| *b),
            renewed,
            last_ok,
            retry_at: None,
        },
    }
}

/// Anfang der Meldung, wenn Soloist seinen Build ablehnt (Exit 10)
const EXPIRED: &str = "Spotify nimmt den Soloist-Build nicht mehr an (abgelaufen)";

/// Nach Exit 10 (`--expired`): Soloist hält seinen Build für abgelaufen,
/// auch wenn er nach unserer Rechnung noch läuft. Ohne neuen
/// Build also weder „aktuell“ noch „fehlt“ und nicht „läuft weiter“ melden,
/// sondern „abgelaufen“, den Grund und wann es weitergeht (`retry_at`, die
/// Uhrzeit zeigt die Eltern-App).
fn expired_status(
    prev: Option<&SoloistStatus>,
    st: SoloistStatus,
    out: &Outcome,
    throttled: bool,
    retry_at: Option<u64>,
) -> SoloistStatus {
    let message = match (throttled, out, prev) {
        // gedrosselt: nichts Neues versucht, letzten Grund behalten
        (true, _, Some(p)) if p.message.starts_with(EXPIRED) => p.message.clone(),
        (false, Outcome::Failed { message, .. }, _) => {
            format!("{EXPIRED}. Letzter Versuch: {message}. Neuer Versuch kommt automatisch")
        }
        (false, Outcome::Current { .. }, _) => {
            format!(
                "{EXPIRED}, Spotify bietet noch keinen neueren an. Neuer Versuch kommt automatisch"
            )
        }
        _ => format!("{EXPIRED}. Neuer Download kommt automatisch"),
    };
    SoloistStatus {
        result: SoloistResult::Failed,
        message,
        // „Current“ hätte last_ok auf jetzt gesetzt: war es aber nicht
        last_ok: prev.map_or(0, |p| p.last_ok),
        retry_at,
        ..st
    }
}

/// `flock` auf eine Datei im Heimatordner: nie zwei Erneuerungen
/// gleichzeitig (Timer und Dienststart nach Exit 10).
struct FileLock(#[allow(dead_code)] std::fs::File);

impl FileLock {
    fn wait(path: &Path) -> Result<Self, String> {
        use std::os::fd::AsRawFd;
        let f = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        // SAFETY: gültiger Dateideskriptor, solange `f` lebt
        if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX) } != 0 {
            return Err(format!(
                "{}: {}",
                path.display(),
                std::io::Error::last_os_error()
            ));
        }
        Ok(Self(f))
    }
}

/// `soloist-refresh`: prüfen/erneuern, Status schreiben. `Ok(true)` auch ohne
/// Schlüssel und wenn die alte Datei weiterläuft; `Ok(false)`, wenn danach
/// keine brauchbare Programmdatei da ist.
pub fn run_refresh(env: &dyn Env, paths: &Paths, opts: &Options) -> Result<bool, String> {
    let state = paths.soloist_state();
    if !state.is_dir() {
        return Err(format!(
            "{} fehlt (Migration 0008 legt ihn an)",
            state.display()
        ));
    }
    let _lock = FileLock::wait(&state.join("refresh.lock"))?;
    let now = env.now();
    let mut opts = opts.clone();
    let mut throttled = false;
    if opts.force {
        let last = std::fs::read_to_string(force_marker(paths))
            .ok()
            .and_then(|t| t.trim().parse().ok());
        if !force_allowed(last, now) {
            // Exit 10 in Schleife (z. B. Spotify liefert nur einen schon
            // abgelaufenen Build): nicht bei jedem Neustart laden
            log!(
                "Soloist: erzwungener Download höchstens alle {} h, lade jetzt nicht",
                FORCE_EVERY / 3600
            );
            opts.force = false;
            opts.no_download = true;
            throttled = true;
        }
    }
    let out = refresh(env, paths, &opts);
    let prev: Option<SoloistStatus> = read_json_limited(&paths.soloist_status(), STATUS_LIMIT)
        .ok()
        .flatten();
    let mut st = status_for(prev.as_ref(), now, &out);
    // „abgelaufen“ steht, und Soloist meldet das binnen eines Tages erneut
    // (in der Exit-10-Schleife höchstens alle 30 min); läuft er wieder,
    // darf die nächste normale Prüfung es nach einem Tag überschreiben
    let expired_shown = prev
        .as_ref()
        .is_some_and(|p| p.message.starts_with(EXPIRED) && now < p.time + DAY);
    let no_new_build = matches!(out, Outcome::Current { .. } | Outcome::Failed { .. });
    if opts.expired && no_new_build {
        // ab wann `--force` wieder lädt (Marker nur nach echtem Download)
        let retry_at = std::fs::read_to_string(force_marker(paths))
            .ok()
            .and_then(|t| t.trim().parse::<u64>().ok())
            .map(|t| t + FORCE_EVERY)
            .filter(|&t| t > now);
        st = expired_status(prev.as_ref(), st, &out, throttled, retry_at);
    } else if expired_shown
        && no_new_build
        && let Some(p) = prev.as_ref()
    {
        // nächtliche Prüfung ohne neuen Build, während Soloist noch auf einen
        // wartet: weder „aktuell“ noch „läuft weiter“ melden, Stand behalten
        st = p.clone();
    }
    log!("{}", st.message);
    if let Err(e) = write_json(&paths.soloist_status(), &st) {
        log!("Warnung: {}: {e}", paths.soloist_status().display());
    }
    Ok(!matches!(out, Outcome::Failed { current: None, .. }))
}

// ---------------------------------------------------------------- echt

pub struct RealEnv {
    agent: ureq::Agent,
}

impl RealEnv {
    pub fn new() -> Self {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .user_agent("cassetto-updater")
            // Programmdatei nur über HTTPS (auch nach Weiterleitungen)
            .https_only(true)
            .timeout_connect(Some(Duration::from_secs(20)))
            .timeout_per_read(Some(Duration::from_secs(60)))
            .timeout_global(Some(Duration::from_secs(10 * 60)))
            .build()
            .into();
        Self { agent }
    }
}

impl Env for RealEnv {
    fn now(&self) -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }

    fn download(&self, url: &str, dest: &Path, limit: u64) -> Result<(), String> {
        let mut resp = self.agent.get(url).call().map_err(|e| e.to_string())?;
        let status = resp.status().as_u16();
        if !(200..300).contains(&status) {
            return Err(format!("HTTP {status}"));
        }
        let reader = resp.body_mut().with_config().limit(limit + 1).reader();
        crate::source::copy_limited(reader, dest, limit)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    fn version_of(&self, binary: &Path) -> Result<String, String> {
        run_with_timeout(binary, &["--version"], Duration::from_secs(20))
    }
}

/// Programm mit Zeitlimit ausführen, stdout zurück (Exit ≠ 0: Fehler).
fn run_with_timeout(bin: &Path, args: &[&str], limit: Duration) -> Result<String, String> {
    use std::process::{Command, Stdio};
    let mut child = Command::new(bin)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("{}: {e}", bin.display()))?;
    let mut stdout = child.stdout.take().ok_or("kein stdout")?;
    let reader = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = (&mut stdout).take(64 * 1024).read_to_string(&mut s);
        s
    });
    let start = std::time::Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if start.elapsed() >= limit => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("{} antwortet nicht", bin.display()));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => return Err(e.to_string()),
        }
    };
    let out = reader.join().unwrap_or_default();
    if !status.success() {
        return Err(format!("{} endet mit {status}", bin.display()));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cassetto_common::status::read_json;
    use std::cell::RefCell;
    use std::collections::HashMap;

    const NOW: u64 = 1_795_413_686 + 3 * DAY;

    /// Attrappe: „Programmdateien“ sind Textdateien mit ihrer Versionszeile;
    /// `version_of` liest sie, der Download legt ein echtes tar.gz an.
    struct Fake {
        now: u64,
        /// Bauzeit des Builds auf dem „Server“; None = Download scheitert
        server_build: Option<u64>,
        /// Archiv ohne `soloist`
        bad_archive: bool,
        /// diese Dateien „laufen nicht“
        broken: RefCell<Vec<PathBuf>>,
        downloads: RefCell<u32>,
        runs: RefCell<HashMap<PathBuf, u32>>,
    }

    impl Fake {
        fn new(server_build: Option<u64>) -> Self {
            Self {
                now: NOW,
                server_build,
                bad_archive: false,
                broken: RefCell::new(vec![]),
                downloads: RefCell::new(0),
                runs: RefCell::new(HashMap::new()),
            }
        }
    }

    fn tgz(dest: &Path, files: &[(&str, &[u8])]) {
        let f = std::fs::File::create(dest).unwrap();
        let gz = flate2::write::GzEncoder::new(f, flate2::Compression::fast());
        let mut b = tar::Builder::new(gz);
        for (name, data) in files {
            let mut h = tar::Header::new_gnu();
            h.set_size(data.len() as u64);
            h.set_mode(0o555);
            h.set_cksum();
            b.append_data(&mut h, name, *data).unwrap();
        }
        b.into_inner().unwrap().finish().unwrap();
    }

    impl Env for Fake {
        fn now(&self) -> u64 {
            self.now
        }
        fn download(&self, _url: &str, dest: &Path, _limit: u64) -> Result<(), String> {
            *self.downloads.borrow_mut() += 1;
            let Some(b) = self.server_build else {
                return Err("keine Verbindung".into());
            };
            let bin = format!("soloist 1.4.0.5 build {b} (x) (linux/aarch64)\n");
            if self.bad_archive {
                tgz(dest, &[("README", b"x")]);
            } else {
                tgz(
                    dest,
                    &[("CHANGELOG.md", b"# c"), ("soloist", bin.as_bytes())],
                );
            }
            Ok(())
        }
        fn version_of(&self, binary: &Path) -> Result<String, String> {
            *self
                .runs
                .borrow_mut()
                .entry(binary.to_path_buf())
                .or_default() += 1;
            if self.broken.borrow().iter().any(|p| p == binary) {
                return Err("Exec format error".into());
            }
            std::fs::read_to_string(binary).map_err(|e| e.to_string())
        }
    }

    fn setup(name: &str, key: bool, installed_build: Option<u64>) -> (PathBuf, Paths) {
        let root =
            std::env::temp_dir().join(format!("cassetto-soloist-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let paths = Paths::under(&root);
        std::fs::create_dir_all(paths.soloist_home().join("bin")).unwrap();
        std::fs::create_dir_all(paths.soloist_state()).unwrap();
        std::fs::create_dir_all(&paths.etc).unwrap();
        if key {
            std::fs::write(paths.soloist_key(), "k\n").unwrap();
        }
        if let Some(b) = installed_build {
            std::fs::write(
                paths.soloist_bin(),
                format!("soloist 1.3.10 build {b} (y) (linux/aarch64)\n"),
            )
            .unwrap();
        }
        (root, paths)
    }

    fn installed(paths: &Paths) -> Option<u64> {
        parse_build_time(&std::fs::read_to_string(paths.soloist_bin()).ok()?)
    }

    #[test]
    fn parses_real_version_line() {
        let v = "soloist 1.4.0.5 build 1795413686 (20261123) (gcedbef4d51) (linux/aarch64)";
        assert_eq!(parse_build_time(v), Some(1_795_413_686));
        assert_eq!(parse_build_time("soloist 1.4.0.5"), None);
        assert_eq!(parse_build_time("build 12 x"), None);
        assert_eq!(
            version_line("2026-11-23 08:14: x\nsoloist 1.4 build 1795413686 (a)\n"),
            "soloist 1.4 build 1795413686 (a)"
        );
        assert_eq!(age_days(NOW - 45 * DAY - 1, NOW), 45);
    }

    #[test]
    fn without_key_nothing_happens() {
        let (root, paths) = setup("nokey", false, None);
        let env = Fake::new(Some(NOW));
        assert_eq!(refresh(&env, &paths, &Options::default()), Outcome::NoKey);
        assert_eq!(*env.downloads.borrow(), 0);
        assert!(!paths.soloist_bin().exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn missing_binary_is_fetched_checked_and_installed() {
        let (root, paths) = setup("fresh", true, None);
        let env = Fake::new(Some(NOW - DAY));
        let out = refresh(&env, &paths, &Options::default());
        assert!(
            matches!(out, Outcome::Renewed { build, .. } if build == NOW - DAY),
            "{out:?}"
        );
        assert_eq!(installed(&paths), Some(NOW - DAY));
        // nur die Programmdatei, ausführbar; Download-Ordner aufgeräumt
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(paths.soloist_bin())
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o755);
        assert!(!paths.soloist_state().join("download").exists());
        assert!(!paths.soloist_home().join("bin/.soloist.new").exists());
        assert!(restart_marker(&paths).exists());
        // die geladene Datei wurde vor dem Einsetzen ausgeführt
        let runs = env.runs.borrow();
        assert!(runs.keys().any(|p| p.ends_with("state/download/soloist")));
        // ohne vorige Datei: kein Rückweg, kein Probestart
        assert!(!paths.soloist_prev().exists());
        assert!(!pending_marker(&paths).exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn young_build_is_kept_old_build_renewed_at_45_days() {
        let (root, paths) = setup("young", true, Some(NOW - 44 * DAY));
        let env = Fake::new(Some(NOW - DAY));
        let out = refresh(&env, &paths, &Options::default());
        assert!(matches!(out, Outcome::Current { .. }), "{out:?}");
        assert_eq!(*env.downloads.borrow(), 0);
        assert_eq!(installed(&paths), Some(NOW - 44 * DAY));

        std::fs::write(
            paths.soloist_bin(),
            format!("soloist 1.3 build {} (y)\n", NOW - 45 * DAY),
        )
        .unwrap();
        let out = refresh(&env, &paths, &Options::default());
        assert!(matches!(out, Outcome::Renewed { .. }), "{out:?}");
        assert_eq!(installed(&paths), Some(NOW - DAY));
        // Rückweg: alte Datei als soloist.prev, neuer Build im Probestart
        let prev = std::fs::read_to_string(paths.soloist_prev()).unwrap();
        assert_eq!(parse_build_time(&prev), Some(NOW - 45 * DAY));
        assert_eq!(
            std::fs::read_to_string(pending_marker(&paths)).unwrap(),
            format!("{}\n", NOW - DAY)
        );
        assert!(!paths.soloist_home().join("bin/.soloist.prev.new").exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn bad_build_is_never_installed_again() {
        let (root, paths) = setup("badbuild", true, Some(NOW - 50 * DAY));
        std::fs::write(
            bad_builds_file(&paths),
            format!("123\n{}\nkaputt\n", NOW - DAY),
        )
        .unwrap();
        assert_eq!(bad_builds(&paths), vec![123, NOW - DAY]);
        let env = Fake::new(Some(NOW - DAY));
        let out = refresh(&env, &paths, &Options::default());
        assert!(
            matches!(&out, Outcome::Failed { message, current: Some(_) } if message.contains("zurückgenommen")),
            "{out:?}"
        );
        assert_eq!(installed(&paths), Some(NOW - 50 * DAY));
        assert!(!restart_marker(&paths).exists());
        assert!(!pending_marker(&paths).exists());
        // auch erzwungen nicht
        let opts = Options {
            force: true,
            ..Default::default()
        };
        assert!(matches!(
            refresh(&env, &paths, &opts),
            Outcome::Failed { .. }
        ));
        assert_eq!(installed(&paths), Some(NOW - 50 * DAY));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn exit_10_is_reported_as_expired_not_current() {
        let opts = Options {
            force: true,
            expired: true,
            ..Default::default()
        };
        // Spotify bietet nichts Neueres: abgelaufen, nächster Versuch in 6 h
        let (root, paths) = setup("expired-same", true, Some(NOW - 2 * DAY));
        let env = Fake::new(Some(NOW - 2 * DAY));
        assert_eq!(run_refresh(&env, &paths, &opts), Ok(true));
        let st: SoloistStatus = read_json(&paths.soloist_status()).unwrap().unwrap();
        assert_eq!(st.result, SoloistResult::Failed);
        assert!(st.message.contains("keinen neueren"), "{}", st.message);
        assert_eq!(st.retry_at, Some(NOW + FORCE_EVERY));
        // nächtliche Prüfung ohne --force: bleibt bei „abgelaufen“
        let mut env = Fake::new(None);
        env.now = NOW + 3600;
        assert_eq!(run_refresh(&env, &paths, &Options::default()), Ok(true));
        let night: SoloistStatus = read_json(&paths.soloist_status()).unwrap().unwrap();
        assert_eq!(night, st);
        // gedrosselt: Grund bleibt
        assert_eq!(run_refresh(&env, &paths, &opts), Ok(true));
        let thr: SoloistStatus = read_json(&paths.soloist_status()).unwrap().unwrap();
        assert_eq!(thr.message, st.message);
        // neuer Build: wieder normal
        let mut env = Fake::new(Some(NOW));
        env.now = NOW + FORCE_EVERY + 1;
        assert_eq!(run_refresh(&env, &paths, &opts), Ok(true));
        let ok: SoloistStatus = read_json(&paths.soloist_status()).unwrap().unwrap();
        assert_eq!(ok.result, SoloistResult::Renewed);
        assert_eq!(ok.retry_at, None);
        std::fs::remove_dir_all(root).unwrap();

        // offline: Grund nennen, keine Uhrzeit (Dienst versucht es beim
        // nächsten Start wieder), nicht „läuft weiter“
        let (root, paths) = setup("expired-offline", true, Some(NOW - 2 * DAY));
        let env = Fake::new(None);
        assert_eq!(run_refresh(&env, &paths, &opts), Ok(true));
        let st: SoloistStatus = read_json(&paths.soloist_status()).unwrap().unwrap();
        assert!(st.message.starts_with(EXPIRED), "{}", st.message);
        assert!(
            st.message.contains("Download gescheitert"),
            "{}",
            st.message
        );
        assert!(!st.message.contains("läuft weiter"), "{}", st.message);
        assert_eq!(st.retry_at, None);
        // nächtliche Prüfung mit gescheitertem Download: kein „läuft weiter“
        let mut env = Fake::new(None);
        env.now = NOW + 3600;
        assert_eq!(run_refresh(&env, &paths, &Options::default()), Ok(true));
        let night: SoloistStatus = read_json(&paths.soloist_status()).unwrap().unwrap();
        assert_eq!(night, st);
        // läuft Soloist wieder (kein Exit 10 mehr), nach einem Tag normal
        env.now = NOW + DAY + 1;
        assert_eq!(run_refresh(&env, &paths, &Options::default()), Ok(true));
        let later: SoloistStatus = read_json(&paths.soloist_status()).unwrap().unwrap();
        assert_eq!(later.result, SoloistResult::Ok);
        std::fs::remove_dir_all(root).unwrap();

        // bloßes --force (manuell, Soloist läuft): bleibt „aktuell“
        let (root, paths) = setup("force-manual", true, Some(NOW - 2 * DAY));
        let env = Fake::new(Some(NOW - 2 * DAY));
        let manual = Options {
            force: true,
            ..Default::default()
        };
        assert_eq!(run_refresh(&env, &paths, &manual), Ok(true));
        let st: SoloistStatus = read_json(&paths.soloist_status()).unwrap().unwrap();
        assert_eq!(st.result, SoloistResult::Ok);
        assert_eq!(st.retry_at, None);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn force_at_most_every_six_hours() {
        assert!(force_allowed(None, NOW));
        assert!(!force_allowed(Some(NOW - FORCE_EVERY + 1), NOW));
        assert!(force_allowed(Some(NOW - FORCE_EVERY), NOW));
        // Zeitpunkt in der Zukunft (Uhr zurückgestellt): zählt nicht
        assert!(force_allowed(Some(NOW + 100), NOW));

        let (root, paths) = setup("force6h", true, Some(NOW - 2 * DAY));
        // wie cassetto-soloist.sh nach Exit 10
        let opts = Options {
            force: true,
            expired: true,
            ..Default::default()
        };
        let env = Fake::new(Some(NOW - DAY));
        assert_eq!(run_refresh(&env, &paths, &opts), Ok(true));
        assert_eq!(*env.downloads.borrow(), 1);
        assert_eq!(installed(&paths), Some(NOW - DAY));
        // eine Stunde später erneut erzwungen: kein Download (Build jung)
        let mut env = Fake::new(Some(NOW));
        env.now = NOW + 3600;
        assert_eq!(run_refresh(&env, &paths, &opts), Ok(true));
        assert_eq!(*env.downloads.borrow(), 0);
        // Status: nicht „aktuell“ (Soloist hat Exit 10 gemeldet), sondern
        // abgelaufen mit Zeitpunkt des nächsten Versuchs
        let st: SoloistStatus = read_json(&paths.soloist_status()).unwrap().unwrap();
        assert_eq!(st.result, SoloistResult::Failed);
        assert_eq!(st.retry_at, Some(NOW + FORCE_EVERY));
        assert!(st.message.contains("abgelaufen"), "{}", st.message);
        assert_eq!(st.last_ok, NOW, "letzte echte Prüfung bleibt");
        assert!(st.build_time.is_some());
        // nach 6 h wieder
        env.now = NOW + FORCE_EVERY + 1;
        assert_eq!(run_refresh(&env, &paths, &opts), Ok(true));
        assert_eq!(*env.downloads.borrow(), 1);
        assert_eq!(installed(&paths), Some(NOW));
        // abgelaufene Datei (Exit 10) und gedrosselt: auch dann kein Download
        std::fs::write(
            paths.soloist_bin(),
            format!("soloist 1 build {} (x)\n", NOW - 100 * DAY),
        )
        .unwrap();
        env.now = NOW + FORCE_EVERY + 3600;
        assert_eq!(run_refresh(&env, &paths, &opts), Ok(false));
        assert_eq!(*env.downloads.borrow(), 1);
        let st: SoloistStatus = read_json(&paths.soloist_status()).unwrap().unwrap();
        assert!(!st.message.contains("fehlt"), "{}", st.message);
        assert_eq!(st.retry_at, Some(NOW + FORCE_EVERY + 1 + FORCE_EVERY));
        // gescheiterter Download zählt nicht: gleich wieder erlaubt
        let (root2, paths2) = setup("force-offline", true, Some(NOW - 100 * DAY));
        let env2 = Fake::new(None);
        assert_eq!(run_refresh(&env2, &paths2, &opts), Ok(false));
        assert!(!force_marker(&paths2).exists());
        std::fs::remove_dir_all(root2).unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn force_renews_even_a_young_build() {
        let (root, paths) = setup("force", true, Some(NOW - 2 * DAY));
        let env = Fake::new(Some(NOW - DAY));
        let opts = Options {
            force: true,
            ..Default::default()
        };
        assert!(matches!(
            refresh(&env, &paths, &opts),
            Outcome::Renewed { .. }
        ));
        assert_eq!(installed(&paths), Some(NOW - DAY));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn failed_download_keeps_old_binary() {
        let (root, paths) = setup("offline", true, Some(NOW - 50 * DAY));
        let env = Fake::new(None);
        let out = refresh(&env, &paths, &Options::default());
        match &out {
            Outcome::Failed { message, current } => {
                assert!(message.contains("keine Verbindung"), "{message}");
                assert_eq!(current.as_ref().map(|c| c.1), Some(NOW - 50 * DAY));
            }
            o => panic!("{o:?}"),
        }
        assert_eq!(installed(&paths), Some(NOW - 50 * DAY));
        assert!(!restart_marker(&paths).exists());
        let st = status_for(None, NOW, &out);
        assert_eq!(st.result, SoloistResult::Failed);
        assert!(st.message.contains("50 Tage"), "{}", st.message);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn broken_expired_or_bad_downloads_are_rejected() {
        // Archiv ohne soloist
        let (root, paths) = setup("bad", true, Some(NOW - 50 * DAY));
        let mut env = Fake::new(Some(NOW));
        env.bad_archive = true;
        let out = refresh(&env, &paths, &Options::default());
        assert!(
            matches!(&out, Outcome::Failed { message, .. } if message.contains("kein Soloist-Archiv")),
            "{out:?}"
        );
        assert_eq!(installed(&paths), Some(NOW - 50 * DAY));
        // schon abgelaufener Build vom Server
        let env = Fake::new(Some(NOW - 90 * DAY));
        let out = refresh(&env, &paths, &Options::default());
        assert!(
            matches!(&out, Outcome::Failed { message, .. } if message.contains("abgelaufen")),
            "{out:?}"
        );
        assert_eq!(installed(&paths), Some(NOW - 50 * DAY));
        // geladene Datei läuft nicht (falsche Architektur)
        let env = Fake::new(Some(NOW));
        env.broken
            .borrow_mut()
            .push(paths.soloist_state().join("download/soloist"));
        let out = refresh(&env, &paths, &Options::default());
        assert!(
            matches!(&out, Outcome::Failed { message, .. } if message.contains("läuft nicht")),
            "{out:?}"
        );
        assert_eq!(installed(&paths), Some(NOW - 50 * DAY));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn expired_or_broken_current_counts_as_missing() {
        // abgelaufen (Exit 10) und offline: keine brauchbare Datei
        let (root, paths) = setup("expired", true, Some(NOW - 91 * DAY));
        let env = Fake::new(None);
        let out = refresh(&env, &paths, &Options::default());
        assert!(
            matches!(&out, Outcome::Failed { current: None, .. }),
            "{out:?}"
        );
        // kaputte vorhandene Datei wird ersetzt, auch wenn sie „jung“ wäre
        std::fs::write(paths.soloist_bin(), "kaputt").unwrap();
        let env = Fake::new(Some(NOW));
        assert!(matches!(
            refresh(&env, &paths, &Options::default()),
            Outcome::Renewed { .. }
        ));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn server_build_not_newer_keeps_current() {
        let (root, paths) = setup("same", true, Some(NOW - 50 * DAY));
        let env = Fake::new(Some(NOW - 50 * DAY));
        let out = refresh(&env, &paths, &Options::default());
        assert!(matches!(out, Outcome::Current { .. }), "{out:?}");
        assert!(!restart_marker(&paths).exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn run_refresh_writes_status_and_keeps_history() {
        let (root, paths) = setup("status", true, None);
        let env = Fake::new(Some(NOW - DAY));
        assert_eq!(run_refresh(&env, &paths, &Options::default()), Ok(true));
        let st: SoloistStatus = read_json(&paths.soloist_status()).unwrap().unwrap();
        assert_eq!(st.result, SoloistResult::Renewed);
        assert_eq!((st.renewed, st.last_ok), (NOW, NOW));
        assert_eq!(st.build_time, Some(NOW - DAY));
        // später offline, Build noch jung: ok, Erneuerungszeit bleibt
        let mut env = Fake::new(None);
        env.now = NOW + 10 * DAY;
        assert_eq!(run_refresh(&env, &paths, &Options::default()), Ok(true));
        let st: SoloistStatus = read_json(&paths.soloist_status()).unwrap().unwrap();
        assert_eq!(st.result, SoloistResult::Ok);
        assert_eq!(st.renewed, NOW);
        // ohne Datei und offline: „nicht ok“
        std::fs::remove_file(paths.soloist_bin()).unwrap();
        assert_eq!(run_refresh(&env, &paths, &Options::default()), Ok(false));
        let st: SoloistStatus = read_json(&paths.soloist_status()).unwrap().unwrap();
        assert_eq!(st.result, SoloistResult::Failed);
        assert_eq!(st.last_ok, NOW + 10 * DAY);
        // ohne state/: Startfehler
        std::fs::remove_dir_all(paths.soloist_state()).unwrap();
        assert!(run_refresh(&env, &paths, &Options::default()).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn extract_ignores_other_entries_and_rejects_links() {
        let root = std::env::temp_dir().join(format!("cassetto-soloist-x-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let a = root.join("a.tgz");
        tgz(
            &a,
            &[("THIRD_PARTY_LICENSES.txt", b"l"), ("./soloist", b"bin")],
        );
        assert_eq!(extract_binary(&a, &root.join("out")), Ok(3));
        assert_eq!(std::fs::read(root.join("out")).unwrap(), b"bin");
        // „soloist“ als symbolischer Link
        let f = std::fs::File::create(&a).unwrap();
        let mut b = tar::Builder::new(flate2::write::GzEncoder::new(
            f,
            flate2::Compression::fast(),
        ));
        let mut h = tar::Header::new_gnu();
        h.set_entry_type(tar::EntryType::Symlink);
        h.set_size(0);
        b.append_link(&mut h, "soloist", "/etc/passwd").unwrap();
        b.into_inner().unwrap().finish().unwrap();
        assert!(extract_binary(&a, &root.join("out2")).is_err());
        assert!(!root.join("out2").exists());
        // kein gzip
        std::fs::write(&a, b"no").unwrap();
        assert!(extract_binary(&a, &root.join("out3")).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }
}
