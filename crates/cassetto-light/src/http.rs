//! Kleinstes HTTP für die Lampe: eine Frage, eine Antwort, Verbindung zu. Den Weg
//! durchs Netz macht, wer es benutzt (Funkchip oder virtuelle Lampe).

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::link::{LAMP_HEADER, MAC_HEADER};
use crate::radio::Request;

/// Längere Antworten nimmt die Lampe nicht an. Ein Plan passt damit immer in den
/// Speicher ([`crate::store`]).
pub const ANSWER_MAX: usize = 7 * 1024;
const HEAD_MAX: usize = 2 * 1024;
const TOO_LONG: &str = "Antwort zu lang";
const BROKEN: &str = "Antwort unlesbar";

/// Fertige Anfrage. `host` wie in der Adresse, mit Port, falls nicht 80; `lamp`
/// ist die Kennung.
pub fn request(host: &str, lamp: &str, q: &Request) -> Vec<u8> {
    let mac = q.mac.as_ref();
    let mac = mac.map_or(String::new(), |m| format!("{MAC_HEADER}: {m}\r\n"));
    // `origin`: wie jede schreibende Anfrage an die Eltern-App
    format!(
        "POST {} HTTP/1.1\r\nhost: {host}\r\norigin: http://{host}\r\n\
         user-agent: cassetto-nachtlicht\r\ncontent-type: application/json\r\n\
         content-length: {}\r\nconnection: close\r\n{LAMP_HEADER}: {lamp}\r\n{mac}\r\n{}",
        q.path,
        q.body.len(),
        q.body
    )
    .into_bytes()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub status: u16,
    /// Unterschrift; leer: keine
    pub mac: String,
    pub body: Vec<u8>,
}

/// Setzt die Antwort aus den gelesenen Stücken zusammen.
#[derive(Default)]
pub struct Reader {
    /// erst der Kopf, danach nur noch der Inhalt
    buf: Vec<u8>,
    /// Status, Unterschrift, Länge des Inhalts
    head: Option<(u16, String, usize)>,
}

impl Reader {
    /// `Some`: fertig. Danach nicht mehr aufrufen.
    pub fn push(&mut self, bytes: &[u8]) -> Result<Option<Answer>, &'static str> {
        self.buf.extend_from_slice(bytes);
        if self.head.is_none() {
            let end = self.buf.windows(4).position(|w| w == b"\r\n\r\n");
            if end.unwrap_or(self.buf.len()) > HEAD_MAX {
                return Err(TOO_LONG);
            }
            let Some(end) = end else { return Ok(None) };
            self.head = Some(head(&self.buf[..end])?);
            self.buf.drain(..end + 4);
        }
        let Some((status, mac, length)) = &mut self.head else {
            return Err(BROKEN);
        };
        if self.buf.len() < *length {
            return Ok(None);
        }
        self.buf.truncate(*length);
        Ok(Some(Answer {
            status: *status,
            mac: core::mem::take(mac),
            body: core::mem::take(&mut self.buf),
        }))
    }
}

fn head(bytes: &[u8]) -> Result<(u16, String, usize), &'static str> {
    let text = core::str::from_utf8(bytes).map_err(|_| BROKEN)?;
    let mut lines = text.split("\r\n");
    let status = lines
        .next()
        .and_then(|l| l.strip_prefix("HTTP/1."))
        .and_then(|l| l.split(' ').nth(1))
        .and_then(|s| s.parse().ok())
        .ok_or(BROKEN)?;
    let (mut mac, mut length) = (String::new(), None);
    for line in lines {
        let (name, value) = line.split_once(':').ok_or(BROKEN)?;
        let value = value.trim();
        if name.eq_ignore_ascii_case(MAC_HEADER) {
            mac = value.to_string();
        } else if name.eq_ignore_ascii_case("content-length") {
            length = Some(value.parse::<usize>().map_err(|_| BROKEN)?);
        }
    }
    // Der Cassetto nennt immer die Länge. Ohne sie ist es jemand anderes.
    let length = length.ok_or(BROKEN)?;
    if length > ANSWER_MAX {
        return Err(TOO_LONG);
    }
    Ok((status, mac, length))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(chunks: &[&[u8]]) -> Result<Option<Answer>, &'static str> {
        let mut r = Reader::default();
        for c in chunks {
            if let Some(a) = r.push(c)? {
                return Ok(Some(a));
            }
        }
        Ok(None)
    }

    #[test]
    fn asks_like_the_parents_app() {
        let mut q = Request {
            path: "/api/lamp/sync",
            mac: Some("ab12".into()),
            body: "{\"ä\":1}".into(),
        };
        let text = |q: &Request| String::from_utf8(request("cassetto.local", "l1", q)).unwrap();
        assert_eq!(
            text(&q),
            "POST /api/lamp/sync HTTP/1.1\r\nhost: cassetto.local\r\norigin: http://cassetto.local\r\n\
             user-agent: cassetto-nachtlicht\r\ncontent-type: application/json\r\n\
             content-length: 8\r\nconnection: close\r\nx-cassetto-lamp: l1\r\n\
             x-cassetto-mac: ab12\r\n\r\n{\"ä\":1}"
        );
        q.mac = None;
        assert!(text(&q).contains("x-cassetto-lamp: l1\r\n\r\n{"));
    }

    #[test]
    fn reads_an_answer_however_it_is_cut() {
        let whole = b"HTTP/1.1 200 OK\r\nX-Cassetto-Mac: ff\r\nContent-Length: 5\r\n\r\nhallo";
        let want = Answer {
            status: 200,
            mac: "ff".into(),
            body: b"hallo".to_vec(),
        };
        for cut in 0..=whole.len() {
            let (a, b) = whole.split_at(cut);
            assert_eq!(read(&[a, b]), Ok(Some(want.clone())), "{cut}");
        }
        let bytes: Vec<&[u8]> = whole.chunks(1).collect();
        assert_eq!(read(&bytes), Ok(Some(want)));
        // abgerissen: nie fertig
        assert_eq!(read(&[&whole[..whole.len() - 1]]), Ok(None));
        let empty = read(&[b"HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\n\r\n"]);
        assert_eq!(empty.unwrap().unwrap().status, 404);
    }

    #[test]
    fn strangers_and_floods_are_refused() {
        for bad in [
            &b"SSH-2.0-OpenSSH_9\r\n\r\n"[..],
            b"HTTP/1.1 abc\r\ncontent-length: 0\r\n\r\n",
            b"HTTP/1.1 200 OK\r\n\r\n",
            b"HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\n\r\n",
            b"HTTP/1.1 200 OK\r\ncontent-length: -1\r\n\r\n",
            b"HTTP/1.1 200 OK\r\nkaputt\r\n\r\n",
            b"HTTP/1.1 200 \xff\r\n\r\n",
        ] {
            assert_eq!(read(&[bad]), Err(BROKEN), "{bad:?}");
        }
        let long = format!(
            "HTTP/1.1 200 OK\r\ncontent-length: {}\r\n\r\n",
            ANSWER_MAX + 1
        );
        assert_eq!(read(&[long.as_bytes()]), Err(TOO_LONG));
        assert_eq!(read(&[&[b'a'; HEAD_MAX + 1]]), Err(TOO_LONG));
    }
}
