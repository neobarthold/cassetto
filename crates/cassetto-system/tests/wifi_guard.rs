//! Wächter-Skript `system/cassetto-wifi-guard.sh` mit Attrappen für `nmcli`,
//! `systemctl` und `date` (Zustand in Dateien, Aufrufe in `calls`).

use std::path::{Path, PathBuf};
use std::process::Command;

const SCRIPT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../system/cassetto-wifi-guard.sh"
);

const NMCLI: &str = r#"#!/bin/bash
F="$FAKE"
case "$*" in
    "-t -f NAME,UUID connection show --active") cat "$F/active" 2>/dev/null ;;
    "-t -f NAME,UUID connection show") cat "$F/all" 2>/dev/null ;;
    "-g 802-11-wireless.mode connection show "*) cat "$F/mode-$5" 2>/dev/null ;;
    "-g GENERAL.STATE device show wlan0") cat "$F/devstate" 2>/dev/null ;;
    *) echo "$*" >> "$F/calls" ;;
esac
exit 0
"#;
const SYSTEMCTL: &str = "#!/bin/bash\n[[ -f \"$FAKE/app\" ]]\n";
const DATE: &str = "#!/bin/bash\ncat \"$FAKE/now\"\n";

struct Rig {
    dir: PathBuf,
}

impl Rig {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("cassetto-guard-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        std::fs::create_dir_all(dir.join("run")).unwrap();
        for (n, body) in [("nmcli", NMCLI), ("systemctl", SYSTEMCTL), ("date", DATE)] {
            let p = dir.join("bin").join(n);
            std::fs::write(&p, body).unwrap();
            make_executable(&p);
        }
        let r = Self { dir };
        r.set("now", "0");
        r.set("app", "");
        r.set("devstate", "100 (connected)");
        r
    }

    fn set(&self, file: &str, text: &str) {
        std::fs::write(self.dir.join(file), format!("{text}\n")).unwrap();
    }

    fn unset(&self, file: &str) {
        let _ = std::fs::remove_file(self.dir.join(file));
    }

    /// Hotspot `uuid` aktiv (Zugangspunkt)
    fn hotspot(&self, uuid: &str) {
        self.set(
            "active",
            &format!("netplan-wlan0-Wifi:home\nCassetto-Setup:{uuid}"),
        );
        self.set(&format!("mode-{uuid}"), "ap");
    }

    fn run(&self, now: u64) -> Vec<String> {
        self.set("now", &now.to_string());
        self.unset("calls");
        let path = format!(
            "{}:{}",
            self.dir.join("bin").display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let out = Command::new("bash")
            .arg(SCRIPT)
            .env("PATH", path)
            .env("FAKE", &self.dir)
            .env("CASSETTO_GUARD_RUN_DIR", self.dir.join("run"))
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        std::fs::read_to_string(self.dir.join("calls"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[cfg(unix)]
fn make_executable(p: &Path) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[cfg(not(unix))]
fn make_executable(_: &Path) {}

const LEAVE_A: [&str; 3] = [
    "connection down AAA",
    "connection delete AAA",
    "--wait 60 device connect wlan0",
];

#[test]
fn hotspot_time_is_measured_per_uuid() {
    let r = Rig::new("uuid");
    r.hotspot("BBB");
    assert!(r.run(0).is_empty());
    assert!(r.run(800).is_empty());
    // neuer Hotspot (neue Einrichtung): Zeit beginnt neu
    r.hotspot("AAA");
    assert!(r.run(1_000).is_empty());
    assert!(r.run(1_899).is_empty(), "erst 899 s");
    assert_eq!(r.run(1_900), LEAVE_A);
}

#[test]
fn hotspot_without_app_is_removed_at_once() {
    let r = Rig::new("noapp");
    r.unset("app");
    r.hotspot("AAA");
    assert_eq!(r.run(10), LEAVE_A);
}

#[test]
fn foreign_network_named_like_hotspot_is_left_alone() {
    let r = Rig::new("foreign");
    r.unset("app");
    r.set("active", "Cassetto-Setup:CCC");
    r.set("mode-CCC", "infrastructure");
    r.set("all", "Cassetto-Setup:CCC\nCassetto-Setup:DDD");
    assert!(r.run(0).is_empty());
    // inaktiv: nur der übrig gebliebene Zugangspunkt wird gelöscht
    r.unset("active");
    r.set("mode-DDD", "ap");
    assert_eq!(r.run(10), ["connection delete DDD"]);
}

#[test]
fn long_offline_without_app_connects_known_network() {
    let r = Rig::new("offline");
    r.unset("app");
    r.set("devstate", "30 (disconnected)");
    assert!(r.run(0).is_empty());
    assert!(r.run(299).is_empty());
    assert_eq!(r.run(300), ["--wait 60 device connect wlan0"]);
    // Zeit beginnt danach neu
    assert!(r.run(420).is_empty());
    // App läuft: ihr eigener Wächter ist zuständig
    r.set("app", "");
    assert!(r.run(1_000).is_empty());
    // wieder verbunden: Zeit vergessen
    r.set("devstate", "100 (connected)");
    r.unset("app");
    assert!(r.run(1_100).is_empty());
    r.set("devstate", "30 (disconnected)");
    assert!(r.run(1_200).is_empty(), "neu gemessen ab 1200");
}
