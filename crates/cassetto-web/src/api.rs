//! JSON-Schnittstelle der Eltern-App.
//!
//! Ohne Kopplung: `GET /api/session`, `POST /api/pair/start`, `POST /api/pair`
//! und die Seite selbst. Alles andere verlangt das Token (Cookie). Jede
//! schreibende Anfrage muss von genau diesem Host kommen (`Origin`/`Referer`),
//! jeder Host-Name muss ein Name im Heimnetz sein (siehe [`security`]).
//!
//! Einrichtung (Phase 4): Solange der Hotspot „Cassetto-Setup“ läuft, gehen alle
//! fremden Host-Namen (Captive-Portal-Prüfungen der Handys, per DNS auf
//! 10.42.0.1 umgeleitet) per Weiterleitung auf `/setup`. `GET /api/setup` und
//! `POST /api/setup/connect` brauchen kein Token, antworten aber nur, solange
//! der Hotspot läuft (am Gerät gestartet, höchstens 10 min), und nur Geräten
//! im Hotspot-Netz (10.42.0.0/24).
//!
//! Nachtlichter: siehe [`crate::lamps`].

use std::collections::HashSet;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use axum::extract::{ConnectInfo, Extension, FromRequestParts, Path, Query, Request, State};
use axum::http::request::Parts;
use axum::http::{HeaderMap, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post, put};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};

use cassetto_catalog::import::{self, ImportOptions};
use cassetto_catalog::{Artist, CatalogError};
use cassetto_library::light::{self, LightSettings};
use cassetto_library::settings::WakePatch;
use cassetto_library::wake::{StartState, WakeStatus};
use cassetto_library::{
    CharacterPatch, Episode, Error as LibError, Library, Progress, VolumeLevel,
    settings as lib_settings,
};
use cassetto_light::plan::Look;

use crate::pairing::{self, StartResult, VerifyResult};
use crate::security::{self, COOKIE};
use crate::{ImportRequest, JobState, Refused, Shared, Wake, WebEvent, assets, lock};

pub(crate) type S = State<Arc<Shared>>;

/// Fehler als JSON: `{ "error": "…", "code": "…" }`
#[derive(Debug)]
pub struct ApiError {
    status: StatusCode,
    message: String,
    code: &'static str,
    /// Spotify-Grenze: ab dieser Unix-Zeit wieder (Eltern-App zeigt die Uhrzeit)
    retry_at: Option<u64>,
}

impl ApiError {
    pub(crate) fn new(status: StatusCode, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
            code,
            retry_at: None,
        }
    }
    pub(crate) fn bad(message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, "invalid", message)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (
            self.status,
            Json(match self.retry_at {
                Some(t) => json!({ "error": self.message, "code": self.code, "retry_at": t }),
                None => json!({ "error": self.message, "code": self.code }),
            }),
        )
            .into_response()
    }
}

impl From<LibError> for ApiError {
    fn from(e: LibError) -> Self {
        match e {
            LibError::NotFound => Self::new(StatusCode::NOT_FOUND, "not_found", "Nicht gefunden"),
            LibError::ReadOnly => Self::new(
                StatusCode::CONFLICT,
                "read_only",
                "Die Bibliothek stammt von einer neueren Version und ist nur lesbar",
            ),
            LibError::Invalid(m) => Self::bad(m),
            LibError::Sqlite(e) => {
                log::error!("Bibliothek: {e}");
                Self::new(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "library",
                    "Bibliothek gerade nicht nutzbar",
                )
            }
        }
    }
}

impl From<CatalogError> for ApiError {
    fn from(e: CatalogError) -> Self {
        let code = match e {
            CatalogError::MissingCredentials => "missing_credentials",
            CatalogError::Unauthorized(_) | CatalogError::BadCredentials(_) => "unauthorized",
            CatalogError::RateLimited(_) => "rate_limited",
            CatalogError::Offline(_) => "offline",
            CatalogError::TooManyAlbums { .. } => "too_many_albums",
            CatalogError::NotFound => "not_found",
            CatalogError::BadImage(_) | CatalogError::Other(_) => "catalog",
        };
        let status = match e {
            CatalogError::NotFound => StatusCode::NOT_FOUND,
            // warten hilft nicht (kein `retry_at`)
            CatalogError::TooManyAlbums { .. } => StatusCode::UNPROCESSABLE_ENTITY,
            _ => StatusCode::SERVICE_UNAVAILABLE,
        };
        let mut a = Self::new(status, code, e.to_string());
        a.retry_at = retry_at(&e);
        a
    }
}

/// Unix-Zeit, ab der Spotify wieder Albenlisten liefert (nur bei
/// `RateLimited`).
pub(crate) fn retry_at(e: &CatalogError) -> Option<u64> {
    match e {
        CatalogError::RateLimited(d) => {
            Some(cassetto_library::unix_now().max(0) as u64 + d.as_secs().max(1))
        }
        _ => None,
    }
}

pub(crate) type ApiResult<T = Json<Value>> = Result<T, ApiError>;

/// Gekoppeltes Handy (aus dem Cookie). Ohne gültiges Token: 401.
pub struct Paired {
    pub device_id: i64,
}

fn token_from(headers: &HeaderMap) -> Option<String> {
    let h = headers.get(header::COOKIE)?.to_str().ok()?;
    let t = security::cookie(h, COOKIE)?;
    pairing::plausible_token(t).then(|| t.to_owned())
}

impl FromRequestParts<Arc<Shared>> for Paired {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &Arc<Shared>) -> Result<Self, ApiError> {
        let unpaired = || ApiError::new(StatusCode::UNAUTHORIZED, "unpaired", "Nicht gekoppelt");
        let token = token_from(&parts.headers).ok_or_else(unpaired)?;
        let db = state.db();
        let device = db
            .device_by_token_hash(&pairing::token_hash(&token))?
            .ok_or_else(unpaired)?;
        let now = cassetto_library::unix_now();
        if (now - device.last_seen).abs() >= 60 && !db.is_read_only() {
            let _ = db.touch_device(device.id, now);
        }
        Ok(Paired {
            device_id: device.id,
        })
    }
}

/// Adresse der Einrichtungsseite im Hotspot
fn setup_url() -> String {
    format!("http://{}/setup", cassetto_system::wifi::HOTSPOT_ADDRESS)
}

/// Captive Portal: Weiterleitung auf die Einrichtungsseite.
fn to_setup() -> Response {
    let url = setup_url();
    (
        StatusCode::FOUND,
        [
            (header::LOCATION, url.as_str()),
            (header::CACHE_CONTROL, "no-store"),
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
        ],
        format!("<!doctype html><title>Cassetto</title><a href=\"{url}\">Cassetto einrichten</a>"),
    )
        .into_response()
}

/// Host-Name prüfen (alle Anfragen) und Herkunft schreibender Anfragen.
async fn guard(State(s): S, req: Request, next: Next) -> Response {
    let h = req.headers();
    let host = h.get(header::HOST).and_then(|v| v.to_str().ok());
    let portal = s.system().is_some_and(|x| x.captive());
    if portal && req.method() == Method::GET {
        let hotspot =
            host.is_some_and(|h| security::host_name(h) == cassetto_system::wifi::HOTSPOT_ADDRESS);
        // fremder Name (Captive-Portal-Prüfung) oder die Startseite
        if !hotspot || req.uri().path() == "/" {
            return to_setup();
        }
    }
    if let Some(host) = host
        && !security::host_allowed(host)
    {
        return (StatusCode::FORBIDDEN, "Unbekannter Host").into_response();
    }
    let writes = !matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS);
    if writes {
        let origin = h.get(header::ORIGIN).and_then(|v| v.to_str().ok());
        let referer = h.get(header::REFERER).and_then(|v| v.to_str().ok());
        if !security::same_origin(host, origin, referer) {
            return ApiError::new(
                StatusCode::FORBIDDEN,
                "origin",
                "Anfrage von fremder Seite abgelehnt",
            )
            .into_response();
        }
    }
    let mut resp = next.run(req).await;
    let headers = resp.headers_mut();
    headers.insert("x-content-type-options", "nosniff".parse().expect("gültig"));
    headers.insert("x-frame-options", "DENY".parse().expect("gültig"));
    headers.insert("referrer-policy", "same-origin".parse().expect("gültig"));
    resp
}

pub fn router(shared: Arc<Shared>) -> Router {
    let lamps = if shared.cfg.lamps {
        crate::lamps::routes()
    } else {
        Router::new()
    };
    Router::new()
        .route("/", get(assets::index))
        .route("/assets/{file}", get(assets::asset))
        .route("/fonts/{file}", get(assets::font))
        .route("/apple-touch-icon.png", get(assets::touch_icon))
        .route("/apple-touch-icon-precomposed.png", get(assets::touch_icon))
        .route("/api/session", get(session))
        .route("/api/pair/start", post(pair_start))
        .route("/api/pair", post(pair))
        .route("/api/library", get(library))
        .route(
            "/api/characters/{id}",
            get(character)
                .patch(update_character)
                .delete(delete_character),
        )
        .route("/api/characters/{id}/sync", post(sync_character))
        .route("/api/characters/{id}/image", get(character_image))
        .route("/api/order", put(set_order))
        .route("/api/episodes/{id}", patch(update_episode))
        .route("/api/episodes/{id}/cover", get(episode_cover))
        .route("/api/sleep", get(sleep_list).post(add_sleep))
        .route("/api/sleep/search", get(sleep_search))
        .route("/api/sleep/import", post(sleep_import))
        .route("/api/sleep/order", put(sleep_order))
        .route("/api/sleep/stop", post(sleep_stop))
        .route("/api/sleep/{id}", axum::routing::delete(remove_sleep))
        .route("/api/search", get(search))
        .route("/api/catalog/{artist}/albums", get(preview))
        .route("/api/import", post(start_import))
        .route("/api/jobs", get(jobs))
        .route("/api/jobs/{id}", get(job).delete(cancel_job))
        .route("/api/settings", get(settings).put(save_settings))
        .route("/api/wake/preview", post(wake_preview))
        .route("/api/update", get(update_status).post(request_update))
        .route("/api/devices", get(devices))
        .route("/api/devices/{id}", axum::routing::delete(delete_device))
        .route("/api/system", get(system_status))
        .route("/api/system/power-off", post(power_off))
        .route("/api/spotify", get(spotify_status))
        .route("/setup", get(assets::setup))
        .route("/api/setup", get(setup_state))
        .route("/api/setup/connect", post(setup_connect))
        .merge(lamps)
        .layer(middleware::from_fn_with_state(shared.clone(), guard))
        .layer(axum::extract::DefaultBodyLimit::max(
            crate::server::BODY_LIMIT,
        ))
        .with_state(shared)
}

fn hex(c: u32) -> String {
    format!("#{:06x}", c & 0xff_ffff)
}

// ---------------------------------------------------------------- Kopplung

async fn session(State(s): S, headers: HeaderMap) -> ApiResult {
    let device = match token_from(&headers) {
        Some(t) => s.db().device_by_token_hash(&pairing::token_hash(&t))?,
        None => None,
    };
    Ok(Json(json!({
        "paired": device.is_some(),
        "device": device.map(|d| json!({ "id": d.id, "name": d.name })),
        "cassetto": { "name": s.cfg.cassetto_name, "version": s.cfg.version },
    })))
}

#[derive(Deserialize, Default)]
struct PairStartBody {
    /// „Code auf dem Cassetto zeigen“: einen noch gültigen Code erneut auf dem
    /// Gerät anzeigen (Display schlief, Anzeige war zu, Cassetto neu gestartet).
    #[serde(default)]
    show: bool,
}

async fn pair_start(State(s): S, body: Option<Json<PairStartBody>>) -> ApiResult {
    let show = body.is_some_and(|Json(b)| b.show);
    let r = lock(&s.pairing).start(s.mono(), pairing::random_code);
    match r {
        StartResult::New(code) => {
            log::info!("Kopplung: Code auf dem Gerät angezeigt");
            s.emit(WebEvent::PairingCode(Some(code)));
            Ok(Json(json!({
                "ok": true,
                "expires_in": pairing::CODE_TTL.as_secs(),
                "length": 4,
            })))
        }
        // Code gilt noch: Gerät zeigt ihn schon. Nur auf ausdrücklichen Wunsch
        // erneut anzeigen (und dabei wecken).
        StartResult::Same(code, left) => {
            if show {
                log::info!("Kopplung: gültigen Code erneut auf dem Gerät angezeigt");
                s.emit(WebEvent::PairingCode(Some(code)));
            } else {
                log::info!("Kopplung: Code gilt noch {} s", secs_ceil(left));
            }
            Ok(Json(json!({
                "ok": true,
                "expires_in": secs_ceil(left),
                "length": 4,
            })))
        }
        StartResult::Wait(d) => {
            log::info!("Kopplung: neuer Code erst in {} s", secs_ceil(d));
            Err(ApiError::new(
                StatusCode::TOO_MANY_REQUESTS,
                "wait",
                wait_text(d),
            ))
        }
    }
}

/// Sekunden, aufgerundet (mindestens 1).
fn secs_ceil(d: std::time::Duration) -> u64 {
    (d.as_millis().div_ceil(1000) as u64).max(1)
}

pub(crate) fn wait_text(d: std::time::Duration) -> String {
    let s = secs_ceil(d);
    if s >= 120 {
        format!("Zu viele Versuche. Neuer Code in {} min", s.div_ceil(60))
    } else {
        format!("Zu viele Versuche. Neuer Code in {s} s")
    }
}

#[derive(Deserialize)]
struct PairBody {
    code: String,
    #[serde(default)]
    name: Option<String>,
}

async fn pair(
    State(s): S,
    headers: HeaderMap,
    Json(b): Json<PairBody>,
) -> Result<Response, ApiError> {
    let r = lock(&s.pairing).verify(s.mono(), &b.code);
    match r {
        VerifyResult::Ok => {}
        VerifyResult::Wrong(left) => {
            return Err(ApiError::new(
                StatusCode::FORBIDDEN,
                "wrong_code",
                format!(
                    "Code stimmt nicht. Noch {left} {}",
                    if left == 1 { "Versuch" } else { "Versuche" }
                ),
            ));
        }
        VerifyResult::Burned => {
            s.emit(WebEvent::PairingCode(None));
            return Err(ApiError::new(
                StatusCode::FORBIDDEN,
                "burned",
                format!(
                    "Zu viele Versuche. Neuer Code in {} s",
                    pairing::COOLDOWN.as_secs()
                ),
            ));
        }
        VerifyResult::NoCode => {
            return Err(ApiError::new(
                StatusCode::FORBIDDEN,
                "no_code",
                "Der Code ist abgelaufen. Bitte neu anfordern",
            ));
        }
    }
    s.emit(WebEvent::PairingCode(None));
    let token = pairing::new_token().ok_or_else(|| {
        ApiError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "random",
            "Zufallsgenerator nicht verfügbar",
        )
    })?;
    let ua: String = headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .chars()
        .take(300)
        .collect();
    let name: String = b
        .name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(|n| n.chars().take(60).collect())
        .unwrap_or_else(|| security::device_name(&ua));
    let id = s.db().add_device(
        &pairing::token_hash(&token),
        &name,
        &ua,
        cassetto_library::unix_now(),
    )?;
    log::info!("Kopplung: Handy {id} ({name}) gekoppelt");
    Ok((
        [(header::SET_COOKIE, security::set_cookie(&token))],
        Json(json!({ "ok": true, "device": { "id": id, "name": name } })),
    )
        .into_response())
}

// ---------------------------------------------------------------- Bibliothek

fn source_info(s: &Shared) -> Value {
    json!({ "kind": s.provider.source_kind(), "label": s.provider.label() })
}

/// Adresse des Figurenbilds (`null` ohne Bild). Der Schlüssel steht mit in
/// der Adresse: ein neues Bild hat eine neue Adresse (Browser-Cache).
fn image_url(ch: &cassetto_library::Character) -> Option<String> {
    ch.image_key
        .as_ref()
        .map(|k| format!("/api/characters/{}/image?k={k}", ch.id))
}

/// Größe der ausgelieferten Datei (wie die Figuren-Kachel am Gerät)
const IMAGE_PX: u32 = 262;

/// Bild der Figur als PNG (im Cover-Ordner, siehe `covers::store`).
async fn character_image(
    State(s): S,
    _p: Paired,
    Path(id): Path<i64>,
) -> Result<Response, ApiError> {
    let key = s.db().character(id)?.image_key;
    let not_found = || ApiError::new(StatusCode::NOT_FOUND, "not_found", "Kein Bild");
    let Some(key) = key.filter(|k| cassetto_catalog::covers::valid_key(k)) else {
        return Err(not_found());
    };
    let path = cassetto_catalog::covers::path(&s.cfg.covers_dir, &key, IMAGE_PX);
    let bytes = tokio::task::spawn_blocking(move || std::fs::read(path))
        .await
        .ok()
        .and_then(Result::ok)
        .ok_or_else(not_found)?;
    Ok((
        [
            (header::CONTENT_TYPE, "image/png"),
            (header::CACHE_CONTROL, "private, max-age=300"),
        ],
        bytes,
    )
        .into_response())
}

/// Größe der ausgelieferten Folgen-Cover (Folgen-Kachel am Gerät)
const COVER_PX: u32 = 236;

/// Adresse des Covers einer Folge (`null` ohne Cover-Datei, z. B. Beispiel-
/// Cover, die erst das Gerät erzeugt). Schlüssel in der Adresse wie beim
/// Figurenbild.
fn cover_url(s: &Shared, e: &Episode) -> Option<String> {
    let k = e
        .cover_key
        .as_ref()
        .filter(|k| cassetto_catalog::covers::valid_key(k))?;
    cassetto_catalog::covers::path(&s.cfg.covers_dir, k, COVER_PX)
        .is_file()
        .then(|| format!("/api/episodes/{}/cover?k={k}", e.id))
}

/// Cover einer Folge als PNG (236 px, im Cover-Ordner).
async fn episode_cover(State(s): S, _p: Paired, Path(id): Path<i64>) -> Result<Response, ApiError> {
    let key = s.db().episode(id)?.cover_key;
    let not_found = || ApiError::new(StatusCode::NOT_FOUND, "not_found", "Kein Cover");
    let Some(key) = key.filter(|k| cassetto_catalog::covers::valid_key(k)) else {
        return Err(not_found());
    };
    let path = cassetto_catalog::covers::path(&s.cfg.covers_dir, &key, COVER_PX);
    let bytes = tokio::task::spawn_blocking(move || std::fs::read(path))
        .await
        .ok()
        .and_then(Result::ok)
        .ok_or_else(not_found)?;
    Ok((
        [
            (header::CONTENT_TYPE, "image/png"),
            (header::CACHE_CONTROL, "private, max-age=300"),
        ],
        bytes,
    )
        .into_response())
}

async fn library(State(s): S, _p: Paired) -> ApiResult {
    let db = s.db();
    let list: Vec<Value> = db
        .character_summaries()?
        .into_iter()
        .map(|c| {
            json!({
                "id": c.ch.id,
                "name": c.ch.name,
                "mono": c.ch.monogram,
                "c1": hex(c.ch.color1),
                "c2": hex(c.ch.color2),
                "hidden": c.ch.hidden,
                "auto_follow": c.ch.auto_follow,
                "skip_music": c.ch.skip_music,
                "source_kind": c.ch.source_kind,
                "episodes": c.episodes,
                "hidden_episodes": c.hidden_episodes,
                "heard": c.heard,
                "synced_at": c.ch.synced_at,
                "image": image_url(&c.ch),
            })
        })
        .collect();
    Ok(Json(json!({
        "characters": list,
        // Zeile „Einschlafhörbücher“ über den Figuren
        "sleep": { "count": db.sleep_count()? },
        "read_only": db.is_read_only(),
        "source": source_info(&s),
    })))
}

async fn character(State(s): S, _p: Paired, Path(id): Path<i64>) -> ApiResult {
    let db = s.db();
    let ch = db.character(id)?;
    let progress = db.progress_for_character(id)?;
    let eps: Vec<Value> = db
        .episodes(id, true)?
        .into_iter()
        .map(|e| {
            json!({
                "id": e.id,
                "number": e.number,
                "title": e.title,
                "hidden": e.hidden,
                "heard": progress.get(&e.id).is_some_and(|p| p.finished),
                "release_date": e.release_date,
                "duration_ms": e.duration_ms,
                "track_count": e.track_count,
            })
        })
        .collect();
    Ok(Json(json!({
        "character": {
            "id": ch.id, "name": ch.name, "mono": ch.monogram,
            "c1": hex(ch.color1), "c2": hex(ch.color2),
            "hidden": ch.hidden, "auto_follow": ch.auto_follow, "skip_music": ch.skip_music,
            "source_kind": ch.source_kind, "synced_at": ch.synced_at,
            "image": image_url(&ch),
        },
        "episodes": eps,
    })))
}

#[derive(Deserialize)]
struct CharacterBody {
    name: Option<String>,
    hidden: Option<bool>,
    auto_follow: Option<bool>,
    skip_music: Option<bool>,
}

async fn update_character(
    State(s): S,
    _p: Paired,
    Path(id): Path<i64>,
    Json(b): Json<CharacterBody>,
) -> ApiResult {
    if b.name.as_deref().is_some_and(|n| n.chars().count() > 80) {
        return Err(ApiError::bad("Name ist zu lang (höchstens 80 Zeichen)"));
    }
    let mut db = s.db();
    // nur Figuren (die versteckte Figur „Einschlafen“ ist hier unbekannt)
    db.character(id)?;
    db.update_character(
        id,
        &CharacterPatch {
            name: b.name,
            hidden: b.hidden,
            auto_follow: b.auto_follow,
            skip_music: b.skip_music,
        },
    )?;
    drop(db);
    s.emit(WebEvent::LibraryChanged { toast: None });
    Ok(Json(json!({ "ok": true })))
}

async fn delete_character(State(s): S, _p: Paired, Path(id): Path<i64>) -> ApiResult {
    {
        // Nicht warten, wenn gerade ein Import läuft (die Runtime hat nur
        // einen Thread). Vergiftet (Import-Thread abgestürzt): trotzdem nehmen.
        let _g = match s.catalog_lock.try_lock() {
            Ok(g) => g,
            Err(std::sync::TryLockError::Poisoned(p)) => p.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => {
                return Err(ApiError::new(
                    StatusCode::CONFLICT,
                    "busy",
                    "Gerade läuft ein Import, bitte gleich noch einmal",
                ));
            }
        };
        let db = s.db();
        if db.is_read_only() {
            return Err(LibError::ReadOnly.into());
        }
        let name = db.character(id)?.name;
        if !import::remove_character(&db, &s.cfg.covers_dir, id) {
            return Err(LibError::NotFound.into());
        }
        log::info!("Figur gelöscht: {name}");
    }
    s.emit(WebEvent::LibraryChanged { toast: None });
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct OrderBody {
    ids: Vec<i64>,
}

async fn set_order(State(s): S, _p: Paired, Json(b): Json<OrderBody>) -> ApiResult {
    if b.ids.len() > 10_000 {
        return Err(ApiError::bad("zu viele Einträge"));
    }
    s.db().set_order(&b.ids)?;
    s.emit(WebEvent::LibraryChanged { toast: None });
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct EpisodeBody {
    hidden: bool,
}

async fn update_episode(
    State(s): S,
    _p: Paired,
    Path(id): Path<i64>,
    Json(b): Json<EpisodeBody>,
) -> ApiResult {
    {
        let db = s.db();
        // nur Folgen von Figuren (Folgen der Figur „Einschlafen“: 404)
        db.character(db.episode(id)?.character_id)?;
        db.set_episode_hidden(id, b.hidden)?;
    }
    s.emit(WebEvent::LibraryChanged { toast: None });
    Ok(Json(json!({ "ok": true })))
}

async fn sync_character(State(s): S, _p: Paired, Path(id): Path<i64>) -> ApiResult {
    let s2 = s.clone();
    let added = tokio::task::spawn_blocking(move || -> Result<Vec<String>, ApiError> {
        let _g = lock(&s2.catalog_lock);
        let mut lib = (s2.opener)().ok_or_else(|| {
            ApiError::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "library",
                "Bibliothek gerade nicht nutzbar",
            )
        })?;
        let ch = lib.character(id)?;
        import::sync_character(
            &mut lib,
            &*s2.provider,
            &s2.cfg.covers_dir,
            &ch,
            cassetto_library::unix_now(),
        )
        .map_err(import_error)
    })
    .await
    .map_err(|_| {
        ApiError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "panic",
            "Interner Fehler",
        )
    })??;
    if !added.is_empty() {
        s.emit(WebEvent::LibraryChanged { toast: None });
    }
    Ok(Json(json!({ "added": added })))
}

fn import_error(e: import::ImportError) -> ApiError {
    match e {
        import::ImportError::Catalog(c) => c.into(),
        import::ImportError::Library(l) => l.into(),
        import::ImportError::AlreadyThere(_) => {
            ApiError::new(StatusCode::CONFLICT, "exists", e.to_string())
        }
        other => ApiError::bad(other.to_string()),
    }
}

// ---------------------------------------------------------------- Suche, Import

#[derive(Deserialize)]
struct SearchQuery {
    #[serde(default)]
    q: String,
}

async fn search(State(s): S, _p: Paired, Query(q): Query<SearchQuery>) -> ApiResult {
    let query: String = q.q.chars().take(100).collect();
    let s2 = s.clone();
    let results = tokio::task::spawn_blocking(move || s2.provider.search_artists(&query))
        .await
        .map_err(|_| {
            ApiError::new(
                StatusCode::INTERNAL_SERVER_ERROR,
                "panic",
                "Interner Fehler",
            )
        })??;
    let db = s.db();
    let list: Vec<Value> = results
        .into_iter()
        .map(|a| {
            let on_device = db
                .character_by_source(&s.provider.artist_ref(&a.id))
                .ok()
                .flatten();
            // Farben und Kürzel, die die Figur auf dem Cassetto bekäme
            let (c1, c2, mono) = import::figure_style(&*s.provider, &a);
            json!({
                "id": a.id,
                "name": a.name,
                "c1": hex(c1),
                "c2": hex(c2),
                "mono": mono,
                "image_url": a.image_url,
                "album_count": a.album_count,
                "genres": a.genres,
                "on_device": on_device,
            })
        })
        .collect();
    Ok(Json(json!({ "results": list, "source": source_info(&s) })))
}

#[derive(Deserialize)]
struct PreviewQuery {
    #[serde(default = "yes")]
    skip_music: bool,
    /// ganze Liste („Auswählen“); sonst bei Spotify nur Seite 1 + Gesamtzahl
    #[serde(default)]
    full: bool,
}

fn yes() -> bool {
    true
}

async fn preview(
    State(s): S,
    _p: Paired,
    Path(artist): Path<String>,
    Query(q): Query<PreviewQuery>,
) -> ApiResult {
    let s2 = s.clone();
    let full = q.full;
    let pv = tokio::task::spawn_blocking(move || {
        if full {
            s2.provider
                .artist_albums(&artist)
                .map(|albums| cassetto_catalog::AlbumPreview {
                    total: albums.len() as u32,
                    albums,
                    complete: true,
                })
        } else {
            s2.provider.artist_albums_preview(&artist)
        }
    })
    .await
    .map_err(|_| {
        ApiError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "panic",
            "Interner Fehler",
        )
    })??;
    let (complete, provider_total) = (pv.complete, pv.total);
    let planned = import::plan(pv.albums, q.skip_music, &HashSet::new());
    let keep = planned.iter().filter(|p| p.keep).count();
    let list: Vec<Value> = planned
        .iter()
        .map(|p| {
            json!({
                "id": p.album.id,
                "name": p.album.name,
                "number": p.number,
                "kind": p.kind,
                "keep": p.keep,
                "reason": p.reason,
                "release_date": p.album.release_date,
                "tracks": p.album.total_tracks,
            })
        })
        .collect();
    Ok(Json(json!({
        "albums": list,
        "keep": keep,
        "filtered": planned.len() - keep,
        // unvollständig: Zahl bei Spotify (auch nicht abspielbare)
        "total": if complete { planned.len() as u32 } else { provider_total },
        "complete": complete,
    })))
}

/// Höchstens so viele Import-Aufträge gleichzeitig (laufend oder wartend).
pub(crate) const MAX_IMPORTS: usize = 3;
/// Nach Spotifys Pause noch so viele Sekunden warten (Uhren, Rundung)
const RETRY_SLACK: u64 = 5;
/// Länger wartet ein Import nicht auf die Spotify-Grenze
const MAX_WAITING_S: u64 = 48 * 3600;
/// Höchstens so viele Versuche je Auftrag (auch über Neustarts)
pub(crate) const MAX_ATTEMPTS: u32 = 10;
/// Ab dem zweiten Warten mindestens 15 min, 30 min, 1 h, … höchstens 6 h
const BACKOFF_BASE_S: u64 = 15 * 60;
const BACKOFF_MAX_S: u64 = 6 * 3600;
/// Kein Netz (nach einem Neustart oder Warten): so lange vor dem nächsten
/// Versuch (ab dem zweiten Mal gilt der Backoff)
const OFFLINE_WAIT: std::time::Duration = std::time::Duration::from_secs(60);

/// Wartezeit (s) nach `attempts` Versuchen, wenn Spotify `pause` s verlangt:
/// beim ersten Mal genau die Pause (die Uhrzeit in der Eltern-App stimmt),
/// danach mindestens der Backoff (schont die Grenze bei kurzen 429).
pub(crate) fn retry_wait(attempts: u32, pause: u64) -> u64 {
    let wait = pause.max(1) + RETRY_SLACK;
    if attempts <= 1 {
        return wait;
    }
    let backoff = BACKOFF_BASE_S
        .saturating_mul(1 << (attempts - 2).min(16))
        .min(BACKOFF_MAX_S);
    wait.max(backoff)
}

/// Name und Figur plausibel (Eingabe der Eltern-App, gespeicherte Aufträge).
pub(crate) fn valid_request(r: &ImportRequest) -> bool {
    let name = r.name.trim();
    !name.is_empty()
        && name.chars().count() <= 80
        && !r.artist_id.is_empty()
        && r.artist_id.len() <= 64
        && r.artist_id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
}

async fn start_import(State(s): S, _p: Paired, Json(mut b): Json<ImportRequest>) -> ApiResult {
    // Zähler gehören dem Cassetto, nicht der Anfrage; Einschlafhörbücher nur
    // über /api/sleep/import
    b.attempts = 0;
    b.waiting_since = None;
    b.sleep = false;
    // Bild-Adresse: nur plausible (geladen wird ohnehin nur von Spotifys CDN)
    b.image_url = b
        .image_url
        .filter(|u| u.len() <= 1024 && u.starts_with("https://"));
    let name = b.name.trim();
    if name.is_empty() || name.chars().count() > 80 {
        return Err(ApiError::bad("Name fehlt oder ist zu lang"));
    }
    b.name = name.to_owned();
    if !valid_request(&b) {
        return Err(ApiError::bad("Ungültige Figur"));
    }
    if s.db().is_read_only() {
        return Err(LibError::ReadOnly.into());
    }
    if let Some(id) = s
        .db()
        .character_by_source(&s.provider.artist_ref(&b.artist_id))?
    {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "exists",
            format!("Schon auf Cassetto (Figur {id})"),
        ));
    }
    let job = spawn_import(&s, b, false)?;
    Ok(Json(json!({ "job": job })))
}

/// Grenze [`MAX_IMPORTS`] erreicht: Figuren und Einschlafhörbücher teilen sie
/// (sie laufen ohnehin nacheinander); der Text nennt, was sie belegt.
fn busy_text(s: &Shared) -> String {
    let jobs = s.active_job_list();
    let sleep = jobs.iter().filter(|j| j.sleep).count();
    let waiting = jobs.iter().any(|j| j.state == JobState::Waiting);
    let what = match (sleep, jobs.len() - sleep) {
        (0, _) => "Importe von Figuren".to_owned(),
        (n, 0) => format!("{n} Einschlafhörbücher"),
        (n, f) => format!(
            "{f} {} und {n} {}",
            if f == 1 { "Figur" } else { "Figuren" },
            if n == 1 {
                "Einschlafhörbuch"
            } else {
                "Einschlafhörbücher"
            }
        ),
    };
    if waiting {
        format!(
            "Es laufen oder warten schon {what} (höchstens {MAX_IMPORTS} zugleich), bitte warten oder einen wartenden abbrechen"
        )
    } else {
        format!("Es laufen schon {what} (höchstens {MAX_IMPORTS} zugleich), bitte warten")
    }
}

/// Auftrag anlegen, speichern und im eigenen Thread starten. `resumed`:
/// gespeicherter Auftrag nach einem Neustart (kein Netz → warten statt
/// scheitern).
pub(crate) fn spawn_import(
    s: &Arc<Shared>,
    req: ImportRequest,
    resumed: bool,
) -> Result<u64, ApiError> {
    // Importe laufen nacheinander (catalog_lock); mehr Aufträge als das
    // lohnen nicht
    let (job, cancel) = s
        .new_job(&req.name, &req.artist_id, req.sleep, MAX_IMPORTS)
        .map_err(|r| match r {
            Refused::Queued => {
                ApiError::new(StatusCode::CONFLICT, "queued", "Wird schon übertragen")
            }
            Refused::Busy => ApiError::new(StatusCode::TOO_MANY_REQUESTS, "busy", busy_text(s)),
        })?;
    s.pending_add(job, &req);
    let s2 = s.clone();
    let spawned = std::thread::Builder::new()
        .name("import".into())
        .spawn(move || {
            let s3 = s2.clone();
            let name = req.name.clone();
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                run_import(s2, job, req, cancel, resumed)
            }));
            if r.is_err() {
                log::error!("Import {name}: Absturz im Import-Thread");
                s3.pending_remove(job);
                s3.update_job(job, |j| {
                    j.state = JobState::Failed;
                    j.message = Some("Import abgebrochen (interner Fehler)".into());
                });
            }
        });
    if let Err(e) = spawned {
        s.pending_remove(job);
        s.update_job(job, |j| {
            j.state = JobState::Failed;
            j.message = Some("Import nicht startbar".into());
        });
        return Err(ApiError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "thread",
            format!("Import nicht startbar: {e}"),
        ));
    }
    Ok(job)
}

/// Import ausführen. Spotify-Grenze erreicht: warten (ohne `catalog_lock`,
/// Abgleich und andere Importe laufen weiter) und neu versuchen; ebenso ohne
/// Netz, außer beim allerersten Versuch aus der Eltern-App (die Eltern sehen
/// den Fehler sofort). Höchstens [`MAX_ATTEMPTS`] Versuche und 48 h. Ein
/// abgebrochener Versuch hinterlässt nichts (`import_artist` löscht die
/// halbe Figur).
fn run_import(
    s: Arc<Shared>,
    job: u64,
    mut req: ImportRequest,
    cancel: Arc<AtomicBool>,
    resumed: bool,
) {
    let artist = Artist {
        id: req.artist_id.clone(),
        name: req.name.clone(),
        image_url: req.image_url.clone(),
        album_count: None,
        genres: Vec::new(),
    };
    let set = |v: &Option<Vec<String>>| v.clone().map(|v| v.into_iter().collect());
    let opts = ImportOptions {
        auto_follow: req.auto_follow,
        skip_music: req.skip_music,
        selected: set(&req.selected),
        deselected: set(&req.deselected),
        cancel: Some(cancel.clone()),
    };
    let first_try = !resumed && req.attempts == 0;
    loop {
        let t0 = std::time::Instant::now();
        // vor dem Versuch zählen und speichern (Absturz zählt mit)
        req.attempts += 1;
        s.pending_update(job, &req);
        let Some(result) = import_once(&s, &req, &artist, &opts, job) else {
            s.pending_remove(job);
            s.update_job(job, |j| {
                j.state = JobState::Failed;
                j.message = Some("Bibliothek gerade nicht nutzbar".into());
            });
            return;
        };
        let (pause, limited) = match &result {
            Err(import::ImportError::Catalog(CatalogError::RateLimited(d))) => (*d, true),
            Err(import::ImportError::Catalog(CatalogError::Offline(_)))
                if !(first_try && req.attempts == 1) =>
            {
                (OFFLINE_WAIT, false)
            }
            _ => {
                finish(&s, job, &req, result, t0);
                return;
            }
        };
        let message = result.err().map(|e| e.to_string()).unwrap_or_default();
        let now = s.now();
        // Offline: flach warten (das Netz kommt meist nach dem Start gleich);
        // Backoff nur für Spotifys Grenzen
        let at = if limited {
            now + retry_wait(req.attempts, pause.as_secs())
        } else {
            now + pause.as_secs() + RETRY_SLACK
        };
        let since = *req.waiting_since.get_or_insert(now);
        if req.attempts >= MAX_ATTEMPTS || at.saturating_sub(since) > MAX_WAITING_S {
            log::warn!(
                "Import {}: gebe nach {} Versuchen auf ({message})",
                artist.name,
                req.attempts
            );
            s.pending_remove(job);
            s.update_job(job, |j| {
                j.state = JobState::Failed;
                j.message = Some(message);
                j.retry_at = limited.then_some(at);
            });
            return;
        }
        s.pending_update(job, &req);
        log::info!(
            "Import {}: {message}; wartet {} s und startet dann von selbst",
            artist.name,
            at - now
        );
        s.update_job(job, |j| {
            j.state = JobState::Waiting;
            j.retry_at = Some(at);
            j.message = Some(message);
            j.progress = Default::default();
        });
        match s.wait_until(at, &cancel) {
            Wake::Ready => {}
            Wake::Cancelled => {
                finish(&s, job, &req, Err(import::ImportError::Cancelled), t0);
                return;
            }
            // Programm endet: Auftrag bleibt gespeichert
            Wake::Shutdown => {
                log::info!("Import {}: wartet beim nächsten Start weiter", artist.name);
                return;
            }
        }
        if !s.resume_job(job) {
            finish(&s, job, &req, Err(import::ImportError::Cancelled), t0);
            return;
        }
        log::info!("Import {}: neuer Versuch", artist.name);
    }
}

/// Ergebnis eines Auftrags: ganze Figur oder ein Einschlafhörbuch.
enum Imported {
    Figure(import::ImportResult),
    Sleep(import::SleepImport),
}

/// Ein Versuch unter `catalog_lock`. `None`: Bibliothek nicht offen.
fn import_once(
    s: &Shared,
    req: &ImportRequest,
    artist: &Artist,
    opts: &ImportOptions,
    job: u64,
) -> Option<Result<Imported, import::ImportError>> {
    let _g = lock(&s.catalog_lock);
    if opts
        .cancel
        .as_ref()
        .is_some_and(|c| c.load(Ordering::SeqCst))
    {
        return Some(Err(import::ImportError::Cancelled));
    }
    let mut lib = (s.opener)()?;
    let mut progress = |p: &import::ImportProgress| s.update_job(job, |j| j.progress = p.clone());
    let now = cassetto_library::unix_now();
    Some(if req.sleep {
        import::import_sleep_album(
            &mut lib,
            &*s.provider,
            &s.cfg.covers_dir,
            &req.artist_id,
            opts.cancel.as_deref(),
            now,
            &mut progress,
        )
        .map(Imported::Sleep)
    } else {
        import::import_artist(
            &mut lib,
            &*s.provider,
            &s.cfg.covers_dir,
            artist,
            opts,
            now,
            &mut progress,
        )
        .map(Imported::Figure)
    })
}

/// Ergebnis eintragen, gespeicherten Auftrag entfernen.
fn finish(
    s: &Shared,
    job: u64,
    req: &ImportRequest,
    result: Result<Imported, import::ImportError>,
    t0: std::time::Instant,
) {
    let name = &req.name;
    // erst austragen, dann melden (wer das Ende sieht, sieht keinen Rest)
    s.pending_remove(job);
    match result {
        Ok(Imported::Figure(r)) => {
            log::info!(
                "Import {name}: {} Folgen in {:.1} s ({} ohne Kapitel)",
                r.added,
                t0.elapsed().as_secs_f64(),
                r.failed
            );
            s.update_job(job, |j| {
                j.state = JobState::Done;
                j.character_id = Some(r.character_id);
                j.message = Some(format!("{} Folgen übertragen", r.added));
            });
            s.emit(WebEvent::LibraryChanged {
                toast: Some(format!("Neu: {name}")),
            });
        }
        // kein Ereignis: Startseite und Figuren bleiben, wie sie sind; das
        // Gerät liest die Liste beim Öffnen von „Gute Nacht“
        Ok(Imported::Sleep(r)) => {
            log::info!(
                "Einschlafhörbuch {}: {} in {:.1} s",
                r.title,
                if r.added { "geholt" } else { "schon da" },
                t0.elapsed().as_secs_f64()
            );
            s.update_job(job, |j| {
                j.state = JobState::Done;
                j.name = r.title.clone();
                j.episode_id = Some(r.episode_id);
                j.added = Some(r.added);
                j.message = Some(match (&r.figure, r.added) {
                    (_, true) => "In der Liste".into(),
                    (Some(f), false) => format!("Folge von „{f}“ in der Liste"),
                    (None, false) => "Stand schon in der Liste".into(),
                });
                j.figure = r.figure.clone();
            });
        }
        Err(e) => {
            if matches!(e, import::ImportError::Cancelled) {
                log::info!("Import {name} abgebrochen");
            } else {
                log::warn!("Import {name} gescheitert: {e}");
            }
            let at = match &e {
                import::ImportError::Catalog(c) => retry_at(c),
                _ => None,
            };
            s.update_job(job, |j| {
                j.state = JobState::Failed;
                j.message = Some(e.to_string());
                j.retry_at = at;
            });
        }
    }
}

async fn job(State(s): S, _p: Paired, Path(id): Path<u64>) -> ApiResult {
    let j = s
        .job(id)
        .ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "not_found", "Unbekannter Auftrag"))?;
    Ok(Json(serde_json::to_value(j).unwrap_or_default()))
}

/// Laufende und wartende Aufträge (Figuren-Liste).
async fn jobs(State(s): S, _p: Paired) -> ApiResult {
    Ok(Json(json!({ "jobs": s.active_job_list() })))
}

/// Laufenden oder wartenden Auftrag abbrechen.
async fn cancel_job(State(s): S, _p: Paired, Path(id): Path<u64>) -> ApiResult {
    match s.cancel_job(id) {
        Some(true) => Ok(Json(json!({ "ok": true }))),
        Some(false) => Err(ApiError::new(
            StatusCode::CONFLICT,
            "finished",
            "Der Import ist schon beendet",
        )),
        None => Err(ApiError::new(
            StatusCode::NOT_FOUND,
            "not_found",
            "Unbekannter Auftrag",
        )),
    }
}

// ---------------------------------------------------------------- Einschlafhörbücher

/// Stand einer Folge: (Anteil gehört 0..1, Kapitel 1.., gehört).
fn listened(
    lib: &Library,
    e: &Episode,
    p: Option<&Progress>,
) -> Result<(f64, Option<i64>, bool), LibError> {
    let Some(p) = p else {
        return Ok((0.0, None, false));
    };
    if p.finished {
        return Ok((1.0, None, true));
    }
    let tracks = lib.tracks(e.id)?;
    let total: i64 = tracks.iter().map(|t| t.duration_ms).sum();
    let before: i64 = tracks
        .iter()
        .take(p.track_index.max(0) as usize)
        .map(|t| t.duration_ms)
        .sum();
    let share = if total > 0 {
        ((before + p.position_ms.max(0)) as f64 / total as f64).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let started = p.track_index > 0 || p.position_ms > 0;
    Ok((share, started.then_some(p.track_index + 1), false))
}

/// Herkunft eigener Einschlafhörbücher (aus der URI der Folge).
fn origin(uri: &str) -> &'static str {
    if uri.starts_with("spotify:") {
        "Spotify"
    } else {
        "Beispielkatalog"
    }
}

/// Liste der Einschlafhörbücher in Reihenfolge (wie am Gerät auf „Gute Nacht“).
async fn sleep_list(State(s): S, _p: Paired) -> ApiResult {
    let db = s.db();
    let last = db.settings()?.sleep_episode;
    let mut items = Vec::new();
    for it in db.sleep_items()? {
        let e = &it.episode;
        let (share, chapter, heard) = listened(&db, e, it.progress.as_ref())?;
        let (c1, c2) = match &it.figure {
            Some(_) => db
                .character(e.character_id)
                .map(|c| (c.color1, c.color2))
                .unwrap_or_else(|_| import::name_colors(&e.title)),
            None => import::name_colors(&e.title),
        };
        items.push(json!({
            "id": e.id,
            "title": e.title,
            "cover": cover_url(&s, e),
            "c1": hex(c1),
            "c2": hex(c2),
            "tracks": e.track_count,
            "duration_ms": e.duration_ms,
            "progress": share,
            "chapter": chapter,
            "heard": heard,
            "figure": it.figure,
            "origin": if it.figure.is_none() { Some(origin(&e.source_uri)) } else { None },
            "last": last == Some(e.id),
        }));
    }
    let in_list = |id: i64| items.iter().any(|i| i["id"] == id);
    let last = last.filter(|&id| in_list(id));
    let jobs: Vec<_> = s
        .active_job_list()
        .into_iter()
        .filter(|j| j.sleep)
        .collect();
    Ok(Json(json!({
        "items": items,
        "last": last,
        "read_only": db.is_read_only(),
        "source": source_info(&s),
        "jobs": jobs,
    })))
}

#[derive(Deserialize)]
struct SleepAddBody {
    episode_id: i64,
}

/// Folge einer Figur in die Liste aufnehmen (hinten). Stand schon drin: ok,
/// `added: false`.
async fn add_sleep(State(s): S, _p: Paired, Json(b): Json<SleepAddBody>) -> ApiResult {
    let added = s
        .db()
        .add_sleep_item(b.episode_id, cassetto_library::unix_now())?;
    if added {
        log::info!("Einschlafhörbuch: Folge {} aufgenommen", b.episode_id);
    }
    Ok(Json(json!({ "ok": true, "added": added })))
}

/// Alben suchen (Spotify bzw. Beispielkatalog), mit „schon in der Liste“
/// und laufendem Auftrag je Treffer.
async fn sleep_search(State(s): S, _p: Paired, Query(q): Query<SearchQuery>) -> ApiResult {
    let query: String = q.q.chars().take(100).collect();
    let s2 = s.clone();
    let results = tokio::task::spawn_blocking(move || s2.provider.search_albums(&query))
        .await
        .map_err(|_| {
            ApiError::new(
                StatusCode::INTERNAL_SERVER_ERROR,
                "panic",
                "Interner Fehler",
            )
        })??;
    let db = s.db();
    // (URI, Folge, Cover-Adresse) der Einträge in der Liste
    let listed: Vec<(String, i64, Option<String>)> = db
        .sleep_items()?
        .into_iter()
        .map(|i| {
            let cover = cover_url(&s, &i.episode);
            (i.episode.source_uri, i.episode.id, cover)
        })
        .collect();
    let jobs: Vec<_> = s
        .active_job_list()
        .into_iter()
        .filter(|j| j.sleep)
        .collect();
    let list: Vec<Value> = results
        .into_iter()
        .map(|f| {
            let a = &f.album;
            let (c1, c2) = import::name_colors(&a.name);
            let listed = listed.iter().find(|(u, _, _)| *u == a.uri);
            // nicht in der Liste, aber Folge einer Figur: diese aufnehmen
            let at_figure = match listed {
                Some(_) => None,
                None => db.figure_episode_by_uri(&a.uri).ok().flatten(),
            };
            json!({
                "id": a.id,
                "name": a.name,
                "artist": f.artist,
                "tracks": a.total_tracks,
                "release_date": a.release_date,
                "image_url": a.image_url,
                "c1": hex(c1),
                "c2": hex(c2),
                "in_list": listed.is_some(),
                "episode_id": listed.map(|(_, id, _)| *id),
                // schon geholt: eigenes Cover (Beispielkatalog hat sonst keins)
                "cover": listed.and_then(|(_, _, c)| c.clone()),
                "figure": at_figure.as_ref().map(|(_, n)| n),
                "figure_episode_id": at_figure.as_ref().map(|(id, _)| *id),
                "job": jobs.iter().find(|j| j.artist_id == a.id).map(|j| j.id),
            })
        })
        .collect();
    Ok(Json(json!({ "results": list, "source": source_info(&s) })))
}

#[derive(Deserialize)]
struct SleepImportBody {
    album_id: String,
    /// Titel aus der Suche (nur Anzeige im Auftrag; maßgeblich ist der vom
    /// Anbieter)
    #[serde(default)]
    name: Option<String>,
}

/// Album als Einschlafhörbuch holen: Auftrag wie ein Figuren-Import
/// (Fortschritt über `/api/jobs/{id}`, Warten an der Spotify-Grenze,
/// gespeichert über Neustarts).
async fn sleep_import(State(s): S, _p: Paired, Json(b): Json<SleepImportBody>) -> ApiResult {
    let id = b.album_id.trim();
    let valid = !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_');
    if !valid {
        return Err(ApiError::bad("Ungültiges Album"));
    }
    if s.db().is_read_only() {
        return Err(LibError::ReadOnly.into());
    }
    let name: String = b
        .name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or(id)
        .chars()
        .take(80)
        .collect();
    let req = ImportRequest {
        artist_id: id.to_owned(),
        name: name.trim().to_owned(),
        sleep: true,
        auto_follow: false,
        skip_music: false,
        selected: None,
        deselected: None,
        image_url: None,
        attempts: 0,
        waiting_since: None,
    };
    let job = spawn_import(&s, req, false)?;
    Ok(Json(json!({ "job": job })))
}

async fn sleep_order(State(s): S, _p: Paired, Json(b): Json<OrderBody>) -> ApiResult {
    if b.ids.len() > 10_000 {
        return Err(ApiError::bad("zu viele Einträge"));
    }
    s.db().set_sleep_order(&b.ids)?;
    Ok(Json(json!({ "ok": true })))
}

/// Aus der Liste nehmen. Eigene Folge (von Spotify geholt): samt Kapiteln,
/// Hörstand und unbenutzten Covern löschen und das Gerät neu laden lassen
/// (es stoppt ein gerade laufendes, gelöschtes Hörbuch). Folge einer Figur:
/// bleibt dort, am Gerät ändert sich nichts. War es das zuletzt gewählte
/// Hörbuch, wird die Wahl geleert (Einstellung ans Gerät).
async fn remove_sleep(State(s): S, _p: Paired, Path(id): Path<i64>) -> ApiResult {
    let (r, settings) = {
        // nicht warten, wenn gerade ein Import läuft (Cover könnten gerade
        // entstehen; die Runtime hat nur einen Thread)
        let _g = match s.catalog_lock.try_lock() {
            Ok(g) => g,
            Err(std::sync::TryLockError::Poisoned(p)) => p.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => {
                return Err(ApiError::new(
                    StatusCode::CONFLICT,
                    "busy",
                    "Gerade läuft ein Import, bitte gleich noch einmal",
                ));
            }
        };
        let mut db = s.db();
        if db.is_read_only() {
            return Err(LibError::ReadOnly.into());
        }
        let r = import::remove_sleep_item(&mut db, &s.cfg.covers_dir, id)?;
        let settings = if db.settings()?.sleep_episode == Some(id) {
            db.set_setting(lib_settings::KEY_SLEEP_EPISODE, "")?;
            Some(db.settings()?)
        } else {
            None
        };
        (r, settings)
    };
    log::info!(
        "Einschlafhörbuch {id} aus der Liste genommen{}",
        if r.episode_deleted {
            " und gelöscht"
        } else {
            ""
        }
    );
    if let Some(st) = settings {
        s.emit(WebEvent::SettingsChanged(st));
    }
    // Folge gelöscht: Gerät lädt neu (und stoppt sie, falls sie gerade läuft)
    if r.episode_deleted {
        s.emit(WebEvent::LibraryChanged { toast: None });
    }
    Ok(Json(json!({ "ok": true, "deleted": r.episode_deleted })))
}

// ---------------------------------------------------------------- Einstellungen

/// Nacht mit Einschlafhörbuch für die Eltern-App (`sleep_status`): nur die
/// Nacht des laufenden bzw. nächsten Morgens, sonst `null`. Eine beendete
/// Nacht nur, solange dieser Morgen gestartet ist (nach „Start zurücknehmen“
/// zeigt die App wieder „Heute Abend“, nicht „für heute aus“). Ohne sichere
/// Uhrzeit (wie bei `wake_*`) keine Uhrzeit und kein Rest; eine beendete
/// Nacht lässt sich dann keinem Abend zuordnen (`null`). Best effort:
/// Lesefehler → Log und `null` ([`sleep_status_or_null`]).
fn sleep_status(
    s: &Shared,
    db: &Library,
    w: &lib_settings::WakeSettings,
    now: Option<&cassetto_library::wake::LocalTime>,
) -> Result<Value, LibError> {
    let Some(session) = db
        .setting(lib_settings::KEY_SLEEP_SESSION)?
        .and_then(|v| lib_settings::SleepSession::parse(&v))
    else {
        return Ok(Value::Null);
    };
    let tonight = now.map(|n| cassetto_library::wake::current_morning(n, w) == session.morning);
    match tonight {
        Some(false) => return Ok(Value::Null),
        None if session.ended => return Ok(Value::Null),
        _ if session.ended && w.start != Some(session.morning) => return Ok(Value::Null),
        _ => {}
    }
    // Titel und Cover wie in der Liste; gelöschte Folge: ohne
    let item = db
        .sleep_items()?
        .into_iter()
        .find(|i| i.episode.id == session.episode);
    let episode = match &item {
        Some(i) => Some(i.episode.clone()),
        None => match db.episode(session.episode) {
            Ok(e) => Some(e),
            Err(LibError::NotFound) => None,
            Err(e) => return Err(e),
        },
    };
    let (c1, c2) = match (&item, &episode) {
        (Some(i), Some(e)) if i.figure.is_some() => db
            .character(e.character_id)
            .map(|c| (c.color1, c.color2))
            .unwrap_or_else(|_| import::name_colors(&e.title)),
        (_, Some(e)) => import::name_colors(&e.title),
        _ => import::name_colors("?"),
    };
    // Rest bis zum Stopp (Beginn des Ausblendens), Uhrzeit des Cassetto
    let left = session.stop_at - s.now() as i64;
    let at = now.map(|n| cassetto_library::wake::hm(n.add_secs(left).minute()));
    let minutes = now.map(|_| (left.max(0) as u64).div_ceil(60));
    // Stopp erreicht bzw. von außen gestoppt (das Gerät setzt `stop_at` dann
    // sofort auf jetzt), aber noch nicht fertig: wird ausgeblendet (bis 60 s)
    let fading = !session.ended && !session.book_end && left <= 0;
    let text = if session.ended {
        "Hörbuch ist für heute aus".to_string()
    } else if fading {
        "Wird ausgeblendet …".to_string()
    } else if session.book_end {
        "Bis zum Hörbuchende".to_string()
    } else {
        match (&at, minutes) {
            (Some(at), Some(m)) => format!("Stopp um {at} · noch {m} Min"),
            _ => "Stopp-Zeit erst mit sicherer Uhrzeit".to_string(),
        }
    };
    let timed = !session.ended && !session.book_end;
    Ok(json!({
        "episode": session.episode,
        "title": episode.as_ref().map(|e| e.title.as_str()),
        "cover": episode.as_ref().and_then(|e| cover_url(s, e)),
        "c1": hex(c1),
        "c2": hex(c2),
        "book_end": session.book_end,
        // Uhrzeit des Stopps und Rest in Minuten (nur Stopp nach Minuten,
        // nur mit sicherer Uhrzeit)
        "stop_time": at.filter(|_| timed),
        "minutes_left": minutes.filter(|_| timed),
        // Stopp läuft (App sperrt „Hörbuch jetzt stoppen“), auch ohne Uhrzeit
        "fading": fading,
        "ended": session.ended,
        "text": text,
    }))
}

/// [`sleep_status`] ohne Fehler: Ein Lesefehler soll weder die Antwort noch
/// (nach dem Speichern) die Ereignisse ans Gerät verhindern.
fn sleep_status_or_null(
    s: &Shared,
    db: &Library,
    w: &lib_settings::WakeSettings,
    now: Option<&cassetto_library::wake::LocalTime>,
) -> Value {
    sleep_status(s, db, w, now).unwrap_or_else(|e| {
        log::warn!("Einschlafhörbuch: Zustand der Nacht nicht lesbar: {e}");
        Value::Null
    })
}

/// Sockellicht für die Eltern-App; ohne Lichtstreifen `null`.
fn light_json(s: &Shared, l: &LightSettings) -> Value {
    let link = s.light();
    if !link.available {
        return Value::Null;
    }
    let colors: Vec<String> = l.colors.iter().map(|c| light::format_color(*c)).collect();
    json!({
        "auto": l.auto,
        "auto_level": l.auto_level,
        "on": l.on,
        "effect": l.effect.as_str(),
        "colors": colors,
        "level": l.level,
        "seconds": l.seconds,
        "problem": link.problem,
        "colors_max": light::COLORS_MAX,
        "level_range": light::LEVEL_RANGE,
        "seconds_range": light::SECONDS_RANGE,
    })
}

fn settings_json(s: &Shared, st: &cassetto_library::Settings, sleep: Value) -> Value {
    let w = &st.wake;
    let now = s.wake_now();
    // Morgen, für den „Heute aus“ gilt (laufendes oder nächstes Fenster);
    // ohne sichere Uhrzeit keiner
    let morning = now
        .as_ref()
        .map(|n| cassetto_library::wake::current_morning(n, w));
    let start = now
        .as_ref()
        .map(|n| cassetto_library::wake::start_state(n, w));
    json!({
        "auto_pause_minutes": st.auto_pause_minutes,
        "resume_hours": st.resume_hours,
        "volume_levels": st.volume_levels,
        "volume_level": st.volume_level,
        "wake_enabled": w.enabled,
        "wake_time": lib_settings::format_hm(w.time),
        "wake_weekend_time": lib_settings::format_hm(w.weekend_time),
        "wake_red_minutes": w.red_minutes,
        "wake_green_minutes": w.green_minutes,
        "wake_skip": w.skip.map(|d| d.to_string()),
        "wake_morning": morning.map(|d| d.to_string()),
        "wake_skipped": morning.is_some() && w.skip == morning,
        // Texte wie am Gerät: „Di 08.12.“, Knopf „Heute aus“/„Morgen früh aus“
        "wake_morning_label": morning.map(cassetto_library::wake::day_label),
        "wake_skip_label": match (now.as_ref(), morning) {
            (Some(n), Some(m)) => cassetto_library::wake::skip_button(n, m, w.skip == Some(m)),
            _ => "Heute aus",
        },
        "wake_status": WakeStatus::of(now.as_ref(), w).text(),
        // „Jetzt starten“ wie am Gerät (ohne sichere Uhrzeit nicht)
        "wake_start": w.start.map(|d| d.to_string()),
        "wake_started": matches!(start, Some(StartState::Started { .. })),
        "wake_can_start": matches!(start, Some(StartState::Ready { .. } | StartState::Started { .. })),
        "wake_start_label": start.map_or("Jetzt starten", |st| st.texts().0),
        "wake_start_sub": start.map_or_else(|| "Erst mit sicherer Uhrzeit".to_string(), |st| st.texts().1),
        // Einschlafhörbuch: zuletzt gewählt (`null` = ohne), Stopp in Minuten (0 = Hörbuchende)
        "sleep_episode": st.sleep_episode,
        "sleep_stop": st.sleep_stop,
        // Nacht mit Hörbuch (siehe [`sleep_status`]), `null` ohne
        "sleep_status": sleep,
        // Sockellicht; `null` ohne eingebauten Lichtstreifen
        "light": light_json(s, &st.light),
        "options": {
            "auto_pause_minutes": lib_settings::AUTO_PAUSE_OPTIONS,
            "resume_hours": lib_settings::RESUME_HOURS_OPTIONS,
            "speaker_range": [lib_settings::SPEAKER_RANGE.0, lib_settings::SPEAKER_RANGE.1],
            "bt_range": [lib_settings::BT_RANGE.0, lib_settings::BT_RANGE.1],
            "wake_red_minutes": lib_settings::WAKE_RED_OPTIONS,
            "wake_green_minutes": lib_settings::WAKE_GREEN_OPTIONS,
            "sleep_stop": lib_settings::SLEEP_STOP_OPTIONS,
        }
    })
}

async fn settings(State(s): S, _p: Paired) -> ApiResult {
    let (st, sleep) = {
        let db = s.db();
        let st = db.settings()?;
        let sleep = sleep_status_or_null(&s, &db, &st.wake, s.wake_now().as_ref());
        (st, sleep)
    };
    Ok(Json(settings_json(&s, &st, sleep)))
}

/// `null` und fehlend unterscheiden (`wake_skip: null` nimmt „Heute aus“ zurück)
fn some_value<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Value>, D::Error> {
    Value::deserialize(d).map(Some)
}

#[derive(Deserialize)]
struct SettingsBody {
    auto_pause_minutes: Option<u32>,
    resume_hours: Option<u32>,
    volume_levels: Option<Vec<VolumeLevel>>,
    wake_enabled: Option<bool>,
    wake_time: Option<String>,
    wake_weekend_time: Option<String>,
    wake_red_minutes: Option<u32>,
    wake_green_minutes: Option<u32>,
    /// Datum des ausgesetzten Morgens (`YYYY-MM-DD`); `""`/`null`: zurücknehmen
    #[serde(default, deserialize_with = "some_value")]
    wake_skip: Option<Value>,
    /// „Heute aus“ für den Morgen, der beim Eintreffen läuft bzw. als nächstes
    /// kommt (`true`), oder zurücknehmen (`false`). Der Server bestimmt den
    /// Morgen wie das Gerät, ein veraltetes Datum der Seite spielt keine Rolle.
    wake_skip_current: Option<bool>,
    /// „Jetzt starten“ (`true`: Rot ab jetzt bis zur nächsten Aufstehzeit,
    /// schaltet an) bzw. zurücknehmen (`false`); Morgen bestimmt der Server.
    wake_start_current: Option<bool>,
    /// Einschlafhörbuch der letzten Wahl: Folgen-Id aus der Liste;
    /// `null`/`""` = ohne Hörbuch. Mit `wake_start_current: true` startet
    /// das Gerät diese Folge (fehlt das Feld: ohne Hörbuch).
    #[serde(default, deserialize_with = "some_value")]
    sleep_episode: Option<Value>,
    /// Stopp nach 15/30/45/60 Minuten oder 0 (am Ende des Hörbuchs)
    sleep_stop: Option<u32>,
    /// Sockellicht: nur die geänderten Felder
    light: Option<LightBody>,
}

#[derive(Deserialize)]
struct LightBody {
    auto: Option<bool>,
    auto_level: Option<u8>,
    on: Option<bool>,
    #[serde(flatten)]
    look: LookBody,
}

/// Aussehen des eigenen Lichts (Sockellicht und Nachtlicht)
#[derive(Deserialize)]
pub(crate) struct LookBody {
    effect: Option<String>,
    /// `#rrggbb`
    colors: Option<Vec<String>>,
    level: Option<u32>,
    seconds: Option<u32>,
}

fn within(v: u32, r: (u32, u32), what: &str) -> Result<u32, ApiError> {
    if (r.0..=r.1).contains(&v) {
        Ok(v)
    } else {
        Err(ApiError::bad(format!("{what}: {} bis {}", r.0, r.1)))
    }
}

impl LookBody {
    /// Prüfen und in `l` übernehmen. `name` steht vor den Fehlern.
    pub(crate) fn apply(
        &self,
        name: &str,
        l: &mut Look,
        seconds: (u32, u32),
    ) -> Result<(), ApiError> {
        if let Some(v) = &self.effect {
            l.effect = light::Effect::parse(v)
                .ok_or_else(|| ApiError::bad(format!("{name}: unbekannte Bewegung")))?;
        }
        if let Some(v) = &self.colors {
            l.colors = v
                .iter()
                .map(|c| light::parse_color(c))
                .collect::<Option<Vec<_>>>()
                .filter(|c| (1..=light::COLORS_MAX).contains(&c.len()))
                .ok_or_else(|| {
                    ApiError::bad(format!(
                        "{name}: 1 bis {} Farben als #rrggbb",
                        light::COLORS_MAX
                    ))
                })?;
        }
        if let Some(v) = self.level {
            l.level = within(v, light::LEVEL_RANGE, "Helligkeit in Prozent")?;
        }
        if let Some(v) = self.seconds {
            l.seconds = within(v, seconds, "Sekunden je Durchgang")?;
        }
        Ok(())
    }
}

impl LightBody {
    /// Prüfen und in `l` übernehmen.
    fn apply(&self, l: &mut LightSettings) -> Result<(), ApiError> {
        if let Some(v) = self.auto {
            l.auto = v;
        }
        if let Some(v) = self.auto_level {
            let max = light::AUTO_LEVEL_MAX;
            l.auto_level = within(v.into(), (0, max.into()), "Stufe des Sockellichts")? as u8;
        }
        if let Some(v) = self.on {
            l.on = v;
        }
        let mut look = Look {
            effect: l.effect,
            colors: std::mem::take(&mut l.colors),
            level: l.level,
            seconds: l.seconds,
        };
        self.look
            .apply("Sockellicht", &mut look, light::SECONDS_RANGE)?;
        l.effect = look.effect;
        l.colors = look.colors;
        l.level = look.level;
        l.seconds = look.seconds;
        Ok(())
    }
}

/// Aufstehlicht-Felder prüfen; `Ok`: nur die gesetzten Felder.
/// `wake_skip_current` ist hier noch offen (siehe [`resolve_skip`]).
fn wake_patch(b: &SettingsBody) -> Result<WakePatch, ApiError> {
    let time = |v: &Option<String>, what: &str| match v {
        None => Ok(None),
        Some(t) => lib_settings::parse_hm(t)
            .map(Some)
            .ok_or_else(|| ApiError::bad(format!("{what}: Uhrzeit als HH:MM (00:00–23:59)"))),
    };
    let time_v = time(&b.wake_time, "Aufstehen wochentags")?;
    let weekend = time(&b.wake_weekend_time, "Aufstehen am Wochenende")?;
    if let Some(v) = b.wake_red_minutes
        && !lib_settings::WAKE_RED_OPTIONS.contains(&v)
    {
        return Err(ApiError::bad(
            "Rot vorher: 0 (ab Start), 30, 60, 90, 120, 150 oder 180 Minuten",
        ));
    }
    if let Some(v) = b.wake_green_minutes
        && !lib_settings::WAKE_GREEN_OPTIONS.contains(&v)
    {
        return Err(ApiError::bad("Grün bleibt an: 15, 30, 60 oder 120 Minuten"));
    }
    if b.wake_skip.is_some() && b.wake_skip_current.is_some() {
        return Err(ApiError::bad(
            "Heute aus: entweder wake_skip oder wake_skip_current",
        ));
    }
    if b.wake_start_current == Some(true) && b.wake_enabled == Some(false) {
        return Err(ApiError::bad(
            "Jetzt starten und Ausschalten nicht in einer Anfrage",
        ));
    }
    if b.wake_start_current.is_some() && (b.wake_skip.is_some() || b.wake_skip_current.is_some()) {
        return Err(ApiError::bad(
            "Jetzt starten und Heute aus nicht in einer Anfrage",
        ));
    }
    let skip = match &b.wake_skip {
        None => None,
        Some(Value::Null) => Some(None),
        Some(Value::String(v)) if v.trim().is_empty() => Some(None),
        Some(Value::String(v)) => match cassetto_library::wake::Date::parse(v) {
            Some(d) => Some(Some(d)),
            None => return Err(ApiError::bad("Heute aus: Datum als JJJJ-MM-TT")),
        },
        Some(_) => return Err(ApiError::bad("Heute aus: Datum als JJJJ-MM-TT")),
    };
    Ok(WakePatch {
        enabled: b.wake_enabled,
        time: time_v,
        weekend_time: weekend,
        red_minutes: b.wake_red_minutes,
        green_minutes: b.wake_green_minutes,
        skip,
        start: None,
    })
}

/// „Jetzt starten“ endgültig (`wake_start_current`): Morgen und Erlaubnis wie
/// am Gerät ([`cassetto_library::wake::start_state`], mit den Zeiten dieser
/// Anfrage). Starten schaltet an und nimmt „Heute aus“ dieses Morgens zurück.
fn resolve_start(
    b: &SettingsBody,
    wake: &mut WakePatch,
    now: Option<&cassetto_library::wake::LocalTime>,
    s: &lib_settings::WakeSettings,
) -> Result<(), ApiError> {
    match b.wake_start_current {
        None => Ok(()),
        Some(false) => {
            wake.start = Some(None);
            Ok(())
        }
        Some(true) => {
            let Some(now) = now else {
                return Err(ApiError::new(
                    StatusCode::CONFLICT,
                    "unsynced",
                    "Die Uhrzeit am Cassetto ist noch nicht sicher – Starten geht erst danach",
                ));
            };
            match cassetto_library::wake::start_state(now, s) {
                StartState::Ready { morning, .. } | StartState::Started { morning, .. } => {
                    wake.start = Some(Some(morning));
                    if !s.enabled {
                        wake.enabled = Some(true);
                    }
                    if s.skip == Some(morning) {
                        wake.skip = Some(None);
                    }
                    Ok(())
                }
                StartState::TooEarly { from, .. } => Err(ApiError::new(
                    StatusCode::CONFLICT,
                    "too_early",
                    format!(
                        "Starten geht erst ab {} (höchstens {} h vor der Aufstehzeit)",
                        cassetto_library::wake::hm(from),
                        cassetto_library::wake::START_LEAD_MIN / 60
                    ),
                )),
                StartState::Done { .. } => Err(ApiError::new(
                    StatusCode::CONFLICT,
                    "done",
                    "Die Aufstehzeit ist schon vorbei – Starten geht erst für den nächsten Morgen",
                )),
            }
        }
    }
}

/// „Heute aus“ endgültig: `wake_skip_current` → Morgen zur Uhrzeit `now`
/// (wie [`cassetto_library::wake::current_morning`] am Gerät). Ein explizites
/// Datum vor diesem Morgen ist veraltet (Seite lange offen) und wird
/// abgewiesen, statt einen vergangenen Morgen auszusetzen.
fn resolve_skip(
    b: &SettingsBody,
    skip: Option<Option<cassetto_library::wake::Date>>,
    now: Option<&cassetto_library::wake::LocalTime>,
    s: &lib_settings::WakeSettings,
) -> Result<Option<Option<cassetto_library::wake::Date>>, ApiError> {
    let current = now.map(|n| cassetto_library::wake::current_morning(n, s));
    if let Some(on) = b.wake_skip_current {
        if !on {
            return Ok(Some(None));
        }
        let Some(m) = current else {
            return Err(ApiError::new(
                StatusCode::CONFLICT,
                "unsynced",
                "Die Uhrzeit am Cassetto ist noch nicht sicher – „Heute aus“ geht erst danach",
            ));
        };
        return Ok(Some(Some(m)));
    }
    if let (Some(Some(d)), Some(m)) = (skip, current)
        && d < m
    {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "stale",
            format!(
                "Der Morgen {} ist schon vorbei – Seite neu laden",
                cassetto_library::wake::day_label(d)
            ),
        ));
    }
    Ok(skip)
}

async fn save_settings(State(s): S, _p: Paired, Json(b): Json<SettingsBody>) -> ApiResult {
    if let Some(v) = b.auto_pause_minutes
        && !lib_settings::AUTO_PAUSE_OPTIONS.contains(&v)
    {
        return Err(ApiError::bad(
            "Auto-Pause: 15, 30, 60 oder 120 Minuten oder 0 (unbegrenzt)",
        ));
    }
    if let Some(v) = b.resume_hours
        && !lib_settings::RESUME_HOURS_OPTIONS.contains(&v)
    {
        return Err(ApiError::bad("Weiterhören: 12, 24, 48 oder 96 Stunden"));
    }
    if let Some(l) = &b.volume_levels {
        let (smin, smax) = lib_settings::SPEAKER_RANGE;
        let (bmin, bmax) = lib_settings::BT_RANGE;
        let ok = l.len() == 3
            && l.iter()
                .all(|v| (smin..=smax).contains(&v.speaker) && (bmin..=bmax).contains(&v.bt))
            && l.windows(2)
                .all(|w| w[0].speaker <= w[1].speaker && w[0].bt <= w[1].bt);
        if !ok {
            return Err(ApiError::bad(format!(
                "Lautstärke: drei aufsteigende Stufen, Lautsprecher {smin}–{smax} %, Bluetooth {bmin}–{bmax} %"
            )));
        }
    }
    if let Some(v) = b.sleep_stop
        && !lib_settings::SLEEP_STOP_OPTIONS.contains(&v)
    {
        return Err(ApiError::bad(
            "Hörbuch stoppt nach: 15, 30, 45 oder 60 Minuten oder 0 (bis zum Hörbuchende)",
        ));
    }
    let sleep_episode = match &b.sleep_episode {
        None => None,
        Some(Value::Null) => Some(None),
        Some(Value::String(v)) if v.trim().is_empty() => Some(None),
        Some(Value::Number(n)) if n.as_i64().is_some_and(|v| v > 0) => n.as_i64().map(Some),
        Some(_) => {
            return Err(ApiError::bad(
                "Einschlafhörbuch: Id aus der Liste oder leer",
            ));
        }
    };
    let mut wake = wake_patch(&b)?;
    let (st, sleep) = {
        let mut db = s.db();
        if let Some(Some(id)) = sleep_episode
            && !db.is_sleep_item(id)?
        {
            // inzwischen aus der Liste genommen oder gelöscht: Die Seite ist
            // veraltet, nichts gespeichert, nichts gestartet (auch kein Rot)
            return Err(ApiError::new(
                StatusCode::CONFLICT,
                "not_listed",
                if b.wake_start_current == Some(true) {
                    "Dieses Hörbuch steht nicht mehr in der Liste – nichts gestartet, auch kein Rot. Liste neu laden und noch einmal starten"
                } else {
                    "Dieses Hörbuch steht nicht mehr in der Liste – Liste neu laden"
                },
            ));
        }
        // „Heute aus“: Morgen erst jetzt bestimmen (unter der Sperre, mit den
        // neuen Zeiten dieser Anfrage), wie das Gerät beim Tippen
        let mut merged = db.settings()?.wake;
        wake.apply(&mut merged);
        let now = s.wake_now();
        wake.skip = resolve_skip(&b, wake.skip, now.as_ref(), &merged)?;
        // ausgesetzt bzw. ausgeschaltet: ein Start entfällt mit (wie am Gerät)
        if let Some(Some(m)) = wake.skip
            && merged.start == Some(m)
        {
            wake.start = Some(None);
        }
        if wake.enabled == Some(false) && merged.start.is_some() {
            wake.start = Some(None);
        }
        resolve_start(&b, &mut wake, now.as_ref(), &merged)?;
        let mut pairs: Vec<(&str, String)> = Vec::new();
        if let Some(v) = b.auto_pause_minutes {
            pairs.push((lib_settings::KEY_AUTO_PAUSE_MINUTES, v.to_string()));
        }
        if let Some(v) = b.resume_hours {
            pairs.push((lib_settings::KEY_RESUME_HOURS, v.to_string()));
        }
        if let Some(l) = &b.volume_levels {
            let arr = [l[0], l[1], l[2]];
            pairs.push((
                lib_settings::KEY_VOLUME_LEVELS,
                cassetto_library::Settings::volume_levels_json(&arr),
            ));
        }
        if let Some(v) = b.sleep_stop {
            pairs.push((lib_settings::KEY_SLEEP_STOP, v.to_string()));
        }
        if let Some(v) = sleep_episode {
            pairs.push((
                lib_settings::KEY_SLEEP_EPISODE,
                v.map(|id| id.to_string()).unwrap_or_default(),
            ));
        }
        // nur die geänderten Schlüssel (das Gerät schreibt seine selbst)
        pairs.extend(wake.pairs());
        // auch hier: Das Gerät schaltet das eigene Licht selbst aus
        if let Some(b) = &b.light {
            let before = db.settings()?.light;
            let mut l = before.clone();
            b.apply(&mut l)?;
            let old = before.to_pairs();
            pairs.extend(l.to_pairs().into_iter().filter(|p| !old.contains(p)));
        }
        // alle zusammen oder keiner
        db.set_settings(&pairs)?;
        let st = db.settings()?;
        // nach dem Speichern nur best effort: hält die Ereignisse nicht auf
        let sleep = sleep_status_or_null(&s, &db, &st.wake, now.as_ref());
        (st, sleep)
    };
    // „Jetzt starten“ mit Hörbuch: nur die Folge dieser Anfrage, nie eine
    // gespeicherte Wahl (das Rot nach Plan startet ohnehin nie eins)
    let book = match (b.wake_start_current, sleep_episode) {
        (Some(true), Some(Some(id))) => Some((id, st.sleep_stop)),
        _ => None,
    };
    s.emit(WebEvent::SettingsChanged(st.clone()));
    if !wake.is_empty() {
        s.lamps_changed();
        log::info!("Aufstehlicht in der Eltern-App geändert: {wake:?}");
        s.emit(WebEvent::WakeChanged(wake));
    }
    // erst nach dem Start (`WakeChanged`): Das Gerät verlangt einen für
    // diesen Morgen gestarteten Abend
    if let Some((episode, stop)) = book {
        log::info!("Einschlafhörbuch aus der Eltern-App: Folge {episode}, Stopp {stop}");
        s.emit(WebEvent::SleepStart { episode, stop });
    }
    Ok(Json(settings_json(&s, &st, sleep)))
}

/// „Hörbuch jetzt stoppen“: Das Gerät blendet aus (60 s), das Rot läuft
/// weiter. Nur, solange `sleep_session` nicht beendet ist; den Morgen prüft
/// der Server hier nicht (eine nicht beendete Nacht gibt es nur bis zur
/// Meldung des Players, nach einem Neustart hält das Gerät sie selbst an).
/// Die Nacht gilt erst als beendet, wenn das Gerät den Stopp fertig meldet;
/// ein zweiter Stopp während des Ausblendens ändert nichts.
async fn sleep_stop(State(s): S, _p: Paired) -> ApiResult {
    let session = s
        .db()
        .setting(lib_settings::KEY_SLEEP_SESSION)?
        .and_then(|v| lib_settings::SleepSession::parse(&v));
    let Some(session) = session.filter(|n| !n.ended) else {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "not_running",
            "Gerade läuft kein Einschlafhörbuch",
        ));
    };
    log::info!(
        "Einschlafhörbuch Folge {} in der Eltern-App gestoppt",
        session.episode
    );
    s.emit(WebEvent::SleepStop);
    Ok(Json(json!({ "ok": true })))
}

/// „10 s am Cassetto zeigen“: Das Gerät spielt „Zu früh“ → Übergang →
/// „Aufstehen“ mit dem gespeicherten Aussehen ab und kehrt dann zurück.
async fn wake_preview(State(s): S, _p: Paired) -> ApiResult {
    // dort weicht das Licht; die Vorschau käme nie an
    if s.device_settings_open() {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "busy",
            "Am Cassetto sind gerade die Einstellungen offen – erst dort schließen",
        ));
    }
    s.emit(WebEvent::WakePreview);
    Ok(Json(json!({ "ok": true })))
}

// ---------------------------------------------------------------- Updates

fn read_channel(s: &Shared) -> Option<String> {
    let path = s.cfg.paths.config_file();
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            log::error!(
                "{}: keine Leserechte, Kanal unbekannt (erwartet 0644)",
                path.display()
            );
            return None;
        }
        Err(_) => return None,
    };
    text.lines().find_map(|l| {
        let (k, v) = l.split_once('=')?;
        (k.trim() == "channel").then(|| v.trim().trim_matches('"').to_owned())
    })
}

/// `systemctl is-active <unit>` = activating/active
fn unit_running(unit: &str) -> bool {
    matches!(
        unit_state(unit).as_str(),
        "activating" | "active" | "reloading"
    )
}

fn updater_running() -> bool {
    unit_running("cassetto-update.service")
}

fn covers_usage(dir: &std::path::Path) -> (u64, u64) {
    let mut files = 0;
    let mut bytes = 0;
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            if let Ok(m) = e.metadata()
                && m.is_file()
            {
                files += 1;
                bytes += m.len();
            }
        }
    }
    (files, bytes)
}

async fn update_status(State(s): S, _p: Paired) -> ApiResult {
    let s2 = s.clone();
    let (running, channel, (cover_files, cover_bytes)) = tokio::task::spawn_blocking(move || {
        (
            updater_running(),
            read_channel(&s2),
            covers_usage(&s2.cfg.covers_dir),
        )
    })
    .await
    .unwrap_or((false, None, (0, 0)));
    let status: Option<Value> = std::fs::read(s.cfg.paths.status_file())
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok());
    let request = s.cfg.paths.run_app.join("update-request");
    Ok(Json(json!({
        "version": s.cfg.version,
        "channel": channel,
        "status": status,
        "running": running,
        "requested": request.exists(),
        "supported": s.cfg.paths.run_app.is_dir(),
        "storage": { "cover_files": cover_files, "cover_bytes": cover_bytes },
    })))
}

/// „Jetzt aktualisieren“: legt `/run/cassetto/update-request` an;
/// `cassetto-update.path` startet daraufhin `cassetto-update.service` (als root).
async fn request_update(State(s): S, _p: Paired) -> ApiResult {
    let dir = &s.cfg.paths.run_app;
    if !dir.is_dir() {
        return Err(ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "unsupported",
            "Updates gibt es nur auf dem Gerät",
        ));
    }
    let p = dir.join("update-request");
    std::fs::write(&p, format!("{}\n", cassetto_library::unix_now())).map_err(|e| {
        log::error!("{}: {e}", p.display());
        ApiError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "write",
            "Update-Anforderung nicht möglich",
        )
    })?;
    log::info!("Update angefordert ({})", p.display());
    s.emit(WebEvent::UpdateRequested);
    Ok(Json(json!({ "ok": true })))
}

// ---------------------------------------------------------------- Handys

async fn devices(State(s): S, p: Paired) -> ApiResult {
    let list: Vec<Value> = s
        .db()
        .devices()?
        .into_iter()
        .map(|d| {
            json!({
                "id": d.id, "name": d.name, "user_agent": d.user_agent,
                "created_at": d.created_at, "last_seen": d.last_seen,
                "current": d.id == p.device_id,
            })
        })
        .collect();
    Ok(Json(json!({ "devices": list })))
}

async fn delete_device(State(s): S, p: Paired, Path(id): Path<i64>) -> Result<Response, ApiError> {
    s.db().delete_device(id)?;
    log::info!("Kopplung: Handy {id} entfernt");
    let body = Json(json!({ "ok": true, "self": id == p.device_id }));
    if id == p.device_id {
        Ok(([(header::SET_COOKIE, security::clear_cookie())], body).into_response())
    } else {
        Ok(body.into_response())
    }
}

// ---------------------------------------------------------------- System (Phase 4)

/// WLAN- und Bluetooth-Status für „Gerät“ (nur anzeigen; verwalten am Gerät).
async fn system_status(State(s): S, _p: Paired) -> ApiResult {
    let Some(sys) = s.system() else {
        return Ok(Json(json!({ "available": false })));
    };
    let st = sys.state();
    let audio = st.bt.connected_audio().map(|d| d.name.clone());
    Ok(Json(json!({
        "available": true,
        "wifi": {
            "available": st.wifi.available,
            "connected": st.wifi.link.connected,
            "ssid": st.wifi.link.ssid,
            "ip": st.wifi.link.ip,
            "signal": st.wifi.link.signal,
            "saved": st.wifi.saved.iter().map(|n| n.ssid.clone()).collect::<Vec<_>>(),
            "setup": st.setup.phase,
        },
        "bluetooth": {
            "available": st.bt.available,
            "powered": st.bt.powered,
            "connected": audio,
            "paired": st.bt.devices.iter().filter(|d| d.paired).map(|d| json!({
                "name": d.name, "connected": d.connected, "audio": d.audio,
            })).collect::<Vec<_>>(),
        },
        // Ton über Bluetooth kommt mit dem Audio-Stack (docs/entwicklung.md „Bluetooth-Ton“)
        "output": "speaker",
    })))
}

/// „Herunterfahren“: über logind; Antwort erst, wenn der Auftrag angenommen
/// ist. Nicht während eines Updates oder seines Probestarts: Ausschalten
/// mittendrin bricht es ab bzw. rollt die neue Version zurück.
async fn power_off(State(s): S, _p: Paired) -> ApiResult {
    let Some(sys) = s.system().cloned() else {
        return Err(ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "unsupported",
            "Herunterfahren gibt es nur auf dem Gerät",
        ));
    };
    let request = s.cfg.paths.run_app.join("update-request");
    // systemctl und D-Bus (bis 10 s) blockieren; `false`: Update läuft
    let accepted = tokio::task::spawn_blocking(move || {
        if request.exists() || updater_running() || unit_running("cassetto-trial.service") {
            return Ok(false);
        }
        sys.power_off().map(|()| true)
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()));
    match accepted {
        Ok(true) => {}
        Ok(false) => {
            return Err(ApiError::new(
                StatusCode::CONFLICT,
                "updating",
                "Der Cassetto installiert gerade ein Update – bitte erst fertig werden lassen",
            ));
        }
        Err(e) => {
            log::error!("Herunterfahren nicht möglich: {e}");
            return Err(ApiError::new(
                StatusCode::INTERNAL_SERVER_ERROR,
                "power",
                "Herunterfahren nicht möglich",
            ));
        }
    }
    log::info!("Herunterfahren aus der Eltern-App");
    s.emit(WebEvent::PowerOff);
    Ok(Json(json!({ "ok": true })))
}

// ---------------------------------------------------------------- Spotify (Phase 5)

/// `systemctl is-active <unit>` (Text, z. B. `active`, `inactive`, `failed`)
fn unit_state(unit: &str) -> String {
    std::process::Command::new("systemctl")
        .args(["is-active", unit])
        .stderr(std::process::Stdio::null())
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default()
}

/// Spotify-Status für „Gerät“: Quelle, Soloist-Dienst, Anmeldung, Build-Alter
/// und letzte Erneuerung (`/var/lib/cassetto/soloist/state/status.json`).
async fn spotify_status(State(s): S, _p: Paired) -> ApiResult {
    let paths = s.cfg.paths.clone();
    let (service, key, status) = tokio::task::spawn_blocking(move || {
        let status: Option<cassetto_common::status::SoloistStatus> =
            cassetto_common::status::read_json_limited(
                &paths.soloist_status(),
                cassetto_common::status::STATUS_LIMIT,
            )
            .ok()
            .flatten();
        (
            unit_state("cassetto-soloist.service"),
            paths.soloist_key().exists(),
            status,
        )
    })
    .await
    .unwrap_or_default();
    let now = cassetto_library::unix_now().max(0) as u64;
    let build = status.as_ref().and_then(|st| st.build_time);
    let age_days = build.map(|b| now.saturating_sub(b) / 86_400);
    let link = s.spotify();
    Ok(Json(json!({
        "source": s.provider.source_kind(),
        "soloist": {
            "key": key,
            "service": service,
            "connected": link.map(|l| l.connected),
            "logged_in": link.map(|l| l.logged_in),
            "active": link.map(|l| l.active),
            "age_days": age_days,
            "expires_in_days": age_days.map(|a| 90u64.saturating_sub(a)),
            "status": status,
        },
    })))
}

fn not_in_setup() -> ApiError {
    ApiError::new(
        StatusCode::NOT_FOUND,
        "no_setup",
        "Die WLAN-Einrichtung läuft gerade nicht. Am Cassetto: Logo „cassetto“ 3 s halten → WLAN → Neues Netz",
    )
}

/// Liegt `ip` im Netz des Hotspots (NetworkManager „shared“: 10.42.0.0/24)?
pub(crate) fn in_hotspot_net(ip: IpAddr) -> bool {
    let v4 = match ip {
        IpAddr::V4(v4) => Some(v4),
        IpAddr::V6(v6) => v6.to_ipv4_mapped(),
    };
    v4.is_some_and(|v| v.octets()[..3] == [10, 42, 0])
}

type Peer = Option<Extension<ConnectInfo<SocketAddr>>>;

/// Einrichtung erreichbar? Hotspot läuft und die Anfrage kommt aus seinem
/// Netz (nicht aus dem Heimnetz, falls der Cassetto dort noch hängt).
fn portal_for(s: &Shared, peer: &Peer) -> Result<cassetto_system::SystemHandle, ApiError> {
    let sys = s.system().ok_or_else(not_in_setup)?;
    let from_hotspot = peer
        .as_ref()
        .is_some_and(|Extension(ConnectInfo(a))| in_hotspot_net(a.ip()));
    if !sys.portal_active() || !from_hotspot {
        return Err(not_in_setup());
    }
    Ok(sys.clone())
}

/// Einrichtungsseite: Netze in Reichweite und Stand der Verbindung.
async fn setup_state(State(s): S, peer: Peer) -> ApiResult {
    let sys = portal_for(&s, &peer)?;
    let st = sys.state().setup;
    Ok(Json(json!({
        "phase": st.phase,
        "networks": st.networks,
        "target": st.target,
        "error": st.error,
        "ends_in_s": st.ends_in_s,
    })))
}

#[derive(Deserialize)]
struct SetupBody {
    ssid: String,
    #[serde(default)]
    password: String,
}

/// Einrichtungsseite: mit diesem Netz verbinden. Antwortet sofort; danach
/// endet der Hotspot (das Handy verliert die Verbindung).
async fn setup_connect(State(s): S, peer: Peer, Json(b): Json<SetupBody>) -> ApiResult {
    let sys = portal_for(&s, &peer)?;
    let ssid = b.ssid.trim().to_owned();
    sys.portal_connect(&ssid, &b.password)
        .map_err(|e| ApiError::new(StatusCode::BAD_REQUEST, "input", e))?;
    log::info!("Einrichtungsseite: verbinde mit {ssid}");
    Ok(Json(json!({ "ok": true, "ssid": ssid })))
}
