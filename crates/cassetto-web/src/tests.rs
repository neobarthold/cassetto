//! API-Tests gegen den Router (ohne Netz): Kopplung, Token-Pflicht,
//! Fehlversuch-Grenze, Herkunft, Bibliothek, Import mit dem Beispielkatalog,
//! Warten an der Spotify-Grenze, Einstellungen, Update-Anforderung, Handys,
//! Nachtlichter.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

use cassetto_catalog::sample::SampleCatalog;
use cassetto_catalog::{Album, AlbumTrack, Artist, CatalogError, CatalogProvider};
use cassetto_common::paths::Paths;
use cassetto_library::{Library, sample as lib_sample};

use crate::{Shared, WebConfig, WebEvent, api, pairing};

mod lamps;

const HOST: &str = "192.168.1.20";
static SEQ: AtomicU32 = AtomicU32::new(0);

struct T {
    shared: Arc<Shared>,
    events: Arc<Mutex<Vec<WebEvent>>>,
    root: std::path::PathBuf,
}

fn setup() -> T {
    setup_with(Arc::new(SampleCatalog::with_extra(0)), |_| {})
}

/// Eigene Quelle; `cfg` kann die Einstellungen anpassen (Wurzel liegt in
/// `cfg.paths`).
fn setup_with(provider: Arc<dyn CatalogProvider>, prepare: impl FnOnce(&mut WebConfig)) -> T {
    let n = SEQ.fetch_add(1, Ordering::SeqCst);
    let name = format!("cassetto-web-test-{}-{n}", std::process::id());
    let root = std::env::temp_dir().join(&name);
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("run/cassetto")).unwrap();
    std::fs::create_dir_all(root.join("var/lib/cassetto")).unwrap();
    let mem = name.clone();
    let opener: crate::Opener = Arc::new(move || Library::open_shared_memory(&mem).ok());
    // Beispiel-Bibliothek wie auf dem Gerät mit source = "fake"
    let mut seed = opener().unwrap();
    lib_sample::seed(&mut seed, 1_800_000_000).unwrap();
    let events = Arc::new(Mutex::new(Vec::new()));
    let ev = events.clone();
    let mut cfg = WebConfig::new(0, root.join("covers"), "0.3.0");
    cfg.paths = Paths::under(&root);
    cfg.pending_file = Some(root.join("pending-imports.json"));
    prepare(&mut cfg);
    let shared = Shared::new(
        cfg,
        opener,
        provider,
        Arc::new(move |e| ev.lock().unwrap().push(e)),
    )
    .unwrap();
    // Verbindung `seed` bleibt offen, damit die Datenbank im Speicher bleibt
    std::mem::forget(seed);
    T {
        shared,
        events,
        root,
    }
}

struct Resp {
    status: StatusCode,
    cookie: Option<String>,
    location: Option<String>,
    json: Value,
    /// Rohdaten und Typ (Bilder)
    body: Vec<u8>,
    headers: axum::http::HeaderMap,
}

impl T {
    async fn call(
        &self,
        method: &str,
        path: &str,
        body: Option<Value>,
        token: Option<&str>,
    ) -> Resp {
        self.call_with(
            method,
            path,
            body,
            token,
            Some(&format!("http://{HOST}")),
            HOST,
        )
        .await
    }

    /// Gegenüber wie im echten Netz: im Hotspot (Host 10.42.0.1) ein Handy
    /// aus 10.42.0.0/24, sonst eins aus dem Heimnetz.
    async fn call_with(
        &self,
        method: &str,
        path: &str,
        body: Option<Value>,
        token: Option<&str>,
        origin: Option<&str>,
        host: &str,
    ) -> Resp {
        let peer = if host == "10.42.0.1" {
            "10.42.0.23:50000"
        } else {
            "192.168.1.50:50000"
        };
        self.call_from(peer, method, path, body, token, origin, host)
            .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn call_from(
        &self,
        peer: &str,
        method: &str,
        path: &str,
        body: Option<Value>,
        token: Option<&str>,
        origin: Option<&str>,
        host: &str,
    ) -> Resp {
        let mut b = Request::builder()
            .method(method)
            .uri(path)
            .header(header::HOST, host)
            .header(
                header::USER_AGENT,
                "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) Safari/604.1",
            );
        if let Some(o) = origin {
            b = b.header(header::ORIGIN, o);
        }
        if let Some(t) = token {
            b = b.header(header::COOKIE, format!("x=1; cassetto_session={t}"));
        }
        let req = match body {
            Some(v) => b
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(v.to_string()))
                .unwrap(),
            None => b.body(Body::empty()).unwrap(),
        };
        let mut req = req;
        req.extensions_mut().insert(axum::extract::ConnectInfo(
            peer.parse::<std::net::SocketAddr>().unwrap(),
        ));
        let resp = api::router(self.shared.clone()).oneshot(req).await.unwrap();
        let status = resp.status();
        let cookie = resp
            .headers()
            .get(header::SET_COOKIE)
            .map(|v| v.to_str().unwrap().to_owned());
        let location = resp
            .headers()
            .get(header::LOCATION)
            .map(|v| v.to_str().unwrap().to_owned());
        let headers = resp.headers().clone();
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        Resp {
            status,
            cookie,
            location,
            json,
            body: bytes.to_vec(),
            headers,
        }
    }

    fn shown_code(&self) -> String {
        self.events
            .lock()
            .unwrap()
            .iter()
            .rev()
            .find_map(|e| match e {
                WebEvent::PairingCode(Some(c)) => Some(c.clone()),
                _ => None,
            })
            .expect("Code angezeigt")
    }

    /// koppeln, Token zurück
    async fn pair(&self) -> String {
        let r = self.call("POST", "/api/pair/start", None, None).await;
        assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
        let code = self.shown_code();
        let r = self
            .call("POST", "/api/pair", Some(json!({ "code": code })), None)
            .await;
        assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
        let c = r.cookie.expect("Cookie gesetzt");
        assert!(
            c.contains("HttpOnly")
                && c.contains("SameSite=Strict")
                && c.contains("Max-Age=31536000")
        );
        c.split(';')
            .next()
            .unwrap()
            .split_once('=')
            .unwrap()
            .1
            .to_owned()
    }

    fn library_changes(&self) -> usize {
        self.events
            .lock()
            .unwrap()
            .iter()
            .filter(|e| matches!(e, WebEvent::LibraryChanged { .. }))
            .count()
    }
}

impl Drop for T {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[tokio::test]
async fn page_and_assets_are_public() {
    let t = setup();
    let r = api::router(t.shared.clone())
        .oneshot(
            Request::builder()
                .uri("/")
                .header(header::HOST, "cassetto.local")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    assert!(
        r.headers()[header::CONTENT_SECURITY_POLICY]
            .to_str()
            .unwrap()
            .contains("default-src 'self'")
    );
    for path in [
        "/assets/app.js",
        "/assets/app.css",
        "/fonts/Inter-latin.woff2",
        "/assets/icon-192.png",
        "/assets/icon-512.png",
        "/assets/apple-touch-icon.png",
        "/apple-touch-icon.png",
        "/apple-touch-icon-precomposed.png",
    ] {
        let r = t.call("GET", path, None, None).await;
        assert_eq!(r.status, StatusCode::OK, "{path}");
    }
    // Home-Bildschirm: Manifest mit Symbolen, ohne Kopplung abrufbar
    let r = t
        .call("GET", "/assets/manifest.webmanifest", None, None)
        .await;
    assert_eq!(r.status, StatusCode::OK);
    let m = r.json;
    assert_eq!(m["display"], "standalone");
    for icon in m["icons"].as_array().unwrap() {
        let src = icon["src"].as_str().unwrap();
        let r = t.call("GET", src, None, None).await;
        assert_eq!(r.status, StatusCode::OK, "{src}");
    }
    assert_eq!(
        t.call("GET", "/assets/../Cargo.toml", None, None)
            .await
            .status,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn everything_but_pairing_needs_the_token() {
    let t = setup();
    for (m, p) in [
        ("GET", "/api/library"),
        ("GET", "/api/characters/1"),
        ("GET", "/api/search?q=x"),
        ("GET", "/api/settings"),
        ("POST", "/api/wake/preview"),
        ("GET", "/api/update"),
        ("POST", "/api/update"),
        ("GET", "/api/devices"),
        ("POST", "/api/system/power-off"),
        ("PUT", "/api/order"),
        ("DELETE", "/api/characters/1"),
    ] {
        let body = (m != "GET").then(|| json!({ "ids": [] }));
        let r = t.call(m, p, body, None).await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{m} {p}");
        assert_eq!(r.json["code"], "unpaired");
        // ein ausgedachtes Token hilft nicht
        let r = t.call(m, p, None, Some(&"a".repeat(64))).await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{m} {p}");
    }
    let r = t.call("GET", "/api/session", None, None).await;
    assert_eq!(r.json["paired"], false);
    assert_eq!(r.json["cassetto"]["version"], "0.3.0");
}

#[tokio::test]
async fn pairing_flow_shows_code_and_stores_only_the_hash() {
    let t = setup();
    let token = t.pair().await;
    assert!(pairing::plausible_token(&token));
    // Gerät: Code angezeigt, danach ausgeblendet
    assert!(matches!(
        t.events.lock().unwrap().last(),
        Some(WebEvent::PairingCode(None))
    ));
    let r = t.call("GET", "/api/session", None, Some(&token)).await;
    assert_eq!(r.json["paired"], true);
    assert_eq!(r.json["device"]["name"], "iPhone · Safari");
    // Datenbank kennt nur den Hash
    let raw: Vec<String> = {
        let db = t.shared.db();
        db.connection()
            .prepare("SELECT token_hash FROM devices")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    };
    assert_eq!(raw, vec![pairing::token_hash(&token)]);
    assert!(!raw.contains(&token));
    // Code gilt nur einmal
    let code = t.shown_code();
    let r = t
        .call("POST", "/api/pair", Some(json!({ "code": code })), None)
        .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    assert_eq!(r.json["code"], "no_code");
    // mit Token geht alles
    let r = t.call("GET", "/api/library", None, Some(&token)).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json["characters"].as_array().unwrap().len(), 7);
}

#[tokio::test]
async fn five_wrong_codes_burn_the_code() {
    let t = setup();
    t.call("POST", "/api/pair/start", None, None).await;
    let right = t.shown_code();
    let wrong = if right == "0000" { "1111" } else { "0000" };
    for left in (1..5).rev() {
        let r = t
            .call("POST", "/api/pair", Some(json!({ "code": wrong })), None)
            .await;
        assert_eq!(r.status, StatusCode::FORBIDDEN);
        assert_eq!(r.json["code"], "wrong_code");
        assert!(
            r.json["error"]
                .as_str()
                .unwrap()
                .contains(&format!("Noch {left}"))
        );
    }
    let r = t
        .call("POST", "/api/pair", Some(json!({ "code": wrong })), None)
        .await;
    assert_eq!(r.json["code"], "burned");
    assert!(matches!(
        t.events.lock().unwrap().last(),
        Some(WebEvent::PairingCode(None))
    ));
    // auch der richtige Code gilt nicht mehr
    let r = t
        .call("POST", "/api/pair", Some(json!({ "code": right })), None)
        .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    // neuer Code erst nach der Pause
    let r = t.call("POST", "/api/pair/start", None, None).await;
    assert_eq!(r.status, StatusCode::TOO_MANY_REQUESTS);
    t.shared.advance(Duration::from_secs(31));
    let r = t.call("POST", "/api/pair/start", None, None).await;
    assert_eq!(r.status, StatusCode::OK);
    // abgelaufener Code
    t.shared.advance(Duration::from_secs(121));
    let code = t.shown_code();
    let r = t
        .call("POST", "/api/pair", Some(json!({ "code": code })), None)
        .await;
    assert_eq!(r.json["code"], "no_code");
}

#[tokio::test]
async fn pair_start_again_keeps_the_code_without_waking_the_display() {
    let t = setup();
    let r = t.call("POST", "/api/pair/start", None, None).await;
    assert_eq!(r.json["expires_in"], 120);
    let shown = |t: &T| {
        t.events
            .lock()
            .unwrap()
            .iter()
            .filter(|e| matches!(e, WebEvent::PairingCode(Some(_))))
            .count()
    };
    assert_eq!(shown(&t), 1);
    t.shared.advance(Duration::from_secs(50));
    let r = t.call("POST", "/api/pair/start", None, None).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json["expires_in"], 70);
    assert_eq!(shown(&t), 1, "Display nicht erneut geweckt");
    // „Code auf dem Cassetto zeigen“: derselbe Code wird erneut angezeigt
    let r = t
        .call(
            "POST",
            "/api/pair/start",
            Some(json!({ "show": true })),
            None,
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json["expires_in"], 70);
    assert_eq!(shown(&t), 2, "Code auf Wunsch erneut angezeigt");
}

#[tokio::test]
async fn second_burned_code_doubles_the_pause() {
    let t = setup();
    for pause in [30u64, 60] {
        let r = t.call("POST", "/api/pair/start", None, None).await;
        assert_eq!(r.status, StatusCode::OK);
        let right = t.shown_code();
        let wrong = if right == "0000" { "1111" } else { "0000" };
        for _ in 0..5 {
            t.call("POST", "/api/pair", Some(json!({ "code": wrong })), None)
                .await;
        }
        let r = t.call("POST", "/api/pair/start", None, None).await;
        assert_eq!(r.status, StatusCode::TOO_MANY_REQUESTS);
        assert!(
            r.json["error"]
                .as_str()
                .unwrap()
                .contains(&format!("in {pause} s")),
            "{}",
            r.json
        );
        t.shared.advance(Duration::from_secs(pause));
    }
}

#[tokio::test]
async fn writes_need_same_origin_and_hosts_must_be_local() {
    let t = setup();
    let token = t.pair().await;
    let body = json!({ "hidden": true });
    // fremde Herkunft
    let r = t
        .call_with(
            "PATCH",
            "/api/characters/1",
            Some(body.clone()),
            Some(&token),
            Some("http://evil.com"),
            HOST,
        )
        .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    assert_eq!(r.json["code"], "origin");
    // ohne Origin und Referer
    let r = t
        .call_with(
            "PATCH",
            "/api/characters/1",
            Some(body.clone()),
            Some(&token),
            None,
            HOST,
        )
        .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    // auch die Kopplung (Login-CSRF)
    let r = t
        .call_with(
            "POST",
            "/api/pair/start",
            None,
            None,
            Some("http://evil.com"),
            HOST,
        )
        .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    // DNS-Rebinding: fremder Host-Name
    let r = t
        .call_with("GET", "/api/session", None, None, None, "evil.example.com")
        .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    // cassetto.local mit passender Herkunft geht
    let r = t
        .call_with(
            "PATCH",
            "/api/characters/1",
            Some(body),
            Some(&token),
            Some("http://cassetto.local"),
            "cassetto.local",
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    // Lesen ohne Origin ist erlaubt
    let r = t
        .call_with("GET", "/api/library", None, Some(&token), None, HOST)
        .await;
    assert_eq!(r.status, StatusCode::OK);
}

#[tokio::test]
async fn library_edits_reach_the_device() {
    let t = setup();
    let token = t.pair().await;
    let lib = t.call("GET", "/api/library", None, Some(&token)).await.json;
    let chars = lib["characters"].as_array().unwrap();
    assert_eq!(chars[2]["name"], "Benjamin Blümchen");
    assert_eq!(chars[2]["episodes"], 156);
    assert_eq!(chars[0]["heard"], 23);
    assert_eq!(chars[0]["c1"], "#ff5a4e");
    let bibi = chars[1]["id"].as_i64().unwrap();
    let conni = chars[3]["id"].as_i64().unwrap();
    let before = t.library_changes();

    // umbenennen, ausblenden, auto_follow
    let r = t
        .call(
            "PATCH",
            &format!("/api/characters/{bibi}"),
            Some(json!({ "name": "Bibi", "hidden": true, "auto_follow": true })),
            Some(&token),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    let c = t.shared.db().character(bibi).unwrap();
    assert_eq!(
        (c.name.as_str(), c.hidden, c.auto_follow),
        ("Bibi", true, true)
    );
    assert_eq!(t.library_changes(), before + 1);
    let r = t
        .call(
            "PATCH",
            &format!("/api/characters/{bibi}"),
            Some(json!({ "name": "  " })),
            Some(&token),
        )
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);

    // Reihenfolge
    let r = t
        .call(
            "PUT",
            "/api/order",
            Some(json!({ "ids": [conni, bibi] })),
            Some(&token),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    let order: Vec<i64> = t
        .shared
        .db()
        .characters(true)
        .unwrap()
        .iter()
        .map(|c| c.id)
        .collect();
    assert_eq!(&order[..2], &[conni, bibi]);

    // Folge ausblenden
    let d = t
        .call(
            "GET",
            &format!("/api/characters/{conni}"),
            None,
            Some(&token),
        )
        .await
        .json;
    let eps = d["episodes"].as_array().unwrap();
    assert_eq!(eps.len(), 64);
    assert_eq!(eps[0]["heard"], true);
    let e1 = eps[0]["id"].as_i64().unwrap();
    let r = t
        .call(
            "PATCH",
            &format!("/api/episodes/{e1}"),
            Some(json!({ "hidden": true })),
            Some(&token),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(t.shared.db().episodes(conni, false).unwrap().len(), 63);
    let r = t
        .call(
            "PATCH",
            "/api/episodes/999999",
            Some(json!({ "hidden": true })),
            Some(&token),
        )
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);

    // löschen (samt Covern)
    std::fs::create_dir_all(t.root.join("covers")).unwrap();
    let cover = t.root.join("covers/sample-conni-001_236.png");
    std::fs::write(&cover, b"x").unwrap();
    let r = t
        .call(
            "DELETE",
            &format!("/api/characters/{conni}"),
            None,
            Some(&token),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(!cover.exists());
    assert!(t.shared.db().character(conni).is_err());
}

async fn wait_job(t: &T, token: &str, job: i64) -> Value {
    for _ in 0..200 {
        let j = t
            .call("GET", &format!("/api/jobs/{job}"), None, Some(token))
            .await
            .json;
        if j["state"] != "running" {
            return j;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("Import endet nicht");
}

#[tokio::test]
async fn search_and_import_from_sample_catalog() {
    let t = setup();
    let token = t.pair().await;
    let r = t
        .call("GET", "/api/search?q=Kokos", None, Some(&token))
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json["source"]["kind"], "sample");
    let res = r.json["results"].as_array().unwrap();
    assert_eq!(res.len(), 1);
    assert_eq!(res[0]["on_device"], Value::Null);
    // vorhandene Figur ist als „Auf Cassetto“ markiert
    let r = t
        .call("GET", "/api/search?q=Conni", None, Some(&token))
        .await;
    assert!(r.json["results"][0]["on_device"].is_i64());

    let r = t
        .call(
            "GET",
            "/api/catalog/ko/albums?skip_music=true",
            None,
            Some(&token),
        )
        .await;
    assert_eq!(
        (r.json["keep"].as_i64(), r.json["filtered"].as_i64()),
        (Some(32), Some(3))
    );
    let r = t
        .call(
            "GET",
            "/api/catalog/ko/albums?skip_music=false",
            None,
            Some(&token),
        )
        .await;
    assert_eq!(r.json["keep"], 35);
    // Beispielkatalog: immer die ganze Liste; „full“ ändert nichts
    assert_eq!(r.json["complete"], true);
    let r = t
        .call(
            "GET",
            "/api/catalog/ko/albums?skip_music=false&full=true",
            None,
            Some(&token),
        )
        .await;
    assert_eq!(
        (r.json["keep"].as_i64(), r.json["complete"].as_bool()),
        (Some(35), Some(true))
    );

    let r = t
        .call("POST", "/api/import", Some(json!({ "artist_id": "ko", "name": "Der kleine Drache Kokosnuss", "auto_follow": true, "skip_music": true })), Some(&token))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    let j = wait_job(&t, &token, r.json["job"].as_i64().unwrap()).await;
    assert_eq!(j["state"], "done", "{j:?}");
    assert_eq!(j["done"], 32);
    let id = j["character_id"].as_i64().unwrap();
    let c = t.shared.db().character(id).unwrap();
    assert!(!c.hidden && c.auto_follow);
    assert!(
        t.events
            .lock()
            .unwrap()
            .contains(&WebEvent::LibraryChanged {
                toast: Some("Neu: Der kleine Drache Kokosnuss".into())
            })
    );
    // ein zweites Mal: abgelehnt
    let r = t
        .call(
            "POST",
            "/api/import",
            Some(json!({ "artist_id": "ko", "name": "Kokosnuss" })),
            Some(&token),
        )
        .await;
    assert_eq!(r.status, StatusCode::CONFLICT);
    // Unsinn in der ID
    let r = t
        .call(
            "POST",
            "/api/import",
            Some(json!({ "artist_id": "../x", "name": "x" })),
            Some(&token),
        )
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);

    // Auswahl einzelner Folgen
    let r = t
        .call(
            "POST",
            "/api/import",
            Some(json!({ "artist_id": "bobo", "name": "Bobo", "selected": ["bobo-1", "bobo-2"] })),
            Some(&token),
        )
        .await;
    let j = wait_job(&t, &token, r.json["job"].as_i64().unwrap()).await;
    assert_eq!(j["done"], 2);
    // nichts Neues beim Abgleich, solange nichts erscheint
    let bobo = j["character_id"].as_i64().unwrap();
    let r = t
        .call(
            "POST",
            &format!("/api/characters/{bobo}/sync"),
            None,
            Some(&token),
        )
        .await;
    assert_eq!(r.json["added"].as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn settings_are_validated_and_announced() {
    let t = setup();
    let token = t.pair().await;
    let r = t.call("GET", "/api/settings", None, Some(&token)).await;
    assert_eq!(r.json["auto_pause_minutes"], 30);
    assert_eq!(
        r.json["options"]["auto_pause_minutes"],
        json!([15, 30, 60, 120, 0])
    );
    // „Unbegrenzt“ (0) hin und zurück
    let r = t
        .call(
            "PUT",
            "/api/settings",
            Some(json!({ "auto_pause_minutes": 0 })),
            Some(&token),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json["auto_pause_minutes"], 0);
    assert_eq!(t.shared.db().settings().unwrap().auto_pause_minutes, 0);
    let r = t.call("GET", "/api/settings", None, Some(&token)).await;
    assert_eq!(r.json["auto_pause_minutes"], 0);
    assert!(matches!(
        t.events.lock().unwrap().last(),
        Some(WebEvent::SettingsChanged(s)) if s.auto_pause_minutes == 0
    ));
    let r = t
        .call(
            "PUT",
            "/api/settings",
            Some(json!({ "auto_pause_minutes": 60, "resume_hours": 24 })),
            Some(&token),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json["auto_pause_minutes"], 60);
    let st = t.shared.db().settings().unwrap();
    assert_eq!((st.auto_pause_minutes, st.resume_hours), (60, 24));
    assert!(matches!(
        t.events.lock().unwrap().last(),
        Some(WebEvent::SettingsChanged(s)) if s.auto_pause_minutes == 60
    ));
    for bad in [
        json!({ "auto_pause_minutes": 45 }),
        json!({ "resume_hours": 1 }),
        json!({ "volume_levels": [{ "speaker": 90, "bt": 20 }] }),
        json!({ "volume_levels": [{ "speaker": 40, "bt": 20 }, { "speaker": 90, "bt": 30 }, { "speaker": 95, "bt": 40 }] }),
        json!({ "volume_levels": [{ "speaker": 95, "bt": 20 }, { "speaker": 90, "bt": 30 }, { "speaker": 99, "bt": 40 }] }),
    ] {
        let r = t
            .call("PUT", "/api/settings", Some(bad.clone()), Some(&token))
            .await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{bad}");
    }
    let r = t
        .call("PUT", "/api/settings", Some(json!({ "volume_levels": [{ "speaker": 80, "bt": 20 }, { "speaker": 90, "bt": 40 }, { "speaker": 100, "bt": 65 }] })), Some(&token))
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(
        t.shared.db().settings().unwrap().volume_levels[0].speaker,
        80
    );
}

/// Nur am Gerät einstellbar: Speichern in der Eltern-App lässt Startseite
/// und Aussehen des Aufstehlichts stehen, ein Feld dafür gibt es nicht.
#[tokio::test]
async fn settings_keep_device_only_values() {
    use cassetto_library::settings::{HomeLayout, KEY_HOME_LAYOUT, KEY_WAKE_LOOK, WakeLook};
    let t = setup();
    let token = t.pair().await;
    let mut look = WakeLook::default();
    look.slots[0].color = 7;
    look.slots[1].level = 3;
    {
        let db = t.shared.db();
        db.set_setting(KEY_WAKE_LOOK, &look.to_json()).unwrap();
        db.set_setting(KEY_HOME_LAYOUT, HomeLayout::TwoRows.as_str())
            .unwrap();
    }
    let r = t
        .call(
            "PUT",
            "/api/settings",
            Some(json!({
                "auto_pause_minutes": 60,
                "wake_look": "{}",
                "home_layout": "one_row",
            })),
            Some(&token),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(r.json.get("wake_look").is_none());
    let st = t.shared.db().settings().unwrap();
    assert_eq!(st.auto_pause_minutes, 60);
    assert_eq!(st.wake_look, look);
    assert_eq!(st.home_layout, HomeLayout::TwoRows);
    assert_eq!(
        t.shared.db().setting(KEY_WAKE_LOOK).unwrap(),
        Some(look.to_json())
    );
}

/// „Jetzt starten“ aus der Eltern-App: Morgen und Erlaubnis bestimmt der
/// Server wie das Gerät; Starten schaltet an und nimmt „Heute aus“ zurück.
#[tokio::test]
async fn wake_start_by_hand() {
    use cassetto_library::settings::WakePatch;
    use cassetto_library::wake::{Date, LocalTime};
    let t = setup();
    let now: Arc<Mutex<Option<LocalTime>>> =
        Arc::new(Mutex::new(LocalTime::parse("2026-12-07T16:00")));
    let n = now.clone();
    t.shared
        .set_wake_clock(Arc::new(move || *n.lock().unwrap()));
    let token = t.pair().await;
    let put = |body: Value| {
        let t = &t;
        let token = token.clone();
        async move {
            t.call("PUT", "/api/settings", Some(body), Some(&token))
                .await
        }
    };
    // Mo 16:00: für Di 07:00 noch zu früh (höchstens 14 h vorher)
    let r = t.call("GET", "/api/settings", None, Some(&token)).await;
    assert_eq!(r.json["wake_can_start"], false);
    assert_eq!(r.json["wake_start_label"], "Jetzt starten");
    assert_eq!(r.json["wake_start_sub"], "Geht ab 17:00");
    let r = put(json!({ "wake_start_current": true })).await;
    assert_eq!(r.status, StatusCode::CONFLICT);
    assert_eq!(r.json["code"], "too_early");
    assert!(!t.shared.db().settings().unwrap().wake.enabled);
    // 20:00, aus und Di ausgesetzt: Starten schaltet an, nimmt „Heute aus“ zurück
    *now.lock().unwrap() = LocalTime::parse("2026-12-07T20:00");
    put(json!({ "wake_skip_current": true })).await;
    let r = t.call("GET", "/api/settings", None, Some(&token)).await;
    assert_eq!(r.json["wake_can_start"], true);
    assert_eq!(r.json["wake_start_sub"], "Rot bis 07:00, dann Grün");
    let before = t.events.lock().unwrap().len();
    let r = put(json!({ "wake_start_current": true })).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.json);
    assert_eq!(r.json["wake_enabled"], true);
    assert_eq!(r.json["wake_start"], "2026-12-08");
    assert_eq!(r.json["wake_started"], true);
    assert_eq!(r.json["wake_skip"], Value::Null);
    assert_eq!(r.json["wake_status"], "Rot bis 07:00");
    assert_eq!(r.json["wake_start_label"], "Start zurücknehmen");
    let ev: Vec<WebEvent> = t.events.lock().unwrap()[before..].to_vec();
    assert_eq!(
        ev[1],
        WebEvent::WakeChanged(WakePatch {
            enabled: Some(true),
            skip: Some(None),
            start: Some(Date::parse("2026-12-08")),
            ..WakePatch::default()
        })
    );
    // „Heute aus“ danach: Start entfällt mit
    let r = put(json!({ "wake_skip_current": true })).await;
    assert_eq!(r.json["wake_start"], Value::Null);
    assert_eq!(r.json["wake_skip"], "2026-12-08");
    put(json!({ "wake_skip_current": false })).await;
    put(json!({ "wake_start_current": true })).await;
    // zurücknehmen
    let r = put(json!({ "wake_start_current": false })).await;
    assert_eq!(r.json["wake_start"], Value::Null);
    assert_eq!(r.json["wake_status"], "An · Grün ab 07:00");
    assert_eq!(r.json["wake_enabled"], true, "bleibt an");
    // mit „Heute aus“ zusammen: unklar
    let r = put(json!({ "wake_start_current": true, "wake_skip_current": false })).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    let r = put(json!({ "wake_start_current": true, "wake_enabled": false })).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "Starten und Ausschalten");
    // explizites „Heute aus“-Datum nimmt den Start ebenso zurück
    put(json!({ "wake_start_current": true })).await;
    let r = put(json!({ "wake_skip": "2026-12-08" })).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.json);
    assert_eq!(r.json["wake_start"], Value::Null);
    assert_eq!(r.json["wake_started"], false);
    put(json!({ "wake_skip": null })).await;
    // Ausschalten nimmt den Start zurück (sonst sofort Rot beim Einschalten)
    put(json!({ "wake_start_current": true })).await;
    let r = put(json!({ "wake_enabled": false })).await;
    assert_eq!(r.json["wake_start"], Value::Null);
    let r = put(json!({ "wake_enabled": true })).await;
    assert_eq!(r.json["wake_status"], "An · Grün ab 07:00");
    // Zeit und Start in einer Anfrage: Start mit der neuen Zeit
    let r = put(json!({ "wake_time": "06:30", "wake_start_current": true })).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.json);
    assert_eq!(r.json["wake_status"], "Rot bis 06:30");
    put(json!({ "wake_time": "07:00", "wake_start_current": false })).await;
    // Grün läuft: zu spät
    *now.lock().unwrap() = LocalTime::parse("2026-12-08T07:10");
    let r = put(json!({ "wake_start_current": true })).await;
    assert_eq!(r.status, StatusCode::CONFLICT);
    assert_eq!(r.json["code"], "done");
    // ohne sichere Uhrzeit nicht
    *now.lock().unwrap() = None;
    let r = put(json!({ "wake_start_current": true })).await;
    assert_eq!(r.status, StatusCode::CONFLICT);
    assert_eq!(r.json["code"], "unsynced");
    let r = t.call("GET", "/api/settings", None, Some(&token)).await;
    assert_eq!(r.json["wake_can_start"], false);
    assert_eq!(r.json["wake_start_sub"], "Erst mit sicherer Uhrzeit");
}

/// Aufstehlicht: Felder prüfen, nur geänderte Schlüssel schreiben, nur die
/// geänderten Felder ans Gerät melden, Zustand mit derselben Zeitlogik.
#[tokio::test]
async fn wake_settings_are_validated_saved_and_announced() {
    use cassetto_library::settings::{KEY_WAKE_LOOK, KEY_WAKE_TIME, WakeLook, WakePatch};
    use cassetto_library::wake::{Date, LocalTime};
    let t = setup();
    // Montag 05:00 (Rot bis 07:00, sobald an)
    let now: Arc<Mutex<Option<LocalTime>>> =
        Arc::new(Mutex::new(LocalTime::parse("2026-12-07T05:00")));
    let n = now.clone();
    t.shared
        .set_wake_clock(Arc::new(move || *n.lock().unwrap()));
    let mut look = WakeLook::default();
    look.slots[1].color = 3;
    t.shared
        .db()
        .set_setting(KEY_WAKE_LOOK, &look.to_json())
        .unwrap();
    let token = t.pair().await;
    let r = t.call("GET", "/api/settings", None, Some(&token)).await;
    assert_eq!(r.json["wake_enabled"], false, "Standard aus");
    assert_eq!(r.json["wake_time"], "07:00");
    assert_eq!(r.json["wake_weekend_time"], "08:00");
    assert_eq!(r.json["wake_red_minutes"], 0, "Standard: Rot ab Start");
    assert_eq!(r.json["wake_green_minutes"], 60);
    assert_eq!(r.json["wake_skip"], Value::Null);
    assert_eq!(r.json["wake_status"], "Aus");
    assert_eq!(r.json["wake_morning"], "2026-12-07");
    assert_eq!(
        r.json["options"]["wake_red_minutes"],
        json!([0, 30, 60, 90, 120, 150, 180])
    );
    assert_eq!(
        r.json["options"]["wake_green_minutes"],
        json!([15, 30, 60, 120])
    );
    assert!(r.json.get("wake_look").is_none());

    // Einschalten und Zeiten (jede Minute erlaubt)
    let before = t.events.lock().unwrap().len();
    let r = t
        .call(
            "PUT",
            "/api/settings",
            Some(json!({ "wake_enabled": true, "wake_time": "06:47", "wake_red_minutes": 0 })),
            Some(&token),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.json);
    assert_eq!(r.json["wake_time"], "06:47");
    assert_eq!(r.json["wake_status"], "An · Grün ab 06:47");
    let st = t.shared.db().settings().unwrap();
    assert!(st.wake.enabled);
    assert_eq!((st.wake.time, st.wake.red_minutes), (6 * 60 + 47, 0));
    assert_eq!(st.wake_look, look, "Aussehen bleibt");
    let ev: Vec<WebEvent> = t.events.lock().unwrap()[before..].to_vec();
    assert!(matches!(ev[0], WebEvent::SettingsChanged(_)));
    assert_eq!(
        ev[1],
        WebEvent::WakeChanged(WakePatch {
            enabled: Some(true),
            time: Some(6 * 60 + 47),
            red_minutes: Some(0),
            ..WakePatch::default()
        }),
        "nur die geänderten Felder"
    );
    // nicht gesendete Schlüssel werden nicht geschrieben (Gerät schreibt sie)
    assert_eq!(
        t.shared
            .db()
            .setting(cassetto_library::settings::KEY_WAKE_WEEKEND_TIME)
            .unwrap(),
        None
    );
    assert_eq!(
        t.shared.db().setting(KEY_WAKE_TIME).unwrap().as_deref(),
        Some("06:47")
    );

    // Rot jetzt, „Heute aus“ für den angezeigten Morgen und zurück
    let r = t
        .call(
            "PUT",
            "/api/settings",
            Some(json!({ "wake_red_minutes": 150 })),
            Some(&token),
        )
        .await;
    assert_eq!(r.json["wake_status"], "Rot bis 06:47");
    assert_eq!(r.json["wake_skipped"], false);
    let morning = r.json["wake_morning"].as_str().unwrap().to_string();
    let r = t
        .call(
            "PUT",
            "/api/settings",
            Some(json!({ "wake_skip": morning })),
            Some(&token),
        )
        .await;
    assert_eq!(
        r.json["wake_status"],
        "Aus für Mo 07.12. – danach wieder an"
    );
    assert_eq!(r.json["wake_skipped"], true);
    assert_eq!(r.json["wake_skip_label"], "Wieder an");
    assert_eq!(r.json["wake_morning_label"], "Mo 07.12.");
    assert_eq!(r.json["wake_skip"], "2026-12-07");
    assert_eq!(
        t.events.lock().unwrap().last(),
        Some(&WebEvent::WakeChanged(WakePatch {
            skip: Some(Date::parse("2026-12-07")),
            ..WakePatch::default()
        }))
    );
    // am nächsten Tag gilt es wieder
    *now.lock().unwrap() = LocalTime::parse("2026-12-08T05:00");
    let r = t.call("GET", "/api/settings", None, Some(&token)).await;
    assert_eq!(r.json["wake_status"], "Rot bis 06:47");
    assert_eq!(r.json["wake_skipped"], false);
    *now.lock().unwrap() = LocalTime::parse("2026-12-07T05:00");
    for clear in [json!({ "wake_skip": null }), json!({ "wake_skip": "" })] {
        t.call(
            "PUT",
            "/api/settings",
            Some(json!({ "wake_skip": morning })),
            Some(&token),
        )
        .await;
        let r = t
            .call("PUT", "/api/settings", Some(clear.clone()), Some(&token))
            .await;
        assert_eq!(r.status, StatusCode::OK, "{clear}");
        assert_eq!(r.json["wake_skip"], Value::Null, "{clear}");
        assert_eq!(r.json["wake_status"], "Rot bis 06:47");
    }
    // „Heute aus“ ohne Datum: der Server bestimmt den Morgen beim Eintreffen.
    // Seite um 05:00 geladen (Morgen Mo), abgeschickt erst um 21:00: Di
    *now.lock().unwrap() = LocalTime::parse("2026-12-07T21:00");
    let r = t
        .call(
            "PUT",
            "/api/settings",
            Some(json!({ "wake_skip_current": true })),
            Some(&token),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.json);
    assert_eq!(r.json["wake_skip"], "2026-12-08");
    assert_eq!(r.json["wake_skipped"], true);
    assert_eq!(
        r.json["wake_status"],
        "Aus für Di 08.12. – danach wieder an"
    );
    assert_eq!(
        t.events.lock().unwrap().last(),
        Some(&WebEvent::WakeChanged(WakePatch {
            skip: Some(Date::parse("2026-12-08")),
            ..WakePatch::default()
        }))
    );
    // das alte Datum (Mo) von der lange offenen Seite: abgewiesen, nichts geändert
    let r = t
        .call(
            "PUT",
            "/api/settings",
            Some(json!({ "wake_skip": "2026-12-07" })),
            Some(&token),
        )
        .await;
    assert_eq!(r.status, StatusCode::CONFLICT);
    assert_eq!(
        r.json["error"],
        "Der Morgen Mo 07.12. ist schon vorbei – Seite neu laden"
    );
    assert_eq!(
        t.shared.db().settings().unwrap().wake.skip,
        Date::parse("2026-12-08")
    );
    let r = t
        .call(
            "PUT",
            "/api/settings",
            Some(json!({ "wake_skip_current": false })),
            Some(&token),
        )
        .await;
    assert_eq!(r.json["wake_skip"], Value::Null);
    assert_eq!(r.json["wake_skip_label"], "Morgen früh aus");
    assert_eq!(r.json["wake_morning_label"], "Di 08.12.");
    // beides zugleich: unklar
    let r = t
        .call(
            "PUT",
            "/api/settings",
            Some(json!({ "wake_skip_current": true, "wake_skip": "2026-12-08" })),
            Some(&token),
        )
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    // „Heute aus“ mit den Zeiten derselben Anfrage: Aufstehen 23:30 → heute
    let r = t
        .call(
            "PUT",
            "/api/settings",
            Some(json!({ "wake_time": "23:30", "wake_skip_current": true })),
            Some(&token),
        )
        .await;
    assert_eq!(r.json["wake_skip"], "2026-12-07");
    t.call(
        "PUT",
        "/api/settings",
        Some(json!({ "wake_time": "06:47", "wake_skip_current": false })),
        Some(&token),
    )
    .await;
    *now.lock().unwrap() = LocalTime::parse("2026-12-07T05:00");

    // Uhrzeit nicht synchronisiert: Status sagt es, „Heute aus“ ohne Morgen
    *now.lock().unwrap() = None;
    let r = t.call("GET", "/api/settings", None, Some(&token)).await;
    assert_eq!(r.json["wake_status"], "Uhrzeit nicht synchronisiert");
    assert_eq!(r.json["wake_morning"], Value::Null);
    let r = t
        .call(
            "PUT",
            "/api/settings",
            Some(json!({ "wake_skip_current": true })),
            Some(&token),
        )
        .await;
    assert_eq!(r.status, StatusCode::CONFLICT);
    assert_eq!(r.json["code"], "unsynced");

    // Ungültiges wird abgewiesen und ändert nichts
    let before = t.shared.db().settings().unwrap();
    for bad in [
        json!({ "wake_time": "7" }),
        json!({ "wake_time": "24:00" }),
        json!({ "wake_time": "07:60" }),
        json!({ "wake_weekend_time": "acht" }),
        json!({ "wake_red_minutes": 45 }),
        json!({ "wake_red_minutes": 240 }),
        json!({ "wake_green_minutes": 0 }),
        json!({ "wake_green_minutes": 90 }),
        json!({ "wake_skip": "morgen" }),
        json!({ "wake_skip": 20261207 }),
        json!({ "wake_enabled": "ja" }),
        json!({ "wake_enabled": true, "wake_time": "25:00" }),
    ] {
        let r = t
            .call("PUT", "/api/settings", Some(bad.clone()), Some(&token))
            .await;
        assert!(r.status.is_client_error(), "{bad}: {}", r.status);
    }
    assert_eq!(t.shared.db().settings().unwrap(), before);
    let r = t
        .call(
            "PUT",
            "/api/settings",
            Some(json!({ "wake_green_minutes": 90 })),
            Some(&token),
        )
        .await;
    assert_eq!(
        r.json["error"],
        "Grün bleibt an: 15, 30, 60 oder 120 Minuten"
    );
    // Aussehen bleibt auch über die neuen Felder unverändert
    assert_eq!(t.shared.db().settings().unwrap().wake_look, look);
}

#[tokio::test]
async fn wake_preview_reaches_the_device() {
    let t = setup();
    let token = t.pair().await;
    let r = t
        .call("POST", "/api/wake/preview", Some(json!({})), Some(&token))
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(
        t.events.lock().unwrap().last(),
        Some(&WebEvent::WakePreview)
    );
    // Einstellungen am Gerät offen: die Vorschau käme nicht an, sagen statt „ok“
    t.shared.set_device_settings_open(true);
    let before = t.events.lock().unwrap().len();
    let r = t
        .call("POST", "/api/wake/preview", Some(json!({})), Some(&token))
        .await;
    assert_eq!(r.status, StatusCode::CONFLICT);
    assert_eq!(
        r.json["error"],
        "Am Cassetto sind gerade die Einstellungen offen – erst dort schließen"
    );
    assert_eq!(t.events.lock().unwrap().len(), before, "nichts gemeldet");
    t.shared.set_device_settings_open(false);
    let r = t
        .call("POST", "/api/wake/preview", Some(json!({})), Some(&token))
        .await;
    assert_eq!(r.status, StatusCode::OK);
}

#[tokio::test]
async fn update_request_and_status() {
    let t = setup();
    let token = t.pair().await;
    std::fs::write(
        t.root.join("var/lib/cassetto/update-status.json"),
        r#"{"time":1795390616,"result":"up-to-date","message":"0.3.0 ist aktuell","current":"0.3.0","last_ok":1795390616}"#,
    )
    .unwrap();
    let r = t.call("GET", "/api/update", None, Some(&token)).await;
    assert_eq!(r.json["version"], "0.3.0");
    assert_eq!(r.json["status"]["result"], "up-to-date");
    assert_eq!(r.json["requested"], false);
    let r = t.call("POST", "/api/update", None, Some(&token)).await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(t.root.join("run/cassetto/update-request").exists());
    let r = t.call("GET", "/api/update", None, Some(&token)).await;
    assert_eq!(r.json["requested"], true);
    // ohne /run/cassetto (Mac): verständlicher Fehler
    std::fs::remove_dir_all(t.root.join("run/cassetto")).unwrap();
    let r = t.call("POST", "/api/update", None, Some(&token)).await;
    assert_eq!(r.json["code"], "unsupported");
}

#[tokio::test]
async fn devices_can_be_listed_and_removed() {
    let t = setup();
    let a = t.pair().await;
    let b = t.pair().await;
    let r = t.call("GET", "/api/devices", None, Some(&a)).await;
    let list = r.json["devices"].as_array().unwrap().clone();
    assert_eq!(list.len(), 2);
    assert_eq!(list.iter().filter(|d| d["current"] == true).count(), 1);
    let other = list.iter().find(|d| d["current"] == false).unwrap()["id"]
        .as_i64()
        .unwrap();
    let r = t
        .call("DELETE", &format!("/api/devices/{other}"), None, Some(&a))
        .await;
    assert_eq!(r.json["self"], false);
    assert_eq!(
        t.call("GET", "/api/library", None, Some(&b)).await.status,
        StatusCode::UNAUTHORIZED
    );
    // sich selbst entfernen löscht das Cookie
    let me = list.iter().find(|d| d["current"] == true).unwrap()["id"]
        .as_i64()
        .unwrap();
    let r = t
        .call("DELETE", &format!("/api/devices/{me}"), None, Some(&a))
        .await;
    assert!(r.cookie.unwrap().contains("Max-Age=0"));
    assert_eq!(
        t.call("GET", "/api/library", None, Some(&a)).await.status,
        StatusCode::UNAUTHORIZED
    );
}

#[test]
fn sync_runs_only_for_due_figures() {
    let t = setup();
    // Figur mit auto_follow aus dem Katalog importieren, dann „neue Folge“
    let mut lib = (t.shared.opener)().unwrap();
    let cat = SampleCatalog::with_extra(0);
    let a = cassetto_catalog::CatalogProvider::search_artists(&cat, "Leo")
        .unwrap()
        .remove(0);
    let r = cassetto_catalog::import::import_artist(
        &mut lib,
        &cat,
        &t.shared.cfg.covers_dir,
        &a,
        &cassetto_catalog::import::ImportOptions {
            auto_follow: true,
            skip_music: true,
            ..Default::default()
        },
        // vor zwei Tagen
        cassetto_library::unix_now() - 2 * 86_400,
        &mut |_| {},
    )
    .unwrap();
    // Der Abgleich im Server nutzt seinen eigenen Katalog (ohne Zuwachs):
    // fällig, aber nichts Neues → kein Ereignis, synced_at aktualisiert
    t.shared.run_sync();
    assert_eq!(t.library_changes(), 0);
    let ch = lib.character(r.character_id).unwrap();
    assert!(ch.synced_at.unwrap() > cassetto_library::unix_now() - 60);
}

// ---------------------------------------------------------------- Figurenbild

/// Beispielkatalog mit Künstlerbildern; merkt sich die Bild-Adressen.
struct Pictured {
    inner: SampleCatalog,
    urls: Mutex<Vec<(String, Option<String>)>>,
}

fn png(w: u32, h: u32) -> Vec<u8> {
    let img = image::RgbImage::from_fn(w, h, |x, y| image::Rgb([x as u8, y as u8, 200]));
    let mut out = Vec::new();
    image::DynamicImage::ImageRgb8(img)
        .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .unwrap();
    out
}

impl CatalogProvider for Pictured {
    fn source_kind(&self) -> &'static str {
        self.inner.source_kind()
    }
    fn label(&self) -> &'static str {
        self.inner.label()
    }
    fn artist_ref(&self, artist_id: &str) -> String {
        self.inner.artist_ref(artist_id)
    }
    fn artist_id_from_ref<'a>(&self, source_ref: &'a str) -> Option<&'a str> {
        self.inner.artist_id_from_ref(source_ref)
    }
    fn search_artists(&self, query: &str) -> Result<Vec<Artist>, CatalogError> {
        self.inner.search_artists(query)
    }
    fn artist_albums(&self, artist_id: &str) -> Result<Vec<Album>, CatalogError> {
        self.inner.artist_albums(artist_id)
    }
    fn album_tracks(&self, album: &Album) -> Result<Vec<AlbumTrack>, CatalogError> {
        self.inner.album_tracks(album)
    }
    fn cover(&self, album: &Album) -> Result<Option<Vec<u8>>, CatalogError> {
        self.inner.cover(album)
    }
    fn cover_key(&self, artist_id: &str, album: &Album, number: Option<i64>) -> String {
        self.inner.cover_key(artist_id, album, number)
    }
    fn artist_image(
        &self,
        artist_id: &str,
        image_url: Option<&str>,
    ) -> Result<Option<Vec<u8>>, CatalogError> {
        self.urls
            .lock()
            .unwrap()
            .push((artist_id.to_owned(), image_url.map(str::to_owned)));
        Ok(Some(png(40, 30)))
    }
}

#[tokio::test]
async fn character_image_is_imported_listed_and_served_to_paired_phones_only() {
    let p = Arc::new(Pictured {
        inner: SampleCatalog::with_extra(0),
        urls: Mutex::default(),
    });
    let t = setup_with(p.clone(), |_| {});
    let token = t.pair().await;
    // Beispiel-Bibliothek: ohne Bild → `image` null, Route 404
    let lib = t.call("GET", "/api/library", None, Some(&token)).await.json;
    let bibi = lib["characters"][1]["id"].as_i64().unwrap();
    assert_eq!(lib["characters"][1]["image"], Value::Null);
    let r = t
        .call(
            "GET",
            &format!("/api/characters/{bibi}/image"),
            None,
            Some(&token),
        )
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);

    // Import mit Bild-Adresse aus der Suche
    let url = "https://i.scdn.co/image/ab6761610000e5eb";
    let r = t
        .call(
            "POST",
            "/api/import",
            Some(json!({ "artist_id": "ko", "name": "Kokosnuss", "skip_music": true, "image_url": url })),
            Some(&token),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    let j = wait_job(&t, &token, r.json["job"].as_i64().unwrap()).await;
    assert_eq!(j["state"], "done", "{j:?}");
    let id = j["character_id"].as_i64().unwrap();
    assert!(
        p.urls
            .lock()
            .unwrap()
            .contains(&("ko".into(), Some(url.into())))
    );
    let d = t
        .call("GET", &format!("/api/characters/{id}"), None, Some(&token))
        .await
        .json;
    let image = d["character"]["image"].as_str().unwrap().to_owned();
    assert_eq!(
        image,
        format!("/api/characters/{id}/image?k=sample-artist-ko")
    );
    let lib = t.call("GET", "/api/library", None, Some(&token)).await.json;
    let listed = lib["characters"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == id)
        .unwrap()
        .clone();
    assert_eq!(listed["image"], image.as_str());

    let r = t.call("GET", &image, None, Some(&token)).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.headers[header::CONTENT_TYPE], "image/png");
    assert!(
        r.headers[header::CACHE_CONTROL]
            .to_str()
            .unwrap()
            .contains("max-age=")
    );
    let img = image::load_from_memory(&r.body).unwrap();
    assert_eq!((img.width(), img.height()), (262, 262));
    // ohne Kopplung nicht
    let r = t.call("GET", &image, None, None).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    // Datei weg → 404 statt Fehler
    std::fs::remove_file(t.root.join("covers/sample-artist-ko_262.png")).unwrap();
    let r = t.call("GET", &image, None, Some(&token)).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let r = t
        .call("GET", "/api/characters/999999/image", None, Some(&token))
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}

#[test]
fn sync_tick_backfills_images_and_tells_the_device() {
    let p = Arc::new(Pictured {
        inner: SampleCatalog::with_extra(0),
        urls: Mutex::default(),
    });
    let t = setup_with(p.clone(), |_| {});
    t.shared.run_sync();
    // höchstens drei je Takt, ohne Bild-Adresse (fragt den Anbieter)
    let urls = p.urls.lock().unwrap().clone();
    assert_eq!(urls.len(), cassetto_catalog::import::MAX_IMAGES_PER_TICK);
    assert!(urls.iter().all(|(_, u)| u.is_none()));
    let with_image = t
        .shared
        .db()
        .characters(true)
        .unwrap()
        .iter()
        .filter(|c| c.image_key.is_some())
        .count();
    assert_eq!(with_image, 3);
    assert_eq!(t.library_changes(), 1);
    assert!(matches!(
        t.events.lock().unwrap().last(),
        Some(WebEvent::LibraryChanged { toast: None })
    ));
}

/// Notbetrieb: cassetto-core öffnet die leere Ersatz-Bibliothek im Speicher
/// (`into_emergency`), der Cover-Ordner ist der echte. Start und Takt der
/// Eltern-App löschen und schreiben dort nichts.
#[test]
fn emergency_library_leaves_the_covers_alone() {
    let n = SEQ.fetch_add(1, Ordering::SeqCst);
    let name = format!("cassetto-web-notbetrieb-{}-{n}", std::process::id());
    let root = std::env::temp_dir().join(&name);
    let _ = std::fs::remove_dir_all(&root);
    let covers = root.join("covers");
    std::fs::create_dir_all(&covers).unwrap();
    let files = ["sp-album1_262.png", "sp-artist-x_262.png", "x.tmp1-2"];
    for f in files {
        std::fs::write(covers.join(f), b"x").unwrap();
    }
    let mem = name.clone();
    let opener: crate::Opener = Arc::new(move || {
        Library::open_shared_memory(&mem)
            .ok()
            .map(Library::into_emergency)
    });
    let keep = opener().unwrap();
    // eine Figur ohne Bild, damit ein Nachladen etwas zu tun hätte
    keep.add_character(&cassetto_library::NewCharacter {
        name: "Bibi".into(),
        source_kind: "sample".into(),
        source_ref: Some("sample:bibi".into()),
        ..Default::default()
    })
    .unwrap();
    let mut cfg = WebConfig::new(0, covers.clone(), "0.3.0");
    cfg.paths = Paths::under(&root);
    let p = Arc::new(Pictured {
        inner: SampleCatalog::with_extra(0),
        urls: Mutex::default(),
    });
    let shared = Shared::new(cfg, opener, p.clone(), Arc::new(|_| {})).unwrap();
    for f in files {
        assert!(covers.join(f).exists(), "{f}");
    }
    shared.run_sync();
    assert!(p.urls.lock().unwrap().is_empty(), "kein Nachladen");
    assert_eq!(std::fs::read_dir(&covers).unwrap().count(), files.len());
    drop(keep);
    let _ = std::fs::remove_dir_all(&root);
}

// ---------------------------------------------------------------- Phase 4: System

fn with_system(t: &T) -> cassetto_system::SystemHandle {
    let h = cassetto_system::SystemHandle::start(
        cassetto_system::Options {
            backend: cassetto_system::Backend::Fake,
            flush_delay: Duration::ZERO,
            ..Default::default()
        },
        || {},
    );
    t.shared.set_system(h.clone());
    wait_for(&h, |s| s.wifi.link.connected && s.bt.powered);
    h
}

fn wait_for(h: &cassetto_system::SystemHandle, f: impl Fn(&cassetto_system::SystemState) -> bool) {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while !f(&h.state()) {
        assert!(std::time::Instant::now() < deadline, "{:?}", h.state());
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[tokio::test]
async fn system_status_needs_pairing_and_shows_wifi_and_bluetooth() {
    let t = setup();
    let r = t.call("GET", "/api/system", None, None).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    let token = t.pair().await;
    // ohne System (z. B. Demo): nur „nicht verfügbar“
    let r = t.call("GET", "/api/system", None, Some(&token)).await;
    assert_eq!(r.json["available"], false);
    let h = with_system(&t);
    let r = t.call("GET", "/api/system", None, Some(&token)).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json["wifi"]["connected"], true);
    assert_eq!(r.json["wifi"]["ssid"], "Heim");
    assert_eq!(r.json["wifi"]["saved"], json!(["Heim"]));
    assert_eq!(r.json["bluetooth"]["powered"], true);
    assert_eq!(r.json["bluetooth"]["connected"], Value::Null);
    assert!(r.json.to_string().find("password").is_none());
    h.shutdown(Duration::from_secs(1));
}

#[tokio::test]
async fn power_off_only_paired_and_never_during_an_update() {
    const PATH: &str = "/api/system/power-off";
    let t = setup();
    let off = |t: &T| t.events.lock().unwrap().contains(&WebEvent::PowerOff);
    let token = t.pair().await;
    // ohne System (z. B. Demo): verständlicher Fehler
    let r = t.call("POST", PATH, None, Some(&token)).await;
    assert_eq!(r.status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(r.json["code"], "unsupported");
    let h = with_system(&t);
    let r = t.call("POST", PATH, None, None).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    // fremde Seite im Browser eines gekoppelten Handys
    let r = t
        .call_with(
            "POST",
            PATH,
            None,
            Some(&token),
            Some("http://boese.example"),
            HOST,
        )
        .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    // Update angefordert: erst fertig werden lassen
    let request = t.root.join("run/cassetto/update-request");
    std::fs::write(&request, "1\n").unwrap();
    let r = t.call("POST", PATH, None, Some(&token)).await;
    assert_eq!(r.status, StatusCode::CONFLICT);
    assert_eq!(r.json["code"], "updating");
    assert!(!off(&t), "Gerät darf bis hier nichts melden");
    std::fs::remove_file(&request).unwrap();
    let r = t.call("POST", PATH, None, Some(&token)).await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(off(&t));
    h.shutdown(Duration::from_secs(1));
}

#[tokio::test]
async fn setup_portal_redirects_lists_networks_and_connects() {
    let t = setup();
    let h = with_system(&t);
    // ohne Hotspot: keine Einrichtung, keine Weiterleitung
    let r = t.call("GET", "/api/setup", None, None).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let r = t
        .call_with(
            "GET",
            "/generate_204",
            None,
            None,
            None,
            "connectivitycheck.gstatic.com",
        )
        .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);

    h.wifi(cassetto_system::WifiCmd::SetupStart);
    wait_for(&h, |s| {
        s.setup.phase == cassetto_system::SetupPhase::Hotspot
    });
    // Captive-Portal-Prüfungen der Handys landen auf der Einrichtungsseite
    for (host, path) in [
        ("connectivitycheck.gstatic.com", "/generate_204"),
        ("captive.apple.com", "/hotspot-detect.html"),
        ("10.42.0.1", "/"),
    ] {
        let r = t.call_with("GET", path, None, None, None, host).await;
        assert_eq!(r.status, StatusCode::FOUND, "{host}{path}");
        assert_eq!(r.location.as_deref(), Some("http://10.42.0.1/setup"));
    }
    let r = t
        .call_with("GET", "/setup", None, None, None, "10.42.0.1")
        .await;
    assert_eq!(r.status, StatusCode::OK);
    let r = t
        .call_with("GET", "/api/setup", None, None, None, "10.42.0.1")
        .await;
    assert_eq!(r.json["phase"], "hotspot");
    assert_eq!(r.json["networks"][0]["ssid"], "Heim");
    assert!(r.json["ends_in_s"].as_u64().unwrap() > 500);
    assert!(
        r.json.get("password").is_none(),
        "Hotspot-Passwort nie über die API"
    );
    // nur aus dem Hotspot-Netz: nicht aus dem Heimnetz (auch nicht über
    // die Hotspot-Adresse)
    for peer in ["192.168.1.50:50000", "[::1]:50000", "10.43.0.5:1"] {
        let r = t
            .call_from(peer, "GET", "/api/setup", None, None, None, "10.42.0.1")
            .await;
        assert_eq!(r.status, StatusCode::NOT_FOUND, "{peer}");
        let r = t
            .call_from(
                peer,
                "POST",
                "/api/setup/connect",
                Some(json!({ "ssid": "Nachbar", "password": "geheim123" })),
                None,
                Some("http://10.42.0.1"),
                "10.42.0.1",
            )
            .await;
        assert_eq!(r.status, StatusCode::NOT_FOUND, "{peer}");
    }
    let r = t
        .call_from(
            "[::ffff:10.42.0.9]:1",
            "GET",
            "/api/setup",
            None,
            None,
            None,
            "10.42.0.1",
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);

    let origin = Some("http://10.42.0.1");
    // fremde Seite darf nicht verbinden lassen
    let r = t
        .call_with(
            "POST",
            "/api/setup/connect",
            Some(json!({ "ssid": "Nachbar", "password": "geheim123" })),
            None,
            Some("http://evil.example"),
            "10.42.0.1",
        )
        .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    let r = t
        .call_with(
            "POST",
            "/api/setup/connect",
            Some(json!({ "ssid": "Nachbar", "password": "kurz" })),
            None,
            origin,
            "10.42.0.1",
        )
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    assert!(r.json["error"].as_str().unwrap().contains("8 bis 63"));
    let r = t
        .call_with(
            "POST",
            "/api/setup/connect",
            Some(json!({ "ssid": "Nachbar", "password": "geheim123" })),
            None,
            origin,
            "10.42.0.1",
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    wait_for(&h, |s| s.setup.phase == cassetto_system::SetupPhase::Joined);
    assert_eq!(h.state().wifi.link.ssid.as_deref(), Some("Nachbar"));
    // danach wieder normal: keine Einrichtung, Eltern-App unter cassetto.local
    let r = t
        .call_with("GET", "/", None, None, None, "cassetto.local")
        .await;
    assert_eq!(r.status, StatusCode::OK);
    let r = t
        .call_with("GET", "/api/setup", None, None, None, "10.42.0.1")
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    h.shutdown(Duration::from_secs(1));
}

#[tokio::test]
async fn device_can_show_pairing_code() {
    let t = setup();
    t.shared.show_pairing_code().unwrap();
    let code = t.shown_code();
    assert_eq!(code.len(), 4);
    // gleicher Code beim zweiten Mal (gilt noch)
    t.shared.show_pairing_code().unwrap();
    assert_eq!(t.shown_code(), code);
    let r = t
        .call("POST", "/api/pair", Some(json!({ "code": code })), None)
        .await;
    assert_eq!(r.status, StatusCode::OK);
}

#[tokio::test]
async fn spotify_status_shows_soloist_link_and_build_age() {
    let t = setup();
    let r = t.call("GET", "/api/spotify", None, None).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    let token = t.pair().await;
    // Beispielkatalog, kein Soloist: nichts bekannt
    let r = t.call("GET", "/api/spotify", None, Some(&token)).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json["source"], "sample");
    assert_eq!(r.json["soloist"]["key"], false);
    assert_eq!(r.json["soloist"]["logged_in"], Value::Null);
    assert_eq!(r.json["soloist"]["age_days"], Value::Null);
    // Soloist läuft, noch niemand hat „Cassetto“ gewählt; Build 10 Tage alt
    let paths = t.shared.cfg.paths.clone();
    std::fs::create_dir_all(paths.soloist_state()).unwrap();
    std::fs::create_dir_all(&paths.etc).unwrap();
    std::fs::write(paths.soloist_key(), "k").unwrap();
    let now = cassetto_library::unix_now() as u64;
    let st = cassetto_common::status::SoloistStatus {
        time: now,
        result: cassetto_common::status::SoloistResult::Ok,
        message: "Soloist aktuell (Build 10 Tage alt)".into(),
        version: Some("soloist 1.4.0.5 build 1 (x)".into()),
        build_time: Some(now - 10 * 86_400 - 5),
        renewed: now - 3600,
        last_ok: now,
        retry_at: None,
    };
    cassetto_common::status::write_json(&paths.soloist_status(), &st).unwrap();
    t.shared.set_spotify(Arc::new(|| crate::SpotifyLink {
        connected: true,
        logged_in: false,
        active: false,
    }));
    let r = t.call("GET", "/api/spotify", None, Some(&token)).await;
    let so = &r.json["soloist"];
    assert_eq!(so["key"], true);
    assert_eq!(so["connected"], true);
    assert_eq!(so["logged_in"], false);
    assert_eq!(so["age_days"], 10);
    assert_eq!(so["expires_in_days"], 80);
    assert_eq!(so["status"]["result"], "ok");
    assert_eq!(so["status"]["renewed"], now - 3600);
    // nie den Schlüssel
    assert!(!r.json.to_string().contains("\"k\""));
    let _ = std::fs::remove_dir_all(&t.root);
}

#[test]
fn rate_limit_error_carries_retry_time() {
    use axum::response::IntoResponse;
    let e = crate::api::ApiError::from(cassetto_catalog::CatalogError::RateLimited(
        Duration::from_secs(3600),
    ));
    let at = crate::api::retry_at(&cassetto_catalog::CatalogError::RateLimited(
        Duration::from_secs(3600),
    ))
    .unwrap();
    let now = cassetto_library::unix_now() as u64;
    assert!((now + 3599..=now + 3601).contains(&at));
    let resp = e.into_response();
    assert_eq!(resp.status(), StatusCode::SERVICE_UNAVAILABLE);
    let body = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(axum::body::to_bytes(resp.into_body(), 4096))
        .unwrap();
    let j: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(j["code"], "rate_limited");
    assert!(j["retry_at"].as_u64().unwrap() >= now + 3599);
    assert!(crate::api::retry_at(&cassetto_catalog::CatalogError::Offline("x".into())).is_none());
}

// ---------------------------------------------------------------- Warten an der Spotify-Grenze

/// Beispielkatalog, dessen Albenliste für einzelne Figuren erst die
/// angegebenen Fehler meldet (der Reihe nach), danach die Liste.
struct Limited {
    inner: SampleCatalog,
    errors: Mutex<std::collections::HashMap<String, std::collections::VecDeque<CatalogError>>>,
}

impl Limited {
    /// je Figur `n`-mal `RateLimited(wait)`
    fn new(artists: &[(&str, u32)], wait: Duration) -> Arc<Self> {
        Self::errors(
            artists
                .iter()
                .map(|(a, n)| (*a, vec![CatalogError::RateLimited(wait); *n as usize]))
                .collect(),
        )
    }

    fn errors(list: Vec<(&str, Vec<CatalogError>)>) -> Arc<Self> {
        Arc::new(Self {
            inner: SampleCatalog::with_extra(0),
            errors: Mutex::new(
                list.into_iter()
                    .map(|(a, e)| (a.to_owned(), e.into()))
                    .collect(),
            ),
        })
    }
}

impl CatalogProvider for Limited {
    fn source_kind(&self) -> &'static str {
        self.inner.source_kind()
    }
    fn label(&self) -> &'static str {
        self.inner.label()
    }
    fn artist_ref(&self, artist_id: &str) -> String {
        self.inner.artist_ref(artist_id)
    }
    fn artist_id_from_ref<'a>(&self, source_ref: &'a str) -> Option<&'a str> {
        self.inner.artist_id_from_ref(source_ref)
    }
    fn search_artists(&self, query: &str) -> Result<Vec<Artist>, CatalogError> {
        self.inner.search_artists(query)
    }
    fn artist_albums(&self, artist_id: &str) -> Result<Vec<Album>, CatalogError> {
        if let Some(e) = self
            .errors
            .lock()
            .unwrap()
            .get_mut(artist_id)
            .and_then(|q| q.pop_front())
        {
            return Err(e);
        }
        self.inner.artist_albums(artist_id)
    }
    /// Einschlafhörbücher: Fehler je Album-ID wie bei den Figuren
    fn album(&self, album_id: &str) -> Result<cassetto_catalog::FoundAlbum, CatalogError> {
        if let Some(e) = self
            .errors
            .lock()
            .unwrap()
            .get_mut(album_id)
            .and_then(|q| q.pop_front())
        {
            return Err(e);
        }
        self.inner.album(album_id)
    }
    fn album_tracks(&self, album: &Album) -> Result<Vec<AlbumTrack>, CatalogError> {
        self.inner.album_tracks(album)
    }
    fn cover(&self, album: &Album) -> Result<Option<Vec<u8>>, CatalogError> {
        self.inner.cover(album)
    }
    fn cover_key(&self, artist_id: &str, album: &Album, number: Option<i64>) -> String {
        self.inner.cover_key(artist_id, album, number)
    }
}

const T0: u64 = 1_800_000_000;

/// Uhr der wartenden Importe: steht, bis `open`; danach springt sie bei
/// jedem Schlafen um die ganze Dauer weiter.
#[derive(Clone)]
struct FakeTime {
    now: Arc<std::sync::atomic::AtomicU64>,
    open: Arc<std::sync::atomic::AtomicBool>,
    slept: Arc<Mutex<Vec<Duration>>>,
}

impl FakeTime {
    fn install(t: &T) -> Self {
        let f = Self {
            now: Arc::new(T0.into()),
            open: Arc::new(false.into()),
            slept: Arc::default(),
        };
        let (a, b) = (f.clone(), f.clone());
        t.shared.set_clock(
            Arc::new(move || a.now.load(Ordering::SeqCst)),
            Arc::new(move |d| {
                b.slept.lock().unwrap().push(d);
                if b.open.load(Ordering::SeqCst) {
                    b.now.fetch_add(d.as_secs(), Ordering::SeqCst);
                } else {
                    std::thread::sleep(Duration::from_millis(2));
                }
            }),
        );
        f
    }

    fn release(&self) {
        self.open.store(true, Ordering::SeqCst);
    }
}

async fn wait_state(t: &T, token: &str, job: i64, state: &str) -> Value {
    for _ in 0..300 {
        let j = t
            .call("GET", &format!("/api/jobs/{job}"), None, Some(token))
            .await
            .json;
        if j["state"] == state {
            return j;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("Auftrag {job} erreicht „{state}“ nicht");
}

async fn import(t: &T, token: &str, artist: &str, name: &str) -> Resp {
    t.call(
        "POST",
        "/api/import",
        Some(json!({ "artist_id": artist, "name": name })),
        Some(token),
    )
    .await
}

fn pending(t: &T) -> Vec<Value> {
    serde_json::from_slice(&std::fs::read(t.root.join("pending-imports.json")).unwrap()).unwrap()
}

fn on_device(t: &T, artist: &str) -> bool {
    t.shared
        .db()
        .character_by_source(&format!("sample:{artist}"))
        .unwrap()
        .is_some()
}

#[tokio::test]
async fn rate_limited_import_waits_and_starts_again_by_itself() {
    let t = setup_with(
        Limited::new(&[("bobo", 1)], Duration::from_secs(600)),
        |_| {},
    );
    let time = FakeTime::install(&t);
    let token = t.pair().await;
    let r = import(&t, &token, "bobo", "Bobo Siebenschläfer").await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    let a = r.json["job"].as_i64().unwrap();
    // Auftragsnummern bleiben über Neustarts eindeutig (Unix-Zeit in ms)
    assert!(a > 1_700_000_000_000, "{a}");
    let j = wait_state(&t, &token, a, "waiting").await;
    // beim ersten Warten genau Spotifys Pause (+ 5 s Reserve)
    assert_eq!(j["retry_at"], T0 + 605);
    assert_eq!(j["artist_id"], "bobo");
    // gespeichert für einen Neustart, samt Versuchen und Wartebeginn
    let saved = &pending(&t)[0];
    assert_eq!(saved["artist_id"], "bobo");
    assert_eq!(saved["attempts"], 1);
    assert_eq!(saved["waiting_since"], T0);
    // in der Liste der Aufträge
    let r = t.call("GET", "/api/jobs", None, Some(&token)).await;
    let list = r.json["jobs"].as_array().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["state"], "waiting");
    assert_eq!(list[0]["name"], "Bobo Siebenschläfer");

    // Warten hält catalog_lock nicht: Abgleich und andere Importe laufen
    assert!(t.shared.catalog_lock.try_lock().is_ok());
    let r = import(&t, &token, "ko", "Kokosnuss").await;
    let b = r.json["job"].as_i64().unwrap();
    assert_eq!(wait_state(&t, &token, b, "done").await["done"], 32);
    let s = t.shared.clone();
    tokio::task::spawn_blocking(move || s.run_sync())
        .await
        .unwrap();
    assert_eq!(
        t.call("GET", &format!("/api/jobs/{a}"), None, Some(&token))
            .await
            .json["state"],
        "waiting"
    );
    // dieselbe Figur noch einmal: abgelehnt
    let r = import(&t, &token, "bobo", "Bobo").await;
    assert_eq!(r.status, StatusCode::CONFLICT);
    assert_eq!(r.json["code"], "queued");
    assert_eq!(r.json["error"], "Wird schon übertragen");

    // Zeit vergeht (in Schritten von höchstens 30 s): neuer Versuch klappt
    time.release();
    let j = wait_state(&t, &token, a, "done").await;
    assert!(j["character_id"].is_i64());
    assert!(on_device(&t, "bobo"));
    assert!(time.now.load(Ordering::SeqCst) >= T0 + 605);
    assert!(
        time.slept
            .lock()
            .unwrap()
            .iter()
            .all(|d| *d <= crate::WAIT_STEP)
    );
    assert!(pending(&t).is_empty());
    let r = t.call("GET", "/api/jobs", None, Some(&token)).await;
    assert!(r.json["jobs"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn waiting_imports_count_and_can_be_cancelled() {
    let t = setup_with(
        Limited::new(
            &[("bobo", 1), ("ko", 1), ("leo", 1)],
            Duration::from_secs(3600),
        ),
        |_| {},
    );
    FakeTime::install(&t);
    let token = t.pair().await;
    let mut ids = Vec::new();
    for a in ["bobo", "ko", "leo"] {
        let r = import(&t, &token, a, a).await;
        let id = r.json["job"].as_i64().unwrap();
        wait_state(&t, &token, id, "waiting").await;
        ids.push(id);
    }
    // wartende zählen mit
    let r = import(&t, &token, "paw", "Paw Patrol").await;
    assert_eq!(r.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(pending(&t).len(), 3);

    // abbrechen: sofort beendet, nichts übrig
    let r = t
        .call(
            "DELETE",
            &format!("/api/jobs/{}", ids[0]),
            None,
            Some(&token),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    let j = t
        .call("GET", &format!("/api/jobs/{}", ids[0]), None, Some(&token))
        .await
        .json;
    assert_eq!(j["state"], "failed");
    assert_eq!(j["message"], "Abgebrochen");
    assert_eq!(pending(&t).len(), 2);
    assert!(!on_device(&t, "bobo"));
    // zweimal, unbekannt, ohne Kopplung
    let r = t
        .call(
            "DELETE",
            &format!("/api/jobs/{}", ids[0]),
            None,
            Some(&token),
        )
        .await;
    assert_eq!(r.json["code"], "finished");
    let r = t.call("DELETE", "/api/jobs/999", None, Some(&token)).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let r = t
        .call("DELETE", &format!("/api/jobs/{}", ids[1]), None, None)
        .await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    // jetzt ist Platz; dieselbe Figur geht wieder (Spotify gibt sie frei)
    let r = import(&t, &token, "bobo", "Bobo").await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    let j = wait_state(&t, &token, r.json["job"].as_i64().unwrap(), "done").await;
    assert_eq!(j["done"], 18, "{j:?}");
    for id in &ids[1..] {
        t.call("DELETE", &format!("/api/jobs/{id}"), None, Some(&token))
            .await;
    }
    assert!(pending(&t).is_empty());
}

#[tokio::test]
async fn waiting_gives_up_after_48_hours() {
    let t = setup_with(
        Limited::new(&[("bobo", 99)], Duration::from_secs(20 * 3600)),
        |_| {},
    );
    let time = FakeTime::install(&t);
    time.release();
    let token = t.pair().await;
    let r = import(&t, &token, "bobo", "Bobo").await;
    let j = wait_state(&t, &token, r.json["job"].as_i64().unwrap(), "failed").await;
    assert!(j["message"].as_str().unwrap().contains("Pause"), "{j:?}");
    assert!(j["retry_at"].as_u64().unwrap() > T0 + 48 * 3600);
    // zweimal 20 h gewartet, das dritte Mal wäre über 48 h
    let now = time.now.load(Ordering::SeqCst);
    assert_eq!(now, T0 + 2 * (20 * 3600 + 5));
    assert!(pending(&t).is_empty());
}

#[tokio::test]
async fn saved_imports_are_queued_again_after_a_restart() {
    let t = setup_with(
        Limited::new(&[("leo", 1)], Duration::from_secs(60)),
        |cfg| {
            let f = cfg.pending_file.clone().unwrap();
            std::fs::write(
            &f,
            serde_json::to_vec(&json!([
                { "artist_id": "bobo", "name": "Bobo", "auto_follow": true, "skip_music": true, "selected": ["bobo-1"] },
                { "artist_id": "leo", "name": "Leo" },
                { "artist_id": "../x", "name": "kaputt" },
                // stürzt jedes Mal ab: nach 10 Versuchen nicht mehr
                { "artist_id": "paw", "name": "Paw", "attempts": 10 },
            ]))
            .unwrap(),
        )
        .unwrap();
        },
    );
    let time = FakeTime::install(&t);
    let token = t.pair().await;
    t.shared.resume_pending();
    // nicht über GET /api/jobs: dort fehlt Bobo, sobald der kurze Import
    // (ein Album) fertig ist; die Aufträge liegen mit resume_pending schon vor
    let list: Vec<(String, i64)> = t
        .shared
        .jobs
        .lock()
        .unwrap()
        .values()
        .map(|j| (j.artist_id.clone(), j.id as i64))
        .collect();
    assert_eq!(list.len(), 2, "{list:?}");
    assert!(!list.iter().any(|(a, _)| a == "paw"));
    let id_of = |artist: &str| list.iter().find(|(a, _)| a == artist).unwrap().1;
    let (leo, bobo) = (id_of("leo"), id_of("bobo"));
    let j = wait_state(&t, &token, bobo, "done").await;
    assert_eq!(j["done"], 1, "nur die gespeicherte Auswahl");
    let ch = t
        .shared
        .db()
        .character(j["character_id"].as_i64().unwrap())
        .unwrap();
    assert!(ch.auto_follow);
    // Leo wartet erst, dann geht es weiter
    wait_state(&t, &token, leo, "waiting").await;
    assert_eq!(pending(&t).len(), 1);
    time.release();
    wait_state(&t, &token, leo, "done").await;
    assert!(on_device(&t, "leo"));
    assert!(pending(&t).is_empty());
}

#[tokio::test]
async fn shutdown_keeps_waiting_imports_saved() {
    let t = setup_with(
        Limited::new(&[("bobo", 1)], Duration::from_secs(600)),
        |_| {},
    );
    FakeTime::install(&t);
    let token = t.pair().await;
    let r = import(&t, &token, "bobo", "Bobo").await;
    let id = r.json["job"].as_i64().unwrap();
    wait_state(&t, &token, id, "waiting").await;
    t.shared.shutdown();
    tokio::time::sleep(Duration::from_millis(50)).await;
    // Thread ist beendet, der Auftrag bleibt für den nächsten Start
    assert_eq!(pending(&t)[0]["artist_id"], "bobo");
}

#[tokio::test]
async fn short_rate_limits_back_off_and_attempts_are_capped() {
    // kurze 429 (z. B. Kapitel): erst genau die Pause, dann 15 min, 30 min, 1 h
    let t = setup_with(
        Limited::new(&[("bobo", 4), ("ko", 99)], Duration::from_secs(10)),
        |_| {},
    );
    let time = FakeTime::install(&t);
    time.release();
    let token = t.pair().await;
    let r = import(&t, &token, "bobo", "Bobo").await;
    wait_state(&t, &token, r.json["job"].as_i64().unwrap(), "done").await;
    assert_eq!(time.now.load(Ordering::SeqCst), T0 + 15 + 900 + 1800 + 3600);
    assert_eq!(api::retry_wait(1, 10), 15);
    assert_eq!(api::retry_wait(2, 10), 900);
    assert_eq!(api::retry_wait(2, 3600), 3605, "längere Pause gewinnt");
    assert_eq!(api::retry_wait(9, 10), 6 * 3600, "höchstens 6 h");
    assert_eq!(api::retry_wait(30, 10), 6 * 3600);

    // immer wieder: nach 10 Versuchen Schluss (unter 48 h)
    let start = time.now.load(Ordering::SeqCst);
    let r = import(&t, &token, "ko", "Kokosnuss").await;
    let j = wait_state(&t, &token, r.json["job"].as_i64().unwrap(), "failed").await;
    assert!(j["message"].as_str().unwrap().contains("Pause"), "{j:?}");
    let waited = time.now.load(Ordering::SeqCst) - start;
    assert_eq!(waited, 15 + 900 + 1800 + 3600 + 7200 + 14_400 + 3 * 21_600);
    assert!(pending(&t).is_empty());
}

#[tokio::test]
async fn offline_after_a_wait_or_restart_waits_but_a_first_try_fails() {
    let offline = || CatalogError::Offline("dns error".into());
    let t = setup_with(
        Limited::errors(vec![
            ("leo", vec![offline()]),
            (
                "bobo",
                vec![
                    CatalogError::RateLimited(Duration::from_secs(600)),
                    offline(),
                ],
            ),
            ("tina", vec![offline(), offline()]),
        ]),
        |cfg| {
            let f = cfg.pending_file.clone().unwrap();
            std::fs::write(&f, br#"[{ "artist_id": "tina", "name": "Bibi & Tina" }]"#).unwrap();
        },
    );
    let time = FakeTime::install(&t);
    time.release();
    let token = t.pair().await;
    // nach einem Neustart (Netz noch nicht da): warten statt aufgeben
    t.shared.resume_pending();
    // erster Versuch aus der Eltern-App ohne Netz: sofort Fehler
    let r = import(&t, &token, "leo", "Leo").await;
    let j = wait_state(&t, &token, r.json["job"].as_i64().unwrap(), "failed").await;
    assert!(
        j["message"].as_str().unwrap().contains("Verbindung"),
        "{j:?}"
    );
    // nach dem Warten kein Netz: noch einmal warten, dann klappt es
    let r = import(&t, &token, "bobo", "Bobo").await;
    wait_state(&t, &token, r.json["job"].as_i64().unwrap(), "done").await;
    assert!(on_device(&t, "bobo"));
    for _ in 0..300 {
        if on_device(&t, "tina") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(on_device(&t, "tina"), "zweimal kein Netz, dann übertragen");
    assert!(pending(&t).is_empty());
}

#[tokio::test]
async fn too_many_albums_fails_at_once_without_retry_time() {
    let too_many = || CatalogError::TooManyAlbums {
        total: 520,
        max: 400,
    };
    let t = setup_with(
        Limited::errors(vec![("bobo", vec![too_many(), too_many()])]),
        |_| {},
    );
    let time = FakeTime::install(&t);
    let token = t.pair().await;
    // „Auswählen“: Fehler ohne retry_at (die Eltern-App plant kein Nachladen)
    let r = t
        .call(
            "GET",
            "/api/catalog/bobo/albums?full=true",
            None,
            Some(&token),
        )
        .await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(r.json["code"], "too_many_albums");
    assert!(r.json.get("retry_at").is_none(), "{:?}", r.json);
    assert!(r.json["error"].as_str().unwrap().contains("Zu viele Alben"));
    // Import: sofort gescheitert, nie wartend
    let r = import(&t, &token, "bobo", "Bobo").await;
    let j = wait_state(&t, &token, r.json["job"].as_i64().unwrap(), "failed").await;
    assert!(j["message"].as_str().unwrap().contains("Zu viele Alben"));
    assert!(j.get("retry_at").is_none());
    assert!(time.slept.lock().unwrap().is_empty());
    assert!(pending(&t).is_empty());
}

#[tokio::test]
async fn only_explicitly_deselected_albums_are_marked_skipped() {
    let t = setup();
    let token = t.pair().await;
    let r = t
        .call(
            "POST",
            "/api/import",
            Some(json!({ "artist_id": "bobo", "name": "Bobo", "selected": ["bobo-1"], "deselected": ["bobo-2"], "attempts": 99 })),
            Some(&token),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    let j = wait_state(&t, &token, r.json["job"].as_i64().unwrap(), "done").await;
    let id = j["character_id"].as_i64().unwrap();
    assert_eq!(j["done"], 1);
    assert_eq!(
        t.shared.db().skipped_albums(id).unwrap(),
        ["sample:bobo:2".to_owned()].into()
    );
}

#[tokio::test]
async fn the_48_hour_limit_counts_from_before_a_restart() {
    let t = setup_with(
        Limited::new(&[("bobo", 1)], Duration::from_secs(2 * 3600)),
        |cfg| {
            let f = cfg.pending_file.clone().unwrap();
            let since = T0 - 47 * 3600;
            std::fs::write(
                &f,
                format!(
                    r#"[{{ "artist_id": "bobo", "name": "Bobo", "attempts": 3, "waiting_since": {since} }}]"#
                ),
            )
            .unwrap();
        },
    );
    FakeTime::install(&t);
    let token = t.pair().await;
    t.shared.resume_pending();
    // nicht über GET /api/jobs: dort fehlt der Auftrag, sobald er (schnell)
    // gescheitert ist; der Auftrag liegt mit resume_pending schon vor
    let id = *t.shared.jobs.lock().unwrap().keys().next().unwrap() as i64;
    // 47 h gewartet + 2 h Pause > 48 h: aufgeben statt noch einmal warten
    let j = wait_state(&t, &token, id, "failed").await;
    assert!(j["message"].as_str().unwrap().contains("Pause"), "{j:?}");
    assert!(pending(&t).is_empty());
}

// ---------------------------------------------------------------- Einschlafhörbücher

fn sleep_items(t: &T) -> Vec<i64> {
    t.shared
        .db()
        .sleep_items()
        .unwrap()
        .iter()
        .map(|i| i.episode.id)
        .collect()
}

#[tokio::test]
async fn sleep_list_import_order_and_removal() {
    let t = setup();
    let token = t.pair().await;
    let figures = t.shared.db().characters(true).unwrap().len();
    let r = t.call("GET", "/api/library", None, Some(&token)).await;
    assert_eq!(r.json["sleep"]["count"], 0);
    let r = t.call("GET", "/api/sleep", None, Some(&token)).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json["items"], json!([]));
    assert_eq!(r.json["last"], Value::Null);

    // Albensuche (Beispielkatalog)
    let r = t
        .call("GET", "/api/sleep/search?q=einschlafen", None, Some(&token))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json["source"]["kind"], "sample");
    let res = r.json["results"].as_array().unwrap();
    assert!(res.len() >= 4);
    assert!(res.iter().all(|a| a["in_list"] == false));

    // holen: Auftrag wie ein Figuren-Import, kein Ereignis ans Gerät
    let r = t
        .call(
            "POST",
            "/api/sleep/import",
            Some(json!({ "album_id": "mondbaer", "name": "Mondbär" })),
            Some(&token),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    let j = wait_job(&t, &token, r.json["job"].as_i64().unwrap()).await;
    assert_eq!(j["state"], "done", "{j:?}");
    assert_eq!(j["sleep"], true);
    assert_eq!(j["message"], "In der Liste");
    assert_eq!(j["added"], true);
    assert_eq!(j["name"], "Mondbär – Gute-Nacht-Geschichten");
    let own = j["episode_id"].as_i64().unwrap();
    let r = t.call("GET", "/api/sleep", None, Some(&token)).await;
    let it = &r.json["items"][0];
    assert_eq!(it["id"], own);
    assert_eq!(it["title"], "Mondbär – Gute-Nacht-Geschichten");
    assert_eq!(
        (it["tracks"].as_i64(), it["duration_ms"].as_i64()),
        (Some(8), Some(52 * 60_000))
    );
    assert_eq!(it["figure"], Value::Null);
    assert_eq!(it["origin"], "Beispielkatalog");
    assert_eq!(
        (it["progress"].as_f64(), it["heard"].as_bool()),
        (Some(0.0), Some(false))
    );
    let cover = it["cover"].as_str().unwrap().to_owned();
    assert_eq!(
        cover,
        format!("/api/episodes/{own}/cover?k=sample-sleep-mondbaer")
    );
    let r = t.call("GET", &cover, None, Some(&token)).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.headers[header::CONTENT_TYPE], "image/png");
    assert!(r.body.starts_with(b"\x89PNG"));
    let r = t.call("GET", &cover, None, None).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    // nie bei den Figuren
    assert_eq!(t.shared.db().characters(true).unwrap().len(), figures);
    let sleep = t.shared.db().sleep_character().unwrap().unwrap();
    let r = t
        .call(
            "GET",
            &format!("/api/characters/{sleep}"),
            None,
            Some(&token),
        )
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let r = t
        .call(
            "PATCH",
            &format!("/api/characters/{sleep}"),
            Some(json!({ "hidden": false, "auto_follow": true })),
            Some(&token),
        )
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let r = t
        .call(
            "DELETE",
            &format!("/api/characters/{sleep}"),
            None,
            Some(&token),
        )
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);

    // noch einmal: nicht doppelt
    let r = t
        .call(
            "POST",
            "/api/sleep/import",
            Some(json!({ "album_id": "mondbaer" })),
            Some(&token),
        )
        .await;
    let j = wait_job(&t, &token, r.json["job"].as_i64().unwrap()).await;
    assert_eq!(
        (j["state"].as_str(), j["episode_id"].as_i64()),
        (Some("done"), Some(own))
    );
    assert_eq!(j["message"], "Stand schon in der Liste");
    assert_eq!(j["added"], false);
    assert_eq!(sleep_items(&t), vec![own]);
    let r = t
        .call("GET", "/api/sleep/search?q=Mondbär", None, Some(&token))
        .await;
    assert_eq!(r.json["results"][0]["in_list"], true);
    assert_eq!(r.json["results"][0]["episode_id"], own);

    // unbekanntes Album: Auftrag scheitert; Unsinn in der ID: 400
    let r = t
        .call(
            "POST",
            "/api/sleep/import",
            Some(json!({ "album_id": "gibtsnicht" })),
            Some(&token),
        )
        .await;
    let j = wait_job(&t, &token, r.json["job"].as_i64().unwrap()).await;
    assert_eq!(
        (j["state"].as_str(), j["message"].as_str()),
        (Some("failed"), Some("Nicht gefunden"))
    );
    for bad in ["../x", "", "a b"] {
        let r = t
            .call(
                "POST",
                "/api/sleep/import",
                Some(json!({ "album_id": bad })),
                Some(&token),
            )
            .await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{bad}");
    }

    // Folge einer Figur aufnehmen
    let conni = t.shared.db().characters(true).unwrap()[3].id;
    let ep = t.shared.db().episodes(conni, false).unwrap()[1].id;
    let r = t
        .call(
            "POST",
            "/api/sleep",
            Some(json!({ "episode_id": ep })),
            Some(&token),
        )
        .await;
    assert_eq!(
        (r.status, r.json["added"].as_bool()),
        (StatusCode::OK, Some(true))
    );
    let r = t
        .call(
            "POST",
            "/api/sleep",
            Some(json!({ "episode_id": ep })),
            Some(&token),
        )
        .await;
    assert_eq!(r.json["added"], false);
    let r = t
        .call(
            "POST",
            "/api/sleep",
            Some(json!({ "episode_id": 999_999 })),
            Some(&token),
        )
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let r = t.call("GET", "/api/sleep", None, Some(&token)).await;
    assert_eq!(r.json["items"][1]["figure"], "Conni");
    assert_eq!(r.json["items"][1]["origin"], Value::Null);
    let r = t.call("GET", "/api/library", None, Some(&token)).await;
    assert_eq!(r.json["sleep"]["count"], 2);
    assert_eq!(r.json["characters"].as_array().unwrap().len(), figures);

    // sortieren
    let r = t
        .call(
            "PUT",
            "/api/sleep/order",
            Some(json!({ "ids": [ep, own] })),
            Some(&token),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(sleep_items(&t), vec![ep, own]);

    // zuletzt gewählt
    let r = t
        .call(
            "PUT",
            "/api/settings",
            Some(json!({ "sleep_episode": own })),
            Some(&token),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    let r = t.call("GET", "/api/sleep", None, Some(&token)).await;
    assert_eq!(r.json["last"], own);
    assert_eq!(r.json["items"][1]["last"], true);
    assert_eq!(r.json["items"][0]["last"], false);

    // bis hierher ändert sich am Gerät nichts: kein „Bibliothek neu laden“
    assert_eq!(t.library_changes(), 0);
    // entfernen: eigene Folge samt Cover weg, Wahl geleert und gemeldet; das
    // Gerät lädt neu (stoppt ein gerade laufendes, gelöschtes Hörbuch)
    let before = t.library_changes();
    let r = t
        .call("DELETE", &format!("/api/sleep/{own}"), None, Some(&token))
        .await;
    assert_eq!(
        (r.status, r.json["deleted"].as_bool()),
        (StatusCode::OK, Some(true))
    );
    assert!(t.shared.db().episode(own).is_err());
    for px in [236, 262, 480] {
        assert!(
            !t.root
                .join(format!("covers/sample-sleep-mondbaer_{px}.png"))
                .exists()
        );
    }
    assert_eq!(t.shared.db().settings().unwrap().sleep_episode, None);
    {
        let ev = t.events.lock().unwrap();
        let n = ev.len();
        assert!(matches!(
            &ev[n - 2],
            WebEvent::SettingsChanged(s) if s.sleep_episode.is_none()
        ));
        assert_eq!(ev[n - 1], WebEvent::LibraryChanged { toast: None });
    }
    assert_eq!(t.library_changes(), before + 1);
    // Folge einer Figur: bleibt bei ihr
    let r = t
        .call("DELETE", &format!("/api/sleep/{ep}"), None, Some(&token))
        .await;
    assert_eq!(r.json["deleted"], false);
    assert!(t.shared.db().episode(ep).is_ok());
    let r = t
        .call("DELETE", &format!("/api/sleep/{ep}"), None, Some(&token))
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    assert!(sleep_items(&t).is_empty());
    // Folge einer Figur aus der Liste: am Gerät ändert sich nichts
    assert_eq!(t.library_changes(), before + 1);
}

#[tokio::test]
async fn sleep_settings_are_validated() {
    let t = setup();
    let token = t.pair().await;
    let r = t.call("GET", "/api/settings", None, Some(&token)).await;
    assert_eq!(r.json["sleep_stop"], 30);
    assert_eq!(r.json["sleep_episode"], Value::Null);
    assert_eq!(r.json["options"]["sleep_stop"], json!([15, 30, 45, 60, 0]));
    let conni = t.shared.db().characters(true).unwrap()[3].id;
    let ep = t.shared.db().episodes(conni, false).unwrap()[0].id;
    let other = t.shared.db().episodes(conni, false).unwrap()[1].id;
    t.shared.db().add_sleep_item(ep, 1).unwrap();
    for (body, want) in [
        (json!({ "sleep_stop": 45 }), (45, Value::Null)),
        (
            json!({ "sleep_stop": 0, "sleep_episode": ep }),
            (0, json!(ep)),
        ),
        (json!({ "sleep_episode": null }), (0, Value::Null)),
        (json!({ "sleep_episode": ep }), (0, json!(ep))),
        (json!({ "sleep_episode": "" }), (0, Value::Null)),
    ] {
        let r = t
            .call("PUT", "/api/settings", Some(body.clone()), Some(&token))
            .await;
        assert_eq!(r.status, StatusCode::OK, "{body}: {:?}", r.json);
        assert_eq!(
            (r.json["sleep_stop"].as_u64(), &r.json["sleep_episode"]),
            (Some(want.0), &want.1),
            "{body}"
        );
    }
    for bad in [
        json!({ "sleep_stop": 20 }),
        json!({ "sleep_stop": 90 }),
        json!({ "sleep_episode": "abc" }),
        json!({ "sleep_episode": -1 }),
        json!({ "sleep_episode": true }),
    ] {
        let r = t
            .call("PUT", "/api/settings", Some(bad.clone()), Some(&token))
            .await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{bad}");
    }
    // nicht (mehr) in der Liste bzw. gelöscht (Seite veraltet): 409, eine Meldung
    for id in [other, 999_999] {
        let r = t
            .call(
                "PUT",
                "/api/settings",
                Some(json!({ "sleep_episode": id })),
                Some(&token),
            )
            .await;
        assert_eq!(r.status, StatusCode::CONFLICT, "{id}");
        assert_eq!(r.json["code"], "not_listed");
        assert!(
            r.json["error"]
                .as_str()
                .unwrap()
                .contains("Liste neu laden")
        );
    }
    let st = t.shared.db().settings().unwrap();
    assert_eq!((st.sleep_stop, st.sleep_episode), (0, None));
}

/// „Jetzt starten“ mit Hörbuch, „Hörbuch jetzt stoppen“ und `sleep_status`
/// in der Eltern-App: Ereignisse in der Reihenfolge, die das Gerät braucht.
#[tokio::test]
async fn sleep_start_and_stop_from_the_app() {
    use cassetto_library::settings::{KEY_SLEEP_SESSION, SleepSession, WakePatch};
    use cassetto_library::wake::{Date, LocalTime};
    const NOW: u64 = 1_800_000_000;
    let t = setup();
    let wall: Arc<Mutex<Option<LocalTime>>> =
        Arc::new(Mutex::new(LocalTime::parse("2026-12-07T20:00")));
    let w = wall.clone();
    t.shared
        .set_wake_clock(Arc::new(move || *w.lock().unwrap()));
    t.shared
        .set_clock(Arc::new(|| NOW), Arc::new(|_: Duration| {}));
    let token = t.pair().await;
    let conni = t.shared.db().characters(true).unwrap()[3].id;
    let eps = t.shared.db().episodes(conni, false).unwrap();
    let (ep, other) = (eps[0].id, eps[1].id);
    t.shared.db().add_sleep_item(ep, 1).unwrap();
    let put = |body: Value| {
        let t = &t;
        let token = token.clone();
        async move {
            t.call("PUT", "/api/settings", Some(body), Some(&token))
                .await
        }
    };
    let since = |n: usize| t.events.lock().unwrap()[n..].to_vec();
    let starts = |ev: &[WebEvent]| {
        ev.iter()
            .filter(|e| matches!(e, WebEvent::SleepStart { .. }))
            .count()
    };
    let session = |s: SleepSession| {
        t.shared
            .db()
            .set_setting(KEY_SLEEP_SESSION, &s.to_json())
            .unwrap()
    };
    let tue = Date::parse("2026-12-08").unwrap();

    // ohne Nacht: kein Zustand, Stopp 409
    let r = t.call("GET", "/api/settings", None, Some(&token)).await;
    assert_eq!(r.json["sleep_status"], Value::Null);
    let r = t.call("POST", "/api/sleep/stop", None, Some(&token)).await;
    assert_eq!(r.status, StatusCode::CONFLICT);
    assert_eq!(r.json["code"], "not_running");

    // ungültige Folge beim Start: nichts gespeichert, nichts gestartet
    let n = t.events.lock().unwrap().len();
    for (body, status) in [
        (
            json!({ "wake_start_current": true, "sleep_episode": other }),
            StatusCode::CONFLICT,
        ),
        (
            json!({ "wake_start_current": true, "sleep_episode": 999_999 }),
            StatusCode::CONFLICT,
        ),
        (
            json!({ "wake_start_current": true, "sleep_episode": "x" }),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({ "wake_start_current": true, "sleep_episode": ep, "sleep_stop": 20 }),
            StatusCode::BAD_REQUEST,
        ),
    ] {
        let r = put(body.clone()).await;
        assert_eq!(r.status, status, "{body}: {}", r.json);
        let msg = r.json["error"].as_str().unwrap_or("");
        assert!(!msg.is_empty(), "{body}");
        // nicht (mehr) gelistet: sagt, dass auch das Rot nicht gestartet ist
        if status == StatusCode::CONFLICT {
            assert_eq!(r.json["code"], "not_listed");
            assert!(
                msg.contains("auch kein Rot") && msg.contains("Liste neu laden"),
                "{msg}"
            );
        }
    }
    assert!(since(n).is_empty(), "nichts ans Gerät");
    let st = t.shared.db().settings().unwrap();
    assert_eq!((st.wake.start, st.sleep_episode), (None, None));

    // zu früh (Mo 16:00): 409, kein Hörbuch
    *wall.lock().unwrap() = LocalTime::parse("2026-12-07T16:00");
    let r = put(json!({ "wake_start_current": true, "sleep_episode": ep })).await;
    assert_eq!(r.json["code"], "too_early");
    assert_eq!(starts(&since(n)), 0);
    *wall.lock().unwrap() = LocalTime::parse("2026-12-07T20:00");

    // Start mit Hörbuch: Wahl gespeichert, erst Start, dann Hörbuch
    let n = t.events.lock().unwrap().len();
    let r = put(json!({ "wake_start_current": true, "sleep_episode": ep, "sleep_stop": 15 })).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.json);
    assert_eq!(r.json["wake_started"], true);
    assert_eq!(
        (
            r.json["sleep_episode"].as_i64(),
            r.json["sleep_stop"].as_u64()
        ),
        (Some(ep), Some(15))
    );
    // die Nacht schreibt erst das Gerät
    assert_eq!(r.json["sleep_status"], Value::Null);
    let ev = since(n);
    assert_eq!(ev.len(), 3, "{ev:?}");
    assert!(
        matches!(&ev[0], WebEvent::SettingsChanged(s) if s.sleep_episode == Some(ep) && s.sleep_stop == 15)
    );
    assert!(
        matches!(&ev[1], WebEvent::WakeChanged(p) if p.start == Some(Some(tue)) && p.enabled == Some(true))
    );
    assert_eq!(
        ev[2],
        WebEvent::SleepStart {
            episode: ep,
            stop: 15
        }
    );

    // das Gerät hat die Nacht gespeichert: Zustand mit Uhrzeit und Rest
    let night = SleepSession {
        morning: tue,
        episode: ep,
        stop_at: NOW as i64 + 23 * 60,
        book_end: false,
        ended: false,
    };
    session(night);
    let r = t.call("GET", "/api/settings", None, Some(&token)).await;
    let z = &r.json["sleep_status"];
    assert_eq!(z["episode"].as_i64(), Some(ep));
    assert_eq!(z["title"], eps[0].title.as_str());
    assert_eq!(z["stop_time"], "20:23");
    assert_eq!(z["minutes_left"], 23);
    assert_eq!(z["ended"], false);
    assert_eq!(z["fading"], false);
    assert_eq!(z["book_end"], false);
    assert_eq!(z["text"], "Stopp um 20:23 · noch 23 Min");
    assert_eq!((z["c1"].is_string(), z["c2"].is_string()), (true, true));
    // bis zum Hörbuchende: ohne Uhrzeit
    session(SleepSession {
        book_end: true,
        ..night
    });
    let r = t.call("GET", "/api/settings", None, Some(&token)).await;
    let z = &r.json["sleep_status"];
    assert_eq!(z["text"], "Bis zum Hörbuchende");
    assert_eq!(
        (&z["stop_time"], &z["minutes_left"]),
        (&Value::Null, &Value::Null)
    );
    // geschätztes Hörbuchende schon vorbei: läuft trotzdem (kein Ausblenden)
    session(SleepSession {
        book_end: true,
        stop_at: NOW as i64 - 30,
        ..night
    });
    let r = t.call("GET", "/api/settings", None, Some(&token)).await;
    assert_eq!(r.json["sleep_status"]["fading"], false);
    assert_eq!(r.json["sleep_status"]["text"], "Bis zum Hörbuchende");
    // ohne sichere Uhrzeit: läuft, aber keine Uhrzeit
    session(night);
    *wall.lock().unwrap() = None;
    let r = t.call("GET", "/api/settings", None, Some(&token)).await;
    let z = &r.json["sleep_status"];
    assert_eq!(z["text"], "Stopp-Zeit erst mit sicherer Uhrzeit");
    assert_eq!(
        (&z["stop_time"], &z["minutes_left"]),
        (&Value::Null, &Value::Null)
    );
    *wall.lock().unwrap() = LocalTime::parse("2026-12-07T20:00");

    // „Hörbuch jetzt stoppen“: Gerät blendet aus, Rot bleibt gestartet
    let n = t.events.lock().unwrap().len();
    let r = t.call("POST", "/api/sleep/stop", None, Some(&token)).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.json);
    assert_eq!(since(n), vec![WebEvent::SleepStop]);
    assert_eq!(t.shared.db().settings().unwrap().wake.start, Some(tue));
    // das Gerät speichert den Stopp sofort (`stop_at` = jetzt, nicht beendet):
    // „Wird ausgeblendet …“ auch nach Neuladen, auch ohne sichere Uhrzeit
    let fading = SleepSession {
        stop_at: NOW as i64,
        ..night
    };
    session(fading);
    let r = t.call("GET", "/api/settings", None, Some(&token)).await;
    let z = &r.json["sleep_status"];
    assert_eq!(
        (&z["fading"], &z["minutes_left"]),
        (&json!(true), &json!(0))
    );
    assert_eq!(z["text"], "Wird ausgeblendet …");
    assert_eq!(z["ended"], false);
    *wall.lock().unwrap() = None;
    let r = t.call("GET", "/api/settings", None, Some(&token)).await;
    assert_eq!(r.json["sleep_status"]["fading"], true);
    assert_eq!(r.json["sleep_status"]["text"], "Wird ausgeblendet …");
    *wall.lock().unwrap() = LocalTime::parse("2026-12-07T20:00");
    // ein zweiter Stopp während des Ausblendens schadet nicht
    let r = t.call("POST", "/api/sleep/stop", None, Some(&token)).await;
    assert_eq!(r.status, StatusCode::OK);
    // Gerät meldet den Stopp fertig: „für heute aus“, erneuter Stopp 409
    session(SleepSession {
        ended: true,
        ..night
    });
    let r = t.call("GET", "/api/settings", None, Some(&token)).await;
    let z = &r.json["sleep_status"];
    assert_eq!(z["ended"], true);
    assert_eq!(z["text"], "Hörbuch ist für heute aus");
    assert_eq!(z["stop_time"], Value::Null);
    let r = t.call("POST", "/api/sleep/stop", None, Some(&token)).await;
    assert_eq!(r.status, StatusCode::CONFLICT);
    // beendet ohne sichere Uhrzeit: keinem Abend zuzuordnen
    *wall.lock().unwrap() = None;
    let r = t.call("GET", "/api/settings", None, Some(&token)).await;
    assert_eq!(r.json["sleep_status"], Value::Null);
    // Nacht eines anderen Morgens: kein Zustand
    *wall.lock().unwrap() = LocalTime::parse("2026-12-08T20:00");
    let r = t.call("GET", "/api/settings", None, Some(&token)).await;
    assert_eq!(r.json["sleep_status"], Value::Null);
    *wall.lock().unwrap() = LocalTime::parse("2026-12-07T20:00");

    // Start zurücknehmen: das Gerät pausiert sofort (über `WakeChanged`)
    let n = t.events.lock().unwrap().len();
    put(json!({ "wake_start_current": false })).await;
    let ev = since(n);
    assert!(ev.iter().any(|e| matches!(
        e,
        WebEvent::WakeChanged(WakePatch {
            start: Some(None),
            ..
        })
    )));
    assert_eq!(starts(&ev), 0);
    // beendete Nacht, Morgen nicht mehr gestartet: kein „für heute aus“
    let r = t.call("GET", "/api/settings", None, Some(&token)).await;
    assert_eq!(r.json["sleep_status"], Value::Null);

    // Start ohne Hörbuch (ausdrücklich bzw. ohne Feld): kein Hörbuch
    for body in [
        json!({ "wake_start_current": true, "sleep_episode": null }),
        json!({ "wake_start_current": true }),
    ] {
        let n = t.events.lock().unwrap().len();
        let r = put(body.clone()).await;
        assert_eq!(r.status, StatusCode::OK, "{body}: {}", r.json);
        assert_eq!(r.json["wake_started"], true);
        assert_eq!(r.json["sleep_episode"], Value::Null, "{body}");
        let ev = since(n);
        assert_eq!(starts(&ev), 0, "{body}");
        assert!(ev.iter().any(|e| matches!(e, WebEvent::WakeChanged(_))));
        put(json!({ "wake_start_current": false })).await;
    }
    // Wahl ohne Start: gespeichert, nichts gestartet
    let n = t.events.lock().unwrap().len();
    let r = put(json!({ "sleep_episode": ep, "sleep_stop": 0 })).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(starts(&since(n)), 0);
    assert_eq!(t.shared.db().settings().unwrap().sleep_episode, Some(ep));
}

#[tokio::test]
async fn sleep_endpoints_need_the_token_and_the_same_origin() {
    let t = setup();
    let endpoints = [
        ("GET", "/api/sleep", None),
        ("GET", "/api/sleep/search?q=mond", None),
        ("POST", "/api/sleep", Some(json!({ "episode_id": 1 }))),
        (
            "POST",
            "/api/sleep/import",
            Some(json!({ "album_id": "meer" })),
        ),
        ("PUT", "/api/sleep/order", Some(json!({ "ids": [] }))),
        ("POST", "/api/sleep/stop", None),
        ("DELETE", "/api/sleep/1", None),
        ("GET", "/api/episodes/1/cover", None),
    ];
    for (m, p, body) in &endpoints {
        let r = t.call(m, p, body.clone(), None).await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{m} {p}");
        assert_eq!(r.json["code"], "unpaired");
        let r = t.call(m, p, body.clone(), Some(&"a".repeat(64))).await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{m} {p}");
    }
    let token = t.pair().await;
    for (m, p, body) in endpoints.iter().filter(|(m, _, _)| *m != "GET") {
        let r = t
            .call_with(
                m,
                p,
                body.clone(),
                Some(&token),
                Some("http://evil.com"),
                HOST,
            )
            .await;
        assert_eq!(
            (r.status, r.json["code"].as_str()),
            (StatusCode::FORBIDDEN, Some("origin")),
            "{m} {p}"
        );
        let r = t
            .call_with(m, p, body.clone(), Some(&token), None, HOST)
            .await;
        assert_eq!(r.status, StatusCode::FORBIDDEN, "{m} {p}");
    }
    assert!(sleep_items(&t).is_empty());
    assert!(
        !t.events
            .lock()
            .unwrap()
            .iter()
            .any(|e| matches!(e, WebEvent::SleepStop)),
        "fremde Herkunft stoppt nichts"
    );
    // Folge ohne Cover-Datei (Beispiel-Cover erzeugt erst das Gerät): 404
    let r = t
        .call("GET", "/api/episodes/1/cover", None, Some(&token))
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn saved_sleep_import_is_queued_again_after_a_restart() {
    let t = setup_with(Arc::new(SampleCatalog::with_extra(0)), |cfg| {
        let f = cfg.pending_file.clone().unwrap();
        std::fs::write(
            &f,
            serde_json::to_vec(&json!([
                { "artist_id": "meer", "name": "Traumreise ans Meer", "sleep": true },
            ]))
            .unwrap(),
        )
        .unwrap();
    });
    let token = t.pair().await;
    t.shared.resume_pending();
    let id = t.shared.jobs.lock().unwrap().values().next().unwrap().id as i64;
    let j = wait_job(&t, &token, id).await;
    assert_eq!(
        (j["state"].as_str(), j["sleep"].as_bool()),
        (Some("done"), Some(true))
    );
    assert_eq!(sleep_items(&t), vec![j["episode_id"].as_i64().unwrap()]);
    assert!(pending(&t).is_empty());
    // gespeicherte Form: `sleep` steht nur bei Einschlafhörbüchern
    let req = crate::ImportRequest {
        artist_id: "ko".into(),
        name: "Kokosnuss".into(),
        sleep: false,
        auto_follow: true,
        skip_music: true,
        selected: None,
        deselected: None,
        image_url: None,
        attempts: 0,
        waiting_since: None,
    };
    assert!(serde_json::to_value(&req).unwrap().get("sleep").is_none());
}

#[tokio::test]
async fn album_already_at_a_figure_is_taken_from_there() {
    let t = setup();
    let token = t.pair().await;
    // „Kokos“ hat das Album schon als Folge
    let conni = t.shared.db().characters(true).unwrap()[3].id;
    let at_figure = |uri: &str, title: &str| {
        t.shared
            .db()
            .add_episode(
                &cassetto_library::NewEpisode {
                    character_id: conni,
                    source_uri: uri.into(),
                    title: title.into(),
                    ..Default::default()
                },
                1,
            )
            .unwrap()
    };
    let wald = at_figure("sample:sleep:wald", "Leise Waldgeschichten");
    let meer = at_figure("sample:sleep:meer", "Traumreise ans Meer");
    let r = t
        .call("GET", "/api/sleep/search?q=", None, Some(&token))
        .await;
    let hit = |id: &str| {
        r.json["results"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["id"] == id)
            .unwrap()
            .clone()
    };
    let w = hit("wald");
    assert_eq!(
        (w["in_list"].as_bool(), w["figure"].as_str()),
        (Some(false), Some("Conni"))
    );
    assert_eq!(w["figure_episode_id"], wald);
    assert_eq!(hit("mondbaer")["figure"], Value::Null);
    // Antippen in der Suche: die vorhandene Folge aufnehmen
    let r = t
        .call(
            "POST",
            "/api/sleep",
            Some(json!({ "episode_id": wald })),
            Some(&token),
        )
        .await;
    assert_eq!(r.json["added"], true);
    let r = t
        .call("GET", "/api/sleep/search?q=Wald", None, Some(&token))
        .await;
    assert_eq!(r.json["results"][0]["in_list"], true);
    assert_eq!(r.json["results"][0]["figure"], Value::Null);
    // Import desselben Albums (ältere Seite o. Ä.): nicht doppelt holen
    let r = t
        .call(
            "POST",
            "/api/sleep/import",
            Some(json!({ "album_id": "meer" })),
            Some(&token),
        )
        .await;
    let j = wait_job(&t, &token, r.json["job"].as_i64().unwrap()).await;
    assert_eq!(
        (j["state"].as_str(), j["added"].as_bool()),
        (Some("done"), Some(false))
    );
    assert_eq!(
        (j["episode_id"].as_i64(), j["figure"].as_str()),
        (Some(meer), Some("Conni"))
    );
    assert_eq!(j["message"], "Folge von „Conni“ in der Liste");
    assert_eq!(sleep_items(&t), vec![wald, meer]);
    assert!(t.shared.db().sleep_character().unwrap().is_none());
    assert!(!t.root.join("covers/sample-sleep-meer_236.png").exists());
    assert_eq!(t.library_changes(), 0);
}

#[tokio::test]
async fn hidden_figure_episodes_and_sleep_flag_stay_out_of_the_figure_api() {
    let t = setup();
    let token = t.pair().await;
    let r = t
        .call(
            "POST",
            "/api/sleep/import",
            Some(json!({ "album_id": "stern" })),
            Some(&token),
        )
        .await;
    let own = wait_job(&t, &token, r.json["job"].as_i64().unwrap()).await["episode_id"]
        .as_i64()
        .unwrap();
    let r = t
        .call(
            "PATCH",
            &format!("/api/episodes/{own}"),
            Some(json!({ "hidden": true })),
            Some(&token),
        )
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    assert!(!t.shared.db().episode(own).unwrap().hidden);
    // `sleep` im Figuren-Import zählt nicht: es wird eine Figur
    let r = t
        .call(
            "POST",
            "/api/import",
            Some(json!({ "artist_id": "bobo", "name": "Bobo", "sleep": true, "selected": ["bobo-1"] })),
            Some(&token),
        )
        .await;
    let j = wait_job(&t, &token, r.json["job"].as_i64().unwrap()).await;
    assert_eq!(
        (j["state"].as_str(), j["sleep"].as_bool()),
        (Some("done"), Some(false))
    );
    assert!(j["character_id"].is_i64());
    assert_eq!(sleep_items(&t), vec![own]);
}

#[tokio::test]
async fn import_limit_names_waiting_sleep_imports() {
    let t = setup_with(
        Limited::new(
            &[("meer", 1), ("stern", 1), ("wald", 1)],
            Duration::from_secs(600),
        ),
        |_| {},
    );
    let _time = FakeTime::install(&t);
    let token = t.pair().await;
    for a in ["meer", "stern", "wald"] {
        let r = t
            .call(
                "POST",
                "/api/sleep/import",
                Some(json!({ "album_id": a })),
                Some(&token),
            )
            .await;
        wait_state(&t, &token, r.json["job"].as_i64().unwrap(), "waiting").await;
    }
    let r = import(&t, &token, "ko", "Kokosnuss").await;
    assert_eq!(r.status, StatusCode::TOO_MANY_REQUESTS);
    let msg = r.json["error"].as_str().unwrap();
    assert!(
        msg.contains("3 Einschlafhörbücher") && msg.contains("warten"),
        "{msg}"
    );
}

// ---------- Sockellicht ----------

fn with_light(t: &T, problem: Option<&str>) {
    let problem = problem.map(str::to_owned);
    t.shared.set_light(Arc::new(move || crate::LightLink {
        available: true,
        problem: problem.clone(),
    }));
}

/// Ohne eingebauten Lichtstreifen zeigt die Eltern-App nichts davon.
#[tokio::test]
async fn light_is_null_without_strip() {
    let t = setup();
    let token = t.pair().await;
    let r = t.call("GET", "/api/settings", None, Some(&token)).await;
    assert!(r.json.as_object().unwrap().contains_key("light"));
    assert!(r.json["light"].is_null());
}

#[tokio::test]
async fn light_settings_are_validated_saved_and_announced() {
    let t = setup();
    with_light(
        &t,
        Some("Ein anderes Programm steuert gerade das Sockellicht"),
    );
    let token = t.pair().await;
    let put = |light: Value| {
        t.call(
            "PUT",
            "/api/settings",
            Some(json!({ "light": light })),
            Some(&token),
        )
    };
    let r = t.call("GET", "/api/settings", None, Some(&token)).await;
    assert_eq!(r.json["light"]["auto"], true);
    assert_eq!(r.json["light"]["on"], false);
    assert!(
        r.json["light"]["problem"]
            .as_str()
            .unwrap()
            .contains("anderes Programm")
    );

    let r = put(json!({
        "on": true, "effect": "wechsel", "colors": ["#FF0000", "#0012ff"], "level": 70, "seconds": 3,
    }))
    .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json["light"]["colors"], json!(["#ff0000", "#0012ff"]));
    // einzelnes Feld: der Rest bleibt
    let r = put(json!({ "auto_level": 0 })).await;
    assert_eq!(r.status, StatusCode::OK);
    let saved = t.shared.db().settings().unwrap().light;
    assert_eq!(saved.auto_level, 0);
    assert!(saved.on && saved.auto);
    assert_eq!(saved.colors, [[255, 0, 0], [0, 18, 255]]);
    assert_eq!((saved.level, saved.seconds), (70, 3));
    assert!(matches!(
        t.events.lock().unwrap().last(),
        Some(WebEvent::SettingsChanged(s)) if s.light == saved
    ));

    for bad in [
        json!({ "auto_level": 3 }),
        json!({ "effect": "blitz" }),
        json!({ "colors": [] }),
        json!({ "colors": ["rot"] }),
        json!({ "colors": ["#000000", "#000000", "#000000", "#000000", "#000000", "#000000", "#000000"] }),
        json!({ "level": 0 }),
        json!({ "level": 101 }),
        json!({ "seconds": 0 }),
        // ein falsches Feld: auch die richtigen werden nicht gespeichert
        json!({ "on": false, "seconds": 31 }),
    ] {
        let r = put(bad.clone()).await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{bad}");
    }
    assert_eq!(t.shared.db().settings().unwrap().light, saved);
}

#[tokio::test]
async fn update_request_is_announced() {
    let t = setup();
    let token = t.pair().await;
    let r = t.call("POST", "/api/update", None, Some(&token)).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(
        t.events.lock().unwrap().last(),
        Some(&WebEvent::UpdateRequested)
    );
}
