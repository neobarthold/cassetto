//! Virtuelle Lampe gegen den echten Web-Server, über echtes HTTP: koppeln, neuer
//! Plan nach einer Änderung, WLAN aus, Strom weg, entfernen.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use cassetto_catalog::sample::SampleCatalog;
use cassetto_lamp::{Heat, Options, Virtual};
use cassetto_library::{Library, unix_now};
use cassetto_web::{Shared, WebConfig};

fn wait(what: &str, ready: impl Fn() -> bool) {
    let start = Instant::now();
    while !ready() {
        assert!(start.elapsed() < Duration::from_secs(15), "{what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

struct Home {
    dir: PathBuf,
    url: String,
    lib: Library,
    shared: Arc<Shared>,
}

fn home() -> Home {
    let dir = std::env::temp_dir().join(format!("cassetto-lamp-{}", std::process::id()));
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
    let url = format!("http://127.0.0.1:{port}");
    Home {
        dir,
        url,
        lib,
        shared,
    }
}

#[test]
fn over_real_http() {
    let h = home();
    let v = Virtual::start(Options::new(&h.url, &h.dir.join("lampe"))).unwrap();
    wait("startet", || v.shows() == "ungekoppelt");
    let code = v.code();
    let id = h.lib.add_lamp(&code, "Lina", unix_now()).unwrap();
    wait("erster Plan", || v.revision() == 1);
    wait("leuchtet nach Plan", || {
        !matches!(v.shows(), "ungekoppelt" | "uhr" | "kein_plan")
    });
    let stored = || h.lib.lamp(id).unwrap();
    wait("bestätigt", || stored().confirmed == 1);
    // rund um die Uhr eigenes Licht: kommt sofort an
    let mut l = stored();
    l.settings.follow = false;
    l.settings.own_until = l.settings.own_from;
    h.lib.save_lamp(&l).unwrap();
    h.shared.lamps_changed();
    wait("neuer Plan", || v.revision() == 2 && v.shows() == "eigen");
    // WLAN aus: Sie leuchtet weiter und bekommt nichts Neues
    v.set_wlan(false);
    l.settings.own = false;
    h.lib.save_lamp(&l).unwrap();
    h.shared.lamps_changed();
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!((v.revision(), v.shows()), (2, "eigen"));
    // Strom weg, WLAN noch aus: Uhrzeit unbekannt, also dunkel
    v.set_power(false);
    assert_eq!(v.shows(), "stromlos");
    v.set_power(true);
    wait("ohne Uhr", || v.shows() == "uhr");
    assert_eq!(v.revision(), 2, "Plan noch gespeichert");
    v.set_wlan(true);
    wait("holt den Plan nach", || {
        v.revision() == 3 && v.shows() == "aus"
    });
    v.set_heat(Heat::ZuWarm);
    wait("zu warm", || v.shows() == "zu_warm");
    v.set_heat(Heat::Gut);
    // entfernen löscht auf beiden Seiten
    wait("bestätigt", || stored().confirmed == 3);
    h.lib.remove_lamp(id).unwrap();
    h.shared.lamps_changed();
    wait("vergisst alles", || v.revision() == 0);
    wait("sagt Bescheid", || {
        h.lib.lamp_by_code(&code.lamp()).unwrap().is_none()
    });
    let _ = std::fs::remove_dir_all(&h.dir);
}
