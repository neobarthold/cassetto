//! [`Bluetooth`] über BlueZ (D-Bus, `zbus`, blockierend).
//!
//! Rechte: BlueZ erlaubt Aufrufe allen lokalen Benutzern (D-Bus-Policy
//! `context="default"`), polkit ist nicht beteiligt. Die Suche hängt an der
//! D-Bus-Verbindung: Sie bleibt für die Laufzeit des Bluetooth-Threads offen.
//!
//! Kopplungs-Agent „NoInputNoOutput“ (Kopfhörer haben keine Tasten für einen
//! Code): bestätigt nur das Gerät, das der Cassetto gerade selbst koppelt.
//! Kopplungswünsche von außen (auch zeitgleich von einem anderen Gerät) lehnt
//! er ab; der Adapter ist ohnehin nicht sichtbar und nicht koppelbar
//! (`Discoverable`/`Pairable` bleiben aus).
//!
//! BlueZ vergisst angemeldete Agenten bei einem Neustart: Ändert sich der
//! Besitzer des Namens `org.bluez` auf dem Bus, sucht die Anbindung den Adapter
//! neu und meldet den Agenten erneut an.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use zbus::blocking::{Connection, Proxy};
use zbus::proxy::CacheProperties;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

use crate::bt::{AdapterInfo, Bluetooth, BtDevice};

const BLUEZ: &str = "org.bluez";
const IF_ADAPTER: &str = "org.bluez.Adapter1";
const IF_DEVICE: &str = "org.bluez.Device1";
const IF_AGENT_MANAGER: &str = "org.bluez.AgentManager1";
const IF_OBJECT_MANAGER: &str = "org.freedesktop.DBus.ObjectManager";
const AGENT_PATH: &str = "/de/cassetto/agent";

type Objects = HashMap<OwnedObjectPath, HashMap<String, HashMap<String, OwnedValue>>>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.bluez.Error")]
enum AgentError {
    #[zbus(error)]
    ZBus(zbus::Error),
    Rejected(String),
}

/// Gerät (D-Bus-Pfad), das der Cassetto gerade selbst koppelt
type Target = Arc<Mutex<Option<String>>>;

/// Darf der Agent für `device` bestätigen? Nur das Gerät, das der Cassetto
/// gerade selbst koppelt.
fn agent_allows(target: Option<&str>, device: &str) -> bool {
    target == Some(device)
}

/// Kopplungs-Agent (NoInputNoOutput).
struct Agent {
    target: Target,
}

impl Agent {
    fn allow(&self, what: &str, device: &ObjectPath<'_>) -> Result<(), AgentError> {
        let target = self
            .target
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if agent_allows(target.as_deref(), device.as_str()) {
            log::debug!("Bluetooth-Agent: {what} für {} bestätigt", device.as_str());
            Ok(())
        } else {
            log::info!(
                "Bluetooth-Agent: {what} für {} abgelehnt (Cassetto koppelt dieses Gerät nicht)",
                device.as_str()
            );
            Err(AgentError::Rejected(
                "Cassetto koppelt dieses Gerät nicht".into(),
            ))
        }
    }
}

#[zbus::interface(name = "org.bluez.Agent1")]
impl Agent {
    fn release(&self) {}

    fn request_pin_code(&self, device: ObjectPath<'_>) -> Result<String, AgentError> {
        self.allow("PIN", &device)?;
        Ok("0000".into())
    }

    fn display_pin_code(&self, _device: ObjectPath<'_>, _pincode: &str) {}

    fn request_passkey(&self, device: ObjectPath<'_>) -> Result<u32, AgentError> {
        self.allow("Passkey", &device)?;
        Ok(0)
    }

    fn display_passkey(&self, _device: ObjectPath<'_>, _passkey: u32, _entered: u16) {}

    fn request_confirmation(
        &self,
        device: ObjectPath<'_>,
        _passkey: u32,
    ) -> Result<(), AgentError> {
        self.allow("Bestätigung", &device)
    }

    fn request_authorization(&self, device: ObjectPath<'_>) -> Result<(), AgentError> {
        self.allow("Kopplung", &device)
    }

    fn authorize_service(&self, device: ObjectPath<'_>, _uuid: &str) -> Result<(), AgentError> {
        self.allow("Dienst", &device)
    }

    fn cancel(&self) {}
}

pub struct BluezBt {
    conn: Connection,
    adapter: String,
    target: Target,
    /// eindeutiger Busname von BlueZ, bei dem der Agent angemeldet ist
    owner: Option<String>,
}

impl BluezBt {
    /// Systembus, ersten Adapter suchen, Agent anmelden.
    pub fn connect() -> Result<Self, String> {
        let conn = zbus::blocking::connection::Builder::system()
            .map_err(err)?
            .method_timeout(Duration::from_secs(40))
            .build()
            .map_err(err)?;
        let target: Target = Arc::new(Mutex::new(None));
        let mut me = Self {
            conn,
            adapter: String::new(),
            target: target.clone(),
            owner: None,
        };
        me.conn
            .object_server()
            .at(AGENT_PATH, Agent { target })
            .map_err(|e| format!("Bluetooth-Agent nicht bereitgestellt: {e}"))?;
        me.ensure_fresh()?;
        Ok(me)
    }

    /// Eindeutiger Busname von BlueZ (wechselt mit jedem Neustart).
    fn bluez_owner(&self) -> Result<String, String> {
        zbus::blocking::Proxy::new(
            &self.conn,
            "org.freedesktop.DBus",
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
        )
        .map_err(err)?
        .call("GetNameOwner", &(BLUEZ,))
        .map_err(err)
    }

    /// BlueZ neu gestartet (anderer Besitzer)? Dann Adapter neu suchen und
    /// Agent neu anmelden.
    fn ensure_fresh(&mut self) -> Result<(), String> {
        let owner = self.bluez_owner()?;
        if self.owner.as_deref() == Some(owner.as_str()) {
            return Ok(());
        }
        if self.owner.is_some() {
            log::info!("Bluetooth: BlueZ neu gestartet, melde Agent neu an");
        }
        self.adapter = self.find_adapter()?.ok_or("kein Bluetooth-Adapter")?;
        let path = ObjectPath::from_static_str_unchecked(AGENT_PATH);
        let r = self.proxy("/org/bluez", IF_AGENT_MANAGER).and_then(|p| {
            p.call::<_, _, ()>("RegisterAgent", &(&path, "NoInputNoOutput"))
                .map_err(err)?;
            p.call::<_, _, ()>("RequestDefaultAgent", &(&path,))
                .map_err(err)
        });
        if let Err(e) = r {
            log::warn!("Bluetooth-Agent nicht angemeldet: {e}");
        }
        self.owner = Some(owner);
        Ok(())
    }

    fn adapter_info(&self) -> Option<AdapterInfo> {
        let p = self.proxy(&self.adapter, IF_ADAPTER).ok()?;
        let powered = p.get_property::<bool>("Powered").ok()?;
        Some(AdapterInfo {
            powered,
            discovering: p.get_property::<bool>("Discovering").unwrap_or(false),
        })
    }

    fn proxy(&self, path: &str, iface: &'static str) -> Result<Proxy<'_>, String> {
        zbus::blocking::proxy::Builder::new(&self.conn)
            .destination(BLUEZ)
            .map_err(err)?
            .path(path.to_owned())
            .map_err(err)?
            .interface(iface)
            .map_err(err)?
            .cache_properties(CacheProperties::No)
            .build()
            .map_err(err)
    }

    fn objects(&self) -> Result<Objects, String> {
        self.proxy("/", IF_OBJECT_MANAGER)?
            .call("GetManagedObjects", &())
            .map_err(err)
    }

    fn find_adapter(&self) -> Result<Option<String>, String> {
        let mut adapters: Vec<String> = self
            .objects()?
            .into_iter()
            .filter(|(_, i)| i.contains_key(IF_ADAPTER))
            .map(|(p, _)| p.as_str().to_owned())
            .collect();
        adapters.sort();
        Ok(adapters.into_iter().next())
    }

    fn device_path(&self, address: &str) -> String {
        format!("{}/dev_{}", self.adapter, address.replace(':', "_"))
    }

    fn device_call(&self, address: &str, method: &str) -> Result<(), String> {
        self.proxy(&self.device_path(address), IF_DEVICE)?
            .call::<_, _, ()>(method, &())
            .map_err(err)
    }

    /// Suche mit Filter `Transport` (`bredr`, `le`, `auto`). Die App sucht
    /// nur `bredr`; `auto` nur zum Prüfen (Beispiel `probe bt-scan-all`).
    pub fn discover(&mut self, transport: &str) -> Result<(), String> {
        let p = self.proxy(&self.adapter, IF_ADAPTER)?;
        let filter: HashMap<&str, Value> = HashMap::from([("Transport", Value::from(transport))]);
        if let Err(e) = p.call::<_, _, ()>("SetDiscoveryFilter", &(filter,)) {
            log::debug!("SetDiscoveryFilter: {e}");
        }
        p.call::<_, _, ()>("StartDiscovery", &()).map_err(err)
    }
}

fn get<T: TryFrom<OwnedValue>>(m: &HashMap<String, OwnedValue>, k: &str) -> Option<T> {
    m.get(k).and_then(|v| T::try_from(v.clone()).ok())
}

impl Bluetooth for BluezBt {
    fn adapter(&mut self) -> Option<AdapterInfo> {
        if let Err(e) = self.ensure_fresh() {
            log::debug!("BlueZ: {e}");
            return None;
        }
        if let Some(info) = self.adapter_info() {
            return Some(info);
        }
        // Adapter verschwunden (z. B. neu angemeldet): neu suchen
        self.adapter = self.find_adapter().ok().flatten()?;
        self.adapter_info()
    }

    fn power_on(&mut self) -> Result<(), String> {
        self.proxy(&self.adapter, IF_ADAPTER)?
            .set_property("Powered", true)
            .map_err(err)
    }

    fn devices(&mut self) -> Result<Vec<BtDevice>, String> {
        let prefix = format!("{}/", self.adapter);
        let mut out = Vec::new();
        for (path, ifaces) in self.objects()? {
            if !path.as_str().starts_with(&prefix) {
                continue;
            }
            let Some(d) = ifaces.get(IF_DEVICE) else {
                continue;
            };
            let uuids: Vec<String> = get(d, "UUIDs").unwrap_or_default();
            let icon: Option<String> = get(d, "Icon");
            out.push(BtDevice {
                address: get(d, "Address").unwrap_or_default(),
                name: get::<String>(d, "Name")
                    .or_else(|| get(d, "Alias"))
                    .unwrap_or_default(),
                paired: get(d, "Paired").unwrap_or(false),
                trusted: get(d, "Trusted").unwrap_or(false),
                connected: get(d, "Connected").unwrap_or(false),
                audio: BtDevice::is_audio(icon.as_deref(), &uuids),
                rssi: get(d, "RSSI"),
            });
        }
        Ok(out)
    }

    fn start_discovery(&mut self) -> Result<(), String> {
        // Nur klassisches Bluetooth: Kopfhörer/Lautsprecher (A2DP)
        self.discover("bredr")
    }

    fn stop_discovery(&mut self) -> Result<(), String> {
        self.proxy(&self.adapter, IF_ADAPTER)?
            .call::<_, _, ()>("StopDiscovery", &())
            .map_err(err)
    }

    fn pair(&mut self, address: &str) -> Result<(), String> {
        let set = |t: Option<String>| *self.target.lock().unwrap_or_else(|e| e.into_inner()) = t;
        set(Some(self.device_path(address)));
        let r = self.device_call(address, "Pair");
        set(None);
        match r {
            Err(e) if e.contains("AlreadyExists") => Ok(()),
            r => r,
        }
    }

    fn trust(&mut self, address: &str) -> Result<(), String> {
        self.proxy(&self.device_path(address), IF_DEVICE)?
            .set_property("Trusted", true)
            .map_err(err)
    }

    fn connect(&mut self, address: &str) -> Result<(), String> {
        self.device_call(address, "Connect")
    }

    fn disconnect(&mut self, address: &str) -> Result<(), String> {
        self.device_call(address, "Disconnect")
    }

    fn remove(&mut self, address: &str) -> Result<(), String> {
        let dev = ObjectPath::try_from(self.device_path(address)).map_err(err)?;
        self.proxy(&self.adapter, IF_ADAPTER)?
            .call::<_, _, ()>("RemoveDevice", &(dev,))
            .map_err(err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_confirms_only_the_device_being_paired() {
        let a = "/org/bluez/hci0/dev_11_22_33_44_55_66";
        let b = "/org/bluez/hci0/dev_AA_BB_CC_00_11_22";
        assert!(agent_allows(Some(a), a));
        assert!(
            !agent_allows(Some(a), b),
            "anderes Gerät während der Kopplung"
        );
        assert!(!agent_allows(None, a), "keine Kopplung vom Cassetto aus");
    }
}
