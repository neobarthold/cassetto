//! Virtuelles Nachtlicht: verhält sich zum Cassetto wie die echte Lampe, nur ohne
//! Hardware. Was es zeigt und fragt, entscheidet [`cassetto_light`], also derselbe
//! Code wie später auf dem Funkchip. Hier steht nur, was dort die Hardware macht:
//! WLAN (HTTP), Speicher (eine Datei), Temperaturfühler, LEDs (eine Seite im
//! Browser, [`page`]).
//!
//! WLAN, Strom, Wärme und „Zurücksetzen“ lassen sich auf der Seite schalten.

pub mod page;
pub mod setup;

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use cassetto_light::http::{self, Answer, Reader};
use cassetto_light::lamp::{Fault, LEDS, Lamp, Memory, PAIR_WAIT_S, Show};
use cassetto_light::link::{Code, Report};
use cassetto_light::plan::Kind;
use cassetto_light::radio::{Heard, Radio, Request};
use cassetto_light::sk9822::Output;
use serde::{Deserialize, Serialize};

/// Bilder je Sekunde
const FPS: u64 = 25;
const LOG_MAX: usize = 60;

/// Uhr der Lampe in Sekunden. Auf dem Chip zählt sie ab dem Einschalten; die
/// Probe am Mac nimmt eine Testzeit, die schneller läuft und springen kann.
pub type Ticks = Arc<dyn Fn() -> f64 + Send + Sync>;

/// Was die Probe am Mac zusätzlich kann: Zeitraffer, und den Code zeigen, der
/// sonst auf dem Display des Cassetto steht
pub trait Bench: Send + Sync {
    fn speed(&self) -> f64;
    /// Tempo ab jetzt; `to`: vorher auf diese Weltzeit stellen
    fn set(&self, to: Option<f64>, speed: f64);
    /// Code für die Eltern-App, solange sie einen will
    fn app_code(&self) -> Option<String>;
}

pub struct Options {
    /// Adresse des Cassetto, z. B. `http://cassetto.local`
    pub cassetto: String,
    /// Adresse im QR-Code (für das Handy), sonst wie `cassetto`
    pub qr: Option<String>,
    /// Ordner für den Speicher der Lampe
    pub dir: PathBuf,
    pub ticks: Ticks,
    pub bench: Option<Arc<dyn Bench>>,
}

impl Options {
    pub fn new(cassetto: &str, dir: &Path) -> Self {
        let start = Instant::now();
        Self {
            cassetto: cassetto.trim_end_matches('/').into(),
            qr: None,
            dir: dir.into(),
            ticks: Arc::new(move || start.elapsed().as_secs_f64()),
            bench: None,
        }
    }
}

/// Datei statt Flash-Speicher. Der Code steht beim echten Gerät auf der
/// Rückseite und kommt aus der Fertigung.
#[derive(Serialize, Deserialize)]
struct Flash {
    code: String,
    #[serde(default)]
    memory: Memory,
}

/// Was der Fühler am Netzteil meldet
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Heat {
    Gut,
    ZuWarm,
    /// Fühler abgerissen
    KeinFuehler,
}

impl Heat {
    fn celsius(self) -> Option<f32> {
        match self {
            Self::Gut => Some(38.0),
            Self::ZuWarm => Some(72.0),
            Self::KeinFuehler => None,
        }
    }
}

/// Eine Zeile im Verlauf
#[derive(Debug, Clone, Serialize)]
pub struct Line {
    /// Weltzeit, falls die Lampe sie kennt
    pub at: Option<f64>,
    pub text: String,
}

struct State {
    /// `None`: ohne Strom
    lamp: Option<Lamp>,
    radio: Radio,
    /// zuletzt gespeichert
    saved: Memory,
    wlan: bool,
    heat: Heat,
    /// letzte gültige Antwort
    heard: Option<Instant>,
    trouble: Option<&'static str>,
    leds: Output<LEDS>,
    shown: String,
    fault: Option<Fault>,
    log: VecDeque<Line>,
    /// zählt bei jedem Schalten hoch: Eine Antwort von vorher zählt nicht mehr
    epoch: u64,
    /// sofort fragen
    hurry: bool,
}

pub struct Virtual {
    options: Options,
    start: Instant,
    state: Mutex<State>,
}

impl Virtual {
    /// Lampe einstecken. Ohne gespeicherten Code bekommt sie einen neuen.
    pub fn start(options: Options) -> std::io::Result<Arc<Self>> {
        std::fs::create_dir_all(&options.dir)?;
        let (code, memory) = match load(&options.dir) {
            Some(f) => f,
            None => (Code::new(random()), Memory::default()),
        };
        let v = Arc::new(Self {
            options,
            start: Instant::now(),
            state: Mutex::new(State {
                lamp: Some(Lamp::new(memory.clone(), 0.0)),
                radio: Radio::new(code),
                saved: memory,
                wlan: true,
                heat: Heat::Gut,
                heard: None,
                trouble: None,
                leds: Output::DARK,
                shown: String::new(),
                fault: None,
                log: VecDeque::new(),
                epoch: 0,
                hurry: true,
            }),
        });
        v.save(&v.lock())?;
        let (a, b) = (v.clone(), v.clone());
        std::thread::Builder::new()
            .name("licht".into())
            .spawn(move || a.light())?;
        std::thread::Builder::new()
            .name("funk".into())
            .spawn(move || b.talk())?;
        Ok(v)
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn beat(&self) -> f64 {
        self.start.elapsed().as_secs_f64()
    }

    fn osc(&self) -> f64 {
        (self.options.ticks)()
    }

    pub fn code(&self) -> Code {
        self.lock().radio.code().clone()
    }

    /// Nummer des gespeicherten Plans (0: keiner)
    pub fn revision(&self) -> u64 {
        self.lock().saved.revision
    }

    /// Was sie gerade zeigt ([`Show::code`]), ohne Strom `stromlos`
    pub fn shows(&self) -> &'static str {
        let s = self.lock();
        s.lamp
            .as_ref()
            .map_or("stromlos", |l| l.show(self.beat(), self.osc()).code())
    }

    fn save(&self, s: &State) -> std::io::Result<()> {
        let flash = Flash {
            code: s.radio.code().as_str().into(),
            memory: s.saved.clone(),
        };
        // erst daneben schreiben: Nach einem Stromausfall ist immer einer der
        // beiden Stände ganz da
        let (tmp, file) = (
            self.options.dir.join("lampe.neu"),
            self.options.dir.join("lampe.json"),
        );
        std::fs::write(&tmp, serde_json::to_vec_pretty(&flash)?)?;
        std::fs::rename(tmp, file)
    }

    fn note(&self, s: &mut State, text: impl Into<String>) {
        let at = s.lamp.as_ref().and_then(|l| l.clock(self.osc()));
        let text = text.into();
        log::info!("{text}");
        s.log.push_back(Line { at, text });
        if s.log.len() > LOG_MAX {
            s.log.pop_front();
        }
    }

    // ------------------------------------------------------------ Licht

    fn light(&self) {
        let mut measured = None::<Instant>;
        loop {
            std::thread::sleep(Duration::from_millis(1000 / FPS));
            let mut s = self.lock();
            let (beat, osc, heat) = (self.beat(), self.osc(), s.heat);
            let Some(lamp) = &mut s.lamp else { continue };
            if measured.is_none_or(|t| t.elapsed() >= Duration::from_secs(1)) {
                measured = Some(Instant::now());
                lamp.guard.measure(heat.celsius(), Some(45.0));
            }
            let leds = lamp.frame(beat, osc);
            let fault = lamp.guard.fault();
            let text = describe(&lamp.show(beat, osc), lamp.guard.locked());
            s.leds = leds;
            // eine Störung sofort melden, nicht erst nach der laufenden Frage
            if fault != s.fault {
                s.fault = fault;
                self.kick(&mut s);
            }
            if text != s.shown {
                self.note(&mut s, format!("Licht: {text}"));
                s.shown = text;
            }
        }
    }

    // ------------------------------------------------------------ Funk

    fn talk(&self) {
        loop {
            let asked = {
                let mut s = self.lock();
                s.hurry = false;
                let (beat, osc) = (self.beat(), self.osc());
                let State {
                    lamp,
                    radio,
                    heat,
                    wlan,
                    ..
                } = &mut *s;
                let q = lamp.as_ref().filter(|_| *wlan).and_then(|l| {
                    let report = Report {
                        version: env!("CARGO_PKG_VERSION").into(),
                        shows: l.show(beat, osc).code().into(),
                        temperature: heat.celsius(),
                    };
                    radio.ask(l, random(), report, beat, osc)
                });
                q.map(|q| (q, s.radio.code().lamp(), s.epoch))
            };
            let Some((request, name, epoch)) = asked else {
                self.wait(1.0);
                continue;
            };
            // eigener Faden, damit „WLAN aus“ das Warten auf die Antwort beendet
            let (tx, rx) = mpsc::channel();
            let base = self.options.cassetto.clone();
            std::thread::spawn(move || {
                let _ = tx.send(send(&base, &name, &request));
            });
            let answer = loop {
                match rx.recv_timeout(Duration::from_millis(50)) {
                    Ok(a) => break a,
                    Err(RecvTimeoutError::Disconnected) => break Err("Anfrage abgebrochen"),
                    Err(RecvTimeoutError::Timeout) if self.lock().epoch != epoch => {
                        break Err("unterbrochen");
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                }
            };
            let pause = {
                let mut s = self.lock();
                if s.epoch != epoch {
                    continue;
                }
                self.hear(&mut s, answer)
            };
            self.wait(pause.into());
        }
    }

    /// Bis zur nächsten Frage; Schalten auf der Seite beendet das Warten.
    fn wait(&self, seconds: f64) {
        let started = Instant::now();
        while started.elapsed().as_secs_f64() < seconds && !self.lock().hurry {
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn hear(&self, s: &mut State, answer: Result<Answer, &'static str>) -> u32 {
        let (beat, osc) = (self.beat(), self.osc());
        let State { lamp, radio, .. } = s;
        let Some(lamp) = lamp else { return 1 };
        let heard = answer.map(|a| radio.hear(lamp, a.status, &a.mac, &a.body, beat, osc));
        let pause = radio.pause(heard.ok(), lamp.clock(osc).is_some());
        let memory = lamp.memory().clone();
        if memory != s.saved {
            s.saved = memory;
            if let Err(e) = self.save(s) {
                log::error!("Speicher der Lampe: {e}");
            }
        }
        let trouble = match heard {
            Err(e) | Ok(Heard::Ignored(e)) => Some(e),
            Ok(Heard::Unknown) => Some("Cassetto kennt diese Lampe noch nicht"),
            Ok(_) => {
                s.heard = Some(Instant::now());
                None
            }
        };
        if trouble != s.trouble {
            match trouble {
                Some(t) => self.note(s, format!("Funk: {t}")),
                None => self.note(s, "Funk: Cassetto antwortet"),
            }
            s.trouble = trouble;
        }
        match heard {
            Ok(Heard::Paired) => self.note(s, "Gekoppelt, Schlüssel gespeichert"),
            Ok(Heard::Plan(n)) => self.note(s, format!("Plan {n} gespeichert")),
            Ok(Heard::Refused(r)) => self.note(s, format!("Plan abgelehnt: {r:?}")),
            Ok(Heard::Forgotten) => self.note(s, "Entfernt: Schlüssel und Plan gelöscht"),
            _ => {}
        }
        pause
    }

    // ------------------------------------------------------------ Schalter

    pub fn set_wlan(&self, on: bool) {
        let mut s = self.lock();
        if s.wlan != on {
            s.wlan = on;
            s.trouble = None;
            self.kick(&mut s);
            self.note(&mut s, if on { "WLAN an" } else { "WLAN aus" });
        }
    }

    /// Strom: Uhr und Arbeitsspeicher sind danach leer, der Speicher bleibt.
    pub fn set_power(&self, on: bool) {
        let mut s = self.lock();
        if s.lamp.is_some() == on {
            return;
        }
        self.kick(&mut s);
        if on {
            s.lamp = Some(Lamp::new(s.saved.clone(), self.beat()));
            s.radio = Radio::new(s.radio.code().clone());
            self.note(&mut s, "Eingesteckt");
        } else {
            self.note(&mut s, "Ausgesteckt");
            s.lamp = None;
            s.leds = Output::DARK;
            s.shown.clear();
        }
        s.heard = None;
        s.trouble = None;
    }

    pub fn set_heat(&self, heat: Heat) {
        self.lock().heat = heat;
    }

    /// Taste an der Lampe: Schlüssel und Plan löschen
    pub fn reset(&self) {
        let mut s = self.lock();
        let beat = self.beat();
        let Some(lamp) = &mut s.lamp else { return };
        lamp.reset(beat);
        s.radio.reset();
        s.saved = Memory::default();
        s.heard = None;
        s.trouble = None;
        if let Err(e) = self.save(&s) {
            log::error!("Speicher der Lampe: {e}");
        }
        self.kick(&mut s);
        self.note(&mut s, "Zurückgesetzt");
    }

    fn kick(&self, s: &mut State) {
        s.epoch += 1;
        s.hurry = true;
    }
}

fn load(dir: &Path) -> Option<(Code, Memory)> {
    let text = std::fs::read(dir.join("lampe.json")).ok()?;
    match serde_json::from_slice::<Flash>(&text) {
        Ok(f) => Code::parse(&f.code).map(|c| (c, f.memory)),
        Err(e) => {
            log::warn!("Speicher der Lampe unlesbar ({e}), sie beginnt von vorn");
            None
        }
    }
}

fn random<const N: usize>() -> [u8; N] {
    let mut b = [0; N];
    getrandom::fill(&mut b).expect("Zufall vom System");
    b
}

/// QR-Code: Kantenlänge und Pfad für `<path d>`
fn qr(text: &str) -> Option<(usize, String)> {
    let code = qrcode::QrCode::new(text.as_bytes()).ok()?;
    let n = code.width();
    let dark = code.to_colors();
    let path = (0..n * n)
        .filter(|i| dark[*i] == qrcode::Color::Dark)
        .map(|i| format!("M{} {}h1v1h-1z", i % n, i / n))
        .collect();
    Some((n, path))
}

fn send(base: &str, lamp: &str, q: &Request) -> Result<Answer, &'static str> {
    const LOST: &str = "Verbindung abgerissen";
    let host = base.trim_start_matches("http://");
    let address = if host.contains(':') {
        host.to_string()
    } else {
        format!("{host}:80")
    };
    let mut stream = address
        .to_socket_addrs()
        .ok()
        .and_then(|mut all| {
            all.find_map(|a| TcpStream::connect_timeout(&a, Duration::from_secs(5)).ok())
        })
        .ok_or("Cassetto nicht erreichbar")?;
    let timeout = Some(Duration::from_secs(40));
    stream.set_read_timeout(timeout).map_err(|_| LOST)?;
    stream
        .write_all(&http::request(host, lamp, q))
        .map_err(|_| LOST)?;
    let (mut reader, mut chunk) = (Reader::default(), [0; 512]);
    loop {
        match stream.read(&mut chunk) {
            Ok(n) if n > 0 => {
                if let Some(answer) = reader.push(&chunk[..n])? {
                    return Ok(answer);
                }
            }
            _ => return Err(LOST),
        }
    }
}

/// Was sie zeigt, als Satz
fn describe(show: &Show, locked: bool) -> String {
    match show {
        Show::Starting => "startet, noch dunkel",
        Show::Fault(Fault::TooWarm) if locked => "zu warm, bleibt aus bis zum Neustart",
        Show::Fault(Fault::TooWarm) => "zu warm, aus",
        Show::Fault(Fault::NoSensor) if locked => "Fühler fehlt, bleibt aus bis zum Neustart",
        Show::Fault(Fault::NoSensor) => "Fühler fehlt, aus",
        Show::Unpaired {
            waiting: true,
            quiet: true,
        } => "dunkel, entfernt und wieder frei",
        Show::Unpaired { waiting: true, .. } => "atmet weiß, wartet auf den Cassetto",
        Show::Unpaired { .. } => {
            return format!(
                "aus, {:.0} Minuten ohne Kopplung. Neu einstecken",
                PAIR_WAIT_S / 60.0
            );
        }
        Show::NoClock => "dunkel, Uhrzeit nicht sicher",
        Show::NoPlan => "dunkel, noch kein Plan",
        Show::Expired => "dunkel, Plan abgelaufen",
        Show::Step(s) => match s.kind {
            Kind::Off => "aus",
            Kind::Red => "rot, liegen bleiben",
            Kind::Dark => "dunkel, Nacht ohne Rot",
            Kind::Rise => "Rot wird zu Grün",
            Kind::Green => "grün, aufstehen",
            Kind::Own => "eigenes Licht",
        },
    }
    .into()
}
