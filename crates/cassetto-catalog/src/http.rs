//! Kleine HTTP-Schnittstelle, damit der Spotify-Anbieter gegen gespeicherte
//! Antworten getestet werden kann ([`Http`]). Im Betrieb: [`UreqHttp`]
//! (ureq + rustls, wie der Updater).

use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpResponse {
    pub status: u16,
    /// `Retry-After` in Sekunden (bei 429)
    pub retry_after: Option<u64>,
    pub body: Vec<u8>,
}

/// Fehler auf Transportebene (kein Netz, DNS, Zeitlimit) oder Antwort
/// größer als erlaubt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetError {
    pub message: String,
    /// Antwort größer als `limit` (kein Netzproblem: ein neuer Versuch
    /// bringt dasselbe)
    pub too_large: bool,
}

impl NetError {
    /// kein Netz, DNS, Zeitlimit
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            too_large: false,
        }
    }

    /// Antwort größer als erlaubt
    pub fn too_large(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            too_large: true,
        }
    }
}

pub trait Http: Send + Sync {
    /// GET mit optionalem Bearer-Token
    fn get(&self, url: &str, bearer: Option<&str>, limit: u64) -> Result<HttpResponse, NetError>;
    /// POST `application/x-www-form-urlencoded` mit Basic-Anmeldung
    fn post_form(&self, url: &str, basic: &str, body: &str) -> Result<HttpResponse, NetError>;
    /// GET einer Bilddatei (Cover, Künstlerbild) ohne Anmeldung und ohne
    /// Weiterleitungen: Der Aufrufer hat den Host geprüft, eine Weiterleitung
    /// käme als 3xx zurück statt zu einem anderen Host zu führen.
    fn get_image(&self, url: &str, limit: u64) -> Result<HttpResponse, NetError> {
        self.get(url, None, limit)
    }
}

pub struct UreqHttp {
    agent: ureq::Agent,
    /// wie `agent`, folgt aber keiner Weiterleitung (Bilder)
    images: ureq::Agent,
}

fn agent(max_redirects: u32) -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .user_agent("cassetto")
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_per_read(Some(Duration::from_secs(20)))
        .timeout_global(Some(Duration::from_secs(60)))
        .redirect_auth_headers(ureq::config::RedirectAuthHeaders::Never)
        .max_redirects(max_redirects)
        .build()
        .into()
}

impl Default for UreqHttp {
    fn default() -> Self {
        Self {
            agent: agent(10),
            // 0: keine Weiterleitung, die 3xx-Antwort kommt zurück
            images: agent(0),
        }
    }
}

fn net(e: ureq::Error) -> NetError {
    match e {
        ureq::Error::BodyExceedsLimit(n) => {
            NetError::too_large(format!("Antwort größer als {n} Bytes"))
        }
        e => NetError::new(e.to_string()),
    }
}

fn read(mut resp: ureq::http::Response<ureq::Body>, limit: u64) -> Result<HttpResponse, NetError> {
    let status = resp.status().as_u16();
    let retry_after = resp
        .headers()
        .get("retry-after")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.trim().parse().ok());
    let body = resp
        .body_mut()
        .with_config()
        .limit(limit)
        .read_to_vec()
        .map_err(net)?;
    Ok(HttpResponse {
        status,
        retry_after,
        body,
    })
}

impl Http for UreqHttp {
    fn get(&self, url: &str, bearer: Option<&str>, limit: u64) -> Result<HttpResponse, NetError> {
        let mut req = self.agent.get(url);
        if let Some(t) = bearer {
            req = req.header("Authorization", format!("Bearer {t}"));
        }
        read(req.call().map_err(net)?, limit)
    }

    fn get_image(&self, url: &str, limit: u64) -> Result<HttpResponse, NetError> {
        read(self.images.get(url).call().map_err(net)?, limit)
    }

    fn post_form(&self, url: &str, basic: &str, body: &str) -> Result<HttpResponse, NetError> {
        let resp = self
            .agent
            .post(url)
            .header("Authorization", format!("Basic {basic}"))
            .content_type("application/x-www-form-urlencoded")
            .send(body)
            .map_err(net)?;
        read(resp, 64 * 1024)
    }
}

/// Prozentkodierung für Abfrageparameter (RFC 3986, nicht reservierte
/// Zeichen bleiben).
pub fn encode_query(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Base64 (Standardalphabet, mit Auffüllung) für die Basic-Anmeldung.
pub fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            T[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            T[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Kleiner HTTP-Server auf 127.0.0.1: `/weiter` leitet auf `/ziel` um,
    /// `/ziel` antwortet `ok`, `/gross` mit 64 Bytes. Jede Verbindung eine
    /// Anfrage (`Connection: close`).
    fn local_server(requests: usize) -> (String, std::thread::JoinHandle<Vec<String>>) {
        use std::io::{BufRead, BufReader, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://127.0.0.1:{}", l.local_addr().unwrap().port());
        let t = std::thread::spawn(move || {
            let mut seen = Vec::new();
            for stream in l.incoming().take(requests) {
                let mut stream = stream.unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                let path = line.split_whitespace().nth(1).unwrap_or("").to_owned();
                loop {
                    let mut h = String::new();
                    if reader.read_line(&mut h).unwrap() == 0 || h == "\r\n" {
                        break;
                    }
                }
                let resp = match path.as_str() {
                    "/weiter" => "HTTP/1.1 302 Found\r\nLocation: /ziel\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_owned(),
                    "/gross" => format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: 64\r\nConnection: close\r\n\r\n{}",
                        "x".repeat(64)
                    ),
                    _ => "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok".to_owned(),
                };
                stream.write_all(resp.as_bytes()).unwrap();
                seen.push(path);
            }
            seen
        });
        (base, t)
    }

    #[test]
    fn images_never_follow_redirects_and_report_too_large() {
        let (base, server) = local_server(4);
        let http = UreqHttp::default();
        // Bild: Weiterleitung kommt als 302 zurück, kein zweiter Abruf
        let r = http.get_image(&format!("{base}/weiter"), 1024).unwrap();
        assert_eq!(r.status, 302);
        // zu groß: eigener Fehler, kein Netzproblem
        let e = http.get_image(&format!("{base}/gross"), 16).unwrap_err();
        assert!(e.too_large, "{e:?}");
        // gewöhnliche Abfragen folgen weiter
        let r = http.get(&format!("{base}/weiter"), None, 1024).unwrap();
        assert_eq!((r.status, r.body.as_slice()), (200, &b"ok"[..]));
        assert_eq!(
            server.join().unwrap(),
            ["/weiter", "/gross", "/weiter", "/ziel"]
        );
        assert!(!NetError::new("dns").too_large);
    }

    #[test]
    fn query_encoding() {
        assert_eq!(
            encode_query("Die drei ??? Kids"),
            "Die%20drei%20%3F%3F%3F%20Kids"
        );
        assert_eq!(encode_query("Blümchen"), "Bl%C3%BCmchen");
        assert_eq!(encode_query("a-b_c.d~"), "a-b_c.d~");
    }

    #[test]
    fn base64_matches_rfc4648() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64(b"id:secret"), "aWQ6c2VjcmV0");
    }
}
