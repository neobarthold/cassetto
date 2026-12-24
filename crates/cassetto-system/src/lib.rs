//! Systemfunktionen des Cassetto (Konzept Abschnitt 3 „System“, Phase 4):
//! WLAN über NetworkManager, Einrichtung neuer Netze über den Hotspot
//! „Cassetto-Setup“, WLAN-Wächter, Bluetooth über BlueZ, Neustart und
//! Herunterfahren über logind.
//!
//! Alles läuft in zwei eigenen Threads (WLAN, Bluetooth), gesteuert über
//! [`SystemHandle`]: Befehle rein, Zustand ([`SystemState`]) raus. Oberfläche
//! (cassetto-core) und Einrichtungsseite (cassetto-web) lesen denselben Zustand.
//! Die Anbindung an NetworkManager/BlueZ steckt hinter den Schnittstellen
//! [`wifi::Wifi`] und [`bt::Bluetooth`]; Tests und der Mac nutzen die
//! Attrappen aus [`fake`].

pub mod bluez;
pub mod bt;
pub mod fake;
pub mod keeper;
pub mod nm;
pub mod power;
pub mod relink;
pub mod service;
pub mod wifi;
pub mod wifictl;

pub use bt::{BtCmd, BtDevice, BtState};
pub use service::{Backend, Options, SystemHandle, SystemState};
pub use wifi::{AccessPoint, LinkStatus, SavedNetwork, Security};
pub use wifictl::{SetupPhase, SetupState, WifiCmd, WifiState};
