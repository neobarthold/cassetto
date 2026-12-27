//! Gespräch mit dem Cassetto: eine Frage, eine Antwort, neue Verbindung. Worüber
//! gesprochen wird, steht in [`cassetto_light::radio`].

use core::net::Ipv4Addr;
use core::sync::atomic::Ordering;

use alloc::string::String;

use cassetto_light::http::{self, Answer, Reader};
use cassetto_light::lamp::Memory;
use cassetto_light::link::{Code, Report};
use cassetto_light::radio::{Heard, Radio};
use embassy_futures::select::{Either, select};
use embassy_net::dns::DnsQueryType;
use embassy_net::tcp::TcpSocket;
use embassy_net::{IpAddress, Stack};
use embassy_time::{Duration, Instant, Timer, with_timeout};

#[cfg(not(feature = "wlan"))]
use crate::emulator::random;
use crate::flash::Disk;
#[cfg(feature = "wlan")]
use crate::wlan::random;
use crate::{HEARD, HURRY, RESET, SharedLamp, TALKED, seconds};

/// Ein neuer Plan wird höchstens so oft gespeichert: Wer in der Eltern-App am
/// Regler zieht, schickt viele. Der Schlüssel wird immer sofort gespeichert.
const SAVE_EVERY: Duration = Duration::from_secs(10);
/// Der Cassetto wartet selbst bis zu 25 s, bevor er antwortet.
const ANSWER_WITHIN: Duration = Duration::from_secs(40);

pub struct Talk {
    stack: Stack<'static>,
    shared: &'static SharedLamp,
    radio: Radio,
    disk: Disk,
    /// zuletzt gespeichert, und wann
    saved: Memory,
    saved_at: Option<Instant>,
    /// Name oder Adresse des Cassetto, mit Port, falls nicht 80
    host: String,
    /// letzte Adresse, unter der er geantwortet hat; `sure`: zuletzt noch
    address: Option<Ipv4Addr>,
    sure: bool,
    trouble: Option<&'static str>,
}

impl Talk {
    pub fn new(
        stack: Stack<'static>,
        shared: &'static SharedLamp,
        disk: Disk,
        saved: Memory,
        code: Code,
        host: String,
    ) -> Self {
        Self {
            stack,
            shared,
            radio: Radio::new(code),
            disk,
            saved,
            saved_at: None,
            host,
            address: None,
            sure: false,
            trouble: None,
        }
    }

    pub async fn run(mut self) -> ! {
        loop {
            TALKED.store(seconds() as u32, Ordering::Relaxed);
            if RESET.swap(false, Ordering::Relaxed) {
                self.reset().await;
            }
            // Eine Störung oder die Taste bricht die laufende Frage ab.
            let round = select(self.round(), HURRY.wait()).await;
            self.save().await;
            if let Either::First(pause) = round {
                select(Timer::after_secs(pause.into()), HURRY.wait()).await;
            }
        }
    }

    /// Taste lange gedrückt: Schlüssel und Plan löschen, neu koppeln
    async fn reset(&mut self) {
        log::info!("Zurückgesetzt");
        self.shared.lock().await.lamp.reset(seconds());
        self.radio.reset();
        self.save().await;
    }

    /// Eine Frage und was daraus folgt. Zurück kommen die Sekunden bis zur
    /// nächsten.
    async fn round(&mut self) -> u32 {
        if with_timeout(Duration::from_secs(20), self.stack.wait_config_up())
            .await
            .is_err()
        {
            self.note(Some("kein WLAN"));
            return 1;
        }
        let request = {
            let s = self.shared.lock().await;
            let now = seconds();
            let report = Report {
                version: env!("CARGO_PKG_VERSION").into(),
                shows: s.lamp.show(now, now).code().into(),
                temperature: s.temperatures.0,
            };
            self.radio.ask(&s.lamp, random(), report, now, now)
        };
        // fünf Minuten lang hat sie niemand hinzugefügt
        let Some(request) = request else { return 1 };
        let bytes = http::request(&self.host, &self.radio.code().lamp(), &request);
        let answer = with_timeout(ANSWER_WITHIN, self.send(&bytes))
            .await
            .unwrap_or(Err("keine Antwort"));
        self.sure = answer.is_ok();
        if self.sure {
            HEARD.store(seconds() as u32, Ordering::Relaxed);
        }

        let (heard, pause) = {
            let mut s = self.shared.lock().await;
            let now = seconds();
            let heard = answer.map(|a| {
                self.radio
                    .hear(&mut s.lamp, a.status, &a.mac, &a.body, now, now)
            });
            let clock = s.lamp.clock(now).is_some();
            (heard, self.radio.pause(heard.ok(), clock))
        };
        self.note(match heard {
            Err(e) | Ok(Heard::Ignored(e)) => Some(e),
            Ok(Heard::Unknown) => Some("Cassetto kennt diese Lampe noch nicht"),
            Ok(_) => None,
        });
        match heard {
            Ok(Heard::Paired) => log::info!("Gekoppelt"),
            Ok(Heard::Plan(n)) => log::info!("Plan {n}"),
            Ok(Heard::Refused(r)) => log::warn!("Plan abgelehnt: {r:?}"),
            Ok(Heard::Forgotten) => log::info!("Entfernt"),
            _ => {}
        }
        pause
    }

    async fn send(&mut self, request: &[u8]) -> Result<Answer, &'static str> {
        let (address, port) = self.find().await?;
        let (mut rx, mut tx) = ([0; 2048], [0; 2048]);
        let mut socket = TcpSocket::new(self.stack, &mut rx, &mut tx);
        // merkt auch während des Wartens, dass der Cassetto weg ist
        socket.set_timeout(Some(Duration::from_secs(15)));
        socket.set_keep_alive(Some(Duration::from_secs(5)));
        socket
            .connect((address, port))
            .await
            .map_err(|_| "Cassetto nicht erreichbar")?;
        self.address = Some(address);
        let mut rest = request;
        while !rest.is_empty() {
            match socket.write(rest).await {
                Ok(n) if n > 0 => rest = &rest[n..],
                _ => return Err("Verbindung abgerissen"),
            }
        }
        let mut reader = Reader::default();
        let mut chunk = [0; 512];
        loop {
            match socket.read(&mut chunk).await {
                Ok(n) if n > 0 => {
                    if let Some(answer) = reader.push(&chunk[..n])? {
                        return Ok(answer);
                    }
                }
                _ => return Err("Antwort abgerissen"),
            }
        }
    }

    /// Adresse des Cassetto. Der Name wird nur gesucht, wenn die letzte Frage
    /// nicht geklappt hat: Er kann eine neue Adresse bekommen haben.
    async fn find(&self) -> Result<(Ipv4Addr, u16), &'static str> {
        let (name, port) = match self.host.rsplit_once(':') {
            Some((name, port)) => (name, port.parse().map_err(|_| "Adresse falsch")?),
            None => (self.host.as_str(), 80),
        };
        if let Ok(address) = name.parse() {
            return Ok((address, port));
        }
        if let Some(address) = self.address.filter(|_| self.sure) {
            return Ok((address, port));
        }
        let query = self.stack.dns_query(name, DnsQueryType::A);
        let found = with_timeout(Duration::from_secs(5), query).await;
        let found = found.ok().and_then(Result::ok).and_then(|found| {
            found.iter().find_map(|a| match a {
                IpAddress::Ipv4(a) => Some(*a),
                #[allow(unreachable_patterns)]
                _ => None,
            })
        });
        found
            .or(self.address)
            .map(|address| (address, port))
            .ok_or("Cassetto im WLAN nicht gefunden")
    }

    /// Speichern, was sich geändert hat
    async fn save(&mut self) {
        let memory = self.shared.lock().await.lamp.memory().clone();
        let due = memory.key != self.saved.key
            || memory.revision < self.saved.revision
            || self.saved_at.is_none_or(|t| t.elapsed() >= SAVE_EVERY);
        if memory != self.saved && due && self.disk.save(&memory) {
            self.saved = memory;
            self.saved_at = Some(Instant::now());
        }
    }

    /// Nur Änderungen kommen ins Protokoll.
    fn note(&mut self, trouble: Option<&'static str>) {
        if trouble != self.trouble {
            log::info!("Funk: {}", trouble.unwrap_or("Cassetto antwortet"));
            self.trouble = trouble;
        }
    }
}
