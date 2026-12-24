//! Prüfwerkzeug für das Gerät (per SSH): NetworkManager und BlueZ direkt,
//! ohne Oberfläche.
//!
//! ```sh
//! probe status            # WLAN-Status und gespeicherte Netze
//! probe scan              # Netze in Reichweite
//! probe bt-scan [s]       # Bluetooth-Suche wie die App (BR/EDR, Standard 15 s), nichts koppeln
//! probe bt-scan-all [s]   # dasselbe ohne Filter (auch BLE), nur zum Prüfen
//! probe hotspot [s]       # Hotspot „Cassetto-Setup“ s Sekunden (Standard 60), dann zurück
//! ```
//! Vor `hotspot` unbedingt einen Totmannschalter scharf machen (docs/entwicklung.md).

use std::time::{Duration, Instant};

use cassetto_system::bluez::BluezBt;
use cassetto_system::bt::Bluetooth;
use cassetto_system::nm::NmWifi;
use cassetto_system::wifi::{self, Wifi};

fn main() {
    env_init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let secs = |i: usize, d: u64| {
        args.get(i)
            .and_then(|s| s.parse().ok())
            .map(Duration::from_secs)
            .unwrap_or(Duration::from_secs(d))
    };
    let r = match args.first().map(String::as_str) {
        Some("status") => status(),
        Some("scan") => scan(),
        Some("bt-scan") => bt_scan(secs(1, 15), "bredr"),
        Some("bt-scan-all") => bt_scan(secs(1, 15), "auto"),
        Some("hotspot") => hotspot(secs(1, 60)),
        _ => Err("Aufruf: probe status|scan|bt-scan [s]|bt-scan-all [s]|hotspot [s]".into()),
    };
    if let Err(e) = r {
        eprintln!("FEHLER: {e}");
        std::process::exit(1);
    }
}

fn env_init() {
    // ohne env_logger: Meldungen der Bibliothek auf stderr
    struct L;
    impl log::Log for L {
        fn enabled(&self, m: &log::Metadata) -> bool {
            m.level() <= log::Level::Info
        }
        fn log(&self, r: &log::Record) {
            if self.enabled(r.metadata()) {
                eprintln!("[{}] {}", r.level(), r.args());
            }
        }
        fn flush(&self) {}
    }
    static LOGGER: L = L;
    let _ = log::set_logger(&LOGGER);
    log::set_max_level(log::LevelFilter::Info);
}

fn status() -> Result<(), String> {
    let mut w = NmWifi::connect()?;
    println!("status: {:?}", w.status()?);
    for s in w.saved()? {
        println!("gespeichert: {} (Profil {}, {})", s.ssid, s.id, s.uuid);
    }
    Ok(())
}

fn scan() -> Result<(), String> {
    let mut w = NmWifi::connect()?;
    let t0 = Instant::now();
    let list = wifi::tidy_scan(w.scan()?);
    println!(
        "{} Netze in {:.1} s",
        list.len(),
        t0.elapsed().as_secs_f64()
    );
    for a in list {
        println!("  {:3} % {:?} {}", a.strength, a.security, a.ssid);
    }
    Ok(())
}

fn bt_scan(d: Duration, transport: &str) -> Result<(), String> {
    let mut b = BluezBt::connect()?;
    println!("Adapter: {:?}", b.adapter());
    if !b.adapter().is_some_and(|a| a.powered) {
        b.power_on()?;
        println!("eingeschaltet: {:?}", b.adapter());
    }
    b.discover(transport)?;
    std::thread::sleep(d);
    let _ = b.stop_discovery();
    let list = cassetto_system::bt::tidy_devices(b.devices()?);
    println!("{} Geräte (mit Namen) nach {} s:", list.len(), d.as_secs());
    for x in list {
        println!(
            "  {} {:?} audio={} paired={} rssi={:?}",
            x.address, x.name, x.audio, x.paired, x.rssi
        );
    }
    Ok(())
}

fn hotspot(d: Duration) -> Result<(), String> {
    let mut w = NmWifi::connect()?;
    let aps = wifi::tidy_scan(w.scan()?);
    println!("vorher gesucht: {} Netze", aps.len());
    let pw = wifi::hotspot_password();
    let t0 = Instant::now();
    let r = w.start_hotspot(wifi::HOTSPOT_SSID, &pw);
    println!(
        "Hotspot {}: {:?} nach {:.1} s, Passwort {pw}",
        wifi::HOTSPOT_SSID,
        r,
        t0.elapsed().as_secs_f64()
    );
    println!("status: {:?}", w.status());
    std::thread::sleep(d);
    let t1 = Instant::now();
    println!("stop: {:?}", w.stop_hotspot());
    println!(
        "zurück: {:?} nach {:.1} s",
        w.connect_known(Duration::from_secs(45)),
        t1.elapsed().as_secs_f64()
    );
    println!("status: {:?}", w.status()?);
    r
}
