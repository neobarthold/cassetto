//! Bluetooth: Typen, Schnittstelle zu BlueZ ([`Bluetooth`], umgesetzt in
//! [`crate::bluez`]) und die Steuerung im eigenen Thread ([`BtCtl`]):
//! suchen, koppeln (vertrauen, verbinden), trennen, entfernen und das zuletzt
//! verbundene Gerät automatisch wieder verbinden.
//!
//! Wissen aus der alten Mello (`bluetooth.py`):
//! - Suche nur über klassisches Bluetooth (BR/EDR): Mit der Standardsuche
//!   (LE) findet der Pi 3 manche Kopfhörer nicht (z. B. AirPods Max).
//! - Während der Suche kann der Adapter nicht koppeln: vorher anhalten.
//! - Koppeln mit einem Agenten „NoInputNoOutput“ (Kopfhörer haben keine
//!   Tasten für einen Code), danach vertrauen, damit sich das Gerät später
//!   selbst verbinden darf.
//! - Wiederverbinden mit Pause nach Fehlschlag (sonst gerät der Adapter des
//!   Pi 3 aus dem Takt).
//!
//! Bewusst weggelassen: Neustart des Bluetooth-Dienstes und `hciconfig`
//! (bräuchte root; die alte Mello brauchte das für A2DP über PipeWire, das es
//! hier noch nicht gibt, siehe docs/entwicklung.md „Bluetooth-Ton“).

use std::time::Duration;

use serde::Serialize;

/// Audio-Senke (A2DP Sink)
pub const AUDIO_SINK_UUID: &str = "0000110b-0000-1000-8000-00805f9b34fb";
const AUDIO_ICONS: [&str; 3] = ["audio-headphones", "audio-headset", "audio-card"];

/// so lange sucht „Suchen“
pub const SCAN_TIME: Duration = Duration::from_secs(30);
/// Takt ohne Suche (Verbindung prüfen, wiederverbinden)
pub const TICK: Duration = Duration::from_secs(5);
/// Takt während der Suche (Liste auffrischen)
pub const SCAN_TICK: Duration = Duration::from_secs(2);
/// Pause nach einem gescheiterten Wiederverbinden
pub const RECONNECT_PAUSE: Duration = Duration::from_secs(30);
/// … nach vielen Fehlschlägen (Kopfhörer liegt ausgeschaltet in der Schublade)
pub const RECONNECT_PAUSE_LONG: Duration = Duration::from_secs(120);
const LONG_AFTER: u32 = 10;
/// höchstens so viele gefundene (nicht gekoppelte) Geräte
const MAX_FOUND: usize = 20;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct BtDevice {
    /// `AA:BB:CC:DD:EE:FF`
    pub address: String,
    pub name: String,
    pub paired: bool,
    pub trusted: bool,
    pub connected: bool,
    /// Kopfhörer/Lautsprecher (A2DP-Senke oder Audio-Symbol)
    pub audio: bool,
    /// Empfang (nur während der Suche)
    pub rssi: Option<i16>,
}

impl BtDevice {
    pub fn is_audio(icon: Option<&str>, uuids: &[String]) -> bool {
        icon.is_some_and(|i| AUDIO_ICONS.contains(&i))
            || uuids
                .iter()
                .any(|u| u.eq_ignore_ascii_case(AUDIO_SINK_UUID))
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AdapterInfo {
    pub powered: bool,
    pub discovering: bool,
}

/// BlueZ (blockierend; läuft im Bluetooth-Thread).
pub trait Bluetooth: Send {
    /// Adapter vorhanden? (`None`: kein Adapter bzw. BlueZ nicht erreichbar)
    fn adapter(&mut self) -> Option<AdapterInfo>;
    fn power_on(&mut self) -> Result<(), String>;
    fn devices(&mut self) -> Result<Vec<BtDevice>, String>;
    fn start_discovery(&mut self) -> Result<(), String>;
    fn stop_discovery(&mut self) -> Result<(), String>;
    fn pair(&mut self, address: &str) -> Result<(), String>;
    fn trust(&mut self, address: &str) -> Result<(), String>;
    fn connect(&mut self, address: &str) -> Result<(), String>;
    fn disconnect(&mut self, address: &str) -> Result<(), String>;
    fn remove(&mut self, address: &str) -> Result<(), String>;
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct BtState {
    /// Adapter und BlueZ erreichbar
    pub available: bool,
    pub powered: bool,
    pub scanning: bool,
    /// gekoppelte zuerst (verbundene vorn), dann gefundene
    pub devices: Vec<BtDevice>,
    /// Adresse, mit der gerade gekoppelt/verbunden wird
    pub busy: Option<String>,
    pub message: Option<String>,
    /// zuletzt verbundenes Gerät (wird automatisch wieder verbunden)
    pub last: Option<String>,
}

impl BtState {
    /// Verbundenes Audio-Gerät (Name)
    pub fn connected_audio(&self) -> Option<&BtDevice> {
        self.devices
            .iter()
            .find(|d| d.paired && d.connected && d.audio)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BtCmd {
    Refresh,
    /// Suche an/aus
    Scan(bool),
    Pair(String),
    Connect(String),
    Disconnect(String),
    Remove(String),
}

pub trait BtEnv {
    fn now(&self) -> u64;
    fn sleep(&self, d: Duration);
    fn publish(&mut self, state: &BtState);
    /// zuletzt verbundenes Gerät merken (übersteht Neustarts)
    fn save_last(&mut self, address: Option<&str>);
}

/// Wann das zuletzt verbundene Gerät wieder versucht wird.
#[derive(Debug, Default)]
pub struct Reconnect {
    next_try: u64,
    failures: u32,
}

impl Reconnect {
    /// Gerät, das jetzt verbunden werden soll (oder keins).
    pub fn due(
        &mut self,
        now: u64,
        devices: &[BtDevice],
        last: Option<&str>,
        busy: bool,
    ) -> Option<String> {
        if devices.iter().any(|d| d.connected && d.audio && d.paired) {
            self.failures = 0;
            return None;
        }
        if busy || now < self.next_try {
            return None;
        }
        let last = last?;
        devices
            .iter()
            .find(|d| d.paired && d.address.eq_ignore_ascii_case(last))
            .map(|d| d.address.clone())
    }

    pub fn result(&mut self, now: u64, ok: bool) {
        if ok {
            self.failures = 0;
            self.next_try = now;
        } else {
            self.failures += 1;
            let pause = if self.failures >= LONG_AFTER {
                RECONNECT_PAUSE_LONG
            } else {
                RECONNECT_PAUSE
            };
            self.next_try = now + pause.as_millis() as u64;
        }
    }

    pub fn failures(&self) -> u32 {
        self.failures
    }
}

/// Liste für die Anzeige: gekoppelte (verbundene zuerst, dann nach Name),
/// danach gefundene mit Namen (Audio zuerst, dann nach Empfang).
pub fn tidy_devices(mut list: Vec<BtDevice>) -> Vec<BtDevice> {
    list.retain(|d| d.paired || (!d.name.is_empty() && !looks_like_address(&d.name)));
    list.sort_by(|a, b| {
        b.paired
            .cmp(&a.paired)
            .then(b.connected.cmp(&a.connected))
            .then(b.audio.cmp(&a.audio))
            .then(b.rssi.unwrap_or(i16::MIN).cmp(&a.rssi.unwrap_or(i16::MIN)))
            .then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    let mut found = 0;
    list.retain(|d| {
        if d.paired {
            return true;
        }
        found += 1;
        found <= MAX_FOUND
    });
    list
}

/// BlueZ nimmt die Adresse als Namen, wenn das Gerät keinen sendet
/// (`AA-BB-CC-…`): solche Einträge helfen niemandem.
fn looks_like_address(name: &str) -> bool {
    name.len() == 17
        && name
            .bytes()
            .all(|b| b.is_ascii_hexdigit() || b == b'-' || b == b':')
}

pub struct BtCtl<B: Bluetooth> {
    b: B,
    pub state: BtState,
    scan_until: Option<u64>,
    reconnect: Reconnect,
}

impl<B: Bluetooth> BtCtl<B> {
    pub fn new(b: B, last: Option<String>) -> Self {
        Self {
            b,
            state: BtState {
                last,
                ..Default::default()
            },
            scan_until: None,
            reconnect: Reconnect::default(),
        }
    }

    pub fn backend(&mut self) -> &mut B {
        &mut self.b
    }

    /// Takt des Threads
    pub fn tick_interval(&self) -> Duration {
        if self.state.scanning { SCAN_TICK } else { TICK }
    }

    fn refresh(&mut self) {
        match self.b.adapter() {
            Some(a) => {
                self.state.available = true;
                self.state.powered = a.powered;
            }
            None => {
                self.state = BtState {
                    last: self.state.last.take(),
                    ..Default::default()
                };
                return;
            }
        }
        match self.b.devices() {
            Ok(d) => self.state.devices = tidy_devices(d),
            Err(e) => log::debug!("Bluetooth-Geräte nicht lesbar: {e}"),
        }
    }

    fn name_of(&self, address: &str) -> String {
        self.state
            .devices
            .iter()
            .find(|d| d.address == address)
            .map(|d| d.name.clone())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| address.to_owned())
    }

    pub fn start(&mut self, env: &mut dyn BtEnv) {
        self.refresh();
        if self.state.available && !self.state.powered {
            match self.b.power_on() {
                Ok(()) => log::info!("Bluetooth eingeschaltet"),
                Err(e) => log::warn!("Bluetooth lässt sich nicht einschalten: {e}"),
            }
            self.refresh();
        }
        if self.state.available {
            log::info!(
                "Bluetooth: {} gekoppelte Geräte, zuletzt verbunden: {}",
                self.state.devices.iter().filter(|d| d.paired).count(),
                self.state.last.as_deref().unwrap_or("–")
            );
        } else {
            log::info!("Bluetooth: kein Adapter bzw. BlueZ nicht erreichbar");
        }
        env.publish(&self.state);
    }

    /// Wie `refresh`, schaltet aber einen wieder erreichbaren Adapter
    /// (BlueZ neu gestartet, später angebunden) ein.
    fn refresh_watch(&mut self) {
        let was = self.state.available;
        self.refresh();
        if !was && self.state.available {
            log::info!("Bluetooth: Adapter erreichbar");
            if !self.state.powered {
                match self.b.power_on() {
                    Ok(()) => log::info!("Bluetooth eingeschaltet"),
                    Err(e) => log::warn!("Bluetooth lässt sich nicht einschalten: {e}"),
                }
                self.refresh();
            }
        }
    }

    pub fn handle(&mut self, cmd: BtCmd, env: &mut dyn BtEnv) {
        if !self.state.available {
            self.refresh_watch();
            if !self.state.available {
                self.state.message = Some("Bluetooth nicht verfügbar".into());
                env.publish(&self.state);
                return;
            }
        }
        match cmd {
            BtCmd::Refresh => self.refresh(),
            BtCmd::Scan(true) => self.scan_on(env),
            BtCmd::Scan(false) => self.scan_off(),
            BtCmd::Pair(a) => self.pair(&a, env),
            BtCmd::Connect(a) => self.connect(&a, env),
            BtCmd::Disconnect(a) => self.disconnect(&a, env),
            BtCmd::Remove(a) => self.remove(&a, env),
        }
        env.publish(&self.state);
    }

    pub fn tick(&mut self, env: &mut dyn BtEnv) {
        let now = env.now();
        if self.scan_until.is_some_and(|u| now >= u) {
            self.scan_off();
        }
        let before = self.state.connected_audio().map(|d| d.address.clone());
        self.refresh_watch();
        let after = self.state.connected_audio().map(|d| d.address.clone());
        if before != after {
            match (&before, &after) {
                (_, Some(a)) => {
                    log::info!("Bluetooth: {} verbunden", self.name_of(a));
                    self.remember(Some(a.clone()), env);
                }
                (Some(b), None) => log::info!("Bluetooth: {} getrennt", self.name_of(b)),
                _ => {}
            }
        }
        if self.state.available
            && self.state.powered
            && !self.state.scanning
            && let Some(a) = self.reconnect.due(
                now,
                &self.state.devices,
                self.state.last.as_deref(),
                self.state.busy.is_some(),
            )
        {
            log::debug!(
                "Bluetooth: verbinde {} wieder (Versuch {})",
                self.name_of(&a),
                self.reconnect.failures() + 1
            );
            let ok = self.b.connect(&a).is_ok();
            self.reconnect.result(env.now(), ok);
            if ok {
                log::info!(
                    "Bluetooth: {} automatisch wieder verbunden",
                    self.name_of(&a)
                );
            }
            self.refresh();
        }
        env.publish(&self.state);
    }

    fn remember(&mut self, address: Option<String>, env: &mut dyn BtEnv) {
        if self.state.last != address {
            env.save_last(address.as_deref());
            self.state.last = address;
        }
    }

    fn scan_on(&mut self, env: &mut dyn BtEnv) {
        if !self.state.powered
            && let Err(e) = self.b.power_on()
        {
            self.state.message = Some("Bluetooth lässt sich nicht einschalten".into());
            log::warn!("Bluetooth einschalten: {e}");
            return;
        }
        match self.b.start_discovery() {
            Ok(()) => {
                log::info!("Bluetooth: Suche gestartet");
                self.state.scanning = true;
                self.state.message = None;
                self.scan_until = Some(env.now() + SCAN_TIME.as_millis() as u64);
            }
            Err(e) => {
                log::warn!("Bluetooth-Suche nicht startbar: {e}");
                self.state.message = Some("Suche nicht möglich".into());
            }
        }
        self.refresh();
    }

    fn scan_off(&mut self) {
        if self.scan_until.take().is_some() || self.state.scanning {
            if let Err(e) = self.b.stop_discovery() {
                log::debug!("Bluetooth: Suche anhalten: {e}");
            }
            let found = self.state.devices.iter().filter(|d| !d.paired).count();
            log::info!("Bluetooth: Suche beendet, {found} Geräte gefunden");
        }
        self.state.scanning = false;
        self.refresh();
    }

    fn busy(&mut self, address: &str, text: String, env: &mut dyn BtEnv) {
        self.state.busy = Some(address.to_owned());
        self.state.message = Some(text);
        env.publish(&self.state);
    }

    fn pair(&mut self, address: &str, env: &mut dyn BtEnv) {
        let name = self.name_of(address);
        // Während der Suche kann der Adapter nicht koppeln
        self.scan_off();
        self.busy(address, format!("Kopple {name} …"), env);
        let mut result = Err(String::new());
        for attempt in 1..=2 {
            result = self.b.pair(address);
            match &result {
                Ok(()) => break,
                Err(e) => {
                    log::info!("Bluetooth: Koppeln mit {name}, Versuch {attempt}: {e}");
                    if attempt == 1 {
                        env.sleep(Duration::from_secs(2));
                    }
                }
            }
        }
        if let Err(e) = result {
            log::warn!("Bluetooth: Koppeln mit {name} fehlgeschlagen: {e}");
            self.state.busy = None;
            self.state.message = Some(format!("Koppeln mit {name} fehlgeschlagen"));
            self.refresh();
            return;
        }
        log::info!("Bluetooth: {name} gekoppelt");
        if let Err(e) = self.b.trust(address) {
            log::warn!("Bluetooth: {name} nicht als vertraut markiert: {e}");
        }
        self.refresh();
        self.connect(address, env);
    }

    fn connect(&mut self, address: &str, env: &mut dyn BtEnv) {
        let name = self.name_of(address);
        self.scan_off();
        self.busy(address, format!("Verbinde {name} …"), env);
        let r = self.b.connect(address);
        self.state.busy = None;
        match r {
            Ok(()) => {
                log::info!("Bluetooth: {name} verbunden");
                self.state.message = Some(format!("Verbunden mit {name}"));
                self.remember(Some(address.to_owned()), env);
                self.reconnect.result(env.now(), true);
            }
            Err(e) => {
                log::warn!("Bluetooth: {name} nicht verbunden: {e}");
                self.state.message = Some(format!("{name} nicht erreichbar – eingeschaltet?"));
            }
        }
        self.refresh();
    }

    fn disconnect(&mut self, address: &str, env: &mut dyn BtEnv) {
        let name = self.name_of(address);
        if let Err(e) = self.b.disconnect(address) {
            log::warn!("Bluetooth: {name} trennen: {e}");
        }
        log::info!("Bluetooth: {name} getrennt (von Hand, kein automatisches Wiederverbinden)");
        self.state.message = Some(format!("{name} getrennt"));
        // Von Hand getrennt: nicht gleich wieder verbinden
        if self.state.last.as_deref() == Some(address) {
            self.remember(None, env);
        }
        self.refresh();
    }

    fn remove(&mut self, address: &str, env: &mut dyn BtEnv) {
        let name = self.name_of(address);
        if let Err(e) = self.b.remove(address) {
            log::warn!("Bluetooth: {name} entfernen: {e}");
            self.state.message = Some(format!("{name} ließ sich nicht entfernen"));
        } else {
            log::info!("Bluetooth: {name} entfernt");
            self.state.message = Some(format!("{name} entfernt"));
        }
        if self.state.last.as_deref() == Some(address) {
            self.remember(None, env);
        }
        self.refresh();
    }

    /// Beim Beenden: Suche anhalten.
    pub fn shutdown(&mut self) {
        if self.state.scanning {
            let _ = self.b.stop_discovery();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::FakeBluetooth;
    use std::cell::Cell;

    #[derive(Default)]
    struct Env {
        now: Cell<u64>,
        saved: Vec<Option<String>>,
    }

    impl BtEnv for Env {
        fn now(&self) -> u64 {
            self.now.get()
        }
        fn sleep(&self, d: Duration) {
            self.now.set(self.now.get() + d.as_millis() as u64);
        }
        fn publish(&mut self, _s: &BtState) {}
        fn save_last(&mut self, a: Option<&str>) {
            self.saved.push(a.map(str::to_owned));
        }
    }

    const KH: &str = "11:22:33:44:55:66";

    #[test]
    fn scan_pair_trust_connect_and_remember() {
        let mut c = BtCtl::new(FakeBluetooth::with_nearby(), None);
        let mut env = Env::default();
        c.start(&mut env);
        assert!(c.state.powered, "Adapter wird eingeschaltet");
        c.handle(BtCmd::Scan(true), &mut env);
        assert!(c.state.scanning);
        let found: Vec<_> = c.state.devices.iter().map(|d| d.name.as_str()).collect();
        // Kopfhörer zuerst; Gerät ohne Namen fehlt
        assert_eq!(found, ["Kopfhörer", "Handy"]);
        c.handle(BtCmd::Pair(KH.into()), &mut env);
        assert!(!c.state.scanning, "Suche vor dem Koppeln angehalten");
        let d = c.backend().device(KH).unwrap();
        assert!(d.paired && d.trusted && d.connected);
        assert_eq!(c.state.last.as_deref(), Some(KH));
        assert_eq!(env.saved, [Some(KH.to_owned())]);
        assert_eq!(c.state.connected_audio().unwrap().name, "Kopfhörer");
        assert_eq!(c.backend().pair_calls, 2, "zweiter Versuch nach Fehlschlag");
    }

    #[test]
    fn scan_stops_by_itself() {
        let mut c = BtCtl::new(FakeBluetooth::with_nearby(), None);
        let mut env = Env::default();
        c.start(&mut env);
        c.handle(BtCmd::Scan(true), &mut env);
        assert_eq!(c.tick_interval(), SCAN_TICK);
        env.now.set(31_000);
        c.tick(&mut env);
        assert!(!c.state.scanning);
        assert!(!c.backend().discovering);
        assert_eq!(c.tick_interval(), TICK);
    }

    #[test]
    fn reconnects_last_device_with_pause_and_not_after_manual_disconnect() {
        let mut b = FakeBluetooth::with_nearby();
        b.make_paired(KH);
        let mut c = BtCtl::new(b, Some(KH.into()));
        let mut env = Env::default();
        c.start(&mut env);
        // Kopfhörer aus: Versuch scheitert, dann 30 s Pause
        c.backend().reachable = false;
        c.tick(&mut env);
        assert_eq!(c.backend().connect_calls, 1);
        env.now.set(10_000);
        c.tick(&mut env);
        assert_eq!(c.backend().connect_calls, 1);
        // eingeschaltet: nach der Pause verbunden
        c.backend().reachable = true;
        env.now.set(31_000);
        c.tick(&mut env);
        assert_eq!(c.backend().connect_calls, 2);
        assert!(c.state.connected_audio().is_some());
        // von Hand getrennt: bleibt getrennt
        c.handle(BtCmd::Disconnect(KH.into()), &mut env);
        assert_eq!(c.state.last, None);
        env.now.set(100_000);
        c.tick(&mut env);
        assert_eq!(c.backend().connect_calls, 2);
        assert!(c.state.connected_audio().is_none());
        // verbinden von Hand merkt es wieder
        c.handle(BtCmd::Connect(KH.into()), &mut env);
        assert_eq!(c.state.last.as_deref(), Some(KH));
        // entfernen vergisst es
        c.handle(BtCmd::Remove(KH.into()), &mut env);
        assert!(c.backend().device(KH).is_none());
        assert_eq!(c.state.last, None);
    }

    #[test]
    fn reconnect_pause_grows() {
        let mut r = Reconnect::default();
        let dev = BtDevice {
            address: KH.into(),
            name: "K".into(),
            paired: true,
            audio: true,
            ..Default::default()
        };
        let mut now = 0;
        for _ in 0..LONG_AFTER {
            assert!(
                r.due(now, std::slice::from_ref(&dev), Some(KH), false)
                    .is_some()
            );
            r.result(now, false);
            now += RECONNECT_PAUSE.as_millis() as u64;
        }
        assert!(
            r.due(now, std::slice::from_ref(&dev), Some(KH), false)
                .is_none()
        );
        now += RECONNECT_PAUSE_LONG.as_millis() as u64;
        assert!(
            r.due(now, std::slice::from_ref(&dev), Some(KH), true)
                .is_none(),
            "busy"
        );
        assert!(r.due(now, &[dev], None, false).is_none(), "nichts gemerkt");
    }
}
