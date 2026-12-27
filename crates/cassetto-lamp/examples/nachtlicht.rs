//! Nachtlicht ausprobieren, ohne etwas zu bauen: Eltern-App mit Beispielen und
//! virtuelle Lampe in einem Programm, mit Zeitraffer. Beide reden über echtes
//! HTTP miteinander, wie später im WLAN.
//!
//! ```sh
//! cargo run -p cassetto-lamp --example nachtlicht
//! ```
//!
//! Eltern-App auf Port 8080 (auch vom Handy im selben WLAN), Lampe auf Port 8090
//! (nur dieser Rechner). Andere Ports und Ordner: `… -- <ordner> 8080 8090`.
//! Der Ordner merkt sich alles, löschen beginnt von vorn.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use cassetto_catalog::sample::SampleCatalog;
use cassetto_lamp::{Bench, Options, Virtual, page};
use cassetto_library::{Library, wake};
use cassetto_web::{Shared, WebConfig, WebEvent};

/// Testzeit für Cassetto und Lampe, Code für die Eltern-App
struct Desk {
    speed: Mutex<f64>,
    code: Arc<Mutex<Option<String>>>,
    shared: Arc<Shared>,
}

fn now() -> f64 {
    wake::now_unix().unwrap_or_default()
}

impl Bench for Desk {
    fn speed(&self) -> f64 {
        *self.speed.lock().unwrap()
    }

    fn set(&self, to: Option<f64>, speed: f64) {
        let at = to.unwrap_or_else(now);
        if let Some(local) = wake::local_at(at as i64) {
            wake::set_test_clock(local, speed);
            *self.speed.lock().unwrap() = speed;
        }
        // der Cassetto wartet sonst bis zu zwei Sekunden
        self.shared.lamps_changed();
    }

    fn app_code(&self) -> Option<String> {
        self.code.lock().unwrap().clone()
    }
}

/// Adresse dieses Rechners im WLAN. Es geht dabei nichts hinaus.
fn lan() -> Option<std::net::IpAddr> {
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?;
    Some(s.local_addr().ok()?.ip()).filter(|ip| !ip.is_unspecified())
}

fn main() {
    let mut args = std::env::args().skip(1);
    let dir = PathBuf::from(args.next().unwrap_or_else(|| "/tmp/cassetto-probe".into()));
    let mut port = |or| {
        args.next()
            .and_then(|p| p.parse::<u16>().ok())
            .unwrap_or(or)
    };
    let (app, lamp) = (port(8080), port(8090));
    std::fs::create_dir_all(&dir).expect("Ordner");
    let db = dir.join("library.db");
    {
        let mut lib = Library::open(&db).expect("Bibliothek");
        if lib.is_empty().unwrap_or(false) {
            cassetto_library::sample::seed(&mut lib, cassetto_library::unix_now())
                .expect("Beispiel");
            // sonst gäbe es kein Rot und Grün zu sehen
            lib.set_setting(cassetto_library::settings::KEY_WAKE_ENABLED, "1")
                .expect("Aufstehlicht");
        }
    }
    let opener: cassetto_web::Opener = Arc::new(move || Library::open(&db).ok());
    let mut cfg = WebConfig::new(app, dir.join("covers"), "Probe");
    cfg.fallback_port = None;
    cfg.lamps = true;
    cfg.paths = cassetto_common::paths::Paths::under(&dir.join("root"));
    let code = Arc::new(Mutex::new(None));
    let shown = code.clone();
    let events: cassetto_web::EventSink = Arc::new(move |e| match e {
        WebEvent::PairingCode(c) => {
            if let Some(c) = &c {
                println!("Code für die Eltern-App: {c}");
            }
            *shown.lock().unwrap() = c;
        }
        WebEvent::PowerOff => println!("(Herunterfahren gibt es hier nicht)"),
        _ => {}
    });
    let shared =
        Shared::new(cfg, opener, Arc::new(SampleCatalog::default()), events).expect("Server");
    shared.set_system(cassetto_system::SystemHandle::start(
        cassetto_system::Options {
            backend: cassetto_system::Backend::Fake,
            ..Default::default()
        },
        || {},
    ));
    shared.set_light(Arc::new(|| cassetto_web::LightLink {
        available: true,
        problem: None,
    }));
    let desk = Arc::new(Desk {
        speed: Mutex::new(1.0),
        code,
        shared: shared.clone(),
    });
    desk.set(None, 1.0);
    cassetto_web::spawn(shared).expect("Eltern-App");

    let mut o = Options::new(&format!("http://localhost:{app}"), &dir.join("lampe"));
    o.qr = lan().map(|ip| format!("http://{ip}:{app}"));
    o.ticks = Arc::new(now);
    o.bench = Some(desk);
    let phone = o.qr.clone();
    let v = Virtual::start(o).expect("Lampe");
    println!("Eltern-App:  http://localhost:{app}");
    if let Some(p) = phone {
        println!("  am Handy:  {p}");
    }
    println!("Nachtlicht:  http://localhost:{lamp}");
    page::serve(v, lamp).expect("Seite der Lampe");
}
