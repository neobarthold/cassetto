//! cassetto-updater: hält Cassetto aktuell.
//!
//! ```text
//! cassetto-updater check-and-apply [--source file:///pfad/] [--channel stable|beta]
//! cassetto-updater boot-check        vor cassetto.service: unterbrochenen Probestart zurückrollen
//! cassetto-updater finish-trial      nach cassetto.service: Probestart nach Neustart bewerten
//! cassetto-updater ensure-app        App starten, wenn sie aus ist und kein Probestart offen (immer Exit 0)
//! cassetto-updater install --from <ordner> [--force]   Release einrichten (scripts/install.sh)
//! cassetto-updater status            update-status.json ausgeben
//! cassetto-updater soloist-refresh [--force]  Spotify Soloist prüfen/erneuern (als Benutzer soloist)
//! cassetto-updater --version
//! ```
//!
//! Läuft als root (systemd: cassetto-update.service, cassetto-boot-check.service,
//! cassetto-trial.service); `soloist-refresh` als Benutzer `soloist`
//! (cassetto-soloist-refresh.service, cassetto-soloist.sh, siehe `soloist.rs`).
//! Ausgaben gehen nach stderr (Journal).
//!
//! Exit-Codes:
//!
//! | Code | Bedeutung |
//! |---|---|
//! | 0 | ok, aktuell, kein Internet, anderer Lauf aktiv (check-and-apply, ensure-app), nichts zu tun; `ensure-app` immer |
//! | 1 | Update gescheitert oder zurückgenommen, `install` gescheitert (auch: Lock-Wartezeit um) |
//! | 2 | Start- oder Konfigurationsfehler (Aufruf, updater.toml, Schlüssel, Lock-Datei) |
//! | 101 | Panic |
//!
//! Die Units fallen nur bei 2, 101 und ≥ 126 (nicht ausführbar, fehlt,
//! Signal) auf den Updater der Reserve (`/opt/cassetto/previous`) zurück.

mod apply;
mod archive;
mod config;
mod fsutil;
mod migrate;
mod soloist;
mod source;
mod system;
mod verify;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use cassetto_common::paths::Paths;
use cassetto_common::status::UpdateResult;

#[macro_export]
macro_rules! log {
    ($($t:tt)*) => { eprintln!("cassetto-updater: {}", format_args!($($t)*)) };
}

const VERSION: &str = cassetto_common::build_version!();

/// Start- oder Konfigurationsfehler (siehe Tabelle oben)
const EXIT_START: u8 = 2;

/// So lange wartet `install` auf einen laufenden Update-Lauf
const INSTALL_LOCK_WAIT: std::time::Duration = std::time::Duration::from_secs(600);

const USAGE: &str =
    "Aufruf: cassetto-updater <check-and-apply|boot-check|finish-trial|ensure-app|install|status|soloist-refresh> [Optionen]
  --source github|file:///pfad/   Quelle (sonst aus /etc/cassetto/updater.toml)
  --channel stable|beta           Kanal (sonst aus /etc/cassetto/updater.toml)
  --from <ordner>                 install: Ordner mit manifest.json, Tarball, Signaturen
  --force                         install: auch wenn die Version schon aktiv ist;
                                  soloist-refresh: auch einen jungen Build erneuern
                                  (höchstens alle 6 h)
  --expired                       soloist-refresh: Soloist hat seinen Build abgelehnt
                                  (Exit 10, nur cassetto-soloist.sh); ohne neuen Build
                                  meldet der Status „abgelaufen“
  --root <ordner>                 alle Gerätepfade unter <ordner> (nur zum Testen)";

#[derive(Default)]
struct Args {
    command: String,
    source: Option<String>,
    channel: Option<String>,
    from: Option<PathBuf>,
    root: Option<PathBuf>,
    pubkey: Option<PathBuf>,
    force: bool,
    expired: bool,
}

fn parse_args() -> Result<Args, String> {
    let mut a = Args::default();
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut val = |name: &str| {
            it.next()
                .ok_or_else(|| format!("{name} braucht einen Wert"))
        };
        match arg.as_str() {
            "--source" => a.source = Some(val("--source")?),
            "--channel" => a.channel = Some(val("--channel")?),
            "--from" => a.from = Some(val("--from")?.into()),
            "--root" => a.root = Some(val("--root")?.into()),
            "--pubkey" => a.pubkey = Some(val("--pubkey")?.into()),
            "--force" => a.force = true,
            "--expired" => a.expired = true,
            "--version" | "-V" => a.command = "version".into(),
            "--help" | "-h" => a.command = "help".into(),
            c if !c.starts_with('-') && a.command.is_empty() => a.command = c.into(),
            other => return Err(format!("unbekannte Option {other}")),
        }
    }
    Ok(a)
}

/// Öffentlicher Schlüssel für die Signaturprüfung. Release-Build: fest der
/// eingebaute (`keys/cassetto-release.pub`). Mit Feature `test-keys`: `--pubkey`,
/// `CASSETTO_UPDATER_PUBKEY` oder `/etc/cassetto/updater-test.pub`, falls vorhanden.
fn public_key(args: &Args, paths: &Paths) -> Result<minisign_verify::PublicKey, String> {
    #[cfg(feature = "test-keys")]
    {
        let candidate = args
            .pubkey
            .clone()
            .or_else(|| std::env::var_os("CASSETTO_UPDATER_PUBKEY").map(PathBuf::from))
            .or_else(|| {
                let p = paths.etc.join("updater-test.pub");
                p.exists().then_some(p)
            });
        if let Some(p) = candidate {
            log!("TEST-SCHLÜSSEL aktiv: {}", p.display());
            return verify::load_key(&p);
        }
    }
    #[cfg(not(feature = "test-keys"))]
    {
        let _ = paths;
        if args.pubkey.is_some() {
            return Err("--pubkey gibt es nur im Test-Build (Feature test-keys)".into());
        }
    }
    Ok(verify::release_key())
}

fn make_source(spec: &str, repo: &str, paths: &Paths) -> Result<Box<dyn source::Source>, String> {
    if let Some(p) = spec.strip_prefix("file://") {
        return Ok(Box::new(source::LocalDir {
            root: PathBuf::from(p),
        }));
    }
    if spec == "github" {
        let token = match std::fs::read_to_string(paths.token_file()) {
            Ok(t) if !t.trim().is_empty() => Some(t.trim().to_owned()),
            Ok(_) => None,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(format!("{}: {e}", paths.token_file().display())),
        };
        if token.is_none() {
            log!(
                "Kein GitHub-Token in {}, versuche ohne",
                paths.token_file().display()
            );
        }
        return Ok(Box::new(source::GitHub::new(repo, token)));
    }
    Err(format!(
        "unbekannte Quelle {spec:?} (github oder file:///pfad/)"
    ))
}

fn exit_for(r: UpdateResult) -> ExitCode {
    match r {
        UpdateResult::Ok | UpdateResult::UpToDate | UpdateResult::NoInternet => ExitCode::SUCCESS,
        UpdateResult::Failed | UpdateResult::RolledBack => ExitCode::from(1),
    }
}

/// `Err`: Start- oder Konfigurationsfehler (Exit-Code 2). Fehler bei der
/// eigentlichen Arbeit stehen im Exit-Code von `Ok`.
fn run() -> Result<ExitCode, String> {
    let args = parse_args()?;
    let paths = match &args.root {
        Some(r) => Paths::under(r),
        None => Paths::default(),
    };
    match args.command.as_str() {
        "version" => {
            if cfg!(feature = "test-broken-version") {
                eprintln!(
                    "cassetto-updater: Test-Build (Feature test-broken-version): --version scheitert"
                );
                return Ok(ExitCode::from(1));
            }
            println!("cassetto-updater {VERSION}");
            return Ok(ExitCode::SUCCESS);
        }
        "help" | "" => {
            println!("{USAGE}");
            return Ok(if args.command.is_empty() {
                ExitCode::from(2)
            } else {
                ExitCode::SUCCESS
            });
        }
        "status" => {
            match std::fs::read_to_string(paths.status_file()) {
                Ok(s) => print!("{s}"),
                Err(_) => println!("{{}}"),
            }
            return Ok(ExitCode::SUCCESS);
        }
        // Ohne Updater-Lock: läuft als Benutzer soloist, eigener Lock im
        // Soloist-Ordner. Exit 1 = keine brauchbare Programmdatei.
        "soloist-refresh" => {
            let opts = soloist::Options {
                force: args.force,
                expired: args.expired,
                ..Default::default()
            };
            let ok = soloist::run_refresh(&soloist::RealEnv::new(), &paths, &opts)?;
            return Ok(if ok {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            });
        }
        _ => {}
    }

    let sys = system::RealSystem::new();
    let up = apply::Updater {
        key: public_key(&args, &paths)?,
        paths: paths.clone(),
        sys: &sys,
        timing: apply::Timing::default(),
        own_version: cassetto_common::parse_version(VERSION).map_err(|e| e.to_string())?,
    };
    let _lock = if args.command == "install" {
        match up.lock_wait(INSTALL_LOCK_WAIT) {
            Ok(l) => l,
            Err(e) => {
                log!("FEHLER: {e}");
                return Ok(ExitCode::from(1));
            }
        }
    } else {
        let Some(l) = up.lock()? else {
            log!("Ein anderer Lauf ist aktiv, beende mich");
            return Ok(ExitCode::SUCCESS);
        };
        l
    };
    log!("{} (Version {VERSION})", args.command);

    match args.command.as_str() {
        "check-and-apply" => {
            let cfg = config::Config::load(&paths.config_file())?;
            let channel = match args.channel.as_deref() {
                None => cfg.channel,
                Some("stable") => config::Channel::Stable,
                Some("beta") => config::Channel::Beta,
                Some(c) => return Err(format!("unbekannter Kanal {c}")),
            };
            let spec = args
                .source
                .clone()
                .or(cfg.source.clone())
                .unwrap_or_else(|| "github".into());
            let src = make_source(&spec, &cfg.repo, &paths)?;
            // Anforderung aus der Eltern-App ist mit diesem Lauf erledigt
            // (sonst startete cassetto-update.path den Dienst gleich wieder)
            match std::fs::remove_file(paths.update_request()) {
                Ok(()) => log!("Update angefordert aus der Eltern-App"),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => log!("Warnung: {}: {e}", paths.update_request().display()),
            }
            Ok(exit_for(up.check_and_apply(src.as_ref(), channel)))
        }
        // Ergebnis steht in update-status.json; Exit-Code ≠ 0 nur bei echten
        // Fehlern (dann versucht die Unit den Updater der Reserve-Version).
        "boot-check" => {
            up.boot_check();
            Ok(ExitCode::SUCCESS)
        }
        "finish-trial" => {
            up.finish_trial();
            Ok(ExitCode::SUCCESS)
        }
        // ExecStopPost von cassetto-update.service: App wieder an, falls der
        // Lauf sie gestoppt hat und dann gestorben ist
        "ensure-app" => {
            up.ensure_app();
            Ok(ExitCode::SUCCESS)
        }
        "install" => {
            let from = args
                .from
                .as_deref()
                .ok_or("install braucht --from <ordner>")?;
            match up.install(Path::new(from), args.force) {
                Ok(apply::Installed::Unchanged) => println!("UNCHANGED"),
                Ok(apply::Installed::Done { reboot: true }) => println!("REBOOT_REQUIRED"),
                Ok(apply::Installed::Done { reboot: false }) => {}
                Err(e) => {
                    log!("FEHLER: install: {e}");
                    return Ok(ExitCode::from(1));
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        other => Err(format!("unbekannter Befehl {other}\n{USAGE}")),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(c) => c,
        Err(e) => {
            log!("FEHLER (Start/Konfiguration): {e}");
            ExitCode::from(EXIT_START)
        }
    }
}
