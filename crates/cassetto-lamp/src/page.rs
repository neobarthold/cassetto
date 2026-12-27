//! Seite im Browser: die Kugel an der Steckdose, der Plan und die Schalter. Nur
//! auf diesem Rechner erreichbar, sie zeigt den Code der Lampe.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use cassetto_light::lamp::{LEDS, PAIR_WAIT_S, PLACE, SHARE, Show};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{Heat, Virtual};

type S = State<Arc<Virtual>>;

const THREE: &str = include_str!("../../../hardware/gehaeuse-v2/three/three-0.160.1.min.js");

/// Seite auf `127.0.0.1:port` anbieten; blockiert.
pub fn serve(v: Arc<Virtual>, port: u16) -> std::io::Result<()> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    rt.block_on(async {
        let l = tokio::net::TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], port))).await?;
        let app = Router::new()
            .route("/", get(|| file(HTML, include_str!("../page/index.html"))))
            .route("/{file}", get(asset))
            .route("/api/state", get(state))
            .route("/api/do", post(act))
            .with_state(v);
        axum::serve(l, app).await
    })
}

const HTML: &str = "text/html; charset=utf-8";
const JS: &str = "text/javascript; charset=utf-8";

async fn file(kind: &'static str, body: &'static str) -> Response {
    let headers = [
        (header::CONTENT_TYPE, kind),
        (header::CACHE_CONTROL, "no-store"),
    ];
    (headers, body).into_response()
}

async fn asset(Path(name): Path<String>) -> Response {
    match &*name {
        "lampe.js" => file(JS, include_str!("../page/lampe.js")).await,
        "zimmer.js" => file(JS, include_str!("../page/zimmer.js")).await,
        "three.js" => file(JS, THREE).await,
        "lampe.css" => file("text/css", include_str!("../page/lampe.css")).await,
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

/// LEDs als Helligkeit 0..=1 (linear). Durch [`SHARE`] geteilt: Vorn liegen die
/// LEDs näher an der Haube, dort reicht weniger für dieselbe Helligkeit.
fn leds(v: &crate::State) -> Vec<[f64; 3]> {
    let step = f64::from(v.leds.step) / 31.0;
    (0..LEDS)
        .map(|i| v.leds.leds[i].map(|c| f64::from(c) / 255.0 * step / SHARE[i]))
        .collect()
}

async fn state(State(v): S) -> Json<Value> {
    let (beat, osc) = (v.beat(), v.osc());
    let s = v.lock();
    let o = &v.options;
    let lamp = s.lamp.as_ref();
    let show = lamp.map(|l| l.show(beat, osc));
    let plan = lamp.and_then(|l| l.memory().plan.as_ref());
    let wait = match show {
        Some(Show::Unpaired { waiting, .. }) => Some(waiting),
        _ => None,
    };
    let code = s.radio.code();
    let link = |base: &str| format!("{base}/#lampe={}", code.as_str());
    Json(json!({
        "leds": leds(&s),
        "place": PLACE,
        "power": lamp.is_some(),
        "wlan": s.wlan,
        "heat": s.heat,
        "shows": show.as_ref().map_or("stromlos", Show::code),
        "text": if lamp.is_some() { &s.shown } else { "ohne Strom" },
        "milliamps": s.leds.milliamps().round(),
        "clock": lamp.and_then(|l| l.clock(osc)),
        // Weltzeit der Probe, auch wenn die Lampe sie nicht kennt
        "time": o.bench.as_ref().map(|t| json!({ "now": osc, "speed": t.speed() })),
        "app_code": o.bench.as_ref().and_then(|b| b.app_code()),
        "paired": lamp.map_or(s.saved.key.is_some(), |l| l.memory().key.is_some()),
        "waiting": wait,
        "wait_minutes": PAIR_WAIT_S / 60.0,
        "code": code.grouped(),
        "link": link(&o.cassetto),
        "qr": wait.map(|_| qr(&link(o.qr.as_deref().unwrap_or(&o.cassetto)))),
        "plan": plan,
        "heard": s.heard.map(|t| t.elapsed().as_secs()),
        "trouble": s.trouble,
        "log": s.log,
    }))
}

/// QR-Code als Pfad für `<path d>` und Kantenlänge
fn qr(text: &str) -> Option<Value> {
    let code = qrcode::QrCode::new(text.as_bytes()).ok()?;
    let n = code.width();
    let dark = code.to_colors();
    let path: String = (0..n * n)
        .filter(|i| dark[*i] == qrcode::Color::Dark)
        .map(|i| format!("M{} {}h1v1h-1z", i % n, i / n))
        .collect();
    Some(json!({ "size": n, "path": path }))
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Act {
    Wlan(bool),
    Power(bool),
    Heat(Heat),
    Reset,
    /// Zeitraffer
    Speed(f64),
    /// vor auf diese Weltzeit
    Jump(f64),
}

/// Nur JSON: Eine fremde Seite darf das ohne Erlaubnis nicht schicken.
async fn act(State(v): S, Json(a): Json<Act>) -> StatusCode {
    match a {
        Act::Wlan(on) => v.set_wlan(on),
        Act::Power(on) => v.set_power(on),
        Act::Heat(h) => v.set_heat(h),
        Act::Reset => v.reset(),
        Act::Speed(x) if (0.1..=3600.0).contains(&x) => {
            if let Some(t) = &v.options.bench {
                t.set(None, x);
            }
        }
        // nur vorwärts, wie im echten Leben
        Act::Jump(to) if to > v.osc() && to < v.osc() + 7.0 * 86400.0 => {
            if let Some(t) = &v.options.bench {
                t.set(Some(to), t.speed());
                v.lock().hurry = true;
            }
        }
        Act::Speed(_) | Act::Jump(_) => return StatusCode::BAD_REQUEST,
    }
    StatusCode::NO_CONTENT
}
