//! Zustandsmaschine der Wiedergabe.
//!
//! Der Player hält die Musikquelle und eine eigene Verbindung zur Bibliothek.
//! Befehle ([`Command`]) kommen vom UI-Thread über einen Kanal, der Player
//! fragt die Quelle regelmäßig ab ([`Player::tick`]) und meldet Zustand und
//! gespeicherten Hörstand als [`Event`]. SQLite wird nur hier geschrieben,
//! nie im UI-Thread.
//!
//! Verhalten (Konzept, Prototyp, alte Mello):
//! - Folge antippen: alter Ton sofort aus (Ausgang stumm, bis die neue Folge
//!   spielt), Zustand sofort `Loading`, Start an der gespeicherten Stelle,
//!   wenn jünger als die Weiterhören-Dauer, sonst von vorn.
//! - Kapitel zurück: innerhalb der ersten 5 s eines Kapitels ins vorige,
//!   sonst an den Kapitelanfang. Kapitel vor im letzten Kapitel: Folge gilt
//!   als gehört und hält an wie am natürlichen Ende – nie startet von selbst
//!   die nächste Folge (Eltern-Wunsch: nach einer Folge ist Schluss).
//! - Ende der Folge: anhalten, als gehört markieren (Stelle zurück auf den
//!   Anfang). Play danach startet die Folge von vorn.
//! - Auto-Pause: nach N Minuten Wiedergabe pausieren, „Gute Nacht“. Die Zeit
//!   läuft nur während der Wiedergabe und beginnt neu, wenn nach einer Pause
//!   (oder „Gute Nacht“) wieder gestartet wird; ein Folgenwechsel während der
//!   Wiedergabe setzt sie nicht zurück.
//! - Hörstand speichern: alle `save_every` während der Wiedergabe, bei Pause,
//!   bei Folgenwechsel, bei Stopp/Beenden. Nie während `Loading` und nie,
//!   solange die Stelle unverändert ist (kurzes Antippen ändert nichts). Eine
//!   gehörte Folge verliert ihren Haken erst nach echtem Fortschritt
//!   ([`UNHEARD_AFTER_MS`]).
//! - Hat die Quelle die Folge verloren (Fehler, anderes Gerät, Verbindung
//!   weg), fragt der Player sie trotzdem weiter ab: Meldet sie die Folge
//!   wieder als spielend oder pausiert, übernimmt er sie.
//! - Stumm ist der Ausgang nur, solange geladen oder gesprungen wird; in
//!   jedem anderen Zustand schaltet `tick` ihn wieder an. Ausnahme: Die
//!   Quelle meldet `hold_mute` (ein aufgegebener oder gescheiterter Start
//!   läuft doch noch an und wird gerade angehalten) – dann bleibt er stumm,
//!   bis sie wirklich angehalten hat.
//! - „Gute Nacht“: Spielt die Quelle danach trotzdem (z. B. eine verlorene
//!   Pause), wird die Pause erneut gesendet – innerhalb von
//!   [`GOOD_NIGHT_REPAUSE_MS`] und höchstens [`GOOD_NIGHT_REPAUSE_MAX`]-mal.
//!   Spielt sie danach, gilt das als bewusstes Fortsetzen (Spotify-App), die
//!   Auto-Pause beginnt neu.
//! - Einschlafhörbuch ([`Command::PlaySleep`], Konzept
//!   `docs/einschlafhoerbuch.html`): Start am Anfang des gespeicherten
//!   Kapitels (gehört: von vorn; die Weiterhören-Dauer gilt nicht), in
//!   Lautstärkestufe 1, ohne Auto-Pause. Eigene Stopp-Uhr in Wandzeit ab dem
//!   Start (läuft auch während Pausen weiter) oder bis zum Ende der Folge
//!   („Hörbuchende“, das gewählte Hörbuch ganz abspielen). Stopp:
//!   [`SLEEP_FADE_MS`] in [`SLEEP_FADE_STEPS`] Stufen leiser, dann Pause. Der
//!   Mixer bleibt danach still (`set_sleep_volume(Some(0))`), bis jemand
//!   ausdrücklich wieder abspielt (Play, Weiter, nächstes Hörbuch – jeweils
//!   erst stumm, dann frei); nie ohne Beleg lauter. Die Quelle wird erst
//!   entladen, wenn sie [`HOLD_MS`] lang bestätigt still ist (`Paused`,
//!   bestätigtes `Idle`), spielt sie weiter, wird erneut pausiert (nach
//!   [`GOOD_NIGHT_REPAUSE_MAX`] Versuchen trotzdem entladen, still bleibt es).
//!   Hörstand auf den Anfang des Kapitels, in dem gestoppt wurde (wer
//!   eingeschlafen ist, hat den Rest nicht gehört). Ende der Folge: Stopp wie
//!   oben, gilt als gehört.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use cassetto_library::{Library, Progress, StartPoint};

use crate::clock::Clock;
use crate::source::{MusicSource, PlayRequest, SourceProblem, SourceState, TrackRef};

/// Stummschalten des Ausgangs (Mixer), damit beim Wechsel sofort Ruhe ist
/// und das Vorspulen an die gespeicherte Stelle nicht zu hören ist.
pub trait AudioGate: Send {
    fn set_muted(&self, muted: bool);
    /// Einschlafhörbuch: statt der gewählten Stufe Stufe 1 in
    /// `n`/[`SLEEP_FADE_STEPS`] (6 = voll, 0 = still); `None` = wieder die
    /// gespeicherte Stufe. Stumm ([`AudioGate::set_muted`]) geht vor.
    fn set_sleep_volume(&self, _n: Option<u8>) {}
}

/// Ohne Ausgang (Tests, Mac).
pub struct NoGate;

impl AudioGate for NoGate {
    fn set_muted(&self, _muted: bool) {}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerSettings {
    /// Wiedergabezeit bis „Gute Nacht“; 0 = unbegrenzt (hält nie von selbst an)
    pub auto_pause_ms: u64,
    pub resume_hours: u32,
    pub save_every_ms: u64,
}

impl PlayerSettings {
    /// Auto-Pause an (nicht „Unbegrenzt“)
    pub fn auto_pause_on(&self) -> bool {
        self.auto_pause_ms > 0
    }
}

impl Default for PlayerSettings {
    fn default() -> Self {
        Self {
            auto_pause_ms: 30 * 60_000,
            resume_hours: 96,
            save_every_ms: 10_000,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// Folge antippen (dieselbe Folge noch einmal: weiterspielen)
    Play(i64),
    /// Folge bereitlegen, ohne zu spielen (nach dem Start: zuletzt gehörte
    /// Folge in der „läuft gerade“-Pill, Play setzt dort fort)
    Prepare(i64),
    PlayPause,
    Pause,
    Resume,
    Next,
    Prev,
    /// Tippen auf die Fortschrittsleiste (0..1 der Folge)
    SeekFraction(f32),
    Stop,
    Settings(PlayerSettings),
    /// Einstellung speichern (Schreiben bleibt im Player-Thread)
    SaveSetting(String, String),
    /// Anzeige aus: keine Snapshots nur wegen der laufenden Position
    Quiet(bool),
    /// Einschlafhörbuch starten (laufende Folge wird angehalten, Hörstand
    /// gespeichert). Einziger Start, den die Rot-Sperre durchlässt.
    PlaySleep(SleepPlan),
    /// Einschlafhörbuch beenden: mit Ausblenden (Eltern-App „Hörbuch jetzt
    /// stoppen“, Aufstehzeit) oder sofort (Start zurückgenommen, „Heute aus“,
    /// Aufstehlicht aus). Läuft keins, passiert nichts.
    StopSleep {
        fade: bool,
    },
    /// Nach einem Neustart: Diese Folge lief als Einschlafhörbuch und ist
    /// nicht ordentlich beendet. Ausgang still, Quelle anhalten, Hörstand an
    /// den Kapitelanfang; der Stopp gilt als erreicht.
    RecoverSleep(i64),
    Shutdown,
}

/// Ausblenden des Einschlafhörbuchs (Konzept: 60 s in 6 Stufen)
pub const SLEEP_FADE_MS: u64 = 60_000;
pub const SLEEP_FADE_STEPS: u8 = 6;
/// Ausgeblendet bis zur Kapitel- bzw. Folgengrenze: so lange danach still
/// auf die Grenze warten, dann trotzdem anhalten
const SLEEP_BOUNDARY_GRACE_MS: u64 = 10_000;

/// Wann das Einschlafhörbuch aufhört.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SleepStop {
    /// Ausblenden beginnt so viele ms (Wandzeit) nach dem Start
    After(u64),
    /// am Ende der Folge („Hörbuchende“: das gewählte Hörbuch ganz, immer
    /// von vorn; die letzte Minute leiser wie sonst vor dem Folgenende)
    BookEnd,
}

/// Auftrag „Einschlafhörbuch“.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SleepPlan {
    pub episode: i64,
    pub stop: SleepStop,
    /// Dauer des Ausblendens ([`SLEEP_FADE_MS`]; Test-Abläufe kürzer)
    pub fade_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SleepPhase {
    /// spielt (oder lädt) in Stufe 1
    Playing,
    /// wird leiser
    Fading,
    /// angehalten, Ausgang still, bis die Quelle wirklich steht
    Stopping,
    /// für diese Nacht vorbei (Ausgang wieder auf der gespeicherten Stufe)
    Done,
}

/// Zustand des Einschlafhörbuchs im [`Snapshot`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SleepInfo {
    pub episode_id: i64,
    pub phase: SleepPhase,
    /// Ausblenden beginnt (Unix-Sekunden; bei „Hörbuchende“ geschätzt)
    pub stop_at: i64,
    /// Lautstärke in Sechsteln von Stufe 1 (6 = voll, 0 = still)
    pub step: u8,
    /// bis zum Ende der Folge gehört
    pub finished: bool,
}

impl SleepInfo {
    /// läuft noch (nicht [`SleepPhase::Done`])
    pub fn active(&self) -> bool {
        self.phase != SleepPhase::Done
    }
}

/// Befehl mit fortlaufender Nummer (siehe [`Snapshot::seq`]).
type Numbered = (u64, Command);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Idle,
    Loading,
    Playing,
    Paused,
    Ended,
    /// Auto-Pause hat angehalten
    GoodNight,
    /// Quelle nicht nutzbar (siehe `Snapshot::problem`)
    Unavailable,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    pub episode_id: Option<i64>,
    pub phase: Phase,
    pub track_index: usize,
    /// Beginn jedes Kapitels in ms ab Folgenanfang
    pub chapter_starts: Arc<[u64]>,
    pub duration_ms: u64,
    /// Position in der Folge (ms ab Anfang)
    pub position_ms: u64,
    pub auto_pause_left_ms: u64,
    pub problem: Option<SourceProblem>,
    /// Einschlafhörbuch dieser Nacht (bleibt nach dem Stopp als `Done`, bis
    /// eine andere Folge startet)
    pub sleep: Option<SleepInfo>,
    /// Nummer des zuletzt verarbeiteten Befehls ([`PlayerHandle::send`]).
    /// Die Oberfläche verwirft Snapshots, die älter sind als ihr letzter
    /// `Play`-Befehl (sie zeigten noch die vorige Folge).
    pub seq: u64,
}

impl Snapshot {
    pub fn is_playing(&self) -> bool {
        matches!(self.phase, Phase::Playing | Phase::Loading)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Snapshot(Snapshot),
    /// Hörstand wurde gespeichert
    Progress(Progress),
}

struct Current {
    episode_id: i64,
    context: String,
    tracks: Vec<TrackRef>,
    starts: Arc<[u64]>,
    duration: u64,
    track: usize,
    pos: u64,
    /// Quelle hat diese Folge geladen (nach `Prepare` noch nicht)
    loaded: bool,
    finished_marked: bool,
    /// war beim Laden als gehört markiert
    was_finished: bool,
    /// Stelle (ms ab Anfang), die in der Bibliothek steht
    saved_abs: u64,
}

impl Current {
    fn abs(&self) -> u64 {
        self.starts.get(self.track).copied().unwrap_or(0) + self.pos
    }

    fn locate(&self, abs: u64) -> (usize, u64) {
        let abs = abs.min(self.duration);
        let i = self
            .starts
            .iter()
            .rposition(|s| *s <= abs)
            .unwrap_or(0)
            .min(self.tracks.len().saturating_sub(1));
        (i, abs - self.starts[i])
    }

    fn request(&self) -> PlayRequest {
        PlayRequest {
            context_uri: self.context.clone(),
            tracks: self.tracks.clone(),
            track_index: self.track,
            position_ms: self.pos,
        }
    }
}

/// Wie lange nach einem Befehl widersprechende Meldungen der Quelle
/// ignoriert werden (Soloist meldet einen Wechsel erst nach einem Moment).
const HOLD_MS: u64 = 2000;
/// Kapitel zurück: innerhalb dieser Zeit ins vorige Kapitel
const PREV_THRESHOLD_MS: u64 = 5000;
/// Eine gehörte Folge verliert ihren Haken erst nach so viel Fortschritt
pub const UNHEARD_AFTER_MS: u64 = 10_000;
/// Nach „Gute Nacht“: so lange wird erneut pausiert, wenn die Quelle spielt
pub const GOOD_NIGHT_REPAUSE_MS: u64 = 10_000;
/// Nach „Gute Nacht“: höchstens so oft erneut pausieren
pub const GOOD_NIGHT_REPAUSE_MAX: u32 = 5;

/// Laufendes Einschlafhörbuch (Player-intern).
struct SleepRun {
    plan: SleepPlan,
    phase: SleepPhase,
    /// Ausblenden beginnt (mono ms); bei „Hörbuchende“ entscheidet die Stelle
    deadline: Option<u64>,
    stop_at: i64,
    /// Ausblenden seit (mono ms) und bis zu welcher Grenze (Kapitel, `None`:
    /// Pause, sobald ausgeblendet)
    fade_from: u64,
    fade_until_track: Option<usize>,
    step: u8,
    finished: bool,
    /// Stopping: zuletzt gesehener Zustand der Quelle (Zustand, unbestätigt)
    /// seit (mono ms); jeder Wechsel beginnt die Wartezeit neu
    seen: Option<(SourceState, bool)>,
    seen_since: u64,
    repauses: u32,
}

impl SleepRun {
    fn info(&self, episode_id: i64) -> SleepInfo {
        SleepInfo {
            episode_id,
            phase: self.phase,
            stop_at: self.stop_at,
            step: self.step,
            finished: self.finished,
        }
    }

    fn active(&self) -> bool {
        self.phase != SleepPhase::Done
    }
}

/// Lautstärke nach `elapsed` ms Ausblenden (in Sechsteln von Stufe 1).
pub fn sleep_fade_step(elapsed: u64, fade_ms: u64) -> u8 {
    let steps = SLEEP_FADE_STEPS as u64;
    let per = (fade_ms / steps).max(1);
    steps.saturating_sub(elapsed / per) as u8
}

pub struct Player<S: MusicSource> {
    source: S,
    lib: Library,
    clock: Arc<dyn Clock>,
    gate: Box<dyn AudioGate>,
    settings: PlayerSettings,
    cur: Option<Current>,
    phase: Phase,
    problem: Option<SourceProblem>,
    muted: bool,
    /// Quelle verlangt, stumm zu bleiben (siehe `SourceStatus::hold_mute`)
    hold_mute: bool,
    ap_left_ms: u64,
    /// „Gute Nacht“ seit (mono ms) und wie oft danach erneut pausiert wurde
    good_night_at: u64,
    good_night_repauses: u32,
    last_tick: u64,
    last_save: u64,
    hold_state_until: u64,
    hold_pos_until: u64,
    quiet: bool,
    events: Vec<Event>,
    last_published: Option<Snapshot>,
    seq: u64,
    /// Einschlafhörbuch dieser Nacht
    sleep: Option<SleepRun>,
    /// zuletzt an den Ausgang gegebene Lautstärke des Einschlafhörbuchs
    sleep_volume: Option<u8>,
}

impl<S: MusicSource> Player<S> {
    pub fn new(
        source: S,
        lib: Library,
        clock: Arc<dyn Clock>,
        gate: Box<dyn AudioGate>,
        settings: PlayerSettings,
    ) -> Self {
        let now = clock.mono_ms();
        Self {
            source,
            lib,
            clock,
            gate,
            settings,
            cur: None,
            phase: Phase::Idle,
            problem: None,
            muted: false,
            hold_mute: false,
            ap_left_ms: settings.auto_pause_ms,
            good_night_at: 0,
            good_night_repauses: 0,
            last_tick: now,
            last_save: now,
            hold_state_until: 0,
            hold_pos_until: 0,
            quiet: false,
            events: Vec::new(),
            last_published: None,
            seq: 0,
            sleep: None,
            sleep_volume: None,
        }
    }

    /// Nummer des Befehls, der als Nächstes verarbeitet wird.
    pub fn set_seq(&mut self, seq: u64) {
        self.seq = seq;
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn source(&self) -> &S {
        &self.source
    }

    pub fn library(&self) -> &Library {
        &self.lib
    }

    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    pub fn snapshot(&self) -> Snapshot {
        let (episode_id, track_index, starts, duration, position) = match &self.cur {
            Some(c) => (
                Some(c.episode_id),
                c.track,
                c.starts.clone(),
                c.duration,
                c.abs(),
            ),
            None => (None, 0, Arc::from(Vec::new()), 0, 0),
        };
        Snapshot {
            episode_id,
            phase: self.phase,
            track_index,
            chapter_starts: starts,
            duration_ms: duration,
            position_ms: position,
            auto_pause_left_ms: self.ap_left_ms,
            problem: self.problem.clone(),
            sleep: match (&self.sleep, &self.cur) {
                (Some(r), Some(c)) => Some(r.info(c.episode_id)),
                (Some(r), None) => Some(r.info(r.plan.episode)),
                _ => None,
            },
            seq: self.seq,
        }
    }

    pub fn handle(&mut self, cmd: Command) {
        log::debug!("Player: {cmd:?}");
        match cmd {
            Command::Play(id) => self.play(id),
            Command::Prepare(id) => self.prepare(id),
            Command::PlayPause => {
                if matches!(self.phase, Phase::Playing | Phase::Loading) {
                    self.pause();
                } else {
                    self.resume();
                }
            }
            Command::Pause => self.pause(),
            Command::Resume => self.resume(),
            Command::Next => self.next(),
            Command::Prev => self.prev(),
            Command::SeekFraction(f) => {
                if let Some(c) = &self.cur {
                    let abs = (f.clamp(0.0, 1.0) as f64 * c.duration as f64) as u64;
                    let (t, p) = c.locate(abs);
                    self.seek(t, p);
                }
            }
            Command::Stop => self.stop(),
            Command::Settings(s) => {
                // Neue Dauer gilt ab jetzt voll (auch von „Unbegrenzt“ auf
                // eine Zahl); auf „Unbegrenzt“ zählt nichts mehr. „Gute Nacht“
                // bleibt, bis jemand Play drückt.
                let restart = s.auto_pause_ms != self.settings.auto_pause_ms;
                self.settings = s;
                if restart && self.phase != Phase::GoodNight {
                    self.ap_left_ms = s.auto_pause_ms;
                }
            }
            Command::SaveSetting(k, v) => {
                if let Err(e) = self.lib.set_setting(&k, &v) {
                    log::warn!("Einstellung {k} nicht gespeichert: {e}");
                }
            }
            Command::Quiet(q) => self.quiet = q,
            Command::PlaySleep(plan) => self.play_sleep(plan),
            Command::StopSleep { fade } => self.stop_sleep(fade),
            Command::RecoverSleep(id) => self.recover_sleep(id),
            Command::Shutdown => self.shutdown(),
        }
        self.publish(true);
    }

    fn load_current(&mut self, episode_id: i64) -> Option<Current> {
        let start = self
            .lib
            .start_point(episode_id, self.clock.unix_s(), self.settings.resume_hours)
            .unwrap_or_default();
        self.load_current_at(episode_id, start)
    }

    /// Einschlafhörbuch: Anfang des gespeicherten Kapitels; gehört bzw. ohne
    /// Hörstand von vorn. Die Weiterhören-Dauer gilt nicht (abends geht es
    /// dort weiter, wo der letzte Abend aufgehört hat).
    fn sleep_start_point(&self, episode_id: i64) -> StartPoint {
        match self.lib.progress(episode_id).ok().flatten() {
            Some(p) if !p.finished => StartPoint {
                track_index: p.track_index.max(0),
                position_ms: 0,
            },
            _ => StartPoint::default(),
        }
    }

    fn load_current_at(&mut self, episode_id: i64, start: StartPoint) -> Option<Current> {
        let ep = match self.lib.episode(episode_id) {
            Ok(e) => e,
            Err(e) => {
                log::warn!("Folge {episode_id} nicht ladbar: {e}");
                return None;
            }
        };
        let mut tracks: Vec<TrackRef> = self
            .lib
            .tracks(episode_id)
            .unwrap_or_default()
            .into_iter()
            .map(|t| TrackRef {
                uri: t.uri,
                duration_ms: t.duration_ms.max(0) as u64,
            })
            .collect();
        if tracks.is_empty() {
            // Kapitel unbekannt: eine Folge aus einem Stück
            tracks.push(TrackRef {
                uri: ep.source_uri.clone(),
                duration_ms: ep.duration_ms.max(0) as u64,
            });
        }
        let mut starts = Vec::with_capacity(tracks.len());
        let mut sum = 0;
        for t in &tracks {
            starts.push(sum);
            sum += t.duration_ms;
        }
        let was_finished = self
            .lib
            .progress(episode_id)
            .ok()
            .flatten()
            .is_some_and(|p| p.finished);
        let track = (start.track_index.max(0) as usize).min(tracks.len() - 1);
        let pos = (start.position_ms.max(0) as u64).min(tracks[track].duration_ms);
        let mut c = Current {
            episode_id,
            context: ep.source_uri,
            tracks,
            starts: starts.into(),
            duration: sum,
            track,
            pos,
            loaded: false,
            finished_marked: false,
            was_finished,
            saved_abs: 0,
        };
        c.saved_abs = c.abs();
        Some(c)
    }

    fn play(&mut self, id: i64) {
        if let Some(c) = &self.cur
            && c.episode_id == id
        {
            match self.phase {
                Phase::Playing | Phase::Loading => return,
                _ => return self.resume(),
            }
        }
        let was_playing = matches!(self.phase, Phase::Playing | Phase::Loading);
        // Alter Ton sofort aus
        self.set_muted(true);
        // erst danach: Einschlafhörbuch vorbei, Ausgang wieder auf der Stufe
        self.sleep_abandon("andere Folge");
        self.save_now();
        let Some(mut c) = self.load_current(id) else {
            self.set_muted(false);
            return;
        };
        log::info!(
            "Player: Folge {id} ab Kapitel {} bei {} s ({})",
            c.track + 1,
            c.pos / 1000,
            if c.track == 0 && c.pos == 0 {
                "von vorn"
            } else {
                "Weiterhören"
            }
        );
        if !was_playing {
            self.ap_left_ms = self.settings.auto_pause_ms;
        }
        c.loaded = true;
        self.source.load(c.request());
        self.cur = Some(c);
        self.phase = Phase::Loading;
        self.problem = None;
        self.hold_state_until = 0;
        self.hold_pos_until = 0;
        self.last_save = self.clock.mono_ms();
    }

    fn prepare(&mut self, id: i64) {
        if self.cur.is_some() {
            return;
        }
        if let Some(c) = self.load_current(id) {
            // Läuft in der Quelle noch etwas (Neustart während der
            // Wiedergabe), hält sie es an; ist es diese Folge, übernimmt
            // `tick` ihren Stand.
            self.source.adopt(c.request());
            self.cur = Some(c);
            self.phase = Phase::Paused;
        }
    }

    fn pause(&mut self) {
        if !matches!(self.phase, Phase::Playing | Phase::Loading) {
            return;
        }
        self.source.pause();
        // vor dem Phasenwechsel: während `Loading` wird nichts gespeichert
        self.save_now();
        self.phase = Phase::Paused;
        self.hold_state_until = self.clock.mono_ms() + HOLD_MS;
    }

    fn resume(&mut self) {
        if self.cur.is_none() || matches!(self.phase, Phase::Playing | Phase::Loading) {
            return;
        }
        // Ausdrücklich wieder abspielen nach dem Einschlafhörbuch: erst
        // stumm, dann Ausgang frei (ein pausiertes, noch laufendes Hörbuch
        // spielt in Stufe 1 weiter)
        if self.sleep_volume.is_some()
            && !self
                .sleep
                .as_ref()
                .is_some_and(|r| r.phase == SleepPhase::Playing)
        {
            self.set_muted(true);
            self.sleep_abandon("weiter abgespielt");
        }
        let Some(c) = self.cur.as_mut() else { return };
        match self.phase {
            Phase::Playing | Phase::Loading => return,
            Phase::Ended => {
                // Noch einmal von vorn
                c.track = 0;
                c.pos = 0;
                c.finished_marked = false;
                c.loaded = true;
                self.set_muted(true);
                let req = self.cur.as_ref().map(Current::request);
                if let Some(req) = req {
                    self.source.load(req);
                }
                self.phase = Phase::Loading;
            }
            _ => {
                if c.loaded && matches!(self.phase, Phase::Paused | Phase::GoodNight) {
                    self.source.resume();
                    self.phase = Phase::Playing;
                } else {
                    // Noch nicht geladen (nach Start/Prepare) oder Quelle hat
                    // die Folge verloren: an der Stelle neu laden
                    c.loaded = true;
                    let req = c.request();
                    self.set_muted(true);
                    self.source.load(req);
                    self.phase = Phase::Loading;
                }
            }
        }
        self.ap_left_ms = self.settings.auto_pause_ms;
        self.problem = None;
        self.hold_state_until = self.clock.mono_ms() + HOLD_MS;
    }

    fn seek(&mut self, track: usize, pos: u64) {
        let Some(c) = self.cur.as_mut() else { return };
        let from = c.track;
        c.track = track.min(c.tracks.len() - 1);
        c.pos = pos.min(c.tracks[c.track].duration_ms);
        let far = c.track.abs_diff(from) > 1;
        let loaded = c.loaded;
        if loaded {
            self.source.seek(c.track, c.pos);
        }
        if self.phase == Phase::Ended {
            c.finished_marked = false;
            self.phase = Phase::Paused;
        }
        // Sprung über mehrere Kapitel: das Vorspulen nicht hören
        if loaded && far && matches!(self.phase, Phase::Playing | Phase::Loading) {
            self.set_muted(true);
        }
        self.hold_pos_until = self.clock.mono_ms() + HOLD_MS;
    }

    fn next(&mut self) {
        let Some(c) = &self.cur else { return };
        if c.track + 1 < c.tracks.len() {
            let t = c.track + 1;
            return self.seek(t, 0);
        }
        // Letztes Kapitel: Folge gehört, anhalten wie am Ende der Folge.
        // Keine nächste Folge von selbst – die wählt ein Kind am Gerät.
        self.mark_finished();
        self.source.pause();
        // Stand wie am natürlichen Ende (Leiste voll); die Quelle meldet die
        // Pause erst nach einem Moment – so lange bleibt es „zu Ende“
        if let Some(c) = self.cur.as_mut() {
            c.track = c.tracks.len() - 1;
            c.pos = c.tracks[c.track].duration_ms;
        }
        self.hold_state_until = self.clock.mono_ms() + HOLD_MS;
        self.phase = Phase::Ended;
        self.set_muted(false);
    }

    fn prev(&mut self) {
        let Some(c) = &self.cur else { return };
        let (t, p) = (c.track, c.pos);
        if p > PREV_THRESHOLD_MS || t == 0 {
            self.seek(t, 0);
        } else {
            self.seek(t - 1, 0);
        }
    }

    fn stop(&mut self) {
        // Einschlafhörbuch: erst still, dann stoppen; still bleibt es bis
        // zum nächsten Abspielen
        if self.sleep.is_some() {
            self.set_sleep_volume(Some(0));
        }
        self.save_now();
        self.source.stop();
        if let Some(r) = self.sleep.take()
            && r.active()
        {
            log::info!("Einschlafhörbuch beendet (Wiedergabe gestoppt)");
        }
        self.cur = None;
        self.phase = Phase::Idle;
        self.hold_mute = false;
        self.set_muted(false);
    }

    fn shutdown(&mut self) {
        self.save_now();
        // auch pausiert: die Quelle könnte von außen fortgesetzt worden sein
        self.source.shutdown();
    }

    fn set_muted(&mut self, muted: bool) {
        // Quelle hält gerade unerwünschten Ton an: stumm bleiben
        if !muted && self.hold_mute {
            return;
        }
        if self.muted != muted {
            self.muted = muted;
            self.gate.set_muted(muted);
        }
    }

    fn save_now(&mut self) {
        // Während des Ladens steht die Stelle noch nicht fest
        if self.phase == Phase::Loading {
            return;
        }
        let Some(c) = self.cur.as_mut() else { return };
        if c.finished_marked || !c.loaded || self.lib.is_read_only() {
            return;
        }
        let abs = c.abs();
        // Unverändert (z. B. nur kurz angetippt): nichts schreiben. Gehört
        // bleibt gehört, bis wirklich weitergehört wurde.
        let needed = if c.was_finished { UNHEARD_AFTER_MS } else { 1 };
        if abs.abs_diff(c.saved_abs) < needed {
            return;
        }
        let now = self.clock.unix_s();
        let (id, t, p) = (c.episode_id, c.track as i64, c.pos as i64);
        match self.lib.save_progress(id, t, p, now) {
            Ok(at) => {
                c.saved_abs = abs;
                c.was_finished = false;
                self.last_save = self.clock.mono_ms();
                log::debug!("Hörstand Folge {id}: Kapitel {} bei {} s", t + 1, p / 1000);
                self.events.push(Event::Progress(Progress {
                    episode_id: id,
                    track_index: t,
                    position_ms: p,
                    finished: false,
                    updated_at: at,
                }));
            }
            Err(e) => log::warn!("Hörstand nicht gespeichert: {e}"),
        }
    }

    fn mark_finished(&mut self) {
        let Some(c) = self.cur.as_mut() else { return };
        if c.finished_marked {
            return;
        }
        c.finished_marked = true;
        let now = self.clock.unix_s();
        let id = c.episode_id;
        log::info!("Player: Folge {id} zu Ende gehört");
        match self.lib.mark_finished(id, now) {
            Ok(at) => self.events.push(Event::Progress(Progress {
                episode_id: id,
                track_index: 0,
                position_ms: 0,
                finished: true,
                updated_at: at,
            })),
            Err(e) => log::warn!("„gehört“ nicht gespeichert: {e}"),
        }
    }

    // ---------- Einschlafhörbuch ----------

    fn sleep_active(&self) -> bool {
        self.sleep.as_ref().is_some_and(SleepRun::active)
    }

    fn set_sleep_volume(&mut self, n: Option<u8>) {
        if self.sleep_volume == n {
            return;
        }
        self.sleep_volume = n;
        self.gate.set_sleep_volume(n);
        match n {
            Some(n) => {
                log::info!("Einschlafhörbuch: Lautstärke {n}/{SLEEP_FADE_STEPS} von Stufe 1")
            }
            None => log::info!("Einschlafhörbuch: Lautstärke zurück auf die gespeicherte Stufe"),
        }
    }

    fn play_sleep(&mut self, plan: SleepPlan) {
        let id = plan.episode;
        // Alter Ton sofort aus; Stufe 1 steht, bevor der Ausgang wieder aufgeht
        self.set_muted(true);
        self.save_now();
        self.sleep = None;
        let volume_before = self.sleep_volume;
        self.set_sleep_volume(Some(SLEEP_FADE_STEPS));
        // „Hörbuchende“ spielt das Hörbuch ganz: immer von vorn
        let start = match plan.stop {
            SleepStop::After(_) => self.sleep_start_point(id),
            SleepStop::BookEnd => StartPoint::default(),
        };
        let Some(mut c) = self.load_current_at(id, start) else {
            // nichts Neues, aber auch das Alte nicht weiterspielen lassen
            log::warn!(
                "Einschlafhörbuch: Folge {id} nicht ladbar, nichts gestartet, vorige Folge angehalten"
            );
            self.pause();
            self.set_sleep_volume(volume_before);
            self.set_muted(false);
            return;
        };
        let now = self.clock.mono_ms();
        let (deadline, ahead) = match plan.stop {
            SleepStop::After(ms) => (Some(now + ms), ms),
            SleepStop::BookEnd => (
                None,
                c.duration
                    .saturating_sub(c.abs())
                    .saturating_sub(plan.fade_ms),
            ),
        };
        log::info!(
            "Einschlafhörbuch: Folge {id} ab Anfang von Kapitel {} ({}), Stufe 1, Stopp {}",
            c.track + 1,
            if plan.stop == SleepStop::BookEnd {
                "Hörbuchende: von vorn"
            } else if start.is_beginning() {
                "von vorn"
            } else {
                "Kapitel des letzten Abends"
            },
            match plan.stop {
                SleepStop::After(ms) => format!("nach {} s Wandzeit", ms / 1000),
                SleepStop::BookEnd => format!(
                    "am Ende der Folge (Kapitel {}, noch {} s)",
                    c.tracks.len(),
                    c.duration.saturating_sub(c.abs()) / 1000
                ),
            }
        );
        c.loaded = true;
        self.source.load(c.request());
        self.cur = Some(c);
        self.phase = Phase::Loading;
        self.problem = None;
        self.hold_state_until = 0;
        self.hold_pos_until = 0;
        self.last_save = now;
        self.sleep = Some(SleepRun {
            plan,
            phase: SleepPhase::Playing,
            deadline,
            stop_at: self.clock.unix_s() + (ahead / 1000) as i64,
            fade_from: 0,
            fade_until_track: None,
            step: SLEEP_FADE_STEPS,
            finished: false,
            seen: None,
            seen_since: 0,
            repauses: 0,
        });
    }

    fn stop_sleep(&mut self, fade: bool) {
        let Some(phase) = self.sleep.as_ref().map(|r| r.phase) else {
            return;
        };
        let playing = matches!(self.phase, Phase::Playing | Phase::Loading);
        match (phase, fade) {
            (SleepPhase::Playing, true) if playing => {
                let now = self.clock.mono_ms();
                self.sleep_begin_fade(now, None, "von außen beendet");
            }
            (SleepPhase::Fading, true) => {}
            (SleepPhase::Playing | SleepPhase::Fading, _) => {
                self.sleep_halt(if fade { "von außen beendet" } else { "sofort" })
            }
            _ => {}
        }
    }

    fn recover_sleep(&mut self, id: i64) {
        // still, bevor die Quelle gefragt wird: Sie kann noch spielen
        self.set_sleep_volume(Some(0));
        let start = self.sleep_start_point(id);
        if let Some(c) = self.load_current_at(id, start) {
            // Läuft in der Quelle noch etwas, hält sie es an (wie nach dem Start)
            self.source.adopt(c.request());
            self.cur = Some(c);
            self.phase = Phase::Paused;
        }
        self.source.pause();
        self.hold_state_until = self.clock.mono_ms() + HOLD_MS;
        log::info!(
            "Einschlafhörbuch nach Neustart: Folge {id} bleibt angehalten, Stopp gilt als erreicht"
        );
        self.sleep = Some(SleepRun {
            plan: SleepPlan {
                episode: id,
                stop: SleepStop::After(0),
                fade_ms: SLEEP_FADE_MS,
            },
            phase: SleepPhase::Stopping,
            deadline: None,
            stop_at: self.clock.unix_s(),
            fade_from: 0,
            fade_until_track: None,
            step: 0,
            finished: false,
            seen: None,
            seen_since: 0,
            repauses: 0,
        });
    }

    /// Einschlafhörbuch vergessen und Ausgang zurück auf die Stufe – nur,
    /// wenn ausdrücklich etwas abgespielt wird und vorher stumm geschaltet
    /// ist (Play, Weiter).
    fn sleep_abandon(&mut self, why: &str) {
        if let Some(r) = self.sleep.take()
            && r.active()
        {
            log::info!("Einschlafhörbuch beendet ({why})");
        }
        self.set_sleep_volume(None);
    }

    fn sleep_begin_fade(&mut self, now: u64, until: Option<usize>, why: &str) {
        let Some(r) = self.sleep.as_mut() else { return };
        r.phase = SleepPhase::Fading;
        r.fade_from = now;
        r.fade_until_track = until;
        log::info!(
            "Einschlafhörbuch: wird leiser ({why}, {} s in {SLEEP_FADE_STEPS} Stufen)",
            r.plan.fade_ms / 1000
        );
    }

    /// Anhalten, Ausgang still, bis die Quelle wirklich steht.
    fn sleep_halt(&mut self, why: &str) {
        let Some(r) = self.sleep.as_mut() else { return };
        r.phase = SleepPhase::Stopping;
        r.step = 0;
        r.seen = None;
        r.repauses = 0;
        log::info!("Einschlafhörbuch: Stopp ({why}), Pause");
        self.set_sleep_volume(Some(0));
        self.pause();
    }

    /// Stopp fertig: Quelle entladen (Play lädt neu), Hörstand an den Anfang
    /// des Kapitels, in dem gestoppt wurde. Der Ausgang bleibt still, bis
    /// jemand ausdrücklich abspielt.
    fn sleep_finish(&mut self, why: &str) {
        let Some(r) = self.sleep.as_mut() else { return };
        r.phase = SleepPhase::Done;
        let (mut finished, episode) = (r.finished, r.plan.episode);
        self.set_sleep_volume(Some(0));
        self.source.stop();
        let unix = self.clock.unix_s();
        let read_only = self.lib.is_read_only();
        // nur das Hörbuch selbst (nach einem Neustart kann es fehlen)
        let Some(c) = self.cur.as_mut().filter(|c| c.episode_id == episode) else {
            log::info!("Einschlafhörbuch: Stopp fertig ({why}), Ausgang bleibt still");
            return;
        };
        c.loaded = false;
        finished |= c.finished_marked;
        if finished {
            log::info!(
                "Einschlafhörbuch: zu Ende gehört, für diese Nacht vorbei ({why}), Ausgang bleibt still"
            );
            return;
        }
        // gehörte Folge, kaum weitergehört: Haken bleibt (wie `save_now`)
        let untouched = c.was_finished && c.abs().abs_diff(c.saved_abs) < UNHEARD_AFTER_MS;
        c.pos = 0;
        let (id, t) = (c.episode_id, c.track);
        if self.phase != Phase::Unavailable {
            self.phase = Phase::Paused;
        }
        if untouched {
            log::info!(
                "Einschlafhörbuch: Stopp fertig ({why}), Folge {id} bleibt gehört, Ausgang bleibt still"
            );
            return;
        }
        c.saved_abs = c.abs();
        log::info!(
            "Einschlafhörbuch: Stopp fertig ({why}), Hörstand Folge {id} auf den Anfang von Kapitel {}, Ausgang bleibt still",
            t + 1
        );
        if read_only {
            return;
        }
        match self.lib.save_progress(id, t as i64, 0, unix) {
            Ok(at) => {
                c.was_finished = false;
                self.events.push(Event::Progress(Progress {
                    episode_id: id,
                    track_index: t as i64,
                    position_ms: 0,
                    finished: false,
                    updated_at: at,
                }));
            }
            Err(e) => log::warn!("Hörstand nicht gespeichert: {e}"),
        }
    }

    /// Angehalten: Ausgang still; warten, bis die Quelle bestätigt still ist.
    /// Still heißt `Paused` oder bestätigtes `Idle`, [`HOLD_MS`] lang ohne
    /// Wechsel. `Unavailable` (nicht verbunden) und unbestätigtes `Idle` (gerade
    /// verbunden) zählen nicht: Die Quelle kann gleich wieder spielen. `Ended`
    /// zählt erst nach einer zusätzlichen Pause und [`HOLD_MS`] ohne Wechsel.
    /// Spielt sie, wird erneut pausiert; nach
    /// [`GOOD_NIGHT_REPAUSE_MAX`] Versuchen trotzdem entladen.
    fn sleep_wait_quiet(&mut self, now: u64, st: &crate::source::SourceStatus) {
        self.set_sleep_volume(Some(0));
        let key = (st.state, st.pending);
        let (since, repauses) = match self.sleep.as_mut() {
            Some(r) => {
                if r.seen != Some(key) {
                    r.seen = Some(key);
                    r.seen_since = now;
                }
                (r.seen_since, r.repauses)
            }
            None => return,
        };
        let waited = now.saturating_sub(since);
        match st.state {
            SourceState::Playing | SourceState::Loading => {
                if now < self.hold_state_until {
                    return;
                }
                if repauses >= GOOD_NIGHT_REPAUSE_MAX {
                    log::warn!(
                        "Einschlafhörbuch: Quelle spielt nach {repauses} Pausen weiter, entlade sie"
                    );
                    self.sleep_finish("Quelle hört nicht auf, entladen");
                    return;
                }
                log::info!("Einschlafhörbuch: Quelle spielt noch, pausiere erneut");
                self.source.pause();
                if let Some(r) = self.sleep.as_mut() {
                    r.repauses += 1;
                }
                self.hold_state_until = now + HOLD_MS;
            }
            SourceState::Paused => {
                if waited >= HOLD_MS {
                    self.sleep_finish("Quelle angehalten");
                }
            }
            SourceState::Idle if !st.pending => {
                if waited >= HOLD_MS {
                    self.sleep_finish("Quelle steht");
                }
            }
            SourceState::Ended => {
                // Quelle hält am Ende selbst an; zur Sicherheit noch einmal
                // Pause, dann entladen (pausiert, falls sie doch spielt)
                if waited == 0 {
                    self.source.pause();
                }
                if waited >= HOLD_MS {
                    self.sleep_finish("Ende der Folge");
                }
            }
            // nicht verbunden bzw. unbestätigt: weiter warten, still
            _ => {}
        }
    }

    /// Stopp-Uhr, Folgenende, Ausblenden, Warten auf Ruhe (aus `tick`).
    fn sleep_tick(&mut self, now: u64, st: &crate::source::SourceStatus) {
        let Some((phase, fade_ms)) = self.sleep.as_ref().map(|r| (r.phase, r.plan.fade_ms)) else {
            return;
        };
        if phase == SleepPhase::Done {
            return;
        }
        // Ende der Folge: Stopp wie sonst, gilt als gehört
        if self.phase == Phase::Ended && phase != SleepPhase::Stopping {
            if let Some(r) = self.sleep.as_mut() {
                r.finished = true;
                r.phase = SleepPhase::Stopping;
                r.step = 0;
                r.seen = None;
            }
            log::info!("Einschlafhörbuch: Ende der Folge");
            self.set_sleep_volume(Some(0));
            return;
        }
        let playing = matches!(self.phase, Phase::Playing | Phase::Loading);
        match phase {
            SleepPhase::Playing => {
                let Some(deadline) = self.sleep.as_ref().map(|r| r.deadline) else {
                    return;
                };
                if deadline.is_some_and(|d| now >= d) {
                    if playing {
                        self.sleep_begin_fade(now, None, "Stopp-Zeit");
                    } else {
                        self.sleep_halt("Stopp-Zeit erreicht, war nicht am Spielen");
                    }
                    return;
                }
                if self.phase != Phase::Playing {
                    return;
                }
                let Some(c) = self.cur.as_ref() else { return };
                let rest_episode = c.duration.saturating_sub(c.abs());
                let last = c.tracks.len() - 1;
                if rest_episode <= fade_ms {
                    self.sleep_begin_fade(now, Some(last), "Ende der Folge naht");
                }
            }
            SleepPhase::Fading => {
                if !playing {
                    // z. B. von außen pausiert: nicht wieder anlaufen lassen
                    self.sleep_halt("beim Ausblenden angehalten");
                    return;
                }
                let (from, until) = match self.sleep.as_ref() {
                    Some(r) => (r.fade_from, r.fade_until_track),
                    None => return,
                };
                let elapsed = now.saturating_sub(from);
                let step = sleep_fade_step(elapsed, fade_ms);
                if let Some(r) = self.sleep.as_mut() {
                    r.step = step;
                }
                self.set_sleep_volume(Some(step));
                if elapsed < fade_ms {
                    return;
                }
                match until {
                    None => self.sleep_halt("ausgeblendet"),
                    Some(t) => {
                        // still bis zum Ende der Folge (`t` = letztes
                        // Kapitel), damit sie als gehört gilt; das Ende
                        // selbst meldet `Phase::Ended` (oben)
                        let past = self.cur.as_ref().is_some_and(|c| c.track > t);
                        if past {
                            self.sleep_halt("ausgeblendet, Folge zu Ende");
                        } else if elapsed >= fade_ms + SLEEP_BOUNDARY_GRACE_MS {
                            self.sleep_halt("ausgeblendet, Folgenende nicht erreicht");
                        }
                    }
                }
            }
            SleepPhase::Stopping => self.sleep_wait_quiet(now, st),
            SleepPhase::Done => {}
        }
    }

    /// Quelle abfragen, Zustand nachführen, Auto-Pause, Hörstand speichern.
    pub fn tick(&mut self) {
        let now = self.clock.mono_ms();
        let dt = now.saturating_sub(self.last_tick);
        self.last_tick = now;
        let prev = self.phase;
        let Some(loaded) = self.cur.as_ref().map(|c| c.loaded) else {
            // Einschlafhörbuch nach Neustart ohne ladbare Folge: trotzdem
            // auf Ruhe warten
            if self
                .sleep
                .as_ref()
                .is_some_and(|r| r.phase == SleepPhase::Stopping)
            {
                let st = self.source.status();
                self.sleep_tick(now, &st);
            }
            self.publish(false);
            return;
        };
        // Auch ohne geladene Folge fragen: Die Quelle kann sie wiederhaben
        // (Soloist nach Neuverbindung, anderes Gerät gibt zurück, laufende
        // Wiedergabe nach einem Neustart).
        let st = self.source.status();
        self.hold_mute = st.hold_mute;
        if st.hold_mute {
            self.set_muted(true);
        }
        if !loaded {
            if !matches!(st.state, SourceState::Playing | SourceState::Paused) {
                self.sleep_tick(now, &st);
                self.release_mute(&st);
                self.publish(false);
                return;
            }
            log::info!(
                "Player: Quelle meldet die Folge wieder ({:?}), übernehme",
                st.state
            );
            if let Some(c) = self.cur.as_mut() {
                c.loaded = true;
            }
            self.problem = None;
            self.hold_state_until = 0;
            self.hold_pos_until = 0;
            if st.state == SourceState::Paused && self.phase == Phase::Unavailable {
                self.phase = Phase::Paused;
            }
        }
        let holding = now < self.hold_state_until;
        match st.state {
            SourceState::Loading => {
                if !matches!(self.phase, Phase::Paused | Phase::GoodNight) {
                    self.phase = Phase::Loading;
                }
            }
            SourceState::Playing => {
                if self.phase == Phase::GoodNight {
                    // inzwischen „Unbegrenzt“: Weiterspielen nicht bekämpfen
                    let soon = now.saturating_sub(self.good_night_at) < GOOD_NIGHT_REPAUSE_MS
                        && self.good_night_repauses < GOOD_NIGHT_REPAUSE_MAX
                        && self.settings.auto_pause_on();
                    if holding {
                        // Pause ist unterwegs
                    } else if soon {
                        // Gute Nacht bleibt Gute Nacht: Pause noch einmal senden
                        log::info!("Player: Quelle spielt nach „Gute Nacht“, pausiere erneut");
                        self.source.pause();
                        self.good_night_repauses += 1;
                        self.hold_state_until = now + HOLD_MS;
                    } else {
                        // Später: bewusst fortgesetzt (z. B. Spotify-App)
                        log::info!("Player: nach „Gute Nacht“ fortgesetzt, Auto-Pause beginnt neu");
                        self.ap_left_ms = self.settings.auto_pause_ms;
                        self.phase = Phase::Playing;
                        self.problem = None;
                        self.set_muted(false);
                    }
                } else if holding && matches!(self.phase, Phase::Paused | Phase::Ended) {
                    // Pause ist unterwegs (auch nach ⏭ im letzten Kapitel)
                } else {
                    if self.phase == Phase::Paused {
                        // Von außen fortgesetzt (z. B. Spotify-App)
                        self.ap_left_ms = self.settings.auto_pause_ms;
                    }
                    self.phase = Phase::Playing;
                    self.problem = None;
                    self.set_muted(false);
                }
            }
            SourceState::Paused => {
                if !(holding && self.phase == Phase::Playing)
                    && self.phase != Phase::GoodNight
                    && self.phase != Phase::Ended
                {
                    self.phase = Phase::Paused;
                }
            }
            SourceState::Ended => {
                if self.phase != Phase::Ended && !(holding && self.phase == Phase::Loading) {
                    self.mark_finished();
                    if let Some(c) = self.cur.as_mut() {
                        c.track = c.tracks.len() - 1;
                        c.pos = c.tracks[c.track].duration_ms;
                    }
                    self.phase = Phase::Ended;
                    self.set_muted(false);
                }
            }
            SourceState::Idle => {
                if matches!(self.phase, Phase::Playing | Phase::Loading) && !holding {
                    // Quelle hat die Folge verloren; Play lädt sie neu
                    if let Some(c) = self.cur.as_mut() {
                        c.loaded = false;
                    }
                    self.phase = Phase::Paused;
                    self.set_muted(false);
                }
            }
            SourceState::Unavailable => {
                if !holding || self.phase == Phase::Loading {
                    self.phase = Phase::Unavailable;
                    self.problem = st.problem.clone();
                    if let Some(c) = self.cur.as_mut() {
                        c.loaded = false;
                    }
                    self.set_muted(false);
                }
            }
        }
        // Position übernehmen
        if matches!(st.state, SourceState::Playing | SourceState::Paused)
            && now >= self.hold_pos_until
            && self.phase != Phase::Ended
            && let Some(c) = self.cur.as_mut()
        {
            c.track = st.track_index.min(c.tracks.len() - 1);
            c.pos = st.position_ms.min(c.tracks[c.track].duration_ms);
        }
        if let Some(p) = st.problem.clone()
            && st.state != SourceState::Unavailable
        {
            self.problem = Some(p);
        }

        // Einschlafhörbuch: eigene Stopp-Uhr statt Auto-Pause
        self.sleep_tick(now, &st);
        // Auto-Pause: nur Wiedergabezeit zählt; „Unbegrenzt“ zählt nie
        if self.settings.auto_pause_on()
            && prev == Phase::Playing
            && self.phase == Phase::Playing
            && !self.sleep_active()
        {
            self.ap_left_ms = self.ap_left_ms.saturating_sub(dt);
            if self.ap_left_ms == 0 {
                log::info!(
                    "Auto-Pause nach {} s Wiedergabe: Gute Nacht",
                    self.settings.auto_pause_ms / 1000
                );
                self.source.pause();
                self.phase = Phase::GoodNight;
                self.good_night_at = now;
                self.good_night_repauses = 0;
                self.hold_state_until = now + HOLD_MS;
                self.save_now();
            }
        }
        if self.phase == Phase::Playing
            && now.saturating_sub(self.last_save) >= self.settings.save_every_ms
        {
            self.save_now();
        }
        if prev != self.phase {
            log::info!("Player: {prev:?} → {:?}", self.phase);
            if matches!(self.phase, Phase::Paused) && prev == Phase::Playing {
                self.save_now();
            }
        }
        self.release_mute(&st);
        self.publish(false);
    }

    /// Stumm nur, solange geladen oder gesprungen wird.
    fn release_mute(&mut self, st: &crate::source::SourceStatus) {
        if self.muted && self.phase != Phase::Loading && st.state != SourceState::Loading {
            self.set_muted(false);
        }
    }

    fn publish(&mut self, force: bool) {
        let snap = self.snapshot();
        if let Some(last) = &self.last_published {
            if *last == snap {
                return;
            }
            let same_core = last.episode_id == snap.episode_id
                && last.phase == snap.phase
                && last.track_index == snap.track_index
                && last.problem == snap.problem
                && last.duration_ms == snap.duration_ms
                && last.sleep == snap.sleep;
            let same_time = last.position_ms / 1000 == snap.position_ms / 1000
                && last.auto_pause_left_ms.div_ceil(60_000)
                    == snap.auto_pause_left_ms.div_ceil(60_000);
            // Nach einem Befehl jede Änderung melden; sonst nur Zustand oder
            // volle Sekunden, bei dunkler Anzeige nur den Zustand.
            if same_core && !force && (same_time || self.quiet) {
                return;
            }
        }
        self.last_published = Some(snap.clone());
        self.events.push(Event::Snapshot(snap));
    }
}

/// Befehle an den Player-Thread.
#[derive(Clone)]
pub struct PlayerHandle {
    tx: mpsc::Sender<Numbered>,
    next: Arc<AtomicU64>,
}

impl PlayerHandle {
    /// Schickt den Befehl; gibt seine Nummer zurück (siehe [`Snapshot::seq`]).
    pub fn send(&self, cmd: Command) -> u64 {
        let seq = self.next.fetch_add(1, Ordering::SeqCst) + 1;
        if self.tx.send((seq, cmd)).is_err() {
            log::warn!("Player-Thread läuft nicht mehr");
        }
        seq
    }
}

/// Startet den Player in einem eigenen Thread. `on_event` läuft in diesem
/// Thread und muss selbst an den UI-Thread übergeben.
pub fn spawn<S: MusicSource + 'static>(
    mut player: Player<S>,
    tick: Duration,
    on_event: impl Fn(Event) + Send + 'static,
) -> (PlayerHandle, thread::JoinHandle<()>) {
    let (tx, rx) = mpsc::channel::<Numbered>();
    let join = thread::Builder::new()
        .name("player".into())
        .spawn(move || {
            log::info!("Player-Thread läuft (Quelle: {})", player.source().kind());
            loop {
                let mut shutdown = false;
                match rx.recv_timeout(tick) {
                    Ok((_, Command::Shutdown)) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                        shutdown = true
                    }
                    Ok((seq, cmd)) => {
                        player.set_seq(seq);
                        player.handle(cmd);
                        // weitere, schon wartende Befehle gleich mit
                        while let Ok((seq, cmd)) = rx.try_recv() {
                            if cmd == Command::Shutdown {
                                shutdown = true;
                                break;
                            }
                            player.set_seq(seq);
                            player.handle(cmd);
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                }
                if shutdown {
                    player.handle(Command::Shutdown);
                    for e in player.take_events() {
                        on_event(e);
                    }
                    log::info!("Player-Thread beendet (Hörstand gespeichert)");
                    return;
                }
                player.tick();
                for e in player.take_events() {
                    on_event(e);
                }
            }
        })
        .expect("Player-Thread starten");
    (
        PlayerHandle {
            tx,
            next: Arc::new(AtomicU64::new(0)),
        },
        join,
    )
}

/// Startpunkt einer Folge ohne Player (UI: Fortschritt der Weiterhören-Kachel).
pub fn start_point(progress: Option<&Progress>, now: i64, resume_hours: u32) -> StartPoint {
    cassetto_library::start_point(progress, now, resume_hours)
}

#[cfg(test)]
mod tests;
