//! Lichtstreifen im Sockel: 22 × SK9822 an SPI0. Kennt nur Licht, nicht den
//! Anlass (den kennt `light.rs`).
//!
//! - Eine [`Scene`] sagt, was leuchten soll (Bewegung, Farben, Helligkeit,
//!   Tempo). [`Strip::show`] gibt sie an einen eigenen Thread, der die Bilder
//!   rechnet und weich von der vorigen Szene überblendet.
//! - **Strom:** Jedes Bild geht durch [`limit`], es gibt keinen anderen Weg
//!   zum Streifen. Der ganze Streifen bleibt im Mittel unter [`LIMIT_MA`]
//!   (`light_max_ma` in `cassetto.toml` nur nach unten), sonst reicht der Strom
//!   hinter der 2-A-Sicherung nicht. Gleiche Rechnung wie das Prüfprogramm
//!   `hardware/gehaeuse-v2/licht.py` (Branch `gehaeuse-v2`).
//! - **Dunkel** heißt: ein schwarzes Bild senden und das Gerät freigeben.
//!   Die LEDs halten sonst ihre letzte Farbe, auch wenn die App weg ist.
//!   Deshalb auch beim Programmende ([`Strip::stop`]) und einmal beim Start
//!   (nach einem Absturz).
//! - Ohne Gerätedatei (kein Streifen eingebaut, SPI aus) passiert nichts.
//! - Nur ein Programm steuert den Streifen: Die App sperrt die Gerätedatei,
//!   solange sie leuchtet, `licht.py` ebenso.

use std::fs::File;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cassetto_library::light::{Color, Effect};

pub const LEDS: usize = 22;
/// höchster mittlerer Strom des ganzen Streifens in mA
pub const LIMIT_MA: f64 = 150.0;
/// mA je LED, auch dunkel
const IDLE_MA: f64 = 1.0;
/// mA je Farbe und LED bei voller Helligkeit
const CHANNEL_MA: f64 = 20.0;

pub const DEVICE: &str = "/dev/spidev0.0";
/// Start (4), je LED 4, Ende (4 und ein halber Takt je LED)
const FRAME_BYTES: usize = 4 + 4 * LEDS + 4 + LEDS.div_ceil(16);

/// Abstand der Bilder, solange sich etwas bewegt
const TICK: Duration = Duration::from_millis(25);
/// stehendes Licht so oft auffrischen (Störung auf der Leitung)
const REFRESH: Duration = Duration::from_secs(2);
/// nach einem Fehler so lange warten
const RETRY: Duration = Duration::from_secs(5);
/// Programmende: so lange höchstens auf das dunkle Bild warten
const STOP_WAIT: Duration = Duration::from_millis(500);

/// Rot, Grün, Blau als Lichtmenge von 0 bis 1
pub type Rgb = [f64; 3];
pub type Frame = [Rgb; LEDS];
const DARK: Frame = [[0.0; 3]; LEDS];

/// Farbe aus dem Browser als Lichtmenge
pub fn linear(c: Color) -> Rgb {
    c.map(|v| (v as f64 / 255.0).powf(2.2))
}

/// Prozent, wie das Auge sie sieht, als Lichtmenge
pub fn brightness(percent: f64) -> f64 {
    (percent / 100.0).clamp(0.0, 1.0).powf(2.2)
}

pub fn mix(a: Rgb, b: Rgb, t: f64) -> Rgb {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

/// Was leuchten soll.
#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    pub effect: Effect,
    pub colors: Vec<Rgb>,
    /// Lichtmenge von 0 (aus) bis 1, siehe [`brightness`]
    pub level: f64,
    /// Sekunden je Durchgang
    pub seconds: f64,
    /// von der vorigen Szene so viele Sekunden überblenden
    pub blend: f64,
}

impl Scene {
    pub fn off(blend: f64) -> Self {
        Self {
            effect: Effect::Still,
            colors: Vec::new(),
            level: 0.0,
            seconds: 1.0,
            blend,
        }
    }

    pub fn is_off(&self) -> bool {
        self.level <= 0.0
    }

    /// Bild nach `t` Sekunden
    pub fn frame(&self, t: f64) -> Frame {
        use std::f64::consts::TAU;
        let first = self.colors.first().copied().unwrap_or_default();
        let pass = t / self.seconds.max(1.0);
        let scale = |c: Rgb, v: f64| c.map(|w| w * v * self.level);
        match self.effect {
            Effect::Still => [scale(first, 1.0); LEDS],
            // beginnt hell, wird dunkel und wieder hell
            Effect::Pulse => {
                let v = 0.03 + 0.97 * (0.5 + 0.5 * (TAU * pass).cos()).powf(2.2);
                [scale(first, v); LEDS]
            }
            Effect::Change if self.colors.is_empty() => DARK,
            // jede Farbe die halbe Zeit halten, dann überblenden
            Effect::Change => {
                let n = self.colors.len();
                let i = pass.floor() as usize;
                let v = (pass.fract() * 2.0 - 1.0).max(0.0);
                let c = mix(self.colors[i % n], self.colors[(i + 1) % n], v);
                [scale(c, 1.0); LEDS]
            }
            Effect::Run => std::array::from_fn(|i| {
                let way = (i as f64 / LEDS as f64 - pass + 0.5).rem_euclid(1.0) - 0.5;
                scale(first, 0.02 + 0.98 * (-way * way * 90.0).exp())
            }),
            Effect::Rainbow => std::array::from_fn(|i| {
                let h = pass + i as f64 / LEDS as f64 * 0.25;
                let part = |n: f64| {
                    let v = ((h + n / 3.0).rem_euclid(1.0) * 6.0 - 3.0).abs() - 1.0;
                    v.clamp(0.0, 1.0).powi(2)
                };
                scale([part(0.0), part(2.0), part(1.0)], 1.0)
            }),
        }
    }
}

/// Fertiges Bild: Farbwerte je LED und die Helligkeitsstufe (0..=31) aller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Output {
    pub leds: [[u8; 3]; LEDS],
    pub step: u8,
}

impl Output {
    pub const DARK: Output = Output {
        leds: [[0; 3]; LEDS],
        step: 0,
    };

    /// geschätzter mittlerer Strom des Streifens
    pub fn milliamps(&self) -> f64 {
        let sum: u32 = self.leds.iter().flatten().map(|v| *v as u32).sum();
        LEDS as f64 * IDLE_MA + CHANNEL_MA * self.step as f64 / 31.0 * sum as f64 / 255.0
    }

    /// Bytes für den Streifen: Start, je LED Stufe und Blau, Grün, Rot, dann
    /// Nullen, damit alle LEDs das Bild übernehmen.
    pub fn bytes(&self) -> [u8; FRAME_BYTES] {
        let mut out = [0; FRAME_BYTES];
        for (dst, [r, g, b]) in out[4..].as_chunks_mut::<4>().0.iter_mut().zip(self.leds) {
            dst.copy_from_slice(&[0xE0 | self.step, b, g, r]);
        }
        out
    }
}

/// Bild unter die Stromgrenze bringen. `max_ma` gilt nur unterhalb von
/// [`LIMIT_MA`].
pub fn limit(frame: &Frame, max_ma: f64) -> Output {
    let max_ma = max_ma.min(LIMIT_MA);
    let free = max_ma - LEDS as f64 * IDLE_MA;
    if free <= 0.0 || free.is_nan() {
        return Output::DARK;
    }
    // Stufe, bei der eine Farbe auf allen LEDs das Budget gerade füllt
    let full = free * 31.0 / (LEDS as f64 * CHANNEL_MA);
    let values = frame.map(|c| c.map(|w| if w > 0.0 { w.min(1.0) } else { 0.0 }));
    let sum: f64 = values.iter().flatten().sum();
    let k = if sum > LEDS as f64 {
        LEDS as f64 / sum
    } else {
        1.0
    };
    let peak = k * values.iter().flatten().copied().fold(0.0, f64::max);
    // kleinste Stufe, die reicht: Farben bleiben auch dunkel fein abgestuft,
    // Stromspitzen klein
    let step = (full * peak).ceil().clamp(1.0, 31.0);
    let exact = values.map(|c| c.map(|w| 255.0 * (w * k * full / step).min(1.0)));
    let out = Output {
        leds: exact.map(|c| c.map(|v| v.round_ties_even() as u8)),
        step: step as u8,
    };
    if out.milliamps() <= max_ma {
        return out;
    }
    // Runden darf die Grenze nie reißen
    Output {
        leds: exact.map(|c| c.map(|v| v as u8)),
        ..out
    }
}

/// Szenen über die Zeit (Sekunden seit Start des Threads).
struct Mixer {
    scene: Scene,
    /// Beginn der Bewegung
    since: f64,
    /// Bild beim Wechsel der Szene und Zeitpunkt
    from: Frame,
    changed: f64,
}

impl Mixer {
    fn new() -> Self {
        Self {
            scene: Scene::off(0.0),
            since: 0.0,
            from: DARK,
            changed: 0.0,
        }
    }

    fn set(&mut self, scene: Scene, now: f64) {
        self.from = self.frame(now);
        self.changed = now;
        // gleiche Bewegung (nur Farbe, Helligkeit): läuft ohne Sprung weiter
        if scene.effect != self.scene.effect || scene.seconds != self.scene.seconds {
            self.since = now;
        }
        self.scene = scene;
    }

    fn blending(&self, now: f64) -> bool {
        now - self.changed < self.scene.blend
    }

    fn moving(&self, now: f64) -> bool {
        self.blending(now) || (!self.scene.is_off() && self.scene.effect != Effect::Still)
    }

    fn dark(&self, now: f64) -> bool {
        self.scene.is_off() && !self.blending(now)
    }

    fn frame(&self, now: f64) -> Frame {
        let to = self.scene.frame(now - self.since);
        if !self.blending(now) {
            return to;
        }
        let t = (now - self.changed) / self.scene.blend;
        std::array::from_fn(|i| mix(self.from[i], to[i], t))
    }
}

enum Msg {
    Show(Scene),
    Stop,
}

/// Der Streifen: Thread und letzter Fehler.
pub struct Strip {
    tx: Sender<Msg>,
    thread: std::cell::Cell<Option<std::thread::JoinHandle<()>>>,
    link: Link,
}

/// Zustand für die Eltern-App (aus jedem Thread lesbar).
#[derive(Clone)]
pub struct Link {
    path: PathBuf,
    problem: Arc<Mutex<Option<String>>>,
}

impl Link {
    /// Streifen eingebaut (Gerätedatei da)?
    pub fn available(&self) -> bool {
        self.path.exists()
    }

    /// Warum der Streifen gerade nicht leuchten kann.
    pub fn problem(&self) -> Option<String> {
        self.problem
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn set_problem(&self, p: Option<String>) {
        let mut cur = self.problem.lock().unwrap_or_else(|e| e.into_inner());
        if *cur == p {
            return;
        }
        match &p {
            Some(e) => log::warn!("SOCKELLICHT {}: {e}", self.path.display()),
            None => log::info!("SOCKELLICHT {} wieder erreichbar", self.path.display()),
        }
        *cur = p;
    }

    /// Störung vergessen: Es soll nichts leuchten bzw. der Streifen ist weg.
    fn forget_problem(&self) {
        *self.problem.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

impl Strip {
    pub fn start(path: PathBuf, max_ma: f64) -> Self {
        let link = Link {
            path,
            problem: Arc::default(),
        };
        log::info!(
            "SOCKELLICHT {} {} (höchstens {:.0} mA)",
            link.path.display(),
            if link.available() {
                "gefunden"
            } else {
                "fehlt: kein Lichtstreifen"
            },
            max_ma.min(LIMIT_MA)
        );
        let (tx, rx) = channel();
        let l = link.clone();
        let thread = std::thread::Builder::new()
            .name("sockellicht".into())
            .spawn(move || run(&rx, &l, max_ma))
            .map_err(|e| log::error!("SOCKELLICHT Thread nicht startbar: {e}"))
            .ok();
        Self {
            tx,
            thread: std::cell::Cell::new(thread),
            link,
        }
    }

    pub fn link(&self) -> Link {
        self.link.clone()
    }

    pub fn show(&self, scene: Scene) {
        let _ = self.tx.send(Msg::Show(scene));
    }

    /// Programmende: dunkel, dann fertig (höchstens [`STOP_WAIT`] warten).
    pub fn stop(&self) {
        let _ = self.tx.send(Msg::Stop);
        let Some(t) = self.thread.take() else { return };
        let end = Instant::now() + STOP_WAIT;
        while !t.is_finished() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(5));
        }
        if t.is_finished() {
            let _ = t.join();
        } else {
            log::warn!("SOCKELLICHT Thread endet nicht rechtzeitig");
        }
    }
}

fn run(rx: &Receiver<Msg>, link: &Link, max_ma: f64) {
    let t0 = Instant::now();
    let mut mixer = Mixer::new();
    let mut device: Option<File> = None;
    // beim Start einmal dunkel: Nach einem Absturz leuchtet der Streifen noch
    let mut lit = true;
    loop {
        let now = t0.elapsed().as_secs_f64();
        let dark = mixer.dark(now);
        let mut wait = if mixer.moving(now) { TICK } else { REFRESH };
        if !dark || lit {
            let out = if dark {
                Output::DARK
            } else {
                limit(&mixer.frame(now), max_ma)
            };
            match send(&mut device, &link.path, &out) {
                Ok(()) => {
                    link.set_problem(None);
                    lit = !dark;
                }
                // kein Streifen eingebaut: kein Fehler
                Err(e) if e.kind() == ErrorKind::NotFound => {
                    link.forget_problem();
                    lit = false;
                    wait = RETRY;
                }
                Err(e) => {
                    device = None;
                    link.set_problem(Some(problem_text(&e)));
                    wait = RETRY;
                }
            }
        }
        let msg = if dark && !lit {
            // freigeben, damit `licht.py` den Streifen nehmen kann
            device = None;
            link.forget_problem();
            rx.recv().map_err(|_| RecvTimeoutError::Disconnected)
        } else {
            rx.recv_timeout(wait)
        };
        match msg {
            Ok(Msg::Show(scene)) => mixer.set(scene, t0.elapsed().as_secs_f64()),
            Err(RecvTimeoutError::Timeout) => {}
            Ok(Msg::Stop) | Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    if lit && send(&mut device, &link.path, &Output::DARK).is_ok() {
        log::info!("SOCKELLICHT aus (Programmende)");
    }
}

fn problem_text(e: &std::io::Error) -> String {
    match e.kind() {
        ErrorKind::PermissionDenied => "Dem Cassetto fehlen die Rechte für das Sockellicht".into(),
        ErrorKind::WouldBlock => "Ein anderes Programm steuert gerade das Sockellicht".into(),
        _ => format!("Das Sockellicht antwortet nicht ({e})"),
    }
}

/// Bild senden, vorher bei Bedarf öffnen.
fn send(device: &mut Option<File>, path: &Path, out: &Output) -> std::io::Result<()> {
    let file = match device {
        Some(f) => f,
        None => device.insert(open(path)?),
    };
    // ein Aufruf = eine SPI-Übertragung; ein halbes Bild wäre ein Fehler
    let bytes = out.bytes();
    match file.write(&bytes)? {
        n if n == bytes.len() => Ok(()),
        n => Err(std::io::Error::other(format!(
            "nur {n} von {} Bytes übertragen",
            bytes.len()
        ))),
    }
}

/// Gerät öffnen, für andere Programme sperren und SPI einstellen. Eine
/// gewöhnliche Datei (Tests, Mac) sammelt die Bilder hintereinander.
fn open(path: &Path) -> std::io::Result<File> {
    use std::os::unix::fs::FileTypeExt;
    let spi = std::fs::metadata(path)?.file_type().is_char_device();
    let file = File::options()
        .read(true)
        .write(true)
        .append(!spi)
        .open(path)?;
    file.try_lock().map_err(std::io::Error::from)?;
    #[cfg(target_os = "linux")]
    if spi {
        configure(&file)?;
    }
    Ok(file)
}

/// Modus 0, 8 Bit, 1 MHz (`linux/spi/spidev.h`)
#[cfg(target_os = "linux")]
fn configure(file: &File) -> std::io::Result<()> {
    use std::os::fd::AsRawFd;
    const WR_MODE: libc::c_ulong = 0x4001_6b01;
    const WR_BITS: libc::c_ulong = 0x4001_6b03;
    const WR_SPEED: libc::c_ulong = 0x4004_6b04;
    let (mode, bits, speed) = (0u8, 8u8, 1_000_000u32);
    let fd = file.as_raw_fd();
    // SAFETY: `fd` ist offen, die Zeiger zeigen auf Werte der Größe, die der
    // jeweilige Aufruf liest (u8, u8, u32), und leben bis nach dem Aufruf.
    let ok = unsafe {
        libc::ioctl(fd, WR_MODE as _, &raw const mode) == 0
            && libc::ioctl(fd, WR_BITS as _, &raw const bits) == 0
            && libc::ioctl(fd, WR_SPEED as _, &raw const speed) == 0
    };
    if ok {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Rgb = [1.0, 0.0, 0.0];
    const ORANGE: Rgb = [1.0, 0.2, 0.0];
    const WHITE: Rgb = [1.0; 3];

    fn scene(effect: Effect, color: Rgb) -> Scene {
        Scene {
            effect,
            colors: vec![color],
            level: 1.0,
            seconds: 4.0,
            blend: 0.0,
        }
    }

    /// Zahlen aus `hardware/gehaeuse-v2/licht.py` (`begrenze`): Prüfprogramm
    /// und App leuchten gleich.
    #[test]
    fn same_numbers_as_the_test_script() {
        for (color, percent, max, leds, step) in [
            (RED, 100.0, 150.0, [229, 0, 0], 10),
            (RED, 10.0, 150.0, [15, 0, 0], 1),
            (ORANGE, 10.0, 150.0, [15, 3, 0], 1),
            ([0.5, 0.0, 1.0], 100.0, 150.0, [109, 0, 219], 7),
            (WHITE, 100.0, 150.0, [191, 191, 191], 4),
            (WHITE, 100.0, 50.0, [167, 167, 167], 1),
        ] {
            let k = brightness(percent);
            let out = limit(&[color.map(|w| w * k); LEDS], max);
            assert_eq!((out.leds[0], out.step), (leds, step), "{color:?} {percent}");
        }
    }

    #[test]
    fn no_effect_exceeds_the_limit() {
        for effect in Effect::ALL {
            for color in [RED, ORANGE, WHITE, [0.3, 1.0, 0.7]] {
                let mut s = scene(effect, color);
                s.colors.push(WHITE);
                for max in [150.0, 50.0, 23.0, 1000.0] {
                    for t in 0..400 {
                        let out = limit(&s.frame(t as f64 * 0.05), max);
                        let ma = out.milliamps();
                        assert!(ma <= f64::min(max, 150.0), "{effect:?} {max} {ma}");
                    }
                }
            }
        }
        // auch mit unsinnigen Werten
        for w in [f64::NAN, f64::INFINITY, -1.0, 99.0] {
            assert!(limit(&[[w; 3]; LEDS], 150.0).milliamps() <= 150.0);
        }
        assert_eq!(limit(&[WHITE; LEDS], 22.0), Output::DARK);
        assert!(limit(&[WHITE; LEDS], f64::NAN).milliamps() <= 150.0);
        // das Budget wird genutzt
        assert!(limit(&[RED; LEDS], 150.0).milliamps() > 148.0);
    }

    #[test]
    fn dimming_keeps_the_color_and_never_jumps_up() {
        let mut last = f64::MAX;
        for p in (3..=100).rev() {
            let k = brightness(p as f64);
            let out = limit(&[ORANGE.map(|w| w * k); LEDS], 150.0);
            assert!(out.leds[0][0] > 0, "{p} % leuchtet noch");
            let now = out.milliamps();
            assert!(now <= last * 1.01, "{p} %");
            last = now;
        }
    }

    #[test]
    fn wire_format() {
        let mut out = Output {
            leds: [[1, 2, 3]; LEDS],
            step: 5,
        };
        out.leds[21] = [9, 8, 7];
        let b = out.bytes();
        assert_eq!(b.len(), 98);
        assert_eq!(b[..8], [0, 0, 0, 0, 0xE5, 3, 2, 1]);
        assert_eq!(b[88..92], [0xE5, 7, 8, 9]);
        assert!(b[92..].iter().all(|v| *v == 0));
    }

    #[test]
    fn effects_move_as_described() {
        let red = |s: &Scene, t: f64| s.frame(t)[0][0];
        let p = scene(Effect::Pulse, RED);
        assert!(red(&p, 0.0) > 0.99 && red(&p, 2.0) < 0.04 && red(&p, 4.0) > 0.99);
        // schneller als 1 s je Durchgang geht nicht (kein Blinken)
        let fast = Scene { seconds: 0.1, ..p };
        assert!(red(&fast, 0.5) < 0.04 && red(&fast, 0.1) > 0.7);
        // Punkt startet bei LED 0 und ist nach der halben Zeit gegenüber
        let r = scene(Effect::Run, RED);
        let at = |t: f64| {
            let f = r.frame(t);
            (0..LEDS)
                .max_by(|a, b| f[*a][0].total_cmp(&f[*b][0]))
                .unwrap()
        };
        assert_eq!((at(0.0), at(2.0)), (0, 11));
        let mut c = scene(Effect::Change, RED);
        c.colors.push([0.0, 1.0, 0.0]);
        assert_eq!(c.frame(1.0)[0], RED);
        assert_eq!(c.frame(5.0)[0], [0.0, 1.0, 0.0]);
        assert_eq!(c.frame(9.0)[0], RED);
        c.colors.clear();
        assert_eq!(c.frame(1.0), DARK);
        let rainbow = scene(Effect::Rainbow, RED).frame(0.0);
        assert_ne!(rainbow[0], rainbow[21]);
    }

    #[test]
    fn scenes_blend_without_a_jump() {
        let mut m = Mixer::new();
        assert!(m.dark(0.0) && !m.moving(0.0));
        let mut s = scene(Effect::Still, RED);
        s.blend = 2.0;
        m.set(s, 10.0);
        assert_eq!(m.frame(10.0), DARK);
        assert_eq!(m.frame(11.0)[0][0], 0.5);
        assert!(m.moving(11.0) && !m.moving(12.0));
        // mitten im Überblenden aus: von dort weiter
        m.set(Scene::off(1.0), 11.0);
        assert_eq!(m.frame(11.0)[0][0], 0.5);
        assert!(!m.dark(11.5) && m.dark(12.0));
    }

    #[test]
    fn same_effect_keeps_its_phase() {
        let mut m = Mixer::new();
        m.set(scene(Effect::Pulse, RED), 0.0);
        m.set(scene(Effect::Pulse, WHITE), 2.0);
        assert!(
            m.frame(2.0)[0][0] < 0.04,
            "atmet weiter statt neu zu beginnen"
        );
    }

    fn device(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("cassetto-strip-{name}-{}", std::process::id()));
        std::fs::write(&p, b"").unwrap();
        p
    }

    fn frames(p: &Path) -> Vec<Vec<u8>> {
        std::fs::read(p)
            .unwrap()
            .chunks(FRAME_BYTES)
            .map(<[u8]>::to_vec)
            .collect()
    }

    fn wait_for(what: &str, ok: impl Fn() -> bool) {
        let end = Instant::now() + Duration::from_secs(5);
        while !ok() {
            assert!(Instant::now() < end, "{what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn thread_starts_dark_lights_up_and_ends_dark() {
        let p = device("run");
        let dark = Output::DARK.bytes().to_vec();
        let s = Strip::start(p.clone(), 150.0);
        // nach einem Absturz: der Streifen wird dunkel, dann freigegeben
        wait_for("dunkel beim Start", || frames(&p) == [dark.clone()]);
        wait_for("freigegeben", || File::open(&p).unwrap().try_lock().is_ok());
        s.show(scene(Effect::Still, RED));
        wait_for("leuchtet", || frames(&p).len() > 1);
        assert_eq!(frames(&p)[1][4..8], [0xEA, 0, 0, 229]);
        assert!(File::open(&p).unwrap().try_lock().is_err(), "gesperrt");
        s.stop();
        assert_eq!(frames(&p).last(), Some(&dark));
        std::fs::remove_file(&p).unwrap();
    }

    #[test]
    fn switching_off_sends_one_dark_frame_and_releases() {
        let p = device("off");
        let dark = Output::DARK.bytes().to_vec();
        let s = Strip::start(p.clone(), 150.0);
        wait_for("dunkel beim Start", || frames(&p) == [dark.clone()]);
        s.show(scene(Effect::Still, RED));
        wait_for("leuchtet", || {
            frames(&p)
                .last()
                .is_some_and(|f| f.len() == FRAME_BYTES && *f != dark)
        });
        s.show(Scene::off(0.0));
        wait_for("dunkel", || frames(&p).last() == Some(&dark));
        wait_for("freigegeben", || File::open(&p).unwrap().try_lock().is_ok());
        s.stop();
        // Start, Rot, aus: danach nichts mehr, auch nicht beim Ende
        let f = frames(&p);
        assert_eq!(f.iter().filter(|f| **f == dark).count(), 2);
        assert_eq!((&f[0], f.last()), (&dark, Some(&dark)));
        std::fs::remove_file(&p).unwrap();
    }

    #[test]
    fn missing_strip_is_no_problem_a_busy_one_is() {
        let s = Strip::start("/nicht/da".into(), 150.0);
        s.show(scene(Effect::Still, RED));
        s.stop();
        assert!(!s.link().available());
        assert_eq!(s.link().problem(), None);

        let p = device("busy");
        let other = File::open(&p).unwrap();
        other.try_lock().unwrap();
        let s = Strip::start(p.clone(), 150.0);
        s.show(scene(Effect::Still, RED));
        wait_for("gemeldet", || s.link().problem().is_some());
        assert!(s.link().problem().unwrap().contains("anderes Programm"));
        s.stop();
        assert!(frames(&p).is_empty());
        std::fs::remove_file(&p).unwrap();
    }

    #[test]
    fn a_problem_is_forgotten_when_nothing_shall_shine() {
        let p = device("vergessen");
        let s = Strip::start(p.clone(), 150.0);
        wait_for("dunkel beim Start", || frames(&p).len() == 1);
        wait_for("freigegeben", || File::open(&p).unwrap().try_lock().is_ok());
        let other = File::open(&p).unwrap();
        other.try_lock().unwrap();
        s.show(scene(Effect::Still, RED));
        wait_for("gemeldet", || s.link().problem().is_some());
        s.show(Scene::off(0.0));
        wait_for("vergessen", || s.link().problem().is_none());
        s.stop();
        assert_eq!(frames(&p).len(), 1);
        std::fs::remove_file(&p).unwrap();
    }
}
