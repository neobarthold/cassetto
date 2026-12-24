//! Attrappen für Tests und für den Mac (kein NetworkManager, kein BlueZ):
//! verhalten sich wie ein Pi mit einem Heimnetz und ein paar Geräten in der
//! Nähe. `CASSETTO_SYSTEM=fake` nimmt sie auch auf Linux.

use std::time::Duration;

use crate::bt::{AdapterInfo, Bluetooth, BtDevice};
use crate::wifi::{AccessPoint, JoinError, LinkStatus, SavedNetwork, Security, Wifi, new_uuid};

/// Ausgang eines Verbindungsversuchs
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Ok,
    Fail(JoinError),
}

pub struct FakeWifi {
    pub profiles: Vec<SavedNetwork>,
    pub nearby: Vec<AccessPoint>,
    /// aktives Profil (UUID)
    pub active: Option<String>,
    pub hotspot: Option<String>,
    /// Ausgänge der nächsten `activate`-Aufrufe (leer: Ok)
    pub next_join: Vec<Outcome>,
    /// Ausgänge der nächsten `connect_known`-Aufrufe (leer: Ok)
    pub next_known: Vec<Outcome>,
    pub join_attempts: u32,
    pub known_attempts: u32,
    /// `kick_known` (nur anstoßen)
    pub kicks: u32,
    /// angelegt, aber noch nicht gespeichert (UUIDs)
    pub unsaved: Vec<String>,
    /// `hidden` beim letzten `add_network`
    pub last_hidden: Option<bool>,
    /// NetworkManager erreichbar (false: wie nach einem Absturz)
    pub up: bool,
}

impl FakeWifi {
    /// Verbunden mit „Heim“, in Reichweite außerdem „Nachbar“ und „Café“.
    pub fn home() -> Self {
        let home = SavedNetwork {
            uuid: new_uuid(),
            id: "netplan-wlan0-Heim".into(),
            ssid: "Heim".into(),
        };
        let ap = |ssid: &str, strength, security| AccessPoint {
            ssid: ssid.into(),
            strength,
            security,
        };
        Self {
            active: Some(home.uuid.clone()),
            profiles: vec![home],
            nearby: vec![
                ap("Heim", 78, Security::Psk),
                ap("Nachbar", 52, Security::Psk),
                ap("Café", 31, Security::Open),
                ap("Büro", 20, Security::Enterprise),
            ],
            hotspot: None,
            next_join: Vec::new(),
            next_known: Vec::new(),
            join_attempts: 0,
            known_attempts: 0,
            kicks: 0,
            unsaved: Vec::new(),
            last_hidden: None,
            up: true,
        }
    }

    pub fn hotspot_on(&self) -> bool {
        self.hotspot.is_some()
    }

    pub fn add_saved(&mut self, ssid: &str) {
        self.profiles.push(SavedNetwork {
            uuid: new_uuid(),
            id: ssid.into(),
            ssid: ssid.into(),
        });
        if !self.nearby.iter().any(|a| a.ssid == ssid) {
            self.nearby.push(AccessPoint {
                ssid: ssid.into(),
                strength: 60,
                security: Security::Psk,
            });
        }
    }

    pub fn drop_link(&mut self) {
        self.active = None;
    }

    fn take(list: &mut Vec<Outcome>) -> Outcome {
        if list.is_empty() {
            Outcome::Ok
        } else {
            list.remove(0)
        }
    }
}

impl Wifi for FakeWifi {
    fn available(&mut self) -> bool {
        self.up
    }

    fn status(&mut self) -> Result<LinkStatus, String> {
        if self.hotspot.is_some() {
            return Ok(LinkStatus {
                hotspot: true,
                ssid: self.hotspot.clone(),
                ip: Some(crate::wifi::HOTSPOT_ADDRESS.into()),
                ..Default::default()
            });
        }
        let p = self
            .active
            .as_ref()
            .and_then(|u| self.profiles.iter().find(|p| &p.uuid == u));
        Ok(match p {
            Some(p) => LinkStatus {
                connected: true,
                ssid: Some(p.ssid.clone()),
                uuid: Some(p.uuid.clone()),
                ip: Some("192.168.1.20".into()),
                signal: Some(70),
                ..Default::default()
            },
            None => LinkStatus::default(),
        })
    }

    fn saved(&mut self) -> Result<Vec<SavedNetwork>, String> {
        Ok(self.profiles.clone())
    }

    fn scan(&mut self) -> Result<Vec<AccessPoint>, String> {
        if self.hotspot.is_some() {
            return Err("Suche im Hotspot-Betrieb nicht möglich".into());
        }
        Ok(self.nearby.clone())
    }

    fn activate(&mut self, uuid: &str, _wait: Duration) -> Result<(), JoinError> {
        self.join_attempts += 1;
        if !self.profiles.iter().any(|p| p.uuid == uuid) {
            return Err(JoinError::Other("unbekanntes Profil".into()));
        }
        self.hotspot = None;
        match Self::take(&mut self.next_join) {
            Outcome::Ok => {
                self.active = Some(uuid.to_owned());
                Ok(())
            }
            Outcome::Fail(e) => {
                self.active = None;
                Err(e)
            }
        }
    }

    fn add_network(
        &mut self,
        ssid: &str,
        _password: &str,
        _security: Security,
        hidden: bool,
    ) -> Result<String, String> {
        let uuid = new_uuid();
        self.profiles.push(SavedNetwork {
            uuid: uuid.clone(),
            id: crate::wifi::profile_name(ssid),
            ssid: ssid.into(),
        });
        self.unsaved.push(uuid.clone());
        self.last_hidden = Some(hidden);
        Ok(uuid)
    }

    fn save(&mut self, uuid: &str) -> Result<(), String> {
        self.unsaved.retain(|u| u != uuid);
        Ok(())
    }

    fn delete(&mut self, uuid: &str) -> Result<(), String> {
        self.profiles.retain(|p| p.uuid != uuid);
        self.unsaved.retain(|u| u != uuid);
        if self.active.as_deref() == Some(uuid) {
            self.active = None;
        }
        Ok(())
    }

    fn connect_known(&mut self, _wait: Duration) -> Result<(), JoinError> {
        self.known_attempts += 1;
        if self.hotspot.is_some() {
            return Err(JoinError::Other("Hotspot aktiv".into()));
        }
        match Self::take(&mut self.next_known) {
            Outcome::Ok => {
                let best = self
                    .profiles
                    .iter()
                    .find(|p| self.nearby.iter().any(|a| a.ssid == p.ssid))
                    .map(|p| p.uuid.clone());
                match best {
                    Some(u) => {
                        self.active = Some(u);
                        Ok(())
                    }
                    None => Err(JoinError::NotFound),
                }
            }
            Outcome::Fail(e) => Err(e),
        }
    }

    fn kick_known(&mut self) -> Result<(), JoinError> {
        self.kicks += 1;
        Ok(())
    }

    fn start_hotspot(&mut self, ssid: &str, password: &str) -> Result<(), String> {
        if password.len() < 8 {
            return Err("Passwort zu kurz".into());
        }
        self.active = None;
        self.hotspot = Some(ssid.to_owned());
        Ok(())
    }

    fn stop_hotspot(&mut self) -> Result<(), String> {
        self.hotspot = None;
        Ok(())
    }

    fn test_fail_next_join(&mut self) {
        // zweimal: der erste gilt als verlorener Handshake
        self.next_join = vec![Outcome::Fail(JoinError::WrongPassword); 2];
    }
}

pub struct FakeBluetooth {
    pub powered: bool,
    pub discovering: bool,
    pub list: Vec<BtDevice>,
    /// sichtbar, solange gesucht wird (oder schon bekannt)
    nearby: Vec<BtDevice>,
    /// Kopfhörer eingeschaltet?
    pub reachable: bool,
    /// erster Kopplungsversuch scheitert (wie oft am Pi 3)
    pub first_pair_fails: bool,
    pub pair_calls: u32,
    pub connect_calls: u32,
    /// BlueZ erreichbar
    pub up: bool,
}

impl FakeBluetooth {
    /// In der Nähe: Kopfhörer (Audio), ein Handy, ein Gerät ohne Namen.
    pub fn with_nearby() -> Self {
        let d = |address: &str, name: &str, audio: bool, rssi| BtDevice {
            address: address.into(),
            name: name.into(),
            audio,
            rssi: Some(rssi),
            ..Default::default()
        };
        Self {
            powered: false,
            discovering: false,
            list: Vec::new(),
            nearby: vec![
                d("11:22:33:44:55:66", "Kopfhörer", true, -60),
                d("AA:BB:CC:00:11:22", "Handy", false, -50),
                d("DE:AD:BE:EF:00:01", "DE-AD-BE-EF-00-01", false, -70),
            ],
            reachable: true,
            first_pair_fails: true,
            pair_calls: 0,
            connect_calls: 0,
            up: true,
        }
    }

    pub fn device(&self, address: &str) -> Option<&BtDevice> {
        self.list.iter().find(|d| d.address == address)
    }

    fn device_mut(&mut self, address: &str) -> Result<&mut BtDevice, String> {
        self.list
            .iter_mut()
            .find(|d| d.address == address)
            .ok_or_else(|| "unbekanntes Gerät".to_string())
    }

    /// Gerät gilt schon als gekoppelt und vertraut (z. B. vor einem Neustart).
    pub fn make_paired(&mut self, address: &str) {
        if let Some(mut d) = self.nearby.iter().find(|d| d.address == address).cloned() {
            d.paired = true;
            d.trusted = true;
            d.rssi = None;
            self.list.retain(|x| x.address != address);
            self.list.push(d);
        }
    }
}

impl Bluetooth for FakeBluetooth {
    fn adapter(&mut self) -> Option<AdapterInfo> {
        if !self.up {
            return None;
        }
        Some(AdapterInfo {
            powered: self.powered,
            discovering: self.discovering,
        })
    }

    fn power_on(&mut self) -> Result<(), String> {
        self.powered = true;
        Ok(())
    }

    fn devices(&mut self) -> Result<Vec<BtDevice>, String> {
        Ok(self.list.clone())
    }

    fn start_discovery(&mut self) -> Result<(), String> {
        if !self.powered {
            return Err("ausgeschaltet".into());
        }
        self.discovering = true;
        for d in &self.nearby {
            if !self.list.iter().any(|x| x.address == d.address) {
                self.list.push(d.clone());
            }
        }
        Ok(())
    }

    fn stop_discovery(&mut self) -> Result<(), String> {
        self.discovering = false;
        Ok(())
    }

    fn pair(&mut self, address: &str) -> Result<(), String> {
        self.pair_calls += 1;
        if self.discovering {
            return Err("Adapter sucht noch".into());
        }
        if self.first_pair_fails && self.pair_calls == 1 {
            return Err("Authentication Failed".into());
        }
        self.device_mut(address)?.paired = true;
        Ok(())
    }

    fn trust(&mut self, address: &str) -> Result<(), String> {
        self.device_mut(address)?.trusted = true;
        Ok(())
    }

    fn connect(&mut self, address: &str) -> Result<(), String> {
        self.connect_calls += 1;
        if !self.reachable {
            return Err("Page Timeout".into());
        }
        self.device_mut(address)?.connected = true;
        Ok(())
    }

    fn disconnect(&mut self, address: &str) -> Result<(), String> {
        self.device_mut(address)?.connected = false;
        Ok(())
    }

    fn remove(&mut self, address: &str) -> Result<(), String> {
        self.list.retain(|d| d.address != address);
        Ok(())
    }
}
