//! Eingebaute Oberfläche (`assets/`): kein Build-Schritt, kein Node. Die
//! Dateien stecken per `include_bytes!` in der Programmdatei; Schriften
//! (Nunito, Inter, SIL OFL 1.1) liegen bei, damit die App ohne Internet
//! genauso aussieht.

use axum::extract::Path;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};

const INDEX: &[u8] = include_bytes!("../assets/index.html");
/// Einrichtungsseite im Hotspot (Phase 4)
const SETUP: &[u8] = include_bytes!("../assets/setup.html");
const FILES: &[(&str, &str, &[u8])] = &[
    (
        "app.js",
        "text/javascript; charset=utf-8",
        include_bytes!("../assets/app.js"),
    ),
    (
        "setup.js",
        "text/javascript; charset=utf-8",
        include_bytes!("../assets/setup.js"),
    ),
    (
        "app.css",
        "text/css; charset=utf-8",
        include_bytes!("../assets/app.css"),
    ),
    (
        "manifest.webmanifest",
        "application/manifest+json",
        include_bytes!("../assets/manifest.webmanifest"),
    ),
    ("icon-192.png", "image/png", ICON_192),
    ("icon-512.png", "image/png", ICON_512),
    ("apple-touch-icon.png", "image/png", TOUCH_ICON),
];
/// App-Symbol (lila „m“) für Home-Bildschirm, Manifest und Browser-Tab
const ICON_192: &[u8] = include_bytes!("../assets/icon-192.png");
const ICON_512: &[u8] = include_bytes!("../assets/icon-512.png");
/// 180 px: Größe, die iOS für den Home-Bildschirm nimmt
const TOUCH_ICON: &[u8] = include_bytes!("../assets/apple-touch-icon.png");
const FONTS: &[(&str, &[u8])] = &[
    (
        "Nunito-latin.woff2",
        include_bytes!("../assets/fonts/Nunito-latin.woff2"),
    ),
    (
        "Inter-latin.woff2",
        include_bytes!("../assets/fonts/Inter-latin.woff2"),
    ),
];

/// Seite selbst: nie aus dem Cache (neue Version nach einem Update).
const CSP: &str = "default-src 'self'; img-src 'self' https://i.scdn.co data:; style-src 'self' 'unsafe-inline'; script-src 'self'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'";

pub async fn index() -> Response {
    (
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache"),
            (header::CONTENT_SECURITY_POLICY, CSP),
        ],
        INDEX,
    )
        .into_response()
}

pub async fn setup() -> Response {
    (
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
            (header::CONTENT_SECURITY_POLICY, CSP),
        ],
        SETUP,
    )
        .into_response()
}

pub async fn asset(Path(file): Path<String>) -> Response {
    match FILES.iter().find(|(n, _, _)| *n == file) {
        Some((_, ct, body)) => (
            [
                (header::CONTENT_TYPE, *ct),
                (header::CACHE_CONTROL, "no-cache"),
            ],
            *body,
        )
            .into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

pub async fn font(Path(file): Path<String>) -> Response {
    match FONTS.iter().find(|(n, _)| *n == file) {
        Some((_, body)) => (
            [
                (header::CONTENT_TYPE, "font/woff2"),
                (header::CACHE_CONTROL, "max-age=31536000, immutable"),
            ],
            *body,
        )
            .into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// iOS fragt das Symbol manchmal direkt unter `/apple-touch-icon.png` (bzw.
/// `-precomposed`) ab, ohne die Seite zu lesen, etwa beim Teilen-Menü.
pub async fn touch_icon() -> Response {
    (
        [
            (header::CONTENT_TYPE, "image/png"),
            (header::CACHE_CONTROL, "max-age=86400"),
        ],
        TOUCH_ICON,
    )
        .into_response()
}
