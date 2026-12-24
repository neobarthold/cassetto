//! Spotify Soloist über seinen lokalen WebSocket (`ws://127.0.0.1:9090`).
//!
//! Protokoll und Eigenheiten aus der alten Mello (`mello/api/soloist.py`,
//! auf dem Gerät gemessen):
//!
//! - Ein Socket für Befehle und Ereignisse. Befehle: `{"type":"command",
//!   "command":<name>, …}`. Antwort `command_result` (nennt den Befehl) oder
//!   `error` (nennt nichts) – deshalb immer nur ein Befehl auf einmal, der auf
//!   seine eigene Antwort wartet. `error` mit „command requires
//!   authentication“ = kein Spotify-Konto verbunden.
//! - Zustand kommt als Ereignis: `playback_state` (voller Schnappschuss),
//!   `playback_changed`, `position_sync`, `volume_changed`, `device_changed`,
//!   `options_changed`, `auth_state`, `queue_changed` (Antwort auf
//!   `get_queue`). `track_changed`/`context_changed` kommen einzeln und in
//!   keiner festen Reihenfolge; Titel und Album ändern sich deshalb nur über
//!   volle Schnappschüsse (auf diese Ereignisse hin wird einer angefordert).
//! - Position ist ein Anker (Stelle, Zeitpunkt, Geschwindigkeit), keine
//!   laufende Uhr; zwischen Ereignissen wird geschätzt. Bei einem Wechsel des
//!   Status wird der Anker auf „jetzt“ gesetzt (Soloist meldet Pause/Weiter
//!   nur als Status).
//! - „buffering“ kann hängen bleiben, obwohl es längst spielt: Nach 2 s wird
//!   höchstens alle 2 s ein voller Zustand angefordert.
//! - Ein Album startet immer bei Kapitel 1. Um bei Kapitel N einzusteigen,
//!   wird vorgespult: `skip_next` in Schüben von 12 (mehr verliert Soloist),
//!   nach jedem Schub wird das erwartete Kapitel abgewartet; ist ein Skip
//!   verloren gegangen, wird die Warteschlange neu gelesen. Mit
//!   Album-Wiederholung geht es rückwärts (`skip_prev`), wenn das kürzer ist.
//! - Vor `play <uri>` muss Cassetto das aktive Gerät sein (`activate`), sonst
//!   spielt Soloist auf dem anderen Lautsprecher. Ist ein anderes Gerät aktiv,
//!   werden keine Steuerbefehle gesendet (sie gingen an das andere Gerät).
//! - Die Spotify-Lautstärke bleibt auf 100 (Cassetto regelt über den Mixer);
//!   wird sie in der Spotify-App verstellt, wird sie zurückgesetzt.
//! - Album-Wiederholung ist an, damit Spotify am Ende nicht mit Vorschlägen
//!   weitermacht. Das Ende der Folge erkennt der Client selbst (letztes
//!   Kapitel kurz vor Schluss oder Sprung von letztem auf erstes Kapitel) und
//!   hält an.
//! - Bricht die Verbindung ab (Ping alle 10 s, 5 s ohne Antwort = tot), wird
//!   jede Sekunde neu verbunden. Verbinden und Handshake haben ein Zeitlimit,
//!   das Beenden wartet höchstens kurz auf den Verbindungs-Thread.
//!
//! Jeder Auftrag (Start, Sprung) hat eine Epoche. Ein neuer Auftrag beendet
//! den alten; Befehle eines alten Auftrags werden nach dem Wechsel nie mehr
//! gesendet (Epoche und Senden unter einem Lock). Als „gestartet“ zählt nur
//! ein Schnappschuss, der nach der Antwort auf `play` kam (oder vorher, wenn
//! er schon das erste Kapitel nennt) – ein später Schnappschuss des
//! abgebrochenen Auftrags wird nie als Ergebnis gemeldet. Ein Auftrag darf
//! höchstens `positioning_max` (45 s wie die alte Mello) dauern, danach gilt
//! er als gescheitert („Gerade nicht abspielbar“), und Spotify wird
//! angehalten: Ein halb vorgespultes Album soll nicht an falscher Stelle
//! hörbar weiterlaufen, und der Hörstand bleibt unangetastet. Schnelle
//! Kapitel-Taps werden zusammengefasst (`step_settle`, 0,35 s).
//!
//! Ein schon gesendetes `play <uri>` kann noch Sekunden später anlaufen,
//! auch wenn der Auftrag inzwischen aufgegeben (Pause während des Startens)
//! oder gescheitert ist. Bis `late_start_guard` danach wird unsere Folge dann
//! wieder angehalten (höchstens alle `repause_every`), und `status` meldet
//! `hold_mute`, bis Spotify wirklich angehalten hat – der Player lässt den
//! Ausgang so lange stumm. Spielt sie erst später, gilt das als bewusstes
//! Fortsetzen (Spotify-App) und wird übernommen.
//!
//! Nicht übernommen (bewusst, siehe docs/entwicklung.md): das direkte Abspielen einzelner
//! Kapitel mit gelernter Reihenfolge (`play_orders.py`) samt Warteschlangen-
//! Trick für lückenloses Weiterspielen. Hier spielt immer das ganze Album.

use std::collections::VecDeque;
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tungstenite::{Message, WebSocket};

use super::{MusicSource, PlayRequest, SourceProblem, SourceState, SourceStatus};

pub const AUTH_ERROR: &str = "command requires authentication";
/// Antworten auf `get_queue` per Broadcast sind auf so viele Einträge begrenzt
const QUEUE_BROADCAST_CAP: usize = 10;
/// Eine volle Warteschlange hat höchstens so viele Einträge
const QUEUE_CAP: usize = 80;
/// Letztes Kapitel: so kurz vor Schluss gilt die Folge als zu Ende
const END_MARGIN_MS: u64 = 400;
/// „buffering“ am Ende des letzten Kapitels (Wiederholung startet gleich neu)
const END_BUFFERING_MARGIN_MS: u64 = 2500;

#[derive(Debug, Clone)]
pub struct SoloistConfig {
    pub url: String,
    pub command_timeout: Duration,
    /// `play <uri>` angenommen → Album läuft (bis ~12 s beim Übernehmen)
    pub switch_timeout: Duration,
    pub activate_timeout: Duration,
    pub skip_burst: usize,
    pub skip_rounds: usize,
    /// Zeit je Schub zusätzlich zu `skip_each`
    pub skip_timeout: Duration,
    pub skip_each: Duration,
    pub buffering_recheck: Duration,
    pub ping_interval: Duration,
    pub ping_timeout: Duration,
    pub reconnect_delay: Duration,
    /// TCP-Verbindung und WebSocket-Handshake (je)
    pub connect_timeout: Duration,
    /// Ein Start/Sprung dauert höchstens so lange (alte Mello: `_POSITIONING_MAX`)
    pub positioning_max: Duration,
    /// Kapitel-Taps innerhalb dieser Zeit werden zu einem Sprung (`_STEP_SETTLE_S`)
    pub step_settle: Duration,
    /// Beenden: so lange höchstens auf den Verbindungs-Thread warten
    pub shutdown_wait: Duration,
    /// Nach Pause während des Startens oder einem gescheiterten Start: so
    /// lange wird ein später doch anlaufendes `play` wieder angehalten.
    /// Spielt die Folge danach, gilt das als bewusstes Fortsetzen.
    pub late_start_guard: Duration,
    /// Pause gegen einen späten Start höchstens so oft erneut senden
    pub repause_every: Duration,
}

impl Default for SoloistConfig {
    fn default() -> Self {
        Self {
            url: "ws://127.0.0.1:9090".into(),
            command_timeout: Duration::from_secs(3),
            switch_timeout: Duration::from_secs(15),
            activate_timeout: Duration::from_secs(6),
            skip_burst: 12,
            skip_rounds: 12,
            skip_timeout: Duration::from_secs(4),
            skip_each: Duration::from_millis(500),
            buffering_recheck: Duration::from_secs(2),
            ping_interval: Duration::from_secs(10),
            ping_timeout: Duration::from_secs(5),
            reconnect_delay: Duration::from_secs(1),
            connect_timeout: Duration::from_secs(2),
            positioning_max: Duration::from_secs(45),
            step_settle: Duration::from_millis(350),
            shutdown_wait: Duration::from_secs(1),
            late_start_guard: Duration::from_secs(45),
            repause_every: Duration::from_secs(2),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Anchor {
    position_ms: f64,
    timestamp_ms: f64,
    speed: f64,
}

#[derive(Debug, Clone, PartialEq)]
enum Reply {
    Ok,
    Error(String),
}

/// Ergebnis eines Befehls.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CmdResult {
    Ok,
    /// keine Spotify-Sitzung
    NotLoggedIn,
    Failed(String),
    /// nicht gesendet: der Auftrag ist überholt
    Aborted,
}

#[derive(Default)]
struct State {
    socket_open: bool,
    connects: u32,
    logged_in: bool,
    is_active: bool,
    status: String,
    status_since: Option<Instant>,
    last_recheck: Option<Instant>,
    item_uri: Option<String>,
    item_duration: u64,
    context_uri: Option<String>,
    position: Option<Anchor>,
    volume: Option<i64>,
    volume_reset_at: Option<Instant>,
    repeat: String,
    /// alle vollen Schnappschüsse
    snapshots: u64,
    /// Schnappschüsse, die ein Kapitel nennen
    named_snapshots: u64,
    /// `named_snapshots` beim Eintreffen der Antwort auf `play` (MAX: noch keine)
    play_reply_at: u64,
    queue: Option<Vec<(String, String)>>,
    pending: Option<String>,
    reply: Option<Reply>,
    out: Option<mpsc::Sender<Message>>,
    // Wiedergabe durch Cassetto
    epoch: u64,
    req: Option<PlayRequest>,
    order: Vec<String>,
    positioning: bool,
    positioning_since: Option<Instant>,
    abandoned: bool,
    failed: Option<SourceProblem>,
    /// Start aufgegeben (Pause) oder gescheitert: bis dahin wird unsere
    /// Folge angehalten, falls Spotify sie doch noch startet
    keep_paused_until: Option<Instant>,
    last_repause: Option<Instant>,
    ended: bool,
    last_index: Option<usize>,
    /// Kapitel, das ein laufender Sprung ansteuert (für die Anzeige)
    target: Option<(usize, u64)>,
    /// Nach dem Start: Folge bereitgelegt, Spotify-Zustand noch nicht geprüft
    adopt_pending: bool,
    /// Verbindung (`connects`), auf der der Zustand dafür angefordert wurde
    adopt_asked: u32,
    adopt_seen: u64,
    /// Verbindungs-Thread ist beendet
    io_done: bool,
}

impl State {
    fn wall_ms() -> f64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs_f64() * 1000.0)
            .unwrap_or(0.0)
    }

    fn position_ms(&self) -> u64 {
        let Some(a) = &self.position else { return 0 };
        let mut p = a.position_ms;
        if a.speed > 0.0 && self.status == "playing" {
            p += (Self::wall_ms() - a.timestamp_ms).max(0.0) * a.speed;
        }
        p.max(0.0) as u64
    }

    fn set_status(&mut self, status: Option<&str>) {
        let status = status.unwrap_or("idle").to_string();
        if status != self.status {
            self.status_since = Some(Instant::now());
            // Anker auf jetzt: sonst zählte die Pausenzeit nach dem Weiter mit
            if let Some(a) = self.position.clone() {
                self.position = Some(Anchor {
                    position_ms: self.position_ms() as f64,
                    timestamp_ms: Self::wall_ms(),
                    ..a
                });
            }
        }
        self.status = status;
    }

    fn clear_playback(&mut self) {
        self.status = "idle".into();
        self.item_uri = None;
        self.context_uri = None;
        self.position = None;
    }

    fn send(&self, msg: Value) -> bool {
        match &self.out {
            Some(tx) => tx.send(Message::text(msg.to_string())).is_ok(),
            None => false,
        }
    }

    fn playing_context(&self, uri: &str) -> bool {
        self.is_active && self.context_uri.as_deref() == Some(uri)
    }

    /// Anhalten, wenn auf diesem Gerät etwas läuft (sonst ginge `pause` an
    /// das andere Gerät).
    fn pause_if_playing_here(&self) -> bool {
        if self.is_active && matches!(self.status.as_str(), "playing" | "buffering") {
            self.send(command_msg("pause", json!({})))
        } else {
            false
        }
    }

    /// Ein gesendetes `play <uri>` kann noch Sekunden später anlaufen: ab
    /// jetzt für `window` wieder anhalten, falls es das tut.
    fn guard_late_start(&mut self, window: Duration) {
        self.keep_paused_until = Some(Instant::now() + window);
        self.last_repause = None;
    }

    /// Laufenden Auftrag beenden (seine Befehle werden nicht mehr gesendet).
    fn end_job(&mut self) {
        self.epoch += 1;
        self.positioning = false;
        self.positioning_since = None;
        self.target = None;
    }
}

struct Shared {
    state: Mutex<State>,
    changed: Condvar,
    cmd_lock: Mutex<()>,
    running: AtomicBool,
    cfg: SoloistConfig,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Wartet, bis `pred` wahr ist (unter dem Zustands-Lock geprüft).
    fn wait_for(&self, timeout: Duration, mut pred: impl FnMut(&State) -> bool) -> bool {
        let deadline = Instant::now() + timeout;
        let mut st = self.lock();
        loop {
            if pred(&st) {
                return true;
            }
            let now = Instant::now();
            if now >= deadline {
                return false;
            }
            st = self
                .changed
                .wait_timeout(st, deadline - now)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }

    /// Befehl eines Auftrags ohne auf die Antwort zu warten. Epoche prüfen und
    /// senden geschieht unter einem Lock: Nach einem neuen Auftrag geht kein
    /// Befehl des alten mehr hinaus (er käme nach dessen `play` an).
    fn send_for(&self, epoch: u64, command: &str, fields: Value) -> Result<(), PlayError> {
        let st = self.lock();
        if st.epoch != epoch {
            return Err(PlayError::Aborted);
        }
        if st.send(command_msg(command, fields)) {
            Ok(())
        } else {
            Err(PlayError::Failed("Senden gescheitert".into()))
        }
    }

    /// Befehl senden und auf seine Antwort warten.
    fn command(&self, command: &str, fields: Value) -> CmdResult {
        self.command_if(None, command, fields)
    }

    /// Befehl eines Auftrags: nur, solange `epoch` gilt.
    fn command_for(&self, epoch: u64, command: &str, fields: Value) -> Result<(), PlayError> {
        cmd_ok(self.command_if(Some(epoch), command, fields))?;
        check(self, epoch)
    }

    fn command_if(&self, epoch: Option<u64>, command: &str, fields: Value) -> CmdResult {
        let _one_at_a_time = self.cmd_lock.lock().unwrap_or_else(|e| e.into_inner());
        {
            let mut st = self.lock();
            if epoch.is_some_and(|e| e != st.epoch) {
                return CmdResult::Aborted;
            }
            if !st.socket_open {
                log::warn!("Soloist {command}: nicht verbunden");
                return CmdResult::Failed("nicht verbunden".into());
            }
            st.pending = Some(command.to_string());
            st.reply = None;
            if command == "play" {
                st.play_reply_at = u64::MAX;
            }
            if !st.send(command_msg(command, fields)) {
                st.pending = None;
                return CmdResult::Failed("Senden gescheitert".into());
            }
        }
        let answered = self.wait_for(self.cfg.command_timeout, |s| {
            s.reply.is_some() || !s.socket_open
        });
        let reply = {
            let mut st = self.lock();
            st.pending = None;
            st.reply.take()
        };
        match reply {
            Some(Reply::Ok) => CmdResult::Ok,
            Some(Reply::Error(m)) if m == AUTH_ERROR => {
                log::warn!("Soloist {command}: kein Spotify-Konto verbunden");
                CmdResult::NotLoggedIn
            }
            Some(Reply::Error(m)) => {
                log::warn!("Soloist {command} abgelehnt: {m}");
                CmdResult::Failed(m)
            }
            None => {
                let why = if answered {
                    "Verbindung weg"
                } else {
                    "keine Antwort"
                };
                log::warn!("Soloist {command}: {why}");
                CmdResult::Failed(why.into())
            }
        }
    }

    /// Steuerbefehl nur, wenn Cassetto das aktive Gerät ist (sonst ginge er an
    /// den anderen Lautsprecher).
    fn transport(&self, command: &str, fields: Value) -> CmdResult {
        if !self.lock().is_active {
            log::info!("Soloist {command} nicht gesendet: anderes Gerät aktiv");
            return CmdResult::Failed("nicht aktiv".into());
        }
        self.command(command, fields)
    }

    fn handle_event(&self, ev: &Value) {
        let kind = ev.get("type").and_then(Value::as_str).unwrap_or("");
        let mut st = self.lock();
        match kind {
            "command_result" | "error" => {
                let Some(pending) = st.pending.clone() else {
                    if kind == "error" {
                        log::warn!(
                            "Soloist-Fehler ohne offenen Befehl: {}",
                            ev.get("message").and_then(Value::as_str).unwrap_or("?")
                        );
                    }
                    return;
                };
                if kind == "command_result" {
                    if ev.get("command").and_then(Value::as_str) != Some(pending.as_str()) {
                        log::debug!("Soloist: späte Antwort ignoriert: {ev}");
                        return;
                    }
                    if pending == "play" {
                        // Schnappschüsse ab hier zeigen den Zustand nach `play`
                        st.play_reply_at = st.named_snapshots;
                    }
                    st.reply = Some(Reply::Ok);
                } else {
                    st.reply = Some(Reply::Error(
                        ev.get("message")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                    ));
                }
            }
            "track_changed" | "context_changed" => {
                // Nur volle Schnappschüsse ändern Titel und Album
                st.send(command_msg("get_state", json!({})));
                return;
            }
            "auth_state" => {
                st.logged_in = ev
                    .get("logged_in")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                st.is_active = ev
                    .get("is_active")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if !st.logged_in {
                    st.clear_playback();
                }
            }
            "playback_state" => {
                st.set_status(ev.get("status").and_then(Value::as_str));
                let context = ev
                    .pointer("/context/uri")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .map(String::from);
                let item = ev
                    .pointer("/item/uri")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .map(String::from);
                // Ohne Kapitel im selben Album: Wechsel läuft, bekanntes behalten
                if item.is_some() || context != st.context_uri {
                    st.item_uri = item.clone();
                    st.item_duration = ev
                        .pointer("/item/decorations/playback/duration_ms")
                        .and_then(Value::as_u64)
                        .unwrap_or(0);
                }
                st.snapshots += 1;
                if item.is_some() {
                    st.named_snapshots += 1;
                }
                st.context_uri = context;
                st.position = anchor(ev.get("position"));
                st.volume = ev.get("volume").and_then(Value::as_i64);
                st.is_active = ev
                    .get("is_active")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                st.repeat = ev
                    .pointer("/options/repeat")
                    .and_then(Value::as_str)
                    .unwrap_or("off")
                    .to_string();
            }
            "playback_changed" => st.set_status(ev.get("status").and_then(Value::as_str)),
            "volume_changed" => st.volume = ev.get("volume").and_then(Value::as_i64),
            "device_changed" => {
                let was = st.is_active;
                st.is_active = ev
                    .get("is_active")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if was && !st.is_active {
                    log::info!("Soloist: anderes Gerät hat übernommen");
                }
            }
            "options_changed" => {
                st.repeat = ev
                    .pointer("/options/repeat")
                    .and_then(Value::as_str)
                    .unwrap_or("off")
                    .to_string()
            }
            "position_sync" => st.position = anchor(ev.get("position")),
            "queue_changed" => {
                let upcoming = ev
                    .get("upcoming")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(|e| {
                                let uri = e.pointer("/item/uri")?.as_str()?.to_string();
                                let src = e.get("source").and_then(Value::as_str).unwrap_or("");
                                Some((uri, src.to_string()))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                st.queue = Some(upcoming);
            }
            other => {
                log::debug!("Soloist: unbekanntes Ereignis {other}");
                return;
            }
        }
        // Spotify-Lautstärke bleibt 100 (Cassetto regelt über den Mixer)
        if st.is_active
            && st.volume.is_some_and(|v| v != 100)
            && st
                .volume_reset_at
                .is_none_or(|t| t.elapsed() >= Duration::from_secs(1))
        {
            log::info!(
                "Soloist: Spotify-Lautstärke auf {:?} verstellt, zurück auf 100",
                st.volume
            );
            st.volume_reset_at = Some(Instant::now());
            st.send(command_msg("set_volume", json!({"volume": 100})));
        }
        drop(st);
        self.changed.notify_all();
    }

    /// Warteschlange des laufenden Albums (nur Album-Einträge), None = unbekannt.
    fn upcoming(&self, epoch: u64) -> Result<Option<Vec<String>>, PlayError> {
        let mut result = None;
        for _ in 0..2 {
            self.lock().queue = None;
            if self
                .send_for(epoch, "get_queue", json!({"limit": 0}))
                .is_err()
            {
                check(self, epoch)?;
                return Ok(None);
            }
            let got = self.wait_for(self.cfg.command_timeout, |s| {
                s.queue.is_some() || s.epoch != epoch
            });
            check(self, epoch)?;
            if !got {
                return Ok(None);
            }
            let list: Vec<String> = self
                .lock()
                .queue
                .clone()
                .unwrap_or_default()
                .into_iter()
                .filter(|(_, src)| src == "context")
                .map(|(u, _)| u)
                .collect();
            let capped = list.len() == QUEUE_BROADCAST_CAP;
            result = Some(list);
            // genau so lang wie ein gekürzter Broadcast: noch einmal fragen
            if !capped {
                break;
            }
        }
        Ok(result)
    }
}

fn command_msg(command: &str, fields: Value) -> Value {
    let mut m = json!({"type": "command", "command": command});
    if let (Some(m), Some(f)) = (m.as_object_mut(), fields.as_object()) {
        for (k, v) in f {
            m.insert(k.clone(), v.clone());
        }
    }
    m
}

fn anchor(v: Option<&Value>) -> Option<Anchor> {
    let v = v?;
    Some(Anchor {
        position_ms: v.get("position_ms")?.as_f64()?,
        timestamp_ms: v
            .get("timestamp_ms")
            .and_then(Value::as_f64)
            .unwrap_or_else(State::wall_ms),
        speed: v.get("speed").and_then(Value::as_f64).unwrap_or(0.0),
    })
}

/// Reihenfolge eines Albums aus aktuellem Kapitel und Warteschlange (eine
/// Runde; mit Wiederholung kommt das Album darin mehrfach vor).
pub fn one_round(current: &str, upcoming: &[String]) -> Vec<String> {
    let mut order = vec![current.to_string()];
    for u in upcoming {
        if u == current || order.contains(u) {
            break;
        }
        order.push(u.clone());
    }
    order
}

/// Zustand fürs Log und für Tests.
#[derive(Debug, Clone, PartialEq)]
pub struct DebugState {
    pub connected: bool,
    pub connects: u32,
    pub logged_in: bool,
    pub active: bool,
    pub status: String,
    pub context: Option<String>,
    pub item: Option<String>,
    pub position_ms: u64,
    pub repeat: String,
}

pub struct SoloistSource {
    shared: Arc<Shared>,
    io: Option<thread::JoinHandle<()>>,
}

/// Verbindung zu Soloist aus Sicht der App (nur lesen).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SoloistLink {
    /// WebSocket verbunden (Soloist läuft)
    pub connected: bool,
    /// Spotify-Konto angemeldet (jemand hat „Cassetto“ gewählt)
    pub logged_in: bool,
    /// Cassetto ist das aktive Spotify-Connect-Gerät
    pub active: bool,
}

/// Lesender Griff auf den Zustand, auch wenn die Quelle im Player-Thread
/// steckt.
#[derive(Clone)]
pub struct SoloistMonitor {
    shared: Arc<Shared>,
}

impl SoloistMonitor {
    pub fn link(&self) -> SoloistLink {
        let st = self.shared.lock();
        SoloistLink {
            connected: st.socket_open,
            logged_in: st.socket_open && st.logged_in,
            active: st.socket_open && st.is_active,
        }
    }
}

#[derive(Debug)]
enum PlayError {
    Aborted,
    Lost,
    NotLoggedIn,
    Failed(String),
}

impl SoloistSource {
    /// Verbindet im Hintergrund und hält die Verbindung (Reconnect).
    pub fn start(cfg: SoloistConfig) -> Self {
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                status: "idle".into(),
                repeat: "off".into(),
                play_reply_at: u64::MAX,
                ..Default::default()
            }),
            changed: Condvar::new(),
            cmd_lock: Mutex::new(()),
            running: AtomicBool::new(true),
            cfg,
        });
        let s = shared.clone();
        let io = match thread::Builder::new()
            .name("soloist-io".into())
            .spawn(move || io_loop(s))
        {
            Ok(io) => Some(io),
            Err(e) => {
                log::error!("Soloist-Thread nicht startbar: {e}");
                shared.lock().io_done = true;
                None
            }
        };
        log::info!("Soloist-Client gestartet: {}", shared.cfg.url);
        Self { shared, io }
    }

    pub fn debug_state(&self) -> DebugState {
        let st = self.shared.lock();
        DebugState {
            connected: st.socket_open,
            connects: st.connects,
            logged_in: st.logged_in,
            active: st.is_active,
            status: st.status.clone(),
            context: st.context_uri.clone(),
            item: st.item_uri.clone(),
            position_ms: st.position_ms(),
            repeat: st.repeat.clone(),
        }
    }

    /// Zustand der Verbindung für andere Threads (Eltern-App, „Gerät“).
    pub fn monitor(&self) -> SoloistMonitor {
        SoloistMonitor {
            shared: self.shared.clone(),
        }
    }

    /// Wartet bis zur ersten Verbindung (Tests, Diagnose).
    pub fn wait_connected(&self, timeout: Duration) -> bool {
        self.shared.wait_for(timeout, |s| s.socket_open)
    }

    /// Befehl direkt senden (Diagnose).
    pub fn command(&self, command: &str, fields: Value) -> CmdResult {
        self.shared.command(command, fields)
    }

    /// Neuer Auftrag (Start oder Sprung); ein laufender endet. `settle`:
    /// erst so lange warten, ob gleich der nächste Auftrag kommt (schnelle
    /// Kapitel-Taps werden zu einem Sprung).
    fn start_worker(
        &mut self,
        what: &'static str,
        settle: Duration,
        job: impl FnOnce(&Shared, u64) -> Result<(), PlayError> + Send + 'static,
    ) {
        let epoch = {
            let mut st = self.shared.lock();
            st.epoch += 1;
            st.positioning = true;
            st.positioning_since = Some(Instant::now());
            st.abandoned = false;
            st.failed = None;
            st.keep_paused_until = None;
            st.ended = false;
            // Kapitelwechsel durch den Auftrag ist kein „Ende der Folge“
            st.last_index = None;
            st.adopt_pending = false;
            st.epoch
        };
        self.shared.changed.notify_all();
        let shared = self.shared.clone();
        let started = Instant::now();
        let spawned = thread::Builder::new()
            .name("soloist-play".into())
            .spawn(move || {
                if !settle.is_zero() {
                    shared.wait_for(settle, |s| s.epoch != epoch);
                    if shared.lock().epoch != epoch {
                        log::debug!("Soloist {what}: von neuerem Auftrag abgelöst");
                        return;
                    }
                }
                let result = job(&shared, epoch);
                let mut st = shared.lock();
                if st.epoch != epoch {
                    log::info!("Soloist {what}: abgebrochen (neuer Auftrag)");
                    return;
                }
                st.positioning = false;
                st.positioning_since = None;
                st.target = None;
                match result {
                    Ok(()) => log::info!(
                        "Soloist {what}: fertig in {:.1} s",
                        started.elapsed().as_secs_f64()
                    ),
                    Err(PlayError::Aborted) => log::info!("Soloist {what}: abgebrochen"),
                    Err(PlayError::Lost) => {
                        log::warn!("Soloist {what}: Wiedergabe von anderem Gerät übernommen");
                        st.abandoned = true;
                    }
                    Err(PlayError::NotLoggedIn) => st.failed = Some(SourceProblem::NotLoggedIn),
                    Err(PlayError::Failed(m)) => {
                        log::warn!("Soloist {what}: gescheitert ({m})");
                        st.failed = Some(SourceProblem::Failed(m));
                        // Nicht an falscher Stelle hörbar weiterspielen,
                        // auch wenn das Album erst gleich anläuft
                        st.guard_late_start(shared.cfg.late_start_guard);
                        if st.pause_if_playing_here() {
                            log::info!("Soloist {what}: Wiedergabe angehalten");
                        }
                    }
                }
                drop(st);
                shared.changed.notify_all();
            });
        if let Err(e) = spawned {
            log::error!("Soloist {what}: Arbeitsthread nicht startbar: {e}");
            let mut st = self.shared.lock();
            st.end_job();
            st.failed = Some(SourceProblem::Failed(e.to_string()));
        }
    }
}

impl Drop for SoloistSource {
    fn drop(&mut self) {
        self.shared.running.store(false, Ordering::SeqCst);
        self.shared.lock().end_job();
        self.shared.changed.notify_all();
        if let Some(io) = self.io.take() {
            // Nie unbegrenzt warten (Beenden des Dienstes hat ein Zeitlimit)
            if self
                .shared
                .wait_for(self.shared.cfg.shutdown_wait, |s| s.io_done)
            {
                let _ = io.join();
            } else {
                log::warn!("Soloist-Thread endet nicht rechtzeitig, beende ohne ihn");
            }
        }
    }
}

fn check(shared: &Shared, epoch: u64) -> Result<(), PlayError> {
    if shared.lock().epoch != epoch {
        Err(PlayError::Aborted)
    } else {
        Ok(())
    }
}

fn cmd_ok(r: CmdResult) -> Result<(), PlayError> {
    match r {
        CmdResult::Ok => Ok(()),
        CmdResult::NotLoggedIn => Err(PlayError::NotLoggedIn),
        CmdResult::Failed(m) => Err(PlayError::Failed(m)),
        CmdResult::Aborted => Err(PlayError::Aborted),
    }
}

/// Cassetto zum aktiven Gerät machen.
fn activate(shared: &Shared, epoch: u64) -> Result<(), PlayError> {
    if shared.lock().is_active {
        return Ok(());
    }
    shared.command_for(epoch, "activate", json!({}))?;
    if !shared.wait_for(shared.cfg.activate_timeout, |s| {
        s.is_active || s.epoch != epoch
    }) {
        return Err(PlayError::Failed("nicht aktives Gerät geworden".into()));
    }
    check(shared, epoch)
}

/// Einstellung nebenbei: Fehler zählen nicht, ein Abbruch schon.
fn option(shared: &Shared, epoch: u64, command: &str, enabled: bool) -> Result<(), PlayError> {
    match shared.command_for(epoch, command, json!({"enabled": enabled})) {
        Err(PlayError::Aborted) => Err(PlayError::Aborted),
        _ => check(shared, epoch),
    }
}

/// Album starten und an Kapitel/Stelle bringen.
fn run_play(shared: &Shared, epoch: u64, req: PlayRequest) -> Result<(), PlayError> {
    let uri = req.context_uri.clone();
    activate(shared, epoch)?;
    if shared.lock().repeat == "track" {
        option(shared, epoch, "set_repeat_track", false)?;
    }
    let seen = shared.lock().named_snapshots;
    let first = req.tracks.first().map(|t| t.uri.clone());
    shared.command_for(epoch, "play", json!({"uri": uri}))?;
    // Auf einen Schnappschuss warten, den dieser Auftrag ausgelöst hat: nach
    // der Antwort auf `play`, oder schon vorher mit dem ersten Kapitel. Was
    // davor kam (nach einem Neustart von Soloist das alte Album, nach einem
    // abgebrochenen Auftrag dessen Kapitel), zählt nicht.
    let started = shared.wait_for(shared.cfg.switch_timeout, |s| {
        s.epoch != epoch
            || (s.named_snapshots > seen
                && (s.named_snapshots > s.play_reply_at
                    || (first.is_some() && s.item_uri == first))
                && s.playing_context(&uri)
                && (s.status == "playing" || s.status == "buffering"))
    });
    check(shared, epoch)?;
    if !started {
        return Err(PlayError::Failed("Album startet nicht".into()));
    }
    // Wiederholung des Albums: kein Weiterspielen mit Vorschlägen, und
    // rückwärts vorspulen wird möglich
    if shared.lock().repeat != "context" {
        option(shared, epoch, "set_repeat_track", false)?;
        option(shared, epoch, "set_repeat_context", true)?;
    }
    // Reihenfolge: aus der Bibliothek, sonst aus der Warteschlange lernen
    let mut order: Vec<String> = req.tracks.iter().map(|t| t.uri.clone()).collect();
    if order.is_empty() {
        let current = shared.lock().item_uri.clone();
        if let (Some(cur), Some(up)) = (current, shared.upcoming(epoch)?) {
            order = one_round(&cur, &up);
            log::info!("Soloist: Reihenfolge gelernt ({} Kapitel)", order.len());
        }
    }
    {
        let mut st = shared.lock();
        if st.epoch != epoch {
            return Err(PlayError::Aborted);
        }
        st.order = order.clone();
    }
    if req.track_index > 0 {
        match order.get(req.track_index) {
            Some(target) => {
                if !skip_to(shared, epoch, &uri, target)? {
                    // Kapitel nicht (mehr) im Album: am Anfang bleiben, die
                    // gespeicherte Stelle gehört nicht zu diesem Kapitel
                    return Ok(());
                }
            }
            None => {
                log::warn!("Soloist: Kapitel {} unbekannt", req.track_index + 1);
                return Ok(());
            }
        }
    }
    if req.position_ms > 0 {
        seek_when_playing(shared, epoch, req.position_ms)?;
    }
    Ok(())
}

fn seek_when_playing(shared: &Shared, epoch: u64, position_ms: u64) -> Result<(), PlayError> {
    // Ein seek wird abgelehnt, solange das Kapitel noch geöffnet wird
    shared.wait_for(Duration::from_secs(5), |s| {
        s.status == "playing" || s.epoch != epoch
    });
    check(shared, epoch)?;
    if !shared.lock().is_active {
        return Err(PlayError::Lost);
    }
    shared.command_for(epoch, "seek", json!({"position_ms": position_ms}))
}

/// Innerhalb des laufenden Albums zu `target` vorspulen. Ok(false): Kapitel
/// nicht im Album (bleibt, wo es ist). Ist die Warteschlange nicht lesbar
/// oder kommt das Kapitel nicht an, ist der Auftrag gescheitert (nicht still
/// am Anfang weiterspielen: sonst überschriebe der Hörstand die gespeicherte
/// Stelle mit Kapitel 1).
fn skip_to(shared: &Shared, epoch: u64, uri: &str, target: &str) -> Result<bool, PlayError> {
    let cfg = &shared.cfg;
    for _ in 0..cfg.skip_rounds {
        check(shared, epoch)?;
        let current = shared.lock().item_uri.clone();
        if current.as_deref() == Some(target) {
            return Ok(true);
        }
        let Some(upcoming) = shared.upcoming(epoch)? else {
            log::warn!("Soloist: Warteschlange nicht lesbar");
            return Err(PlayError::Failed("Warteschlange nicht lesbar".into()));
        };
        let cur_in = current.as_ref().is_some_and(|c| upcoming.contains(c));
        let (command, burst, checkpoint) =
            if let Some(i) = upcoming.iter().position(|u| u == target) {
                let forward = i + 1;
                let mut plan = (
                    "skip_next",
                    forward.min(cfg.skip_burst),
                    upcoming[forward.min(cfg.skip_burst) - 1].clone(),
                );
                let repeating = shared.lock().repeat == "context";
                if repeating
                    && cur_in
                    && let Some(cur) = &current
                {
                    // Wo das aktuelle Kapitel wiederkommt, ist das Album zu Ende
                    let length = upcoming.iter().position(|u| u == cur).unwrap_or(0) + 1;
                    let backward = length.saturating_sub(forward);
                    if backward > 0 && backward < forward {
                        let mut round = vec![cur.clone()];
                        round.extend(upcoming[..length - 1].iter().cloned());
                        let b = backward.min(cfg.skip_burst);
                        plan = ("skip_prev", b, round[length - b].clone());
                    }
                }
                plan
            } else if !cur_in && upcoming.len() >= QUEUE_CAP - 5 {
                // Langes Hörbuch: Ziel jenseits der sichtbaren Warteschlange
                let b = upcoming.len().min(cfg.skip_burst);
                ("skip_next", b, upcoming[b - 1].clone())
            } else {
                log::warn!("Soloist: Kapitel {target} kommt in {uri} nicht vor");
                return Ok(false);
            };
        log::info!("Soloist: {command} ×{burst} Richtung {target}");
        for _ in 0..burst {
            // Nie vorspulen, wenn nicht unser Album auf diesem Gerät läuft
            if !shared.lock().playing_context(uri) {
                return Err(PlayError::Lost);
            }
            // nie nach einem neuen Auftrag (Epoche unter demselben Lock)
            shared.send_for(epoch, command, json!({}))?;
        }
        let wait = cfg.skip_timeout + cfg.skip_each * burst as u32;
        let landed = shared.wait_for(wait, |s| {
            s.item_uri.as_deref() == Some(checkpoint.as_str()) || s.epoch != epoch
        });
        check(shared, epoch)?;
        if !shared.lock().playing_context(uri) {
            return Err(PlayError::Lost);
        }
        if !landed {
            log::warn!("Soloist: Schub nicht angekommen, lese Warteschlange neu");
        }
    }
    if shared.lock().item_uri.as_deref() == Some(target) {
        Ok(true)
    } else {
        Err(PlayError::Failed("Kapitel nicht erreicht".into()))
    }
}

impl MusicSource for SoloistSource {
    fn kind(&self) -> &'static str {
        "soloist"
    }

    fn load(&mut self, req: PlayRequest) {
        {
            let mut st = self.shared.lock();
            // Alter Ton sofort aus (Cassetto schaltet zusätzlich den Ausgang stumm)
            st.pause_if_playing_here();
            st.order = req.tracks.iter().map(|t| t.uri.clone()).collect();
            st.target = Some((req.track_index, req.position_ms));
            st.req = Some(req.clone());
        }
        log::info!(
            "Soloist: lade {} ab Kapitel {} bei {} s",
            req.context_uri,
            req.track_index + 1,
            req.position_ms / 1000
        );
        self.start_worker("Start", Duration::ZERO, move |s, e| run_play(s, e, req));
    }

    fn adopt(&mut self, req: PlayRequest) {
        let mut st = self.shared.lock();
        if st.positioning || st.req.is_some() {
            return;
        }
        st.order = req.tracks.iter().map(|t| t.uri.clone()).collect();
        st.req = Some(req);
        st.target = None;
        st.last_index = None;
        st.ended = false;
        st.failed = None;
        st.abandoned = false;
        st.keep_paused_until = None;
        st.adopt_pending = true;
        st.adopt_asked = 0;
    }

    fn pause(&mut self) {
        let positioning = {
            let mut st = self.shared.lock();
            let p = st.positioning;
            if p {
                // Pause während des Vorspulens gibt den Start auf
                st.end_job();
                st.abandoned = true;
                st.guard_late_start(self.shared.cfg.late_start_guard);
                if st.is_active {
                    st.send(command_msg("pause", json!({})));
                }
            }
            p
        };
        self.shared.changed.notify_all();
        if !positioning {
            let _ = self.shared.transport("pause", json!({}));
        }
    }

    fn resume(&mut self) {
        let (reload, req) = {
            let st = self.shared.lock();
            let ours = st
                .req
                .as_ref()
                .is_some_and(|r| st.playing_context(&r.context_uri));
            (st.abandoned || st.ended || !ours, st.req.clone())
        };
        if reload {
            if let Some(mut req) = req {
                let st = self.shared.lock();
                // dort weiter, wo zuletzt gemeldet
                if let Some(i) = st.last_index {
                    req.track_index = i;
                    req.position_ms = if st.ended { 0 } else { st.position_ms() };
                }
                if st.ended {
                    req.track_index = 0;
                }
                drop(st);
                self.load(req);
            }
            return;
        }
        let _ = self.shared.transport("play", json!({}));
    }

    fn seek(&mut self, track_index: usize, position_ms: u64) {
        let (current, target, uri, positioning) = {
            let st = self.shared.lock();
            let current = st
                .item_uri
                .as_ref()
                .and_then(|i| st.order.iter().position(|u| u == i));
            (
                current,
                st.order.get(track_index).cloned(),
                st.req.as_ref().map(|r| r.context_uri.clone()),
                st.positioning,
            )
        };
        if current == Some(track_index) && !positioning {
            {
                // Springen nach dem Ende: die Folge läuft wieder
                let mut st = self.shared.lock();
                st.ended = false;
                st.last_index = Some(track_index);
            }
            let _ = self
                .shared
                .transport("seek", json!({"position_ms": position_ms}));
            return;
        }
        let (Some(target), Some(uri)) = (target, uri) else {
            return;
        };
        self.shared.lock().target = Some((track_index, position_ms));
        let settle = self.shared.cfg.step_settle;
        self.start_worker("Sprung", settle, move |s, e| {
            if skip_to(s, e, &uri, &target)? && position_ms > 0 {
                seek_when_playing(s, e, position_ms)?;
            }
            Ok(())
        });
    }

    fn stop(&mut self) {
        let mut st = self.shared.lock();
        st.end_job();
        st.req = None;
        st.adopt_pending = false;
        st.keep_paused_until = None;
        st.pause_if_playing_here();
        drop(st);
        self.shared.changed.notify_all();
    }

    fn shutdown(&mut self) {
        // Nicht auf die Antwort warten: das Beenden hat ein Zeitlimit. Der
        // Verbindungs-Thread schickt noch Ausstehendes, bevor er endet.
        let mut st = self.shared.lock();
        let was_positioning = st.positioning;
        st.end_job();
        if st.is_active
            && (was_positioning || matches!(st.status.as_str(), "playing" | "buffering"))
        {
            st.send(command_msg("pause", json!({})));
        }
        drop(st);
        self.shared.changed.notify_all();
    }

    fn status(&mut self) -> SourceStatus {
        let cfg = &self.shared.cfg;
        let mut st = self.shared.lock();
        // hängendes "buffering": vollen Zustand anfordern
        if st.status == "buffering"
            && st
                .status_since
                .is_some_and(|t| t.elapsed() >= cfg.buffering_recheck)
            && st
                .last_recheck
                .is_none_or(|t| t.elapsed() >= cfg.buffering_recheck)
        {
            st.last_recheck = Some(Instant::now());
            log::info!("Soloist: immer noch buffering, frage den Zustand ab");
            st.send(command_msg("get_state", json!({})));
        }
        let unavailable = |p| SourceStatus {
            pending: false,
            state: SourceState::Unavailable,
            track_index: 0,
            position_ms: 0,
            problem: Some(p),
            hold_mute: false,
        };
        if !st.socket_open {
            return unavailable(SourceProblem::Unreachable);
        }
        if !st.logged_in {
            return unavailable(SourceProblem::NotLoggedIn);
        }
        let Some(req) = st.req.clone() else {
            return SourceStatus::idle();
        };
        // Start/Sprung dauert zu lange: aufgeben (wie `_POSITIONING_MAX`)
        if st.positioning
            && st
                .positioning_since
                .is_some_and(|t| t.elapsed() >= cfg.positioning_max)
        {
            log::warn!(
                "Soloist: Start/Sprung nach {} s nicht fertig, gebe auf",
                cfg.positioning_max.as_secs()
            );
            st.end_job();
            st.failed = Some(SourceProblem::Failed("dauert zu lange".into()));
            st.guard_late_start(cfg.late_start_guard);
            st.pause_if_playing_here();
            self.shared.changed.notify_all();
        }
        // Start aufgegeben (Pause während des Ladens) oder gescheitert, und
        // Spotify startet unsere Folge trotzdem noch (`play` war schon
        // unterwegs, Übernehmen dauert bis ~12 s): wieder anhalten, und der
        // Ausgang bleibt stumm, bis Spotify wirklich angehalten hat.
        let mut hold_mute = false;
        if (st.abandoned || st.failed.is_some())
            && let Some(until) = st.keep_paused_until
            && st.is_active
            && st.context_uri.as_deref() == Some(req.context_uri.as_str())
            && matches!(st.status.as_str(), "playing" | "buffering")
        {
            if Instant::now() < until {
                hold_mute = true;
                if st
                    .last_repause
                    .is_none_or(|t| t.elapsed() >= cfg.repause_every)
                {
                    log::info!(
                        "Soloist: aufgegebener Start läuft doch an ({}), halte an",
                        st.status
                    );
                    st.last_repause = Some(Instant::now());
                    st.send(command_msg("pause", json!({})));
                }
            } else {
                // Lange danach: von außen bewusst fortgesetzt (Spotify-App)
                log::info!("Soloist: Folge von außen fortgesetzt, übernehme");
                st.abandoned = false;
                st.failed = None;
                st.keep_paused_until = None;
            }
        }
        if let Some(p) = st.failed.clone() {
            return SourceStatus {
                pending: false,
                hold_mute,
                ..unavailable(p)
            };
        }
        // Nach dem Start: was auf diesem Gerät noch läuft, wird angehalten;
        // ist es die bereitgelegte Folge, übernimmt der Player ihren Stand.
        if st.adopt_pending {
            if st.adopt_asked != st.connects {
                st.adopt_asked = st.connects;
                st.adopt_seen = st.snapshots;
                st.send(command_msg("get_state", json!({})));
            } else if st.snapshots > st.adopt_seen {
                st.adopt_pending = false;
                if st.pause_if_playing_here() {
                    log::info!(
                        "Soloist: beim Start lief schon {:?}, angehalten",
                        st.context_uri
                    );
                    st.set_status(Some("paused"));
                }
            }
            if st.adopt_pending {
                // noch unbestätigt: kann gleich als spielend gemeldet werden
                return SourceStatus {
                    pending: true,
                    ..SourceStatus::idle()
                };
            }
        }
        let (ti, tp) = st.target.unwrap_or((req.track_index, req.position_ms));
        if st.positioning {
            return SourceStatus {
                pending: false,
                state: SourceState::Loading,
                track_index: ti,
                position_ms: tp,
                problem: None,
                hold_mute: false,
            };
        }
        if !st.is_active {
            return SourceStatus {
                pending: false,
                state: SourceState::Idle,
                track_index: st.last_index.unwrap_or(ti),
                position_ms: 0,
                problem: Some(SourceProblem::OtherDevice),
                hold_mute: false,
            };
        }
        if st.abandoned {
            return SourceStatus {
                pending: false,
                state: SourceState::Paused,
                track_index: ti,
                position_ms: tp,
                problem: None,
                hold_mute,
            };
        }
        if st.context_uri.as_deref() != Some(req.context_uri.as_str()) {
            return SourceStatus {
                pending: false,
                state: SourceState::Idle,
                track_index: ti,
                position_ms: 0,
                problem: None,
                hold_mute: false,
            };
        }
        let index = st
            .item_uri
            .as_ref()
            .and_then(|i| st.order.iter().position(|u| u == i))
            .or(st.last_index)
            .unwrap_or(0);
        let last = st.order.len().saturating_sub(1);
        let position = if st.item_duration > 0 {
            st.position_ms().min(st.item_duration)
        } else {
            st.position_ms()
        };
        // Ende der Folge: letztes Kapitel kurz vor Schluss, oder Spotify ist
        // (Wiederholung) schon wieder bei Kapitel 1
        if !st.ended && !st.order.is_empty() {
            let near_end = index == last
                && st.item_duration > 0
                && ((st.status == "playing" && position + END_MARGIN_MS >= st.item_duration)
                    || (st.status == "buffering"
                        && position + END_BUFFERING_MARGIN_MS >= st.item_duration));
            let wrapped = st.last_index == Some(last) && index == 0 && last > 0;
            if near_end || wrapped {
                log::info!("Soloist: Ende der Folge erreicht, halte an");
                st.ended = true;
                st.send(command_msg("pause", json!({})));
            }
        }
        if st.ended {
            return SourceStatus {
                pending: false,
                state: SourceState::Ended,
                track_index: last,
                position_ms: 0,
                problem: None,
                hold_mute: false,
            };
        }
        st.last_index = Some(index);
        let state = match st.status.as_str() {
            "playing" => SourceState::Playing,
            "paused" => SourceState::Paused,
            "buffering" => SourceState::Loading,
            _ => SourceState::Idle,
        };
        SourceStatus {
            pending: false,
            state,
            track_index: index,
            position_ms: position,
            problem: None,
            hold_mute: false,
        }
    }
}

type Ws = WebSocket<TcpStream>;

/// Verbinden mit Zeitlimit für TCP und Handshake (`tungstenite::connect`
/// hat keins: ein Dienst, der annimmt, aber nicht antwortet, hielte den
/// Thread sonst beliebig lange fest).
fn connect(url: &str, timeout: Duration) -> Result<Ws, String> {
    let rest = url
        .strip_prefix("ws://")
        .ok_or_else(|| format!("nur ws:// unterstützt: {url}"))?;
    let host_port = rest.split('/').next().unwrap_or(rest);
    let host_port = if host_port
        .rsplit_once(':')
        .is_some_and(|(_, p)| p.parse::<u16>().is_ok())
    {
        host_port.to_string()
    } else {
        format!("{host_port}:80")
    };
    let addrs: Vec<SocketAddr> = host_port
        .to_socket_addrs()
        .map_err(|e| format!("{host_port}: {e}"))?
        .collect();
    let mut last_err = format!("{host_port}: keine Adresse");
    let mut stream = None;
    for a in addrs {
        match TcpStream::connect_timeout(&a, timeout) {
            Ok(s) => {
                stream = Some(s);
                break;
            }
            Err(e) => last_err = e.to_string(),
        }
    }
    let stream = stream.ok_or(last_err)?;
    // Zeitlimit für den Handshake; Schreiben bleibt danach begrenzt
    stream
        .set_read_timeout(Some(timeout))
        .and_then(|()| stream.set_write_timeout(Some(timeout)))
        .map_err(|e| e.to_string())?;
    let _ = stream.set_nodelay(true);
    let (ws, _resp) = tungstenite::client(url, stream).map_err(|e| format!("Handshake: {e}"))?;
    // Kurzes Lese-Timeout: derselbe Thread schickt auch die Befehle
    ws.get_ref()
        .set_read_timeout(Some(Duration::from_millis(20)))
        .map_err(|e| e.to_string())?;
    Ok(ws)
}

fn io_loop(shared: Arc<Shared>) {
    run_io(&shared);
    shared.lock().io_done = true;
    shared.changed.notify_all();
}

/// Pause zwischen Verbindungsversuchen; endet sofort beim Beenden.
fn reconnect_pause(shared: &Shared) {
    let running = &shared.running;
    shared.wait_for(shared.cfg.reconnect_delay, |_| {
        !running.load(Ordering::SeqCst)
    });
}

fn run_io(shared: &Shared) {
    let mut logged_failure = false;
    while shared.running.load(Ordering::SeqCst) {
        let mut ws = match connect(&shared.cfg.url, shared.cfg.connect_timeout) {
            Ok(ws) => ws,
            Err(e) => {
                if !logged_failure {
                    log::warn!("Soloist nicht erreichbar ({}): {e}", shared.cfg.url);
                    logged_failure = true;
                }
                reconnect_pause(shared);
                continue;
            }
        };
        logged_failure = false;
        let (tx, rx) = mpsc::channel::<Message>();
        {
            let mut st = shared.lock();
            st.socket_open = true;
            st.connects += 1;
            st.out = Some(tx);
            if st.connects > 1 {
                log::info!("Soloist: wieder verbunden");
            } else {
                log::info!("Soloist: verbunden");
            }
        }
        shared.changed.notify_all();
        run_connection(shared, &mut ws, &rx);
        let _ = ws.close(None);
        let _ = ws.flush();
        {
            let mut st = shared.lock();
            if st.socket_open {
                log::warn!("Soloist: Verbindung getrennt");
            }
            st.socket_open = false;
            st.out = None;
            st.reply = None;
        }
        shared.changed.notify_all();
        if shared.running.load(Ordering::SeqCst) {
            reconnect_pause(shared);
        }
    }
}

fn run_connection(shared: &Shared, ws: &mut Ws, rx: &mpsc::Receiver<Message>) {
    let cfg = &shared.cfg;
    let mut last_rx = Instant::now();
    let mut ping_sent: Option<Instant> = None;
    let mut backlog: VecDeque<Message> = VecDeque::new();
    while shared.running.load(Ordering::SeqCst) {
        while let Ok(m) = rx.try_recv() {
            backlog.push_back(m);
        }
        while let Some(m) = backlog.pop_front() {
            if let Err(e) = ws.send(m) {
                log::debug!("Soloist senden: {e}");
                return;
            }
        }
        match ws.read() {
            Ok(Message::Text(t)) => {
                last_rx = Instant::now();
                ping_sent = None;
                match serde_json::from_str::<Value>(t.as_str()) {
                    Ok(v) => shared.handle_event(&v),
                    Err(e) => log::warn!("Soloist: unlesbare Nachricht: {e}"),
                }
            }
            Ok(Message::Close(_)) => return,
            Ok(_) => {
                last_rx = Instant::now();
                ping_sent = None;
            }
            Err(tungstenite::Error::Io(e))
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            Err(e) => {
                log::debug!("Soloist lesen: {e}");
                return;
            }
        }
        // Zustand wird nur geschoben: ein hängender Dienst fiele sonst nicht auf
        match ping_sent {
            None if last_rx.elapsed() >= cfg.ping_interval => {
                if ws.send(Message::Ping(Vec::new().into())).is_err() {
                    return;
                }
                ping_sent = Some(Instant::now());
            }
            Some(t) if t.elapsed() >= cfg.ping_timeout => {
                log::warn!("Soloist antwortet nicht auf Ping, verbinde neu");
                return;
            }
            _ => {}
        }
    }
    // Beenden: Ausstehendes (z. B. die Pause beim Herunterfahren) noch senden
    while let Ok(m) = rx.try_recv() {
        backlog.push_back(m);
    }
    for m in backlog {
        if ws.send(m).is_err() {
            break;
        }
    }
}
