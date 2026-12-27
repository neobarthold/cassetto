//! Nachtlichter: die Karte „Nachtlicht“ der Eltern-App und die Gegenstelle der
//! Lampen. Beides gibt es nur mit [`crate::WebConfig::lamps`], sonst antwortet
//! jeder Pfad hier mit 404.
//!
//! **Eltern-App** (`/api/lamps`, Token wie überall): Lampen auflisten, mit dem
//! Code von der Rückseite hinzufügen, einstellen, von Hand schalten, entfernen.
//!
//! **Lampen** (`/api/lamp/…`, ohne Token): Sie weisen sich mit ihrem eigenen
//! Schlüssel aus ([`cassetto_light::link`]) und kommen nur an ihren Plan, nie an
//! Bibliothek oder Einstellungen. Wie jede schreibende Anfrage brauchen auch sie
//! den passenden `Origin`.
//!
//! - `POST /api/lamp/hello`: koppeln. Der Cassetto merkt sich dabei nichts, hier
//!   ändert eine fremde Anfrage also nichts. Erst mit der ersten unterschriebenen
//!   Frage kommt der neue Schlüssel in die Datenbank. Schickt jemand eine
//!   mitgeschnittene alte noch einmal, verdrängt er ihn höchstens kurz: Die echte
//!   Lampe weist sich aus, bis der Schlüssel fest ist.
//! - `POST /api/lamp/sync`: „Hat sich etwas geändert?“ Der Cassetto antwortet
//!   sofort mit einem neuen Plan oder wartet bis zu 25 s darauf. Die nächste Frage
//!   bestätigt ihn. Der Plan entsteht erst hier, aus den Aufstehzeiten in der
//!   Datenbank: Auch „Heute aus“ am Gerät kommt so bei der Lampe an.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::Notify;

use cassetto_library::lamp::{self, Inputs, LampSettings, Timeline};
use cassetto_library::lamps::{LAMPS_MAX, StoredLamp};
use cassetto_library::settings::{WakeSettings, format_hm, parse_hm};
use cassetto_library::wake;
use cassetto_library::{Error as LibError, Library, light};
use cassetto_light::link::{
    Code, Hello, Key, LAMP_HEADER, MAC_HEADER, Reply, Report, Sync, WAIT_MAX_S, Welcome,
};
use cassetto_light::plan::{Kind, Plan, Step};
use cassetto_light::radio::{HELLO_PATH, SYNC_PATH};

use crate::api::{ApiError, ApiResult, LookBody, Paired, S};
use crate::{Shared, lock, pairing};

/// Ohne Meldung so lange noch „verbunden“ (die Lampe fragt spätestens alle 25 s)
const ONLINE: Duration = Duration::from_secs(WAIT_MAX_S as u64 + 15);
/// Änderungen am Gerät selbst sieht der Server so schnell
const LOOK_EVERY: Duration = Duration::from_secs(2);
const NAME_MAX: usize = 30;

/// Uhr in Weltzeit; `None`: nicht sicher
pub type LampClock = Arc<dyn Fn() -> Option<f64> + Send + std::marker::Sync>;

/// Was der Server nur im Speicher über die Lampen weiß
#[derive(Default)]
pub struct Live {
    lamps: Mutex<HashMap<i64, LiveLamp>>,
    changed: Notify,
}

#[derive(Default)]
struct LiveLamp {
    seen: Option<Instant>,
    report: Report,
    /// gilt für die nächste Frage
    ticket: String,
}

impl Live {
    fn with<T>(&self, id: i64, f: impl FnOnce(&mut LiveLamp) -> T) -> T {
        f(lock(&self.lamps).entry(id).or_default())
    }

    /// Nummern werden wieder vergeben: nichts für die nächste Lampe liegen lassen
    fn drop(&self, id: i64) {
        lock(&self.lamps).remove(&id);
    }

    fn online(&self, id: i64) -> bool {
        self.with(id, |l| l.seen.is_some_and(|t| t.elapsed() < ONLINE))
    }
}

pub(crate) fn routes() -> Router<Arc<Shared>> {
    Router::new()
        .route("/api/lamps", get(list).post(add))
        .route("/api/lamps/{id}", patch(change).delete(remove))
        .route("/api/lamps/{id}/switch", post(switch))
        .route(HELLO_PATH, post(hello))
        .route(SYNC_PATH, post(sync))
}

impl Shared {
    /// Weltzeit für den Plan; `None`: Uhrzeit nicht sicher
    fn lamp_now(&self) -> Option<f64> {
        match self.lamp_clock.get() {
            Some(c) => c(),
            None if wake::time_synced() => wake::now_unix(),
            None => None,
        }
    }

    /// Uhr der Nachtlichter ersetzen (Tests).
    pub fn set_lamp_clock(&self, clock: LampClock) {
        let _ = self.lamp_clock.set(clock);
    }

    /// Aufstehzeiten oder Lampen geändert: wartende Lampen sofort bedienen.
    pub fn lamps_changed(&self) {
        self.lamps.changed.notify_waiters();
    }
}

fn inputs<'a>(wake: &'a WakeSettings, l: &'a StoredLamp) -> Inputs<'a> {
    Inputs {
        wake,
        lamp: &l.settings,
        manual: l.manual,
        no_own: l.no_own,
    }
}

/// Was jetzt gilt, auch in `l` ([`lamp::settle`]). `None`: Zeitzone unbekannt.
fn settle(l: &mut StoredLamp, wake: &WakeSettings, now: i64) -> Option<Timeline> {
    let mut i = inputs(wake, l);
    let t = lamp::settle(&wake::local_at, now, &mut i, l.plan.as_ref())?;
    (l.manual, l.no_own) = (i.manual, i.no_own);
    Some(t)
}

fn random_hex() -> Result<String, ApiError> {
    pairing::new_token().ok_or_else(|| {
        ApiError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "random",
            "Zufallsgenerator nicht verfügbar",
        )
    })
}

// ---------------------------------------------------------------- Lampen

/// Lampe unbekannt oder falsch unterschrieben. Die Lampe glaubt das nicht (keine
/// Unterschrift) und bleibt bei ihrem Plan.
fn stranger(status: StatusCode) -> ApiError {
    ApiError::new(status, "unknown", "Unbekanntes Nachtlicht")
}

async fn hello(State(s): S, Json(h): Json<Hello>) -> ApiResult<Json<Welcome>> {
    let lamp = s.db().lamp_by_code(&h.lamp)?.filter(|l| !l.removed);
    let Some(code) = lamp.and_then(|l| l.code) else {
        return Err(stranger(StatusCode::NOT_FOUND));
    };
    let nonce = random_hex()?;
    let proof = code.proof(&h, &nonce);
    Ok(Json(Welcome { nonce, proof }))
}

/// Welcher Schlüssel hat unterschrieben?
#[derive(Clone, Copy, PartialEq)]
enum Signed {
    Current,
    /// neu gekoppelt, aber noch nicht bestätigt
    New,
    /// aus dem Code gerechnet: erste Frage nach dem Koppeln, oder eine fremde
    /// Wiederholung hat den vorgemerkten Schlüssel verdrängt
    Fresh,
}

fn signer(l: &StoredLamp, q: &Sync, body: &[u8], mac: &str) -> Option<(Signed, Key)> {
    let fresh = q.pair.as_ref().zip(l.code.as_ref()).map(|(p, code)| {
        let hello = Hello {
            lamp: l.lamp.clone(),
            nonce: p.lamp.clone(),
        };
        code.key(&hello, &p.cassetto)
    });
    [
        (Signed::Current, l.key.clone()),
        (Signed::New, l.new_key.clone()),
        (Signed::Fresh, fresh),
    ]
    .into_iter()
    .find_map(|(which, k)| k.filter(|k| k.sync_is(body, mac)).map(|k| (which, k)))
}

fn signed(key: &Key, nonce: &str, reply: &Reply) -> Response {
    let body = serde_json::to_vec(reply).unwrap_or_default();
    let mac = key.sign_reply(nonce, &body);
    (
        [
            (header::CONTENT_TYPE.as_str(), "application/json"),
            (MAC_HEADER, mac.as_str()),
        ],
        body,
    )
        .into_response()
}

async fn sync(State(s): S, headers: HeaderMap, body: Bytes) -> Result<Response, ApiError> {
    let text = |name: &str| headers.get(name).and_then(|v| v.to_str().ok());
    let (Some(name), Some(mac)) = (text(LAMP_HEADER), text(MAC_HEADER)) else {
        return Err(stranger(StatusCode::UNAUTHORIZED));
    };
    let lamp = s
        .db()
        .lamp_by_code(name)?
        .ok_or_else(|| stranger(StatusCode::NOT_FOUND))?;
    let q: Sync =
        serde_json::from_slice(&body).map_err(|e| ApiError::bad(format!("Nachtlicht: {e}")))?;
    let (which, key) =
        signer(&lamp, &q, &body, mac).ok_or_else(|| stranger(StatusCode::UNAUTHORIZED))?;
    // Nur mit dem Ticket der letzten Antwort ist die Frage sicher neu und nicht
    // mitgeschnitten. Nach dem Einschalten hat die Lampe keins, dann holt sie es
    // hiermit und fragt gleich noch einmal.
    // Eine alte Frage verbraucht das Ticket nicht, sonst könnte jemand mit
    // Wiederholungen die echte Lampe aussperren.
    let new = random_hex()?;
    let (fresh, next) = s.lamps.with(lamp.id, |l| {
        let fresh = !l.ticket.is_empty() && l.ticket == q.ticket;
        if fresh || l.ticket.is_empty() {
            l.ticket = new;
        }
        (fresh, l.ticket.clone())
    });
    let reply = |plan: Option<Plan>, forget: bool| {
        let r = Reply {
            ticket: next.clone(),
            now: s.lamp_now(),
            plan,
            forget,
        };
        signed(&key, &q.nonce, &r)
    };
    if q.forgotten {
        // Auch ohne gültiges Ticket: Der Schlüssel ist dann ohnehin tot
        if lamp.removed {
            s.db().drop_lamp(lamp.id)?;
            s.lamps.drop(lamp.id);
            log::info!("Nachtlicht {} hat alles vergessen", lamp.lamp);
        }
        return Ok(reply(None, true));
    }
    match which {
        // Das Ticket kennt sie aus der vorigen Antwort, und vor jeder weiteren
        // Frage hat sie den Schlüssel gespeichert
        Signed::New | Signed::Fresh if fresh => {
            s.db().confirm_lamp_key(lamp.id, &key)?;
            log::info!("Nachtlicht {} gekoppelt", lamp.lamp);
        }
        Signed::Fresh => s.db().offer_lamp_key(lamp.id, &key)?,
        Signed::Current if fresh && lamp.code.is_some() => {
            // nur aufräumen: Daran soll keine Antwort scheitern
            if let Err(e) = s.db().forget_lamp_code(lamp.id) {
                log::debug!("Nachtlicht {}: {e}", lamp.lamp);
            }
        }
        _ => {}
    }
    if fresh {
        note(&s, &lamp, &q);
    }
    let started = Instant::now();
    let wait = Duration::from_secs(if fresh { q.wait.min(WAIT_MAX_S) } else { 0 }.into());
    loop {
        // vorher anmelden, sonst ginge eine Änderung während des Rechnens unter
        let changed = s.lamps.changed.notified();
        {
            let db = s.db();
            let Some(l) = db.lamp_by_code(name)? else {
                return Err(stranger(StatusCode::NOT_FOUND));
            };
            if l.removed {
                return Ok(reply(None, true));
            }
            // vor dem Bestätigen gilt noch die alte Zählung
            let confirmed = which == Signed::Current || l.key.as_ref() == Some(&key);
            if let Some(now) = s.lamp_now().filter(|_| confirmed) {
                match current_plan(&db, l, q.revision, now) {
                    Ok(None) => {}
                    Ok(Some(p)) => return Ok(reply(Some(p), false)),
                    // Datenbank gerade nur lesbar: Die Uhrzeit bekommt sie
                    // trotzdem und bleibt bei ihrem Plan
                    Err(e) => log::debug!("Nachtlicht {}: {e}", lamp.lamp),
                }
            }
        }
        let left = wait.saturating_sub(started.elapsed());
        if left.is_zero() {
            return Ok(reply(None, false));
        }
        tokio::select! {
            () = changed => {}
            () = tokio::time::sleep(left.min(LOOK_EVERY)) => {}
        }
    }
}

/// Meldung und Bestätigung einer sicher neuen Frage festhalten.
fn note(s: &Shared, l: &StoredLamp, q: &Sync) {
    s.lamps.with(l.id, |live| {
        live.seen = Some(Instant::now());
        live.report = q.report.clone();
    });
    if let Some(p) = &l.plan
        && q.revision == p.revision
        && l.confirmed != p.revision
        && let Err(e) = s.db().confirm_lamp_plan(l.id, p, &l.signature)
    {
        log::debug!("Nachtlicht {}: {e}", l.lamp);
    }
}

/// Plan für die Lampe, `None`: Sie hat ihn schon (`has`).
fn current_plan(
    db: &Library,
    mut l: StoredLamp,
    has: u64,
    now: f64,
) -> Result<Option<Plan>, LibError> {
    let wake = db.settings()?.wake;
    let t = now as i64;
    if let Some(p) = &l.plan
        && l.signature == inputs(&wake, &l).signature()
        && lamp::is_fresh(p, t)
        // höher als hier bekannt: Datenbank zurückgespielt, neue Nummer nötig
        && has <= p.revision
    {
        return Ok((has != p.revision).then(|| p.clone()));
    }
    let kept = (l.manual, l.no_own);
    let Some(line) = settle(&mut l, &wake, t) else {
        return Ok(None);
    };
    if kept != (l.manual, l.no_own) {
        db.save_lamp(&l)?;
    }
    let last = l.revision.max(has.min(i64::MAX as u64 - 1));
    let plan = lamp::plan(last + 1, t, line.steps);
    db.save_lamp_plan(l.id, &plan, &inputs(&wake, &l).signature())?;
    log::debug!("Nachtlicht {}: neuer Plan {}", l.lamp, plan.revision);
    Ok(Some(plan))
}

// ---------------------------------------------------------------- Eltern-App

fn clock_text(unix: i64) -> String {
    wake::local_at(unix).map_or_else(String::new, |l| wake::hm(l.minute()))
}

/// Was die Lampe laut Plan zeigt, als Satz
fn now_text(t: &Timeline, now: i64) -> String {
    let end = |from: &[Step]| {
        from.first().map(|s| {
            let day = wake::local_at(s.at).map(|l| wake::day_label(l.date));
            match day {
                // sonst klänge „bis 19:30“ nach heute
                Some(d) if s.at - now > 20 * 3600 => format!("{d} {}", clock_text(s.at)),
                _ => clock_text(s.at),
            }
        })
    };
    let until = |what: &str, end: Option<String>| match end {
        Some(e) => format!("{what} bis {e}"),
        None => what.into(),
    };
    let next = end(&t.steps[1..]);
    match (t.manual, t.now().kind) {
        (Some(m), _) if m.on => until("Von Hand an", next),
        (Some(_), _) => until("Von Hand aus", next),
        (None, Kind::Red) => until("Rot", next),
        (None, Kind::Dark) => until("Dunkel", next),
        // der Übergang gehört zum Grün
        (None, Kind::Rise) => until(
            "Wird gerade grün, leuchtet",
            end(&t.steps[2.min(t.steps.len())..]),
        ),
        (None, Kind::Green) => until("Grün", next),
        (None, Kind::Own) => until("Eigenes Licht", next),
        (None, Kind::Off) => until("Aus", next),
    }
}

/// Störung, die die Lampe selbst meldet
fn problem(report: &Report) -> Option<&'static str> {
    match report.shows.as_str() {
        "zu_warm" => Some("Zu warm, deshalb aus. Bitte ausstecken und abkühlen lassen."),
        "fuehler" => Some("Der Temperaturfühler antwortet nicht, deshalb bleibt sie aus."),
        _ => None,
    }
}

fn day_time(unix: i64) -> String {
    wake::local_at(unix).map_or_else(String::new, |l| {
        format!("{} {} Uhr", wake::day_label(l.date), wake::hm(l.minute()))
    })
}

fn lamp_json(s: &Shared, l: &StoredLamp, wake_s: &WakeSettings) -> Value {
    let now = s.lamp_now();
    let line = now.and_then(|n| settle(&mut l.clone(), wake_s, n as i64));
    // eigenes Licht, das auch ohne „von Hand“ nie kommt
    let own_never = l.settings.own
        && now
            .and_then(|n| {
                let i = Inputs {
                    manual: None,
                    ..inputs(wake_s, l)
                };
                lamp::timeline(&wake::local_at, n as i64, &i)
            })
            .is_some_and(|t| t.steps.iter().all(|s| s.kind != Kind::Own));
    let online = s.lamps.online(l.id);
    let report = s.lamps.with(l.id, |x| x.report.clone());
    let signature = inputs(wake_s, l).signature();
    let state = if online && l.key.is_some() {
        "verbunden"
    } else if l.key.is_none() || l.code.is_some() {
        // neu oder noch einmal hinzugefügt
        "wartet"
    } else {
        "getrennt"
    };
    // gespeichert → übertragen → bestätigt
    let sync = if l.confirmed_signature == signature {
        "bestaetigt"
    } else if l.signature == signature {
        "uebertragen"
    } else {
        "gespeichert"
    };
    // ohne bestätigten oder mit abgelaufenem Plan bleibt sie dunkel
    let valid = l
        .confirmed_expires
        .filter(|e| now.is_none_or(|n| n < *e as f64));
    let sync_text = match (state, sync) {
        ("wartet", _) => "Wartet auf die Lampe. Jetzt einstecken, sie atmet dann weiß.".into(),
        (_, "bestaetigt") if online => "Alles auf der Lampe gespeichert.".into(),
        ("verbunden", "uebertragen") => "Übertragen, die Lampe hat noch nicht bestätigt.".into(),
        ("verbunden", _) => "Gespeichert, wird gleich übertragen.".into(),
        (_, sync) => {
            let what = if sync == "bestaetigt" {
                "Gerade nicht erreichbar."
            } else {
                "Nur am Cassetto gespeichert, die Lampe ist gerade nicht erreichbar."
            };
            match valid {
                Some(e) => format!(
                    "{what} Solange sie Strom hat, folgt sie ihrem letzten Plan bis {}.",
                    day_time(e)
                ),
                None => format!("{what} Sie bleibt dunkel, bis sie wieder da ist."),
            }
        }
    };
    let set = &l.settings;
    let colors: Vec<String> = set
        .look
        .colors
        .iter()
        .map(|c| light::format_color(*c))
        .collect();
    let to = line.as_ref().map(lamp::switch_to);
    let label = match (&line, to) {
        (Some(_), Some(Some(false))) => "Jetzt ausschalten",
        (Some(t), Some(Some(true))) if t.manual.is_some() => "Wieder einschalten",
        (Some(_), Some(Some(true))) => "Jetzt einschalten",
        (Some(_), _) => "Nachts bleibt es dunkel",
        (None, _) => "Erst mit sicherer Uhrzeit",
    };
    json!({
        "id": l.id,
        "name": l.name,
        "state": state,
        "sync": sync,
        "sync_text": sync_text,
        "problem": online.then(|| problem(&report)).flatten(),
        "now": line.as_ref().map(|t| t.now().kind),
        "now_text": line.as_ref().map_or_else(
            || "Uhrzeit noch nicht sicher".into(),
            |t| now_text(t, now.unwrap_or_default() as i64),
        ),
        "switch": to.flatten(),
        "switch_label": label,
        // Aufstehlicht am Cassetto aus: Rot und Grün kommen nicht
        "wake_enabled": wake_s.enabled,
        "follow": set.follow,
        "red": set.red,
        "night": format_hm(set.night),
        "own": set.own,
        // beginnt mitten in der Nacht, kommt also nie
        "own_never": own_never,
        "own_from": format_hm(set.own_from),
        "own_until": format_hm(set.own_until),
        "effect": set.look.effect.as_str(),
        "colors": colors,
        "level": set.look.level,
        "seconds": set.look.seconds,
    })
}

fn all_json(s: &Shared, db: &Library) -> Result<Value, LibError> {
    let wake = db.settings()?.wake;
    let lamps: Vec<Value> = db.lamps()?.iter().map(|l| lamp_json(s, l, &wake)).collect();
    Ok(json!({
        "lamps": lamps,
        "lamps_max": LAMPS_MAX,
        "colors_max": light::COLORS_MAX,
        "level_range": light::LEVEL_RANGE,
        "seconds_range": lamp::SECONDS_RANGE,
    }))
}

/// Antwort nach einer Änderung: Lampen bedienen, neue Liste zurück
fn done(s: &Shared) -> ApiResult {
    s.lamps_changed();
    Ok(Json(all_json(s, &s.db())?))
}

async fn list(State(s): S, _p: Paired) -> ApiResult {
    Ok(Json(all_json(&s, &s.db())?))
}

fn valid_name(name: &str) -> Result<String, ApiError> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > NAME_MAX {
        return Err(ApiError::bad(format!("Name: 1 bis {NAME_MAX} Zeichen")));
    }
    Ok(name.into())
}

#[derive(Deserialize)]
struct AddBody {
    code: String,
    name: String,
}

async fn add(State(s): S, _p: Paired, Json(b): Json<AddBody>) -> ApiResult {
    let name = valid_name(&b.name)?;
    let code = Code::parse(&b.code).ok_or_else(|| {
        ApiError::new(
            StatusCode::BAD_REQUEST,
            "code",
            "Der Code stimmt nicht. Er steht auf der Rückseite der Lampe und hat 16 Zeichen.",
        )
    })?;
    let id = {
        let db = s.db();
        let known = db.lamp_by_code(&code.lamp())?.is_some_and(|l| !l.removed);
        if !known && db.lamps()?.len() >= LAMPS_MAX {
            return Err(ApiError::bad(format!("Höchstens {LAMPS_MAX} Nachtlichter")));
        }
        db.add_lamp(&code, &name, cassetto_library::unix_now())?
    };
    // „verbunden“ zählt erst wieder ab jetzt
    s.lamps.drop(id);
    log::info!(
        "Nachtlicht {} hinzugefügt, wartet auf die Lampe",
        code.lamp()
    );
    s.lamps_changed();
    let mut r = all_json(&s, &s.db())?;
    r["added"] = id.into();
    Ok(Json(r))
}

#[derive(Deserialize)]
struct LampBody {
    name: Option<String>,
    follow: Option<bool>,
    red: Option<bool>,
    night: Option<String>,
    own: Option<bool>,
    own_from: Option<String>,
    own_until: Option<String>,
    #[serde(flatten)]
    look: LookBody,
}

impl LampBody {
    fn apply(&self, l: &mut LampSettings) -> Result<(), ApiError> {
        let time = |v: &Option<String>, to: &mut u32, what: &str| -> Result<(), ApiError> {
            if let Some(t) = v {
                *to = parse_hm(t).ok_or_else(|| {
                    ApiError::bad(format!("{what}: Uhrzeit als HH:MM (00:00–23:59)"))
                })?;
            }
            Ok(())
        };
        l.follow = self.follow.unwrap_or(l.follow);
        l.red = self.red.unwrap_or(l.red);
        l.own = self.own.unwrap_or(l.own);
        time(&self.night, &mut l.night, "Nacht ab")?;
        time(&self.own_from, &mut l.own_from, "Eigenes Licht ab")?;
        time(&self.own_until, &mut l.own_until, "Eigenes Licht bis")?;
        self.look
            .apply("Nachtlicht", &mut l.look, lamp::SECONDS_RANGE)
    }
}

async fn change(
    State(s): S,
    _p: Paired,
    Path(id): Path<i64>,
    Json(b): Json<LampBody>,
) -> ApiResult {
    {
        let db = s.db();
        let mut l = db.lamp(id)?;
        if let Some(n) = &b.name {
            l.name = valid_name(n)?;
        }
        // „von Hand“ auf den Stand vor und nach der Änderung bringen: Die Lampe holt
        // den neuen Plan vielleicht erst später
        let wake = db.settings()?.wake;
        let now = s.lamp_now().map(|n| n as i64);
        now.map(|n| settle(&mut l, &wake, n));
        b.apply(&mut l.settings)?;
        now.map(|n| settle(&mut l, &wake, n));
        db.save_lamp(&l)?;
    }
    done(&s)
}

#[derive(Deserialize)]
struct SwitchBody {
    on: bool,
}

/// Von Hand schalten, gilt bis zum nächsten Wechsel im Plan
async fn switch(
    State(s): S,
    _p: Paired,
    Path(id): Path<i64>,
    Json(b): Json<SwitchBody>,
) -> ApiResult {
    let conflict = |code, text| Err(ApiError::new(StatusCode::CONFLICT, code, text));
    {
        let db = s.db();
        let mut l = db.lamp(id)?;
        let wake = db.settings()?.wake;
        let now = s.lamp_now().map(|n| n as i64);
        let Some((now, line)) = now.and_then(|n| Some((n, settle(&mut l, &wake, n)?))) else {
            return conflict("unsynced", "Die Uhrzeit am Cassetto ist noch nicht sicher");
        };
        let Ok(manual) = lamp::switch(&line, b.on, now) else {
            return conflict(
                "night",
                "Nachts bleibt es dunkel, weil „Rot in der Nacht“ aus ist",
            );
        };
        l.manual = manual;
        db.save_lamp(&l)?;
    }
    done(&s)
}

async fn remove(State(s): S, _p: Paired, Path(id): Path<i64>) -> ApiResult {
    s.db().remove_lamp(id)?;
    s.lamps.drop(id);
    log::info!("Nachtlicht {id} entfernt");
    done(&s)
}
