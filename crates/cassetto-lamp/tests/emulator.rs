//! Firmware des Nachtlichts im Emulator (QEMU) gegen den echten Web-Server:
//! dasselbe Programm wie auf dem Chip, nur mit Netzwerkkarte statt WLAN. Läuft nur
//! auf Wunsch, mit `scripts/nachtlicht-emulator.sh`.

mod home;

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use cassetto_library::unix_now;
use cassetto_light::link::Code;
use cassetto_light::setup::Setup;
use home::{home, wait};

/// Beginn von `fest` in `firmware/nachtlicht/partitions.csv`
const FEST: usize = 0xB000;

struct Chip {
    flash: PathBuf,
    log: PathBuf,
    qemu: Option<Child>,
}

impl Chip {
    /// Neuer Chip mit der Firmware und dem, was der Rechner dazuschreibt
    fn new(dir: &Path, setup: &Setup) -> Self {
        let image = std::env::var("NACHTLICHT_ABBILD").expect("Speicherabbild der Firmware");
        let mut image = std::fs::read(image).unwrap();
        let fest = setup.image().unwrap();
        image[FEST..FEST + fest.len()].copy_from_slice(&fest);
        let flash = dir.join("flash.bin");
        std::fs::write(&flash, image).unwrap();
        Self {
            flash,
            log: dir.join("chip.log"),
            qemu: None,
        }
    }

    fn plug_in(&mut self, network: bool) {
        let _ = std::fs::remove_file(&self.log);
        let qemu = std::env::var("NACHTLICHT_QEMU").expect("Emulator");
        let nic = if network {
            "user,model=open_eth"
        } else {
            "none"
        };
        let child = Command::new(qemu)
            .args([
                "-machine", "esp32c6", "-display", "none", "-monitor", "none",
            ])
            .args(["-nic", nic, "-serial"])
            .arg(format!("file:{}", self.log.display()))
            .arg("-drive")
            .arg(format!("file={},if=mtd,format=raw", self.flash.display()))
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        self.qemu = Some(child);
    }

    /// Stecker ziehen, ohne Vorwarnung
    fn pull_out(&mut self) {
        if let Some(mut q) = self.qemu.take() {
            q.kill().unwrap();
            q.wait().unwrap();
        }
    }

    /// Protokoll seit dem Einstecken
    fn log(&self) -> String {
        String::from_utf8_lossy(&std::fs::read(&self.log).unwrap_or_default()).into()
    }

    fn says(&self, text: &str) -> bool {
        self.log().contains(text)
    }

    /// zuletzt gezeigte Farben, oben auf der Kugel
    fn top(&self) -> [u8; 3] {
        let log = self.log();
        let hex = log
            .lines()
            .rev()
            .filter_map(|l| l.split_once("LED ")?.1.split_once(' '))
            .map(|(_, hex)| hex)
            .find(|hex| hex.len() == 150)
            .unwrap_or_default();
        std::array::from_fn(|i| {
            hex.get(36 + 2 * i..38 + 2 * i)
                .and_then(|h| u8::from_str_radix(h, 16).ok())
                .unwrap_or_default()
        })
    }
}

impl Drop for Chip {
    fn drop(&mut self) {
        self.pull_out();
    }
}

#[test]
#[ignore = "braucht den Emulator, siehe scripts/nachtlicht-emulator.sh"]
fn the_real_firmware_in_the_emulator() {
    let h = home("emulator");
    let code = Code::new(std::array::from_fn(|i| (i * 41 + 3) as u8));
    let mut setup = Setup::new(&code, "Emulator", "streng geheim").unwrap();
    // so heißt der Rechner aus Sicht des Emulators
    setup.cassetto = format!("10.0.2.2:{}", h.port);
    let mut chip = Chip::new(&h.dir, &setup);
    let mut logs = String::new();
    println!("Protokoll: {}", chip.log.display());

    chip.plug_in(true);
    wait("wartet auf den Cassetto", || {
        chip.says("Licht: ungekoppelt") && chip.says("kennt diese Lampe noch nicht")
    });
    wait("atmet weiß", || chip.top().iter().all(|v| *v > 0));

    let id = h.lib.add_lamp(&code, "Lina", unix_now()).unwrap();
    let stored = || h.lib.lamp(id).unwrap();
    wait("gekoppelt", || {
        chip.says("Gekoppelt") && stored().confirmed == 1
    });
    // rund um die Uhr rotes eigenes Licht: kommt sofort an
    let mut l = stored();
    l.settings.follow = false;
    l.settings.own_until = l.settings.own_from;
    l.settings.look.colors = vec![[255, 0, 0]];
    h.lib.save_lamp(&l).unwrap();
    h.shared.lamps_changed();
    wait("eigenes Licht", || {
        chip.says("Licht: eigen") && matches!(chip.top(), [r, 0, 0] if r > 0)
    });
    wait("bestätigt", || stored().confirmed == 2);
    logs += &chip.log();

    // Stecker raus, ohne Netz wieder rein: Schlüssel noch da, Uhrzeit nicht
    chip.pull_out();
    chip.plug_in(false);
    wait("dunkel ohne Uhr", || chip.says("Licht: uhr"));
    assert_eq!(chip.top(), [0; 3]);
    logs += &chip.log();

    // mit Netz: ohne neues Koppeln weiter
    chip.pull_out();
    chip.plug_in(true);
    wait("leuchtet wieder", || chip.says("Licht: eigen"));
    assert!(!chip.says("Gekoppelt") && !chip.says("ungekoppelt"));

    // Stecker raus, kurz nachdem ein neuer Plan kam: Danach geht es immer weiter. Den
    // Stromausfall genau beim Speichern prüft `cassetto-light/src/store.rs`.
    for i in 0..4 {
        l.settings.look.level = 20 + i * 5;
        h.lib.save_lamp(&l).unwrap();
        h.shared.lamps_changed();
        std::thread::sleep(std::time::Duration::from_millis(120 + 130 * u64::from(i)));
        logs += &chip.log();
        chip.pull_out();
        chip.plug_in(true);
        wait("leuchtet wieder", || chip.says("Licht: eigen"));
        assert!(!chip.says("Gekoppelt"), "Schlüssel verloren");
    }
    wait("hat den letzten Plan", || {
        let l = stored();
        l.revision > 2 && l.confirmed == l.revision
    });

    h.lib.remove_lamp(id).unwrap();
    h.shared.lamps_changed();
    wait("vergisst alles", || chip.says("Entfernt"));
    wait("sagt Bescheid", || {
        h.lib.lamp_by_code(&code.lamp()).unwrap().is_none()
    });
    wait("wird dunkel", || chip.top() == [0; 3]);
    logs += &chip.log();
    chip.pull_out();
    chip.plug_in(true);
    wait("ist wieder frei", || chip.says("Licht: ungekoppelt"));
    logs += &chip.log();

    // Geheimes steht nie im Protokoll, und nichts ist abgestürzt
    let grouped = code.grouped();
    for secret in [code.as_str(), &grouped, "streng geheim", "Emulator"] {
        assert!(!logs.contains(secret), "{secret}");
    }
    assert!(!logs.contains("panicked"), "{logs}");
    let _ = std::fs::remove_dir_all(&h.dir);
}
