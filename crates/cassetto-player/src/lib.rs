//! Wiedergabe des Cassetto: eine Zustandsmaschine ([`player::Player`]) über einer
//! austauschbaren Musikquelle ([`source::MusicSource`]).
//!
//! Quellen: [`source::fake::FakeSource`] (simuliert, spielt „stumm“ in
//! Echtzeit; Entwicklung, Tests, Gerät ohne Spotify) und
//! [`source::soloist::SoloistSource`] (Spotify Soloist über seinen lokalen
//! WebSocket).
//!
//! Der Player läuft in einem eigenen Thread ([`player::spawn`]): Er hält die
//! Quelle, schreibt den Hörstand in die Bibliothek (nie im UI-Thread) und
//! meldet seinen Zustand als [`player::Event`].

pub mod clock;
pub mod player;
pub mod source;

pub use clock::{Clock, ManualClock, SystemClock};
pub use player::{
    AudioGate, Command, Event, Phase, Player, PlayerHandle, PlayerSettings, Snapshot,
};
pub use source::{MusicSource, PlayRequest, SourceProblem, SourceState, SourceStatus, TrackRef};
