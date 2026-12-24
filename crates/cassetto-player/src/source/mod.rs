//! Schnittstelle „Musikquelle“ (Konzept Abschnitt 3): Der Player spricht nur
//! über [`MusicSource`] mit der Quelle. So lässt sich Spotify später durch
//! eine andere Quelle ersetzen.
//!
//! Alle Aufrufe kommen aus dem Player-Thread und dürfen nicht lange
//! blockieren: [`MusicSource::load`] kehrt sofort zurück, die Quelle meldet
//! danach über [`MusicSource::status`] erst `Loading`, dann `Playing`.

pub mod fake;
pub mod soloist;

/// Ein Kapitel, wie die Bibliothek es kennt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackRef {
    pub uri: String,
    pub duration_ms: u64,
}

/// Folge `context_uri` ab Kapitel `track_index`, Stelle `position_ms`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayRequest {
    pub context_uri: String,
    /// Kapitel der Folge (leer = unbekannt, die Quelle ermittelt sie selbst)
    pub tracks: Vec<TrackRef>,
    pub track_index: usize,
    pub position_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceState {
    /// nichts geladen
    Idle,
    /// startet bzw. springt an die gespeicherte Stelle
    Loading,
    Playing,
    Paused,
    /// Ende der Folge erreicht (die Quelle hat selbst angehalten)
    Ended,
    /// Quelle nicht nutzbar, siehe [`SourceProblem`]
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceProblem {
    /// Dienst nicht erreichbar (Soloist läuft nicht)
    Unreachable,
    /// Kein Spotify-Konto verbunden (einmal „Cassetto“ in der Spotify-App wählen)
    NotLoggedIn,
    /// Ein anderes Gerät hat die Wiedergabe übernommen
    OtherDevice,
    /// Start gescheitert
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceStatus {
    pub state: SourceState,
    /// Kapitel (0-basiert) und Stelle darin
    pub track_index: usize,
    pub position_ms: u64,
    pub problem: Option<SourceProblem>,
    /// Die Quelle hält gerade Ton an, der nicht laufen soll (ein
    /// aufgegebener oder gescheiterter Start läuft doch noch an): Der Player
    /// lässt den Ausgang stumm, bis sie wirklich angehalten hat.
    pub hold_mute: bool,
    /// Zustand noch nicht bestätigt (gerade verbunden, die Quelle fragt erst
    /// nach, was auf dem Gerät läuft): `Idle` heißt dann nicht „still“.
    pub pending: bool,
}

impl SourceStatus {
    pub fn idle() -> Self {
        Self {
            state: SourceState::Idle,
            track_index: 0,
            position_ms: 0,
            problem: None,
            hold_mute: false,
            pending: false,
        }
    }
}

pub trait MusicSource: Send {
    /// Kurzname fürs Log (`fake`, `soloist`).
    fn kind(&self) -> &'static str;
    /// Folge laden und abspielen. Was vorher lief, verstummt sofort; der
    /// Start selbst läuft im Hintergrund (Status `Loading`).
    fn load(&mut self, req: PlayRequest);
    fn pause(&mut self);
    fn resume(&mut self);
    /// Innerhalb der geladenen Folge springen.
    fn seek(&mut self, track_index: usize, position_ms: u64);
    /// Anhalten und entladen.
    fn stop(&mut self);
    fn status(&mut self) -> SourceStatus;
    /// Nach dem Start: diese Folge ist bereitgelegt (nicht geladen). Läuft in
    /// der Quelle gerade etwas, wird es angehalten; ist es diese Folge,
    /// meldet die Quelle danach ihren Stand (`Paused`), und der Player
    /// übernimmt ihn.
    fn adopt(&mut self, _req: PlayRequest) {}
    /// Programm endet: anhalten, ohne lange zu warten.
    fn shutdown(&mut self) {
        self.pause()
    }
}

impl<T: MusicSource + ?Sized> MusicSource for Box<T> {
    fn kind(&self) -> &'static str {
        (**self).kind()
    }
    fn load(&mut self, req: PlayRequest) {
        (**self).load(req)
    }
    fn pause(&mut self) {
        (**self).pause()
    }
    fn resume(&mut self) {
        (**self).resume()
    }
    fn seek(&mut self, track_index: usize, position_ms: u64) {
        (**self).seek(track_index, position_ms)
    }
    fn stop(&mut self) {
        (**self).stop()
    }
    fn status(&mut self) -> SourceStatus {
        (**self).status()
    }
    fn adopt(&mut self, req: PlayRequest) {
        (**self).adopt(req)
    }
    fn shutdown(&mut self) {
        (**self).shutdown()
    }
}
