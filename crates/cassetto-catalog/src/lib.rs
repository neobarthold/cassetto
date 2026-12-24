//! Figuren suchen und importieren (Konzept Abschnitt 5).
//!
//! - [`CatalogProvider`]: Quelle für Suche, Alben und Kapitel. Umsetzungen:
//!   [`spotify::SpotifyProvider`] (Spotify Web-API, Client-Credentials) und
//!   [`sample::SampleCatalog`] (Beispielkatalog aus dem Prototyp, für die
//!   simulierte Quelle ohne Spotify-Zugang).
//! - [`title`]: Folgennummer aus dem Albumtitel, Lieder-/Sammel-Alben erkennen.
//! - [`import`]: Figur anlegen, Folgen mit Kapiteln und Covern speichern,
//!   täglicher Abgleich „Neue Folgen automatisch“; einzelnes Album als
//!   Einschlafhörbuch in die versteckte Figur „Einschlafen“.
//!
//! Alles hier ist blockierend und läuft in eigenen Threads (nie im
//! UI-Thread).

pub mod covers;
pub mod http;
pub mod import;
pub mod sample;
pub mod spotify;
pub mod title;

use std::time::Duration;

/// Ein Treffer der Suche: wird zur Figur.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Artist {
    /// ID beim Anbieter (Spotify-Künstler-ID bzw. Beispiel-ID)
    pub id: String,
    pub name: String,
    /// Bild des Künstlers (Eltern-App; beim Import wird es das Bild der
    /// Figur, siehe [`CatalogProvider::artist_image`])
    pub image_url: Option<String>,
    /// Zahl der Alben, wenn der Anbieter sie ohne Zusatzabfrage kennt
    pub album_count: Option<u32>,
    pub genres: Vec<String>,
}

/// Ein Album des Künstlers: wird zur Folge.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Album {
    pub id: String,
    /// z. B. `spotify:album:…`; Schlüssel der Folge in der Bibliothek
    pub uri: String,
    pub name: String,
    /// `YYYY`, `YYYY-MM` oder `YYYY-MM-DD`
    pub release_date: Option<String>,
    pub total_tracks: u32,
    /// größtes Cover (≥ 480 px, wenn vorhanden)
    pub image_url: Option<String>,
}

/// Ein Treffer der Albensuche (Einschlafhörbücher): wird zur Folge der
/// versteckten Figur „Einschlafen“.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct FoundAlbum {
    pub album: Album,
    /// Künstler, durch Komma getrennt (Anzeige)
    pub artist: String,
}

/// Vorschau der Albenliste (Import-Sheet): bei Spotify nur die erste Seite
/// und die Gesamtzahl, die ganze Liste erst beim Import.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlbumPreview {
    pub albums: Vec<Album>,
    /// Zahl der Alben und Singles beim Anbieter (auch nicht abspielbare)
    pub total: u32,
    /// `albums` ist die ganze Liste
    pub complete: bool,
}

/// Ein Kapitel (Track) eines Albums.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlbumTrack {
    pub uri: String,
    pub name: String,
    pub duration_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CatalogError {
    /// Zugangsdaten fehlen (`/etc/cassetto/spotify-client.toml`)
    MissingCredentials,
    /// Spotify lehnt diese Abfrage ab (401/403 auch nach neuem Token);
    /// kann einen einzelnen Künstler betreffen
    Unauthorized(String),
    /// Zugangsdaten falsch oder gesperrt (Token-Abfrage abgelehnt): keine
    /// Abfrage kann gelingen
    BadCredentials(String),
    /// Zu viele Anfragen; so lange warten
    RateLimited(Duration),
    /// Kein Netz / Anbieter nicht erreichbar
    Offline(String),
    /// Die ganze Albenliste passt nie ins eigene Budget (Spotify-Grenze);
    /// warten hilft nicht
    TooManyAlbums {
        total: u32,
        max: u32,
    },
    NotFound,
    /// Diese eine Bilddatei ist nicht nutzbar (HTTP-Status, Weiterleitung,
    /// zu groß); andere Bilder und Abfragen können gehen
    BadImage(String),
    Other(String),
}

impl std::fmt::Display for CatalogError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CatalogError::MissingCredentials => write!(f, "Spotify-Zugang fehlt noch"),
            CatalogError::Unauthorized(m) | CatalogError::BadCredentials(m) => {
                write!(f, "Spotify lehnt den Zugang ab ({m})")
            }
            CatalogError::RateLimited(d) => {
                let s = d.as_secs().max(1);
                let when = match s {
                    0..=120 => format!("in {s} s"),
                    121..=5399 => format!("in {} Minuten", s.div_ceil(60)),
                    _ => format!("in etwa {} Stunden", (s + 1800) / 3600),
                };
                write!(
                    f,
                    "Spotify bittet um eine Pause, bitte {when} noch einmal versuchen"
                )
            }
            CatalogError::Offline(m) => write!(f, "Keine Verbindung zu Spotify ({m})"),
            CatalogError::TooManyAlbums { total, max } => write!(
                f,
                "Zu viele Alben für Spotifys Grenze ({total}, höchstens {max} je Figur)"
            ),
            CatalogError::NotFound => write!(f, "Nicht gefunden"),
            CatalogError::BadImage(m) => write!(f, "Bild nicht nutzbar ({m})"),
            CatalogError::Other(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for CatalogError {}

/// Quelle für Suche und Import.
pub trait CatalogProvider: Send + Sync {
    /// `characters.source_kind` importierter Figuren (`spotify`, `sample`)
    fn source_kind(&self) -> &'static str;
    /// Name für die Eltern-App („Spotify“, „Beispielkatalog“)
    fn label(&self) -> &'static str;
    /// `characters.source_ref` für einen Künstler
    fn artist_ref(&self, artist_id: &str) -> String;
    /// Künstler-ID aus `source_ref` (für den Abgleich)
    fn artist_id_from_ref<'a>(&self, source_ref: &'a str) -> Option<&'a str>;
    /// höchstens 10 Treffer
    fn search_artists(&self, query: &str) -> Result<Vec<Artist>, CatalogError>;
    /// alle Alben und Singles (seitenweise geholt)
    fn artist_albums(&self, artist_id: &str) -> Result<Vec<Album>, CatalogError>;
    /// Vorschau für das Import-Sheet (Standard: die ganze Liste)
    fn artist_albums_preview(&self, artist_id: &str) -> Result<AlbumPreview, CatalogError> {
        let albums = self.artist_albums(artist_id)?;
        Ok(AlbumPreview {
            total: albums.len() as u32,
            albums,
            complete: true,
        })
    }
    /// Wie [`Self::artist_albums`], aber nie eine gespeicherte Liste, die
    /// gerade nicht geprüft werden konnte (wöchentlicher Abgleich: lieber
    /// später noch einmal). Standard: [`Self::artist_albums`].
    fn artist_albums_checked(&self, artist_id: &str) -> Result<Vec<Album>, CatalogError> {
        self.artist_albums(artist_id)
    }
    /// Mindestens alle Alben und Singles, die am oder nach `since`
    /// (`YYYY-MM-DD`) erschienen sind; darf mehr liefern. Für den täglichen
    /// Abgleich (Standard: alle).
    fn artist_albums_since(
        &self,
        artist_id: &str,
        since: &str,
    ) -> Result<Vec<Album>, CatalogError> {
        let _ = since;
        self.artist_albums(artist_id)
    }
    /// Alben suchen (Einschlafhörbücher), höchstens 10 Treffer. Nur Alben,
    /// keine Spotify-Hörbücher. Standard: keine (Anbieter ohne Albensuche).
    fn search_albums(&self, query: &str) -> Result<Vec<FoundAlbum>, CatalogError> {
        let _ = query;
        Ok(Vec::new())
    }
    /// Ein Album über seine ID (Import eines Einschlafhörbuchs; nicht die
    /// Albenliste eines Künstlers). Standard: [`CatalogError::NotFound`].
    fn album(&self, album_id: &str) -> Result<FoundAlbum, CatalogError> {
        let _ = album_id;
        Err(CatalogError::NotFound)
    }
    /// Kapitel in Abspielreihenfolge
    fn album_tracks(&self, album: &Album) -> Result<Vec<AlbumTrack>, CatalogError>;
    /// Cover als Bilddatei (JPEG/PNG); `None` = Anbieter liefert keins
    /// (Beispielkatalog: Cover entstehen auf dem Gerät)
    fn cover(&self, album: &Album) -> Result<Option<Vec<u8>>, CatalogError>;
    /// Cover-Schlüssel (Dateiname ohne Größe) für ein Album
    fn cover_key(&self, artist_id: &str, album: &Album, number: Option<i64>) -> String;
    /// Bild des Künstlers als Bilddatei (JPEG/PNG) fürs Bild der Figur.
    /// `image_url`: Adresse aus der Suche (darf fehlen; ein Anbieter lädt
    /// nur von seinen eigenen Bild-Servern). `None` = kein Bild (Standard:
    /// Anbieter ohne Bilder, die Kachel behält ihren Verlauf).
    fn artist_image(
        &self,
        artist_id: &str,
        image_url: Option<&str>,
    ) -> Result<Option<Vec<u8>>, CatalogError> {
        let _ = (artist_id, image_url);
        Ok(None)
    }
    /// Schlüssel (Dateiname ohne Größe) des Figurenbilds im Cover-Ordner
    fn artist_image_key(&self, artist_id: &str) -> String {
        format!("{}-artist-{artist_id}", self.source_kind())
    }
    /// Pause nach jedem Album beim Import (schont das Rate-Limit)
    fn album_pause(&self) -> std::time::Duration {
        std::time::Duration::ZERO
    }
    /// Warten (Rate-Limit beim Import); Tests ersetzen das
    fn sleep(&self, d: std::time::Duration) {
        std::thread::sleep(d)
    }
}
