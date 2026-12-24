//! Die beiden System-Threads (WLAN, Bluetooth) und ihr Griff
//! [`SystemHandle`] für Oberfläche und Web-Server.
//!
//! Beide Threads binden sich über [`Relink`] an NetworkManager bzw. BlueZ
//! (auch wenn die erst später starten oder neu starten). Ein Panic beendet
//! nur die Schleife: Sie startet nach [`PANIC_PAUSE`] mit frischer Anbindung
//! neu. Bei [`MAX_PANICS`] Panics in [`PANIC_WINDOW`] bricht der Prozess ab,
//! und systemd startet die App neu.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::bt::{Bluetooth, BtCmd, BtCtl, BtEnv, BtState};
use crate::fake::{FakeBluetooth, FakeWifi};
use crate::relink::Relink;
use crate::wifi::{Security, Wifi};
use crate::wifictl::{self, Env, SetupPhase, SetupState, WifiCmd, WifiCtl, WifiState};

/// Pause vor dem Neustart einer System-Schleife nach einem Panic
pub const PANIC_PAUSE: Duration = Duration::from_secs(5);
/// so viele Panics in [`PANIC_WINDOW`]: Prozess abbrechen
pub const MAX_PANICS: usize = 5;
pub const PANIC_WINDOW: Duration = Duration::from_secs(600);

/// Takt des WLAN-Threads (Status, Zeitlimit, Wächter alle 15 s)
const WIFI_TICK: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct SystemState {
    pub wifi: WifiState,
    pub setup: SetupState,
    pub bt: BtState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    /// NetworkManager und BlueZ (Gerät)
    Real,
    /// Attrappen (Mac, Tests, `CASSETTO_SYSTEM=fake`)
    Fake,
}

#[derive(Debug, Clone)]
pub struct Options {
    pub backend: Backend,
    /// zuletzt verbundenes Bluetooth-Gerät (übersteht Neustarts)
    pub bt_last_file: Option<PathBuf>,
    /// Zeitlimit des Hotspots (Standard 10 min)
    pub hotspot_ttl: Duration,
    /// Wartezeit vor dem Ende des Hotspots, damit die Antwort an das Handy
    /// noch hinausgeht
    pub flush_delay: Duration,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            backend: Backend::Real,
            bt_last_file: None,
            hotspot_ttl: wifictl::HOTSPOT_TTL,
            flush_delay: Duration::from_secs(2),
        }
    }
}

enum Msg<C> {
    Cmd(C),
    Stop,
}

type OnChange = Box<dyn Fn() + Send + Sync>;

struct Inner {
    state: Mutex<SystemState>,
    wifi_tx: Mutex<mpsc::Sender<Msg<WifiCmd>>>,
    bt_tx: Mutex<mpsc::Sender<Msg<BtCmd>>>,
    wifi_pending: AtomicUsize,
    on_change: OnChange,
    threads: Mutex<Vec<std::thread::JoinHandle<()>>>,
    backend: Backend,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Griff auf die System-Threads (klonbar, threadsicher).
#[derive(Clone)]
pub struct SystemHandle {
    inner: Arc<Inner>,
}

impl SystemHandle {
    /// Startet beide Threads. `on_change` kommt aus dem jeweiligen Thread,
    /// wenn sich der Zustand geändert hat.
    pub fn start(opts: Options, on_change: impl Fn() + Send + Sync + 'static) -> Self {
        let (wifi_tx, wifi_rx) = mpsc::channel();
        let (bt_tx, bt_rx) = mpsc::channel();
        let inner = Arc::new(Inner {
            state: Mutex::new(SystemState::default()),
            wifi_tx: Mutex::new(wifi_tx),
            bt_tx: Mutex::new(bt_tx),
            wifi_pending: AtomicUsize::new(0),
            on_change: Box::new(on_change),
            threads: Mutex::new(Vec::new()),
            backend: opts.backend,
        });
        let mut threads = Vec::new();
        {
            let inner = inner.clone();
            let opts = opts.clone();
            let t = std::thread::Builder::new()
                .name("wifi".into())
                .spawn(move || {
                    let body = || match opts.backend {
                        Backend::Fake => wifi_loop(FakeWifi::home(), &inner, &wifi_rx, &opts),
                        Backend::Real => wifi_loop(
                            Relink::new("NetworkManager", crate::nm::NmWifi::connect),
                            &inner,
                            &wifi_rx,
                            &opts,
                        ),
                    };
                    if !supervise("WLAN", body, PANIC_PAUSE) {
                        log::error!("WLAN-Thread: zu viele Panics, App wird neu gestartet");
                        std::process::abort();
                    }
                });
            match t {
                Ok(t) => threads.push(t),
                Err(e) => log::error!("WLAN-Thread nicht startbar: {e}"),
            }
        }
        {
            let inner = inner.clone();
            let file = opts.bt_last_file.clone();
            let t = std::thread::Builder::new()
                .name("bluetooth".into())
                .spawn(move || {
                    let body = || {
                        // bei jedem (Neu-)Start frisch lesen
                        let last = file
                            .as_ref()
                            .and_then(|p| std::fs::read_to_string(p).ok())
                            .map(|s| s.trim().to_owned())
                            .filter(|s| !s.is_empty());
                        match opts.backend {
                            Backend::Fake => bt_loop(
                                FakeBluetooth::with_nearby(),
                                &inner,
                                &bt_rx,
                                last,
                                file.clone(),
                            ),
                            Backend::Real => bt_loop(
                                Relink::new("Bluetooth (BlueZ)", crate::bluez::BluezBt::connect),
                                &inner,
                                &bt_rx,
                                last,
                                file.clone(),
                            ),
                        }
                    };
                    if !supervise("Bluetooth", body, PANIC_PAUSE) {
                        log::error!("Bluetooth-Thread: zu viele Panics, App wird neu gestartet");
                        std::process::abort();
                    }
                });
            match t {
                Ok(t) => threads.push(t),
                Err(e) => log::error!("Bluetooth-Thread nicht startbar: {e}"),
            }
        }
        *lock(&inner.threads) = threads;
        Self { inner }
    }

    pub fn state(&self) -> SystemState {
        lock(&self.inner.state).clone()
    }

    pub fn backend(&self) -> Backend {
        self.inner.backend
    }

    pub fn wifi(&self, cmd: WifiCmd) {
        if cmd == WifiCmd::SetupStart {
            // sofort sichtbar (Hotspot-Seite springt nicht zurück, während
            // der WLAN-Thread den Befehl noch nicht gelesen hat); der Thread
            // überschreibt die Phase mit dem echten Stand
            self.set(|s| {
                if s.wifi.available && matches!(s.setup.phase, SetupPhase::Off | SetupPhase::Joined)
                {
                    s.setup.phase = SetupPhase::Starting;
                    s.setup.error = None;
                }
            });
        }
        self.inner.wifi_pending.fetch_add(1, Ordering::SeqCst);
        if lock(&self.inner.wifi_tx).send(Msg::Cmd(cmd)).is_err() {
            self.inner.wifi_pending.fetch_sub(1, Ordering::SeqCst);
        }
    }

    pub fn bt(&self, cmd: BtCmd) {
        let _ = lock(&self.inner.bt_tx).send(Msg::Cmd(cmd));
    }

    /// Einrichtungsseite erreichbar? (Hotspot läuft oder verbindet gerade)
    pub fn portal_active(&self) -> bool {
        matches!(
            lock(&self.inner.state).setup.phase,
            SetupPhase::Hotspot | SetupPhase::Joining
        )
    }

    /// Captive Portal: fremde Host-Namen auf die Einrichtungsseite leiten
    /// (nur solange der Hotspot läuft; danach ist das Heimnetz zurück).
    pub fn captive(&self) -> bool {
        lock(&self.inner.state).setup.phase == SetupPhase::Hotspot
    }

    /// Einrichtungsseite: mit diesem Netz verbinden. Prüft die Eingaben
    /// sofort (Antwort an das Handy), verbindet dann im WLAN-Thread.
    pub fn portal_connect(&self, ssid: &str, password: &str) -> Result<(), String> {
        let st = lock(&self.inner.state).setup.clone();
        if st.phase != SetupPhase::Hotspot {
            return Err("Die Einrichtung läuft gerade nicht".into());
        }
        let security = st
            .networks
            .iter()
            .find(|a| a.ssid == ssid)
            .map(|a| a.security)
            .unwrap_or(if password.is_empty() {
                Security::Open
            } else {
                Security::Psk
            });
        if let Some(problem) = wifictl::check_input(ssid, password, security) {
            return Err(problem);
        }
        self.wifi(WifiCmd::SetupJoin {
            ssid: ssid.to_owned(),
            password: password.to_owned(),
        });
        Ok(())
    }

    /// Gerät neu starten (Attrappe: nur loggen).
    pub fn reboot(&self) -> Result<(), String> {
        match self.inner.backend {
            Backend::Fake => {
                log::info!("Neustart (Attrappe): nichts passiert");
                Ok(())
            }
            Backend::Real => crate::power::reboot(),
        }
    }

    /// Gerät herunterfahren (Attrappe: nur loggen). Blockiert bis zu 10 s.
    pub fn power_off(&self) -> Result<(), String> {
        match self.inner.backend {
            Backend::Fake => {
                log::info!("Herunterfahren (Attrappe): nichts passiert");
                Ok(())
            }
            Backend::Real => crate::power::power_off(),
        }
    }

    /// Threads beenden (Hotspot nicht zurücklassen). Wartet höchstens `wait`.
    pub fn shutdown(&self, wait: Duration) {
        let _ = lock(&self.inner.wifi_tx).send(Msg::Stop);
        let _ = lock(&self.inner.bt_tx).send(Msg::Stop);
        let deadline = Instant::now() + wait;
        let threads = std::mem::take(&mut *lock(&self.inner.threads));
        for t in threads {
            while !t.is_finished() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(20));
            }
            if t.is_finished() {
                let _ = t.join();
            }
        }
    }

    fn set(&self, f: impl FnOnce(&mut SystemState)) {
        let changed = {
            let mut st = lock(&self.inner.state);
            let before = st.clone();
            f(&mut st);
            *st != before
        };
        if changed {
            (self.inner.on_change)();
        }
    }
}

struct WifiEnv<'a> {
    h: SystemHandle,
    t0: Instant,
    pending: &'a AtomicUsize,
}

impl Env for WifiEnv<'_> {
    fn now(&self) -> u64 {
        self.t0.elapsed().as_millis() as u64
    }
    fn sleep(&self, d: Duration) {
        std::thread::sleep(d);
    }
    fn publish(&mut self, wifi: &WifiState, setup: &SetupState) {
        self.h.set(|s| {
            s.wifi = wifi.clone();
            s.setup = setup.clone();
        });
    }
    fn pending(&self) -> bool {
        self.pending.load(Ordering::SeqCst) > 0
    }
}

fn wifi_loop<W: Wifi>(w: W, inner: &Arc<Inner>, rx: &mpsc::Receiver<Msg<WifiCmd>>, opts: &Options) {
    let mut ctl = WifiCtl::new(w);
    ctl.hotspot_ttl = opts.hotspot_ttl;
    ctl.flush_delay = opts.flush_delay;
    let mut env = WifiEnv {
        h: SystemHandle {
            inner: inner.clone(),
        },
        t0: Instant::now(),
        pending: &inner.wifi_pending,
    };
    ctl.start(&mut env);
    let mut last_tick = Instant::now();
    loop {
        let wait = WIFI_TICK.saturating_sub(last_tick.elapsed());
        match rx.recv_timeout(wait) {
            Ok(Msg::Cmd(c)) => {
                inner.wifi_pending.fetch_sub(1, Ordering::SeqCst);
                ctl.handle(c, &mut env);
            }
            Ok(Msg::Stop) | Err(RecvTimeoutError::Disconnected) => {
                ctl.shutdown();
                return;
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
        if last_tick.elapsed() >= WIFI_TICK {
            last_tick = Instant::now();
            ctl.tick(&mut env);
        }
    }
}

struct BluetoothEnv {
    h: SystemHandle,
    t0: Instant,
    file: Option<PathBuf>,
}

impl BtEnv for BluetoothEnv {
    fn now(&self) -> u64 {
        self.t0.elapsed().as_millis() as u64
    }
    fn sleep(&self, d: Duration) {
        std::thread::sleep(d);
    }
    fn publish(&mut self, state: &BtState) {
        self.h.set(|s| s.bt = state.clone());
    }
    fn save_last(&mut self, address: Option<&str>) {
        let Some(p) = &self.file else { return };
        let r = match address {
            Some(a) => std::fs::write(p, format!("{a}\n")),
            None => match std::fs::remove_file(p) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                r => r,
            },
        };
        if let Err(e) = r {
            log::warn!("{}: {e}", p.display());
        }
    }
}

fn bt_loop<B: Bluetooth>(
    b: B,
    inner: &Arc<Inner>,
    rx: &mpsc::Receiver<Msg<BtCmd>>,
    last: Option<String>,
    file: Option<PathBuf>,
) {
    let mut ctl = BtCtl::new(b, last);
    let mut env = BluetoothEnv {
        h: SystemHandle {
            inner: inner.clone(),
        },
        t0: Instant::now(),
        file,
    };
    ctl.start(&mut env);
    let mut last_tick = Instant::now();
    loop {
        let wait = ctl.tick_interval().saturating_sub(last_tick.elapsed());
        match rx.recv_timeout(wait) {
            Ok(Msg::Cmd(c)) => ctl.handle(c, &mut env),
            Ok(Msg::Stop) | Err(RecvTimeoutError::Disconnected) => {
                ctl.shutdown();
                return;
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
        if last_tick.elapsed() >= ctl.tick_interval() {
            last_tick = Instant::now();
            ctl.tick(&mut env);
        }
    }
}

/// Schleife `body` ausführen; nach einem Panic nach `pause` neu starten.
/// `false`: zu viele Panics ([`MAX_PANICS`] in [`PANIC_WINDOW`]).
fn supervise(name: &str, mut body: impl FnMut(), pause: Duration) -> bool {
    let mut panics: Vec<Instant> = Vec::new();
    loop {
        match catch_unwind(AssertUnwindSafe(&mut body)) {
            Ok(()) => return true,
            Err(p) => {
                let msg = p
                    .downcast_ref::<&str>()
                    .map(|s| s.to_string())
                    .or_else(|| p.downcast_ref::<String>().cloned())
                    .unwrap_or_default();
                log::error!("{name}-Thread: Panic ({msg}), starte neu");
                panics.retain(|t| t.elapsed() < PANIC_WINDOW);
                panics.push(Instant::now());
                if panics.len() >= MAX_PANICS {
                    return false;
                }
                std::thread::sleep(pause);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait_until(h: &SystemHandle, what: &str, f: impl Fn(&SystemState) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !f(&h.state()) {
            assert!(Instant::now() < deadline, "{what}: {:?}", h.state());
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn supervisor_restarts_after_panic_and_gives_up_eventually() {
        let mut runs = 0;
        assert!(supervise(
            "Test",
            || {
                runs += 1;
                if runs < 3 {
                    panic!("kaputt {runs}");
                }
            },
            Duration::ZERO,
        ));
        assert_eq!(runs, 3);
        let mut runs = 0;
        assert!(!supervise(
            "Test",
            || {
                runs += 1;
                panic!("immer");
            },
            Duration::ZERO,
        ));
        assert_eq!(runs, MAX_PANICS);
    }

    #[test]
    fn setup_start_shows_starting_at_once() {
        let h = SystemHandle::start(
            Options {
                backend: Backend::Fake,
                flush_delay: Duration::ZERO,
                ..Default::default()
            },
            || {},
        );
        wait_until(&h, "WLAN verbunden", |s| s.wifi.link.connected);
        h.wifi(WifiCmd::SetupStart);
        assert_ne!(h.state().setup.phase, SetupPhase::Off);
        wait_until(&h, "Hotspot", |s| s.setup.phase == SetupPhase::Hotspot);
        h.wifi(WifiCmd::SetupStop);
        wait_until(&h, "aus", |s| s.setup.phase == SetupPhase::Off);
        h.shutdown(Duration::from_secs(2));
    }

    #[test]
    fn threads_with_fakes_run_setup_via_portal() {
        let dir = std::env::temp_dir().join(format!("cassetto-system-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("bluetooth-last");
        let changes = Arc::new(AtomicUsize::new(0));
        let c = changes.clone();
        let h = SystemHandle::start(
            Options {
                backend: Backend::Fake,
                bt_last_file: Some(file.clone()),
                flush_delay: Duration::ZERO,
                ..Default::default()
            },
            move || {
                c.fetch_add(1, Ordering::SeqCst);
            },
        );
        wait_until(&h, "WLAN verbunden", |s| s.wifi.link.connected);
        wait_until(&h, "Bluetooth an", |s| s.bt.powered);
        assert!(!h.portal_active());
        assert!(h.portal_connect("Nachbar", "geheim123").is_err());
        h.wifi(WifiCmd::SetupStart);
        wait_until(&h, "Hotspot", |s| s.setup.phase == SetupPhase::Hotspot);
        assert!(h.portal_active());
        assert!(
            h.portal_connect("Nachbar", "kurz")
                .unwrap_err()
                .contains("8 bis 63")
        );
        h.portal_connect("Nachbar", "geheim123").unwrap();
        wait_until(&h, "verbunden", |s| s.setup.phase == SetupPhase::Joined);
        assert_eq!(h.state().wifi.link.ssid.as_deref(), Some("Nachbar"));

        h.bt(BtCmd::Scan(true));
        wait_until(&h, "gefunden", |s| s.bt.devices.len() == 2);
        h.bt(BtCmd::Pair("11:22:33:44:55:66".into()));
        wait_until(&h, "gekoppelt", |s| s.bt.connected_audio().is_some());
        assert_eq!(
            std::fs::read_to_string(&file).unwrap().trim(),
            "11:22:33:44:55:66"
        );
        assert!(changes.load(Ordering::SeqCst) > 3);
        h.shutdown(Duration::from_secs(2));
        let _ = std::fs::remove_dir_all(dir);
    }
}
