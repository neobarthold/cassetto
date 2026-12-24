//! Alles, was der Updater am System anfasst (systemd, Uhr, Boot-ID), hinter
//! einer Schnittstelle, damit die Abläufe ohne Gerät testbar sind.

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const APP_UNIT: &str = "cassetto.service";
/// Spotify Soloist (Phase 5): Skript und Unit kommen aus `current/system`
pub const SOLOIST_UNIT: &str = "cassetto-soloist.service";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UnitState {
    /// `ActiveState`: active, activating, deactivating, failed, inactive
    pub active: String,
    /// `SubState`: running, start, auto-restart, dead, …
    pub sub: String,
    /// `NRestarts`: automatische Neustarts durch `Restart=` seit dem Boot
    pub n_restarts: u32,
}

pub trait System {
    /// Unix-Zeit in Sekunden
    fn now(&self) -> u64;
    /// Monotone Zeit (für Wartezeiten)
    fn mono(&self) -> Duration;
    fn sleep(&self, d: Duration);
    /// `/proc/sys/kernel/random/boot_id`
    fn boot_id(&self) -> String;
    fn daemon_reload(&self) -> Result<(), String>;
    fn stop_app(&self) -> Result<(), String>;
    /// Startet die App (neu), ohne auf sie zu warten.
    fn start_app(&self) -> Result<(), String>;
    fn app_state(&self) -> UnitState;
    fn reboot(&self) -> Result<(), String>;
    /// `LoadState` und `UnitFileState` einer Unit (z. B. `loaded`/`enabled`;
    /// eine leere Unit-Datei ergibt `masked`/`masked`).
    fn unit_file_state(&self, unit: &str) -> (String, String);
    /// Führt `<bin> --version` aus (höchstens 10 s) und gibt stdout zurück.
    fn program_version(&self, bin: &Path) -> Result<String, String>;
    /// Freier Platz (Bytes) im Dateisystem von `p`
    fn free_space(&self, p: &Path) -> Result<u64, String> {
        crate::fsutil::free_space(p)
    }
    /// Nach dem Umschalten auf eine andere Version: Dienste neu starten, die
    /// ihr Skript aus `current/system` laufen lassen (Spotify Soloist), falls
    /// sie laufen. Wartet nicht; Fehler nur im Log.
    fn restart_companions(&self) {}
}

pub struct RealSystem {
    started: Instant,
}

impl RealSystem {
    pub fn new() -> Self {
        Self {
            started: Instant::now(),
        }
    }
}

fn systemctl(args: &[&str]) -> Result<(), String> {
    let st = Command::new("systemctl")
        .args(args)
        .status()
        .map_err(|e| format!("systemctl {}: {e}", args.join(" ")))?;
    if st.success() {
        Ok(())
    } else {
        Err(format!(
            "systemctl {} fehlgeschlagen ({st})",
            args.join(" ")
        ))
    }
}

/// Ausgabe von `systemctl show -p …` lesen.
pub fn parse_show(out: &str) -> UnitState {
    let mut s = UnitState::default();
    for (k, v) in show_pairs(out) {
        match k {
            "ActiveState" => s.active = v.to_owned(),
            "SubState" => s.sub = v.to_owned(),
            "NRestarts" => s.n_restarts = v.trim().parse().unwrap_or(0),
            _ => {}
        }
    }
    s
}

fn show_pairs(out: &str) -> impl Iterator<Item = (&str, &str)> {
    out.lines().filter_map(|l| l.split_once('='))
}

/// `LoadState`/`UnitFileState` aus `systemctl show -p …`.
pub fn parse_unit_file_state(out: &str) -> (String, String) {
    let (mut load, mut file) = (String::new(), String::new());
    for (k, v) in show_pairs(out) {
        match k {
            "LoadState" => load = v.to_owned(),
            "UnitFileState" => file = v.to_owned(),
            _ => {}
        }
    }
    (load, file)
}

impl System for RealSystem {
    fn now(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }
    fn mono(&self) -> Duration {
        self.started.elapsed()
    }
    fn sleep(&self, d: Duration) {
        std::thread::sleep(d);
    }
    fn boot_id(&self) -> String {
        std::fs::read_to_string("/proc/sys/kernel/random/boot_id")
            .map(|s| s.trim().to_owned())
            .unwrap_or_default()
    }
    fn daemon_reload(&self) -> Result<(), String> {
        systemctl(&["daemon-reload"])
    }
    fn stop_app(&self) -> Result<(), String> {
        systemctl(&["stop", APP_UNIT])
    }
    fn restart_companions(&self) {
        if let Err(e) = systemctl(&["try-restart", "--no-block", SOLOIST_UNIT]) {
            crate::log!("Warnung: {e}");
        }
    }
    fn start_app(&self) -> Result<(), String> {
        // Nach einer Neustart-Schleife hängt der Dienst im Startlimit fest
        let _ = systemctl(&["reset-failed", APP_UNIT]);
        systemctl(&["restart", "--no-block", APP_UNIT])
    }
    fn app_state(&self) -> UnitState {
        match Command::new("systemctl")
            .args([
                "show",
                APP_UNIT,
                "--property=ActiveState,SubState,NRestarts",
            ])
            .output()
        {
            Ok(o) => parse_show(&String::from_utf8_lossy(&o.stdout)),
            Err(_) => UnitState::default(),
        }
    }
    fn reboot(&self) -> Result<(), String> {
        systemctl(&["reboot"])
    }
    fn unit_file_state(&self, unit: &str) -> (String, String) {
        match Command::new("systemctl")
            .args(["show", unit, "--property=LoadState,UnitFileState"])
            .output()
        {
            Ok(o) => parse_unit_file_state(&String::from_utf8_lossy(&o.stdout)),
            Err(_) => Default::default(),
        }
    }
    fn program_version(&self, bin: &Path) -> Result<String, String> {
        let mut child = Command::new(bin)
            .arg("--version")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("{} --version: {e}", bin.display()))?;
        let t0 = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if t0.elapsed() < Duration::from_secs(10) => {
                    std::thread::sleep(Duration::from_millis(50))
                }
                Ok(None) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!("{} --version hängt", bin.display()));
                }
                Err(e) => return Err(format!("{} --version: {e}", bin.display())),
            }
        }
        let out = child
            .wait_with_output()
            .map_err(|e| format!("{} --version: {e}", bin.display()))?;
        if !out.status.success() {
            return Err(format!(
                "{} --version endet mit {}",
                bin.display(),
                out.status
            ));
        }
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn show_output() {
        let s = parse_show("ActiveState=active\nSubState=running\nNRestarts=2\n");
        assert_eq!(s.active, "active");
        assert_eq!(s.sub, "running");
        assert_eq!(s.n_restarts, 2);
        assert_eq!(
            parse_unit_file_state("LoadState=masked\nUnitFileState=masked\n"),
            ("masked".into(), "masked".into())
        );
    }

    #[test]
    fn program_version_runs_and_fails() {
        let s = RealSystem::new();
        assert!(s.program_version(Path::new("/nonexistent/x")).is_err());
        // `false --version` endet mit 1 (BSD und GNU)
        assert!(s.program_version(Path::new("/usr/bin/false")).is_err());
    }
}
