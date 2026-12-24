use std::sync::Mutex;

use cassetto_library::sample;

use super::*;
use crate::clock::ManualClock;
use crate::source::fake::FakeSource;

const NOW: i64 = 1_800_000_000;
const LOAD_MS: u64 = 400;

/// Merkt Stummschalten (`.0`) und Lautstärke des Einschlafhörbuchs (`.1`).
#[derive(Clone, Default)]
struct Gate(Arc<Mutex<Vec<bool>>>, Arc<Mutex<Vec<Option<u8>>>>);

impl AudioGate for Gate {
    fn set_muted(&self, muted: bool) {
        self.0.lock().unwrap().push(muted);
    }
    fn set_sleep_volume(&self, n: Option<u8>) {
        self.1.lock().unwrap().push(n);
    }
}

struct Rig {
    clock: Arc<ManualClock>,
    gate: Gate,
    p: Player<FakeSource>,
    /// Folgen-IDs der ersten Figur (drei ??? Kids, 92 Folgen)
    eps: Vec<i64>,
}

fn rig(settings: PlayerSettings) -> Rig {
    let clock = Arc::new(ManualClock::new(NOW));
    let mut lib = Library::open_in_memory().unwrap();
    sample::seed(&mut lib, NOW).unwrap();
    let c = lib.characters(false).unwrap()[0].id;
    let eps = lib
        .episodes(c, false)
        .unwrap()
        .iter()
        .map(|e| e.id)
        .collect();
    let gate = Gate::default();
    let source = FakeSource::new(clock.clone(), LOAD_MS, 1.0);
    let p = Player::new(source, lib, clock.clone(), Box::new(gate.clone()), settings);
    Rig {
        clock,
        gate,
        p,
        eps,
    }
}

impl Rig {
    /// Zeit in Schritten von 250 ms vorstellen (wie der Player-Thread).
    fn run(&mut self, ms: u64) {
        let mut left = ms;
        while left > 0 {
            let step = left.min(250);
            self.clock.advance(step);
            self.p.tick();
            left -= step;
        }
    }

    fn snap(&self) -> Snapshot {
        self.p.snapshot()
    }

    fn progress(&self, id: i64) -> Option<Progress> {
        self.p.library().progress(id).unwrap()
    }

    fn tracks(&self, id: i64) -> Vec<u64> {
        self.p
            .library()
            .tracks(id)
            .unwrap()
            .iter()
            .map(|t| t.duration_ms as u64)
            .collect()
    }
}

#[test]
fn start_from_beginning_shows_loading_then_plays() {
    let mut r = rig(PlayerSettings::default());
    // Folge 30 hat keinen Hörstand
    let id = r.eps[29];
    r.p.handle(Command::Play(id));
    let s = r.snap();
    assert_eq!((s.episode_id, s.phase), (Some(id), Phase::Loading));
    assert_eq!(s.position_ms, 0);
    assert_eq!(s.chapter_starts.len(), r.tracks(id).len());
    // Snapshot ist sofort als Ereignis da
    assert!(
        r.p.take_events()
            .iter()
            .any(|e| matches!(e, Event::Snapshot(s) if s.phase == Phase::Loading))
    );
    assert_eq!(
        *r.gate.0.lock().unwrap(),
        [true],
        "Ausgang stumm beim Start"
    );
    r.run(LOAD_MS);
    assert_eq!(r.snap().phase, Phase::Playing);
    assert_eq!(*r.gate.0.lock().unwrap(), [true, false]);
    r.run(3000);
    assert_eq!(r.snap().position_ms, 3000);
}

#[test]
fn resume_at_saved_chapter_and_position() {
    let mut r = rig(PlayerSettings::default());
    // Folge 24: 42 % gehört (Beispiel-Bibliothek)
    let id = r.eps[23];
    let saved = r.progress(id).unwrap();
    r.p.handle(Command::Play(id));
    r.run(LOAD_MS);
    let s = r.snap();
    assert_eq!(s.phase, Phase::Playing);
    assert_eq!(s.track_index as i64, saved.track_index);
    let starts = s.chapter_starts.clone();
    assert_eq!(
        s.position_ms,
        starts[s.track_index] + saved.position_ms as u64
    );
}

#[test]
fn expired_progress_starts_from_beginning() {
    let mut r = rig(PlayerSettings {
        resume_hours: 12,
        ..Default::default()
    });
    let id = r.eps[23];
    // Hörstand ist 10 min alt: noch gültig. 13 h später nicht mehr.
    r.clock.set_unix(NOW + 13 * 3600);
    r.p.handle(Command::Play(id));
    r.run(LOAD_MS);
    assert_eq!(r.snap().position_ms, 0);
}

#[test]
fn switching_episode_saves_old_and_mutes_at_once() {
    let mut r = rig(PlayerSettings::default());
    let (a, b) = (r.eps[29], r.eps[30]);
    r.p.handle(Command::Play(a));
    r.run(LOAD_MS + 5000);
    r.gate.0.lock().unwrap().clear();
    r.p.handle(Command::Play(b));
    // sofort: stumm, Loading, alter Hörstand gespeichert
    assert_eq!(*r.gate.0.lock().unwrap(), [true]);
    let s = r.snap();
    assert_eq!((s.episode_id, s.phase), (Some(b), Phase::Loading));
    let pa = r.progress(a).unwrap();
    assert_eq!((pa.track_index, pa.position_ms), (0, 5000));
    assert!(!pa.finished);
    r.run(LOAD_MS);
    assert_eq!(r.snap().phase, Phase::Playing);
}

#[test]
fn chapter_next_prev_and_threshold() {
    let mut r = rig(PlayerSettings::default());
    let id = r.eps[29];
    let d = r.tracks(id);
    r.p.handle(Command::Play(id));
    r.run(LOAD_MS + 1000);
    r.p.handle(Command::Next);
    assert_eq!(r.snap().track_index, 1);
    assert_eq!(r.snap().position_ms, d[0]);
    r.run(3000);
    // innerhalb der ersten 5 s: ins vorige Kapitel
    r.p.handle(Command::Prev);
    assert_eq!(r.snap().track_index, 0);
    assert_eq!(r.snap().position_ms, 0);
    r.p.handle(Command::Next);
    r.run(6000);
    // nach 5 s: Kapitelanfang
    r.p.handle(Command::Prev);
    let s = r.snap();
    assert_eq!((s.track_index, s.position_ms), (1, d[0]));
    // Quelle folgt
    r.run(2500);
    let s = r.snap();
    assert_eq!(s.track_index, 1);
    assert!(s.position_ms >= d[0] + 2000);
    // Kapitel zurück im ersten Kapitel: an den Anfang
    r.p.handle(Command::Prev);
    r.p.handle(Command::Prev);
    assert_eq!(r.snap().position_ms, 0);
}

#[test]
fn seek_by_tapping_the_bar() {
    let mut r = rig(PlayerSettings::default());
    let id = r.eps[29];
    r.p.handle(Command::Play(id));
    r.run(LOAD_MS);
    r.p.handle(Command::SeekFraction(0.5));
    let s = r.snap();
    let half = s.duration_ms / 2;
    assert!(
        s.position_ms.abs_diff(half) <= 1,
        "{} vs {half}",
        s.position_ms
    );
    assert_eq!(
        s.track_index,
        s.chapter_starts.iter().rposition(|x| *x <= half).unwrap()
    );
    r.run(2500);
    assert!(r.snap().position_ms >= half + 2000);
}

#[test]
fn end_of_episode_stops_and_marks_heard() {
    let mut r = rig(PlayerSettings::default());
    let id = r.eps[29];
    r.p.handle(Command::Play(id));
    r.run(LOAD_MS);
    r.p.handle(Command::SeekFraction(1.0));
    r.p.take_events();
    r.run(HOLD_MS + 500);
    let s = r.snap();
    assert_eq!(s.phase, Phase::Ended);
    assert_eq!(s.position_ms, s.duration_ms);
    let p = r.progress(id).unwrap();
    assert!(p.finished);
    assert!(
        r.p.take_events()
            .iter()
            .any(|e| matches!(e, Event::Progress(p) if p.finished && p.episode_id == id))
    );
    // Play danach: von vorn
    r.p.handle(Command::PlayPause);
    assert_eq!(r.snap().phase, Phase::Loading);
    r.run(LOAD_MS + 1000);
    let s = r.snap();
    assert_eq!(s.phase, Phase::Playing);
    assert!(s.position_ms <= 1000);
}

#[test]
fn next_on_last_chapter_ends_without_starting_the_next_episode() {
    let mut r = rig(PlayerSettings::default());
    let a = r.eps[29];
    let n = r.tracks(a).len();
    r.p.handle(Command::Play(a));
    r.run(LOAD_MS);
    for _ in 0..n - 1 {
        r.p.handle(Command::Next);
    }
    assert_eq!(r.snap().track_index, n - 1);
    r.p.handle(Command::Next);
    assert!(r.progress(a).unwrap().finished);
    // dieselbe Folge, angehalten wie am natürlichen Ende
    assert_eq!(r.snap().episode_id, Some(a));
    assert_eq!(r.snap().phase, Phase::Ended);
    r.run(10_000);
    assert_eq!(r.snap().episode_id, Some(a));
    assert_eq!(r.snap().phase, Phase::Ended);
    // Play danach: dieselbe Folge noch einmal von vorn
    r.p.handle(Command::PlayPause);
    r.run(LOAD_MS);
    let s = r.snap();
    assert_eq!(s.episode_id, Some(a));
    assert_eq!(s.track_index, 0);
}

#[test]
fn pause_resume_and_progress_saved_on_pause_and_periodically() {
    let mut r = rig(PlayerSettings::default());
    let id = r.eps[29];
    r.p.handle(Command::Play(id));
    r.run(LOAD_MS + 10_500);
    // 10 s nach dem Antippen gespeichert
    let p = r.progress(id).unwrap();
    assert!(p.position_ms >= 9_500, "{p:?}");
    r.run(2000);
    r.p.handle(Command::PlayPause);
    assert_eq!(r.snap().phase, Phase::Paused);
    let p = r.progress(id).unwrap();
    assert!(p.position_ms >= 12_000);
    let at = r.snap().position_ms;
    r.run(5000);
    assert_eq!(r.snap().phase, Phase::Paused);
    assert_eq!(r.snap().position_ms, at);
    r.p.handle(Command::PlayPause);
    assert_eq!(r.snap().phase, Phase::Playing);
    r.run(1000);
    assert_eq!(r.snap().position_ms, at + 1000);
}

#[test]
fn auto_pause_says_good_night_and_play_restarts_timer() {
    let mut r = rig(PlayerSettings {
        auto_pause_ms: 60_000,
        ..Default::default()
    });
    let id = r.eps[29];
    r.p.handle(Command::Play(id));
    r.run(LOAD_MS); // Laden zählt nicht
    assert_eq!(r.snap().auto_pause_left_ms, 60_000);
    r.run(30_000);
    assert_eq!(r.snap().auto_pause_left_ms, 30_000);
    // Folgenwechsel während der Wiedergabe setzt nicht zurück
    r.p.handle(Command::Play(r.eps[30]));
    r.run(LOAD_MS);
    assert_eq!(r.snap().auto_pause_left_ms, 30_000);
    r.run(30_000);
    let s = r.snap();
    assert_eq!(s.phase, Phase::GoodNight);
    assert_eq!(s.auto_pause_left_ms, 0);
    let at = s.position_ms;
    r.run(10_000);
    assert_eq!(r.snap().phase, Phase::GoodNight);
    assert_eq!(r.snap().position_ms, at, "angehalten");
    assert!(r.progress(r.eps[30]).unwrap().position_ms > 0);
    // Play startet neu, mit voller Zeit
    r.p.handle(Command::PlayPause);
    let s = r.snap();
    assert_eq!(s.phase, Phase::Playing);
    assert_eq!(s.auto_pause_left_ms, 60_000);
    r.run(1000);
    assert_eq!(r.snap().position_ms, at + 1000);
}

#[test]
fn pause_does_not_count_towards_auto_pause() {
    let mut r = rig(PlayerSettings {
        auto_pause_ms: 10_000,
        ..Default::default()
    });
    r.p.handle(Command::Play(r.eps[29]));
    r.run(LOAD_MS + 6000);
    r.p.handle(Command::Pause);
    r.run(60_000);
    assert_eq!(r.snap().phase, Phase::Paused);
    // Weiter nach Pause: Zeit beginnt neu
    r.p.handle(Command::Resume);
    r.run(9000);
    assert_eq!(r.snap().phase, Phase::Playing);
    r.run(1500);
    assert_eq!(r.snap().phase, Phase::GoodNight);
}

#[test]
fn unlimited_never_pauses_and_switching_back_counts_from_then() {
    let mut r = rig(PlayerSettings {
        auto_pause_ms: 0,
        ..Default::default()
    });
    // Folge 30 dauert 44 min: 40 min Wiedergabe ohne „Gute Nacht“ (Standard
    // wäre nach 30 min)
    r.p.handle(Command::Play(r.eps[29]));
    r.run(LOAD_MS);
    r.run(40 * 60_000);
    assert_eq!(r.snap().phase, Phase::Playing);
    // während der Wiedergabe auf 10 s: ab jetzt volle 10 s
    r.p.handle(Command::Settings(PlayerSettings {
        auto_pause_ms: 10_000,
        ..Default::default()
    }));
    assert_eq!(r.snap().auto_pause_left_ms, 10_000);
    r.run(9000);
    assert_eq!(r.snap().phase, Phase::Playing);
    r.run(1500);
    assert_eq!(r.snap().phase, Phase::GoodNight);
    // zurück auf „Unbegrenzt“: Gute Nacht bleibt; nach Play läuft es ohne Ende
    r.p.handle(Command::Settings(PlayerSettings {
        auto_pause_ms: 0,
        ..Default::default()
    }));
    assert_eq!(r.snap().phase, Phase::GoodNight);
    // Folge 31 (57 min): 45 min ohne Ende der Wiedergabe
    r.p.handle(Command::Play(r.eps[30]));
    r.run(LOAD_MS);
    assert_eq!(r.snap().phase, Phase::Playing);
    r.run(45 * 60_000);
    assert_eq!(r.snap().phase, Phase::Playing);
    // und wieder eine Zahl während der Wiedergabe: pausiert danach
    r.p.handle(Command::Settings(PlayerSettings {
        auto_pause_ms: 5_000,
        ..Default::default()
    }));
    r.run(5500);
    assert_eq!(r.snap().phase, Phase::GoodNight);
}

#[test]
fn prepare_then_play_loads_at_saved_place() {
    let mut r = rig(PlayerSettings::default());
    let id = r.eps[23];
    r.p.handle(Command::Prepare(id));
    let s = r.snap();
    assert_eq!((s.episode_id, s.phase), (Some(id), Phase::Paused));
    assert!(s.position_ms > 0);
    let at = s.position_ms;
    r.run(5000);
    assert_eq!(r.snap().position_ms, at, "nichts spielt");
    r.p.handle(Command::PlayPause);
    assert_eq!(r.snap().phase, Phase::Loading);
    r.run(LOAD_MS + 1000);
    assert_eq!(r.snap().phase, Phase::Playing);
    assert_eq!(r.snap().position_ms, at + 1000);
}

#[test]
fn same_episode_again_keeps_playing() {
    let mut r = rig(PlayerSettings::default());
    let id = r.eps[29];
    r.p.handle(Command::Play(id));
    r.run(LOAD_MS + 3000);
    r.p.handle(Command::Play(id));
    assert_eq!(r.snap().phase, Phase::Playing);
    assert_eq!(r.snap().position_ms, 3000);
    r.p.handle(Command::Pause);
    r.p.handle(Command::Play(id));
    assert_eq!(r.snap().phase, Phase::Playing);
}

#[test]
fn stop_and_shutdown_save() {
    let mut r = rig(PlayerSettings::default());
    let id = r.eps[29];
    r.p.handle(Command::Play(id));
    r.run(LOAD_MS + 4000);
    r.p.handle(Command::Shutdown);
    assert_eq!(r.progress(id).unwrap().position_ms, 4000);
    r.p.handle(Command::Stop);
    assert_eq!(r.snap().episode_id, None);
}

#[test]
fn snapshots_once_per_second_and_quiet_mode() {
    let mut r = rig(PlayerSettings::default());
    r.p.handle(Command::Play(r.eps[29]));
    r.run(LOAD_MS);
    r.p.take_events();
    r.run(3000);
    let n =
        r.p.take_events()
            .iter()
            .filter(|e| matches!(e, Event::Snapshot(_)))
            .count();
    assert_eq!(n, 3);
    r.p.handle(Command::Quiet(true));
    r.p.take_events();
    r.run(5000);
    let n =
        r.p.take_events()
            .iter()
            .filter(|e| matches!(e, Event::Snapshot(_)))
            .count();
    assert_eq!(n, 0, "keine Positions-Snapshots bei dunkler Anzeige");
    r.p.handle(Command::Pause);
    assert!(
        r.p.take_events()
            .iter()
            .any(|e| matches!(e, Event::Snapshot(s) if s.phase == Phase::Paused))
    );
}

#[test]
fn player_thread_runs_and_saves_on_shutdown() {
    let clock: Arc<dyn Clock> = Arc::new(crate::clock::SystemClock::default());
    let mut lib = Library::open_in_memory().unwrap();
    sample::seed(&mut lib, cassetto_library::unix_now()).unwrap();
    let c = lib.characters(false).unwrap()[0].id;
    let id = lib.episodes(c, false).unwrap()[40].id;
    let source = FakeSource::new(clock.clone(), 50, 20.0);
    let player = Player::new(
        source,
        lib,
        clock,
        Box::new(NoGate),
        PlayerSettings::default(),
    );
    let events = Arc::new(Mutex::new(Vec::new()));
    let ev = events.clone();
    let (h, join) = spawn(player, Duration::from_millis(20), move |e| {
        ev.lock().unwrap().push(e)
    });
    h.send(Command::Play(id));
    std::thread::sleep(Duration::from_millis(400));
    h.send(Command::Shutdown);
    join.join().unwrap();
    let events = events.lock().unwrap();
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::Snapshot(s) if s.phase == Phase::Playing))
    );
    let saved = events
        .iter()
        .rev()
        .find_map(|e| match e {
            Event::Progress(p) => Some(*p),
            _ => None,
        })
        .unwrap();
    assert_eq!(saved.episode_id, id);
    assert!(saved.position_ms > 1000, "{saved:?}");
}

// ---------- Quelle mit vorgegebenem Zustand ----------

#[derive(Clone)]
struct Script {
    status: Arc<Mutex<crate::source::SourceStatus>>,
    calls: Arc<Mutex<Vec<String>>>,
}

impl Script {
    fn new() -> Self {
        Self {
            status: Arc::new(Mutex::new(crate::source::SourceStatus::idle())),
            calls: Arc::default(),
        }
    }

    fn set(&self, state: SourceState, track_index: usize, position_ms: u64) {
        *self.status.lock().unwrap() = crate::source::SourceStatus {
            pending: false,
            state,
            track_index,
            position_ms,
            problem: None,
            hold_mute: false,
        };
    }

    /// gerade verbunden, Zustand noch unbestätigt (Soloist `adopt_pending`)
    fn set_pending(&self) {
        *self.status.lock().unwrap() = crate::source::SourceStatus {
            pending: true,
            ..crate::source::SourceStatus::idle()
        };
    }

    fn set_problem(&self, state: SourceState, p: SourceProblem) {
        *self.status.lock().unwrap() = crate::source::SourceStatus {
            pending: false,
            state,
            track_index: 0,
            position_ms: 0,
            problem: Some(p),
            hold_mute: false,
        };
    }

    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }

    /// Quelle hält unerwünschten Ton an (siehe `SourceStatus::hold_mute`).
    fn set_hold_mute(&self, hold: bool) {
        self.status.lock().unwrap().hold_mute = hold;
    }

    fn count(&self, name: &str) -> usize {
        self.calls().iter().filter(|c| c.as_str() == name).count()
    }

    fn call(&self, name: &str) {
        self.calls.lock().unwrap().push(name.into());
    }
}

impl MusicSource for Script {
    fn kind(&self) -> &'static str {
        "script"
    }
    fn load(&mut self, _req: PlayRequest) {
        self.call("load");
        self.set(SourceState::Loading, 0, 0);
    }
    fn pause(&mut self) {
        self.call("pause");
    }
    fn resume(&mut self) {
        self.call("resume");
    }
    fn seek(&mut self, _t: usize, _p: u64) {
        self.call("seek");
    }
    fn stop(&mut self) {
        self.call("stop");
    }
    fn status(&mut self) -> crate::source::SourceStatus {
        self.status.lock().unwrap().clone()
    }
    fn adopt(&mut self, _req: PlayRequest) {
        self.call("adopt");
    }
    fn shutdown(&mut self) {
        self.call("shutdown");
    }
}

struct ScriptRig {
    clock: Arc<ManualClock>,
    gate: Gate,
    src: Script,
    p: Player<Script>,
    eps: Vec<i64>,
}

fn script_rig(settings: PlayerSettings) -> ScriptRig {
    let clock = Arc::new(ManualClock::new(NOW));
    let mut lib = Library::open_in_memory().unwrap();
    sample::seed(&mut lib, NOW).unwrap();
    let c = lib.characters(false).unwrap()[0].id;
    let eps = lib
        .episodes(c, false)
        .unwrap()
        .iter()
        .map(|e| e.id)
        .collect();
    let gate = Gate::default();
    let src = Script::new();
    let p = Player::new(
        src.clone(),
        lib,
        clock.clone(),
        Box::new(gate.clone()),
        settings,
    );
    ScriptRig {
        clock,
        gate,
        src,
        p,
        eps,
    }
}

impl ScriptRig {
    fn run(&mut self, ms: u64) {
        let mut left = ms;
        while left > 0 {
            let step = left.min(250);
            self.clock.advance(step);
            self.p.tick();
            left -= step;
        }
    }

    fn muted(&self) -> bool {
        self.gate.0.lock().unwrap().last().copied().unwrap_or(false)
    }
}

/// W1: Quelle verliert die Folge (Verbindung weg) und hat sie danach wieder.
#[test]
fn lost_source_is_taken_over_again() {
    let mut r = script_rig(PlayerSettings::default());
    let id = r.eps[29];
    r.p.handle(Command::Play(id));
    r.src.set(SourceState::Playing, 0, 1000);
    r.run(500);
    assert_eq!(r.p.phase(), Phase::Playing);
    r.src
        .set_problem(SourceState::Unavailable, SourceProblem::Unreachable);
    r.run(500);
    assert_eq!(r.p.phase(), Phase::Unavailable);
    assert!(!r.muted());
    // Soloist wieder da, Spotify hat weitergespielt
    r.src.set(SourceState::Playing, 2, 7000);
    r.run(HOLD_MS + 250);
    let s = r.p.snapshot();
    assert_eq!(
        (s.phase, s.track_index, s.problem),
        (Phase::Playing, 2, None)
    );
    assert_eq!(s.position_ms, s.chapter_starts[2] + 7000);
    assert_eq!(r.src.count("load"), 1, "nicht neu geladen");
    // Pause geht an die Quelle (nicht neu laden)
    r.p.handle(Command::PlayPause);
    r.p.handle(Command::PlayPause);
    assert_eq!(r.src.count("resume"), 1);
    assert_eq!(r.src.count("load"), 1);
}

/// ⏭ im letzten Kapitel: Die Quelle meldet noch kurz „spielt“ – trotzdem
/// bleibt die Folge „zu Ende“, und Play startet sie von vorn.
#[test]
fn next_on_last_chapter_stays_ended_while_the_source_lags() {
    let mut r = script_rig(PlayerSettings::default());
    let id = r.eps[29];
    r.p.handle(Command::Play(id));
    let last = r.p.snapshot().chapter_starts.len() - 1;
    r.src.set(SourceState::Playing, last, 3000);
    r.run(500);
    assert_eq!(r.p.phase(), Phase::Playing);
    r.p.handle(Command::Next);
    assert_eq!(r.p.phase(), Phase::Ended);
    // Spotify meldet die Pause erst spät
    r.run(HOLD_MS / 2);
    assert_eq!(r.p.phase(), Phase::Ended, "nicht wieder „spielt“");
    r.src.set(SourceState::Paused, last, 3200);
    r.run(HOLD_MS);
    let s = r.p.snapshot();
    assert_eq!(s.phase, Phase::Ended);
    assert_eq!(s.episode_id, Some(id));
    // Leiste am Ende wie beim natürlichen Ende
    assert_eq!(s.track_index, last);
    // Play: dieselbe Folge von vorn (neu geladen ab Kapitel 1)
    let loads = r.src.count("load");
    r.p.handle(Command::PlayPause);
    assert_eq!(r.src.count("load"), loads + 1);
    assert_eq!(r.p.snapshot().track_index, 0);
}

/// W1: Fehler nach dem Start; der Ausgang ist danach nicht mehr stumm.
#[test]
fn failed_start_unmutes_and_play_loads_again() {
    let mut r = script_rig(PlayerSettings::default());
    r.p.handle(Command::Play(r.eps[29]));
    assert!(r.muted());
    r.src.set_problem(
        SourceState::Unavailable,
        SourceProblem::Failed("Kapitel nicht erreicht".into()),
    );
    r.run(250);
    assert_eq!(r.p.phase(), Phase::Unavailable);
    assert!(!r.muted());
    r.p.handle(Command::PlayPause);
    assert_eq!(r.src.count("load"), 2);
    assert!(r.muted());
}

/// W1: Beim Start liegt die zuletzt gehörte Folge bereit; die Quelle meldet
/// sie (nach dem Anhalten) als pausiert, der Player übernimmt ihren Stand.
#[test]
fn prepared_episode_takes_over_paused_source() {
    let mut r = script_rig(PlayerSettings::default());
    let id = r.eps[23];
    r.p.handle(Command::Prepare(id));
    assert_eq!(r.src.calls(), ["adopt"]);
    r.run(500);
    assert_eq!(r.p.phase(), Phase::Paused);
    r.src.set(SourceState::Paused, 3, 5000);
    r.run(250);
    let s = r.p.snapshot();
    assert_eq!((s.phase, s.track_index), (Phase::Paused, 3));
    assert_eq!(s.position_ms, s.chapter_starts[3] + 5000);
    r.p.handle(Command::PlayPause);
    assert_eq!(r.src.count("resume"), 1);
    assert_eq!(r.src.count("load"), 0);
}

#[test]
fn mute_comes_back_on_every_path() {
    let mut r = script_rig(PlayerSettings::default());
    let id = r.eps[29];
    // Laden → Quelle verliert die Folge
    r.p.handle(Command::Play(id));
    assert!(r.muted());
    r.src.set(SourceState::Idle, 0, 0);
    r.run(HOLD_MS + 250);
    assert!(!r.muted());
    assert_eq!(r.p.phase(), Phase::Paused);
    // Laden → Pause während des Ladens
    r.p.handle(Command::PlayPause);
    assert!(r.muted());
    r.p.handle(Command::Pause);
    r.run(250);
    assert!(r.muted(), "Quelle lädt noch");
    r.src.set(SourceState::Paused, 0, 0);
    r.run(250);
    assert!(!r.muted());
    // weiter Sprung während der Wiedergabe: stumm bis die Quelle spielt
    r.p.handle(Command::PlayPause);
    r.src.set(SourceState::Playing, 0, 0);
    r.run(HOLD_MS + 250);
    assert!(!r.muted());
    r.p.handle(Command::SeekFraction(0.9));
    assert!(r.muted(), "Sprung über mehrere Kapitel ist stumm");
    r.src.set(SourceState::Loading, 0, 0);
    r.run(250);
    assert!(r.muted());
    r.src.set(SourceState::Playing, 1, 0);
    r.run(250);
    assert!(!r.muted());
    r.run(HOLD_MS);
    assert_eq!(r.p.snapshot().track_index, 1);
    // ein Kapitel weiter: nicht stumm
    r.p.handle(Command::Next);
    assert!(!r.muted());
}

/// Hinweis 4: Spielt die Quelle nach „Gute Nacht“ weiter, wird erneut pausiert.
#[test]
fn good_night_pauses_again_when_source_keeps_playing() {
    let mut r = script_rig(PlayerSettings {
        auto_pause_ms: 5_000,
        ..Default::default()
    });
    r.p.handle(Command::Play(r.eps[29]));
    r.src.set(SourceState::Playing, 0, 0);
    r.run(5_500);
    assert_eq!(r.p.phase(), Phase::GoodNight);
    assert_eq!(r.src.count("pause"), 1);
    // Pause ging verloren: Quelle spielt weiter
    r.run(HOLD_MS + 250);
    assert_eq!(r.p.phase(), Phase::GoodNight);
    assert_eq!(r.src.count("pause"), 2);
    r.run(HOLD_MS + 250);
    assert_eq!(r.src.count("pause"), 3);
    r.src.set(SourceState::Paused, 0, 0);
    r.run(HOLD_MS * 2);
    assert_eq!(r.p.phase(), Phase::GoodNight);
    assert_eq!(r.src.count("pause"), 3);
    // Play setzt fort
    r.p.handle(Command::PlayPause);
    assert_eq!(r.p.phase(), Phase::Playing);
    assert_eq!(r.src.count("resume"), 1);
}

/// Nach „Gute Nacht“ wird nur kurz erneut pausiert; spielt die Quelle
/// danach weiter, wurde bewusst fortgesetzt (Spotify-App): Wiedergabe, die
/// Auto-Pause beginnt neu.
#[test]
fn playing_long_after_good_night_counts_as_deliberate_resume() {
    let mut r = script_rig(PlayerSettings {
        auto_pause_ms: 60_000,
        ..Default::default()
    });
    r.p.handle(Command::Play(r.eps[29]));
    r.src.set(SourceState::Playing, 0, 0);
    r.run(60_500);
    assert_eq!(r.p.phase(), Phase::GoodNight);
    // Quelle spielt einfach weiter
    r.run(GOOD_NIGHT_REPAUSE_MS + HOLD_MS + 500);
    let pauses = r.src.count("pause");
    assert!(
        (2..=1 + GOOD_NIGHT_REPAUSE_MAX as usize).contains(&pauses),
        "{pauses}"
    );
    assert_eq!(r.p.phase(), Phase::Playing);
    let left = r.p.snapshot().auto_pause_left_ms;
    assert!(left > 55_000, "Auto-Pause neu gestartet: {left}");
    r.run(5_000);
    assert_eq!(r.src.count("pause"), pauses, "kein Kampf gegen Fortsetzen");
    assert_eq!(r.p.phase(), Phase::Playing);
    // Gute Nacht kommt nach der vollen Auto-Pause-Zeit wieder
    r.run(50_000);
    assert_eq!(r.p.phase(), Phase::Playing);
    assert_eq!(r.src.count("pause"), pauses);
    r.run(10_000);
    assert_eq!(r.p.phase(), Phase::GoodNight);
    assert!(r.src.count("pause") > pauses);
}

/// W-neu: Ein aufgegebener Start läuft doch an; die Quelle hält ihn an und
/// meldet `hold_mute`: Der Ausgang bleibt stumm (auch wenn er schon wieder
/// an war), bis sie wirklich angehalten hat.
#[test]
fn hold_mute_keeps_output_muted_until_source_has_paused() {
    let mut r = script_rig(PlayerSettings::default());
    r.p.handle(Command::Play(r.eps[29]));
    assert!(r.muted());
    // Pause während des Ladens: Quelle meldet „pausiert“, Ausgang wieder an
    r.p.handle(Command::Pause);
    r.src.set(SourceState::Paused, 0, 0);
    r.run(250);
    assert!(!r.muted());
    // Spotify startet doch: Quelle hält an, Ausgang sofort stumm
    r.src.set_hold_mute(true);
    r.run(250);
    assert!(r.muted());
    r.run(HOLD_MS + 500);
    assert!(r.muted(), "bleibt stumm, solange die Quelle es verlangt");
    assert_eq!(r.p.phase(), Phase::Paused);
    r.src.set_hold_mute(false);
    r.run(250);
    assert!(!r.muted());
    // gescheiterter Start: ebenso, und Anzeige bleibt „nicht abspielbar“
    r.src
        .set_problem(SourceState::Unavailable, SourceProblem::Failed("x".into()));
    r.run(250);
    assert_eq!(r.p.phase(), Phase::Unavailable);
    r.src.set_hold_mute(true);
    r.run(250);
    assert!(r.muted());
    assert_eq!(r.p.phase(), Phase::Unavailable);
    r.src.set_hold_mute(false);
    r.run(250);
    assert!(!r.muted());
}

#[test]
fn shutdown_tells_the_source_even_when_paused() {
    let mut r = script_rig(PlayerSettings::default());
    r.p.handle(Command::Prepare(r.eps[23]));
    r.p.handle(Command::Shutdown);
    assert_eq!(r.src.count("shutdown"), 1);
}

/// Hinweis 1: Kurzes Antippen einer gehörten Folge lässt den Haken stehen.
#[test]
fn short_tap_keeps_heard_mark() {
    let mut r = rig(PlayerSettings::default());
    let (id, other) = (r.eps[29], r.eps[30]);
    r.p.library().mark_finished(id, NOW - 100).unwrap();
    // Antippen, noch im Laden wieder weg
    r.p.handle(Command::Play(id));
    r.run(100);
    r.p.handle(Command::Pause);
    r.p.handle(Command::Play(other));
    r.p.handle(Command::Stop);
    assert!(r.progress(id).unwrap().finished, "Pause während des Ladens");
    // kurz angespielt (unter 10 s)
    r.p.handle(Command::Play(id));
    r.run(LOAD_MS + 3000);
    r.p.handle(Command::Pause);
    assert!(r.progress(id).unwrap().finished, "nur 3 s gehört");
    // wirklich weitergehört
    r.p.handle(Command::PlayPause);
    r.run(UNHEARD_AFTER_MS);
    r.p.handle(Command::Pause);
    let p = r.progress(id).unwrap();
    assert!(!p.finished);
    assert!(p.position_ms >= 12_000, "{p:?}");
}

/// Hinweis 1: Ohne Fortschritt wird nichts geschrieben (Zeitpunkt bleibt).
#[test]
fn no_save_while_loading_or_unchanged() {
    let mut r = rig(PlayerSettings::default());
    let id = r.eps[23];
    let before = r.progress(id).unwrap();
    r.clock.set_unix(NOW + 60);
    r.p.handle(Command::Play(id));
    r.p.handle(Command::Pause);
    r.p.handle(Command::Stop);
    assert_eq!(r.progress(id).unwrap(), before);
    assert!(
        !r.p.take_events()
            .iter()
            .any(|e| matches!(e, Event::Progress(_)))
    );
}

/// Hinweis 8: Snapshots tragen die Nummer des zuletzt verarbeiteten Befehls.
#[test]
fn snapshots_carry_command_sequence() {
    let clock: Arc<dyn Clock> = Arc::new(crate::clock::SystemClock::default());
    let mut lib = Library::open_in_memory().unwrap();
    sample::seed(&mut lib, cassetto_library::unix_now()).unwrap();
    let c = lib.characters(false).unwrap()[0].id;
    let eps: Vec<i64> = lib
        .episodes(c, false)
        .unwrap()
        .iter()
        .map(|e| e.id)
        .collect();
    let source = FakeSource::new(clock.clone(), 50, 1.0);
    let player = Player::new(
        source,
        lib,
        clock,
        Box::new(NoGate),
        PlayerSettings::default(),
    );
    let events = Arc::new(Mutex::new(Vec::new()));
    let ev = events.clone();
    let (h, join) = spawn(player, Duration::from_millis(10), move |e| {
        ev.lock().unwrap().push(e)
    });
    let a = h.send(Command::Play(eps[1]));
    let b = h.send(Command::Play(eps[2]));
    assert!(b > a);
    std::thread::sleep(Duration::from_millis(200));
    h.send(Command::Shutdown);
    join.join().unwrap();
    let events = events.lock().unwrap();
    let snaps: Vec<&Snapshot> = events
        .iter()
        .filter_map(|e| match e {
            Event::Snapshot(s) => Some(s),
            _ => None,
        })
        .collect();
    assert!(
        snaps
            .iter()
            .all(|s| s.seq < b || s.episode_id == Some(eps[2]))
    );
    assert!(
        snaps
            .iter()
            .any(|s| s.seq == a && s.episode_id == Some(eps[1]))
    );
    assert!(snaps.last().is_some_and(|s| s.seq >= b));
}

// ---------- Einschlafhörbuch ----------

const MIN: u64 = 60_000;

/// Rig mit eigenen Folgen (Kapitellängen in ms) bei der ersten Figur.
fn sleep_rig(settings: PlayerSettings, chapters: &[&[u64]]) -> (Rig, Vec<i64>) {
    let clock = Arc::new(ManualClock::new(NOW));
    let mut lib = Library::open_in_memory().unwrap();
    sample::seed(&mut lib, NOW).unwrap();
    let c = lib.characters(false).unwrap()[0].id;
    let mut ids = Vec::new();
    for (n, durations) in chapters.iter().enumerate() {
        let tracks: Vec<cassetto_library::Track> = durations
            .iter()
            .enumerate()
            .map(|(i, d)| cassetto_library::Track {
                uri: format!("sample:sleep:{n}:{i}"),
                title: format!("Kapitel {}", i + 1),
                duration_ms: *d as i64,
            })
            .collect();
        let id = lib
            .add_episode_with_tracks(
                &cassetto_library::NewEpisode {
                    character_id: c,
                    source_uri: format!("sample:sleep:{n}"),
                    title: format!("Einschlafen {n}"),
                    ..Default::default()
                },
                &tracks,
                NOW,
            )
            .unwrap();
        ids.push(id);
    }
    let eps = lib
        .episodes(c, false)
        .unwrap()
        .iter()
        .map(|e| e.id)
        .collect();
    let gate = Gate::default();
    let source = FakeSource::new(clock.clone(), LOAD_MS, 1.0);
    let p = Player::new(source, lib, clock.clone(), Box::new(gate.clone()), settings);
    (
        Rig {
            clock,
            gate,
            p,
            eps,
        },
        ids,
    )
}

impl Rig {
    fn sleep(&self) -> SleepInfo {
        self.snap().sleep.expect("Einschlafhörbuch im Snapshot")
    }

    fn vols(&self) -> Vec<Option<u8>> {
        self.gate.1.lock().unwrap().clone()
    }

    /// Lautstärken ohne Wiederholungen
    fn vol_steps(&self) -> Vec<Option<u8>> {
        let mut v = self.vols();
        v.dedup();
        v
    }
}

fn plan(episode: i64, stop: SleepStop) -> SleepPlan {
    SleepPlan {
        episode,
        stop,
        fade_ms: SLEEP_FADE_MS,
    }
}

#[test]
fn sleep_fade_steps() {
    let f = SLEEP_FADE_MS;
    assert_eq!(sleep_fade_step(0, f), 6);
    assert_eq!(sleep_fade_step(9_999, f), 6);
    assert_eq!(sleep_fade_step(10_000, f), 5);
    assert_eq!(sleep_fade_step(50_000, f), 1);
    assert_eq!(sleep_fade_step(60_000, f), 0);
    assert_eq!(sleep_fade_step(600_000, f), 0);
}

#[test]
fn sleep_starts_at_chapter_start_in_level_one_and_stops_on_wall_clock() {
    // Auto-Pause 1 min: gilt für das Einschlafhörbuch nicht
    let (mut r, ids) = sleep_rig(
        PlayerSettings {
            auto_pause_ms: MIN,
            resume_hours: 96,
            save_every_ms: 10_000,
        },
        &[&[10 * MIN, 10 * MIN, 10 * MIN]],
    );
    let id = ids[0];
    r.p.library()
        .save_progress(id, 1, 4 * MIN as i64, NOW)
        .unwrap();
    // Hörstand längst abgelaufen (200 h): beim Einschlafhörbuch egal
    r.clock.set_unix(NOW + 200 * 3600);
    r.p.handle(Command::PlaySleep(plan(id, SleepStop::After(5 * MIN))));
    let s = r.snap();
    assert_eq!((s.phase, s.position_ms), (Phase::Loading, 10 * MIN));
    assert_eq!(s.sleep.unwrap().phase, SleepPhase::Playing);
    assert_eq!(s.sleep.unwrap().stop_at, NOW + 200 * 3600 + 300);
    // stumm, Stufe 1 gesetzt, erst dann wieder an
    assert_eq!(*r.gate.0.lock().unwrap(), [true]);
    assert_eq!(r.vols(), [Some(6)]);
    r.run(LOAD_MS);
    assert_eq!(r.snap().phase, Phase::Playing);
    assert_eq!(*r.gate.0.lock().unwrap(), [true, false]);
    r.run(2 * MIN);
    assert_eq!(r.snap().phase, Phase::Playing, "keine Auto-Pause");
    // 1 min Pause: die Stopp-Uhr läuft in Wandzeit weiter
    r.p.handle(Command::Pause);
    r.run(MIN);
    r.p.handle(Command::Resume);
    r.run(2 * MIN - LOAD_MS - 250);
    assert_eq!(r.sleep().phase, SleepPhase::Playing);
    r.run(500);
    assert_eq!(
        r.sleep().phase,
        SleepPhase::Fading,
        "5 min Wandzeit nach dem Start"
    );
    r.run(SLEEP_FADE_MS);
    assert_eq!(r.sleep().phase, SleepPhase::Stopping);
    assert_eq!(r.snap().phase, Phase::Paused);
    assert_eq!(r.vols().last(), Some(&Some(0)));
    r.run(HOLD_MS + 500);
    assert_eq!(r.sleep().phase, SleepPhase::Done);
    assert_eq!(
        r.vol_steps(),
        [
            Some(6),
            Some(5),
            Some(4),
            Some(3),
            Some(2),
            Some(1),
            Some(0)
        ],
        "6 Stufen leiser, dann still – bleibt still bis zum nächsten Abspielen"
    );
    // Hörstand: Anfang des Kapitels, in dem gestoppt wurde
    let p = r.progress(id).unwrap();
    assert_eq!((p.track_index, p.position_ms, p.finished), (1, 0, false));
    let s = r.snap();
    assert_eq!((s.phase, s.position_ms), (Phase::Paused, 10 * MIN));
    // Quelle entladen: kein erneutes Anlaufen, Stelle bleibt am Kapitelanfang
    r.run(10_000);
    let s = r.snap();
    assert_eq!((s.phase, s.position_ms), (Phase::Paused, 10 * MIN));
}

#[test]
fn sleep_book_end_plays_the_whole_episode_from_the_beginning() {
    let (mut r, ids) = sleep_rig(PlayerSettings::default(), &[&[2 * MIN, 4 * MIN, 10 * MIN]]);
    let id = ids[0];
    // letzter Abend bis in Kapitel 2: „Hörbuchende“ beginnt trotzdem von vorn
    r.p.library().save_progress(id, 1, MIN as i64, NOW).unwrap();
    r.p.handle(Command::PlaySleep(plan(id, SleepStop::BookEnd)));
    let s = r.snap();
    assert_eq!(s.position_ms, 0);
    // Ausblenden geschätzt 1 min vor dem Ende (16 min ganz)
    assert_eq!(s.sleep.unwrap().stop_at, NOW + 15 * 60);
    r.run(LOAD_MS);
    // über alle Kapitelgrenzen hinweg in Stufe 1
    r.run(15 * MIN - 1000);
    assert_eq!(r.sleep().phase, SleepPhase::Playing);
    assert_eq!(r.vol_steps(), [Some(6)]);
    r.run(1500);
    assert_eq!(r.sleep().phase, SleepPhase::Fading, "letzte Minute leiser");
    r.run(MIN + 1000);
    assert!(r.sleep().finished);
    assert_eq!(r.snap().phase, Phase::Ended);
    r.run(HOLD_MS + 500);
    assert_eq!(r.sleep().phase, SleepPhase::Done);
    assert!(r.progress(id).unwrap().finished, "ganz gehört");
    assert_eq!(r.vol_steps().last(), Some(&Some(0)), "bleibt still");
}

#[test]
fn sleep_until_episode_end_counts_as_heard() {
    let (mut r, ids) = sleep_rig(PlayerSettings::default(), &[&[MIN, 2 * MIN]]);
    let id = ids[0];
    r.p.handle(Command::PlaySleep(plan(id, SleepStop::After(60 * MIN))));
    r.run(LOAD_MS + 2 * MIN);
    assert_eq!(r.sleep().phase, SleepPhase::Fading, "Ende naht: leiser");
    r.run(MIN + 1000);
    let s = r.sleep();
    assert!(s.finished);
    assert_eq!(r.snap().phase, Phase::Ended);
    r.run(HOLD_MS + 500);
    assert_eq!(r.sleep().phase, SleepPhase::Done);
    assert!(r.progress(id).unwrap().finished);
    assert_eq!(r.vol_steps().last(), Some(&Some(0)), "bleibt still");
}

#[test]
fn sleep_stop_now_pauses_at_once_and_with_fade_after_a_minute() {
    let (mut r, ids) = sleep_rig(PlayerSettings::default(), &[&[20 * MIN], &[20 * MIN]]);
    r.p.handle(Command::PlaySleep(plan(ids[0], SleepStop::After(30 * MIN))));
    r.run(LOAD_MS + MIN);
    r.p.handle(Command::StopSleep { fade: false });
    assert_eq!(r.snap().phase, Phase::Paused, "sofort pausiert");
    assert_eq!(r.vols(), [Some(6), Some(0)], "ohne Ausblenden");
    r.run(HOLD_MS + 500);
    assert_eq!(r.sleep().phase, SleepPhase::Done);
    assert_eq!(r.vols(), [Some(6), Some(0)], "bleibt still");
    // noch einmal: nichts mehr zu stoppen
    r.p.handle(Command::StopSleep { fade: true });
    assert_eq!(r.sleep().phase, SleepPhase::Done);

    // „Hörbuch jetzt stoppen“ (Eltern-App) bzw. Aufstehzeit: mit Ausblenden
    r.p.handle(Command::PlaySleep(plan(ids[1], SleepStop::After(30 * MIN))));
    r.run(LOAD_MS + MIN);
    r.p.handle(Command::StopSleep { fade: true });
    assert_eq!(r.sleep().phase, SleepPhase::Fading);
    r.run(SLEEP_FADE_MS - 1000);
    assert_eq!(r.snap().phase, Phase::Playing);
    r.run(1500);
    assert_eq!(r.snap().phase, Phase::Paused);
    r.run(HOLD_MS + 500);
    assert_eq!(r.sleep().phase, SleepPhase::Done);
    assert_eq!(r.progress(ids[1]).unwrap().position_ms, 0);
}

#[test]
fn sleep_recover_after_restart_stays_silent_and_resets_chapter() {
    let (mut r, ids) = sleep_rig(PlayerSettings::default(), &[&[10 * MIN, 10 * MIN]]);
    let id = ids[0];
    r.p.library()
        .save_progress(id, 1, 3 * MIN as i64, NOW)
        .unwrap();
    r.p.handle(Command::RecoverSleep(id));
    assert_eq!(r.vols(), [Some(0)], "still, bevor die Quelle gefragt wird");
    assert_eq!(r.sleep().phase, SleepPhase::Stopping);
    assert_eq!(r.snap().phase, Phase::Paused);
    r.run(HOLD_MS + 500);
    assert_eq!(r.sleep().phase, SleepPhase::Done);
    assert_eq!(r.vols(), [Some(0)], "bleibt still");
    let p = r.progress(id).unwrap();
    assert_eq!((p.track_index, p.position_ms), (1, 0));
    assert_eq!(r.snap().phase, Phase::Paused, "nichts läuft an");
    // erst ausdrückliches Abspielen gibt den Ausgang frei: erst stumm
    r.p.handle(Command::Resume);
    assert_eq!(r.vols(), [Some(0), None]);
    assert_eq!(r.gate.0.lock().unwrap().first(), Some(&true));
    r.run(LOAD_MS + 500);
    assert_eq!(r.snap().phase, Phase::Playing);
    let s = r.snap();
    assert!(
        s.track_index == 1 && s.position_ms < s.chapter_starts[1] + 1000,
        "am Kapitelanfang: {s:?}"
    );
}

#[test]
fn other_episode_ends_the_sleep_book_and_restores_volume() {
    let (mut r, ids) = sleep_rig(PlayerSettings::default(), &[&[20 * MIN]]);
    r.p.handle(Command::PlaySleep(plan(ids[0], SleepStop::After(30 * MIN))));
    r.run(LOAD_MS + 1000);
    let other = r.eps[0];
    r.p.handle(Command::Play(other));
    assert_eq!(r.snap().sleep, None);
    assert_eq!(r.vols(), [Some(6), None]);
    // stumm vor dem Zurückstellen (kein lauter Moment)
    assert_eq!(*r.gate.0.lock().unwrap(), [true, false, true]);
}

// ---------- Einschlafhörbuch: Stopp ohne Beleg nie laut ----------

impl ScriptRig {
    fn vols(&self) -> Vec<Option<u8>> {
        self.gate.1.lock().unwrap().clone()
    }

    fn sleep(&self) -> SleepInfo {
        self.p
            .snapshot()
            .sleep
            .expect("Einschlafhörbuch im Snapshot")
    }
}

/// B1: Die Quelle ignoriert die Pause und spielt weiter. Der Ausgang bleibt
/// still, es wird erneut pausiert, nach 5 Versuchen entladen – still.
#[test]
fn sleep_source_ignoring_pause_stays_silent_and_is_unloaded() {
    let mut r = script_rig(PlayerSettings::default());
    let id = r.eps[29];
    r.p.handle(Command::PlaySleep(plan(id, SleepStop::After(30 * MIN))));
    r.src.set(SourceState::Playing, 0, 1000);
    r.run(1000);
    r.p.handle(Command::StopSleep { fade: false });
    assert_eq!(r.src.count("pause"), 1);
    for _ in 0..20 {
        r.run(1000);
        assert_eq!(r.vols().last(), Some(&Some(0)), "nie lauter");
    }
    assert_eq!(r.src.count("pause"), 1 + GOOD_NIGHT_REPAUSE_MAX as usize);
    assert_eq!(r.src.count("stop"), 1, "nach 5 Versuchen entladen");
    assert_eq!(r.sleep().phase, SleepPhase::Done);
    assert!(
        !r.vols().contains(&None),
        "Ausgang nie freigegeben: {:?}",
        r.vols()
    );
    // weiter still, auch wenn die Quelle noch etwas meldet
    r.run(10_000);
    assert_eq!(r.vols().last(), Some(&Some(0)));
    // erst eine ausdrücklich gestartete Folge gibt frei, stumm zuerst
    let mutes = r.gate.0.lock().unwrap().len();
    r.p.handle(Command::Play(r.eps[3]));
    assert_eq!(r.vols().last(), Some(&None));
    assert!(r.gate.0.lock().unwrap()[mutes], "stumm vor dem Freigeben");
}

/// B1: Neustart nach einem Absturz, Spotify spielt noch, Soloist verbindet
/// erst nach Sekunden (Unavailable → unbestätigtes Idle → Playing).
#[test]
fn sleep_recover_waits_for_the_source_and_pauses_it() {
    let mut r = script_rig(PlayerSettings::default());
    let id = r.eps[29];
    r.src
        .set_problem(SourceState::Unavailable, SourceProblem::Unreachable);
    r.p.handle(Command::RecoverSleep(id));
    assert_eq!(r.src.calls(), ["adopt", "pause"]);
    assert_eq!(r.vols(), [Some(0)]);
    r.run(8000);
    assert_eq!(
        r.sleep().phase,
        SleepPhase::Stopping,
        "nicht verbunden: warten"
    );
    r.src.set_pending();
    r.run(5000);
    assert_eq!(r.sleep().phase, SleepPhase::Stopping, "unbestätigt: warten");
    // Soloist meldet: unsere Folge spielt noch
    r.src.set(SourceState::Playing, 3, 20_000);
    r.run(500);
    assert_eq!(r.src.count("pause"), 2, "erneut pausiert");
    assert_eq!(r.vols().last(), Some(&Some(0)));
    r.src.set(SourceState::Paused, 3, 20_500);
    r.run(1000);
    assert_eq!(
        r.sleep().phase,
        SleepPhase::Stopping,
        "erst 2 s bestätigt still"
    );
    r.run(HOLD_MS);
    assert_eq!(r.sleep().phase, SleepPhase::Done);
    assert_eq!(r.src.count("stop"), 1);
    assert_eq!(r.vols(), [Some(0)], "Ausgang bleibt still");
    assert_ne!(r.p.snapshot().phase, Phase::Playing);
}

/// B1: Jeder Wechsel beginnt die Wartezeit neu (kurz still, dann wieder
/// spielend zählt nicht).
#[test]
fn sleep_quiet_time_restarts_on_every_change() {
    let mut r = script_rig(PlayerSettings::default());
    let id = r.eps[29];
    r.p.handle(Command::PlaySleep(plan(id, SleepStop::After(30 * MIN))));
    r.src.set(SourceState::Playing, 0, 0);
    r.run(500);
    r.p.handle(Command::StopSleep { fade: false });
    r.src.set(SourceState::Paused, 0, 500);
    r.run(1500);
    r.src.set(SourceState::Ended, 0, 0);
    r.run(1000);
    r.src.set(SourceState::Paused, 0, 500);
    r.run(1500);
    assert_eq!(r.sleep().phase, SleepPhase::Stopping);
    r.run(750);
    assert_eq!(r.sleep().phase, SleepPhase::Done);
    assert_eq!(r.vols().last(), Some(&Some(0)));
}

/// H5: gehörte Folge, kaum weitergehört: bleibt gehört.
#[test]
fn sleep_stop_keeps_a_heard_episode_heard() {
    let (mut r, ids) = sleep_rig(PlayerSettings::default(), &[&[10 * MIN]]);
    let id = ids[0];
    r.p.library().mark_finished(id, NOW).unwrap();
    r.p.handle(Command::PlaySleep(plan(id, SleepStop::After(30 * MIN))));
    r.run(LOAD_MS + 3000);
    r.p.handle(Command::StopSleep { fade: false });
    r.run(HOLD_MS + 500);
    assert_eq!(r.sleep().phase, SleepPhase::Done);
    assert!(r.progress(id).unwrap().finished, "Haken bleibt");
}

/// H2: Hörbuch nicht ladbar: vorige Folge hält an.
#[test]
fn sleep_load_failure_pauses_the_previous_episode() {
    let (mut r, _) = sleep_rig(PlayerSettings::default(), &[]);
    let ep = r.eps[3];
    r.p.handle(Command::Play(ep));
    r.run(LOAD_MS + 1000);
    assert_eq!(r.snap().phase, Phase::Playing);
    r.p.handle(Command::PlaySleep(plan(999_999, SleepStop::After(MIN))));
    let s = r.snap();
    assert_eq!((s.episode_id, s.phase), (Some(ep), Phase::Paused));
    assert_eq!(s.sleep, None);
    assert_eq!(r.vols().last(), Some(&None));
}
