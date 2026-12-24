//! Spotify-Anbieter gegen gespeicherte Antworten (Struktur nach der
//! offiziellen Web-API-Referenz): Suche, Paging, fehlender Zugang, 401 mit
//! neuem Token, 429 mit Retry-After, Import über den Spotify-Anbieter.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use cassetto_catalog::http::{Http, HttpResponse, NetError};
use cassetto_catalog::import::{self, ImportOptions};
use cassetto_catalog::spotify::SpotifyProvider;
use cassetto_catalog::{Artist, CatalogError, CatalogProvider};
use cassetto_library::Library;

const API: &str = "https://api.spotify.com/v1";
const ACCOUNTS: &str = "https://accounts.spotify.com/api/token";
const ARTIST: &str = "2aBcDeFgHiJkLmNoPqRsTu";

fn fixture(name: &str) -> Vec<u8> {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/spotify")
        .join(name);
    std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn ok(name: &str) -> HttpResponse {
    HttpResponse {
        status: 200,
        retry_after: None,
        body: fixture(name),
    }
}

fn status(code: u16, retry_after: Option<u64>) -> HttpResponse {
    HttpResponse {
        status: code,
        retry_after,
        body: b"{}".to_vec(),
    }
}

#[derive(Default)]
struct Calls {
    /// (Methode, URL, Bearer)
    log: Vec<(String, String, Option<String>)>,
}

/// Antworten je URL (exakt oder Präfix `…*`), der Reihe nach; die letzte
/// bleibt stehen. Unbekannte URLs: 404.
#[derive(Clone, Default)]
struct FakeHttp {
    routes: Arc<Mutex<HashMap<String, VecDeque<HttpResponse>>>>,
    calls: Arc<Mutex<Calls>>,
    offline: Arc<Mutex<bool>>,
}

impl FakeHttp {
    fn route(&self, url: &str, responses: Vec<HttpResponse>) {
        self.routes
            .lock()
            .unwrap()
            .insert(url.to_owned(), responses.into());
    }

    fn answer(&self, url: &str) -> HttpResponse {
        let mut routes = self.routes.lock().unwrap();
        let key = if routes.contains_key(url) {
            Some(url.to_owned())
        } else {
            routes
                .keys()
                .filter(|k| k.ends_with('*') && url.starts_with(&k[..k.len() - 1]))
                .max_by_key(|k| k.len())
                .cloned()
        };
        let Some(key) = key else {
            return status(404, None);
        };
        let q = routes.get_mut(&key).unwrap();
        if q.len() > 1 {
            q.pop_front().unwrap()
        } else {
            q.front().cloned().unwrap()
        }
    }

    /// Aufrufe genau dieser Adresse
    fn exact(&self, url: &str) -> usize {
        self.calls
            .lock()
            .unwrap()
            .log
            .iter()
            .filter(|(_, u, _)| u == url)
            .count()
    }

    fn count(&self, prefix: &str) -> usize {
        self.calls
            .lock()
            .unwrap()
            .log
            .iter()
            .filter(|(_, u, _)| u.starts_with(prefix))
            .count()
    }
}

impl Http for FakeHttp {
    fn get(&self, url: &str, bearer: Option<&str>, _limit: u64) -> Result<HttpResponse, NetError> {
        if *self.offline.lock().unwrap() {
            return Err(NetError::new("dns error: failed to lookup address"));
        }
        // wie UreqHttp bei einer Antwort über `limit`
        if url.contains("/zu-gross") {
            self.calls
                .lock()
                .unwrap()
                .log
                .push(("GET".into(), url.into(), None));
            return Err(NetError::too_large("Antwort größer als 4194304 Bytes"));
        }
        self.calls
            .lock()
            .unwrap()
            .log
            .push(("GET".into(), url.into(), bearer.map(str::to_owned)));
        Ok(self.answer(url))
    }

    fn post_form(&self, url: &str, basic: &str, body: &str) -> Result<HttpResponse, NetError> {
        if *self.offline.lock().unwrap() {
            return Err(NetError::new("dns error"));
        }
        assert_eq!(body, "grant_type=client_credentials");
        // client_id:client_secret = "id:secret"
        assert_eq!(basic, "aWQ6c2VjcmV0");
        self.calls
            .lock()
            .unwrap()
            .log
            .push(("POST".into(), url.into(), None));
        Ok(self.answer(url))
    }
}

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cassetto-spotify-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn with_credentials(name: &str) -> (PathBuf, PathBuf) {
    let dir = temp(name);
    let creds = dir.join("spotify-client.toml");
    std::fs::write(&creds, "client_id = \"id\"\nclient_secret = \"secret\"\n").unwrap();
    (dir, creds)
}

fn provider(http: &FakeHttp, creds: PathBuf) -> SpotifyProvider {
    SpotifyProvider::with(Box::new(http.clone()), creds, API, ACCOUNTS).with_sleeper(|_| {})
}

/// Albenliste wie die echte API (Stand 23.11.2026): 10 je Seite, `next`
/// mit Parametern in Spotifys Reihenfolge.
fn albums_routes(http: &FakeHttp) {
    let base = format!("{API}/artists/{ARTIST}/albums");
    http.route(
        &format!("{base}?include_groups=album,single&market=DE&limit=10"),
        vec![ok("albums-p1.json")],
    );
    http.route(
        &format!("{base}?offset=10&limit=10&market=DE&include_groups=album,single"),
        vec![ok("albums-p2.json")],
    );
}

#[test]
fn missing_credentials_are_reported_plainly() {
    let http = FakeHttp::default();
    let dir = temp("missing");
    let p = provider(&http, dir.join("fehlt.toml"));
    let e = p.search_artists("Kokosnuss").unwrap_err();
    assert_eq!(e, CatalogError::MissingCredentials);
    assert_eq!(e.to_string(), "Spotify-Zugang fehlt noch");
    assert!(!p.has_credentials());
    // keine einzige Anfrage ins Netz
    assert_eq!(http.calls.lock().unwrap().log.len(), 0);
    // leere Werte zählen als fehlend
    std::fs::write(
        dir.join("leer.toml"),
        "client_id = \"\"\nclient_secret = \"\"\n",
    )
    .unwrap();
    let p = provider(&http, dir.join("leer.toml"));
    assert_eq!(
        p.search_artists("x").unwrap_err(),
        CatalogError::MissingCredentials
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn broken_credentials_file_never_echoes_the_secret() {
    let http = FakeHttp::default();
    let dir = temp("broken");
    let f = dir.join("kaputt.toml");
    // fehlendes Anführungszeichen: toml zitiert sonst die Zeile samt Secret
    std::fs::write(
        &f,
        "client_id = \"id\"\nclient_secret = \"geheim-4711-xyz\n",
    )
    .unwrap();
    let p = provider(&http, f);
    let e = p.search_artists("x").unwrap_err();
    let msg = e.to_string();
    assert!(!msg.contains("geheim-4711-xyz"), "{msg}");
    assert!(!format!("{e:?}").contains("geheim"), "{e:?}");
    assert!(msg.contains("fehlerhaft (Zeile 2)"), "{msg}");
    assert_eq!(http.calls.lock().unwrap().log.len(), 0);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn search_returns_at_most_ten_artists_with_largest_image() {
    let http = FakeHttp::default();
    let (dir, creds) = with_credentials("search");
    http.route(ACCOUNTS, vec![ok("token.json")]);
    http.route(
        &format!("{API}/search?*"),
        vec![ok("search-kokosnuss.json")],
    );
    let p = provider(&http, creds);
    let r = p.search_artists("  Kokosnuss ").unwrap();
    assert_eq!(r.len(), 2);
    assert_eq!(r[0].id, ARTIST);
    assert_eq!(r[0].name, "Der kleine Drache Kokosnuss");
    assert_eq!(
        r[0].image_url.as_deref(),
        Some("https://i.scdn.co/image/ab6761610000e5eb0001")
    );
    assert_eq!(r[1].image_url, None);
    let calls = http.calls.lock().unwrap();
    let (_, url, bearer) = &calls.log[1];
    assert_eq!(
        url,
        &format!("{API}/search?q=Kokosnuss&type=artist&market=DE&limit=10")
    );
    assert_eq!(bearer.as_deref(), Some("BQDtokenEins"));
    drop(calls);
    // Token wird wiederverwendet
    p.search_artists("Kokosnuss").unwrap();
    assert_eq!(http.count(ACCOUNTS), 1);
    // leere Suche fragt nicht
    assert!(p.search_artists("   ").unwrap().is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn albums_are_paged_until_next_is_null() {
    let http = FakeHttp::default();
    let (dir, creds) = with_credentials("paging");
    http.route(ACCOUNTS, vec![ok("token.json")]);
    albums_routes(&http);
    let p = provider(&http, creds);
    let albums = p.artist_albums(ARTIST).unwrap();
    // 13 Einträge, einer in Deutschland nicht abspielbar
    assert_eq!(albums.len(), 12);
    assert!(albums.iter().all(|a| !a.name.contains("außerhalb")));
    assert_eq!(http.count(&format!("{API}/artists/")), 2);
    // Reihenfolge der API: Alben neueste zuerst, dann Singles
    assert_eq!(albums[0].name, "Folge 4: Der Vulkan");
    assert_eq!(albums[0].release_date.as_deref(), Some("2019-04-01"));
    assert_eq!(albums[11].name, "Die schönsten Weihnachtslieder");
    let a0 = albums
        .iter()
        .find(|a| a.id == "alb00KokosnussXyzAbc")
        .unwrap();
    assert_eq!(a0.name, "Folge 1: Der kleine Drache Kokosnuss");
    assert_eq!(a0.uri, "spotify:album:alb00KokosnussXyzAbc");
    assert_eq!(a0.total_tracks, 8);
    assert_eq!(
        a0.image_url.as_deref(),
        Some("https://i.scdn.co/image/ab67616d0000b2730000")
    );
    // zweimal gefragt (Vorschau, dann Import): eine Abfrage
    assert_eq!(p.artist_albums(ARTIST).unwrap(), albums);
    assert_eq!(http.count(&format!("{API}/artists/")), 2);
    // Kapitel ebenfalls seitenweise, 50 je Seite
    http.route(
        &format!("{API}/albums/alb00KokosnussXyzAbc/tracks?market=DE&limit=50"),
        vec![ok("tracks-a0-p1.json")],
    );
    http.route(
        &format!("{API}/albums/alb00KokosnussXyzAbc/tracks?offset=50&limit=50&market=DE"),
        vec![ok("tracks-a0-p2.json")],
    );
    let tracks = p.album_tracks(a0).unwrap();
    // 53 Kapitel, eins nicht abspielbar
    assert_eq!(tracks.len(), 52);
    assert_eq!(tracks[49].name, "Kapitel 50");
    assert_eq!(tracks[51].name, "Kapitel 53");
    assert_eq!(tracks[0].duration_ms, 180_000);
    // ungültige IDs gehen nie in eine URL
    assert_eq!(
        p.artist_albums("../../me").unwrap_err(),
        CatalogError::NotFound
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn next_outside_the_api_is_not_followed() {
    let http = FakeHttp::default();
    let (dir, creds) = with_credentials("foreign-next");
    http.route(ACCOUNTS, vec![ok("token.json")]);
    let mut page: serde_json::Value = serde_json::from_slice(&fixture("albums-p1.json")).unwrap();
    page["next"] = "https://evil.example/steal".into();
    http.route(
        &format!("{API}/artists/{ARTIST}/albums?include_groups=album,single&market=DE&limit=10"),
        vec![HttpResponse {
            status: 200,
            retry_after: None,
            body: serde_json::to_vec(&page).unwrap(),
        }],
    );
    let p = provider(&http, creds);
    // 10 Einträge, einer nicht abspielbar
    assert_eq!(p.artist_albums(ARTIST).unwrap().len(), 9);
    assert_eq!(http.count("https://evil.example"), 0);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn expired_token_is_renewed_once() {
    let http = FakeHttp::default();
    let (dir, creds) = with_credentials("401");
    http.route(ACCOUNTS, vec![ok("token.json"), ok("token2.json")]);
    http.route(
        &format!("{API}/search?*"),
        vec![status(401, None), ok("search-kokosnuss.json")],
    );
    let p = provider(&http, creds);
    assert_eq!(p.search_artists("Kokosnuss").unwrap().len(), 2);
    assert_eq!(http.count(ACCOUNTS), 2);
    let calls = http.calls.lock().unwrap();
    let last = calls.log.last().unwrap();
    assert_eq!(last.2.as_deref(), Some("BQDtokenZwei"));
    drop(calls);

    // bleibt es bei 401: verständlicher Fehler, keine Endlosschleife
    http.route(&format!("{API}/search?*"), vec![status(401, None)]);
    let e = p.search_artists("Kokosnuss").unwrap_err();
    assert!(matches!(e, CatalogError::Unauthorized(_)), "{e:?}");
    // falsche Zugangsdaten beim Token
    let http2 = FakeHttp::default();
    http2.route(ACCOUNTS, vec![status(400, None)]);
    let (dir2, creds2) = with_credentials("401b");
    let p2 = provider(&http2, creds2);
    let e = p2.search_artists("x").unwrap_err();
    assert!(e.to_string().contains("Client-ID"), "{e}");
    assert!(matches!(e, CatalogError::BadCredentials(_)), "{e:?}");
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(dir2);
}

#[test]
fn rate_limit_waits_for_short_retry_after_and_reports_long_ones() {
    let http = FakeHttp::default();
    let (dir, creds) = with_credentials("429");
    http.route(ACCOUNTS, vec![ok("token.json")]);
    http.route(
        &format!("{API}/search?*"),
        vec![status(429, Some(2)), ok("search-kokosnuss.json")],
    );
    let slept = Arc::new(Mutex::new(Vec::new()));
    let s = slept.clone();
    let p = SpotifyProvider::with(Box::new(http.clone()), creds, API, ACCOUNTS)
        .with_sleeper(move |d| s.lock().unwrap().push(d));
    assert_eq!(p.search_artists("Kokosnuss").unwrap().len(), 2);
    assert_eq!(*slept.lock().unwrap(), vec![Duration::from_secs(2)]);

    // lange Pause: nicht blockieren, sondern melden
    http.route(&format!("{API}/search?*"), vec![status(429, Some(120))]);
    let e = p.search_artists("Kokosnuss").unwrap_err();
    assert_eq!(e, CatalogError::RateLimited(Duration::from_secs(120)));
    assert!(e.to_string().contains("120 s"), "{e}");
    // immer wieder 429 mit kurzer Pause: höchstens 3× warten
    http.route(&format!("{API}/search?*"), vec![status(429, Some(1))]);
    slept.lock().unwrap().clear();
    assert!(matches!(
        p.search_artists("x").unwrap_err(),
        CatalogError::RateLimited(_)
    ));
    assert_eq!(slept.lock().unwrap().len(), 3);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn offline_and_server_errors() {
    let http = FakeHttp::default();
    let (dir, creds) = with_credentials("offline");
    *http.offline.lock().unwrap() = true;
    let p = provider(&http, creds);
    assert!(matches!(
        p.search_artists("x").unwrap_err(),
        CatalogError::Offline(_)
    ));
    *http.offline.lock().unwrap() = false;
    http.route(ACCOUNTS, vec![ok("token.json")]);
    http.route(&format!("{API}/search?*"), vec![status(503, None)]);
    assert!(matches!(
        p.search_artists("x").unwrap_err(),
        CatalogError::Offline(_)
    ));
    let _ = std::fs::remove_dir_all(dir);
}

fn small_jpeg() -> Vec<u8> {
    let img = image::RgbImage::from_fn(64, 64, |x, y| image::Rgb([x as u8 * 4, y as u8 * 4, 128]));
    let mut out = Vec::new();
    image::DynamicImage::ImageRgb8(img)
        .write_to(
            &mut std::io::Cursor::new(&mut out),
            image::ImageFormat::Jpeg,
        )
        .unwrap();
    out
}

#[test]
fn import_from_spotify_filters_sorts_and_stores_covers() {
    let http = FakeHttp::default();
    let (dir, creds) = with_credentials("import");
    http.route(ACCOUNTS, vec![ok("token.json")]);
    albums_routes(&http);
    http.route(&format!("{API}/albums/*"), vec![ok("tracks-generic.json")]);
    http.route(
        "https://i.scdn.co/image/*",
        vec![HttpResponse {
            status: 200,
            retry_after: None,
            body: small_jpeg(),
        }],
    );
    let p = provider(&http, creds);
    let mut lib = Library::open_in_memory().unwrap();
    let covers = dir.join("covers");
    let artist = Artist {
        id: ARTIST.into(),
        name: "Der kleine Drache Kokosnuss".into(),
        image_url: None,
        album_count: None,
        genres: vec![],
    };
    let mut steps = Vec::new();
    let r = import::import_artist(
        &mut lib,
        &p,
        &covers,
        &artist,
        &ImportOptions {
            auto_follow: true,
            skip_music: true,
            ..Default::default()
        },
        1_800_000_000,
        &mut |pr| steps.push(pr.clone()),
    )
    .unwrap();
    // 12 Alben: Lieder, Soundtrack, Weihnachtslieder, Box und die
    // Neuauflage von Folge 4 fallen weg; der Kinofilm (ohne Nummer) bleibt
    assert_eq!(r.added, 7, "{steps:?}");
    let eps = lib.episodes(r.character_id, true).unwrap();
    let titles: Vec<&str> = eps.iter().map(|e| e.title.as_str()).collect();
    assert_eq!(
        titles,
        vec![
            "Folge 1: Der kleine Drache Kokosnuss",
            "Folge 2: Kokosnuss und der Schatz",
            "Folge 3: Kokosnuss in der Schule",
            "Folge 4: Der Vulkan",
            "Folge 5: Feuerfeste Freunde",
            "Folge 6: Die Expedition",
            "Der kleine Drache Kokosnuss - Der Kinofilm (Original-Hörspiel)",
        ]
    );
    // die ältere Ausgabe von Folge 4 gewinnt
    assert_eq!(eps[3].release_date.as_deref(), Some("2006-04-01"));
    assert_eq!(eps[0].track_count, 9);
    let ch = lib.character(r.character_id).unwrap();
    assert!(!ch.hidden && ch.auto_follow && ch.skip_music);
    assert_eq!(
        ch.source_ref.as_deref(),
        Some("spotify:artist:2aBcDeFgHiJkLmNoPqRsTu")
    );
    assert_eq!(ch.monogram, "Dr");
    // Cover in drei Größen
    let key = eps[0].cover_key.clone().unwrap();
    for px in [236, 262, 480] {
        let img = image::open(covers.join(format!("{key}_{px}.png"))).unwrap();
        assert_eq!(img.width(), px);
    }
    assert_eq!(steps.last().unwrap().done, 7);
    // zweimal geht nicht
    assert!(matches!(
        import::import_artist(
            &mut lib,
            &p,
            &covers,
            &artist,
            &ImportOptions::default(),
            1_800_000_000,
            &mut |_| {}
        ),
        Err(import::ImportError::AlreadyThere(_))
    ));
    // Löschen entfernt auch die Cover
    assert!(import::remove_character(&lib, &covers, r.character_id));
    assert!(!covers.join(format!("{key}_480.png")).exists());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn failed_import_leaves_nothing_behind() {
    let http = FakeHttp::default();
    let (dir, creds) = with_credentials("import-fail");
    http.route(ACCOUNTS, vec![ok("token.json")]);
    albums_routes(&http);
    // Kapitel: Spotify bittet um eine lange Pause → Import bricht ab
    http.route(&format!("{API}/albums/*"), vec![status(429, Some(600))]);
    let p = provider(&http, creds);
    let mut lib = Library::open_in_memory().unwrap();
    let artist = Artist {
        id: ARTIST.into(),
        name: "Kokosnuss".into(),
        image_url: None,
        album_count: None,
        genres: vec![],
    };
    let e = import::import_artist(
        &mut lib,
        &p,
        &dir.join("covers"),
        &artist,
        &ImportOptions {
            skip_music: true,
            ..Default::default()
        },
        1,
        &mut |_| {},
    )
    .unwrap_err();
    assert!(e.to_string().contains("Pause"), "{e}");
    assert!(lib.characters(true).unwrap().is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn covers_only_from_spotify_cdn() {
    use cassetto_catalog::spotify::cover_host_allowed;
    assert!(cover_host_allowed(
        "https://i.scdn.co/image/ab67616d0000b273"
    ));
    assert!(cover_host_allowed("https://mosaic.scdn.co/640/abc"));
    assert!(cover_host_allowed(
        "https://image-cdn-ak.spotifycdn.com/image/x"
    ));
    assert!(!cover_host_allowed("http://i.scdn.co/image/x"));
    assert!(!cover_host_allowed("https://evil.example/i.scdn.co/x"));
    assert!(!cover_host_allowed("https://i.scdn.co.evil.example/x"));
    assert!(!cover_host_allowed("https://i.scdn.co@evil.example/x"));
    assert!(!cover_host_allowed("https://i.scdn.co:8443/x"));
    assert!(!cover_host_allowed("https://192.168.1.1/x"));
}

#[test]
fn album_limit_rejected_falls_back_to_default_page_size() {
    let http = FakeHttp::default();
    let (dir, creds) = with_credentials("limit400");
    http.route(ACCOUNTS, vec![ok("token.json")]);
    let base = format!("{API}/artists/{ARTIST}/albums");
    http.route(
        &format!("{base}?include_groups=album,single&market=DE&limit=10"),
        vec![status(400, None)],
    );
    http.route(
        &format!("{base}?include_groups=album,single&market=DE"),
        vec![ok("albums-p1.json")],
    );
    http.route(
        &format!("{base}?offset=10&limit=10&market=DE&include_groups=album,single"),
        vec![ok("albums-p2.json")],
    );
    let p = provider(&http, creds.clone());
    assert_eq!(p.artist_albums(ARTIST).unwrap().len(), 12);
    // die angenommene Größe ist gemerkt: kein zweiter Versuch mit 10
    assert_eq!(p.album_limits().page_size, Some(5));
    let probes = http.count(&format!(
        "{base}?include_groups=album,single&market=DE&limit=10"
    ));
    assert_eq!(probes, 1);
    p.artist_albums_since(ARTIST, "2030-01-01").ok();
    assert_eq!(
        http.count(&format!(
            "{base}?include_groups=album,single&market=DE&limit=10"
        )),
        1
    );

    // 10 wurde schon angenommen: ein 400 ist ein Fehler, kein Rückfall auf 5
    let http = FakeHttp::default();
    http.route(ACCOUNTS, vec![ok("token.json")]);
    albums_routes(&http);
    let p = provider(&http, creds);
    p.artist_albums(ARTIST).unwrap();
    assert_eq!(p.album_limits().page_size, Some(10));
    http.route(
        &format!("{base}?include_groups=album,single&market=DE&limit=10"),
        vec![status(400, None)],
    );
    assert!(p.artist_albums("3t2iKODSDyzoDJw7AsD99u").is_err());
    // alle Abrufe mit diesem Anfang hatten limit=10: keiner ohne limit
    assert_eq!(
        http.count(&format!("{base}?include_groups=album,single&market=DE")),
        http.count(&format!(
            "{base}?include_groups=album,single&market=DE&limit=10"
        )),
        "kein Abruf ohne limit"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn retry_after_is_stored_and_blocks_album_lists_until_then() {
    let http = FakeHttp::default();
    let (dir, creds) = with_credentials("blocked");
    http.route(ACCOUNTS, vec![ok("token.json")]);
    http.route(&format!("{API}/artists/*"), vec![status(429, Some(86_230))]);
    let now = Arc::new(Mutex::new(1_800_000_000u64));
    let file = dir.join("spotify-limits.json");
    let make = |http: &FakeHttp| {
        let n = now.clone();
        provider(http, creds.clone())
            .with_clock(move || *n.lock().unwrap())
            .with_limits_file(file.clone())
    };
    let p = make(&http);
    let e = p.artist_albums(ARTIST).unwrap_err();
    assert_eq!(e, CatalogError::RateLimited(Duration::from_secs(86_230)));
    assert_eq!(http.count(&format!("{API}/artists/")), 1);
    // nach einem Neustart (neuer Anbieter, gleiche Datei): sofort abgelehnt,
    // ohne Spotify zu fragen – auch Vorschau und Abgleich
    *now.lock().unwrap() += 3600;
    let p = make(&http);
    assert_eq!(
        p.artist_albums("3t2iKODSDyzoDJw7AsD99u").unwrap_err(),
        CatalogError::RateLimited(Duration::from_secs(86_230 - 3600))
    );
    assert!(p.artist_albums_preview(ARTIST).is_err());
    assert!(p.artist_albums_since(ARTIST, "2020-01-01").is_err());
    assert_eq!(http.count(&format!("{API}/artists/")), 1);
    // Suche und Kapitel bleiben frei
    http.route(
        &format!("{API}/search?*"),
        vec![ok("search-kokosnuss.json")],
    );
    assert!(p.search_artists("Kokosnuss").is_ok());
    // danach wieder erlaubt
    *now.lock().unwrap() += 86_230;
    albums_routes(&http);
    assert_eq!(p.artist_albums(ARTIST).unwrap().len(), 12);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn own_page_budget_per_hour_and_day() {
    use cassetto_catalog::spotify::{ALBUM_PAGES_PER_DAY, ALBUM_PAGES_PER_HOUR, AlbumLimits};
    let now = 1_800_000_000u64;
    // 40 Seiten in der letzten Stunde: die nächste erst, wenn die älteste
    // herausfällt
    let l = AlbumLimits {
        pages: (0..ALBUM_PAGES_PER_HOUR as u64)
            .map(|i| now - 3000 + i)
            .collect(),
        ..Default::default()
    };
    assert_eq!(l.wait_for(now, 1), 600);
    // 150 am Tag: bis die älteste 24 h alt ist
    let l = AlbumLimits {
        pages: (0..ALBUM_PAGES_PER_DAY as u64)
            .map(|i| now - 80_000 + i * 100)
            .collect(),
        ..Default::default()
    };
    assert_eq!(l.wait_for(now, 1), 86_400 - 80_000);
    // eine Liste mit 20 weiteren Seiten passt nur, wenn 20 frei sind
    let l = AlbumLimits {
        pages: (0..30).map(|i| now - 1000 + i).collect(),
        ..Default::default()
    };
    assert_eq!(l.wait_for(now, 10), 0);
    // die zehn ältesten müssen heraus (die zehnte ist 1000 - 9 s alt)
    assert_eq!(l.wait_for(now, 20), 3600 - 1000 + 9);

    // Anbieter: Budget erschöpft → Liste wird gar nicht erst angefangen
    let http = FakeHttp::default();
    let (dir, creds) = with_credentials("budget");
    http.route(ACCOUNTS, vec![ok("token.json")]);
    albums_routes(&http);
    let file = dir.join("spotify-limits.json");
    std::fs::write(
        &file,
        serde_json::to_vec(&AlbumLimits {
            pages: (0..39).map(|i| now - 100 + i).collect(),
            page_size: Some(10),
            ..Default::default()
        })
        .unwrap(),
    )
    .unwrap();
    let p = provider(&http, creds)
        .with_clock(move || now)
        .with_limits_file(file.clone());
    // Seite 1 passt (40.), die zweite nicht mehr: Abbruch vor Seite 2
    let e = p.artist_albums(ARTIST).unwrap_err();
    assert!(matches!(e, CatalogError::RateLimited(_)), "{e:?}");
    assert_eq!(http.count(&format!("{API}/artists/")), 1);
    // gezählt und gespeichert
    let saved: AlbumLimits = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(saved.pages.len(), 40);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn preview_reads_only_the_first_page() {
    let http = FakeHttp::default();
    let (dir, creds) = with_credentials("preview");
    http.route(ACCOUNTS, vec![ok("token.json")]);
    albums_routes(&http);
    let p = provider(&http, creds);
    let v = p.artist_albums_preview(ARTIST).unwrap();
    assert_eq!(v.total, 13);
    assert!(!v.complete);
    assert_eq!(v.albums.len(), 9, "erste Seite: 10, eins nicht abspielbar");
    assert_eq!(http.count(&format!("{API}/artists/")), 1);
    // noch einmal: aus dem Speicher
    p.artist_albums_preview(ARTIST).unwrap();
    assert_eq!(http.count(&format!("{API}/artists/")), 1);
    // Import: ganze Liste, danach ist auch die Vorschau ganz
    assert_eq!(p.artist_albums(ARTIST).unwrap().len(), 12);
    assert_eq!(http.count(&format!("{API}/artists/")), 3);
    let v = p.artist_albums_preview(ARTIST).unwrap();
    assert!(v.complete);
    assert_eq!(v.albums.len(), 12);
    assert_eq!(http.count(&format!("{API}/artists/")), 3);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn pages_are_paced_and_long_rate_limit_reads_in_hours() {
    let http = FakeHttp::default();
    let (dir, creds) = with_credentials("pace");
    http.route(ACCOUNTS, vec![ok("token.json")]);
    albums_routes(&http);
    let slept = Arc::new(Mutex::new(Vec::new()));
    let s = slept.clone();
    let p = SpotifyProvider::with(Box::new(http.clone()), creds, API, ACCOUNTS)
        .with_sleeper(move |d| s.lock().unwrap().push(d));
    p.artist_albums(ARTIST).unwrap();
    assert_eq!(
        *slept.lock().unwrap(),
        vec![cassetto_catalog::spotify::PAGE_PAUSE]
    );
    // echte Antwort nach zu vielen Seiten: Retry-After ≈ 24 h
    http.route(&format!("{API}/artists/*"), vec![status(429, Some(86_230))]);
    let e = p.artist_albums("3t2iKODSDyzoDJw7AsD99u").unwrap_err();
    assert_eq!(e, CatalogError::RateLimited(Duration::from_secs(86_230)));
    assert!(e.to_string().contains("in etwa 24 Stunden"), "{e}");
    // gespeichert: auch ein anderer Künstler wird sofort abgelehnt
    let n = http.count(&format!("{API}/artists/"));
    assert!(p.artist_albums("4t2iKODSDyzoDJw7AsD99u").is_err());
    assert_eq!(http.count(&format!("{API}/artists/")), n);
    assert!(
        CatalogError::RateLimited(Duration::from_secs(600))
            .to_string()
            .contains("in 10 Minuten")
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn recent_albums_stop_at_the_first_older_page_per_group() {
    let http = FakeHttp::default();
    let (dir, creds) = with_credentials("since");
    http.route(ACCOUNTS, vec![ok("token.json")]);
    let base = format!("{API}/artists/{ARTIST}/albums");
    // Alben: Seite 1 endet 2005 (älter als 2010) → keine zweite Seite
    let mut albums: serde_json::Value = serde_json::from_slice(&fixture("albums-p1.json")).unwrap();
    albums["next"] = format!("{base}?offset=10&limit=10&market=DE&include_groups=album").into();
    http.route(
        &format!("{base}?include_groups=album&market=DE&limit=10"),
        vec![HttpResponse {
            status: 200,
            retry_after: None,
            body: serde_json::to_vec(&albums).unwrap(),
        }],
    );
    let mut singles: serde_json::Value =
        serde_json::from_slice(&fixture("albums-p2.json")).unwrap();
    singles["items"] = serde_json::Value::Array(
        singles["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|a| a["album_type"] == "single")
            .cloned()
            .collect(),
    );
    http.route(
        &format!("{base}?include_groups=single&market=DE&limit=10"),
        vec![HttpResponse {
            status: 200,
            retry_after: None,
            body: serde_json::to_vec(&singles).unwrap(),
        }],
    );
    let p = provider(&http, creds);
    let list = p.artist_albums_since(ARTIST, "2010-01-01").unwrap();
    // 9 abspielbare Alben der ersten Seite + 1 Single, zwei Abfragen
    assert_eq!(list.len(), 10);
    assert_eq!(http.count(&format!("{API}/artists/")), 2);
    assert_eq!(http.count(&format!("{base}?offset=10")), 0);
    let _ = std::fs::remove_dir_all(dir);
}

// ---------------------------------------------------------------- gespeicherte Albenlisten

/// Anbieter mit Uhr, Grenzen-Datei und Ordner für Albenlisten (wie auf dem
/// Gerät); ein neuer Anbieter mit denselben Pfaden = Neustart.
struct Stored {
    http: FakeHttp,
    dir: PathBuf,
    creds: PathBuf,
    now: Arc<Mutex<u64>>,
}

impl Stored {
    fn new(name: &str) -> Self {
        let http = FakeHttp::default();
        let (dir, creds) = with_credentials(name);
        http.route(ACCOUNTS, vec![ok("token.json")]);
        albums_routes(&http);
        Self {
            http,
            dir,
            creds,
            now: Arc::new(Mutex::new(1_800_000_000)),
        }
    }

    fn provider(&self) -> SpotifyProvider {
        let n = self.now.clone();
        provider(&self.http, self.creds.clone())
            .with_clock(move || *n.lock().unwrap())
            .with_limits_file(self.dir.join("spotify-limits.json"))
            .with_album_cache_dir(self.dir.join("spotify-albums"))
    }

    fn advance(&self, s: u64) {
        *self.now.lock().unwrap() += s;
    }

    fn requests(&self) -> usize {
        self.http.count(&format!("{API}/artists/"))
    }

    fn file(&self) -> PathBuf {
        self.dir.join(format!("spotify-albums/{ARTIST}.json"))
    }

    fn saved(&self) -> serde_json::Value {
        serde_json::from_slice(&std::fs::read(self.file()).unwrap()).unwrap()
    }

    /// Seite 1 mit geänderter Gesamtzahl bzw. geänderter ersten Folge
    fn change_first_page(&self, f: impl Fn(&mut serde_json::Value)) {
        let mut page: serde_json::Value =
            serde_json::from_slice(&fixture("albums-p1.json")).unwrap();
        f(&mut page);
        self.http.route(
            &format!(
                "{API}/artists/{ARTIST}/albums?include_groups=album,single&market=DE&limit=10"
            ),
            vec![HttpResponse {
                status: 200,
                retry_after: None,
                body: serde_json::to_vec(&page).unwrap(),
            }],
        );
    }
}

impl Drop for Stored {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn stored_album_list_survives_a_restart_and_is_checked_with_one_page() {
    let t = Stored::new("store-reuse");
    let albums = t.provider().artist_albums(ARTIST).unwrap();
    assert_eq!(albums.len(), 12);
    assert_eq!(t.requests(), 2);
    let saved = t.saved();
    assert_eq!(saved["total"], 13);
    assert_eq!(saved["page_size"], 10);
    assert_eq!(saved["first_page"].as_array().unwrap().len(), 9);
    assert_eq!(saved["fetched_at"], 1_800_000_000u64);

    // Neustart innerhalb 1 h: ohne Abfrage
    t.advance(1800);
    assert_eq!(t.provider().artist_albums(ARTIST).unwrap(), albums);
    assert_eq!(t.requests(), 2);

    // nach 2 h: nur Seite 1 prüfen, unverändert → gespeicherte Liste
    t.advance(5400);
    let p = t.provider();
    assert_eq!(p.artist_albums(ARTIST).unwrap(), albums);
    assert_eq!(t.requests(), 3);
    assert_eq!(t.saved()["checked_at"], 1_800_000_000u64 + 7200);
    assert_eq!(t.saved()["fetched_at"], 1_800_000_000u64);
    // danach 1 h ohne Abfrage, auch die Vorschau ist ganz
    let v = p.artist_albums_preview(ARTIST).unwrap();
    assert!(v.complete);
    assert_eq!(v.albums.len(), 12);
    assert_eq!(t.requests(), 3);

    // Vorschau nach einem Neustart (2 h später): eine Abfrage, ganze Liste
    t.advance(7200);
    let v = t.provider().artist_albums_preview(ARTIST).unwrap();
    assert!(v.complete, "„Auswählen“ öffnet sofort");
    assert_eq!(v.albums, albums);
    assert_eq!(v.total, 13);
    assert_eq!(t.requests(), 4);
    // der Abgleich nimmt eine frisch geprüfte Liste ohne Abfrage
    let p = t.provider();
    assert_eq!(p.artist_albums_since(ARTIST, "2030-01-01").unwrap(), albums);
    assert_eq!(t.requests(), 4);
}

#[test]
fn changed_total_or_first_page_reloads_the_list() {
    let t = Stored::new("store-changed");
    t.provider().artist_albums(ARTIST).unwrap();
    assert_eq!(t.requests(), 2);

    // Gesamtzahl anders: Seite 1 (Prüfung) und weiter mit Seite 2
    t.advance(7200);
    t.change_first_page(|p| p["total"] = 14.into());
    let p = t.provider();
    assert_eq!(p.artist_albums(ARTIST).unwrap().len(), 12);
    assert_eq!(t.requests(), 4, "Seite 1 nur einmal geholt");
    assert_eq!(t.saved()["total"], 14);
    assert_eq!(t.saved()["fetched_at"], 1_800_000_000u64 + 7200);

    // neue Folge auf Seite 1 (gleiche Gesamtzahl): ebenfalls neu laden
    t.advance(7200);
    t.change_first_page(|p| {
        p["total"] = 14.into();
        p["items"][0]["id"] = "neu0KokosnussXyzAbc".into();
    });
    assert!(
        t.provider()
            .artist_albums(ARTIST)
            .unwrap()
            .iter()
            .any(|a| a.id == "neu0KokosnussXyzAbc")
    );
    assert_eq!(t.requests(), 6);

    // Vorschau bei Änderung: nur Seite 1, kein Neuladen
    t.advance(7200);
    t.change_first_page(|p| p["total"] = 15.into());
    let v = t.provider().artist_albums_preview(ARTIST).unwrap();
    assert!(!v.complete);
    assert_eq!(v.total, 15);
    assert_eq!(t.requests(), 7);
}

#[test]
fn stored_list_is_reloaded_after_seven_days() {
    let t = Stored::new("store-old");
    t.provider().artist_albums(ARTIST).unwrap();
    // nach 6 Tagen: eine Prüfabfrage
    t.advance(6 * 86_400);
    t.provider().artist_albums(ARTIST).unwrap();
    assert_eq!(t.requests(), 3);
    // nach 8 Tagen (seit dem Laden): ganz neu, obwohl zuletzt vor 2 Tagen geprüft
    t.advance(2 * 86_400);
    t.provider().artist_albums(ARTIST).unwrap();
    assert_eq!(t.requests(), 5);
    assert_eq!(t.saved()["fetched_at"], 1_800_000_000u64 + 8 * 86_400);
}

#[test]
fn stored_list_is_used_when_the_check_hits_the_limit() {
    use cassetto_catalog::spotify::AlbumLimits;
    let t = Stored::new("store-limited");
    t.provider().artist_albums(ARTIST).unwrap();
    t.advance(7200);
    // Spotify hat die Albenliste gesperrt (gespeichert)
    let block = || {
        let now = *t.now.lock().unwrap();
        std::fs::write(
            t.dir.join("spotify-limits.json"),
            serde_json::to_vec(&AlbumLimits {
                blocked_until: now + 20 * 3600,
                page_size: Some(10),
                ..Default::default()
            })
            .unwrap(),
        )
        .unwrap();
    };
    block();
    let p = t.provider();
    // wöchentlicher Abgleich: ungeprüft gilt nicht
    assert!(matches!(
        p.artist_albums_checked(ARTIST).unwrap_err(),
        CatalogError::RateLimited(_)
    ));
    assert_eq!(p.artist_albums(ARTIST).unwrap().len(), 12);
    // auch danach nicht (die ungeprüfte Liste liegt nicht im Speicher)
    assert!(p.artist_albums_checked(ARTIST).is_err());
    let v = t.provider().artist_albums_preview(ARTIST).unwrap();
    assert!(v.complete);
    assert_eq!(v.albums.len(), 12);
    assert_eq!(t.requests(), 2, "nichts gefragt");
    // ohne gespeicherte Liste bleibt es beim Fehler
    assert!(matches!(
        p.artist_albums("3t2iKODSDyzoDJw7AsD99u").unwrap_err(),
        CatalogError::RateLimited(_)
    ));
    // älter als 7 Tage: auch nicht mehr
    t.advance(7 * 86_400);
    block();
    assert!(matches!(
        t.provider().artist_albums(ARTIST).unwrap_err(),
        CatalogError::RateLimited(_)
    ));
}

#[test]
fn broken_stored_list_is_ignored_and_without_folder_nothing_is_stored() {
    let t = Stored::new("store-broken");
    std::fs::create_dir_all(t.dir.join("spotify-albums")).unwrap();
    std::fs::write(t.file(), b"{ kaputt").unwrap();
    assert_eq!(t.provider().artist_albums(ARTIST).unwrap().len(), 12);
    assert_eq!(t.requests(), 2);
    assert_eq!(t.saved()["total"], 13, "neu geschrieben");

    // ohne Ordner (wie bisher): nach einem Neustart wieder ganz laden
    let n = t.now.clone();
    let plain = || {
        let n = n.clone();
        provider(&t.http, t.creds.clone()).with_clock(move || *n.lock().unwrap())
    };
    plain().artist_albums(ARTIST).unwrap();
    plain().artist_albums(ARTIST).unwrap();
    assert_eq!(t.requests(), 6);
}

#[test]
fn at_most_thirty_stored_lists() {
    use cassetto_catalog::spotify::ALBUM_STORE_FILES;
    let t = Stored::new("store-prune");
    let dir = t.dir.join("spotify-albums");
    std::fs::create_dir_all(&dir).unwrap();
    let old = std::time::SystemTime::now() - Duration::from_secs(86_400);
    for i in 0..ALBUM_STORE_FILES {
        let f = dir.join(format!("alt{i:02}.json"));
        std::fs::write(&f, b"{}").unwrap();
        std::fs::File::options()
            .write(true)
            .open(&f)
            .unwrap()
            .set_modified(old + Duration::from_secs(i as u64))
            .unwrap();
    }
    t.provider().artist_albums(ARTIST).unwrap();
    let names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(names.len(), ALBUM_STORE_FILES);
    assert!(names.contains(&format!("{ARTIST}.json")));
    assert!(
        !names.contains(&"alt00.json".to_owned()),
        "älteste entfernt"
    );
}

#[test]
fn lists_that_never_fit_the_budget_fail_at_once() {
    let http = FakeHttp::default();
    let (dir, creds) = with_credentials("too-many");
    http.route(ACCOUNTS, vec![ok("token.json")]);
    albums_routes(&http);
    let first = |total: u32| {
        let mut page: serde_json::Value =
            serde_json::from_slice(&fixture("albums-p1.json")).unwrap();
        page["total"] = total.into();
        http.route(
            &format!(
                "{API}/artists/{ARTIST}/albums?include_groups=album,single&market=DE&limit=10"
            ),
            vec![HttpResponse {
                status: 200,
                retry_after: None,
                body: serde_json::to_vec(&page).unwrap(),
            }],
        );
    };
    // 391 Alben = 40 Seiten: mit einer erneut geholten Seite 1 passen sie
    // nie in eine Stunde (höchstens 39 Seiten)
    first(391);
    let p = provider(&http, creds.clone());
    let e = p.artist_albums(ARTIST).unwrap_err();
    assert_eq!(
        e,
        CatalogError::TooManyAlbums {
            total: 391,
            max: 390
        }
    );
    assert!(e.to_string().contains("Zu viele Alben"), "{e}");
    assert_eq!(http.count(&format!("{API}/artists/")), 1);
    // 390 Alben (39 Seiten) gehen noch
    first(390);
    let p = provider(&http, creds);
    assert_eq!(p.artist_albums(ARTIST).unwrap().len(), 12);
    let _ = std::fs::remove_dir_all(dir);
}

// ---------------------------------------------------------------- Bild der Figur

const ARTIST_IMG: &str = "https://i.scdn.co/image/ab6761610000e5eb0001";

fn jpeg_answer() -> Vec<HttpResponse> {
    vec![HttpResponse {
        status: 200,
        retry_after: None,
        body: small_jpeg(),
    }]
}

/// Import wie oben, mit Bild-Adresse aus der Suche
fn import_with_image(
    http: &FakeHttp,
    creds: PathBuf,
    covers: &Path,
    image_url: Option<&str>,
) -> (Library, i64) {
    let p = provider(http, creds);
    let mut lib = Library::open_in_memory().unwrap();
    let artist = Artist {
        id: ARTIST.into(),
        name: "Der kleine Drache Kokosnuss".into(),
        image_url: image_url.map(str::to_owned),
        album_count: None,
        genres: vec![],
    };
    let r = import::import_artist(
        &mut lib,
        &p,
        covers,
        &artist,
        &ImportOptions {
            skip_music: true,
            ..Default::default()
        },
        1_800_000_000,
        &mut |_| {},
    )
    .unwrap();
    (lib, r.character_id)
}

fn import_routes(http: &FakeHttp) {
    http.route(ACCOUNTS, vec![ok("token.json")]);
    albums_routes(http);
    http.route(&format!("{API}/albums/*"), vec![ok("tracks-generic.json")]);
}

#[test]
fn import_stores_the_artist_image_from_the_search_result() {
    let http = FakeHttp::default();
    let (dir, creds) = with_credentials("img-search");
    import_routes(&http);
    // Album-Cover und Künstlerbild kommen vom selben CDN
    http.route("https://i.scdn.co/image/*", jpeg_answer());
    let covers = dir.join("covers");
    let (lib, id) = import_with_image(&http, creds, &covers, Some(ARTIST_IMG));
    let ch = lib.character(id).unwrap();
    assert_eq!(
        ch.image_key.as_deref(),
        Some("sp-artist-2aBcDeFgHiJkLmNoPqRsTu")
    );
    for px in [236, 262, 480] {
        let img =
            image::open(covers.join(format!("sp-artist-2aBcDeFgHiJkLmNoPqRsTu_{px}.png"))).unwrap();
        assert_eq!((img.width(), img.height()), (px, px));
    }
    assert_eq!(http.count(ARTIST_IMG), 1);
    // Adresse aus der Suche genügt: kein Abruf des Künstlers
    assert_eq!(http.exact(&format!("{API}/artists/{ARTIST}")), 0);
    // Löschen nimmt das Bild mit
    assert!(import::remove_character(&lib, &covers, id));
    assert!(
        !covers
            .join("sp-artist-2aBcDeFgHiJkLmNoPqRsTu_262.png")
            .exists()
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn foreign_image_host_falls_back_to_the_artist_endpoint() {
    let http = FakeHttp::default();
    let (dir, creds) = with_credentials("img-foreign");
    import_routes(&http);
    http.route(&format!("{API}/artists/{ARTIST}"), vec![ok("artist.json")]);
    http.route("https://i.scdn.co/image/*", jpeg_answer());
    http.route("https://evil.example/*", jpeg_answer());
    let covers = dir.join("covers");
    let (lib, id) = import_with_image(&http, creds, &covers, Some("https://evil.example/bild.jpg"));
    assert!(lib.character(id).unwrap().image_key.is_some());
    // nie vom fremden Host, einmal der Künstler, dann sein größtes Bild
    assert_eq!(http.count("https://evil.example/"), 0);
    assert_eq!(http.exact(&format!("{API}/artists/{ARTIST}")), 1);
    assert_eq!(http.count(ARTIST_IMG), 1);
    // nur die zwei Albenseiten des Imports gehen über die Albenliste
    assert_eq!(http.count(&format!("{API}/artists/{ARTIST}/albums")), 2);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn failing_image_never_fails_the_import() {
    // Bild-Server an der Grenze oder gestört (vorübergehend): Import
    // gelingt, nichts vermerkt, das Nachladen versucht es beim nächsten Takt
    let (dir, creds) = with_credentials("img-fail");
    let covers = dir.join("covers");
    for answer in [status(429, Some(600)), status(500, None), status(503, None)] {
        let http = FakeHttp::default();
        import_routes(&http);
        http.route(ARTIST_IMG, vec![answer.clone()]);
        let (lib, id) = import_with_image(&http, creds.clone(), &covers, Some(ARTIST_IMG));
        let ch = lib.character(id).unwrap();
        assert!(!ch.hidden && ch.synced_at.is_some());
        assert_eq!(
            (ch.image_key.clone(), ch.image_tried_at),
            (None, None),
            "{}",
            answer.status
        );
        assert!(import::image_due(&ch, &covers, 1_800_000_000));
    }

    // Bild-Server lehnt das Bild ab (410, veraltete Adresse): Import gelingt;
    // Spotify wird nach dem Künstler gefragt (hier 404), Fehlversuch vermerkt
    let http = FakeHttp::default();
    import_routes(&http);
    http.route(ARTIST_IMG, vec![status(410, None)]);
    let (lib, id) = import_with_image(&http, creds, &covers, Some(ARTIST_IMG));
    let ch = lib.character(id).unwrap();
    assert!(!ch.hidden && ch.image_key.is_none());
    assert_eq!(ch.image_tried_at, Some(1_800_000_000));
    assert_eq!(http.exact(&format!("{API}/artists/{ARTIST}")), 1);

    // Künstler hat kein Bild (404): Fehlversuch vermerkt, 7 Tage Ruhe
    let http = FakeHttp::default();
    let (dir2, creds) = with_credentials("img-none");
    import_routes(&http);
    let (lib, id) = import_with_image(&http, creds, &dir2.join("covers"), None);
    let ch = lib.character(id).unwrap();
    assert_eq!(ch.image_key, None);
    assert_eq!(ch.image_tried_at, Some(1_800_000_000));
    let covers2 = dir2.join("covers");
    assert!(!import::image_due(
        &ch,
        &covers2,
        1_800_000_000 + 6 * 86_400
    ));
    assert!(import::image_due(&ch, &covers2, 1_800_000_000 + 7 * 86_400));
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(dir2);
}

/// Bibliothek mit zwei Spotify-Figuren ohne Bild (wie vor dem Figurenbild)
fn old_figures(lib: &Library) -> (i64, i64) {
    let add = |name: &str, id: &str| {
        lib.add_character(&cassetto_library::NewCharacter {
            name: name.into(),
            source_kind: "spotify".into(),
            source_ref: Some(format!("spotify:artist:{id}")),
            ..Default::default()
        })
        .unwrap()
    };
    (add("Kokosnuss", ARTIST), add("Bibi", ARTIST_B))
}

#[test]
fn backfill_fetches_missing_images_once() {
    let http = FakeHttp::default();
    let (dir, creds) = with_credentials("img-backfill");
    http.route(ACCOUNTS, vec![ok("token.json")]);
    http.route(&format!("{API}/artists/{ARTIST}"), vec![ok("artist.json")]);
    // Bibi: Künstler ohne Bilder
    http.route(
        &format!("{API}/artists/3bBbBbBbBbBbBbBbBbBbBb"),
        vec![HttpResponse {
            status: 200,
            retry_after: None,
            body: br#"{"id":"3bBbBbBbBbBbBbBbBbBbBb","name":"Bibi","images":[]}"#.to_vec(),
        }],
    );
    http.route("https://i.scdn.co/image/*", jpeg_answer());
    let p = provider(&http, creds);
    let lib = Library::open_in_memory().unwrap();
    let (koko, bibi) = old_figures(&lib);
    let covers = dir.join("covers");
    let now = 1_800_000_000;
    let r = import::backfill_images(&lib, &p, &covers, now);
    assert_eq!(r.added, 1);
    assert!(r.aborted.is_none());
    assert_eq!(
        lib.character(koko).unwrap().image_key.as_deref(),
        Some("sp-artist-2aBcDeFgHiJkLmNoPqRsTu")
    );
    assert!(
        covers
            .join("sp-artist-2aBcDeFgHiJkLmNoPqRsTu_262.png")
            .exists()
    );
    assert_eq!(lib.character(bibi).unwrap().image_tried_at, Some(now));
    // nächster Takt: nichts mehr zu tun (Bibi erst nach 7 Tagen wieder)
    let calls = http.calls.lock().unwrap().log.len();
    let r = import::backfill_images(&lib, &p, &covers, now + 3600);
    assert_eq!(r.added, 0);
    assert_eq!(http.calls.lock().unwrap().log.len(), calls);
    import::backfill_images(&lib, &p, &covers, now + 7 * 86_400);
    assert_eq!(
        http.exact(&format!("{API}/artists/3bBbBbBbBbBbBbBbBbBbBb")),
        2
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn backfill_stops_at_the_rate_limit_without_marking() {
    let http = FakeHttp::default();
    let (dir, creds) = with_credentials("img-limit");
    http.route(ACCOUNTS, vec![ok("token.json")]);
    http.route(&format!("{API}/artists/*"), vec![status(429, Some(3600))]);
    let p = provider(&http, creds);
    let lib = Library::open_in_memory().unwrap();
    let (koko, bibi) = old_figures(&lib);
    let r = import::backfill_images(&lib, &p, &dir.join("covers"), 1_800_000_000);
    assert_eq!(r.added, 0);
    assert!(matches!(
        r.aborted,
        Some(import::ImportError::Catalog(CatalogError::RateLimited(_)))
    ));
    // nur eine Anfrage, keine Figur als erfolglos vermerkt
    assert_eq!(http.count(&format!("{API}/artists/")), 1);
    for id in [koko, bibi] {
        let ch = lib.character(id).unwrap();
        assert_eq!((ch.image_key, ch.image_tried_at), (None, None));
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// Künstler der zweiten Figur in `old_figures`
const ARTIST_B: &str = "3bBbBbBbBbBbBbBbBbBbBb";

fn artist_json(id: &str, image: Option<&str>) -> HttpResponse {
    let images = image
        .map(|u| format!(r#"[{{"url":"{u}","width":640,"height":640}}]"#))
        .unwrap_or_else(|| "[]".into());
    HttpResponse {
        status: 200,
        retry_after: None,
        body: format!(r#"{{"id":"{id}","name":"x","images":{images}}}"#).into_bytes(),
    }
}

/// Fehler, die nur eine Figur betreffen, halten das Nachladen nicht auf:
/// Bild-Server 403 bzw. Weiterleitung, zu großes Bild, Spotify lehnt den
/// Künstler ab (403). Die Figur wird vermerkt, die nächste kommt dran.
#[test]
fn backfill_skips_figures_with_unusable_images_and_goes_on() {
    for what in ["cdn-403", "weiterleitung", "zu-gross", "artist-403"] {
        let http = FakeHttp::default();
        let (dir, creds) = with_credentials(&format!("img-skip-{what}"));
        http.route(ACCOUNTS, vec![ok("token.json")]);
        let bad_img = if what == "zu-gross" {
            "https://i.scdn.co/image/zu-gross"
        } else {
            "https://i.scdn.co/image/kaputt"
        };
        match what {
            "cdn-403" => http.route(bad_img, vec![status(403, None)]),
            "weiterleitung" => http.route(
                bad_img,
                vec![HttpResponse {
                    status: 302,
                    retry_after: None,
                    body: Vec::new(),
                }],
            ),
            _ => {}
        }
        if what == "artist-403" {
            http.route(&format!("{API}/artists/{ARTIST}"), vec![status(403, None)]);
        } else {
            http.route(
                &format!("{API}/artists/{ARTIST}"),
                vec![artist_json(ARTIST, Some(bad_img))],
            );
        }
        http.route(
            &format!("{API}/artists/{ARTIST_B}"),
            vec![artist_json(ARTIST_B, Some(ARTIST_IMG))],
        );
        http.route(ARTIST_IMG, jpeg_answer());
        let p = provider(&http, creds);
        let lib = Library::open_in_memory().unwrap();
        let (koko, bibi) = old_figures(&lib);
        let covers = dir.join("covers");
        let now = 1_800_000_000;
        let r = import::backfill_images(&lib, &p, &covers, now);
        assert!(r.aborted.is_none(), "{what}: {:?}", r.aborted);
        assert_eq!(r.added, 1, "{what}");
        let k = lib.character(koko).unwrap();
        assert_eq!((k.image_key, k.image_tried_at), (None, Some(now)), "{what}");
        assert!(lib.character(bibi).unwrap().image_key.is_some(), "{what}");
        // nächster Takt: die kaputte Figur bleibt 7 Tage in Ruhe
        let calls = http.calls.lock().unwrap().log.len();
        import::backfill_images(&lib, &p, &covers, now + 3600);
        assert_eq!(http.calls.lock().unwrap().log.len(), calls, "{what}");
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn backfill_stops_without_network() {
    let http = FakeHttp::default();
    let (dir, creds) = with_credentials("img-offline");
    http.route(ACCOUNTS, vec![ok("token.json")]);
    let p = provider(&http, creds);
    *http.offline.lock().unwrap() = true;
    let lib = Library::open_in_memory().unwrap();
    let (koko, bibi) = old_figures(&lib);
    let r = import::backfill_images(&lib, &p, &dir.join("covers"), 1_800_000_000);
    assert!(matches!(
        r.aborted,
        Some(import::ImportError::Catalog(CatalogError::Offline(_)))
    ));
    for id in [koko, bibi] {
        let ch = lib.character(id).unwrap();
        assert_eq!((ch.image_key, ch.image_tried_at), (None, None));
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// Bild gesetzt, Dateien aber weg (Stromausfall, Sicherung ohne Cover):
/// gilt als fällig und wird neu geladen.
#[test]
fn backfill_repairs_missing_image_files() {
    let http = FakeHttp::default();
    let (dir, creds) = with_credentials("img-repair");
    http.route(ACCOUNTS, vec![ok("token.json")]);
    http.route(
        &format!("{API}/artists/{ARTIST}"),
        vec![artist_json(ARTIST, Some(ARTIST_IMG))],
    );
    http.route(ARTIST_IMG, jpeg_answer());
    let p = provider(&http, creds);
    let lib = Library::open_in_memory().unwrap();
    let (koko, bibi) = old_figures(&lib);
    let covers = dir.join("covers");
    let key = "sp-artist-2aBcDeFgHiJkLmNoPqRsTu";
    lib.set_character_image(koko, Some(key)).unwrap();
    // Bibi hat schon ein Bild, vollständig: bleibt in Ruhe
    let other = "sp-artist-bibi";
    lib.set_character_image(bibi, Some(other)).unwrap();
    std::fs::create_dir_all(&covers).unwrap();
    for px in cassetto_catalog::covers::SIZES {
        std::fs::write(covers.join(format!("{other}_{px}.png")), b"x").unwrap();
    }
    // Kokosnuss: 262er leer (Stromausfall), Rest fehlt
    std::fs::write(covers.join(format!("{key}_262.png")), b"").unwrap();
    let now = 1_800_000_000;
    assert!(import::image_due(
        &lib.character(koko).unwrap(),
        &covers,
        now
    ));
    assert!(!import::image_due(
        &lib.character(bibi).unwrap(),
        &covers,
        now
    ));
    let r = import::backfill_images(&lib, &p, &covers, now);
    assert_eq!(r.added, 1);
    assert!(cassetto_catalog::covers::complete(&covers, key));
    assert!(!import::image_due(
        &lib.character(koko).unwrap(),
        &covers,
        now
    ));
    assert_eq!(http.exact(&format!("{API}/artists/{ARTIST_B}")), 0);
    let _ = std::fs::remove_dir_all(dir);
}

/// Falsche oder gesperrte Zugangsdaten: Das Nachladen hört sofort auf und
/// vermerkt bei keiner Figur etwas (sonst hätten alle 7 Tage kein Bild).
/// Lehnt Spotify dagegen nur einen Künstler ab (403 auf `/artists/{id}`),
/// geht es weiter (`backfill_skips_figures_with_unusable_images_and_goes_on`).
#[test]
fn backfill_stops_on_wrong_credentials_without_marking() {
    for code in [400, 401, 403] {
        let http = FakeHttp::default();
        let (dir, creds) = with_credentials(&format!("img-creds-{code}"));
        http.route(ACCOUNTS, vec![status(code, None)]);
        let p = provider(&http, creds);
        let lib = Library::open_in_memory().unwrap();
        let (koko, bibi) = old_figures(&lib);
        let r = import::backfill_images(&lib, &p, &dir.join("covers"), 1_800_000_000);
        assert!(
            matches!(
                r.aborted,
                Some(import::ImportError::Catalog(CatalogError::BadCredentials(
                    _
                )))
            ),
            "{code}: {:?}",
            r.aborted
        );
        assert_eq!(http.count(ACCOUNTS), 1, "{code}: eine Token-Abfrage");
        assert_eq!(http.count(&format!("{API}/")), 0);
        for id in [koko, bibi] {
            let ch = lib.character(id).unwrap();
            assert_eq!((ch.image_key, ch.image_tried_at), (None, None), "{code}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}

const SLEEP_ALBUM: &str = "1MondBaerAbCdEfGhIjKlMn";

#[test]
fn album_search_lists_only_playable_albums_with_artists() {
    let http = FakeHttp::default();
    let (dir, creds) = with_credentials("album-search");
    http.route(ACCOUNTS, vec![ok("token.json")]);
    http.route(&format!("{API}/search?*"), vec![ok("search-albums.json")]);
    let p = provider(&http, creds);
    let r = p.search_albums(" einschlafen ").unwrap();
    // `null` im Ergebnis und nicht abspielbare Alben fallen weg
    assert_eq!(r.len(), 2);
    assert_eq!(r[0].album.id, SLEEP_ALBUM);
    assert_eq!(r[0].album.uri, format!("spotify:album:{SLEEP_ALBUM}"));
    assert_eq!(r[0].album.total_tracks, 8);
    assert_eq!(r[0].artist, "Mondbär");
    assert_eq!(
        r[0].album.image_url.as_deref(),
        Some("https://i.scdn.co/image/ab67616d0000b2731MondB")
    );
    assert_eq!(r[1].artist, "Anna Linde, Kinderhörspiele");
    assert_eq!(r[1].album.image_url, None);
    assert_eq!(
        http.calls.lock().unwrap().log[1].1,
        format!("{API}/search?q=einschlafen&type=album&market=DE&limit=10")
    );
    assert!(p.search_albums("  ").unwrap().is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn sleep_import_reads_one_album_without_touching_the_album_list_budget() {
    let http = FakeHttp::default();
    let (dir, creds) = with_credentials("sleep-import");
    http.route(ACCOUNTS, vec![ok("token.json")]);
    http.route(
        &format!("{API}/albums/{SLEEP_ALBUM}?market=DE"),
        vec![ok("album.json")],
    );
    http.route(
        &format!("{API}/albums/{SLEEP_ALBUM}/tracks*"),
        vec![ok("tracks-generic.json")],
    );
    http.route(
        "https://i.scdn.co/image/*",
        vec![HttpResponse {
            status: 200,
            retry_after: None,
            body: small_jpeg(),
        }],
    );
    let p = provider(&http, creds);
    let mut lib = Library::open_in_memory().unwrap();
    let covers = dir.join("covers");
    let r = import::import_sleep_album(
        &mut lib,
        &p,
        &covers,
        SLEEP_ALBUM,
        None,
        1_800_000_000,
        &mut |_| {},
    )
    .unwrap();
    assert!(r.added);
    let ep = lib.episode(r.episode_id).unwrap();
    assert_eq!(ep.title, "Mondbär – Gute-Nacht-Geschichten");
    let key = format!("sp-{SLEEP_ALBUM}");
    assert_eq!(ep.cover_key.as_deref(), Some(key.as_str()));
    assert!(ep.track_count > 0);
    for px in [236, 262, 480] {
        assert!(covers.join(format!("{key}_{px}.png")).exists());
    }
    // nur Album, Kapitel und Cover: keine Albenliste eines Künstlers
    assert_eq!(http.count(&format!("{API}/artists")), 0);
    assert_eq!(
        http.exact(&format!("{API}/albums/{SLEEP_ALBUM}?market=DE")),
        1
    );
    // nicht abspielbar bzw. unbekannt: nicht gefunden
    assert_eq!(p.album("../x").unwrap_err(), CatalogError::NotFound);
    assert_eq!(
        p.album("Unbekannt0000").unwrap_err(),
        CatalogError::NotFound
    );
    // Rate-Limit beim Album: Fehler für den Aufrufer (der wartet selbst)
    http.route(
        &format!("{API}/albums/2WaldAbCdEfGhIjKlMnOpQ?market=DE"),
        vec![status(429, Some(3600))],
    );
    let e = import::import_sleep_album(
        &mut lib,
        &p,
        &covers,
        "2WaldAbCdEfGhIjKlMnOpQ",
        None,
        1_800_000_000,
        &mut |_| {},
    )
    .unwrap_err();
    assert!(matches!(
        e,
        import::ImportError::Catalog(CatalogError::RateLimited(_))
    ));
    assert_eq!(lib.sleep_items().unwrap().len(), 1);
    let _ = std::fs::remove_dir_all(dir);
}
