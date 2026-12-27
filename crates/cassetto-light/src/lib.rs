//! Licht des Cassetto, unabhängig vom Gerät: läuft auf dem Pi (Sockellicht) und
//! auf dem Funkchip des Nachtlichts, deshalb ohne `std`.
//!
//! - [`scene`]: Farben, Bewegungen, Überblenden
//! - [`sk9822`]: fertiges Bild für den Lichtstreifen, mit Stromgrenze
//! - [`plan`]: was das Nachtlicht wann zeigt (feste Zeitpunkte in Weltzeit)
//! - [`lamp`]: das Nachtlicht selbst (Lage der LEDs, was wann vorgeht)
//! - [`link`]: Funk zwischen Cassetto und Nachtlicht (Code, Ausweis, Nachrichten)
//! - [`radio`]: die Lampen-Seite davon (koppeln, nach dem Plan fragen)
//! - [`http`]: Anfrage und Antwort als Bytes
//! - [`store`], [`setup`]: Speicher der Lampe

#![cfg_attr(not(test), no_std)]

extern crate alloc;

pub mod http;
pub mod lamp;
pub mod link;
pub mod plan;
pub mod radio;
pub mod scene;
pub mod setup;
pub mod sk9822;
pub mod store;
