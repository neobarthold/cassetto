//! Eltern-App ohne Gerät ausprobieren (Mac, Screenshots):
//! Beispiel-Bibliothek, Beispielkatalog, Ereignisse auf der Konsole
//! (Kopplungscode erscheint als `CODE 1234`), WLAN/Bluetooth als Attrappe.
//! Sockellicht eingebaut (`CASSETTO_LIGHT_PROBLEM=…`: mit dieser Störung).
//! „Herunterfahren“ beendet das Programm. Mit Nachtlicht zum Ausprobieren:
//! `cargo run -p cassetto-lamp --example nachtlicht`.
//!
//! ```sh
//! cargo run -p cassetto-web --example demo -- /tmp/cassetto-web-demo 8080
//! ```

use std::path::PathBuf;
use std::sync::Arc;

use cassetto_catalog::sample::SampleCatalog;
use cassetto_library::Library;
use cassetto_web::{Shared, WebConfig, WebEvent};

fn main() {
    let mut args = std::env::args().skip(1);
    let dir = PathBuf::from(
        args.next()
            .unwrap_or_else(|| "/tmp/cassetto-web-demo".into()),
    );
    let port: u16 = args.next().and_then(|p| p.parse().ok()).unwrap_or(8080);
    std::fs::create_dir_all(&dir).expect("Ordner");
    let db = dir.join("library.db");
    {
        let mut lib = Library::open(&db).expect("Bibliothek");
        if lib.is_empty().unwrap_or(false) {
            cassetto_library::sample::seed(&mut lib, cassetto_library::unix_now())
                .expect("Beispiel");
        }
    }
    let opener: cassetto_web::Opener = Arc::new(move || Library::open(&db).ok());
    let mut cfg = WebConfig::new(port, dir.join("covers"), "0.3.0-demo");
    cfg.fallback_port = None;
    cfg.lamps = true;
    cfg.paths = cassetto_common::paths::Paths::under(&dir.join("root"));
    let events: cassetto_web::EventSink = Arc::new(|e| match e {
        WebEvent::PairingCode(Some(c)) => println!("CODE {c}"),
        WebEvent::PowerOff => {
            println!("EVENT PowerOff");
            // erst die Antwort ans Handy
            std::thread::spawn(|| {
                std::thread::sleep(std::time::Duration::from_millis(500));
                std::process::exit(0);
            });
        }
        other => println!("EVENT {other:?}"),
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
        problem: std::env::var("CASSETTO_LIGHT_PROBLEM").ok(),
    }));
    println!("http://localhost:{port}");
    cassetto_web::spawn(shared).expect("Thread").join().ok();
}
