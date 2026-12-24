//! HTTP-Annahme der Eltern-App mit Grenzen. `axum::serve` hat keine: Ein
//! Gerät im WLAN, das Verbindungen öffnet und nichts (oder sehr langsam)
//! schickt, könnte sonst beliebig viele offen halten und die App für alle
//! blockieren (Arbeitsspeicher des Pi 3: 1 GB).
//!
//! - Kopfzeilen einer Anfrage müssen in [`Limits::header_timeout`] da sein
//! - kein Keep-Alive: eine Anfrage je Verbindung, der Server schließt nach
//!   der Antwort (`Connection: close`). hyper behandelt das Kopfzeilen-Limit
//!   sonst auch als Leerlauf-Limit und schlösse ruhende Verbindungen, während
//!   der Browser (Safari) gerade die nächste Anfrage darauf schickt: „nicht
//!   erreichbar“. Im Heimnetz ohne TLS kostet eine neue Verbindung kaum etwas
//! - je Adresse höchstens [`Limits::per_peer`] Verbindungen gleichzeitig,
//!   insgesamt [`Limits::total`]; darüber wird die neue Verbindung sofort
//!   geschlossen (ein Browser braucht ≤ 6)
//! - jede Verbindung lebt höchstens [`Limits::lifetime`]; danach wird eine
//!   laufende Anfrage noch beantwortet (bis [`Limits::grace`]), dann ist
//!   Schluss, auch für eine, die ihren Rumpf tröpfelnd schickt. Der Browser
//!   baut einfach neu auf
//! - Rumpf höchstens [`BODY_LIMIT`] (siehe `api::router`)

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::extract::ConnectInfo;
use hyper::body::Incoming;
use hyper_util::rt::{TokioIo, TokioTimer};
use tokio::net::TcpListener;
use tokio::sync::Semaphore;
use tower::ServiceExt;

/// Größter Anfrage-Rumpf (JSON der App: Reihenfolge, Import-Auswahl; weit
/// darunter)
pub const BODY_LIMIT: usize = 256 * 1024;

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub header_timeout: Duration,
    pub lifetime: Duration,
    pub grace: Duration,
    pub total: usize,
    pub per_peer: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            header_timeout: Duration::from_secs(10),
            lifetime: Duration::from_secs(5 * 60),
            grace: Duration::from_secs(30),
            total: 64,
            per_peer: 16,
        }
    }
}

/// Offene Verbindungen je Adresse; der Wächter zählt beim Fallenlassen herunter.
#[derive(Default, Clone)]
struct Peers(Arc<Mutex<HashMap<IpAddr, usize>>>);

struct PeerGuard {
    peers: Peers,
    ip: IpAddr,
}

impl Peers {
    fn enter(&self, ip: IpAddr, max: usize) -> Option<PeerGuard> {
        let mut map = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let n = map.entry(ip).or_insert(0);
        if *n >= max {
            return None;
        }
        *n += 1;
        Some(PeerGuard {
            peers: self.clone(),
            ip,
        })
    }

    #[cfg(test)]
    fn open(&self) -> usize {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .sum()
    }
}

impl Drop for PeerGuard {
    fn drop(&mut self) {
        let mut map = self.peers.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(n) = map.get_mut(&self.ip) {
            *n -= 1;
            if *n == 0 {
                map.remove(&self.ip);
            }
        }
    }
}

/// Höchstens eine Warnung je Minute, wenn Grenzen greifen
fn warn_limited(last: &AtomicU64, msg: &str) {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let prev = last.load(Ordering::Relaxed);
    if now >= prev + 60
        && last
            .compare_exchange(prev, now, Ordering::Relaxed, Ordering::Relaxed)
            .is_ok()
    {
        log::warn!("Eltern-App: {msg}");
    }
}

/// Verbindungen annehmen, bis der Listener scheitert (läuft sonst endlos).
pub async fn serve(listener: TcpListener, router: Router, limits: Limits) {
    serve_inner(listener, router, limits, Peers::default()).await
}

async fn serve_inner(listener: TcpListener, router: Router, limits: Limits, peers: Peers) {
    let total = Arc::new(Semaphore::new(limits.total));
    let warned = Arc::new(AtomicU64::new(0));
    loop {
        let (stream, addr) = match listener.accept().await {
            Ok(c) => c,
            Err(e) => {
                // z. B. keine Dateideskriptoren mehr: kurz warten statt kreiseln
                warn_limited(&warned, &format!("Verbindung nicht angenommen: {e}"));
                tokio::time::sleep(Duration::from_millis(200)).await;
                continue;
            }
        };
        let Ok(permit) = total.clone().try_acquire_owned() else {
            warn_limited(&warned, "zu viele Verbindungen, neue abgewiesen");
            continue;
        };
        let Some(guard) = peers.enter(addr.ip().to_canonical(), limits.per_peer) else {
            warn_limited(
                &warned,
                &format!("zu viele Verbindungen von {}, neue abgewiesen", addr.ip()),
            );
            continue;
        };
        let router = router.clone();
        tokio::spawn(async move {
            let _permit = permit;
            let _guard = guard;
            let svc = hyper::service::service_fn(move |mut req: hyper::Request<Incoming>| {
                // wie `into_make_service_with_connect_info`: Adresse für den
                // Hotspot-Check der Einrichtungsseite
                req.extensions_mut().insert(ConnectInfo::<SocketAddr>(addr));
                router.clone().oneshot(req)
            });
            let conn = hyper::server::conn::http1::Builder::new()
                .keep_alive(false)
                .timer(TokioTimer::new())
                .header_read_timeout(limits.header_timeout)
                .serve_connection(TokioIo::new(stream), svc);
            let mut conn = std::pin::pin!(conn);
            let done = tokio::select! {
                r = conn.as_mut() => Some(r),
                () = tokio::time::sleep(limits.lifetime) => None,
            };
            let r = match done {
                Some(r) => r,
                None => {
                    // laufende Anfrage noch beantworten, keine neue annehmen
                    conn.as_mut().graceful_shutdown();
                    match tokio::time::timeout(limits.grace, conn).await {
                        Ok(r) => r,
                        Err(_) => {
                            log::debug!("Eltern-App: Verbindung {addr} nach Höchstdauer getrennt");
                            Ok(())
                        }
                    }
                }
            };
            if let Err(e) = r {
                log::debug!("Eltern-App: Verbindung {addr}: {e}");
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::routing::get;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpStream;

    async fn start(limits: Limits) -> (SocketAddr, Peers) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let router = Router::new()
            .route(
                "/",
                get(|ConnectInfo(a): ConnectInfo<SocketAddr>| async move { a.ip().to_string() }),
            )
            .route("/echo", axum::routing::post(|b: String| async move { b }));
        let peers = Peers::default();
        tokio::spawn(serve_inner(listener, router, limits, peers.clone()));
        (addr, peers)
    }

    /// Liest, bis der Server schließt (oder `wait` abläuft): Antwort-Text
    async fn read_all(s: &mut TcpStream, wait: Duration) -> Option<String> {
        let mut buf = Vec::new();
        tokio::time::timeout(wait, s.read_to_end(&mut buf))
            .await
            .ok()?
            .ok()?;
        Some(String::from_utf8_lossy(&buf).into_owned())
    }

    async fn get_once(addr: SocketAddr) -> String {
        let mut s = TcpStream::connect(addr).await.unwrap();
        s.write_all(b"GET / HTTP/1.1\r\nHost: cassetto\r\nConnection: close\r\n\r\n")
            .await
            .unwrap();
        read_all(&mut s, Duration::from_secs(5)).await.unwrap()
    }

    #[tokio::test]
    async fn answers_and_passes_peer_address() {
        let (addr, _) = start(Limits::default()).await;
        let r = get_once(addr).await;
        assert!(r.starts_with("HTTP/1.1 200"), "{r}");
        assert!(r.ends_with("127.0.0.1"), "{r}");
    }

    #[tokio::test]
    async fn silent_connection_is_closed_after_header_timeout() {
        let limits = Limits {
            header_timeout: Duration::from_millis(300),
            ..Limits::default()
        };
        let (addr, peers) = start(limits).await;
        let mut s = TcpStream::connect(addr).await.unwrap();
        // nur ein halber Anfang, dann nichts mehr
        s.write_all(b"GET / HT").await.unwrap();
        let closed = read_all(&mut s, Duration::from_secs(3)).await;
        assert!(
            closed.is_some(),
            "Server hat die Verbindung nicht geschlossen"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(peers.open(), 0);
    }

    #[tokio::test]
    async fn per_peer_limit_rejects_extra_connections_and_recovers() {
        let limits = Limits {
            per_peer: 2,
            ..Limits::default()
        };
        let (addr, peers) = start(limits).await;
        let a = TcpStream::connect(addr).await.unwrap();
        let b = TcpStream::connect(addr).await.unwrap();
        // warten, bis beide angenommen sind
        for _ in 0..50 {
            if peers.open() == 2 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(peers.open(), 2);
        // dritte wird sofort geschlossen, ohne Antwort
        let mut c = TcpStream::connect(addr).await.unwrap();
        let _ = c
            .write_all(b"GET / HTTP/1.1\r\nHost: cassetto\r\n\r\n")
            .await;
        let r = read_all(&mut c, Duration::from_secs(3)).await;
        assert_eq!(r.as_deref().unwrap_or(""), "");
        // nach dem Schließen der ersten beiden geht es wieder
        drop((a, b));
        for _ in 0..100 {
            if peers.open() == 0 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert!(get_once(addr).await.starts_with("HTTP/1.1 200"));
    }

    #[tokio::test]
    async fn lifetime_ends_dribbling_connection() {
        let limits = Limits {
            lifetime: Duration::from_millis(300),
            grace: Duration::from_millis(300),
            ..Limits::default()
        };
        let (addr, peers) = start(limits).await;
        let mut s = TcpStream::connect(addr).await.unwrap();
        let t0 = std::time::Instant::now();
        // Kopfzeilen vollständig, der Rumpf (100 Bytes) kommt nie ganz
        s.write_all(b"POST /echo HTTP/1.1\r\nHost: cassetto\r\nContent-Length: 100\r\n\r\nab")
            .await
            .unwrap();
        let r = read_all(&mut s, Duration::from_secs(3)).await.unwrap();
        assert!(
            t0.elapsed() >= Duration::from_millis(550),
            "{:?}",
            t0.elapsed()
        );
        assert!(!r.contains("200 OK"), "{r}");
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(peers.open(), 0);
    }

    #[tokio::test]
    async fn one_request_per_connection() {
        let (addr, _) = start(Limits::default()).await;
        let mut s = TcpStream::connect(addr).await.unwrap();
        // ohne „Connection: close“: Server schließt trotzdem nach der Antwort
        s.write_all(b"GET / HTTP/1.1\r\nHost: cassetto\r\n\r\n")
            .await
            .unwrap();
        let r = read_all(&mut s, Duration::from_secs(2)).await.unwrap();
        assert!(r.starts_with("HTTP/1.1 200"), "{r}");
        assert!(r.to_ascii_lowercase().contains("connection: close"), "{r}");
    }
}
