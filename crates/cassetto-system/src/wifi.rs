//! WLAN: Typen und Schnittstelle zum Netzwerk-Dienst ([`Wifi`]), umgesetzt
//! über NetworkManager ([`crate::nm`]) und für Tests/Mac als Attrappe
//! ([`crate::fake`]).

use std::time::Duration;

use serde::Serialize;

/// Name des Einrichtungs-Hotspots (wie die alte Mello).
pub const HOTSPOT_SSID: &str = "Cassetto-Setup";
/// Adresse des Geräts im Hotspot (NetworkManager „shared“, Standardnetz).
pub const HOTSPOT_ADDRESS: &str = "10.42.0.1";

/// Ein gespeichertes WLAN (Profil in NetworkManager).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SavedNetwork {
    /// Profil-UUID (Schlüssel zum Umschalten)
    pub uuid: String,
    /// Profilname, z. B. `netplan-wlan0-Wifi`
    pub id: String,
    pub ssid: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Security {
    Open,
    /// WPA/WPA2-Personal
    Psk,
    /// WPA3-Personal
    Sae,
    /// WPA-Enterprise (802.1X): auf dem Cassetto nicht einrichtbar
    Enterprise,
}

/// Ein Netz in Reichweite.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AccessPoint {
    pub ssid: String,
    /// 0..=100
    pub strength: u8,
    pub security: Security,
}

/// Zustand der WLAN-Verbindung.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct LinkStatus {
    /// mit einem Netz verbunden (nicht Hotspot)
    pub connected: bool,
    /// gerade beim Verbinden
    pub connecting: bool,
    pub ssid: Option<String>,
    /// UUID des aktiven Profils
    pub uuid: Option<String>,
    pub ip: Option<String>,
    /// 0..=100
    pub signal: Option<u8>,
    /// eigener Hotspot aktiv
    pub hotspot: bool,
}

/// Warum ein Verbindungsversuch scheiterte.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "detail", rename_all = "snake_case")]
pub enum JoinError {
    /// Router hat das Passwort abgelehnt (bzw. es fehlt). Ein verlorener
    /// Handshake sieht für NetworkManager genauso aus, daher der vorsichtige
    /// Text.
    WrongPassword,
    /// Netz nicht in Reichweite
    NotFound,
    /// keine Verbindung in der Wartezeit
    Timeout,
    Other(String),
}

impl JoinError {
    /// Kurz, auf Deutsch, für Gerät und Einrichtungsseite.
    pub fn text(&self) -> String {
        match self {
            Self::WrongPassword => "Passwort falsch oder Verbindung abgebrochen".into(),
            Self::NotFound => "Netz nicht gefunden".into(),
            Self::Timeout => "Keine Verbindung (Zeit abgelaufen)".into(),
            Self::Other(e) => format!("Verbindung fehlgeschlagen ({e})"),
        }
    }
}

impl std::fmt::Display for JoinError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text())
    }
}

/// Netzwerk-Dienst des Geräts (blockierend; läuft im WLAN-Thread).
pub trait Wifi: Send {
    /// Gibt es ein WLAN-Gerät (wlan0)?
    fn available(&mut self) -> bool;
    fn status(&mut self) -> Result<LinkStatus, String>;
    /// Gespeicherte WLAN-Profile (ohne den Hotspot).
    fn saved(&mut self) -> Result<Vec<SavedNetwork>, String>;
    /// Neu suchen und Netze in Reichweite liefern (nur im Client-Betrieb
    /// möglich, nicht während der Hotspot läuft).
    fn scan(&mut self) -> Result<Vec<AccessPoint>, String>;
    /// Profil aktivieren und warten, bis verbunden. Läuft die Frist ab,
    /// meldet es nur [`JoinError::Timeout`] und lässt NetworkManager weiter
    /// versuchen: Ein von Hand getrenntes Profil verbindet sich sonst nicht
    /// mehr von selbst.
    fn activate(&mut self, uuid: &str, wait: Duration) -> Result<(), JoinError>;
    /// Neues Profil anlegen, zunächst nur im Speicher (verschwindet bei
    /// einem Neustart); [`Wifi::save`] schreibt es nach dem Erfolg auf die
    /// Karte. `hidden`: Netz sendet seinen Namen nicht (stand nicht in der
    /// Suchliste). Profilname `cassetto-<ssid>`. Liefert die UUID.
    fn add_network(
        &mut self,
        ssid: &str,
        password: &str,
        security: Security,
        hidden: bool,
    ) -> Result<String, String>;
    /// Profil aus [`Wifi::add_network`] dauerhaft speichern.
    fn save(&mut self, uuid: &str) -> Result<(), String>;
    fn delete(&mut self, uuid: &str) -> Result<(), String>;
    /// Bestes bekanntes Netz in Reichweite verbinden (wie
    /// `nmcli device connect wlan0`; klappt auch, nachdem NetworkManager
    /// selbst aufgegeben hat). Trennt nie, auch nicht nach der Frist.
    fn connect_known(&mut self, wait: Duration) -> Result<(), JoinError>;
    /// Wie [`Wifi::connect_known`], aber nur anstoßen, nicht warten (beim
    /// Beenden der App).
    fn kick_known(&mut self) -> Result<(), JoinError>;
    /// Hotspot starten (Profil nur im Speicher, nie auf der Karte).
    fn start_hotspot(&mut self, ssid: &str, password: &str) -> Result<(), String>;
    /// Hotspot beenden und sein Profil löschen. Ohne Hotspot: nichts.
    fn stop_hotspot(&mut self) -> Result<(), String>;
    /// Nur Attrappe (Test-Ablauf `CASSETTO_DEMO=settings`): nächster
    /// Verbindungsversuch scheitert mit falschem Passwort.
    fn test_fail_next_join(&mut self) {}
}

/// Netze in Reichweite für die Einrichtungsseite: je SSID das stärkste,
/// ohne versteckte und ohne den eigenen Hotspot, stärkste zuerst.
pub fn tidy_scan(mut aps: Vec<AccessPoint>) -> Vec<AccessPoint> {
    aps.retain(|a| !a.ssid.trim().is_empty() && a.ssid != HOTSPOT_SSID);
    aps.sort_by(|a, b| b.strength.cmp(&a.strength).then(a.ssid.cmp(&b.ssid)));
    let mut seen = std::collections::HashSet::new();
    aps.retain(|a| seen.insert(a.ssid.clone()));
    aps.truncate(40);
    aps
}

/// Gespeicherte Netze für die Anzeige: je SSID einmal (das aktive gewinnt),
/// sortiert nach Name.
pub fn tidy_saved(mut saved: Vec<SavedNetwork>, active: Option<&str>) -> Vec<SavedNetwork> {
    saved.retain(|s| s.ssid != HOTSPOT_SSID && !s.ssid.is_empty());
    saved.sort_by(|a, b| {
        a.ssid
            .to_lowercase()
            .cmp(&b.ssid.to_lowercase())
            .then((Some(b.uuid.as_str()) == active).cmp(&(Some(a.uuid.as_str()) == active)))
    });
    let mut seen = std::collections::HashSet::new();
    saved.retain(|s| seen.insert(s.ssid.clone()));
    saved
}

/// Profilname eines über die Einrichtung angelegten Netzes. Der Präfix hält
/// ihn sicher vom Hotspot-Profil („Cassetto-Setup“) und von Profilen anderer
/// Herkunft (`netplan-…`) getrennt.
pub fn profile_name(ssid: &str) -> String {
    format!("cassetto-{ssid}")
}

/// Zeichen des Hotspot-Passworts: Ziffern und Kleinbuchstaben ohne leicht
/// verwechselbare (0/o, 1/l/i).
pub const PASSWORD_ALPHABET: &[u8] = b"23456789abcdefghjkmnpqrstuvwxyz";
pub const PASSWORD_LEN: usize = 12;

/// Hotspot-Passwort: 12 Zeichen aus [`PASSWORD_ALPHABET`] (etwa 59 Bit), aus
/// dem Zufall des Systems. Kleinbuchstaben lassen sich am Handy ohne
/// Umschalten tippen; der QR-Code erspart das Tippen meist ganz.
pub fn hotspot_password() -> String {
    let n = PASSWORD_ALPHABET.len();
    // nur Bytes unterhalb eines Vielfachen von n: keine Schieflage
    let limit = 256 - 256 % n;
    let mut out = String::with_capacity(PASSWORD_LEN);
    let mut fallback = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    while out.len() < PASSWORD_LEN {
        let mut b = [0u8; 32];
        if getrandom::fill(&mut b).is_err() {
            // ohne Zufall des Systems: Zeit als Notbehelf (nur 10 min gültig)
            for x in &mut b {
                fallback = fallback
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                *x = (fallback >> 64) as u8;
            }
        }
        for x in b {
            if (x as usize) < limit && out.len() < PASSWORD_LEN {
                out.push(char::from(PASSWORD_ALPHABET[x as usize % n]));
            }
        }
    }
    out
}

/// Zufällige UUID (Version 4) für neue Profile.
pub fn new_uuid() -> String {
    let mut b = [0u8; 16];
    let _ = getrandom::fill(&mut b);
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &h[0..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..32]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ap(ssid: &str, strength: u8) -> AccessPoint {
        AccessPoint {
            ssid: ssid.into(),
            strength,
            security: Security::Psk,
        }
    }

    #[test]
    fn scan_is_deduplicated_and_sorted() {
        let list = tidy_scan(vec![
            ap("Nachbar", 40),
            ap("Heim", 50),
            ap("", 99),
            ap(HOTSPOT_SSID, 90),
            ap("Heim", 80),
        ]);
        assert_eq!(
            list.iter()
                .map(|a| (a.ssid.as_str(), a.strength))
                .collect::<Vec<_>>(),
            [("Heim", 80), ("Nachbar", 40)]
        );
    }

    #[test]
    fn saved_is_deduplicated_active_first() {
        let s = |u: &str, ssid: &str| SavedNetwork {
            uuid: u.into(),
            id: ssid.into(),
            ssid: ssid.into(),
        };
        let list = tidy_saved(
            vec![s("1", "b"), s("2", "A"), s("3", "b"), s("4", HOTSPOT_SSID)],
            Some("3"),
        );
        assert_eq!(
            list.iter().map(|n| n.uuid.as_str()).collect::<Vec<_>>(),
            ["2", "3"]
        );
    }

    #[test]
    fn password_and_uuid_shapes() {
        let p = hotspot_password();
        assert_eq!(p.len(), 12);
        assert!(p.bytes().all(|b| PASSWORD_ALPHABET.contains(&b)));
        for bad in *b"0Oo1lIi" {
            assert!(!PASSWORD_ALPHABET.contains(&bad), "{}", bad as char);
        }
        assert_ne!(hotspot_password(), p);
        assert_eq!(profile_name("Heim"), "cassetto-Heim");
        let u = new_uuid();
        assert_eq!(u.len(), 36);
        assert_eq!(&u[14..15], "4");
        assert_ne!(new_uuid(), u);
    }
}
