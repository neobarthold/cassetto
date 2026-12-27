//! Nachtlichter: Karte und Gegenstelle zusammen mit der echten Lampen-Logik
//! (`cassetto_light`), nur ohne Netz und mit eigener Uhr.

use cassetto_library::settings;
use cassetto_library::wake::{self, LocalTime, Twice};
use cassetto_light::lamp::{Lamp, Memory, Show};
use cassetto_light::link::{Code, LAMP_HEADER, MAC_HEADER, Report};
use cassetto_light::plan::Kind;
use cassetto_light::radio::{Heard, Radio, Request as Ask};

use super::*;

/// Donnerstag; Uhrzeiten sind Ortszeit des Rechners
const DAY: &str = "2026-12-24T12:00";

struct Home {
    t: T,
    token: String,
    /// Weltzeit; `None`: unsicher
    now: Arc<Mutex<Option<f64>>>,
}

fn unix(local: &str) -> f64 {
    let l = LocalTime::parse(local).unwrap();
    wake::to_unix(&wake::local_at, l, Twice::First).unwrap() as f64
}

async fn home() -> Home {
    let t = setup_with(Arc::new(SampleCatalog::with_extra(0)), |c| c.lamps = true);
    let now = Arc::new(Mutex::new(Some(unix(DAY))));
    let clock = now.clone();
    t.shared
        .set_lamp_clock(Arc::new(move || *clock.lock().unwrap()));
    let token = t.pair().await;
    let h = Home { t, token, now };
    let wake = json!({ "wake_enabled": true });
    let r = h.app("PUT", "/api/settings", Some(wake)).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    h
}

impl Home {
    async fn app(&self, method: &str, path: &str, body: Option<Value>) -> Resp {
        self.t.call(method, path, body, Some(&self.token)).await
    }

    /// erste Lampe, wie die Eltern-App sie sieht
    async fn card(&self) -> Value {
        self.app("GET", "/api/lamps", None).await.json["lamps"][0].clone()
    }

    async fn add(&self, lamp: &Virtual) -> i64 {
        let code = lamp.radio.code().grouped();
        let body = json!({ "code": code, "name": "Lina" });
        let r = self.app("POST", "/api/lamps", Some(body)).await;
        assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
        r.json["lamps"][0]["id"].as_i64().unwrap()
    }

    fn set(&self, local: &str) {
        *self.now.lock().unwrap() = Some(unix(local));
    }

    async fn send(&self, name: &str, a: &Ask) -> Resp {
        let mut req = Request::builder()
            .method("POST")
            .uri(a.path)
            .header(header::HOST, HOST)
            .header(header::ORIGIN, format!("http://{HOST}"))
            .header(header::CONTENT_TYPE, "application/json")
            .header(LAMP_HEADER, name);
        if let Some(m) = &a.mac {
            req = req.header(MAC_HEADER, m);
        }
        let mut req = req.body(Body::from(a.body.clone())).unwrap();
        let peer: std::net::SocketAddr = "192.168.1.60:50000".parse().unwrap();
        req.extensions_mut()
            .insert(axum::extract::ConnectInfo(peer));
        let r = api::router(self.t.shared.clone())
            .oneshot(req)
            .await
            .unwrap();
        let (status, headers) = (r.status(), r.headers().clone());
        let body = r.into_body().collect().await.unwrap().to_bytes().to_vec();
        Resp {
            status,
            cookie: None,
            location: None,
            json: serde_json::from_slice(&body).unwrap_or(Value::Null),
            body,
            headers,
        }
    }
}

/// Lampe ohne Hardware. Ihre Uhr zählt ab der Testzeit, sie selbst weiß davon
/// nichts.
struct Virtual {
    lamp: Lamp,
    radio: Radio,
    count: u8,
}

impl Virtual {
    fn new(n: u8) -> Self {
        let mut lamp = Lamp::new(Memory::default(), 0.0);
        for _ in 0..3 {
            lamp.guard.measure(Some(30.0), Some(40.0));
        }
        Self {
            lamp,
            radio: Radio::new(Code::new([n; 15])),
            count: 0,
        }
    }

    /// Strom weg und wieder da: nur der Speicher bleibt
    fn restart(&mut self) {
        let text = serde_json::to_string(self.lamp.memory()).unwrap();
        let code = self.radio.code().clone();
        *self = Self::new(1);
        self.lamp = Lamp::new(serde_json::from_str(&text).unwrap(), 0.0);
        for _ in 0..3 {
            self.lamp.guard.measure(Some(30.0), Some(40.0));
        }
        self.radio = Radio::new(code);
    }

    fn name(&self) -> String {
        self.radio.code().lamp()
    }

    fn ask(&mut self) -> Ask {
        self.count += 1;
        let report = Report {
            version: "1".into(),
            shows: self.lamp.show(0.0, 0.0).code().into(),
            temperature: None,
        };
        let mut a = self
            .radio
            .ask(&self.lamp, [self.count; 16], report, 0.0, 0.0)
            .unwrap();
        // Warten prüft ein eigener Test
        let key = self.lamp.memory().key.clone();
        let mac = a.mac.clone().unwrap_or_default();
        if let Some(key) = key.filter(|k| k.sync_is(a.body.as_bytes(), &mac)) {
            a.body = a.body.replace("\"wait\":25", "\"wait\":0");
            a.mac = Some(key.sign_sync(a.body.as_bytes()));
        }
        a
    }

    fn hear(&mut self, r: &Resp) -> Heard {
        let mac = r.headers.get(MAC_HEADER).map(|v| v.to_str().unwrap());
        self.radio.hear(
            &mut self.lamp,
            r.status.as_u16(),
            mac.unwrap_or_default(),
            &r.body,
            0.0,
            0.0,
        )
    }

    async fn turn(&mut self, h: &Home) -> Heard {
        let a = self.ask();
        let r = h.send(&self.name(), &a).await;
        self.hear(&r)
    }

    /// koppeln, bis der erste Plan bestätigt ist
    async fn join(&mut self, h: &Home) {
        assert_eq!(self.turn(h).await, Heard::Welcome);
        assert_eq!(self.turn(h).await, Heard::Paired);
        assert_eq!(self.turn(h).await, Heard::Plan(1));
        assert_eq!(self.turn(h).await, Heard::NoChange);
    }

    /// Was zeigt sie zur Ortszeit `local`, wenn sie seit der letzten Antwort
    /// allein läuft?
    fn kind_at(&self, h: &Home, local: &str) -> Option<Kind> {
        let osc = unix(local) - h.now.lock().unwrap().unwrap();
        match self.lamp.show(0.0, osc) {
            Show::Step(s) => Some(s.kind),
            _ => None,
        }
    }
}

#[tokio::test]
async fn hidden_unless_switched_on() {
    let t = setup();
    let token = t.pair().await;
    for (m, p) in [
        ("GET", "/api/lamps"),
        ("POST", "/api/lamps"),
        ("DELETE", "/api/lamps/1"),
        ("POST", "/api/lamp/hello"),
        ("POST", "/api/lamp/sync"),
    ] {
        let r = t.call(m, p, Some(json!({})), Some(&token)).await;
        assert_eq!(r.status, StatusCode::NOT_FOUND, "{m} {p}");
    }
}

#[tokio::test]
async fn from_the_code_to_a_whole_night() {
    let h = home().await;
    let mut l = Virtual::new(1);
    // noch nicht hinzugefügt
    assert_eq!(l.turn(&h).await, Heard::Unknown);
    h.add(&l).await;
    let c = h.card().await;
    assert_eq!(
        (&c["state"], &c["name"]),
        (&json!("wartet"), &json!("Lina"))
    );
    assert!(!c.to_string().contains(l.radio.code().as_str()));
    assert_eq!(l.turn(&h).await, Heard::Welcome);
    assert_eq!(h.card().await["state"], "wartet", "noch kein Beweis");
    assert_eq!(l.turn(&h).await, Heard::Paired);
    assert_eq!(l.turn(&h).await, Heard::Plan(1));
    let c = h.card().await;
    assert_eq!(
        (&c["state"], &c["sync"]),
        (&json!("verbunden"), &json!("uebertragen"))
    );
    assert_eq!(l.turn(&h).await, Heard::NoChange);
    let c = h.card().await;
    assert_eq!(
        (&c["sync"], &c["now"]),
        (&json!("bestaetigt"), &json!("aus"))
    );
    assert_eq!(c["now_text"], "Aus bis 18:30");
    // die ganze Nacht ohne WLAN
    for (at, kind) in [
        ("2026-12-24T18:29", Kind::Off),
        ("2026-12-24T18:31", Kind::Own),
        ("2026-12-24T19:31", Kind::Red),
        ("2026-12-25T06:59", Kind::Red),
        ("2026-12-25T07:02", Kind::Rise),
        ("2026-12-25T07:30", Kind::Green),
        ("2026-12-25T08:01", Kind::Off),
        ("2026-12-26T07:59", Kind::Red),
    ] {
        assert_eq!(l.kind_at(&h, at), Some(kind), "{at}");
    }
    assert_eq!(l.kind_at(&h, "2026-12-26T12:01"), None, "abgelaufen");
}

#[tokio::test]
async fn changes_arrive_and_get_confirmed() {
    let h = home().await;
    let mut l = Virtual::new(1);
    let id = h.add(&l).await;
    l.join(&h).await;
    let path = format!("/api/lamps/{id}");
    let body = json!({ "effect": "regenbogen", "colors": ["#0000ff"], "seconds": 30,
        "own_from": "17:00", "night": "20:00" });
    let r = h.app("PATCH", &path, Some(body)).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json["lamps"][0]["sync"], "gespeichert");
    assert_eq!(l.turn(&h).await, Heard::Plan(2));
    assert_eq!(h.card().await["sync"], "uebertragen");
    assert_eq!(l.turn(&h).await, Heard::NoChange);
    assert_eq!(h.card().await["sync"], "bestaetigt");
    assert_eq!(l.kind_at(&h, "2026-12-24T19:45"), Some(Kind::Own));
    // Aufstehzeit in der Eltern-App
    let body = json!({ "wake_time": "06:00", "wake_weekend_time": "06:00" });
    h.app("PUT", "/api/settings", Some(body)).await;
    assert_eq!(h.card().await["sync"], "gespeichert");
    assert_eq!(l.turn(&h).await, Heard::Plan(3));
    assert_eq!(l.kind_at(&h, "2026-12-25T06:30"), Some(Kind::Green));
    // „Heute aus“ am Gerät: direkt in der Datenbank
    h.t.shared
        .db()
        .set_setting(settings::KEY_WAKE_SKIP, "2026-12-25")
        .unwrap();
    assert_eq!(l.turn(&h).await, Heard::Plan(4));
    assert_eq!(l.kind_at(&h, "2026-12-24T23:00"), Some(Kind::Off));
    // jede Stunde ein neuer Plan, auch ohne Änderung
    assert_eq!(l.turn(&h).await, Heard::NoChange);
    h.set("2026-12-24T13:01");
    assert_eq!(l.turn(&h).await, Heard::Plan(5));
}

#[tokio::test]
async fn switched_by_hand() {
    let h = home().await;
    let mut l = Virtual::new(1);
    let id = h.add(&l).await;
    let path = format!("/api/lamps/{id}/switch");
    l.join(&h).await;
    h.set("2026-12-24T18:45");
    let c = h.card().await;
    assert_eq!(
        (&c["switch"], &c["switch_label"]),
        (&json!(false), &json!("Jetzt ausschalten"))
    );
    let r = h.app("POST", &path, Some(json!({ "on": false }))).await;
    let c = &r.json["lamps"][0];
    assert_eq!(c["now_text"], "Von Hand aus bis 19:30");
    assert_eq!(c["switch_label"], "Wieder einschalten");
    assert_eq!(l.turn(&h).await, Heard::Plan(2));
    assert_eq!(l.kind_at(&h, "2026-12-24T19:00"), Some(Kind::Off));
    assert_eq!(l.kind_at(&h, "2026-12-24T19:31"), Some(Kind::Red));
    // in der dunklen Nacht geht Einschalten nicht
    h.app(
        "PATCH",
        &format!("/api/lamps/{id}"),
        Some(json!({ "red": false })),
    )
    .await;
    h.set("2026-12-24T22:00");
    let r = h.app("POST", &path, Some(json!({ "on": true }))).await;
    assert_eq!(
        (r.status, &r.json["code"]),
        (StatusCode::CONFLICT, &json!("night"))
    );
    *h.now.lock().unwrap() = None;
    let r = h.app("POST", &path, Some(json!({ "on": true }))).await;
    assert_eq!(
        (r.status, &r.json["code"]),
        (StatusCode::CONFLICT, &json!("unsynced"))
    );
}

#[tokio::test]
async fn a_change_ends_the_waiting_at_once() {
    let h = home().await;
    let mut l = Virtual::new(1);
    let id = h.add(&l).await;
    l.join(&h).await;
    let report = Report::default();
    let a = l.radio.ask(&l.lamp, [99; 16], report, 0.0, 0.0).unwrap();
    assert!(a.body.contains("\"wait\":25"));
    let started = std::time::Instant::now();
    let name = l.name();
    let change = async {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let path = format!("/api/lamps/{id}");
        h.app("PATCH", &path, Some(json!({ "level": 80 }))).await
    };
    let (r, _) = tokio::join!(h.send(&name, &a), change);
    assert_eq!(l.hear(&r), Heard::Plan(2));
    assert!(started.elapsed() < Duration::from_millis(1500));
}

#[tokio::test]
async fn power_cut_and_unsure_time() {
    let h = home().await;
    let mut l = Virtual::new(1);
    h.add(&l).await;
    l.join(&h).await;
    l.restart();
    assert_eq!(l.lamp.show(0.0, 0.0), Show::NoClock);
    // Cassetto selbst unsicher: kein Plan, keine Uhr, also dunkel
    let now = h.now.lock().unwrap().take();
    assert_eq!(l.turn(&h).await, Heard::NoChange);
    assert_eq!(l.lamp.show(0.0, 0.0), Show::NoClock);
    assert_eq!(h.card().await["now_text"], "Uhrzeit noch nicht sicher");
    *h.now.lock().unwrap() = now;
    // derselbe Plan gilt weiter
    assert_eq!(l.turn(&h).await, Heard::NoChange);
    assert_eq!(l.kind_at(&h, "2026-12-24T19:31"), Some(Kind::Red));
}

#[tokio::test]
async fn strangers_get_nothing() {
    let h = home().await;
    let mut l = Virtual::new(1);
    h.add(&l).await;
    // anderer Code
    let mut other = Virtual::new(2);
    assert_eq!(other.turn(&h).await, Heard::Unknown);
    // Kennung bekannt (steht in jeder Anfrage), Code nicht
    let a = l.ask();
    let mut r = h.send(&l.name(), &a).await;
    r.body = br#"{"nonce":"00","proof":"00"}"#.to_vec();
    assert!(matches!(l.hear(&r), Heard::Ignored(_)));
    l.join(&h).await;
    let good = l.ask();
    let name = l.name();
    // verändert oder ohne Unterschrift
    let mut bad = good.clone();
    bad.body = bad.body.replace("\"revision\":1", "\"revision\":9");
    assert_ne!(bad.body, good.body);
    assert_eq!(h.send(&name, &bad).await.status, StatusCode::UNAUTHORIZED);
    bad = good.clone();
    bad.mac = None;
    assert_eq!(h.send(&name, &bad).await.status, StatusCode::UNAUTHORIZED);
    // Eltern-App: nur mit Token, der Schlüssel der Lampe hilft nicht
    let r = h.t.call("GET", "/api/lamps", None, None).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    // Antwort eines Fremden ändert nichts
    let r = h.send(&name, &good).await;
    let before = l.lamp.memory().clone();
    let mut forged = Resp {
        status: StatusCode::OK,
        cookie: None,
        location: None,
        json: Value::Null,
        body: br#"{"ticket":"x","forget":true}"#.to_vec(),
        headers: r.headers.clone(),
    };
    assert!(matches!(l.hear(&forged), Heard::Ignored(_)));
    forged.status = StatusCode::NOT_FOUND;
    l.ask();
    assert!(matches!(l.hear(&forged), Heard::Ignored(_)));
    assert_eq!(l.lamp.memory(), &before);
}

#[tokio::test]
async fn a_replayed_question_does_not_count() {
    let h = home().await;
    let mut l = Virtual::new(1);
    let id = h.add(&l).await;
    l.join(&h).await;
    let name = l.name();
    let old = l.ask(); // bestätigt Plan 1
    let r = h.send(&name, &old).await;
    assert_eq!(l.hear(&r), Heard::NoChange);
    let body = json!({ "level": 80 });
    h.app("PATCH", &format!("/api/lamps/{id}"), Some(body))
        .await;
    assert_eq!(l.turn(&h).await, Heard::Plan(2));
    // Wiederholung: bekommt eine Antwort, bestätigt aber nichts …
    for _ in 0..3 {
        assert_eq!(h.send(&name, &old).await.status, StatusCode::OK);
    }
    assert_eq!(h.card().await["sync"], "uebertragen");
    // … und stört die echte Lampe nicht
    assert_eq!(l.turn(&h).await, Heard::NoChange);
    assert_eq!(h.card().await["sync"], "bestaetigt");
}

#[tokio::test]
async fn removing_empties_the_lamp_too() {
    let h = home().await;
    let mut l = Virtual::new(1);
    let id = h.add(&l).await;
    l.join(&h).await;
    let r = h.app("DELETE", &format!("/api/lamps/{id}"), None).await;
    assert_eq!(r.json["lamps"], json!([]));
    // die Lampe war gerade aus und kommt wieder
    l.restart();
    assert_eq!(l.turn(&h).await, Heard::Forgotten);
    assert_eq!(l.lamp.memory(), &Memory::default());
    assert_eq!(l.turn(&h).await, Heard::Forgotten, "sagt Bescheid");
    let name = l.name();
    assert_eq!(h.t.shared.db().lamp_by_code(&name).unwrap(), None);
    // danach wieder fremd und neu koppelbar
    assert_eq!(l.turn(&h).await, Heard::Unknown);
    h.add(&l).await;
    l.join(&h).await;
}

#[tokio::test]
async fn removing_a_lamp_that_is_waiting_for_news() {
    let h = home().await;
    let mut l = Virtual::new(1);
    let id = h.add(&l).await;
    l.join(&h).await;
    let a = l.radio.ask(&l.lamp, [99; 16], Report::default(), 0.0, 0.0);
    let (a, name, path) = (a.unwrap(), l.name(), format!("/api/lamps/{id}"));
    let remove = async {
        tokio::time::sleep(Duration::from_millis(100)).await;
        h.app("DELETE", &path, None).await
    };
    let (r, _) = tokio::join!(h.send(&name, &a), remove);
    assert_eq!(l.hear(&r), Heard::Forgotten);
    assert_eq!(l.turn(&h).await, Heard::Forgotten, "sagt Bescheid");
    assert_eq!(h.t.shared.db().lamp_by_code(&name).unwrap(), None);
}

#[tokio::test]
async fn others_cannot_disturb_pairing() {
    let h = home().await;
    let mut l = Virtual::new(1);
    h.add(&l).await;
    assert_eq!(l.turn(&h).await, Heard::Welcome);
    // Die Kennung geht offen durchs WLAN, jeder kann sich damit melden
    let foreign = Ask {
        path: "/api/lamp/hello",
        mac: None,
        body: json!({ "lamp": l.name(), "nonce": "ff" }).to_string(),
    };
    assert_eq!(h.send(&l.name(), &foreign).await.status, StatusCode::OK);
    assert_eq!(l.turn(&h).await, Heard::Paired);
}

#[tokio::test]
async fn heute_aus_after_an_early_start_stays_dark() {
    let h = home().await;
    let mut l = Virtual::new(1);
    h.add(&l).await;
    l.join(&h).await;
    let set = |key: &str, v: &str| h.t.shared.db().set_setting(key, v).unwrap();
    // „Jetzt starten“ um 18:00: rot, noch vor dem eigenen Licht
    h.set("2026-12-24T18:00");
    set(settings::KEY_WAKE_START, "2026-12-25");
    assert_eq!(l.turn(&h).await, Heard::Plan(2));
    assert_eq!(l.kind_at(&h, "2026-12-24T18:44"), Some(Kind::Red));
    // „Morgen früh aus“ um 18:45: Kein weißes Licht springt an
    h.set("2026-12-24T18:45");
    set(settings::KEY_WAKE_START, "");
    set(settings::KEY_WAKE_SKIP, "2026-12-25");
    assert_eq!(l.turn(&h).await, Heard::Plan(3));
    assert_eq!(l.kind_at(&h, "2026-12-24T18:46"), Some(Kind::Off));
    assert_eq!(l.kind_at(&h, "2026-12-24T22:00"), Some(Kind::Off));
    assert_eq!(l.kind_at(&h, "2026-12-25T18:31"), Some(Kind::Own));
    // von Hand geht es trotzdem
    let r = h.app("GET", "/api/lamps", None).await;
    assert_eq!(r.json["lamps"][0]["switch"], true);
}

#[tokio::test]
async fn heute_aus_right_after_an_early_start_or_red_off_by_hand() {
    // Rot vorher von Hand aus; „Heute aus“ noch vor dem eigenen Licht
    for (by_hand, skip_at) in [(true, "2026-12-24T18:45"), (false, "2026-12-24T18:10")] {
        let h = home().await;
        let mut l = Virtual::new(1);
        let id = h.add(&l).await;
        l.join(&h).await;
        let set = |key: &str, v: &str| h.t.shared.db().set_setting(key, v).unwrap();
        h.set("2026-12-24T18:00");
        set(settings::KEY_WAKE_START, "2026-12-25");
        assert_eq!(l.turn(&h).await, Heard::Plan(2));
        if by_hand {
            let path = format!("/api/lamps/{id}/switch");
            h.app("POST", &path, Some(json!({ "on": false }))).await;
            assert_eq!(l.turn(&h).await, Heard::Plan(3));
        }
        h.set(skip_at);
        set(settings::KEY_WAKE_START, "");
        set(settings::KEY_WAKE_SKIP, "2026-12-25");
        assert!(matches!(l.turn(&h).await, Heard::Plan(_)));
        for at in ["2026-12-24T18:46", "2026-12-24T19:20", "2026-12-24T23:00"] {
            assert_eq!(l.kind_at(&h, at), Some(Kind::Off), "{by_hand} {at}");
        }
        assert_eq!(l.kind_at(&h, "2026-12-25T18:31"), Some(Kind::Own));
        // doch nicht: zurückgenommen
        set(settings::KEY_WAKE_SKIP, "");
        assert!(matches!(l.turn(&h).await, Heard::Plan(_)));
        assert_eq!(l.kind_at(&h, "2026-12-24T18:46"), Some(Kind::Own));
    }
}

#[tokio::test]
async fn an_old_press_never_comes_back() {
    // mittags von Hand an, kein eigenes Licht nach Plan; um 19:30 kommt Rot, und
    // spätabends fällt es wieder weg
    for skip in [false, true] {
        let h = home().await;
        let mut l = Virtual::new(1);
        let id = h.add(&l).await;
        l.join(&h).await;
        let path = format!("/api/lamps/{id}");
        h.app("PATCH", &path, Some(json!({ "own": false }))).await;
        h.set("2026-12-24T14:00");
        let on = json!({ "on": true });
        h.app("POST", &format!("{path}/switch"), Some(on)).await;
        assert!(matches!(l.turn(&h).await, Heard::Plan(_)));
        assert_eq!(l.kind_at(&h, "2026-12-24T19:00"), Some(Kind::Own));
        assert_eq!(l.kind_at(&h, "2026-12-24T19:31"), Some(Kind::Red));
        h.set("2026-12-24T22:00");
        if skip {
            let key = settings::KEY_WAKE_SKIP;
            h.t.shared.db().set_setting(key, "2026-12-25").unwrap();
        } else {
            let alone = json!({ "follow": false });
            h.app("PATCH", &path, Some(alone)).await;
        }
        assert!(matches!(l.turn(&h).await, Heard::Plan(_)));
        for at in ["2026-12-24T22:01", "2026-12-25T12:00"] {
            assert_eq!(l.kind_at(&h, at), Some(Kind::Off), "{skip} {at}");
        }
    }
}

#[tokio::test]
async fn by_hand_follows_a_moved_change_even_without_the_lamp() {
    let h = home().await;
    let mut l = Virtual::new(1);
    let id = h.add(&l).await;
    l.join(&h).await;
    let path = format!("/api/lamps/{id}");
    // die Lampe fragt ab hier nicht mehr
    h.set("2026-12-24T18:45");
    let off = json!({ "on": false });
    h.app("POST", &format!("{path}/switch"), Some(off)).await;
    let later = json!({ "night": "20:00" });
    let r = h.app("PATCH", &path, Some(later)).await;
    assert_eq!(r.json["lamps"][0]["now_text"], "Von Hand aus bis 20:00");
    h.set("2026-12-24T19:45");
    assert_eq!(h.card().await["now_text"], "Von Hand aus bis 20:00");
    // „Jetzt starten“ beendet es; danach nicht mehr folgen bringt es nicht zurück
    let start = settings::KEY_WAKE_START;
    h.t.shared.db().set_setting(start, "2026-12-25").unwrap();
    let c = h.card().await;
    assert_eq!((&c["now"], &c["switch"]), (&json!("rot"), &json!(false)));
    let alone = json!({ "follow": false });
    let r = h.app("PATCH", &path, Some(alone)).await;
    assert_eq!(r.json["lamps"][0]["now_text"], "Eigenes Licht bis 22:00");
}

#[tokio::test]
async fn the_hint_about_own_light_is_only_for_the_night() {
    let h = home().await;
    let id = h.add(&Virtual::new(1)).await;
    let path = format!("/api/lamps/{id}");
    let body = json!({ "own_from": "20:00" });
    let r = h.app("PATCH", &path, Some(body)).await;
    assert_eq!(r.json["lamps"][0]["own_never"], true);
    // rund um die Uhr, und gerade von Hand aus
    let body = json!({ "follow": false, "own_until": "20:00" });
    let r = h.app("PATCH", &path, Some(body)).await;
    assert_eq!(r.json["lamps"][0]["own_never"], false);
    let off = json!({ "on": false });
    let r = h.app("POST", &format!("{path}/switch"), Some(off)).await;
    let c = &r.json["lamps"][0];
    assert_eq!((&c["now"], &c["own_never"]), (&json!("aus"), &json!(false)));
}

#[tokio::test]
async fn a_read_only_database_keeps_the_lamp_running() {
    let h = home().await;
    let mut l = Virtual::new(1);
    h.add(&l).await;
    l.join(&h).await;
    // noch einmal hinzugefügt: Der Code wäre jetzt zu löschen
    h.add(&l).await;
    let write = |on: bool| {
        let db = h.t.shared.db();
        db.connection().pragma_update(None, "query_only", !on)
    };
    write(false).unwrap();
    // und ein neuer Plan wäre fällig
    h.set("2026-12-24T13:01");
    for _ in 0..3 {
        assert_eq!(l.turn(&h).await, Heard::NoChange);
    }
    assert_eq!(l.kind_at(&h, "2026-12-24T19:31"), Some(Kind::Red));
    write(true).unwrap();
    assert_eq!(l.turn(&h).await, Heard::Plan(2));
}

#[tokio::test]
async fn a_replayed_first_question_does_not_disturb_pairing() {
    let h = home().await;
    let mut l = Virtual::new(1);
    let id = h.add(&l).await;
    assert_eq!(l.turn(&h).await, Heard::Welcome);
    let first = l.ask();
    let r = h.send(&l.name(), &first).await;
    assert_eq!(l.hear(&r), Heard::Paired);
    assert_eq!(l.turn(&h).await, Heard::Plan(1));
    // zurückgesetzt und noch einmal hinzugefügt, dazwischen die alte Frage
    h.t.shared.db().drop_lamp(id).unwrap();
    l.lamp.reset(0.0);
    l.radio.reset();
    h.add(&l).await;
    assert_eq!(l.turn(&h).await, Heard::Welcome);
    assert_eq!(l.turn(&h).await, Heard::Paired);
    assert_eq!(h.send(&l.name(), &first).await.status, StatusCode::OK);
    assert_eq!(l.turn(&h).await, Heard::Plan(1));
    let l = h.t.shared.db().lamp_by_code(&l.name()).unwrap().unwrap();
    assert_eq!((l.code, l.new_key), (None, None), "Code vergessen");
}

#[tokio::test]
async fn adding_a_working_lamp_again_changes_little() {
    let h = home().await;
    let mut l = Virtual::new(1);
    h.add(&l).await;
    l.join(&h).await;
    h.add(&l).await;
    assert_eq!(h.card().await["state"], "wartet");
    assert_eq!(l.turn(&h).await, Heard::NoChange);
    assert_eq!(l.turn(&h).await, Heard::NoChange);
    assert_eq!(h.card().await["state"], "verbunden");
    let stored = h.t.shared.db().lamp_by_code(&l.name()).unwrap().unwrap();
    assert_eq!(stored.code, None, "Code wieder vergessen");
}

#[tokio::test]
async fn pairing_again_works_without_touching_the_lamp() {
    let h = home().await;
    let mut l = Virtual::new(1);
    let id = h.add(&l).await;
    l.join(&h).await;
    let old = l.lamp.memory().key.clone();
    // Cassetto neu aufgesetzt: kennt die Lampe nicht mehr
    h.t.shared.db().drop_lamp(id).unwrap();
    assert!(matches!(l.turn(&h).await, Heard::Ignored(_)));
    assert_eq!(l.turn(&h).await, Heard::Unknown);
    assert_eq!(
        l.kind_at(&h, "2026-12-24T19:31"),
        Some(Kind::Red),
        "Plan läuft weiter"
    );
    h.add(&l).await;
    assert!(matches!(l.turn(&h).await, Heard::Ignored(_)));
    l.join(&h).await;
    assert_ne!(l.lamp.memory().key, old);
    // Lampe zurückgesetzt, am Cassetto noch eingetragen: Code neu eingeben
    l.lamp.forget(0.0);
    l.radio.reset();
    assert_eq!(l.turn(&h).await, Heard::Unknown);
    h.add(&l).await;
    l.join(&h).await;
}

#[tokio::test]
async fn nonsense_is_refused() {
    let h = home().await;
    let l = Virtual::new(1);
    for (code, name, error) in [
        ("7K3M-9QXA", "Lina", "code"),
        (&*l.radio.code().grouped(), " ", "invalid"),
        (&*l.radio.code().grouped(), &*"x".repeat(31), "invalid"),
    ] {
        let body = json!({ "code": code, "name": name });
        let r = h.app("POST", "/api/lamps", Some(body)).await;
        assert_eq!(
            (r.status, &r.json["code"]),
            (StatusCode::BAD_REQUEST, &json!(error))
        );
    }
    let id = h.add(&l).await;
    let path = format!("/api/lamps/{id}");
    for body in [
        json!({ "night": "25:00" }),
        json!({ "level": 101 }),
        json!({ "seconds": 1 }),
        json!({ "effect": "disco" }),
        json!({ "colors": [] }),
        json!({ "name": "" }),
    ] {
        let r = h.app("PATCH", &path, Some(body.clone())).await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{body}");
    }
    let r = h.app("PATCH", "/api/lamps/77", Some(json!({}))).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    for n in 2..=8 {
        h.add(&Virtual::new(n)).await;
    }
    let body = json!({ "code": Virtual::new(9).radio.code().grouped(), "name": "x" });
    let r = h.app("POST", "/api/lamps", Some(body)).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
}
