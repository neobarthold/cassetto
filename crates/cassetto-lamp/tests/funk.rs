//! Virtuelle Lampe gegen den echten Web-Server, über echtes HTTP: koppeln, neuer
//! Plan nach einer Änderung, WLAN aus, Strom weg, entfernen.

mod home;

use std::time::Duration;

use cassetto_lamp::{Heat, Options, Virtual};
use cassetto_library::unix_now;
use home::{home, wait};

#[test]
fn over_real_http() {
    let h = home("lamp");
    let url = format!("http://127.0.0.1:{}", h.port);
    let v = Virtual::start(Options::new(&url, &h.dir.join("lampe"))).unwrap();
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
