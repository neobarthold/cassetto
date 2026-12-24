//! Anbindung an NetworkManager bzw. BlueZ, die sich selbst erneuert.
//!
//! Läuft der Dienst beim Start der App noch nicht (oder startet er später
//! neu), versucht [`Relink`] alle [`RELINK_EVERY`] eine neue Anbindung. Meldet
//! die bestehende „nicht erreichbar“ (`available()` bzw. `adapter()`), wird sie
//! verworfen und ebenso neu aufgebaut. Kleinere Brüche (neuer Gerätepfad nach
//! einem Neustart von NetworkManager, BlueZ mit neuem Agenten) heilen die
//! Anbindungen selbst ([`crate::nm`], [`crate::bluez`]).

use std::time::{Duration, Instant};

use crate::bt::{AdapterInfo, Bluetooth, BtDevice};
use crate::wifi::{AccessPoint, JoinError, LinkStatus, SavedNetwork, Security, Wifi};

pub const RELINK_EVERY: Duration = Duration::from_secs(30);

type Open<T> = Box<dyn FnMut() -> Result<T, String> + Send>;
type Clock = Box<dyn Fn() -> u64 + Send>;

pub struct Relink<T> {
    what: &'static str,
    open: Open<T>,
    clock: Clock,
    inner: Option<T>,
    last_try: Option<u64>,
    /// Fehlschläge in Folge (nur der erste wird laut geloggt)
    failures: u32,
}

impl<T> Relink<T> {
    /// `open` baut eine Anbindung auf; der erste Versuch kommt beim ersten
    /// Zugriff.
    pub fn new(
        what: &'static str,
        open: impl FnMut() -> Result<T, String> + Send + 'static,
    ) -> Self {
        let t0 = Instant::now();
        Self::with_clock(what, open, move || t0.elapsed().as_millis() as u64)
    }

    /// Wie [`Relink::new`] mit eigener Uhr (ms, monoton; für Tests).
    pub fn with_clock(
        what: &'static str,
        open: impl FnMut() -> Result<T, String> + Send + 'static,
        clock: impl Fn() -> u64 + Send + 'static,
    ) -> Self {
        Self {
            what,
            open: Box::new(open),
            clock: Box::new(clock),
            inner: None,
            last_try: None,
            failures: 0,
        }
    }

    /// Bestehende Anbindung oder (wenn fällig) eine neue.
    pub fn get(&mut self) -> Option<&mut T> {
        if self.inner.is_none() {
            let now = (self.clock)();
            let due = self
                .last_try
                .is_none_or(|t| now.saturating_sub(t) >= RELINK_EVERY.as_millis() as u64);
            if due {
                self.last_try = Some(now);
                match (self.open)() {
                    Ok(t) => {
                        if self.failures > 0 {
                            log::info!("{} wieder erreichbar", self.what);
                        }
                        self.failures = 0;
                        self.inner = Some(t);
                    }
                    Err(e) => {
                        if self.failures == 0 {
                            log::warn!(
                                "{} nicht erreichbar: {e} (neuer Versuch alle {} s)",
                                self.what,
                                RELINK_EVERY.as_secs()
                            );
                        } else {
                            log::debug!("{} nicht erreichbar: {e}", self.what);
                        }
                        self.failures += 1;
                    }
                }
            }
        }
        self.inner.as_mut()
    }

    /// Anbindung taugt nicht mehr: verwerfen, später neu aufbauen.
    pub fn lost(&mut self) {
        if self.inner.take().is_some() {
            log::warn!("{}: Anbindung verloren", self.what);
            self.failures = 1;
            self.last_try = Some((self.clock)());
        }
    }

    pub fn linked(&self) -> bool {
        self.inner.is_some()
    }
}

fn gone<T>(what: &str) -> Result<T, String> {
    Err(format!("{what} nicht erreichbar"))
}

impl<W: Wifi> Wifi for Relink<W> {
    fn available(&mut self) -> bool {
        let ok = match self.get() {
            Some(w) => w.available(),
            None => return false,
        };
        if !ok {
            self.lost();
        }
        ok
    }
    fn status(&mut self) -> Result<LinkStatus, String> {
        match self.get() {
            Some(w) => w.status(),
            None => Ok(LinkStatus::default()),
        }
    }
    fn saved(&mut self) -> Result<Vec<SavedNetwork>, String> {
        match self.get() {
            Some(w) => w.saved(),
            None => gone(self.what),
        }
    }
    fn scan(&mut self) -> Result<Vec<AccessPoint>, String> {
        match self.get() {
            Some(w) => w.scan(),
            None => gone(self.what),
        }
    }
    fn activate(&mut self, uuid: &str, wait: Duration) -> Result<(), JoinError> {
        match self.get() {
            Some(w) => w.activate(uuid, wait),
            None => gone(self.what).map_err(JoinError::Other),
        }
    }
    fn add_network(
        &mut self,
        ssid: &str,
        password: &str,
        security: Security,
        hidden: bool,
    ) -> Result<String, String> {
        match self.get() {
            Some(w) => w.add_network(ssid, password, security, hidden),
            None => gone(self.what),
        }
    }
    fn save(&mut self, uuid: &str) -> Result<(), String> {
        match self.get() {
            Some(w) => w.save(uuid),
            None => gone(self.what),
        }
    }
    fn delete(&mut self, uuid: &str) -> Result<(), String> {
        match self.get() {
            Some(w) => w.delete(uuid),
            None => gone(self.what),
        }
    }
    fn connect_known(&mut self, wait: Duration) -> Result<(), JoinError> {
        match self.get() {
            Some(w) => w.connect_known(wait),
            None => gone(self.what).map_err(JoinError::Other),
        }
    }
    fn kick_known(&mut self) -> Result<(), JoinError> {
        match self.get() {
            Some(w) => w.kick_known(),
            None => gone(self.what).map_err(JoinError::Other),
        }
    }
    fn start_hotspot(&mut self, ssid: &str, password: &str) -> Result<(), String> {
        match self.get() {
            Some(w) => w.start_hotspot(ssid, password),
            None => gone(self.what),
        }
    }
    fn stop_hotspot(&mut self) -> Result<(), String> {
        match self.get() {
            Some(w) => w.stop_hotspot(),
            None => Ok(()),
        }
    }
    fn test_fail_next_join(&mut self) {
        if let Some(w) = self.get() {
            w.test_fail_next_join();
        }
    }
}

impl<B: Bluetooth> Bluetooth for Relink<B> {
    fn adapter(&mut self) -> Option<AdapterInfo> {
        let info = self.get()?.adapter();
        if info.is_none() {
            self.lost();
        }
        info
    }
    fn power_on(&mut self) -> Result<(), String> {
        match self.get() {
            Some(b) => b.power_on(),
            None => gone(self.what),
        }
    }
    fn devices(&mut self) -> Result<Vec<BtDevice>, String> {
        match self.get() {
            Some(b) => b.devices(),
            None => Ok(Vec::new()),
        }
    }
    fn start_discovery(&mut self) -> Result<(), String> {
        match self.get() {
            Some(b) => b.start_discovery(),
            None => gone(self.what),
        }
    }
    fn stop_discovery(&mut self) -> Result<(), String> {
        match self.get() {
            Some(b) => b.stop_discovery(),
            None => Ok(()),
        }
    }
    fn pair(&mut self, address: &str) -> Result<(), String> {
        match self.get() {
            Some(b) => b.pair(address),
            None => gone(self.what),
        }
    }
    fn trust(&mut self, address: &str) -> Result<(), String> {
        match self.get() {
            Some(b) => b.trust(address),
            None => gone(self.what),
        }
    }
    fn connect(&mut self, address: &str) -> Result<(), String> {
        match self.get() {
            Some(b) => b.connect(address),
            None => gone(self.what),
        }
    }
    fn disconnect(&mut self, address: &str) -> Result<(), String> {
        match self.get() {
            Some(b) => b.disconnect(address),
            None => Ok(()),
        }
    }
    fn remove(&mut self, address: &str) -> Result<(), String> {
        match self.get() {
            Some(b) => b.remove(address),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{FakeBluetooth, FakeWifi};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

    struct Rig {
        now: Arc<AtomicU64>,
        opens: Arc<AtomicU32>,
        up: Arc<AtomicBool>,
    }

    impl Rig {
        fn new() -> Self {
            Self {
                now: Arc::new(AtomicU64::new(0)),
                opens: Arc::new(AtomicU32::new(0)),
                up: Arc::new(AtomicBool::new(false)),
            }
        }
        fn relink<T: 'static>(&self, make: fn() -> T) -> Relink<T> {
            let (opens, up, now) = (self.opens.clone(), self.up.clone(), self.now.clone());
            Relink::with_clock(
                "Dienst",
                move || {
                    opens.fetch_add(1, Ordering::SeqCst);
                    if up.load(Ordering::SeqCst) {
                        Ok(make())
                    } else {
                        Err("nicht da".into())
                    }
                },
                move || now.load(Ordering::SeqCst),
            )
        }
        fn advance(&self, ms: u64) {
            self.now.fetch_add(ms, Ordering::SeqCst);
        }
    }

    #[test]
    fn wifi_retries_every_30s_and_after_loss() {
        let rig = Rig::new();
        let mut w = rig.relink(FakeWifi::home);
        assert!(!w.available());
        assert_eq!(rig.opens.load(Ordering::SeqCst), 1);
        rig.up.store(true, Ordering::SeqCst);
        rig.advance(10_000);
        assert!(!w.available(), "noch nicht fällig");
        assert_eq!(rig.opens.load(Ordering::SeqCst), 1);
        rig.advance(20_000);
        assert!(w.available());
        assert_eq!(rig.opens.load(Ordering::SeqCst), 2);
        assert!(w.status().unwrap().connected);
        // Dienst weg: Anbindung verworfen, nach 30 s neu
        w.get().unwrap().up = false;
        assert!(!w.available());
        assert!(!w.linked());
        rig.advance(29_000);
        assert!(!w.available());
        rig.advance(1_000);
        assert!(w.available());
        assert_eq!(rig.opens.load(Ordering::SeqCst), 3);
    }

    #[test]
    fn bluetooth_relinks_and_ctl_powers_on_again() {
        use crate::bt::{BtCtl, BtEnv, BtState};
        struct E;
        impl BtEnv for E {
            fn now(&self) -> u64 {
                0
            }
            fn sleep(&self, _: Duration) {}
            fn publish(&mut self, _: &BtState) {}
            fn save_last(&mut self, _: Option<&str>) {}
        }
        let rig = Rig::new();
        let mut ctl = BtCtl::new(rig.relink(FakeBluetooth::with_nearby), None);
        ctl.start(&mut E);
        assert!(!ctl.state.available);
        rig.up.store(true, Ordering::SeqCst);
        rig.advance(30_000);
        ctl.tick(&mut E);
        assert!(ctl.state.available);
        assert!(ctl.state.powered, "nach dem Wiederkommen eingeschaltet");
    }
}
