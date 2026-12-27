//! Echter Web-Server des Cassetto für die Tests der Lampe

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use cassetto_catalog::sample::SampleCatalog;
use cassetto_library::Library;
use cassetto_web::{Shared, WebConfig};

pub fn wait(what: &str, ready: impl Fn() -> bool) {
    let start = Instant::now();
    while !ready() {
        assert!(start.elapsed() < Duration::from_secs(15), "{what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

pub struct Home {
    pub dir: PathBuf,
    pub port: u16,
    pub lib: Library,
    pub shared: Arc<Shared>,
}

/// Cassetto mit leerer Bibliothek auf einem freien Port, nur für diesen Rechner
pub fn home(name: &str) -> Home {
    let dir = std::env::temp_dir().join(format!("cassetto-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let db = dir.join("library.db");
    let lib = Library::open(&db).unwrap();
    // freier Port
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .and_then(|l| l.local_addr())
        .unwrap()
        .port();
    let mut cfg = WebConfig::new(port, dir.join("covers"), "test");
    cfg.fallback_port = None;
    cfg.lamps = true;
    cfg.paths = cassetto_common::paths::Paths::under(&dir.join("root"));
    let shared = Shared::new(
        cfg,
        Arc::new(move || Library::open(&db).ok()),
        Arc::new(SampleCatalog::default()),
        Arc::new(|_| {}),
    )
    .unwrap();
    // unabhängig davon, ob der Rechner seine Uhr mit systemd-timesyncd stellt
    shared.set_lamp_clock(Arc::new(cassetto_library::wake::now_unix));
    cassetto_web::spawn(shared.clone()).unwrap();
    Home {
        dir,
        port,
        lib,
        shared,
    }
}
