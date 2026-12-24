//! Betrieb als systemd-Dienst (`cassetto.service`, `Type=notify`):
//!
//! - `READY=1`, sobald der erste Frame gezeichnet ist. Erst dann gilt der
//!   Dienst als gestartet; der Updater wertet das als „gesund“.
//! - Zusätzlich `$RUNTIME_DIRECTORY/healthy` (= `/run/cassetto/healthy`) mit der
//!   eigenen Version, damit der Updater sieht, welche Version läuft.
//! - `WATCHDOG=1` alle 10 s aus der Ereignisschleife (`WatchdogSec=30`):
//!   Hängt die Schleife, startet systemd die App neu.
//!
//! Ohne `NOTIFY_SOCKET` (Mac, Start von Hand) passiert nichts davon.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

pub const VERSION: &str = cassetto_common::build_version!();

/// Abstand der Watchdog-Meldungen; muss deutlich unter `WatchdogSec` liegen.
const WATCHDOG_EVERY: Duration = Duration::from_secs(10);

/// Schickt eine Nachricht an systemd (`sd_notify`), wenn `NOTIFY_SOCKET`
/// gesetzt ist. Fehler werden geloggt, nie weitergereicht.
#[cfg(unix)]
pub fn notify(msg: &str) -> bool {
    let Some(path) = std::env::var_os("NOTIFY_SOCKET") else {
        return false;
    };
    let result = send(&path, msg.as_bytes());
    if let Err(e) = &result {
        log::warn!("sd_notify {msg:?}: {e}");
    }
    result.is_ok()
}

#[cfg(unix)]
fn send(path: &std::ffi::OsStr, msg: &[u8]) -> std::io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::net::UnixDatagram;
    let sock = UnixDatagram::unbound()?;
    let bytes = path.as_bytes();
    if let Some(name) = bytes.strip_prefix(b"@") {
        // Abstrakter Socket (nur Linux)
        #[cfg(any(target_os = "linux", target_os = "android"))]
        {
            use std::os::linux::net::SocketAddrExt;
            let addr = std::os::unix::net::SocketAddr::from_abstract_name(name)?;
            sock.send_to_addr(msg, &addr)?;
            return Ok(());
        }
        #[cfg(not(any(target_os = "linux", target_os = "android")))]
        {
            let _ = name;
            return Err(std::io::Error::other("abstrakter Socket nur unter Linux"));
        }
    }
    sock.send_to(msg, std::path::Path::new(path))?;
    Ok(())
}

#[cfg(not(unix))]
pub fn notify(_msg: &str) -> bool {
    false
}

static READY_SENT: AtomicBool = AtomicBool::new(false);

/// Nach dem ersten Frame: healthy-Datei schreiben, dann `READY=1`. Nur beim
/// ersten Aufruf (Rendering-Notifier und Ersatz-Timer können beide kommen).
pub fn ready() {
    if READY_SENT.swap(true, Ordering::SeqCst) {
        return;
    }
    if let Some(dir) = std::env::var_os("RUNTIME_DIRECTORY") {
        // systemd kann mehrere Ordner mit ':' getrennt übergeben
        let first = std::env::split_paths(&dir).next();
        if let Some(dir) = first {
            let p = dir.join("healthy");
            match std::fs::write(&p, format!("{VERSION}\n")) {
                Ok(()) => log::info!("Gesund gemeldet: {}", p.display()),
                Err(e) => log::warn!("{}: {e}", p.display()),
            }
        }
    }
    if notify(&format!("READY=1\nSTATUS=läuft, Version {VERSION}")) {
        log::info!("systemd: READY=1");
    }
}

/// Watchdog per Slint-Timer, nur wenn systemd ihn erwartet (`WATCHDOG_USEC`).
pub fn start_watchdog() -> Option<slint::Timer> {
    std::env::var_os("WATCHDOG_USEC")?;
    std::env::var_os("NOTIFY_SOCKET")?;
    let t = slint::Timer::default();
    t.start(slint::TimerMode::Repeated, WATCHDOG_EVERY, || {
        notify("WATCHDOG=1");
    });
    log::info!("systemd-Watchdog: alle {} s", WATCHDOG_EVERY.as_secs());
    Some(t)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn send_to_path_socket() {
        let dir = std::env::temp_dir().join(format!("cassetto-notify-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("n.sock");
        let rx = std::os::unix::net::UnixDatagram::bind(&p).unwrap();
        send(p.as_os_str(), b"READY=1").unwrap();
        let mut buf = [0u8; 32];
        let n = rx.recv(&mut buf).unwrap();
        assert_eq!(&buf[..n], b"READY=1");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
