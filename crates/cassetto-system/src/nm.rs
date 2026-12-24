//! [`Wifi`] über NetworkManager (D-Bus, `zbus`, blockierend).
//!
//! Rechte: Die App läuft als `cassetto` ohne Sitzung; NetworkManager fragt für
//! Profile und Aktivierung polkit. Migration 0007 erlaubt `cassetto` genau die
//! nötigen Aktionen (polkit-Regel `50-cassetto.rules`).
//!
//! Der Hotspot ist ein Profil nur im Speicher (`AddConnectionUnsaved`): Nach
//! einem Absturz oder Neustart bleibt nichts davon auf der Karte; ein noch
//! aktiver Hotspot wird beim nächsten Start beendet (`WifiCtl::start`) und
//! notfalls vom Wächter-Timer aus Migration 0007. Neue Netze aus der
//! Einrichtung ebenso, bis sie verbunden haben (dann `Save`).
//!
//! Die App trennt nie selbst eine Verbindung, die sie aktiviert hat (Frist
//! abgelaufen): NetworkManager sperrt ein von Hand getrenntes Profil für das
//! automatische Verbinden, und der Cassetto bliebe offline. Aufgeräumt wird nur,
//! was die App selbst angelegt hat (Hotspot, neues Profil nach Fehlschlag),
//! und zwar durch Löschen des Profils.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use zbus::blocking::{Connection, Proxy};
use zbus::proxy::CacheProperties;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

use crate::wifi::{
    AccessPoint, HOTSPOT_ADDRESS, HOTSPOT_SSID, JoinError, LinkStatus, SavedNetwork, Security,
    Wifi, new_uuid, profile_name,
};

const NM: &str = "org.freedesktop.NetworkManager";
const NM_PATH: &str = "/org/freedesktop/NetworkManager";
const SETTINGS_PATH: &str = "/org/freedesktop/NetworkManager/Settings";
const IF_NM: &str = "org.freedesktop.NetworkManager";
const IF_DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const IF_WIRELESS: &str = "org.freedesktop.NetworkManager.Device.Wireless";
const IF_AP: &str = "org.freedesktop.NetworkManager.AccessPoint";
const IF_SETTINGS: &str = "org.freedesktop.NetworkManager.Settings";
const IF_CONNECTION: &str = "org.freedesktop.NetworkManager.Settings.Connection";
const IF_ACTIVE: &str = "org.freedesktop.NetworkManager.Connection.Active";
const IF_IP4: &str = "org.freedesktop.NetworkManager.IP4Config";

pub const IFACE: &str = "wlan0";

// NMDeviceState
const DEV_PREPARE: u32 = 40;
const DEV_NEED_AUTH: u32 = 60;
const DEV_ACTIVATED: u32 = 100;
// NMActiveConnectionState
const AC_ACTIVATED: u32 = 2;
const AC_DEACTIVATED: u32 = 4;
// NMDeviceStateReason
const REASON_NO_SECRETS: u32 = 7;
const REASON_SUPPLICANT_DISCONNECT: u32 = 8;
const REASON_SSID_NOT_FOUND: u32 = 53;
// NM80211ApFlags / NM80211ApSecurityFlags
const AP_PRIVACY: u32 = 0x1;
const SEC_PSK: u32 = 0x100;
const SEC_8021X: u32 = 0x200;
const SEC_SAE: u32 = 0x400;
/// NM80211Mode: Infrastruktur
const MODE_INFRA: u32 = 2;

type Settings = HashMap<String, HashMap<String, OwnedValue>>;

pub struct NmWifi {
    conn: Connection,
    device: String,
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn s_of(v: Option<&OwnedValue>) -> Option<String> {
    v.and_then(|v| String::try_from(v.clone()).ok())
}

fn bytes_of(v: Option<&OwnedValue>) -> Option<Vec<u8>> {
    v.and_then(|v| Vec::<u8>::try_from(v.clone()).ok())
}

impl NmWifi {
    /// Systembus und WLAN-Gerät suchen. Fehler: kein NetworkManager/WLAN.
    pub fn connect() -> Result<Self, String> {
        let conn = zbus::blocking::connection::Builder::system()
            .map_err(err)?
            .method_timeout(Duration::from_secs(40))
            .build()
            .map_err(err)?;
        let mut me = Self {
            conn,
            device: String::new(),
        };
        me.find_device()?;
        Ok(me)
    }

    /// WLAN-Gerät (neu) suchen: Nach einem Neustart von NetworkManager hat
    /// es einen neuen D-Bus-Pfad.
    fn find_device(&mut self) -> Result<(), String> {
        let dev: OwnedObjectPath = self
            .proxy(NM_PATH, IF_NM)?
            .call("GetDeviceByIpIface", &(IFACE,))
            .map_err(err)?;
        if self.device != dev.as_str() {
            if !self.device.is_empty() {
                log::info!("WLAN-Gerät neu gefunden: {}", dev.as_str());
            }
            self.device = dev.as_str().to_owned();
        }
        Ok(())
    }

    fn proxy(&self, path: &str, iface: &'static str) -> Result<Proxy<'_>, String> {
        zbus::blocking::proxy::Builder::new(&self.conn)
            .destination(NM)
            .map_err(err)?
            .path(path.to_owned())
            .map_err(err)?
            .interface(iface)
            .map_err(err)?
            .cache_properties(CacheProperties::No)
            .build()
            .map_err(err)
    }

    fn prop<T>(&self, path: &str, iface: &'static str, name: &str) -> Result<T, String>
    where
        T: TryFrom<OwnedValue>,
        T::Error: Into<zbus::Error>,
    {
        self.proxy(path, iface)?
            .get_property::<T>(name)
            .map_err(err)
    }

    fn dev_state(&self) -> (u32, u32) {
        let state = self
            .prop::<u32>(&self.device, IF_DEVICE, "State")
            .unwrap_or(0);
        let reason = self
            .proxy(&self.device, IF_DEVICE)
            .ok()
            .and_then(|p| p.get_property::<OwnedValue>("StateReason").ok())
            .and_then(|v| <(u32, u32)>::try_from(v).ok())
            .map(|(_, r)| r)
            .unwrap_or(0);
        (state, reason)
    }

    fn active_path(&self) -> Option<String> {
        self.prop::<OwnedObjectPath>(&self.device, IF_DEVICE, "ActiveConnection")
            .ok()
            .map(|p| p.as_str().to_owned())
            .filter(|p| p != "/")
    }

    fn connections(&self) -> Result<Vec<(String, Settings)>, String> {
        let paths: Vec<OwnedObjectPath> = self
            .proxy(SETTINGS_PATH, IF_SETTINGS)?
            .call("ListConnections", &())
            .map_err(err)?;
        let mut out = Vec::new();
        for p in paths {
            let s: Result<Settings, _> = self
                .proxy(p.as_str(), IF_CONNECTION)
                .and_then(|x| x.call("GetSettings", &()).map_err(err));
            match s {
                Ok(s) => out.push((p.as_str().to_owned(), s)),
                Err(e) => log::debug!("Profil {} nicht lesbar: {e}", p.as_str()),
            }
        }
        Ok(out)
    }

    fn connection_by_uuid(&self, uuid: &str) -> Result<OwnedObjectPath, String> {
        self.proxy(SETTINGS_PATH, IF_SETTINGS)?
            .call("GetConnectionByUuid", &(uuid,))
            .map_err(err)
    }

    fn activate_path(&self, conn: &str) -> Result<OwnedObjectPath, JoinError> {
        let conn = ObjectPath::try_from(conn).map_err(|e| JoinError::Other(err(e)))?;
        let dev =
            ObjectPath::try_from(self.device.as_str()).map_err(|e| JoinError::Other(err(e)))?;
        let root = ObjectPath::from_static_str_unchecked("/");
        self.proxy(NM_PATH, IF_NM)
            .map_err(JoinError::Other)?
            .call("ActivateConnection", &(conn, dev, root))
            .map_err(|e| classify_call_error(&err(e)))
    }

    /// Aktivieren und warten, bis es klappt, scheitert oder die Frist
    /// abläuft. `stale_reason`: Grund des Geräts vor dem Aufruf (stammt von
    /// früher, siehe [`Watch`]). Trennt nie (Kopf der Datei).
    fn activate_and_wait(&self, conn: &str, wait: Duration) -> Result<(), JoinError> {
        let (_, stale_reason) = self.dev_state();
        let active = self.activate_path(conn)?;
        let deadline = Instant::now() + wait;
        let mut watch = Watch::new(stale_reason);
        loop {
            let (dev, r) = self.dev_state();
            let ac = self.prop::<u32>(active.as_str(), IF_ACTIVE, "State").ok();
            match watch.observe(dev, r, ac) {
                Some(Ok(())) => return Ok(()),
                Some(Err(_)) => {
                    // Grund nach dem Ende noch einmal lesen
                    let (dev, r) = self.dev_state();
                    watch.note(dev, r);
                    return Err(watch.verdict());
                }
                None => {}
            }
            if Instant::now() >= deadline {
                return Err(watch.timed_out());
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    }

    /// Profile des eigenen Hotspots: Name „Cassetto-Setup“ und Betriebsart
    /// Zugangspunkt (ein fremdes Netz gleichen Namens bleibt unberührt).
    fn hotspot_profiles(&self) -> Result<Vec<String>, String> {
        Ok(self
            .connections()?
            .into_iter()
            .filter(|(_, s)| is_hotspot_profile(s))
            .map(|(p, _)| p)
            .collect())
    }

    /// Ist das aktive Profil `active` der eigene Hotspot?
    fn active_is_hotspot(&self, active: &str) -> bool {
        let id: String = self.prop(active, IF_ACTIVE, "Id").unwrap_or_default();
        if id != HOTSPOT_SSID {
            return false;
        }
        self.prop::<OwnedObjectPath>(active, IF_ACTIVE, "Connection")
            .and_then(|c| {
                self.proxy(c.as_str(), IF_CONNECTION)?
                    .call::<_, _, Settings>("GetSettings", &())
                    .map_err(err)
            })
            .is_ok_and(|s| is_hotspot_profile(&s))
    }
}

fn is_hotspot_profile(s: &Settings) -> bool {
    let id = s.get("connection").and_then(|c| s_of(c.get("id")));
    let mode = s.get("802-11-wireless").and_then(|w| s_of(w.get("mode")));
    id.as_deref() == Some(HOTSPOT_SSID) && mode.as_deref() == Some("ap")
}

/// Auswertung einer eigenen Aktivierung (rein, ohne D-Bus).
///
/// Der Grund (`StateReason`) des Geräts bleibt nach einem Fehlschlag stehen.
/// Gründe zählen deshalb erst, wenn das Gerät mit dieser Aktivierung begonnen
/// hat (Zustand ab „prepare“), oder wenn sie sich vom Grund vor dem Aufruf
/// unterscheiden: Ein alter „Passwort fehlt“ macht aus einem neuen Versuch
/// kein „Passwort falsch“.
#[derive(Debug)]
struct Watch {
    stale_reason: u32,
    started: bool,
    need_auth: bool,
    reason: u32,
}

impl Watch {
    fn new(stale_reason: u32) -> Self {
        Self {
            stale_reason,
            started: false,
            need_auth: false,
            reason: 0,
        }
    }

    /// Zustand des Geräts (`dev`, Grund `r`) vermerken.
    fn note(&mut self, dev: u32, r: u32) {
        if (DEV_PREPARE..=DEV_ACTIVATED).contains(&dev) {
            self.started = true;
        }
        if self.started {
            if dev == DEV_NEED_AUTH {
                self.need_auth = true;
            }
            if r != 0 {
                self.reason = r;
            }
        } else if r != 0 && r != self.stale_reason {
            self.reason = r;
        }
    }

    /// Ein Blick: `ac` ist der Zustand der aktiven Verbindung (`None`: weg).
    /// `Some`: fertig (für den Fehlerfall danach [`Watch::verdict`]).
    fn observe(&mut self, dev: u32, r: u32, ac: Option<u32>) -> Option<Result<(), JoinError>> {
        self.note(dev, r);
        match ac {
            Some(AC_ACTIVATED) => Some(Ok(())),
            Some(AC_DEACTIVATED) | None => Some(Err(self.verdict())),
            _ => None,
        }
    }

    fn verdict(&self) -> JoinError {
        classify(self.need_auth, self.reason)
    }

    /// Frist abgelaufen (NetworkManager versucht weiter).
    fn timed_out(&self) -> JoinError {
        if self.need_auth {
            JoinError::WrongPassword
        } else {
            JoinError::Timeout
        }
    }
}

/// Fehler beim Aufruf von `ActivateConnection` (Netz nicht da usw.).
fn classify_call_error(e: &str) -> JoinError {
    let l = e.to_lowercase();
    if l.contains("not available") || l.contains("not found") || l.contains("no compatible") {
        JoinError::NotFound
    } else {
        JoinError::Other(e.chars().take(120).collect())
    }
}

fn classify(need_auth: bool, reason: u32) -> JoinError {
    match reason {
        REASON_NO_SECRETS | REASON_SUPPLICANT_DISCONNECT => JoinError::WrongPassword,
        REASON_SSID_NOT_FOUND => JoinError::NotFound,
        _ if need_auth => JoinError::WrongPassword,
        0 => JoinError::Other("abgebrochen".into()),
        r => JoinError::Other(format!("Grund {r}")),
    }
}

fn security_of(flags: u32, wpa: u32, rsn: u32) -> Security {
    let k = wpa | rsn;
    if k & SEC_8021X != 0 {
        Security::Enterprise
    } else if k & SEC_PSK != 0 {
        Security::Psk
    } else if k & SEC_SAE != 0 {
        Security::Sae
    } else if flags & AP_PRIVACY != 0 {
        // WEP oder Unbekanntes: wie WPA behandeln (Passwort nötig)
        Security::Psk
    } else {
        Security::Open
    }
}

type Section<'a> = HashMap<&'static str, Value<'a>>;

impl Wifi for NmWifi {
    fn available(&mut self) -> bool {
        if self.prop::<u32>(&self.device, IF_DEVICE, "State").is_ok() {
            return true;
        }
        // NetworkManager neu gestartet? Gerät neu suchen
        self.find_device().is_ok() && self.prop::<u32>(&self.device, IF_DEVICE, "State").is_ok()
    }

    fn status(&mut self) -> Result<LinkStatus, String> {
        let (state, _) = self.dev_state();
        let mut st = LinkStatus {
            connecting: (40..DEV_ACTIVATED).contains(&state),
            ..Default::default()
        };
        if let Some(active) = self.active_path() {
            let id: String = self.prop(&active, IF_ACTIVE, "Id").unwrap_or_default();
            let uuid: String = self.prop(&active, IF_ACTIVE, "Uuid").unwrap_or_default();
            st.hotspot = self.active_is_hotspot(&active);
            st.uuid = Some(uuid);
            if state == DEV_ACTIVATED && !st.hotspot {
                st.connected = true;
                // SSID des Zugangspunkts (Profilname ist oft „netplan-…“)
                if let Ok(ap) =
                    self.prop::<OwnedObjectPath>(&self.device, IF_WIRELESS, "ActiveAccessPoint")
                    && ap.as_str() != "/"
                {
                    if let Ok(ssid) = self.prop::<Vec<u8>>(ap.as_str(), IF_AP, "Ssid") {
                        st.ssid = Some(String::from_utf8_lossy(&ssid).into_owned());
                    }
                    st.signal = self.prop::<u8>(ap.as_str(), IF_AP, "Strength").ok();
                }
                if st.ssid.is_none() {
                    st.ssid = Some(id);
                }
            } else if st.hotspot {
                st.ssid = Some(HOTSPOT_SSID.into());
            }
        }
        if let Ok(ip4) = self.prop::<OwnedObjectPath>(&self.device, IF_DEVICE, "Ip4Config")
            && ip4.as_str() != "/"
            && let Ok(data) =
                self.prop::<Vec<HashMap<String, OwnedValue>>>(ip4.as_str(), IF_IP4, "AddressData")
        {
            st.ip = data.first().and_then(|d| s_of(d.get("address")));
        }
        Ok(st)
    }

    fn saved(&mut self) -> Result<Vec<SavedNetwork>, String> {
        let mut out = Vec::new();
        for (_, s) in self.connections()? {
            let Some(c) = s.get("connection") else {
                continue;
            };
            if s_of(c.get("type")).as_deref() != Some("802-11-wireless") {
                continue;
            }
            let w = s.get("802-11-wireless");
            if w.and_then(|w| s_of(w.get("mode"))).as_deref() == Some("ap") {
                continue;
            }
            let ssid = w
                .and_then(|w| bytes_of(w.get("ssid")))
                .map(|b| String::from_utf8_lossy(&b).into_owned())
                .unwrap_or_default();
            out.push(SavedNetwork {
                uuid: s_of(c.get("uuid")).unwrap_or_default(),
                id: s_of(c.get("id")).unwrap_or_default(),
                ssid,
            });
        }
        Ok(out)
    }

    fn scan(&mut self) -> Result<Vec<AccessPoint>, String> {
        let before: i64 = self
            .prop(&self.device, IF_WIRELESS, "LastScan")
            .unwrap_or(-1);
        let opts: HashMap<&str, Value> = HashMap::new();
        let requested: Result<(), _> = self
            .proxy(&self.device, IF_WIRELESS)?
            .call("RequestScan", &(opts,));
        if let Err(e) = requested {
            // läuft schon eine Suche: deren Ergebnis abwarten
            log::debug!("RequestScan: {e}");
        }
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(500));
            let now: i64 = self
                .prop(&self.device, IF_WIRELESS, "LastScan")
                .unwrap_or(-1);
            if now != before && now > 0 {
                break;
            }
        }
        let aps: Vec<OwnedObjectPath> = self
            .proxy(&self.device, IF_WIRELESS)?
            .call("GetAllAccessPoints", &())
            .map_err(err)?;
        let mut out = Vec::new();
        for ap in aps {
            let p = ap.as_str();
            let mode: u32 = self.prop(p, IF_AP, "Mode").unwrap_or(MODE_INFRA);
            if mode != MODE_INFRA {
                continue;
            }
            let Ok(ssid) = self.prop::<Vec<u8>>(p, IF_AP, "Ssid") else {
                continue;
            };
            out.push(AccessPoint {
                ssid: String::from_utf8_lossy(&ssid).into_owned(),
                strength: self.prop(p, IF_AP, "Strength").unwrap_or(0),
                security: security_of(
                    self.prop(p, IF_AP, "Flags").unwrap_or(0),
                    self.prop(p, IF_AP, "WpaFlags").unwrap_or(0),
                    self.prop(p, IF_AP, "RsnFlags").unwrap_or(0),
                ),
            });
        }
        Ok(out)
    }

    fn activate(&mut self, uuid: &str, wait: Duration) -> Result<(), JoinError> {
        let conn = self.connection_by_uuid(uuid).map_err(JoinError::Other)?;
        self.activate_and_wait(conn.as_str(), wait)
    }

    fn add_network(
        &mut self,
        ssid: &str,
        password: &str,
        security: Security,
        hidden: bool,
    ) -> Result<String, String> {
        let uuid = new_uuid();
        let mut s: HashMap<&str, Section> = HashMap::new();
        s.insert(
            "connection",
            HashMap::from([
                ("id", Value::from(profile_name(ssid))),
                ("uuid", Value::from(uuid.clone())),
                ("type", Value::from("802-11-wireless")),
                ("autoconnect", Value::from(true)),
            ]),
        );
        s.insert(
            "802-11-wireless",
            HashMap::from([
                ("ssid", Value::from(ssid.as_bytes().to_vec())),
                ("mode", Value::from("infrastructure")),
                ("hidden", Value::from(hidden)),
            ]),
        );
        match security {
            Security::Open => {}
            Security::Psk | Security::Sae => {
                s.insert(
                    "802-11-wireless-security",
                    HashMap::from([
                        (
                            "key-mgmt",
                            Value::from(if security == Security::Sae {
                                "sae"
                            } else {
                                "wpa-psk"
                            }),
                        ),
                        ("psk", Value::from(password.to_owned())),
                    ]),
                );
            }
            Security::Enterprise => return Err("802.1X nicht unterstützt".into()),
        }
        s.insert("ipv4", HashMap::from([("method", Value::from("auto"))]));
        s.insert("ipv6", HashMap::from([("method", Value::from("auto"))]));
        // erst im Speicher; auf die Karte erst nach dem Erfolg (save)
        let _: OwnedObjectPath = self
            .proxy(SETTINGS_PATH, IF_SETTINGS)?
            .call("AddConnectionUnsaved", &(s,))
            .map_err(err)?;
        Ok(uuid)
    }

    fn save(&mut self, uuid: &str) -> Result<(), String> {
        let p = self.connection_by_uuid(uuid)?;
        self.proxy(p.as_str(), IF_CONNECTION)?
            .call::<_, _, ()>("Save", &())
            .map_err(err)
    }

    fn delete(&mut self, uuid: &str) -> Result<(), String> {
        let p = self.connection_by_uuid(uuid)?;
        self.proxy(p.as_str(), IF_CONNECTION)?
            .call::<_, _, ()>("Delete", &())
            .map_err(err)
    }

    fn connect_known(&mut self, wait: Duration) -> Result<(), JoinError> {
        // „/“: NetworkManager wählt das beste verfügbare Profil
        self.activate_and_wait("/", wait)
    }

    fn kick_known(&mut self) -> Result<(), JoinError> {
        self.activate_path("/").map(|_| ())
    }

    fn start_hotspot(&mut self, ssid: &str, password: &str) -> Result<(), String> {
        self.stop_hotspot()?;
        let uuid = new_uuid();
        let mut s: HashMap<&str, Section> = HashMap::new();
        s.insert(
            "connection",
            HashMap::from([
                ("id", Value::from(ssid.to_owned())),
                ("uuid", Value::from(uuid)),
                ("type", Value::from("802-11-wireless")),
                ("autoconnect", Value::from(false)),
                ("interface-name", Value::from(IFACE)),
            ]),
        );
        s.insert(
            "802-11-wireless",
            HashMap::from([
                ("ssid", Value::from(ssid.as_bytes().to_vec())),
                ("mode", Value::from("ap")),
                ("band", Value::from("bg")),
                ("channel", Value::from(6u32)),
            ]),
        );
        s.insert(
            "802-11-wireless-security",
            HashMap::from([
                ("key-mgmt", Value::from("wpa-psk")),
                ("psk", Value::from(password.to_owned())),
                ("proto", Value::from(vec!["rsn"])),
                ("pairwise", Value::from(vec!["ccmp"])),
                ("group", Value::from(vec!["ccmp"])),
                // PMF aus: der brcmfmac-Chip des Pi kann es im AP-Betrieb nicht
                ("pmf", Value::from(1i32)),
            ]),
        );
        let addr: HashMap<&str, Value> = HashMap::from([
            ("address", Value::from(HOTSPOT_ADDRESS)),
            ("prefix", Value::from(24u32)),
        ]);
        s.insert(
            "ipv4",
            HashMap::from([
                ("method", Value::from("shared")),
                ("address-data", Value::from(vec![addr])),
            ]),
        );
        s.insert("ipv6", HashMap::from([("method", Value::from("ignore"))]));
        let path: OwnedObjectPath = self
            .proxy(SETTINGS_PATH, IF_SETTINGS)?
            .call("AddConnectionUnsaved", &(s,))
            .map_err(err)?;
        let result = self.activate_and_wait(path.as_str(), Duration::from_secs(30));
        if let Err(e) = result {
            let _ = self.stop_hotspot();
            return Err(e.text());
        }
        Ok(())
    }

    fn stop_hotspot(&mut self) -> Result<(), String> {
        if let Some(active) = self.active_path()
            && self.active_is_hotspot(&active)
        {
            let path = ObjectPath::try_from(active.as_str()).map_err(err)?;
            let r: Result<(), _> = self
                .proxy(NM_PATH, IF_NM)?
                .call("DeactivateConnection", &(path,));
            if let Err(e) = r {
                log::warn!("Hotspot deaktivieren: {e}");
            }
        }
        for p in self.hotspot_profiles()? {
            self.proxy(&p, IF_CONNECTION)?
                .call::<_, _, ()>("Delete", &())
                .map_err(err)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn security_flags() {
        assert_eq!(security_of(0, 0, 0), Security::Open);
        assert_eq!(security_of(1, 0, SEC_PSK), Security::Psk);
        assert_eq!(security_of(1, 0, SEC_SAE), Security::Sae);
        assert_eq!(security_of(1, 0, SEC_PSK | SEC_SAE), Security::Psk);
        assert_eq!(security_of(1, SEC_8021X, 0), Security::Enterprise);
        assert_eq!(security_of(1, 0, 0), Security::Psk);
    }

    fn ap_settings(id: &str, mode: &str) -> Settings {
        HashMap::from([
            (
                "connection".to_string(),
                HashMap::from([(
                    "id".to_string(),
                    OwnedValue::try_from(Value::from(id)).unwrap(),
                )]),
            ),
            (
                "802-11-wireless".to_string(),
                HashMap::from([(
                    "mode".to_string(),
                    OwnedValue::try_from(Value::from(mode)).unwrap(),
                )]),
            ),
        ])
    }

    #[test]
    fn only_own_access_point_counts_as_hotspot() {
        assert!(is_hotspot_profile(&ap_settings(HOTSPOT_SSID, "ap")));
        assert!(!is_hotspot_profile(&ap_settings(
            HOTSPOT_SSID,
            "infrastructure"
        )));
        assert!(!is_hotspot_profile(&ap_settings(
            "cassetto-Cassetto-Setup",
            "ap"
        )));
    }

    #[test]
    fn stale_reason_before_activation_is_ignored() {
        // altes „Passwort fehlt“ (7) steht noch am Gerät
        let mut w = Watch::new(REASON_NO_SECRETS);
        assert_eq!(w.observe(30, REASON_NO_SECRETS, Some(1)), None);
        // Aktivierung bricht ab, bevor das Gerät beginnt: kein „Passwort falsch“
        assert_eq!(
            w.observe(30, REASON_NO_SECRETS, Some(AC_DEACTIVATED)),
            Some(Err(JoinError::Other("abgebrochen".into())))
        );
        // derselbe Grund nach dem Start zählt
        let mut w = Watch::new(REASON_NO_SECRETS);
        assert_eq!(w.observe(DEV_PREPARE, 0, Some(1)), None);
        assert_eq!(
            w.observe(120, REASON_NO_SECRETS, Some(AC_DEACTIVATED)),
            Some(Err(JoinError::WrongPassword))
        );
        // neuer Grund vor dem sichtbaren Start zählt ebenfalls
        let mut w = Watch::new(0);
        assert_eq!(
            w.observe(30, REASON_SSID_NOT_FOUND, None),
            Some(Err(JoinError::NotFound))
        );
    }

    #[test]
    fn deadline_only_reports() {
        let mut w = Watch::new(0);
        assert_eq!(w.observe(50, 0, Some(1)), None);
        assert_eq!(w.timed_out(), JoinError::Timeout);
        assert_eq!(w.observe(DEV_NEED_AUTH, 0, Some(1)), None);
        assert_eq!(w.timed_out(), JoinError::WrongPassword);
        assert_eq!(
            w.observe(DEV_ACTIVATED, 0, Some(AC_ACTIVATED)),
            Some(Ok(()))
        );
    }

    #[test]
    fn failure_reasons() {
        assert_eq!(classify(false, 7), JoinError::WrongPassword);
        assert_eq!(classify(true, 0), JoinError::WrongPassword);
        assert_eq!(classify(false, 53), JoinError::NotFound);
        assert_eq!(classify(false, 42), JoinError::Other("Grund 42".into()));
        assert_eq!(
            classify_call_error("Connection 'x' is not available on device wlan0"),
            JoinError::NotFound
        );
    }
}
