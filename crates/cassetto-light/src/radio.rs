//! Lampen-Seite des Funks: was sie fragt und wie sie die Antwort nimmt. Wer die
//! Nachrichten überträgt (WLAN, später Bluetooth), ist hier egal.
//!
//! [`Radio::ask`] liefert die nächste Frage, [`Radio::hear`] nimmt die Antwort.
//! Kommt keine, beim nächsten Mal einfach neu fragen.

use alloc::string::{String, ToString};

use crate::lamp::{Lamp, Refused, Show};
use crate::link::{Code, Hello, Key, Pair, Reply, Report, Sync, WAIT_MAX_S, Welcome, hex};

pub const HELLO_PATH: &str = "/api/lamp/hello";
pub const SYNC_PATH: &str = "/api/lamp/sync";
/// So oft meldet eine entfernte Lampe, dass sie alles vergessen hat
const BYE_TRIES: u8 = 5;

/// Eine Frage. Dazu gehört immer die Kennung ([`crate::link::LAMP_HEADER`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub path: &'static str,
    /// Unterschrift ([`crate::link::MAC_HEADER`])
    pub mac: Option<String>,
    pub body: String,
}

/// Was die Antwort bedeutet
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Heard {
    /// Der Cassetto kennt diese Lampe nicht (noch nicht hinzugefügt)
    Unknown,
    /// Cassetto kennt den Code. Gleich weiter fragen.
    Welcome,
    /// neu gekoppelt, der Schlüssel ist gespeichert
    Paired,
    NoChange,
    /// neuer Plan mit dieser Nummer
    Plan(u64),
    Refused(Refused),
    /// entfernt: alles gelöscht
    Forgotten,
    /// nicht vom Cassetto oder kaputt: ändert nichts
    Ignored(&'static str),
}

#[derive(Debug)]
enum Asked {
    Hello(Hello),
    Sync { nonce: String, key: Key },
    Bye,
}

pub struct Radio {
    code: Code,
    asked: Option<Asked>,
    /// neuer Schlüssel, bis der Cassetto damit geantwortet hat
    candidate: Option<(Key, Pair)>,
    /// Schlüssel gespeichert, der Cassetto weiß es aber noch nicht: bis zur
    /// nächsten Antwort weiter mitschicken, woraus er entstanden ist
    pairing: Option<Pair>,
    /// Der Cassetto kennt den Schlüssel nicht mehr (neu aufgesetzt oder noch
    /// einmal gekoppelt): als Nächstes mit dem Code versuchen. Der Schlüssel
    /// bleibt, bis der neue gilt.
    lost: bool,
    ticket: String,
    /// entfernt: mit diesem Schlüssel noch Bescheid geben
    bye: Option<(Key, u8)>,
    /// Fehlversuche in Folge
    fails: u32,
}

impl Radio {
    pub fn new(code: Code) -> Self {
        Self {
            code,
            asked: None,
            candidate: None,
            pairing: None,
            lost: false,
            ticket: String::new(),
            bye: None,
            fails: 0,
        }
    }

    pub fn code(&self) -> &Code {
        &self.code
    }

    /// Nächste Frage; `random` jedes Mal neu. `None`: Die Lampe ist nicht
    /// gekoppelt und wartet nicht mehr.
    pub fn ask(
        &mut self,
        lamp: &Lamp,
        random: [u8; 16],
        report: Report,
        beat: f64,
        osc: f64,
    ) -> Option<Request> {
        let nonce = hex(&random);
        if let Some((key, tries)) = &mut self.bye {
            if *tries > 0 {
                *tries -= 1;
                let key = key.clone();
                self.asked = Some(Asked::Bye);
                return Some(sync_request(
                    &key,
                    &Sync {
                        nonce,
                        ticket: self.ticket.clone(),
                        revision: 0,
                        wait: 0,
                        forgotten: true,
                        pair: None,
                        report,
                    },
                ));
            }
            self.bye = None;
        }
        let known = lamp.memory().key.clone().filter(|_| !self.lost);
        let (key, pair) = match self.candidate.clone() {
            Some((k, p)) => (Some(k), Some(p)),
            None => (known, self.pairing.clone()),
        };
        if let Some(key) = key {
            let request = sync_request(
                &key,
                &Sync {
                    nonce: nonce.clone(),
                    ticket: self.ticket.clone(),
                    revision: lamp.memory().revision,
                    // ohne sichere Uhrzeit nicht warten
                    wait: if lamp.clock(osc).is_some() {
                        WAIT_MAX_S
                    } else {
                        0
                    },
                    forgotten: false,
                    pair,
                    report,
                },
            );
            self.asked = Some(Asked::Sync { nonce, key });
            return Some(request);
        }
        if matches!(lamp.show(beat, osc), Show::Unpaired { waiting: false, .. }) {
            return None;
        }
        let hello = Hello {
            lamp: self.code.lamp(),
            nonce,
        };
        let body = to_json(&hello);
        self.asked = Some(Asked::Hello(hello));
        Some(Request {
            path: HELLO_PATH,
            mac: None,
            body,
        })
    }

    /// Antwort auf die letzte Frage: HTTP-Status, Unterschrift, Inhalt.
    pub fn hear(
        &mut self,
        lamp: &mut Lamp,
        status: u16,
        mac: &str,
        body: &[u8],
        beat: f64,
        osc: f64,
    ) -> Heard {
        match self.asked.take() {
            None => Heard::Ignored("keine Frage offen"),
            Some(Asked::Bye) => {
                // sonst später noch einmal
                if !matches!(status, 200 | 401 | 404) {
                    return Heard::Ignored("Fehler am Cassetto");
                }
                self.bye = None;
                self.ticket.clear();
                Heard::Forgotten
            }
            Some(Asked::Hello(hello)) => {
                self.lost = false;
                if status == 404 {
                    return Heard::Unknown;
                }
                match serde_json::from_slice::<Welcome>(body) {
                    Ok(w) if status == 200 && self.code.proof_is(&hello, &w) => {
                        let key = self.code.key(&hello, &w.nonce);
                        let pair = Pair {
                            lamp: hello.nonce,
                            cassetto: w.nonce,
                        };
                        self.candidate = Some((key, pair));
                        self.pairing = None;
                        self.ticket.clear();
                        Heard::Welcome
                    }
                    _ => Heard::Ignored("Cassetto kennt den Code nicht"),
                }
            }
            Some(Asked::Sync { nonce, key }) => {
                // Ohne gültige Unterschrift könnte es jeder im WLAN sein: Der
                // gespeicherte Plan läuft weiter.
                if status != 200 || !key.reply_is(&nonce, body, mac) {
                    self.lost = matches!(status, 401 | 404) && self.candidate.is_none();
                    self.candidate = None;
                    if self.lost {
                        self.pairing = None;
                    }
                    return Heard::Ignored(match status {
                        200 => "Unterschrift stimmt nicht",
                        401 | 404 => "Cassetto kennt den Schlüssel nicht",
                        _ => "Fehler am Cassetto",
                    });
                }
                let Ok(reply) = serde_json::from_slice::<Reply>(body) else {
                    return Heard::Ignored("unlesbar");
                };
                self.reply(lamp, key, reply, beat, osc)
            }
        }
    }

    fn reply(&mut self, lamp: &mut Lamp, key: Key, r: Reply, beat: f64, osc: f64) -> Heard {
        self.ticket = r.ticket;
        if r.forget {
            self.candidate = None;
            self.pairing = None;
            self.bye = Some((key, BYE_TRIES));
            lamp.forget(beat);
            return Heard::Forgotten;
        }
        self.pairing = self.candidate.take().map(|(_, p)| p);
        let paired = self.pairing.is_some();
        if paired {
            lamp.pair(key);
        }
        if let Some(now) = r.now.filter(|n| n.is_finite()) {
            lamp.hear_time(now, osc);
        }
        match r.plan {
            Some(p) => {
                let n = p.revision;
                match lamp.take(p) {
                    Ok(()) => Heard::Plan(n),
                    Err(e) => Heard::Refused(e),
                }
            }
            None if paired => Heard::Paired,
            None => Heard::NoChange,
        }
    }

    /// Sekunden bis zur nächsten Frage; `None`: keine Antwort bekommen.
    pub fn pause(&mut self, heard: Option<Heard>, clock_known: bool) -> u32 {
        let failed = matches!(heard, None | Some(Heard::Ignored(_)));
        self.fails = if failed { self.fails + 1 } else { 0 };
        match heard {
            // 2, 4, 8, 16, dann alle 30 s: Das WLAN ist vielleicht länger weg
            None | Some(Heard::Ignored(_)) => (1 << self.fails.min(5)).min(30),
            Some(Heard::Unknown) => 3,
            Some(Heard::NoChange | Heard::Refused(_)) if !clock_known => 5,
            // hat der Cassetto schon gewartet
            Some(Heard::NoChange | Heard::Refused(_)) => 1,
            Some(Heard::Welcome | Heard::Paired | Heard::Plan(_) | Heard::Forgotten) => 0,
        }
    }

    /// „Zurücksetzen“ an der Lampe: ohne den Cassetto zu fragen
    pub fn reset(&mut self) {
        *self = Self::new(self.code.clone());
    }
}

fn sync_request(key: &Key, sync: &Sync) -> Request {
    let body = to_json(sync);
    Request {
        path: SYNC_PATH,
        mac: Some(key.sign_sync(body.as_bytes())),
        body,
    }
}

fn to_json<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_string(v).unwrap_or_else(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lamp::Memory;

    fn lamp() -> Lamp {
        let mut l = Lamp::new(Memory::default(), 0.0);
        for _ in 0..3 {
            l.guard.measure(Some(30.0), Some(40.0));
        }
        l
    }

    // Das Zusammenspiel mit dem Cassetto prüft `cassetto-web` (src/tests/lamps.rs).

    #[test]
    fn failures_slow_down_and_an_answer_speeds_up_again() {
        let mut r = Radio::new(Code::new([1; 15]));
        let waits: std::vec::Vec<u32> = (0..7).map(|_| r.pause(None, true)).collect();
        assert_eq!(waits, [2, 4, 8, 16, 30, 30, 30]);
        assert_eq!(r.pause(Some(Heard::NoChange), true), 1);
        assert_eq!(r.pause(Some(Heard::Ignored("x")), true), 2);
        assert_eq!(
            r.pause(Some(Heard::NoChange), false),
            5,
            "Uhr noch unsicher"
        );
        assert_eq!(r.pause(Some(Heard::Welcome), false), 0);
    }

    #[test]
    fn stops_asking_when_nobody_pairs_it() {
        let (mut r, l) = (Radio::new(Code::new([1; 15])), lamp());
        let mut ask = |t: f64| r.ask(&l, [0; 16], Report::default(), t, t).is_some();
        assert!(ask(0.0) && ask(299.0));
        assert!(!ask(301.0));
    }

    #[test]
    fn a_removed_lamp_reports_back_only_a_few_times() {
        let (mut r, mut l) = (Radio::new(Code::new([1; 15])), lamp());
        l.pair(Key([7; 32]));
        let ask = |r: &mut Radio, l: &Lamp| r.ask(l, [3; 16], Report::default(), 0.0, 0.0);
        ask(&mut r, &l).unwrap();
        let reply = br#"{"ticket":"t","forget":true}"#;
        let mac = Key([7; 32]).sign_reply(&hex(&[3; 16]), reply);
        let heard = r.hear(&mut l, 200, &mac, reply, 0.0, 0.0);
        assert_eq!((heard, l.memory()), (Heard::Forgotten, &Memory::default()));
        for _ in 0..BYE_TRIES {
            let q = ask(&mut r, &l).unwrap();
            assert!(q.body.contains("\"forgotten\":true"), "{}", q.body);
        }
        assert_eq!(ask(&mut r, &l).unwrap().path, HELLO_PATH);
    }
}
