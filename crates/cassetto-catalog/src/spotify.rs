//! Spotify Web-API mit Client-Credentials (App ohne Benutzer).
//!
//! Zugangsdaten: `/etc/cassetto/spotify-client.toml`
//!
//! ```toml
//! client_id = "…"
//! client_secret = "…"
//! ```
//!
//! Fehlt die Datei, melden alle Aufrufe [`CatalogError::MissingCredentials`]
//! („Spotify-Zugang fehlt noch“). Sie wird bei jedem neuen Token neu gelesen:
//! Eine nachträglich angelegte Datei wirkt ohne Neustart.
//!
//! Endpunkte (am 23.11.2026 mit echten Zugangsdaten geprüft):
//! - `POST https://accounts.spotify.com/api/token` (grant_type=client_credentials)
//! - `GET /v1/search?type=artist&market=DE&limit=10` – höchstens 10 Treffer
//!   (`limit` 11 → 400 „Invalid limit“). Künstler ohne `genres`,
//!   `popularity`, `followers` (seit Februar 2026 entfernt).
//! - `GET /v1/artists/{id}/albums?include_groups=album,single&market=DE&limit=10`
//!   – Standard sind nur noch 5 je Seite, 20/50 → 400. Reihenfolge: erst
//!   Alben, dann Singles, jeweils neueste zuerst. Ohne `album_group` und
//!   `available_markets`, dafür `is_playable` (Markt DE).
//!   **Stark begrenzt:** Nach ≈ 100 Seiten in kurzer Zeit kam 429 mit
//!   `Retry-After` ≈ 24 h – nur für diesen Endpunkt (Suche und Kapitel gingen
//!   weiter). Deshalb ([`AlbumLimits`], dauerhaft in
//!   `<App-Daten>/spotify-limits.json`, übersteht Neustarts):
//!   - `Retry-After` wird gespeichert; bis dahin lehnt der Cassetto jede
//!     Albenliste sofort ab, ohne Spotify zu fragen.
//!   - eigenes Budget: höchstens [`ALBUM_PAGES_PER_HOUR`] Seiten je Stunde
//!     und [`ALBUM_PAGES_PER_DAY`] je Tag; reicht es für eine ganze Liste
//!     nicht (Gesamtzahl aus Seite 1), wird gar nicht erst weitergeblättert.
//!     Passt sie nie (Seite 1 und der Rest zusammen mehr als eine Stunde
//!     Budget, über 390 Alben): [`CatalogError::TooManyAlbums`], warten
//!     hilft dann nicht.
//!   - 10 je Seite; die angenommene Seitengröße wird gemerkt. Nur wenn 10
//!     noch nie angenommen wurde, einmal Spotifys Standard (5) versuchen
//!     (doppelt so viele Seiten, zählt voll ins Budget); nach 7 Tagen wird 10
//!     erneut probiert.
//!   - Vorschau nur Seite 1 und Gesamtzahl
//!     ([`CatalogProvider::artist_albums_preview`]); die ganze Liste erst
//!     beim Import (oder „Auswählen“), danach 1 h im Speicher.
//!   - ganze Listen bleiben auf der Karte
//!     ([`SpotifyProvider::with_album_cache_dir`],
//!     `<App-Daten>/spotify-albums/<Künstler-ID>.json`, höchstens
//!     [`ALBUM_STORE_FILES`] Dateien, die ältesten fallen heraus). Zuletzt
//!     geprüft vor < 1 h: ohne Abfrage. Bis 7 Tage nach dem Laden: nur
//!     Seite 1 holen (eine Abfrage); sind Gesamtzahl und die Alben auf
//!     Seite 1 gleich, gilt die gespeicherte Liste weiter, sonst wird die
//!     ganze Liste neu geladen (beim Import; die Vorschau zeigt dann nur
//!     Seite 1). Ist die Grenze bei dieser Prüfung erreicht, gilt die
//!     gespeicherte Liste trotzdem (lieber etwas alt als gar nicht; nicht
//!     für den wöchentlichen Abgleich,
//!     [`CatalogProvider::artist_albums_checked`]). Älter
//!     als 7 Tage: ganz neu laden. Unlesbare Dateien zählen als fehlend.
//!     Ohne Ordner nur im Speicher wie oben.
//!   - der tägliche Abgleich liest nur die neuesten Seiten
//!     ([`CatalogProvider::artist_albums_since`]), höchstens zwei Figuren
//!     je Takt (`import::sync_all`).
//! - `GET /v1/albums/{id}/tracks?market=DE&limit=50` (seitenweise über `next`)
//! - `GET /v1/artists/{id}` – nur fürs Bild der Figur, wenn die Eltern-App
//!   keine Bild-Adresse aus der Suche mitschickt (bzw. eine fremde) und beim
//!   Nachladen für ältere Figuren ([`crate::import::backfill_images`]).
//!   Eigener Endpunkt, zählt nicht ins Seitenbudget der Albenliste.
//! - Bilder (Cover, Künstlerbilder) nur von Spotifys CDN
//!   ([`cover_host_allowed`]), ohne Weiterleitungen (eine 3xx-Antwort gilt
//!   als unbrauchbares Bild), höchstens 4 MB.
//!
//! Einschlafhörbücher (**noch nicht mit echtem Konto geprüft**, Form nach der
//! Web-API-Referenz):
//! - `GET /v1/search?q=…&type=album&market=DE&limit=10` – nur Alben, keine
//!   Hörbücher (`spotify:audiobook:`); `null`-Einträge werden übersprungen.
//! - `GET /v1/albums/{id}?market=DE` – ein Album beim Import.
//!
//! Beide zählen nicht ins Seitenbudget der Albenliste; 429 wie überall (kurz
//! warten, sonst `RateLimited`).
//!
//! Nicht abspielbare Alben/Kapitel (`is_playable: false`) werden
//! weggelassen: Spotify überspringt sie beim Abspielen, die Kapitelliste
//! passt so zur Warteschlange von Soloist.
//!
//! 401: Token verwerfen, einmal neu holen. 429: `Retry-After` abwarten, wenn
//! es kurz ist (höchstens [`SpotifyProvider::max_wait`]), sonst
//! [`CatalogError::RateLimited`].

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::http::{Http, UreqHttp, base64, encode_query};
use crate::{Album, AlbumPreview, AlbumTrack, Artist, CatalogError, CatalogProvider, FoundAlbum};

pub const CREDENTIALS_PATH: &str = "/etc/cassetto/spotify-client.toml";
pub const API: &str = "https://api.spotify.com/v1";
pub const ACCOUNTS: &str = "https://accounts.spotify.com/api/token";

/// Suche: höchstens 10 Treffer (Spotify-Grenze seit Februar 2026)
pub const SEARCH_LIMIT: u32 = 10;
const JSON_LIMIT: u64 = 4 * 1024 * 1024;
const COVER_LIMIT: u64 = 4 * 1024 * 1024;
/// Schutz gegen endloses Blättern
const MAX_PAGES: usize = 100;
/// Alben je Seite (Höchstwert seit Februar 2026; Standard wäre 5)
pub const ALBUM_PAGE: u32 = 10;
/// Kapitel je Seite (Höchstwert)
pub const TRACK_PAGE: u32 = 50;
/// Pause zwischen zwei Seiten der Albenliste (schont das Limit)
pub const PAGE_PAUSE: Duration = Duration::from_millis(250);
/// Spotifys Standardgröße ohne `limit`
pub const SMALL_ALBUM_PAGE: u32 = 5;
/// So lange gilt eine geladene Albenliste (Vorschau → Import)
pub const ALBUM_CACHE_TTL: Duration = Duration::from_secs(60 * 60);
const ALBUM_CACHE_SIZE: usize = 4;
/// Gespeicherte ganze Albenliste: so lange nur mit Seite 1 prüfen, danach
/// ganz neu laden
pub const ALBUM_STORE_MAX_AGE: Duration = Duration::from_secs(7 * 86_400);
/// höchstens so viele gespeicherte Albenlisten (je Künstler eine Datei)
pub const ALBUM_STORE_FILES: usize = 100;
/// größere Dateien gelten als kaputt
const ALBUM_STORE_LIMIT: u64 = 8 * 1024 * 1024;
/// Eigenes Budget für Seiten der Albenliste (konservativ: ≈ 100 Seiten in
/// kurzer Zeit führten zu 24 h Sperre)
pub const ALBUM_PAGES_PER_HOUR: usize = 40;
pub const ALBUM_PAGES_PER_DAY: usize = 150;
/// Gemerkte kleinere Seitengröße: nach so vielen Sekunden 10 erneut probieren
const REPROBE_PAGE_SIZE_S: u64 = 7 * 86_400;
/// Längste gespeicherte Sperre (gegen kaputte Uhr/Antwort)
const MAX_BLOCK_S: u64 = 48 * 3600;
const HOUR: u64 = 3600;
const DAY: u64 = 86_400;
/// Meldung von `get_json` bei HTTP 400
const BAD_REQUEST: &str = "Spotify: HTTP 400";

#[derive(Debug, Clone, Deserialize)]
pub struct Credentials {
    pub client_id: String,
    pub client_secret: String,
}

type Sleeper = Box<dyn Fn(Duration) + Send + Sync>;
type Clock = Box<dyn Fn() -> u64 + Send + Sync>;

/// Dauerhafter Stand der Grenzen für die Albenliste.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, Deserialize)]
pub struct AlbumLimits {
    /// Unix-Zeit, bis zu der Spotify die Albenliste gesperrt hat (`Retry-After`)
    #[serde(default)]
    pub blocked_until: u64,
    /// Zeitpunkte der Seitenabrufe der letzten 24 h
    #[serde(default)]
    pub pages: Vec<u64>,
    /// zuletzt angenommene Seitengröße und seit wann
    #[serde(default)]
    pub page_size: Option<u32>,
    #[serde(default)]
    pub page_size_at: u64,
}

impl AlbumLimits {
    /// Alte (und unmögliche: Uhr zurückgestellt) Einträge entfernen.
    fn prune(&mut self, now: u64) {
        self.pages.retain(|&t| t + DAY > now && t <= now + DAY);
        if self.blocked_until > now + MAX_BLOCK_S {
            self.blocked_until = now + MAX_BLOCK_S;
        }
    }

    fn used(&self, now: u64, window: u64) -> usize {
        self.pages.iter().filter(|&&t| t + window > now).count()
    }

    /// Wartezeit (Sekunden), bis `n` weitere Seiten ins Budget passen;
    /// 0 = sofort. Gesperrt (`Retry-After`): bis dahin.
    pub fn wait_for(&self, now: u64, n: usize) -> u64 {
        if self.blocked_until > now {
            return self.blocked_until - now;
        }
        // stündlich höchstens das Stundenbudget prüfen (größere Listen
        // brauchen ohnehin mehrere Stunden; das Tagesbudget gilt voll)
        let fits = |t: u64| {
            self.used(t, HOUR) + n.min(ALBUM_PAGES_PER_HOUR) <= ALBUM_PAGES_PER_HOUR
                && self.used(t, DAY) + n <= ALBUM_PAGES_PER_DAY
        };
        if fits(now) {
            return 0;
        }
        if n > ALBUM_PAGES_PER_DAY {
            return DAY;
        }
        // frühester Zeitpunkt, zu dem genug alte Abrufe herausgefallen sind
        let mut candidates: Vec<u64> = self
            .pages
            .iter()
            .flat_map(|&t| [t + HOUR, t + DAY])
            .filter(|&t| t > now)
            .collect();
        candidates.sort_unstable();
        candidates
            .into_iter()
            .find(|&t| fits(t))
            .map_or(DAY, |t| t - now)
    }
}

/// Gespeicherte ganze Albenliste eines Künstlers (`spotify-albums/<id>.json`).
#[derive(Debug, Clone, serde::Serialize, Deserialize)]
struct StoredAlbums {
    albums: Vec<Album>,
    /// Gesamtzahl bei Spotify (Seite 1)
    total: u32,
    /// Seitengröße beim Laden und die (abspielbaren) Alben auf Seite 1:
    /// die Prüfung holt Seite 1 genauso und vergleicht
    page_size: u32,
    first_page: Vec<String>,
    /// Unix-Zeit: ganz geladen bzw. zuletzt mit Seite 1 geprüft
    fetched_at: u64,
    checked_at: u64,
}

impl StoredAlbums {
    /// Zuletzt geprüft vor weniger als 1 h (gilt ohne Abfrage)
    fn fresh(&self, now: u64) -> bool {
        self.usable(now) && now.saturating_sub(self.checked_at) < ALBUM_CACHE_TTL.as_secs()
    }

    /// Höchstens 7 Tage alt (Uhr zurückgestellt: nicht mehr verwenden)
    fn usable(&self, now: u64) -> bool {
        self.fetched_at <= now + HOUR
            && self.checked_at <= now + HOUR
            && now.saturating_sub(self.fetched_at) < ALBUM_STORE_MAX_AGE.as_secs()
    }

    fn preview(&self) -> AlbumPreview {
        AlbumPreview {
            albums: self.albums.clone(),
            total: self.total,
            complete: true,
        }
    }
}

/// Erste Seite der Albenliste, wie geholt.
struct FirstPage {
    page: Page<AlbumJson>,
    size: u32,
}

impl FirstPage {
    fn total(&self) -> u32 {
        self.page.total.unwrap_or(self.page.items.len() as u32)
    }

    /// Abspielbare Alben auf Seite 1 (Vergleich mit der gespeicherten Liste)
    fn ids(&self) -> Vec<String> {
        self.page
            .items
            .iter()
            .filter(|a| valid_id(&a.id) && a.is_playable != Some(false))
            .map(|a| a.id.clone())
            .collect()
    }

    /// Passt die gespeicherte Liste noch (gleiche Gesamtzahl, gleiche Seite 1)?
    fn matches(&self, s: &StoredAlbums) -> bool {
        self.size == s.page_size && self.total() == s.total && self.ids() == s.first_page
    }
}

pub struct SpotifyProvider {
    http: Box<dyn Http>,
    credentials_path: PathBuf,
    api: String,
    accounts: String,
    token: Mutex<Option<(String, Instant)>>,
    /// zuletzt geladene Albenlisten (Künstler, Unix-Zeit, Vorschau)
    albums_cache: Mutex<Vec<(String, u64, AlbumPreview)>>,
    /// ganze Albenlisten auf der Karte (ohne: nur im Speicher)
    album_dir: Option<PathBuf>,
    /// Grenzen der Albenliste (und wo sie gespeichert werden)
    limits: Mutex<AlbumLimits>,
    limits_path: Option<PathBuf>,
    /// so lange wird bei 429 an Ort und Stelle gewartet
    pub max_wait: Duration,
    sleep: Sleeper,
    now: Clock,
}

#[derive(Deserialize)]
struct Image {
    url: String,
    #[serde(default)]
    width: Option<u32>,
}

#[derive(Deserialize)]
struct Page<T> {
    items: Vec<T>,
    #[serde(default)]
    next: Option<String>,
    #[serde(default)]
    total: Option<u32>,
}

#[derive(Deserialize)]
struct SearchResponse {
    artists: Page<ArtistJson>,
}

/// Albensuche (Einschlafhörbücher). Spotify liefert in Suchergebnissen
/// gelegentlich `null` statt eines Eintrags.
#[derive(Deserialize)]
struct AlbumSearchResponse {
    albums: Page<Option<AlbumHitJson>>,
}

/// Album mit Künstlern (Suche, `GET /v1/albums/{id}`).
#[derive(Deserialize)]
struct AlbumHitJson {
    #[serde(flatten)]
    album: AlbumJson,
    #[serde(default)]
    artists: Vec<NameJson>,
}

#[derive(Deserialize)]
struct NameJson {
    #[serde(default)]
    name: String,
}

impl AlbumHitJson {
    fn into_found(self) -> Option<FoundAlbum> {
        let artist = self
            .artists
            .iter()
            .map(|a| a.name.trim())
            .filter(|n| !n.is_empty())
            .collect::<Vec<_>>()
            .join(", ");
        Some(FoundAlbum {
            album: self.album.into_album()?,
            artist,
        })
    }
}

#[derive(Deserialize)]
struct ArtistJson {
    id: String,
    name: String,
    #[serde(default)]
    images: Vec<Image>,
    #[serde(default)]
    genres: Vec<String>,
}

#[derive(Deserialize)]
struct AlbumJson {
    id: String,
    uri: String,
    name: String,
    #[serde(default)]
    release_date: Option<String>,
    #[serde(default)]
    total_tracks: u32,
    #[serde(default)]
    images: Vec<Image>,
    /// mit `market`: in Deutschland abspielbar (fehlt: ja)
    #[serde(default)]
    is_playable: Option<bool>,
}

#[derive(Deserialize)]
struct TrackJson {
    uri: String,
    name: String,
    duration_ms: i64,
    #[serde(default)]
    is_playable: Option<bool>,
}

impl AlbumJson {
    fn into_album(self) -> Option<Album> {
        if !valid_id(&self.id) || self.is_playable == Some(false) {
            return None;
        }
        Some(Album {
            image_url: largest(&self.images),
            id: self.id,
            uri: self.uri,
            name: self.name,
            release_date: self.release_date,
            total_tracks: self.total_tracks,
        })
    }
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    #[serde(default = "default_expiry")]
    expires_in: u64,
}

fn default_expiry() -> u64 {
    3600
}

fn largest(images: &[Image]) -> Option<String> {
    images
        .iter()
        .max_by_key(|i| i.width.unwrap_or(0))
        .map(|i| i.url.clone())
}

impl SpotifyProvider {
    /// Bilddatei (Cover, Künstlerbild) laden, nur von Spotifys CDN, ohne
    /// Weiterleitungen ([`Http::get_image`]) und höchstens [`COVER_LIMIT`]
    /// groß. `None`: fremder Host oder 404. Kein Netz oder Bild-Server
    /// gestört (5xx): `Offline`; Rate-Limit: `RateLimited`; sonst ist nur
    /// dieses Bild unbrauchbar ([`CatalogError::BadImage`]: anderer Status,
    /// Weiterleitung, zu groß).
    fn image(&self, url: &str) -> Result<Option<Vec<u8>>, CatalogError> {
        if !cover_host_allowed(url) {
            log::warn!("Bild von fremdem Host übersprungen: {url}");
            return Ok(None);
        }
        let r = self.http.get_image(url, COVER_LIMIT).map_err(|e| {
            if e.too_large {
                CatalogError::BadImage(e.message)
            } else {
                CatalogError::Offline(e.message)
            }
        })?;
        match r.status {
            200..=299 => Ok(Some(r.body)),
            404 => Ok(None),
            429 => Err(CatalogError::RateLimited(Duration::from_secs(
                r.retry_after.unwrap_or(1),
            ))),
            s @ 500..=599 => Err(CatalogError::Offline(format!("Bild-Server: HTTP {s}"))),
            s => Err(CatalogError::BadImage(format!("HTTP {s}"))),
        }
    }

    pub fn new() -> Self {
        Self::with(
            Box::new(UreqHttp::default()),
            PathBuf::from(CREDENTIALS_PATH),
            API,
            ACCOUNTS,
        )
    }

    /// Für Tests: eigene HTTP-Schicht, Zugangsdatei und Adressen.
    pub fn with(http: Box<dyn Http>, credentials: PathBuf, api: &str, accounts: &str) -> Self {
        Self {
            http,
            credentials_path: credentials,
            api: api.trim_end_matches('/').to_owned(),
            accounts: accounts.to_owned(),
            token: Mutex::new(None),
            albums_cache: Mutex::new(Vec::new()),
            album_dir: None,
            limits: Mutex::new(AlbumLimits::default()),
            limits_path: None,
            max_wait: Duration::from_secs(5),
            sleep: Box::new(std::thread::sleep),
            now: Box::new(unix_now),
        }
    }

    /// Für Tests: Warten bei 429 nicht wirklich schlafen.
    pub fn with_sleeper(mut self, f: impl Fn(Duration) + Send + Sync + 'static) -> Self {
        self.sleep = Box::new(f);
        self
    }

    /// Für Tests: eigene Uhr (Unix-Sekunden).
    pub fn with_clock(mut self, f: impl Fn() -> u64 + Send + Sync + 'static) -> Self {
        self.now = Box::new(f);
        self
    }

    /// Grenzen der Albenliste in `path` speichern (und von dort laden). Ohne:
    /// nur im Speicher.
    pub fn with_limits_file(mut self, path: PathBuf) -> Self {
        let limits = match std::fs::read(&path) {
            Ok(b) => serde_json::from_slice(&b).unwrap_or_else(|e| {
                log::warn!("{}: unlesbar ({e}), beginne leer", path.display());
                AlbumLimits::default()
            }),
            Err(_) => AlbumLimits::default(),
        };
        self.limits = Mutex::new(limits);
        self.limits_path = Some(path);
        self
    }

    /// Ganze Albenlisten in `dir` speichern (je Künstler eine Datei) und von
    /// dort wiederverwenden. Ohne: nur im Speicher (1 h).
    pub fn with_album_cache_dir(mut self, dir: PathBuf) -> Self {
        self.album_dir = Some(dir);
        self
    }

    /// Aktueller Stand der Grenzen (Anzeige, Tests).
    pub fn album_limits(&self) -> AlbumLimits {
        self.limits
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn save_limits(&self, l: &AlbumLimits) {
        let Some(p) = &self.limits_path else {
            return;
        };
        match serde_json::to_vec(l) {
            Ok(b) => {
                if let Err(e) = write_file(p, &b) {
                    log::warn!("{}: {e}", p.display());
                }
            }
            Err(e) => log::warn!("Spotify-Grenzen: {e}"),
        }
    }

    /// Vor jeder Seite der Albenliste: gesperrt oder Budget aufgebraucht →
    /// sofort `RateLimited`, sonst den Abruf zählen.
    fn album_gate(&self) -> Result<(), CatalogError> {
        let now = (self.now)();
        let mut l = self.limits.lock().unwrap_or_else(|e| e.into_inner());
        l.prune(now);
        let wait = l.wait_for(now, 1);
        if wait > 0 {
            log::info!("Spotify: Albenliste erst in {wait} s wieder (Grenze)");
            return Err(CatalogError::RateLimited(Duration::from_secs(wait)));
        }
        l.pages.push(now);
        self.save_limits(&l);
        Ok(())
    }

    /// Passen `n` weitere Seiten jetzt ins Budget? Sonst `RateLimited`.
    fn album_budget(&self, n: usize) -> Result<(), CatalogError> {
        let now = (self.now)();
        let mut l = self.limits.lock().unwrap_or_else(|e| e.into_inner());
        l.prune(now);
        match l.wait_for(now, n) {
            0 => Ok(()),
            w => {
                log::info!("Spotify: {n} weitere Seiten der Albenliste passen erst in {w} s");
                Err(CatalogError::RateLimited(Duration::from_secs(w)))
            }
        }
    }

    /// Spotify hat die Albenliste gesperrt: merken.
    fn album_blocked(&self, d: Duration) {
        let now = (self.now)();
        let mut l = self.limits.lock().unwrap_or_else(|e| e.into_inner());
        l.blocked_until = l.blocked_until.max(now + d.as_secs().min(MAX_BLOCK_S));
        log::warn!(
            "Spotify sperrt die Albenliste für {} s (gespeichert)",
            d.as_secs()
        );
        self.save_limits(&l);
    }

    /// Seitengröße für die Albenliste: die gemerkte, nach 7 Tagen wieder 10.
    fn album_page_size(&self) -> u32 {
        let now = (self.now)();
        let l = self.limits.lock().unwrap_or_else(|e| e.into_inner());
        match l.page_size {
            Some(n)
                if n < ALBUM_PAGE && now.saturating_sub(l.page_size_at) < REPROBE_PAGE_SIZE_S =>
            {
                n
            }
            _ => ALBUM_PAGE,
        }
    }

    fn page_size_proven(&self, n: u32) -> bool {
        self.limits
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .page_size
            == Some(n)
    }

    fn accept_page_size(&self, n: u32) {
        let now = (self.now)();
        let mut l = self.limits.lock().unwrap_or_else(|e| e.into_inner());
        if l.page_size != Some(n) {
            l.page_size = Some(n);
            l.page_size_at = now;
            self.save_limits(&l);
        }
    }

    pub fn credentials(&self) -> Result<Credentials, CatalogError> {
        let text = match std::fs::read_to_string(&self.credentials_path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                log::error!(
                    "{}: keine Leserechte (erwartet root:cassetto 640)",
                    self.credentials_path.display()
                );
                return Err(CatalogError::MissingCredentials);
            }
            Err(_) => return Err(CatalogError::MissingCredentials),
        };
        let c: Credentials = toml::from_str(&text).map_err(|e| {
            // wie falsche Zugangsdaten: nichts geht, nichts vermerken
            CatalogError::BadCredentials(credentials_error(&self.credentials_path, &text, &e))
        })?;
        if c.client_id.trim().is_empty() || c.client_secret.trim().is_empty() {
            return Err(CatalogError::MissingCredentials);
        }
        Ok(c)
    }

    /// true, wenn die Zugangsdatei da und lesbar ist (Anzeige in der App).
    pub fn has_credentials(&self) -> bool {
        self.credentials().is_ok()
    }

    fn clear_token(&self) {
        *self.token.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    fn token(&self) -> Result<String, CatalogError> {
        let mut guard = self.token.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((t, until)) = guard.as_ref()
            && Instant::now() < *until
        {
            return Ok(t.clone());
        }
        let c = self.credentials()?;
        let basic = base64(format!("{}:{}", c.client_id.trim(), c.client_secret.trim()).as_bytes());
        let mut waits = 0;
        loop {
            let r = self
                .http
                .post_form(&self.accounts, &basic, "grant_type=client_credentials")
                .map_err(|e| CatalogError::Offline(e.message))?;
            match r.status {
                200..=299 => {
                    let t: TokenResponse = serde_json::from_slice(&r.body)
                        .map_err(|e| CatalogError::Other(format!("Spotify-Token unlesbar: {e}")))?;
                    // eine Minute Reserve
                    let until = Instant::now()
                        + Duration::from_secs(t.expires_in.saturating_sub(60).max(30));
                    *guard = Some((t.access_token.clone(), until));
                    return Ok(t.access_token);
                }
                // Zugang selbst abgelehnt (nicht eine einzelne Abfrage)
                400 | 401 | 403 => {
                    return Err(CatalogError::BadCredentials(
                        "Client-ID oder Client-Secret falsch".into(),
                    ));
                }
                429 => {
                    let d = Duration::from_secs(r.retry_after.unwrap_or(1));
                    if d <= self.max_wait && waits < 3 {
                        waits += 1;
                        (self.sleep)(d);
                        continue;
                    }
                    return Err(CatalogError::RateLimited(d));
                }
                s => return Err(CatalogError::Offline(format!("Anmeldung: HTTP {s}"))),
            }
        }
    }

    fn get_json<T: DeserializeOwned>(&self, url: &str) -> Result<T, CatalogError> {
        let mut refreshed = false;
        let mut waits = 0;
        loop {
            let token = self.token()?;
            let r = self
                .http
                .get(url, Some(&token), JSON_LIMIT)
                .map_err(|e| CatalogError::Offline(e.message))?;
            match r.status {
                200..=299 => {
                    return serde_json::from_slice(&r.body).map_err(|e| {
                        CatalogError::Other(format!("Spotify-Antwort unlesbar: {e}"))
                    });
                }
                401 if !refreshed => {
                    log::info!("Spotify: Token abgelaufen, hole ein neues");
                    self.clear_token();
                    refreshed = true;
                }
                401 | 403 => {
                    return Err(CatalogError::Unauthorized(format!("HTTP {}", r.status)));
                }
                404 => return Err(CatalogError::NotFound),
                400 => return Err(CatalogError::Other(BAD_REQUEST.into())),
                429 => {
                    let d = Duration::from_secs(r.retry_after.unwrap_or(1));
                    if d <= self.max_wait && waits < 3 {
                        log::info!("Spotify: 429, warte {} s", d.as_secs());
                        waits += 1;
                        (self.sleep)(d);
                    } else {
                        return Err(CatalogError::RateLimited(d));
                    }
                }
                s @ 500..=599 => {
                    return Err(CatalogError::Offline(format!("Spotify-Fehler HTTP {s}")));
                }
                s => return Err(CatalogError::Other(format!("Spotify: HTTP {s}"))),
            }
        }
    }

    /// Alle Seiten einer Liste (folgt `next`, nur innerhalb der API-Adresse).
    fn all_pages<T: DeserializeOwned>(&self, first: String) -> Result<Vec<T>, CatalogError> {
        self.pages_until(first, Duration::ZERO, |_| false)
    }

    /// Seiten holen, bis `done(seite)` wahr ist oder keine mehr kommt;
    /// `pause` zwischen zwei Seiten.
    fn pages_until<T: DeserializeOwned>(
        &self,
        first: String,
        pause: Duration,
        mut done: impl FnMut(&[T]) -> bool,
    ) -> Result<Vec<T>, CatalogError> {
        let mut out = Vec::new();
        let mut url = Some(first);
        let mut pages = 0;
        while let Some(u) = url.take() {
            pages += 1;
            if pages > MAX_PAGES {
                log::warn!("Spotify: mehr als {MAX_PAGES} Seiten, breche ab");
                break;
            }
            if pages > 1 && !pause.is_zero() {
                (self.sleep)(pause);
            }
            let page: Page<T> = self.get_json(&u)?;
            let stop = done(&page.items);
            out.extend(page.items);
            if stop {
                break;
            }
            url = page.next.filter(|n| n.starts_with(&self.api));
        }
        Ok(out)
    }

    /// Eine Seite der Albenliste (Grenzen geprüft und gezählt; eine lange
    /// 429-Sperre wird gespeichert).
    fn album_page(&self, url: &str) -> Result<Page<AlbumJson>, CatalogError> {
        self.album_gate()?;
        self.get_json(url).inspect_err(|e| {
            if let CatalogError::RateLimited(d) = e {
                self.album_blocked(*d);
            }
        })
    }

    /// Erste Seite der Albenliste mit der gemerkten Seitengröße (lehnt
    /// Spotify 10 ab und wurde 10 noch nie angenommen: einmal ohne `limit`).
    fn first_album_page(&self, artist_id: &str, groups: &str) -> Result<FirstPage, CatalogError> {
        let base = format!(
            "{}/artists/{artist_id}/albums?include_groups={groups}&market=DE",
            self.api
        );
        let size = self.album_page_size();
        match self.album_page(&format!("{base}&limit={size}")) {
            Err(CatalogError::Other(m))
                if m == BAD_REQUEST && size > SMALL_ALBUM_PAGE && !self.page_size_proven(size) =>
            {
                log::warn!(
                    "Spotify: limit={size} abgelehnt, nehme die Standardgröße ({SMALL_ALBUM_PAGE})"
                );
                let page = self.album_page(&base)?;
                self.accept_page_size(SMALL_ALBUM_PAGE);
                Ok(FirstPage {
                    page,
                    size: SMALL_ALBUM_PAGE,
                })
            }
            r => {
                let page = r?;
                self.accept_page_size(size);
                Ok(FirstPage { page, size })
            }
        }
    }

    /// Albenliste: erste Seite ([`Self::first_album_page`]), dann weiter über
    /// `next` ([`Self::more_album_pages`]).
    fn album_pages(
        &self,
        artist_id: &str,
        groups: &str,
        mode: Pages<impl FnMut(&[AlbumJson]) -> bool>,
    ) -> Result<(Vec<Album>, u32, bool), CatalogError> {
        let first = self.first_album_page(artist_id, groups)?;
        self.more_album_pages(first.page, mode)
    }

    /// Ab einer schon geholten ersten Seite weiterblättern. `mode`: nur
    /// Seite 1, alle (vorher Budget für alle prüfen) oder bis `done(seite)`.
    fn more_album_pages(
        &self,
        first: Page<AlbumJson>,
        mode: Pages<impl FnMut(&[AlbumJson]) -> bool>,
    ) -> Result<(Vec<Album>, u32, bool), CatalogError> {
        let total = first.total.unwrap_or(first.items.len() as u32);
        let mut list = Vec::new();
        let mut next = first.next.filter(|n| n.starts_with(&self.api));
        let mut done = match mode {
            Pages::First => {
                list.extend(first.items);
                let complete = next.is_none();
                return Ok((collect_albums(list), total, complete));
            }
            Pages::All => {
                if next.is_some() {
                    let per = (first.items.len() as u32).max(1);
                    let rest = total.saturating_sub(per).div_ceil(per) as usize;
                    // Seite 1 zählt in derselben Stunde mit, beim nächsten
                    // Versuch womöglich doppelt (die vorige liegt noch in
                    // der Stunde): mehr Seiten passen nie, warten hilft nicht
                    let most = ALBUM_PAGES_PER_HOUR.min(ALBUM_PAGES_PER_DAY) - 1;
                    if rest + 1 > most {
                        log::warn!(
                            "Spotify: Albenliste mit {total} Alben braucht {} Seiten, höchstens {most} möglich",
                            rest + 1
                        );
                        return Err(CatalogError::TooManyAlbums {
                            total,
                            max: per * most as u32,
                        });
                    }
                    // Nicht anfangen, was das Budget nicht zu Ende bringt
                    self.album_budget(rest)?;
                }
                None
            }
            Pages::Until(f) => Some(f),
        };
        let stop = done.as_mut().is_some_and(|f| f(&first.items));
        list.extend(first.items);
        if stop {
            next = None;
        }
        let mut pages = 1;
        while let Some(u) = next.take() {
            pages += 1;
            if pages > MAX_PAGES {
                log::warn!("Spotify: mehr als {MAX_PAGES} Seiten, breche ab");
                break;
            }
            (self.sleep)(PAGE_PAUSE);
            let page = self.album_page(&u)?;
            let stop = done.as_mut().is_some_and(|f| f(&page.items));
            list.extend(page.items);
            if !stop {
                next = page.next.filter(|n| n.starts_with(&self.api));
            }
        }
        Ok((collect_albums(list), total, true))
    }

    fn cached(&self, artist_id: &str, complete_only: bool) -> Option<AlbumPreview> {
        let now = (self.now)();
        let cache = self.albums_cache.lock().unwrap_or_else(|e| e.into_inner());
        cache
            .iter()
            .find(|(a, t, p)| {
                a == artist_id && cache_fresh(*t, now) && (p.complete || !complete_only)
            })
            .map(|(_, _, p)| p.clone())
    }

    fn cache_albums(&self, artist_id: &str, p: &AlbumPreview) {
        let now = (self.now)();
        let mut cache = self.albums_cache.lock().unwrap_or_else(|e| e.into_inner());
        cache.retain(|(a, t, _)| a != artist_id && cache_fresh(*t, now));
        if cache.len() >= ALBUM_CACHE_SIZE {
            cache.remove(0);
        }
        cache.push((artist_id.to_owned(), now, p.clone()));
    }

    /// Datei der gespeicherten Albenliste (nur gültige IDs, nur mit Ordner).
    fn store_path(&self, artist_id: &str) -> Option<PathBuf> {
        let dir = self.album_dir.as_ref()?;
        valid_id(artist_id).then(|| dir.join(format!("{artist_id}.json")))
    }

    /// Gespeicherte ganze Albenliste; fehlt, unlesbar oder kaputt: `None`.
    fn stored(&self, artist_id: &str) -> Option<StoredAlbums> {
        let p = self.store_path(artist_id)?;
        let meta = std::fs::metadata(&p).ok()?;
        if meta.len() > ALBUM_STORE_LIMIT {
            log::warn!("{}: zu groß, ignoriert", p.display());
            return None;
        }
        let bytes = std::fs::read(&p)
            .map_err(|e| log::warn!("{}: unlesbar ({e}), ignoriert", p.display()))
            .ok()?;
        serde_json::from_slice(&bytes)
            .map_err(|e| log::warn!("{}: kaputt ({e}), ignoriert", p.display()))
            .ok()
    }

    /// Ganze Albenliste speichern (atomar) und alte Dateien ausdünnen.
    fn store(&self, artist_id: &str, s: &StoredAlbums) {
        let (Some(dir), Some(p)) = (&self.album_dir, self.store_path(artist_id)) else {
            return;
        };
        let r = std::fs::create_dir_all(dir).and_then(|()| {
            let b = serde_json::to_vec(s).map_err(std::io::Error::other)?;
            write_file(&p, &b)
        });
        match r {
            Ok(()) => prune_store(dir, &p),
            Err(e) => log::warn!("{}: {e}", p.display()),
        }
    }

    /// Ganze Liste fertig laden (ab Seite 1), merken und speichern.
    fn load_rest(&self, artist_id: &str, first: FirstPage) -> Result<AlbumPreview, CatalogError> {
        let (size, first_page) = (first.size, first.ids());
        let (albums, total, _) =
            self.more_album_pages(first.page, Pages::<fn(&[AlbumJson]) -> bool>::All)?;
        let p = AlbumPreview {
            albums,
            total,
            complete: true,
        };
        self.remember(artist_id, &p, size, first_page);
        Ok(p)
    }

    /// Ganze Liste im Speicher merken und (mit Ordner) speichern.
    fn remember(&self, artist_id: &str, p: &AlbumPreview, page_size: u32, first_page: Vec<String>) {
        self.cache_albums(artist_id, p);
        let now = (self.now)();
        self.store(
            artist_id,
            &StoredAlbums {
                albums: p.albums.clone(),
                total: p.total,
                page_size,
                first_page,
                fetched_at: now,
                checked_at: now,
            },
        );
    }

    /// Gespeicherte Liste ist geprüft und gilt weiter: Zeit merken.
    fn confirm(&self, artist_id: &str, mut s: StoredAlbums) -> AlbumPreview {
        s.checked_at = (self.now)();
        self.store(artist_id, &s);
        let p = s.preview();
        self.cache_albums(artist_id, &p);
        p
    }

    /// Gespeicherte ganze Liste, die ohne Abfrage gilt (< 1 h geprüft).
    fn stored_fresh(&self, artist_id: &str) -> Option<AlbumPreview> {
        let s = self.stored(artist_id)?;
        if !s.fresh((self.now)()) {
            return None;
        }
        log::info!("Spotify: Albenliste {artist_id} gespeichert, frisch geprüft");
        let p = s.preview();
        self.cache_albums(artist_id, &p);
        Some(p)
    }

    /// Ganze Albenliste: Speicher, gespeicherte Liste (mit Seite 1 geprüft)
    /// oder neu laden. `stale_ok`: ist die Prüfung an der Grenze nicht
    /// möglich, gilt die gespeicherte Liste trotzdem.
    fn full_albums(&self, artist_id: &str, stale_ok: bool) -> Result<Vec<Album>, CatalogError> {
        if !valid_id(artist_id) {
            return Err(CatalogError::NotFound);
        }
        if let Some(p) = self.cached(artist_id, true) {
            log::info!("Spotify: Albenliste {artist_id} aus dem Speicher");
            return Ok(p.albums);
        }
        let now = (self.now)();
        if let Some(s) = self.stored(artist_id).filter(|s| s.usable(now)) {
            if s.fresh(now) {
                log::info!("Spotify: Albenliste {artist_id} gespeichert, frisch geprüft");
                self.cache_albums(artist_id, &s.preview());
                return Ok(s.albums);
            }
            // gespeichert: nur Seite 1 prüfen
            match self.first_album_page(artist_id, "album,single") {
                Ok(first) if first.matches(&s) => {
                    log::info!("Spotify: Albenliste {artist_id} unverändert (gespeichert)");
                    return Ok(self.confirm(artist_id, s).albums);
                }
                Ok(first) => {
                    log::info!("Spotify: Albenliste {artist_id} geändert, lade sie neu");
                    return Ok(self.load_rest(artist_id, first)?.albums);
                }
                // nicht in den Speicher: ungeprüft
                Err(CatalogError::RateLimited(_)) if stale_ok => {
                    log::info!(
                        "Spotify: Albenliste {artist_id} nicht prüfbar (Grenze), nehme die gespeicherte"
                    );
                    return Ok(s.albums);
                }
                Err(e) => return Err(e),
            }
        }
        let first = self.first_album_page(artist_id, "album,single")?;
        Ok(self.load_rest(artist_id, first)?.albums)
    }
}

/// Eintrag im Speicher gilt 1 h (Uhr zurückgestellt: nicht mehr).
fn cache_fresh(t: u64, now: u64) -> bool {
    t <= now + HOUR && now.saturating_sub(t) < ALBUM_CACHE_TTL.as_secs()
}

/// Höchstens [`ALBUM_STORE_FILES`] gespeicherte Listen: die ältesten
/// (Änderungszeit) entfernen, nie `keep`.
fn prune_store(dir: &std::path::Path, keep: &std::path::Path) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let entries: Vec<_> = rd.flatten().collect();
    // Reste abgebrochener Schreibvorgänge (älter als eine Stunde)
    for e in &entries {
        let p = e.path();
        let old = e
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|d| d.as_secs() > HOUR);
        if old && p.extension().is_some_and(|x| x == "tmp") {
            let _ = std::fs::remove_file(&p);
        }
    }
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = entries
        .into_iter()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    if files.len() <= ALBUM_STORE_FILES {
        return;
    }
    files.sort();
    let extra = files.len() - ALBUM_STORE_FILES;
    for (_, p) in files.into_iter().filter(|(_, p)| p != keep).take(extra) {
        if let Err(e) = std::fs::remove_file(&p) {
            log::warn!("{}: {e}", p.display());
        }
    }
}

/// Welche Seiten [`SpotifyProvider::album_pages`] holt.
enum Pages<F> {
    First,
    All,
    Until(F),
}

fn collect_albums(list: Vec<AlbumJson>) -> Vec<Album> {
    list.into_iter().filter_map(AlbumJson::into_album).collect()
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Kleine Datei ersetzen (erst eine eigene Zwischendatei, dann umbenennen;
/// gleichzeitige Schreiber kommen sich nicht in die Quere).
fn write_file(p: &std::path::Path, data: &[u8]) -> std::io::Result<()> {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = p.with_extension(format!("json.{}-{n}.tmp", std::process::id()));
    std::fs::write(&tmp, data)
        .and_then(|()| std::fs::rename(&tmp, p))
        .inspect_err(|_| {
            let _ = std::fs::remove_file(&tmp);
        })
}

impl Default for SpotifyProvider {
    fn default() -> Self {
        Self::new()
    }
}

/// Spotify-IDs sind Base62; alles andere wird abgelehnt (landet in URLs
/// und Dateinamen).
pub fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

impl CatalogProvider for SpotifyProvider {
    fn source_kind(&self) -> &'static str {
        "spotify"
    }

    fn label(&self) -> &'static str {
        "Spotify"
    }

    fn artist_ref(&self, artist_id: &str) -> String {
        format!("spotify:artist:{artist_id}")
    }

    fn artist_id_from_ref<'a>(&self, source_ref: &'a str) -> Option<&'a str> {
        source_ref
            .strip_prefix("spotify:artist:")
            .filter(|id| valid_id(id))
    }

    fn search_artists(&self, query: &str) -> Result<Vec<Artist>, CatalogError> {
        let q = query.trim();
        if q.is_empty() {
            return Ok(Vec::new());
        }
        let url = format!(
            "{}/search?q={}&type=artist&market=DE&limit={SEARCH_LIMIT}",
            self.api,
            encode_query(q)
        );
        let r: SearchResponse = self.get_json(&url)?;
        Ok(r.artists
            .items
            .into_iter()
            .filter(|a| valid_id(&a.id))
            .take(SEARCH_LIMIT as usize)
            .map(|a| Artist {
                image_url: largest(&a.images),
                id: a.id,
                name: a.name,
                album_count: None,
                genres: a.genres,
            })
            .collect())
    }

    fn artist_albums(&self, artist_id: &str) -> Result<Vec<Album>, CatalogError> {
        self.full_albums(artist_id, true)
    }

    /// Wöchentlicher Abgleich: an der Grenze nicht auf die gespeicherte Liste
    /// ausweichen (`RateLimited`, `synced_at` bleibt, später noch einmal).
    fn artist_albums_checked(&self, artist_id: &str) -> Result<Vec<Album>, CatalogError> {
        self.full_albums(artist_id, false)
    }

    /// Nur Seite 1 und die Gesamtzahl (eine Abfrage); ganz, wenn die ganze
    /// Liste schon im Speicher ist, gespeichert und mit Seite 1 bestätigt
    /// oder auf eine Seite passt.
    fn artist_albums_preview(&self, artist_id: &str) -> Result<AlbumPreview, CatalogError> {
        if !valid_id(artist_id) {
            return Err(CatalogError::NotFound);
        }
        if let Some(p) = self.cached(artist_id, false) {
            return Ok(p);
        }
        let now = (self.now)();
        let stored = self.stored(artist_id).filter(|s| s.usable(now));
        if let Some(s) = stored.as_ref().filter(|s| s.fresh(now)) {
            let p = s.preview();
            self.cache_albums(artist_id, &p);
            return Ok(p);
        }
        let first = match (self.first_album_page(artist_id, "album,single"), &stored) {
            (Ok(f), _) => f,
            (Err(CatalogError::RateLimited(_)), Some(s)) => {
                log::info!(
                    "Spotify: Albenliste {artist_id} nicht prüfbar (Grenze), nehme die gespeicherte"
                );
                // nicht in den Speicher: ungeprüft
                return Ok(s.preview());
            }
            (Err(e), _) => return Err(e),
        };
        if let Some(s) = stored {
            if first.matches(&s) {
                log::info!("Spotify: Albenliste {artist_id} unverändert (gespeichert)");
                return Ok(self.confirm(artist_id, s));
            }
            // geändert: hier nicht ganz neu laden, nur Seite 1 zeigen
            log::info!("Spotify: Albenliste {artist_id} geändert");
        }
        let (size, ids) = (first.size, first.ids());
        let (albums, total, complete) =
            self.more_album_pages(first.page, Pages::<fn(&[AlbumJson]) -> bool>::First)?;
        let p = AlbumPreview {
            albums,
            total,
            complete,
        };
        if complete {
            self.remember(artist_id, &p, size, ids);
        } else {
            self.cache_albums(artist_id, &p);
        }
        Ok(p)
    }

    /// Je Gruppe (Alben, Singles) neueste zuerst: blättern, bis eine Seite
    /// mit einem Album vor `since` endet.
    fn artist_albums_since(
        &self,
        artist_id: &str,
        since: &str,
    ) -> Result<Vec<Album>, CatalogError> {
        if !valid_id(artist_id) {
            return Err(CatalogError::NotFound);
        }
        if let Some(p) = self
            .cached(artist_id, true)
            .or_else(|| self.stored_fresh(artist_id))
        {
            return Ok(p.albums);
        }
        let older = |page: &[AlbumJson]| {
            page.last()
                .is_some_and(|a| a.release_date.as_deref().unwrap_or("") < since)
        };
        let (mut list, _, _) = self.album_pages(artist_id, "album", Pages::Until(older))?;
        list.extend(
            self.album_pages(artist_id, "single", Pages::Until(older))?
                .0,
        );
        Ok(list)
    }

    /// Nur Alben (`type=album`), keine Hörbücher (`spotify:audiobook:`; ob
    /// Soloist sie spielt, ist offen). Nicht abspielbare fallen weg.
    fn search_albums(&self, query: &str) -> Result<Vec<FoundAlbum>, CatalogError> {
        let q = query.trim();
        if q.is_empty() {
            return Ok(Vec::new());
        }
        let url = format!(
            "{}/search?q={}&type=album&market=DE&limit={SEARCH_LIMIT}",
            self.api,
            encode_query(q)
        );
        let r: AlbumSearchResponse = self.get_json(&url)?;
        Ok(r.albums
            .items
            .into_iter()
            .flatten()
            .filter_map(AlbumHitJson::into_found)
            .take(SEARCH_LIMIT as usize)
            .collect())
    }

    /// `GET /v1/albums/{id}?market=DE`: eigener Endpunkt, zählt nicht ins
    /// Seitenbudget der Albenliste. Nicht abspielbar: `NotFound`.
    fn album(&self, album_id: &str) -> Result<FoundAlbum, CatalogError> {
        if !valid_id(album_id) {
            return Err(CatalogError::NotFound);
        }
        let a: AlbumHitJson =
            self.get_json(&format!("{}/albums/{album_id}?market=DE", self.api))?;
        a.into_found().ok_or(CatalogError::NotFound)
    }

    fn album_tracks(&self, album: &Album) -> Result<Vec<AlbumTrack>, CatalogError> {
        if !valid_id(&album.id) {
            return Err(CatalogError::NotFound);
        }
        let url = format!(
            "{}/albums/{}/tracks?market=DE&limit={TRACK_PAGE}",
            self.api, album.id
        );
        let list: Vec<TrackJson> = self.all_pages(url)?;
        Ok(list
            .into_iter()
            .filter(|t| t.is_playable != Some(false))
            .map(|t| AlbumTrack {
                uri: t.uri,
                name: t.name,
                duration_ms: t.duration_ms.max(0),
            })
            .collect())
    }

    fn cover(&self, album: &Album) -> Result<Option<Vec<u8>>, CatalogError> {
        let Some(url) = album.image_url.as_deref() else {
            return Ok(None);
        };
        self.image(url)
    }

    fn cover_key(&self, _artist_id: &str, album: &Album, _number: Option<i64>) -> String {
        format!("sp-{}", album.id)
    }

    /// Bild aus der Suche, wenn es von Spotifys CDN kommt; sonst (oder
    /// nicht mehr da bzw. unbrauchbar) einmal `GET /v1/artists/{id}` und das
    /// größte Bild.
    /// Nicht die Albenliste: zählt nicht ins Seitenbudget.
    fn artist_image(
        &self,
        artist_id: &str,
        image_url: Option<&str>,
    ) -> Result<Option<Vec<u8>>, CatalogError> {
        if !valid_id(artist_id) {
            return Err(CatalogError::NotFound);
        }
        // Adresse aus der Suche; veraltet oder unbrauchbar: den Künstler fragen
        if let Some(url) = image_url {
            match self.image(url) {
                Ok(Some(bytes)) => return Ok(Some(bytes)),
                Ok(None) => {}
                Err(CatalogError::BadImage(m)) => {
                    log::info!("Künstlerbild aus der Suche nicht nutzbar ({m}), frage Spotify");
                }
                Err(e) => return Err(e),
            }
        }
        let a: ArtistJson = self.get_json(&format!("{}/artists/{artist_id}", self.api))?;
        match largest(&a.images) {
            Some(url) => self.image(&url),
            None => Ok(None),
        }
    }

    fn artist_image_key(&self, artist_id: &str) -> String {
        format!("sp-artist-{artist_id}")
    }

    fn album_pause(&self) -> Duration {
        Duration::from_millis(150)
    }

    fn sleep(&self, d: Duration) {
        (self.sleep)(d)
    }
}

/// Feste Meldung für eine fehlerhafte Zugangsdatei: nur Pfad und Zeile,
/// nie der Inhalt (die toml-Meldung zitiert die Zeile, also womöglich das
/// Client-Secret, und landet sonst in Log und Eltern-App).
fn credentials_error(path: &std::path::Path, text: &str, e: &toml::de::Error) -> String {
    match e.span() {
        Some(span) => {
            let line = text[..span.start.min(text.len())].matches('\n').count() + 1;
            format!("{} fehlerhaft (Zeile {line})", path.display())
        }
        None => format!("{} fehlerhaft", path.display()),
    }
}

/// Cover nur von Spotifys Bild-CDN laden (`https://i.scdn.co/…`,
/// `https://*.scdn.co/…`, `https://*.spotifycdn.com/…`), nie von einer
/// beliebigen Adresse aus der API-Antwort.
pub fn cover_host_allowed(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    if host.contains(['@', ':']) {
        return false;
    }
    let host = host.to_ascii_lowercase();
    host == "i.scdn.co" || host.ends_with(".scdn.co") || host.ends_with(".spotifycdn.com")
}
