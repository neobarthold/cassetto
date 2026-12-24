//! Soloist-Client gegen einen nachgebauten Soloist-Dienst (WebSocket auf
//! 127.0.0.1), der sich wie in `tests/test_soloist_api.py` der alten Mello
//! verhält: `play <album>` startet bei Kapitel 1, Skips bewegen sich durch
//! das Album (mit Wiederholung im Kreis), `track_changed` kommt einzeln.

use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use cassetto_player::source::soloist::{CmdResult, SoloistConfig, SoloistSource};
use cassetto_player::{MusicSource, PlayRequest, SourceProblem, SourceState, TrackRef};
use serde_json::{Value, json};
use tungstenite::{Message, WebSocket};

const ALBUM: &str = "spotify:album:a1";

fn tracks(n: usize) -> Vec<String> {
    (1..=n).map(|i| format!("spotify:track:t{i}")).collect()
}

fn wall_ms() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs_f64()
        * 1000.0
}

struct Daemon {
    logged_in: bool,
    active: bool,
    /// `activate` wird angenommen, aber das Gerät wird nie aktiv
    never_active: bool,
    tracks: Vec<String>,
    track_ms: u64,
    context: Option<String>,
    index: usize,
    status: &'static str,
    position_ms: f64,
    position_at: f64,
    repeat: &'static str,
    volume: i64,
    /// so viele Skips gehen verloren (angenommen, aber nichts passiert)
    lose_skips: usize,
    /// `get_queue` wird so spät beantwortet
    queue_delay_ms: u64,
    /// `get_queue` bleibt unbeantwortet
    no_queue: bool,
    /// `play <uri>` wird angenommen, das Album startet erst mit
    /// [`Server::start_deferred`] (Spotify übernimmt bis ~12 s später)
    defer_play: bool,
    deferred: Option<String>,
    log: Vec<Value>,
}

impl Daemon {
    fn new(n: usize) -> Self {
        Self {
            logged_in: true,
            active: true,
            never_active: false,
            tracks: tracks(n),
            track_ms: 210_000,
            context: None,
            index: 0,
            status: "idle",
            position_ms: 0.0,
            position_at: wall_ms(),
            repeat: "off",
            volume: 100,
            lose_skips: 0,
            queue_delay_ms: 0,
            no_queue: false,
            defer_play: false,
            deferred: None,
            log: Vec::new(),
        }
    }

    fn pos(&self) -> f64 {
        if self.status == "playing" {
            self.position_ms + (wall_ms() - self.position_at)
        } else {
            self.position_ms
        }
    }

    fn set_pos(&mut self, p: f64) {
        self.position_ms = p;
        self.position_at = wall_ms();
    }

    fn entity(uri: &str) -> Value {
        json!({"uri": uri, "decorations": {"identity": {"name": uri}}})
    }

    fn snapshot(&self) -> Value {
        let item = match &self.context {
            Some(_) => json!({
                "uri": self.tracks[self.index],
                "decorations": {"identity": {"name": "Kapitel"}, "playback": {"duration_ms": self.track_ms}}
            }),
            None => json!({"uri": "", "decorations": {}}),
        };
        json!({
            "type": "playback_state",
            "status": self.status,
            "item": item,
            "context": self.context.as_deref().map(Self::entity).unwrap_or(json!({"uri": ""})),
            "position": {"position_ms": self.pos(), "timestamp_ms": wall_ms(),
                         "speed": if self.status == "playing" { 1.0 } else { 0.0 }},
            "volume": self.volume,
            "is_active": self.active,
            "options": {"shuffle": false, "repeat": self.repeat},
        })
    }

    fn queue(&self) -> Value {
        let mut coming: Vec<String> = self.tracks[self.index + 1..].to_vec();
        if self.repeat == "context" {
            coming.extend(self.tracks.iter().cloned());
            coming.extend(self.tracks.iter().cloned());
        }
        let upcoming: Vec<Value> = coming
            .iter()
            .map(|u| json!({"uid": u, "source": "context", "item": Self::entity(u)}))
            .collect();
        json!({"type": "queue_changed", "previous": [], "upcoming": upcoming})
    }

    /// Antworten (in Reihenfolge) auf einen Befehl.
    fn handle(&mut self, msg: &Value) -> Vec<Value> {
        self.log.push(msg.clone());
        let cmd = msg["command"].as_str().unwrap_or("").to_string();
        let ok = json!({"type": "command_result", "command": cmd});
        match cmd.as_str() {
            "get_state" => return vec![self.snapshot()],
            "get_queue" if self.no_queue => return vec![],
            "get_queue" => return vec![self.queue()],
            _ => {}
        }
        if !self.logged_in {
            return vec![json!({"type": "error", "message": "command requires authentication"})];
        }
        match cmd.as_str() {
            "activate" => {
                if self.never_active {
                    return vec![ok];
                }
                self.active = true;
                vec![
                    ok,
                    json!({"type": "device_changed", "is_active": true, "device_name": "Cassetto"}),
                ]
            }
            "play" => {
                if let Some(uri) = msg.get("uri").and_then(Value::as_str)
                    && self.defer_play
                {
                    self.deferred = Some(uri.to_string());
                    vec![ok]
                } else if let Some(uri) = msg.get("uri").and_then(Value::as_str) {
                    self.context = Some(uri.to_string());
                    self.index = 0;
                    self.set_pos(0.0);
                    self.status = "playing";
                    vec![ok, self.snapshot()]
                } else {
                    let p = self.pos();
                    self.status = "playing";
                    self.set_pos(p);
                    vec![ok, json!({"type": "playback_changed", "status": "playing"})]
                }
            }
            "pause" => {
                let p = self.pos();
                self.status = "paused";
                self.set_pos(p);
                vec![ok, json!({"type": "playback_changed", "status": "paused"})]
            }
            "skip_next" | "skip_prev" => {
                if self.lose_skips > 0 {
                    self.lose_skips -= 1;
                    return vec![ok];
                }
                let n = self.tracks.len();
                self.index = if cmd == "skip_next" {
                    if self.repeat == "context" {
                        (self.index + 1) % n
                    } else {
                        (self.index + 1).min(n - 1)
                    }
                } else if self.repeat == "context" {
                    (self.index + n - 1) % n
                } else {
                    self.index.saturating_sub(1)
                };
                self.set_pos(0.0);
                vec![
                    ok,
                    json!({"type": "track_changed", "item": Self::entity(&self.tracks[self.index])}),
                ]
            }
            "seek" => {
                self.set_pos(msg["position_ms"].as_f64().unwrap_or(0.0));
                vec![
                    ok,
                    json!({"type": "position_sync", "position": {"position_ms": self.position_ms,
                           "timestamp_ms": wall_ms(), "speed": if self.status == "playing" {1.0} else {0.0}}}),
                ]
            }
            "set_repeat_context" => {
                self.repeat = if msg["enabled"].as_bool() == Some(true) {
                    "context"
                } else {
                    "off"
                };
                vec![
                    ok,
                    json!({"type": "options_changed", "options": {"repeat": self.repeat}}),
                ]
            }
            "set_repeat_track" => {
                if msg["enabled"].as_bool() == Some(true) {
                    self.repeat = "track";
                } else if self.repeat == "track" {
                    self.repeat = "off";
                }
                vec![
                    ok,
                    json!({"type": "options_changed", "options": {"repeat": self.repeat}}),
                ]
            }
            "set_volume" => {
                self.volume = msg["volume"].as_i64().unwrap_or(100);
                vec![ok, json!({"type": "volume_changed", "volume": self.volume})]
            }
            _ => vec![json!({"type": "error", "message": "unknown command"})],
        }
    }

    /// Befehle nach dem letzten `play <album>`
    fn commands_after_last_play(&self) -> Vec<String> {
        let i = self
            .log
            .iter()
            .rposition(|m| m["command"] == "play" && m.get("uri").is_some())
            .expect("play");
        self.log[i + 1..]
            .iter()
            .filter_map(|m| m["command"].as_str())
            .filter(|c| *c != "get_state")
            .map(String::from)
            .collect()
    }

    fn commands(&self) -> Vec<String> {
        self.log
            .iter()
            .filter_map(|m| m["command"].as_str())
            .filter(|c| *c != "get_state")
            .map(String::from)
            .collect()
    }
}

struct Server {
    url: String,
    daemon: Arc<Mutex<Daemon>>,
    /// zum Einspielen von Ereignissen an alle Verbindungen
    push: Arc<Mutex<Vec<Value>>>,
    drop_all: Arc<AtomicBool>,
    accepting: Arc<AtomicBool>,
}

impl Server {
    fn start(d: Daemon) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("ws://{}", listener.local_addr().unwrap());
        let daemon = Arc::new(Mutex::new(d));
        let push = Arc::new(Mutex::new(Vec::new()));
        let drop_all = Arc::new(AtomicBool::new(false));
        let accepting = Arc::new(AtomicBool::new(true));
        let (d2, p2, x2, a2) = (
            daemon.clone(),
            push.clone(),
            drop_all.clone(),
            accepting.clone(),
        );
        thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                if !a2.load(Ordering::SeqCst) {
                    drop(stream);
                    continue;
                }
                let (d, p, x) = (d2.clone(), p2.clone(), x2.clone());
                thread::spawn(move || serve(stream, d, p, x));
            }
        });
        Server {
            url,
            daemon,
            push,
            drop_all,
            accepting,
        }
    }

    fn d(&self) -> std::sync::MutexGuard<'_, Daemon> {
        self.daemon.lock().unwrap()
    }

    fn push(&self, v: Value) {
        self.push.lock().unwrap().push(v);
    }

    /// Ein angenommenes `play <uri>` läuft jetzt doch an.
    fn start_deferred(&self) {
        let snap = {
            let mut d = self.d();
            d.context = Some(d.deferred.take().expect("play angenommen"));
            d.index = 0;
            d.set_pos(0.0);
            d.status = "playing";
            d.snapshot()
        };
        self.push(snap);
    }

    /// Wie oft `pause` gesendet wurde.
    fn pauses(&self) -> usize {
        self.d().commands().iter().filter(|c| *c == "pause").count()
    }

    fn client(&self) -> SoloistSource {
        self.client_with(|_| {})
    }

    fn client_with(&self, tweak: impl FnOnce(&mut SoloistConfig)) -> SoloistSource {
        let mut cfg = SoloistConfig {
            url: self.url.clone(),
            command_timeout: Duration::from_millis(500),
            switch_timeout: Duration::from_secs(2),
            activate_timeout: Duration::from_millis(500),
            skip_timeout: Duration::from_millis(300),
            skip_each: Duration::from_millis(20),
            buffering_recheck: Duration::from_millis(300),
            ping_interval: Duration::from_millis(500),
            ping_timeout: Duration::from_millis(500),
            reconnect_delay: Duration::from_millis(100),
            connect_timeout: Duration::from_millis(500),
            step_settle: Duration::from_millis(150),
            ..Default::default()
        };
        tweak(&mut cfg);
        let s = SoloistSource::start(cfg);
        assert!(s.wait_connected(Duration::from_secs(3)), "verbindet");
        // auth_state angekommen
        let deadline = Instant::now() + Duration::from_secs(2);
        let want = self.d().logged_in;
        while s.debug_state().logged_in != want && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        s
    }
}

fn serve(
    stream: TcpStream,
    d: Arc<Mutex<Daemon>>,
    push: Arc<Mutex<Vec<Value>>>,
    drop_all: Arc<AtomicBool>,
) {
    let mut ws: WebSocket<TcpStream> = match tungstenite::accept(stream) {
        Ok(ws) => ws,
        Err(_) => return,
    };
    ws.get_ref()
        .set_read_timeout(Some(Duration::from_millis(10)))
        .unwrap();
    let hello = {
        let d = d.lock().unwrap();
        let mut v = vec![
            json!({"type": "auth_state", "logged_in": d.logged_in, "is_active": d.active && d.logged_in, "device_name": "Cassetto"}),
        ];
        if d.context.is_some() {
            v.push(d.snapshot());
        }
        v
    };
    for m in hello {
        if ws.send(Message::text(m.to_string())).is_err() {
            return;
        }
    }
    let mut sent_push = 0;
    loop {
        if drop_all.load(Ordering::SeqCst) {
            // hart trennen (wie ein abgestürzter Dienst)
            let _ = ws.get_ref().shutdown(std::net::Shutdown::Both);
            return;
        }
        let pending: Vec<Value> = push.lock().unwrap()[sent_push..].to_vec();
        for m in pending {
            sent_push += 1;
            if ws.send(Message::text(m.to_string())).is_err() {
                return;
            }
        }
        match ws.read() {
            Ok(Message::Text(t)) => {
                let msg: Value = serde_json::from_str(t.as_str()).unwrap();
                let replies = d.lock().unwrap().handle(&msg);
                let delay = d.lock().unwrap().queue_delay_ms;
                if msg["command"] == "get_queue" && delay > 0 {
                    thread::sleep(Duration::from_millis(delay));
                }
                for r in replies {
                    if ws.send(Message::text(r.to_string())).is_err() {
                        return;
                    }
                }
            }
            Ok(Message::Close(_)) => return,
            Ok(_) => {}
            Err(tungstenite::Error::Io(e))
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            Err(_) => return,
        }
        let _ = ws.flush();
    }
}

fn req(n: usize, index: usize, pos: u64) -> PlayRequest {
    PlayRequest {
        context_uri: ALBUM.into(),
        tracks: tracks(n)
            .into_iter()
            .map(|uri| TrackRef {
                uri,
                duration_ms: 210_000,
            })
            .collect(),
        track_index: index,
        position_ms: pos,
    }
}

/// Wartet, bis die Quelle `state` meldet.
fn wait_state(s: &mut SoloistSource, state: SourceState, ms: u64) -> cassetto_player::SourceStatus {
    let deadline = Instant::now() + Duration::from_millis(ms);
    loop {
        let st = s.status();
        if st.state == state || Instant::now() > deadline {
            return st;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn connects_and_mirrors_snapshot() {
    let mut d = Daemon::new(5);
    d.context = Some(ALBUM.into());
    d.index = 2;
    d.status = "playing";
    d.set_pos(45_000.0);
    let server = Server::start(d);
    let s = server.client();
    let deadline = Instant::now() + Duration::from_secs(2);
    while s.debug_state().item.is_none() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
    let st = s.debug_state();
    assert!(st.connected && st.logged_in && st.active);
    // Eltern-App sieht denselben Zustand über den Monitor
    let link = s.monitor().link();
    assert!(link.connected && link.logged_in && link.active, "{link:?}");
    assert_eq!(st.context.as_deref(), Some(ALBUM));
    assert_eq!(st.item.as_deref(), Some("spotify:track:t3"));
    assert!(
        (45_000..47_000).contains(&st.position_ms),
        "{}",
        st.position_ms
    );
}

#[test]
fn position_is_estimated_between_events() {
    let server = Server::start(Daemon::new(5));
    let s = server.client();
    server.push(json!({
        "type": "playback_state", "status": "playing",
        "item": {"uri": "spotify:track:t1", "decorations": {"playback": {"duration_ms": 210000}}},
        "context": {"uri": ALBUM},
        "position": {"position_ms": 10000, "timestamp_ms": wall_ms() - 2000.0, "speed": 1.0},
        "volume": 100, "is_active": true, "options": {"repeat": "off"}
    }));
    thread::sleep(Duration::from_millis(150));
    let p = s.debug_state().position_ms;
    assert!((11_900..12_600).contains(&p), "{p}");
    // Pause: Position bleibt stehen
    server.push(json!({"type": "playback_changed", "status": "paused"}));
    thread::sleep(Duration::from_millis(100));
    let a = s.debug_state().position_ms;
    thread::sleep(Duration::from_millis(300));
    assert_eq!(s.debug_state().position_ms, a);
}

#[test]
fn play_from_start_activates_and_loops_album() {
    let mut d = Daemon::new(5);
    d.active = false;
    let server = Server::start(d);
    let mut s = server.client();
    s.load(req(5, 0, 0));
    assert_eq!(s.status().state, SourceState::Loading);
    let st = wait_state(&mut s, SourceState::Playing, 3000);
    assert_eq!((st.state, st.track_index), (SourceState::Playing, 0));
    let cmds = server.d().commands();
    assert_eq!(cmds[..2], ["activate", "play"]);
    assert!(cmds.contains(&"set_repeat_context".to_string()));
    assert!(!cmds.contains(&"skip_next".to_string()));
    assert_eq!(server.d().repeat, "context");
}

#[test]
fn resume_skips_to_chapter_then_seeks() {
    let server = Server::start(Daemon::new(5));
    let mut s = server.client();
    s.load(req(5, 3, 45_000));
    let st = wait_state(&mut s, SourceState::Playing, 4000);
    assert_eq!(st.state, SourceState::Playing);
    assert_eq!(st.track_index, 3);
    assert!(st.position_ms >= 45_000, "{}", st.position_ms);
    let cmds = server.d().commands();
    let skips = cmds.iter().filter(|c| *c == "skip_next").count();
    let prevs = cmds.iter().filter(|c| *c == "skip_prev").count();
    // 5 Kapitel mit Wiederholung: Kapitel 4 ist 3 vor oder 2 zurück
    assert_eq!((skips, prevs), (0, 2), "{cmds:?}");
    assert_eq!(cmds.last().map(String::as_str), Some("seek"));
    assert_eq!(server.d().index, 3);
}

#[test]
fn deep_resume_goes_forward_in_bursts() {
    let server = Server::start(Daemon::new(40));
    let mut s = server.client();
    s.load(req(40, 15, 0));
    let st = wait_state(&mut s, SourceState::Playing, 5000);
    assert_eq!(st.track_index, 15);
    let cmds = server.d().commands();
    assert_eq!(cmds.iter().filter(|c| *c == "skip_next").count(), 15);
    // 12 + 3, die Warteschlange vor jedem Schub neu gelesen
    assert_eq!(cmds.iter().filter(|c| *c == "get_queue").count(), 2);
}

#[test]
fn far_chapter_goes_backwards_when_album_repeats() {
    let server = Server::start(Daemon::new(30));
    let mut s = server.client();
    s.load(req(30, 25, 0));
    let st = wait_state(&mut s, SourceState::Playing, 5000);
    assert_eq!(st.track_index, 25);
    let cmds = server.d().commands();
    assert_eq!(
        (
            cmds.iter().filter(|c| *c == "skip_prev").count(),
            cmds.iter().filter(|c| *c == "skip_next").count()
        ),
        (5, 0)
    );
}

#[test]
fn lost_skip_is_recovered() {
    let mut d = Daemon::new(40);
    d.lose_skips = 1;
    let server = Server::start(d);
    let mut s = server.client();
    s.load(req(40, 8, 0));
    let st = wait_state(&mut s, SourceState::Playing, 5000);
    assert_eq!(st.track_index, 8);
    assert_eq!(server.d().index, 8);
    assert_eq!(
        server
            .d()
            .commands()
            .iter()
            .filter(|c| *c == "skip_next")
            .count(),
        9
    );
}

#[test]
fn pause_resume_seek_and_next_chapter() {
    let server = Server::start(Daemon::new(6));
    let mut s = server.client();
    s.load(req(6, 0, 0));
    wait_state(&mut s, SourceState::Playing, 3000);
    s.pause();
    let st = wait_state(&mut s, SourceState::Paused, 1000);
    assert_eq!(st.state, SourceState::Paused);
    let at = st.position_ms;
    thread::sleep(Duration::from_millis(200));
    assert_eq!(s.status().position_ms, at);
    s.resume();
    assert_eq!(
        wait_state(&mut s, SourceState::Playing, 1000).state,
        SourceState::Playing
    );
    // Stelle im selben Kapitel
    s.seek(0, 100_000);
    // position_sync kommt kurz nach der Antwort auf seek
    let deadline = Instant::now() + Duration::from_secs(1);
    while s.status().position_ms < 100_000 && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
    let st = s.status();
    assert!(st.position_ms >= 100_000, "{}", st.position_ms);
    // nächstes Kapitel
    s.seek(1, 0);
    // während des Sprungs: Loading mit dem Ziel-Kapitel
    let st = s.status();
    assert_eq!((st.state, st.track_index), (SourceState::Loading, 1));
    let st = wait_state(&mut s, SourceState::Playing, 3000);
    assert_eq!((st.state, st.track_index), (SourceState::Playing, 1));
    let cmds = server.d().commands();
    assert!(
        cmds.ends_with(&["seek".into(), "get_queue".into(), "skip_next".into()]),
        "{cmds:?}"
    );
}

#[test]
fn not_logged_in_reports_problem() {
    let mut d = Daemon::new(5);
    d.logged_in = false;
    let server = Server::start(d);
    let mut s = server.client();
    let st = s.status();
    assert_eq!(st.state, SourceState::Unavailable);
    assert_eq!(st.problem, Some(SourceProblem::NotLoggedIn));
    let link = s.monitor().link();
    assert!(
        link.connected && !link.logged_in && !link.active,
        "{link:?}"
    );
    assert_eq!(s.command("pause", json!({})), CmdResult::NotLoggedIn);
    s.load(req(5, 0, 0));
    let st = wait_state(&mut s, SourceState::Unavailable, 2000);
    assert_eq!(st.problem, Some(SourceProblem::NotLoggedIn));
}

#[test]
fn device_that_never_becomes_active_fails_without_playing() {
    let mut d = Daemon::new(5);
    d.active = false;
    d.never_active = true;
    let server = Server::start(d);
    let mut s = server.client();
    s.load(req(5, 0, 0));
    let st = wait_state(&mut s, SourceState::Unavailable, 3000);
    assert!(matches!(st.problem, Some(SourceProblem::Failed(_))));
    assert_eq!(server.d().commands(), ["activate"]);
}

#[test]
fn transport_is_not_sent_while_other_device_active() {
    let mut d = Daemon::new(5);
    d.active = false;
    let server = Server::start(d);
    let mut s = server.client();
    s.pause();
    s.seek(0, 1000);
    thread::sleep(Duration::from_millis(100));
    assert!(server.d().commands().is_empty());
    let _ = s.status();
}

#[test]
fn reconnects_after_drop() {
    let server = Server::start(Daemon::new(5));
    let mut s = server.client();
    s.load(req(5, 0, 0));
    wait_state(&mut s, SourceState::Playing, 3000);
    // Dienst weg: Verbindung bricht ab, keine neue wird angenommen
    server.accepting.store(false, Ordering::SeqCst);
    server.drop_all.store(true, Ordering::SeqCst);
    let st = wait_state(&mut s, SourceState::Unavailable, 3000);
    assert_eq!(st.problem, Some(SourceProblem::Unreachable));
    // ohne Verbindung meldet der Monitor auch keine Anmeldung
    assert_eq!(s.monitor().link(), Default::default());
    // Dienst wieder da
    server.drop_all.store(false, Ordering::SeqCst);
    server.accepting.store(true, Ordering::SeqCst);
    let deadline = Instant::now() + Duration::from_secs(3);
    while !s.debug_state().connected && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
    let st = s.debug_state();
    assert!(st.connected);
    assert!(st.connects >= 2);
    // und es geht weiter
    let st = wait_state(&mut s, SourceState::Playing, 2000);
    assert_eq!(st.state, SourceState::Playing);
    assert_eq!(s.command("pause", json!({})), CmdResult::Ok);
}

#[test]
fn spotify_volume_is_put_back_to_100() {
    let server = Server::start(Daemon::new(5));
    let mut s = server.client();
    s.load(req(5, 0, 0));
    wait_state(&mut s, SourceState::Playing, 3000);
    server.push(json!({"type": "volume_changed", "volume": 25}));
    let deadline = Instant::now() + Duration::from_secs(2);
    while server.d().volume != 100 || !server.d().commands().contains(&"set_volume".into()) {
        assert!(Instant::now() < deadline, "set_volume 100 fehlt");
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn track_changed_asks_for_snapshot_and_stuck_buffering_is_rechecked() {
    let server = Server::start(Daemon::new(5));
    let mut s = server.client();
    s.load(req(5, 0, 0));
    wait_state(&mut s, SourceState::Playing, 3000);
    let before = server
        .d()
        .log
        .iter()
        .filter(|m| m["command"] == "get_state")
        .count();
    server.push(json!({"type": "track_changed", "item": {"uri": "spotify:track:t9"}}));
    thread::sleep(Duration::from_millis(150));
    let after = server
        .d()
        .log
        .iter()
        .filter(|m| m["command"] == "get_state")
        .count();
    assert_eq!(after, before + 1);
    // einzelnes track_changed ändert das Kapitel nicht
    assert_eq!(s.debug_state().item.as_deref(), Some("spotify:track:t1"));

    server.push(json!({"type": "playback_changed", "status": "buffering"}));
    thread::sleep(Duration::from_millis(100));
    assert_eq!(s.status().state, SourceState::Loading);
    thread::sleep(Duration::from_millis(350));
    // Recheck: get_state, Dienst sagt "playing"
    let st = wait_state(&mut s, SourceState::Playing, 1000);
    assert_eq!(st.state, SourceState::Playing);
    let n = server
        .d()
        .log
        .iter()
        .filter(|m| m["command"] == "get_state")
        .count();
    assert_eq!(n, after + 1);
}

#[test]
fn end_of_last_chapter_pauses_and_reports_ended() {
    let mut d = Daemon::new(3);
    d.track_ms = 1500;
    let server = Server::start(d);
    let mut s = server.client();
    s.load(req(3, 2, 0));
    wait_state(&mut s, SourceState::Playing, 3000);
    let st = wait_state(&mut s, SourceState::Ended, 4000);
    assert_eq!(st.state, SourceState::Ended);
    thread::sleep(Duration::from_millis(100));
    assert_eq!(server.d().status, "paused");
    // Play danach: von vorn
    s.resume();
    let st = wait_state(&mut s, SourceState::Playing, 3000);
    assert_eq!((st.state, st.track_index), (SourceState::Playing, 0));
}

#[test]
fn new_load_aborts_running_positioning() {
    let mut d = Daemon::new(40);
    d.lose_skips = 100; // Vorspulen kommt nie an
    let server = Server::start(d);
    let mut s = server.client();
    s.load(req(40, 30, 0));
    // bis der erste Schub unterwegs ist
    let deadline = Instant::now() + Duration::from_secs(3);
    while !server.d().commands().iter().any(|c| c.starts_with("skip_")) {
        assert!(Instant::now() < deadline, "kein Schub");
        thread::sleep(Duration::from_millis(5));
    }
    server.d().lose_skips = 0;
    let started = Instant::now();
    s.load(req(40, 0, 0));
    // nie der Zustand des abgebrochenen Starts
    assert_eq!(s.status().state, SourceState::Loading);
    let st = wait_state(&mut s, SourceState::Playing, 3000);
    assert_eq!((st.state, st.track_index), (SourceState::Playing, 0));
    assert!(started.elapsed() < Duration::from_secs(2));
    thread::sleep(Duration::from_millis(300));
    let st = s.status();
    assert_eq!((st.state, st.track_index), (SourceState::Playing, 0));
    assert_eq!(server.d().index, 0);
    let after = server.d().commands_after_last_play();
    assert!(
        !after.iter().any(|c| c.starts_with("skip_")),
        "Skips des alten Starts nach dem neuen play: {after:?}"
    );
}

/// Der alte Start wartet noch auf die Warteschlange, während der neue sein
/// `play` schickt: Danach darf er keinen Skip mehr senden (das Rennen aus CI:
/// zehn `skip_prev` nach dem neuen `play` landeten auf Kapitel 31).
#[test]
fn aborted_start_sends_no_skips_after_new_play() {
    let mut d = Daemon::new(40);
    d.queue_delay_ms = 300;
    let server = Server::start(d);
    let mut s = server.client();
    s.load(req(40, 30, 0));
    let deadline = Instant::now() + Duration::from_secs(3);
    while !server.d().commands().contains(&"get_queue".to_string()) {
        assert!(Instant::now() < deadline, "kein get_queue");
        thread::sleep(Duration::from_millis(5));
    }
    s.load(req(40, 0, 0));
    let st = wait_state(&mut s, SourceState::Playing, 3000);
    assert_eq!((st.state, st.track_index), (SourceState::Playing, 0));
    thread::sleep(Duration::from_millis(500));
    let st = s.status();
    assert_eq!((st.state, st.track_index), (SourceState::Playing, 0));
    assert_eq!(server.d().index, 0);
    let after = server.d().commands_after_last_play();
    assert!(!after.iter().any(|c| c.starts_with("skip_")), "{after:?}");
}

/// W2: Sprung vom letzten Kapitel zurück auf Kapitel 1 ist kein Ende.
#[test]
fn jump_from_last_chapter_to_first_is_not_the_end() {
    let server = Server::start(Daemon::new(5));
    let mut s = server.client();
    s.load(req(5, 4, 0));
    let st = wait_state(&mut s, SourceState::Playing, 3000);
    assert_eq!((st.state, st.track_index), (SourceState::Playing, 4));
    // ein paar Abfragen im letzten Kapitel
    for _ in 0..3 {
        assert_eq!(s.status().track_index, 4);
        thread::sleep(Duration::from_millis(20));
    }
    s.seek(0, 0);
    let st = wait_state(&mut s, SourceState::Playing, 3000);
    assert_eq!((st.state, st.track_index), (SourceState::Playing, 0));
    thread::sleep(Duration::from_millis(200));
    let st = s.status();
    assert_eq!((st.state, st.track_index), (SourceState::Playing, 0));
    assert_eq!(server.d().status, "playing");
}

#[test]
fn quick_chapter_taps_become_one_jump() {
    let server = Server::start(Daemon::new(10));
    let mut s = server.client();
    s.load(req(10, 0, 0));
    wait_state(&mut s, SourceState::Playing, 3000);
    let before = server.d().commands().len();
    // größte Lücke zwischen zwei Taps: Ein langsamer Testrechner (macOS-CI)
    // kann sie über `step_settle` (350 ms) dehnen, dann sind es zu Recht zwei Sprünge
    let mut last_tap: Option<std::time::Instant> = None;
    let mut max_gap = Duration::ZERO;
    for t in 1..=4 {
        let now = std::time::Instant::now();
        if let Some(l) = last_tap {
            max_gap = max_gap.max(now - l);
        }
        last_tap = Some(now);
        s.seek(t, 0);
        let st = s.status();
        assert_eq!((st.state, st.track_index), (SourceState::Loading, t));
        thread::sleep(Duration::from_millis(30));
    }
    let st = wait_state(&mut s, SourceState::Playing, 3000);
    assert_eq!((st.state, st.track_index), (SourceState::Playing, 4));
    let cmds = server.d().commands()[before..].to_vec();
    let queues = cmds.iter().filter(|c| *c == "get_queue").count();
    if max_gap < Duration::from_millis(300) {
        assert_eq!(queues, 1, "{cmds:?}");
    } else {
        assert!(queues <= 2, "Lücke {max_gap:?}: {cmds:?}");
    }
    assert_eq!(
        cmds.iter().filter(|c| c.starts_with("skip_")).count(),
        4,
        "ein Sprung über vier Kapitel: {cmds:?}"
    );
}

#[test]
fn positioning_gives_up_after_limit_and_pauses() {
    let mut d = Daemon::new(40);
    d.lose_skips = 1000;
    let server = Server::start(d);
    let mut s = server.client_with(|c| c.positioning_max = Duration::from_millis(700));
    s.load(req(40, 8, 30_000));
    let st = wait_state(&mut s, SourceState::Unavailable, 3000);
    assert!(
        matches!(st.problem, Some(SourceProblem::Failed(_))),
        "{st:?}"
    );
    thread::sleep(Duration::from_millis(100));
    assert_eq!(server.d().status, "paused");
    let n = server.d().commands().len();
    thread::sleep(Duration::from_millis(500));
    assert_eq!(
        server.d().commands().len(),
        n,
        "alter Auftrag sendet weiter"
    );
    assert!(!server.d().commands().contains(&"seek".to_string()));
}

#[test]
fn unreadable_queue_fails_and_pauses_instead_of_playing_chapter_one() {
    let mut d = Daemon::new(10);
    d.no_queue = true;
    let server = Server::start(d);
    let mut s = server.client();
    s.load(req(10, 6, 30_000));
    let st = wait_state(&mut s, SourceState::Unavailable, 3000);
    assert!(
        matches!(st.problem, Some(SourceProblem::Failed(_))),
        "{st:?}"
    );
    thread::sleep(Duration::from_millis(100));
    assert_eq!(server.d().status, "paused");
    assert!(!server.d().commands().contains(&"seek".to_string()));
    // Neuer Start klappt wieder
    server.d().no_queue = false;
    s.load(req(10, 2, 0));
    let st = wait_state(&mut s, SourceState::Playing, 3000);
    assert_eq!((st.state, st.track_index), (SourceState::Playing, 2));
}

#[test]
fn seek_after_end_plays_again() {
    let mut d = Daemon::new(3);
    d.track_ms = 1500;
    let server = Server::start(d);
    let mut s = server.client();
    s.load(req(3, 2, 0));
    wait_state(&mut s, SourceState::Ended, 4000);
    // zurück ins letzte Kapitel (gleiches Kapitel wie zuletzt)
    let cur = server.d().index;
    s.seek(cur, 200);
    let st = s.status();
    assert_ne!(st.state, SourceState::Ended, "{st:?}");
    s.resume();
    let st = wait_state(&mut s, SourceState::Playing, 2000);
    assert_eq!((st.state, st.track_index), (SourceState::Playing, cur));
}

#[test]
fn adopt_at_start_pauses_running_playback_and_reports_its_place() {
    let mut d = Daemon::new(5);
    d.context = Some(ALBUM.into());
    d.index = 2;
    d.status = "playing";
    d.set_pos(45_000.0);
    let server = Server::start(d);
    let mut s = server.client();
    s.adopt(req(5, 0, 0));
    // bis Soloist geantwortet hat: kein „still“ (Einschlafhörbuch wartet)
    let first = s.status();
    assert!(
        first.state != SourceState::Idle || first.pending,
        "unbestätigt: {first:?}"
    );
    let st = wait_state(&mut s, SourceState::Paused, 2000);
    assert_eq!(st.state, SourceState::Paused);
    assert!(!st.pending);
    assert_eq!(st.track_index, 2);
    assert!(st.position_ms >= 45_000, "{st:?}");
    thread::sleep(Duration::from_millis(100));
    assert_eq!(server.d().status, "paused");
    // Weiter spielt dort weiter, ohne neu zu laden
    s.resume();
    let st = wait_state(&mut s, SourceState::Playing, 2000);
    assert_eq!((st.state, st.track_index), (SourceState::Playing, 2));
    assert!(!server.d().commands().iter().any(|c| c == "skip_next"));
}

#[test]
fn adopt_at_start_pauses_other_album() {
    let mut d = Daemon::new(5);
    d.context = Some("spotify:album:other".into());
    d.status = "playing";
    let server = Server::start(d);
    let mut s = server.client();
    s.adopt(req(5, 3, 0));
    let deadline = Instant::now() + Duration::from_secs(2);
    while server.d().status != "paused" {
        assert!(Instant::now() < deadline, "nicht angehalten");
        let _ = s.status();
        thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(s.status().state, SourceState::Idle);
}

#[test]
fn shutdown_pauses_without_waiting_and_drop_is_bounded() {
    let server = Server::start(Daemon::new(5));
    let mut s = server.client();
    s.load(req(5, 0, 0));
    wait_state(&mut s, SourceState::Playing, 3000);
    let t0 = Instant::now();
    s.shutdown();
    drop(s);
    assert!(
        t0.elapsed() < Duration::from_millis(1500),
        "{:?}",
        t0.elapsed()
    );
    let deadline = Instant::now() + Duration::from_secs(1);
    while server.d().status != "paused" {
        assert!(Instant::now() < deadline, "Pause nicht angekommen");
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn hanging_handshake_times_out_and_drop_is_bounded() {
    // nimmt die Verbindung an, antwortet aber nie
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("ws://{}", listener.local_addr().unwrap());
    let held = Arc::new(Mutex::new(Vec::new()));
    let h = held.clone();
    thread::spawn(move || {
        for st in listener.incoming().flatten() {
            h.lock().unwrap().push(st);
        }
    });
    let s = SoloistSource::start(SoloistConfig {
        url,
        connect_timeout: Duration::from_millis(200),
        reconnect_delay: Duration::from_millis(50),
        ..Default::default()
    });
    thread::sleep(Duration::from_millis(700));
    assert!(!s.debug_state().connected);
    // mehrere Versuche: der Handshake hängt nicht
    assert!(
        held.lock().unwrap().len() >= 2,
        "{}",
        held.lock().unwrap().len()
    );
    let t0 = Instant::now();
    drop(s);
    assert!(
        t0.elapsed() < Duration::from_millis(1500),
        "{:?}",
        t0.elapsed()
    );
}

/// Hält `status()` am Laufen, bis `done` wahr ist.
fn poll_until(
    s: &mut SoloistSource,
    ms: u64,
    mut done: impl FnMut(&cassetto_player::SourceStatus) -> bool,
) -> cassetto_player::SourceStatus {
    let deadline = Instant::now() + Duration::from_millis(ms);
    loop {
        let st = s.status();
        if done(&st) || Instant::now() > deadline {
            return st;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

fn wait_command(server: &Server, cmd: &str) {
    let deadline = Instant::now() + Duration::from_secs(3);
    while !server.d().commands().iter().any(|c| c == cmd) {
        assert!(Instant::now() < deadline, "{cmd} fehlt");
        thread::sleep(Duration::from_millis(5));
    }
}

/// W-neu, Szenario 1: Pause während des Ladens, `play` war schon unterwegs,
/// Spotify startet trotzdem → erneut anhalten, Ausgang bleibt stumm, bis
/// Spotify wirklich angehalten hat.
#[test]
fn late_start_after_pause_while_loading_is_paused_again_and_kept_mute() {
    let mut d = Daemon::new(5);
    d.defer_play = true;
    let server = Server::start(d);
    let mut s = server.client_with(|c| c.repause_every = Duration::from_millis(200));
    s.load(req(5, 2, 30_000));
    wait_command(&server, "play");
    assert_eq!(s.status().state, SourceState::Loading);
    s.pause();
    let st = wait_state(&mut s, SourceState::Paused, 1000);
    assert_eq!((st.state, st.hold_mute), (SourceState::Paused, false));
    // die Pause ist angekommen, bevor Spotify übernimmt
    wait_command(&server, "pause");
    let before = server.pauses();
    // Spotify übernimmt doch noch
    server.start_deferred();
    let st = poll_until(&mut s, 2000, |st| st.hold_mute);
    assert_eq!(
        (st.state, st.hold_mute),
        (SourceState::Paused, true),
        "stumm und weiter „pausiert“"
    );
    let st = poll_until(&mut s, 2000, |st| !st.hold_mute);
    assert_eq!((st.state, st.hold_mute), (SourceState::Paused, false));
    assert!(server.pauses() > before, "Pause erneut gesendet");
    assert_eq!(server.d().status, "paused");
    // nichts vorgespult: der Start war aufgegeben
    assert!(
        !server
            .d()
            .commands()
            .iter()
            .any(|c| c.starts_with("skip_") || c == "seek")
    );
    // Play danach lädt an der gemerkten Stelle neu
    server.d().defer_play = false;
    s.resume();
    let st = wait_state(&mut s, SourceState::Playing, 3000);
    assert_eq!((st.state, st.track_index), (SourceState::Playing, 2));
}

/// W-neu, Szenario 2: „Album startet nicht“, kurz danach läuft es doch an →
/// angehalten (die Folge gilt als nicht abspielbar), stumm bis angehalten.
#[test]
fn late_start_after_failed_start_is_paused() {
    let mut d = Daemon::new(5);
    d.defer_play = true;
    let server = Server::start(d);
    let mut s = server.client_with(|c| {
        c.switch_timeout = Duration::from_millis(300);
        c.repause_every = Duration::from_millis(200);
    });
    s.load(req(5, 0, 0));
    let st = wait_state(&mut s, SourceState::Unavailable, 3000);
    assert!(
        matches!(st.problem, Some(SourceProblem::Failed(_))),
        "{st:?}"
    );
    assert!(!st.hold_mute);
    let before = server.pauses();
    server.start_deferred();
    let st = poll_until(&mut s, 2000, |st| st.hold_mute);
    assert_eq!((st.state, st.hold_mute), (SourceState::Unavailable, true));
    let st = poll_until(&mut s, 2000, |st| !st.hold_mute);
    assert_eq!((st.state, st.hold_mute), (SourceState::Unavailable, false));
    assert!(server.pauses() > before, "Pause gesendet");
    assert_eq!(server.d().status, "paused");
}

/// Lange nach dem aufgegebenen Start fortgesetzt (Spotify-App): bewusst,
/// nicht mehr anhalten, die Quelle meldet die Wiedergabe.
#[test]
fn playing_long_after_abandoned_start_counts_as_deliberate() {
    let mut d = Daemon::new(5);
    d.defer_play = true;
    let server = Server::start(d);
    let mut s = server.client_with(|c| c.late_start_guard = Duration::from_millis(300));
    s.load(req(5, 0, 0));
    wait_command(&server, "play");
    s.pause();
    wait_state(&mut s, SourceState::Paused, 1000);
    thread::sleep(Duration::from_millis(400));
    let before = server.pauses();
    server.start_deferred();
    let st = wait_state(&mut s, SourceState::Playing, 2000);
    assert_eq!((st.state, st.hold_mute), (SourceState::Playing, false));
    thread::sleep(Duration::from_millis(200));
    let _ = s.status();
    assert_eq!(server.pauses(), before);
    assert_eq!(server.d().status, "playing");
}
