//! WLAN-Steuerung im eigenen Thread: Anzeige-Zustand, Umschalten zwischen
//! gespeicherten Netzen, Einrichtung über den Hotspot „Cassetto-Setup“ und der
//! WLAN-Wächter ([`crate::keeper`]).
//!
//! Einrichtung (Wissen aus der alten Mello, `setup_menu.py`):
//! 1. Vor dem Hotspot suchen: Der WLAN-Chip des Pi kann im Hotspot-Betrieb
//!    nicht suchen; die Seite zeigt diese Liste (plus „anderes Netz“).
//! 2. Hotspot (WPA2, 12 Zeichen, auf dem Gerät angezeigt, Profil nur im
//!    Speicher), Einrichtungsseite aus `cassetto-web` auf 10.42.0.1.
//! 3. Handy schickt Netz + Passwort: Antwort geht noch raus, dann endet der
//!    Hotspot (ein Funkteil), neues Profil (erst nur im Speicher), bis zu
//!    [`JOIN_TRIES`] Versuche à [`JOIN_WAIT`] mit [`JOIN_PAUSE`] dazwischen
//!    (NetworkManager gibt einem neuen Netz je Versuch nur einen Handshake;
//!    einer geht auf manchen Geräten verloren und sieht dann aus wie ein
//!    falsches Passwort: Das gilt erst beim zweiten Mal).
//! 4. Klappt es: Profil wird gespeichert, Hotspot bleibt aus. Sonst: neues
//!    Profil wieder weg (bekannte Netze bleiben unberührt), neu suchen,
//!    Hotspot wieder an, Seite und Gerät zeigen den Grund; erneut versuchen
//!    geht.
//! 5. Zeitlimit ([`HOTSPOT_TTL`]), „Abbrechen“ oder Hotspot verschwunden
//!    (zwei Takte lang nicht aktiv, z. B. vom Wächter abgebaut): Hotspot aus,
//!    zurück ins bekannte Netz.
//!
//! Bestehende Profile werden nie geändert, gelöscht oder getrennt.

use std::time::Duration;

use serde::Serialize;

use crate::keeper::{self, Keeper, KeeperAction};
use crate::wifi::{
    AccessPoint, HOTSPOT_ADDRESS, HOTSPOT_SSID, JoinError, LinkStatus, SavedNetwork, Security,
    Wifi, hotspot_password, tidy_saved, tidy_scan,
};

/// Hotspot endet von selbst nach dieser Zeit ohne Erfolg.
pub const HOTSPOT_TTL: Duration = Duration::from_secs(600);
pub const JOIN_TRIES: u32 = 3;
pub const JOIN_WAIT: Duration = Duration::from_secs(45);
/// Pause zwischen zwei Versuchen (Router und Funkteil kommen zur Ruhe)
pub const JOIN_PAUSE: Duration = Duration::from_millis(2500);
/// „Passwort falsch“ gilt erst nach so vielen Ablehnungen (siehe oben)
pub const WRONG_PASSWORD_TRIES: u32 = 2;
/// Hotspot so viele Takte nicht aktiv: Einrichtung beenden
const HOTSPOT_MISSING_TICKS: u32 = 2;
/// Umschalten auf ein gespeichertes Netz
pub const SWITCH_WAIT: Duration = Duration::from_secs(45);
/// „Verbunden“ bleibt so lange auf dem Gerät stehen
const JOINED_SHOWN: Duration = Duration::from_secs(20);
/// gespeicherte Netze neu lesen (sonst nur nach Änderungen)
const SAVED_EVERY: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct WifiState {
    /// WLAN-Gerät und NetworkManager erreichbar
    pub available: bool,
    pub link: LinkStatus,
    pub saved: Vec<SavedNetwork>,
    /// laufende Aktion („Verbinde mit Heim …“)
    pub busy: Option<String>,
    /// Ergebnis der letzten Aktion
    pub message: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SetupPhase {
    #[default]
    Off,
    /// sucht Netze, startet den Hotspot
    Starting,
    /// Hotspot läuft, wartet auf das Handy
    Hotspot,
    /// Hotspot aus, verbindet mit dem gewählten Netz
    Joining,
    /// hat geklappt (wird nach kurzer Zeit wieder `Off`)
    Joined,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct SetupState {
    pub phase: SetupPhase,
    /// Name des Hotspots
    pub ssid: String,
    /// Passwort des Hotspots (nur für das Gerät, nie über die Web-API)
    #[serde(skip)]
    pub password: String,
    /// Adresse der Einrichtungsseite
    pub address: String,
    /// Netze in Reichweite (vor dem Hotspot gesucht)
    pub networks: Vec<AccessPoint>,
    /// Netz, das verbunden wird / wurde / scheiterte
    pub target: Option<String>,
    /// Grund des letzten Fehlschlags
    pub error: Option<String>,
    /// Restzeit des Hotspots
    pub ends_in_s: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WifiCmd {
    Refresh,
    /// gespeichertes Profil (UUID) verbinden
    Activate(String),
    SetupStart,
    SetupStop,
    SetupJoin {
        ssid: String,
        password: String,
    },
    /// nur Attrappe (Test-Ablauf): nächster Versuch scheitert
    TestFailNextJoin,
}

/// Uhr und Rückmeldungen des Threads (in Tests von Hand gesteuert).
pub trait Env {
    /// monotone Zeit in ms
    fn now(&self) -> u64;
    fn sleep(&self, d: Duration);
    /// neuer Zustand für Anzeige und Web-API
    fn publish(&mut self, wifi: &WifiState, setup: &SetupState);
    /// wartet ein Befehl? (lange Abläufe des Wächters brechen dann ab)
    fn pending(&self) -> bool {
        false
    }
}

pub struct WifiCtl<W: Wifi> {
    w: W,
    pub wifi: WifiState,
    pub setup: SetupState,
    keeper: Keeper,
    hotspot_until: Option<u64>,
    joined_at: Option<u64>,
    last_keeper: Option<u64>,
    last_saved: Option<u64>,
    /// Takte in Folge, in denen der Hotspot fehlte
    hotspot_missing: u32,
    /// NetworkManager war schon einmal erreichbar und ist es nicht mehr
    lost: bool,
    /// Zeit für die HTTP-Antwort an das Handy, bevor der Hotspot endet
    pub flush_delay: Duration,
    pub hotspot_ttl: Duration,
}

impl<W: Wifi> WifiCtl<W> {
    pub fn new(w: W) -> Self {
        Self {
            w,
            wifi: WifiState::default(),
            setup: SetupState {
                ssid: HOTSPOT_SSID.into(),
                address: HOTSPOT_ADDRESS.into(),
                ..Default::default()
            },
            keeper: Keeper::default(),
            hotspot_until: None,
            joined_at: None,
            last_keeper: None,
            last_saved: None,
            hotspot_missing: 0,
            lost: false,
            flush_delay: Duration::from_secs(2),
            hotspot_ttl: HOTSPOT_TTL,
        }
    }

    pub fn backend(&mut self) -> &mut W {
        &mut self.w
    }

    fn publish(&mut self, env: &mut dyn Env) {
        let now = env.now();
        self.setup.ends_in_s = self
            .hotspot_until
            .map(|u| u.saturating_sub(now).div_ceil(1000))
            .unwrap_or(0);
        env.publish(&self.wifi, &self.setup);
    }

    fn refresh_link(&mut self) {
        let was = self.wifi.available;
        self.wifi.available = self.w.available();
        if !self.wifi.available {
            if was {
                log::warn!("WLAN: NetworkManager bzw. WLAN-Gerät nicht mehr erreichbar");
                self.lost = true;
            }
            self.wifi.link = LinkStatus::default();
            return;
        }
        if !was {
            if self.lost {
                log::info!("WLAN: NetworkManager wieder erreichbar");
            }
            // gespeicherte Netze beim nächsten Takt sofort neu lesen
            self.last_saved = None;
        }
        match self.w.status() {
            Ok(s) => self.wifi.link = s,
            Err(e) => log::debug!("WLAN-Status nicht lesbar: {e}"),
        }
    }

    fn refresh_saved(&mut self, now: u64) {
        if !self.wifi.available {
            return;
        }
        match self.w.saved() {
            Ok(s) => {
                self.wifi.saved = tidy_saved(s, self.wifi.link.uuid.as_deref());
                self.last_saved = Some(now);
            }
            Err(e) => log::warn!("Gespeicherte WLANs nicht lesbar: {e}"),
        }
    }

    /// Beim Start: übrig gebliebenen Hotspot (Absturz während der
    /// Einrichtung) beenden, Zustand lesen.
    pub fn start(&mut self, env: &mut dyn Env) {
        self.refresh_link();
        if self.wifi.available {
            if self.wifi.link.hotspot {
                log::warn!("WLAN: Hotspot von früher läuft noch, beende ihn");
                self.leave_hotspot(env);
            }
            let now = env.now();
            self.refresh_saved(now);
            log::info!(
                "WLAN: {} ({} gespeicherte Netze)",
                match &self.wifi.link.ssid {
                    Some(s) if self.wifi.link.connected => format!("verbunden mit {s}"),
                    _ => "nicht verbunden".into(),
                },
                self.wifi.saved.len()
            );
        } else {
            log::info!("WLAN: kein WLAN-Gerät bzw. NetworkManager nicht erreichbar");
        }
        self.publish(env);
    }

    pub fn handle(&mut self, cmd: WifiCmd, env: &mut dyn Env) {
        match cmd {
            WifiCmd::Refresh => {
                self.refresh_link();
                let now = env.now();
                self.refresh_saved(now);
            }
            WifiCmd::Activate(uuid) => self.switch_to(&uuid, env),
            WifiCmd::SetupStart => self.setup_start(env),
            WifiCmd::SetupStop => self.setup_stop("abgebrochen", env),
            WifiCmd::SetupJoin { ssid, password } => self.setup_join(ssid, password, env),
            WifiCmd::TestFailNextJoin => self.w.test_fail_next_join(),
        }
        self.publish(env);
    }

    /// Regelmäßig (alle paar Sekunden): Zustand, Zeitlimit, Wächter.
    pub fn tick(&mut self, env: &mut dyn Env) {
        let now = env.now();
        self.refresh_link();
        if self.setup.phase == SetupPhase::Hotspot {
            if self.hotspot_until.is_some_and(|u| now >= u) {
                self.setup_stop("Zeitlimit", env);
            } else if !self.wifi.link.hotspot {
                self.hotspot_missing += 1;
                if self.hotspot_missing >= HOTSPOT_MISSING_TICKS {
                    log::warn!("WLAN-Einrichtung: Hotspot ist nicht mehr aktiv");
                    self.setup_stop("Hotspot verschwunden", env);
                }
            } else {
                self.hotspot_missing = 0;
            }
        }
        if self.setup.phase == SetupPhase::Joined
            && self
                .joined_at
                .is_some_and(|t| now.saturating_sub(t) >= JOINED_SHOWN.as_millis() as u64)
        {
            self.setup.phase = SetupPhase::Off;
            self.setup.target = None;
        }
        if self
            .last_saved
            .is_none_or(|t| now.saturating_sub(t) >= SAVED_EVERY.as_millis() as u64)
        {
            self.refresh_saved(now);
        }
        if self
            .last_keeper
            .is_none_or(|t| now.saturating_sub(t) >= keeper::CHECK_EVERY.as_millis() as u64)
        {
            self.last_keeper = Some(now);
            self.keep(env);
        }
        self.publish(env);
    }

    fn keep(&mut self, env: &mut dyn Env) {
        if !self.wifi.available {
            return;
        }
        let busy = self.setup.phase != SetupPhase::Off || self.wifi.busy.is_some();
        let online = self.wifi.link.connected;
        let action = self
            .keeper
            .check(env.now(), online, busy, !self.wifi.saved.is_empty());
        match action {
            KeeperAction::Nothing => {}
            KeeperAction::Restored { offline_ms, rounds } => log::info!(
                "WLAN-Wächter: wieder verbunden nach {} s ({rounds} eigene Runden)",
                offline_ms / 1000
            ),
            KeeperAction::Rejoin => {
                log::info!(
                    "WLAN-Wächter: offline, verbinde mit bekanntem Netz ({} gespeichert)",
                    self.wifi.saved.len()
                );
                for attempt in 1..=keeper::QUICK_TRIES {
                    match self.w.connect_known(keeper::JOIN_WAIT) {
                        Ok(()) => {
                            log::info!("WLAN-Wächter: Versuch {attempt} angenommen");
                            break;
                        }
                        Err(e) => log::info!("WLAN-Wächter: Versuch {attempt}: {e}"),
                    }
                    self.refresh_link();
                    if self.wifi.link.connected || env.pending() {
                        break;
                    }
                }
                self.keeper.round_done(env.now());
                self.refresh_link();
            }
        }
    }

    fn ssid_of(&self, uuid: &str) -> String {
        self.wifi
            .saved
            .iter()
            .find(|s| s.uuid == uuid)
            .map(|s| s.ssid.clone())
            .unwrap_or_else(|| uuid.to_owned())
    }

    fn switch_to(&mut self, uuid: &str, env: &mut dyn Env) {
        if self.setup.phase != SetupPhase::Off && self.setup.phase != SetupPhase::Joined {
            return;
        }
        let ssid = self.ssid_of(uuid);
        if self.wifi.link.connected && self.wifi.link.uuid.as_deref() == Some(uuid) {
            self.wifi.message = Some(format!("Schon verbunden mit {ssid}"));
            return;
        }
        log::info!("WLAN: wechsle zu {ssid}");
        self.wifi.busy = Some(format!("Verbinde mit {ssid} …"));
        self.wifi.message = None;
        self.publish(env);
        let r = self.w.activate(uuid, SWITCH_WAIT);
        self.wifi.busy = None;
        match r {
            Ok(()) => {
                log::info!("WLAN: verbunden mit {ssid}");
                self.wifi.message = Some(format!("Verbunden mit {ssid}"));
            }
            Err(e) => {
                log::warn!("WLAN: {ssid} nicht verbunden: {e}");
                self.wifi.message = Some(format!("{ssid}: {}", e.text()));
                // zurück ins beste bekannte Netz (sonst übernimmt der Wächter)
                if let Err(e) = self.w.connect_known(keeper::JOIN_WAIT) {
                    log::info!("WLAN: Rückweg ins bekannte Netz: {e}");
                }
            }
        }
        self.refresh_link();
        let now = env.now();
        self.refresh_saved(now);
    }

    fn scan_for_setup(&mut self) {
        match self.w.scan() {
            Ok(aps) => {
                let aps = tidy_scan(aps);
                if !aps.is_empty() || self.setup.networks.is_empty() {
                    self.setup.networks = aps;
                }
            }
            Err(e) => log::warn!("WLAN-Suche fehlgeschlagen: {e}"),
        }
    }

    fn setup_start(&mut self, env: &mut dyn Env) {
        if self.setup.phase != SetupPhase::Off && self.setup.phase != SetupPhase::Joined {
            return;
        }
        if !self.wifi.available {
            self.wifi.message = Some("Kein WLAN verfügbar".into());
            return;
        }
        log::info!("WLAN-Einrichtung: suche Netze, starte Hotspot {HOTSPOT_SSID}");
        self.setup.phase = SetupPhase::Starting;
        self.setup.target = None;
        self.setup.error = None;
        self.wifi.message = None;
        self.publish(env);
        self.scan_for_setup();
        self.setup.password = hotspot_password();
        let pw = self.setup.password.clone();
        match self.w.start_hotspot(HOTSPOT_SSID, &pw) {
            Ok(()) => {
                self.setup.phase = SetupPhase::Hotspot;
                self.hotspot_missing = 0;
                self.hotspot_until = Some(env.now() + self.hotspot_ttl.as_millis() as u64);
                log::info!(
                    "WLAN-Einrichtung: Hotspot läuft ({} Netze in Reichweite)",
                    self.setup.networks.len()
                );
            }
            Err(e) => {
                log::error!("WLAN-Einrichtung: Hotspot nicht startbar: {e}");
                self.setup.phase = SetupPhase::Off;
                self.wifi.message = Some("Hotspot ließ sich nicht starten".into());
                self.leave_hotspot(env);
            }
        }
        self.refresh_link();
    }

    /// Hotspot beenden und zurück ins bekannte Netz.
    fn leave_hotspot(&mut self, env: &mut dyn Env) {
        if let Err(e) = self.w.stop_hotspot() {
            log::warn!("Hotspot nicht beendet: {e}");
        }
        self.hotspot_until = None;
        self.publish(env);
        match self.w.connect_known(keeper::JOIN_WAIT) {
            Ok(()) => log::info!("WLAN: zurück im bekannten Netz"),
            Err(e) => {
                log::info!("WLAN: bekanntes Netz noch nicht verbunden ({e}), Wächter übernimmt")
            }
        }
        self.refresh_link();
    }

    fn setup_stop(&mut self, why: &str, env: &mut dyn Env) {
        match self.setup.phase {
            SetupPhase::Off => return,
            SetupPhase::Joined => {
                self.setup.phase = SetupPhase::Off;
                self.setup.target = None;
                return;
            }
            _ => {}
        }
        log::info!("WLAN-Einrichtung beendet ({why})");
        self.setup.phase = SetupPhase::Off;
        self.setup.target = None;
        self.setup.error = None;
        self.setup.password.clear();
        self.leave_hotspot(env);
        let now = env.now();
        self.refresh_saved(now);
    }

    fn setup_join(&mut self, ssid: String, password: String, env: &mut dyn Env) {
        if self.setup.phase != SetupPhase::Hotspot {
            return;
        }
        let found = self.setup.networks.iter().find(|a| a.ssid == ssid);
        // nicht in der Suchliste: verstecktes Netz (oder außer Reichweite)
        let hidden = found.is_none();
        let security = found.map(|a| a.security).unwrap_or(if password.is_empty() {
            Security::Open
        } else {
            Security::Psk
        });
        if let Some(problem) = check_input(&ssid, &password, security) {
            self.setup.error = Some(problem);
            self.setup.target = Some(ssid);
            return;
        }
        log::info!("WLAN-Einrichtung: verbinde mit {ssid}");
        self.setup.phase = SetupPhase::Joining;
        self.setup.target = Some(ssid.clone());
        self.setup.error = None;
        self.publish(env);
        // Antwort an das Handy noch hinausgehen lassen
        env.sleep(self.flush_delay);
        if let Err(e) = self.w.stop_hotspot() {
            log::warn!("Hotspot nicht beendet: {e}");
        }
        self.hotspot_until = None;
        let result = match self.w.add_network(&ssid, &password, security, hidden) {
            Ok(uuid) => {
                let r = self.join_new(&ssid, &uuid, env);
                match &r {
                    Ok(()) => {
                        if let Err(e) = self.w.save(&uuid) {
                            log::error!("Neues Profil für {ssid} nicht gespeichert: {e}");
                        }
                    }
                    Err(_) => {
                        if let Err(e) = self.w.delete(&uuid) {
                            log::warn!("Neues Profil für {ssid} nicht gelöscht: {e}");
                        }
                    }
                }
                r
            }
            Err(e) => Err(JoinError::Other(e)),
        };
        match result {
            Ok(()) => {
                self.setup.phase = SetupPhase::Joined;
                self.setup.password.clear();
                self.joined_at = Some(env.now());
                self.wifi.message = Some(format!("Verbunden mit {ssid}"));
            }
            Err(e) => {
                log::info!("WLAN-Einrichtung: {ssid} nicht verbunden ({e}), Hotspot kommt zurück");
                self.scan_for_setup();
                let pw = self.setup.password.clone();
                match self.w.start_hotspot(HOTSPOT_SSID, &pw) {
                    Ok(()) => {
                        self.setup.phase = SetupPhase::Hotspot;
                        self.hotspot_missing = 0;
                        self.setup.error = Some(e.text());
                        self.hotspot_until = Some(env.now() + self.hotspot_ttl.as_millis() as u64);
                    }
                    Err(he) => {
                        log::error!("Hotspot nicht wieder startbar: {he}");
                        self.setup.phase = SetupPhase::Off;
                        self.setup.target = None;
                        self.wifi.message = Some(format!("{ssid}: {}", e.text()));
                        self.leave_hotspot(env);
                    }
                }
            }
        }
        self.refresh_link();
        let now = env.now();
        self.refresh_saved(now);
    }

    /// Neues Profil verbinden: bis zu [`JOIN_TRIES`] Versuche, Pause
    /// dazwischen, „Passwort falsch“ erst beim zweiten Mal.
    fn join_new(&mut self, ssid: &str, uuid: &str, env: &mut dyn Env) -> Result<(), JoinError> {
        let mut r = Err(JoinError::Timeout);
        let mut rejected = 0;
        for attempt in 1..=JOIN_TRIES {
            if attempt > 1 {
                env.sleep(JOIN_PAUSE);
            }
            r = self.w.activate(uuid, JOIN_WAIT);
            match &r {
                Ok(()) => {
                    log::info!("WLAN-Einrichtung: {ssid} verbunden (Versuch {attempt})");
                    break;
                }
                Err(JoinError::WrongPassword) => {
                    rejected += 1;
                    log::info!(
                        "WLAN-Einrichtung: {ssid}, Versuch {attempt}: Passwort abgelehnt bzw. Handshake verloren"
                    );
                    if rejected >= WRONG_PASSWORD_TRIES {
                        break;
                    }
                }
                Err(e) => log::info!("WLAN-Einrichtung: {ssid}, Versuch {attempt}: {e}"),
            }
        }
        r
    }

    /// Beim Beenden der App: Hotspot nicht zurücklassen. Das bekannte Netz
    /// nur anstoßen (nicht warten, nie trennen): NetworkManager verbindet
    /// weiter, auch wenn die App schon weg ist.
    pub fn shutdown(&mut self) {
        if matches!(
            self.setup.phase,
            SetupPhase::Hotspot | SetupPhase::Starting | SetupPhase::Joining
        ) {
            log::info!("WLAN-Einrichtung beim Beenden abgebrochen");
            let _ = self.w.stop_hotspot();
            if let Err(e) = self.w.kick_known() {
                log::info!("WLAN: bekanntes Netz nicht angestoßen: {e}");
            }
        }
    }
}

/// Eingaben der Einrichtungsseite prüfen.
pub fn check_input(ssid: &str, password: &str, security: Security) -> Option<String> {
    if ssid.is_empty() || ssid.len() > 32 {
        return Some("Netzname fehlt oder ist zu lang".into());
    }
    if ssid == HOTSPOT_SSID {
        return Some(format!("„{HOTSPOT_SSID}“ ist der Cassetto selbst"));
    }
    match security {
        Security::Open => None,
        Security::Enterprise => Some("Firmen-WLAN (802.1X) wird nicht unterstützt".into()),
        Security::Psk | Security::Sae => {
            let n = password.chars().count();
            if !(8..=63).contains(&n) {
                Some("Das Passwort hat 8 bis 63 Zeichen".into())
            } else {
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{FakeWifi, Outcome};
    use std::cell::Cell;

    #[derive(Default)]
    struct TestEnv {
        now: Cell<u64>,
        published: Vec<SetupPhase>,
    }

    impl Env for TestEnv {
        fn now(&self) -> u64 {
            self.now.get()
        }
        fn sleep(&self, d: Duration) {
            self.now.set(self.now.get() + d.as_millis() as u64);
        }
        fn publish(&mut self, _w: &WifiState, s: &SetupState) {
            if self.published.last() != Some(&s.phase) {
                self.published.push(s.phase);
            }
        }
    }

    fn ctl() -> (WifiCtl<FakeWifi>, TestEnv) {
        let mut c = WifiCtl::new(FakeWifi::home());
        let mut env = TestEnv::default();
        c.start(&mut env);
        (c, env)
    }

    #[test]
    fn setup_success_keeps_new_profile_and_ends_hotspot() {
        let (mut c, mut env) = ctl();
        assert!(c.wifi.link.connected);
        c.handle(WifiCmd::SetupStart, &mut env);
        assert_eq!(c.setup.phase, SetupPhase::Hotspot);
        assert_eq!(c.setup.password.len(), 12);
        assert!(c.backend().hotspot_on());
        assert!(!c.wifi.link.connected, "ein Funkteil: Heimnetz weg");
        assert!(c.setup.networks.iter().any(|a| a.ssid == "Nachbar"));
        assert_eq!(c.setup.ends_in_s, 600);

        c.backend().next_join = vec![Outcome::Fail(JoinError::Timeout), Outcome::Ok];
        c.handle(
            WifiCmd::SetupJoin {
                ssid: "Nachbar".into(),
                password: "geheim123".into(),
            },
            &mut env,
        );
        assert_eq!(c.setup.phase, SetupPhase::Joined);
        assert!(!c.backend().hotspot_on());
        assert!(c.wifi.link.connected);
        assert_eq!(c.wifi.link.ssid.as_deref(), Some("Nachbar"));
        // Heimnetz bleibt gespeichert, neues kommt dazu (gespeichert erst
        // nach dem Erfolg, Profilname mit Präfix, nicht versteckt)
        let ssids: Vec<_> = c.wifi.saved.iter().map(|s| s.ssid.as_str()).collect();
        assert_eq!(ssids, ["Heim", "Nachbar"]);
        assert!(c.wifi.saved.iter().any(|s| s.id == "cassetto-Nachbar"));
        assert!(c.backend().unsaved.is_empty());
        assert_eq!(c.backend().last_hidden, Some(false));
        // Pause zwischen den Versuchen
        assert!(env.now.get() >= (2_000 + JOIN_PAUSE.as_millis()) as u64);
        assert!(
            env.published
                .windows(2)
                .any(|w| w == [SetupPhase::Joining, SetupPhase::Joined])
        );
        // „Verbunden“ verschwindet nach kurzer Zeit
        env.now.set(env.now.get() + 21_000);
        c.tick(&mut env);
        assert_eq!(c.setup.phase, SetupPhase::Off);
    }

    #[test]
    fn wrong_password_brings_hotspot_back_and_keeps_known_networks() {
        let (mut c, mut env) = ctl();
        c.handle(WifiCmd::SetupStart, &mut env);
        let pw = c.setup.password.clone();
        c.backend().next_join = vec![
            Outcome::Fail(JoinError::WrongPassword),
            Outcome::Fail(JoinError::WrongPassword),
        ];
        c.handle(
            WifiCmd::SetupJoin {
                ssid: "Nachbar".into(),
                password: "falsch123".into(),
            },
            &mut env,
        );
        assert_eq!(c.setup.phase, SetupPhase::Hotspot);
        assert_eq!(
            c.setup.error.as_deref(),
            Some("Passwort falsch oder Verbindung abgebrochen")
        );
        assert_eq!(c.setup.password, pw, "gleiches Hotspot-Passwort");
        assert!(c.backend().hotspot_on());
        // zweimal abgelehnt: Schluss (kein dritter Versuch), Profil wieder weg
        assert_eq!(c.backend().join_attempts, 2);
        assert!(c.backend().unsaved.is_empty());
        let ssids: Vec<_> = c
            .backend()
            .profiles
            .iter()
            .map(|s| s.ssid.clone())
            .collect();
        assert_eq!(ssids, ["Heim"]);
        // erneut versuchen geht
        c.backend().next_join = vec![Outcome::Ok];
        c.handle(
            WifiCmd::SetupJoin {
                ssid: "Nachbar".into(),
                password: "richtig123".into(),
            },
            &mut env,
        );
        assert_eq!(c.setup.phase, SetupPhase::Joined);
    }

    #[test]
    fn timeout_ends_hotspot_and_returns_home() {
        let (mut c, mut env) = ctl();
        c.handle(WifiCmd::SetupStart, &mut env);
        env.now.set(env.now.get() + 599_000);
        c.tick(&mut env);
        assert_eq!(c.setup.phase, SetupPhase::Hotspot);
        env.now.set(env.now.get() + 1_000);
        c.tick(&mut env);
        assert_eq!(c.setup.phase, SetupPhase::Off);
        assert!(!c.backend().hotspot_on());
        assert!(c.wifi.link.connected);
        assert_eq!(c.wifi.link.ssid.as_deref(), Some("Heim"));
    }

    #[test]
    fn cancel_and_bad_input() {
        let (mut c, mut env) = ctl();
        c.handle(WifiCmd::SetupStart, &mut env);
        c.handle(
            WifiCmd::SetupJoin {
                ssid: "Nachbar".into(),
                password: "kurz".into(),
            },
            &mut env,
        );
        assert_eq!(c.setup.phase, SetupPhase::Hotspot);
        assert!(c.setup.error.as_deref().unwrap().contains("8 bis 63"));
        assert_eq!(c.backend().join_attempts, 0);
        c.handle(WifiCmd::SetupStop, &mut env);
        assert_eq!(c.setup.phase, SetupPhase::Off);
        assert!(!c.backend().hotspot_on());
        assert!(c.wifi.link.connected);
    }

    #[test]
    fn stale_hotspot_is_stopped_at_start() {
        let mut w = FakeWifi::home();
        w.start_hotspot(HOTSPOT_SSID, "12345678").unwrap();
        let mut c = WifiCtl::new(w);
        let mut env = TestEnv::default();
        c.start(&mut env);
        assert!(!c.backend().hotspot_on());
        assert!(c.wifi.link.connected);
    }

    #[test]
    fn lost_handshake_is_retried_once() {
        let (mut c, mut env) = ctl();
        c.handle(WifiCmd::SetupStart, &mut env);
        c.backend().next_join = vec![Outcome::Fail(JoinError::WrongPassword), Outcome::Ok];
        let t0 = env.now.get();
        c.handle(
            WifiCmd::SetupJoin {
                ssid: "Nachbar".into(),
                password: "richtig123".into(),
            },
            &mut env,
        );
        assert_eq!(c.setup.phase, SetupPhase::Joined);
        assert_eq!(c.backend().join_attempts, 2);
        assert_eq!(
            env.now.get() - t0,
            (c.flush_delay + JOIN_PAUSE).as_millis() as u64
        );
    }

    #[test]
    fn hidden_network_and_own_hotspot_name() {
        let (mut c, mut env) = ctl();
        c.handle(WifiCmd::SetupStart, &mut env);
        c.backend().next_join = vec![Outcome::Fail(JoinError::NotFound); 3];
        c.handle(
            WifiCmd::SetupJoin {
                ssid: "Versteckt".into(),
                password: "geheim123".into(),
            },
            &mut env,
        );
        assert_eq!(c.backend().last_hidden, Some(true));
        assert_eq!(c.backend().join_attempts, 3);
        assert_eq!(c.setup.phase, SetupPhase::Hotspot);
        // eigener Hotspot als Ziel: abgelehnt, nichts angelegt
        c.handle(
            WifiCmd::SetupJoin {
                ssid: HOTSPOT_SSID.into(),
                password: "geheim123".into(),
            },
            &mut env,
        );
        assert!(
            c.setup
                .error
                .as_deref()
                .unwrap()
                .contains("Cassetto selbst")
        );
        assert_eq!(c.backend().join_attempts, 3);
        assert!(check_input(HOTSPOT_SSID, "", Security::Open).is_some());
    }

    #[test]
    fn shutdown_only_kicks_known_network() {
        let (mut c, mut env) = ctl();
        c.handle(WifiCmd::SetupStart, &mut env);
        let known = c.backend().known_attempts;
        c.shutdown();
        assert!(!c.backend().hotspot_on());
        assert_eq!(c.backend().kicks, 1);
        assert_eq!(
            c.backend().known_attempts,
            known,
            "kein Warten beim Beenden"
        );
        // ohne Einrichtung: nichts
        let (mut c, _) = ctl();
        c.shutdown();
        assert_eq!(c.backend().kicks, 0);
    }

    #[test]
    fn vanished_hotspot_ends_setup_after_two_ticks() {
        let (mut c, mut env) = ctl();
        c.handle(WifiCmd::SetupStart, &mut env);
        // ein Takt ohne Hotspot (kurzer Aussetzer): bleibt
        c.backend().hotspot = None;
        env.now.set(env.now.get() + 5_000);
        c.tick(&mut env);
        assert_eq!(c.setup.phase, SetupPhase::Hotspot);
        // wieder da: Zähler zurück
        c.backend().hotspot = Some(HOTSPOT_SSID.into());
        env.now.set(env.now.get() + 5_000);
        c.tick(&mut env);
        c.backend().hotspot = None;
        env.now.set(env.now.get() + 5_000);
        c.tick(&mut env);
        assert_eq!(c.setup.phase, SetupPhase::Hotspot);
        env.now.set(env.now.get() + 5_000);
        c.tick(&mut env);
        assert_eq!(c.setup.phase, SetupPhase::Off);
        assert!(c.wifi.link.connected, "zurück im Heimnetz");
    }

    #[test]
    fn network_manager_comes_back() {
        let mut w = FakeWifi::home();
        w.up = false;
        let mut c = WifiCtl::new(w);
        let mut env = TestEnv::default();
        c.start(&mut env);
        assert!(!c.wifi.available);
        assert!(c.wifi.saved.is_empty());
        c.backend().up = true;
        env.now.set(env.now.get() + 5_000);
        c.tick(&mut env);
        assert!(c.wifi.available);
        assert_eq!(c.wifi.saved.len(), 1, "gespeicherte Netze sofort gelesen");
        c.backend().up = false;
        env.now.set(env.now.get() + 5_000);
        c.tick(&mut env);
        assert!(!c.wifi.available);
        assert!(!c.wifi.link.connected);
    }

    #[test]
    fn switch_and_keeper() {
        let (mut c, mut env) = ctl();
        c.backend().add_saved("Garten");
        c.handle(WifiCmd::Refresh, &mut env);
        let garten = c
            .wifi
            .saved
            .iter()
            .find(|s| s.ssid == "Garten")
            .unwrap()
            .uuid
            .clone();
        c.backend().next_join = vec![Outcome::Ok];
        c.handle(WifiCmd::Activate(garten), &mut env);
        assert_eq!(c.wifi.link.ssid.as_deref(), Some("Garten"));
        assert_eq!(c.wifi.message.as_deref(), Some("Verbunden mit Garten"));

        // WLAN fällt weg; nach der Schonzeit holt der Wächter es zurück
        c.backend().drop_link();
        c.tick(&mut env);
        assert!(!c.wifi.link.connected);
        env.now.set(env.now.get() + 16_000);
        c.tick(&mut env);
        assert!(!c.wifi.link.connected, "noch in der Schonzeit");
        env.now.set(env.now.get() + 16_000);
        c.backend().next_known = vec![Outcome::Fail(JoinError::Timeout), Outcome::Ok];
        c.tick(&mut env);
        assert!(c.wifi.link.connected);
        assert_eq!(c.backend().known_attempts, 2);
    }
}
