//! Display-Schlaf: nach 2 min ohne Berührung Hintergrundbeleuchtung aus (auch
//! während der Wiedergabe), Berührung weckt. Die weckende Berührung löst
//! keine Aktion aus: Solange das Display schläft, liegt in Slint eine
//! Fläche über allem, die die Berührung schluckt (`app.slint`, `asleep`).
//!
//! Berührungen: Unter Linux liest ein Thread je Touch-/Tastengerät unter
//! `/dev/input/event*` mit (nur zum Bemerken, libinput/Slint bekommt die
//! Ereignisse trotzdem). So zählt jede Berührung, auch Wischen, ohne dass
//! Slint einen globalen Haken bräuchte. Geräte ohne Tasten (Schalter wie die
//! Kopfhörerbuchse, Sensoren) zählen nicht. Alle 5 s wird neu nachgesehen:
//! Ein Touch-Controller, der erst später erscheint (cassetto-touch-fix) oder
//! neu angebunden wird, zählt dann auch. Am Mac zählen Klicks und Wischen
//! über die Oberfläche.
//!
//! Beleuchtung über `/sys/class/backlight/<gerät>/bl_power` (1 = aus, wie die
//! alte Mello; DPMS würde den Touch-Controller mit abschalten). Ist
//! `bl_power` nicht beschreibbar, `brightness` = 0 und zurück. Schreibrecht
//! für die Gruppe `video`: udev-Regel aus Migration 0004. Beides bleibt über
//! das Programmende hinaus stehen; deshalb schaltet die App die Beleuchtung
//! beim Start und beim Beenden immer ein ([`Backlight::ensure_on`]).
//!
//! Das Lichtlabor (`lightlab.rs`) setzt zusätzlich die Stufe `brightness`
//! ([`Backlight::set_level`]) und stellt sie beim Verlassen wieder her.

use std::path::{Path, PathBuf};

pub const BACKLIGHT_ROOT: &str = "/sys/class/backlight";

/// Reine Zeitlogik (Tests ohne Display).
#[derive(Debug, Clone)]
pub struct SleepTimer {
    timeout_ms: u64,
    last_activity: u64,
    asleep: bool,
}

impl SleepTimer {
    pub fn new(timeout_ms: u64, now: u64) -> Self {
        Self {
            timeout_ms,
            last_activity: now,
            asleep: false,
        }
    }

    pub fn asleep(&self) -> bool {
        self.asleep
    }

    /// Berührung. true = hat geweckt (diese Berührung löst nichts aus).
    pub fn activity(&mut self, now: u64) -> bool {
        self.last_activity = now.max(self.last_activity);
        std::mem::replace(&mut self.asleep, false)
    }

    /// Zeit bis zum Einschlafen (Test-Abläufe: Zeitraffer).
    pub fn timeout_ms(&self) -> u64 {
        self.timeout_ms
    }

    pub fn set_timeout_ms(&mut self, ms: u64) {
        self.timeout_ms = ms;
    }

    /// Sofort einschlafen (Aufstehlicht beginnt bei wachem Display).
    pub fn sleep_now(&mut self) {
        self.asleep = true;
    }

    /// true = schläft ab jetzt ein.
    pub fn tick(&mut self, now: u64) -> bool {
        if !self.asleep && now.saturating_sub(self.last_activity) >= self.timeout_ms {
            self.asleep = true;
            return true;
        }
        false
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Method {
    BlPower,
    Brightness,
}

pub struct Backlight {
    dir: PathBuf,
    method: Option<Method>,
    saved_brightness: Option<String>,
}

impl Backlight {
    /// Erstes Gerät unter `root` (z. B. `panel_backlight@1`).
    pub fn detect(root: &Path) -> Option<Self> {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(root)
            .ok()?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .collect();
        entries.sort();
        let dir = entries.into_iter().next()?;
        Some(Self {
            dir,
            method: None,
            saved_brightness: None,
        })
    }

    pub fn name(&self) -> String {
        self.dir.display().to_string()
    }

    fn read(&self, file: &str) -> Option<String> {
        std::fs::read_to_string(self.dir.join(file))
            .ok()
            .map(|s| s.trim().to_string())
    }

    fn write(&self, file: &str, value: &str) -> std::io::Result<()> {
        std::fs::write(self.dir.join(file), value)
    }

    /// `bl_power=… brightness=…` fürs Log.
    pub fn describe(&self) -> String {
        format!(
            "bl_power={} brightness={}",
            self.read("bl_power").unwrap_or_else(|| "?".into()),
            self.read("brightness").unwrap_or_else(|| "?".into())
        )
    }

    /// Beleuchtung sicher an, egal wer sie ausgeschaltet hat (z. B. diese
    /// App vor einem Neustart im Schlaf): `bl_power` = 0 und `brightness` =
    /// `max_brightness`, falls sie 0 ist. Fehler werden gemeldet, nicht
    /// verschluckt.
    pub fn ensure_on(&mut self) -> Result<(), String> {
        self.method = None;
        let saved = self.saved_brightness.take();
        let mut errors = Vec::new();
        if self.dir.join("bl_power").exists()
            && self.read("bl_power").as_deref() != Some("0")
            && let Err(e) = self.write("bl_power", "0")
        {
            errors.push(format!("bl_power: {e}"));
        }
        if self.read("brightness").as_deref() == Some("0") {
            let v = saved
                .or_else(|| self.read("max_brightness"))
                .unwrap_or_else(|| "255".into());
            if let Err(e) = self.write("brightness", &v) {
                errors.push(format!("brightness: {e}"));
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors.join(", "))
        }
    }

    /// Aktuelle Stufe (`brightness`), `None` wenn unlesbar.
    pub fn level(&self) -> Option<u32> {
        self.read("brightness")?.parse().ok()
    }

    /// Höchste Stufe (`max_brightness`), `None` wenn unlesbar.
    pub fn max_level(&self) -> Option<u32> {
        self.read("max_brightness")?.parse().ok()
    }

    /// Stufe setzen (Lichtlabor). Nicht über [`Backlight::max_level`]
    /// hinaus; 0 schreibt das Lichtlabor nie (Display wäre ganz aus).
    pub fn set_level(&mut self, n: u32) -> Result<(), String> {
        let n = self.max_level().map_or(n, |m| n.min(m));
        self.write("brightness", &n.to_string())
            .map_err(|e| format!("brightness: {e}"))
    }

    /// Stufe bei eingeschalteter Beleuchtung, auch im Display-Schlaf
    /// (`brightness` = 0 als Ausweg: die vorher gemerkte).
    pub fn normal_level(&self) -> Option<u32> {
        match self.method {
            Some(Method::Brightness) => self.saved_brightness.as_deref()?.parse().ok(),
            _ => self.level().filter(|&v| v > 0),
        }
    }

    /// Aus dem Schlaf mit Stufe `n` einschalten (Aufstehlicht): erst die
    /// Stufe, dann `bl_power` = 0, damit nichts in der alten Stufe aufblitzt.
    pub fn on_at_level(&mut self, n: u32) -> Result<(), String> {
        self.set_level(n.max(1))?;
        self.method = None;
        self.saved_brightness = None;
        // unlesbar (kein Recht): Schlaf lief dann über brightness
        if self.read("bl_power").is_some_and(|v| v != "0") {
            self.write("bl_power", "0")
                .map_err(|e| format!("bl_power: {e}"))?;
        }
        Ok(())
    }

    /// Beleuchtung aus und beim nächsten Einschalten Stufe `n` (Aufstehlicht
    /// endet im Schlaf): erst aus, dann die Stufe, ohne Aufblitzen.
    pub fn off_with_level(&mut self, n: u32) -> Result<(), String> {
        let n = self.max_level().map_or(n, |m| n.min(m)).max(1);
        match self.write("bl_power", "1") {
            Ok(()) => {
                self.method = Some(Method::BlPower);
                self.write("brightness", &n.to_string())
                    .map_err(|e| format!("brightness: {e}"))
            }
            Err(e1) => match self.write("brightness", "0") {
                Ok(()) => {
                    self.saved_brightness = Some(n.to_string());
                    self.method = Some(Method::Brightness);
                    Ok(())
                }
                Err(e2) => Err(format!("bl_power: {e1}, brightness: {e2}")),
            },
        }
    }

    pub fn set_on(&mut self, on: bool) -> Result<(), String> {
        if on {
            return match self.method.take() {
                Some(Method::BlPower) => self.write("bl_power", "0").map_err(|e| e.to_string()),
                Some(Method::Brightness) => {
                    let v = self.saved_brightness.take().unwrap_or_else(|| {
                        self.read("max_brightness").unwrap_or_else(|| "255".into())
                    });
                    self.write("brightness", &v).map_err(|e| e.to_string())
                }
                // unbekannt, wer ausgeschaltet hat: beides prüfen
                None => self.ensure_on(),
            };
        }
        match self.write("bl_power", "1") {
            Ok(()) => {
                self.method = Some(Method::BlPower);
                Ok(())
            }
            Err(e1) => {
                let current = self.read("brightness");
                match self.write("brightness", "0") {
                    Ok(()) => {
                        self.saved_brightness = current.filter(|v| v != "0");
                        self.method = Some(Method::Brightness);
                        Ok(())
                    }
                    Err(e2) => Err(format!("bl_power: {e1}, brightness: {e2}")),
                }
            }
        }
    }
}

/// Ereignistypen aus `linux/input-event-codes.h` (Mac: nur Tests)
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
const EV_KEY: u16 = 0x01;
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
const EV_REL: u16 = 0x02;
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
const EV_ABS: u16 = 0x03;

/// Zählt ein Gerät als Touch/Taste? `ev` = Inhalt von
/// `/sys/class/input/eventN/device/capabilities/ev` (Hex-Bitmaske der
/// Ereignistypen). Touch hat EV_KEY (BTN_TOUCH) und EV_ABS, Tasten EV_KEY;
/// Schalter (Kopfhörerbuchse, EV_SW) und reine Sensoren haben kein EV_KEY.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn counts_as_input(ev: &str) -> bool {
    u64::from_str_radix(ev.trim(), 16).is_ok_and(|bits| bits & (1 << EV_KEY) != 0)
}

/// Enthält `buf` (ganze `struct input_event` à `size` Bytes) eine Berührung,
/// Bewegung oder Taste? `type` steht 8 Bytes vor dem Ende jedes Eintrags.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn has_activity(buf: &[u8], size: usize) -> bool {
    size >= 8
        && buf.chunks_exact(size).any(|ev| {
            let t = u16::from_ne_bytes([ev[size - 8], ev[size - 7]]);
            matches!(t, EV_KEY | EV_REL | EV_ABS)
        })
}

/// So oft wird nach neuen Eingabegeräten gesehen
#[cfg(target_os = "linux")]
const RESCAN: std::time::Duration = std::time::Duration::from_secs(5);

/// Liest alle Touch-/Tastengeräte mit und ruft `on_input` bei jeder Eingabe.
/// Neue Geräte kommen alle [`RESCAN`] dazu. Nur Linux; die Ereignisse
/// bleiben für Slint erhalten. Gibt die Zahl der Geräte beim Start zurück.
#[cfg(target_os = "linux")]
pub fn watch_input(on_input: impl Fn() + Send + Sync + 'static) -> usize {
    use std::collections::HashSet;
    use std::sync::{Arc, Mutex};
    let on_input: Arc<dyn Fn() + Send + Sync> = Arc::new(on_input);
    let watched: Arc<Mutex<HashSet<PathBuf>>> = Arc::default();
    let n = scan_inputs(&on_input, &watched);
    let spawned = std::thread::Builder::new()
        .name("input-scan".into())
        .spawn(move || {
            loop {
                std::thread::sleep(RESCAN);
                scan_inputs(&on_input, &watched);
            }
        });
    if let Err(e) = spawned {
        log::warn!("Eingabegeräte werden nicht neu erfasst: {e}");
    }
    n
}

#[cfg(target_os = "linux")]
fn scan_inputs(
    on_input: &std::sync::Arc<dyn Fn() + Send + Sync>,
    watched: &std::sync::Arc<std::sync::Mutex<std::collections::HashSet<PathBuf>>>,
) -> usize {
    use std::io::Read;
    let Ok(dir) = std::fs::read_dir("/dev/input") else {
        return 0;
    };
    for entry in dir.flatten() {
        let path = entry.path();
        let Some(name) = path
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|n| n.starts_with("event"))
            .map(String::from)
        else {
            continue;
        };
        if watched.lock().is_ok_and(|w| w.contains(&path)) {
            continue;
        }
        let caps =
            std::fs::read_to_string(format!("/sys/class/input/{name}/device/capabilities/ev"))
                .unwrap_or_default();
        if !counts_as_input(&caps) {
            continue;
        }
        let Ok(mut file) = std::fs::File::open(&path) else {
            log::debug!("{} nicht lesbar", path.display());
            continue;
        };
        if let Ok(mut w) = watched.lock() {
            w.insert(path.clone());
        }
        let cb = on_input.clone();
        let w = watched.clone();
        let p = path.clone();
        let spawned = std::thread::Builder::new()
            .name("input-watch".into())
            .spawn(move || {
                let size = std::mem::size_of::<libc::input_event>();
                let mut buf = vec![0u8; size * 16];
                loop {
                    match file.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => {
                            if has_activity(&buf[..n], size) {
                                cb();
                            }
                        }
                        Err(e) => {
                            log::info!("{}: {e}", p.display());
                            break;
                        }
                    }
                }
                // Gerät weg: beim nächsten Durchgang wieder erfassen
                if let Ok(mut w) = w.lock() {
                    w.remove(&p);
                }
            });
        match spawned {
            Ok(_) => log::info!("Eingabegerät beobachtet: {}", path.display()),
            Err(e) => {
                log::warn!("{}: {e}", path.display());
                if let Ok(mut w) = watched.lock() {
                    w.remove(&path);
                }
            }
        }
    }
    watched.lock().map(|w| w.len()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn falls_asleep_after_timeout_and_wakes_on_touch() {
        let mut t = SleepTimer::new(120_000, 0);
        assert!(!t.tick(119_999));
        assert!(t.tick(120_000));
        assert!(t.asleep());
        assert!(!t.tick(500_000), "nur einmal einschlafen");
        // Weckende Berührung: meldet "geweckt", die Berührung zählt nicht als Aktion
        assert!(t.activity(500_100));
        assert!(!t.asleep());
        // weitere Berührung: normal
        assert!(!t.activity(500_200));
        assert!(!t.tick(620_199));
        assert!(t.tick(620_200));
    }

    #[test]
    fn touch_keeps_it_awake() {
        let mut t = SleepTimer::new(10_000, 0);
        for now in (0..100_000).step_by(5_000) {
            t.activity(now);
            assert!(!t.tick(now + 4_999));
        }
    }

    fn fake_sysfs(name: &str, bl_power_writable: bool) -> PathBuf {
        let root = std::env::temp_dir().join(format!("cassetto-bl-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dev = root.join("panel_backlight@1");
        std::fs::create_dir_all(&dev).unwrap();
        std::fs::write(dev.join("brightness"), "15\n").unwrap();
        std::fs::write(dev.join("max_brightness"), "31\n").unwrap();
        if bl_power_writable {
            std::fs::write(dev.join("bl_power"), "0\n").unwrap();
        } else {
            // Ordner statt Datei: Schreiben scheitert wie ohne Recht
            std::fs::create_dir_all(dev.join("bl_power")).unwrap();
        }
        root
    }

    #[test]
    fn backlight_uses_bl_power() {
        let root = fake_sysfs("blp", true);
        let mut b = Backlight::detect(&root).unwrap();
        b.set_on(false).unwrap();
        assert!(
            b.describe().starts_with("bl_power=1 brightness=15"),
            "{}",
            b.describe()
        );
        b.set_on(true).unwrap();
        assert!(b.describe().starts_with("bl_power=0"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn backlight_falls_back_to_brightness() {
        let root = fake_sysfs("br", false);
        let mut b = Backlight::detect(&root).unwrap();
        b.set_on(false).unwrap();
        assert!(b.describe().ends_with("brightness=0"), "{}", b.describe());
        b.set_on(true).unwrap();
        assert!(b.describe().ends_with("brightness=15"), "{}", b.describe());
        let _ = std::fs::remove_dir_all(root);
    }

    /// B1: Neustart im Schlaf ließ bl_power=1 bzw. brightness=0 stehen.
    #[test]
    fn ensure_on_after_restart_in_sleep() {
        let root = fake_sysfs("restart", true);
        let dev = root.join("panel_backlight@1");
        std::fs::write(dev.join("bl_power"), "1\n").unwrap();
        std::fs::write(dev.join("brightness"), "0\n").unwrap();
        let mut b = Backlight::detect(&root).unwrap();
        b.ensure_on().unwrap();
        assert_eq!(b.describe(), "bl_power=0 brightness=31");
        // schon an: nichts zu tun
        b.ensure_on().unwrap();
        assert_eq!(b.describe(), "bl_power=0 brightness=31");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn ensure_on_reports_errors_and_still_fixes_brightness() {
        let root = fake_sysfs("restart-ro", false);
        let dev = root.join("panel_backlight@1");
        std::fs::write(dev.join("brightness"), "0\n").unwrap();
        let mut b = Backlight::detect(&root).unwrap();
        let err = b.ensure_on().unwrap_err();
        assert!(err.contains("bl_power"), "{err}");
        assert!(b.describe().ends_with("brightness=31"), "{}", b.describe());
        // set_on(true) ohne vorheriges Ausschalten prüft dasselbe
        std::fs::write(dev.join("brightness"), "0\n").unwrap();
        assert!(b.set_on(true).is_err());
        assert!(b.describe().ends_with("brightness=31"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn backlight_level_read_and_set() {
        let root = fake_sysfs("level", true);
        let mut b = Backlight::detect(&root).unwrap();
        assert_eq!(b.level(), Some(15));
        assert_eq!(b.max_level(), Some(31));
        b.set_level(2).unwrap();
        assert_eq!(b.level(), Some(2));
        assert_eq!(b.describe(), "bl_power=0 brightness=2");
        // nie über max_brightness
        b.set_level(99).unwrap();
        assert_eq!(b.level(), Some(31));
        // Schlaf und Wecken danach wie gewohnt (bl_power, Stufe bleibt)
        b.set_level(5).unwrap();
        b.set_on(false).unwrap();
        b.set_on(true).unwrap();
        assert_eq!(b.describe(), "bl_power=0 brightness=5");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn light_from_sleep_and_back_without_flash() {
        // bl_power beschreibbar
        let root = fake_sysfs("wl-blp", true);
        let mut b = Backlight::detect(&root).unwrap();
        b.set_on(false).unwrap();
        assert_eq!(b.normal_level(), Some(15));
        b.on_at_level(7).unwrap();
        assert_eq!(b.describe(), "bl_power=0 brightness=7");
        b.off_with_level(15).unwrap();
        assert_eq!(b.describe(), "bl_power=1 brightness=15");
        b.set_on(true).unwrap();
        assert_eq!(b.describe(), "bl_power=0 brightness=15");
        let _ = std::fs::remove_dir_all(root);
        // nur brightness: Schlaf = 0, gemerkte Stufe gilt
        let root = fake_sysfs("wl-br", false);
        let mut b = Backlight::detect(&root).unwrap();
        b.set_on(false).unwrap();
        assert_eq!(b.level(), Some(0));
        assert_eq!(b.normal_level(), Some(15));
        b.on_at_level(7).unwrap();
        assert_eq!(b.level(), Some(7));
        b.off_with_level(15).unwrap();
        assert_eq!(b.level(), Some(0), "aus, nicht 15");
        b.set_on(true).unwrap();
        assert_eq!(b.level(), Some(15));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn backlight_level_unreadable() {
        let root = fake_sysfs("level-bad", true);
        let dev = root.join("panel_backlight@1");
        std::fs::write(dev.join("brightness"), "kaputt\n").unwrap();
        std::fs::remove_file(dev.join("max_brightness")).unwrap();
        let mut b = Backlight::detect(&root).unwrap();
        assert_eq!(b.level(), None);
        assert_eq!(b.max_level(), None);
        // ohne max_brightness: Wert wie angegeben
        b.set_level(7).unwrap();
        assert_eq!(b.level(), Some(7));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn only_touch_and_key_devices_count() {
        // Touch (EV_SYN|EV_KEY|EV_ABS), Tastatur (…|EV_KEY|EV_MSC|EV_LED|EV_REP)
        assert!(counts_as_input("b\n"));
        assert!(counts_as_input("120013"));
        // Kopfhörerbuchse (EV_SYN|EV_SW), Sensor (EV_SYN|EV_ABS), Unsinn
        assert!(!counts_as_input("21"));
        assert!(!counts_as_input("9"));
        assert!(!counts_as_input(""));
        assert!(!counts_as_input("zz"));
    }

    fn event(t: u16) -> [u8; 24] {
        let mut e = [0u8; 24];
        e[16..18].copy_from_slice(&t.to_ne_bytes());
        e
    }

    #[test]
    fn activity_from_touch_keys_and_motion_only() {
        let mut buf = Vec::new();
        buf.extend_from_slice(&event(0)); // EV_SYN
        buf.extend_from_slice(&event(4)); // EV_MSC
        assert!(!has_activity(&buf, 24));
        buf.extend_from_slice(&event(3)); // EV_ABS
        assert!(has_activity(&buf, 24));
        assert!(has_activity(&event(1), 24));
        assert!(!has_activity(&event(5), 24)); // EV_SW
        assert!(!has_activity(&[], 24));
    }

    #[test]
    fn no_backlight_without_devices() {
        let root = std::env::temp_dir().join(format!("cassetto-bl-none-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        assert!(Backlight::detect(&root).is_none());
        assert!(Backlight::detect(Path::new("/does/not/exist")).is_none());
    }
}
