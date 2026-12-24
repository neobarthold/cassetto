//! Kopplung per Code vom Gerätebildschirm.
//!
//! - Ein unbekanntes Handy fordert einen Code an; das Gerät zeigt ihn 2 min
//!   lang groß an ([`crate::WebEvent::PairingCode`]).
//! - Höchstens 5 Fehlversuche je Code. Danach ist der Code verbraucht, ein
//!   neuer kommt frühestens nach [`COOLDOWN`]; jede weitere verbrannte Runde
//!   verdoppelt die Pause (30 s, 60 s, … höchstens [`MAX_COOLDOWN`]), eine
//!   erfolgreiche Kopplung setzt sie zurück.
//! - Höchstens [`DAILY_FAILURES`] Fehlversuche in 24 h, danach keine Codes
//!   mehr bis zum Ablauf des Tagesfensters (10.000 Codes, 50 Versuche am Tag:
//!   Durchprobieren dauert im Mittel über drei Monate).
//! - Erneutes Anfordern während ein Code gilt: derselbe Code mit Restzeit,
//!   das Gerät wird nicht erneut geweckt.
//! - Nach Erfolg: zufälliges Token (256 Bit), in der Datenbank nur sein
//!   SHA-256.

use std::time::Duration;

use sha2::{Digest, Sha256};

pub const CODE_TTL: Duration = Duration::from_secs(120);
pub const MAX_ATTEMPTS: u32 = 5;
pub const COOLDOWN: Duration = Duration::from_secs(30);
pub const MAX_COOLDOWN: Duration = Duration::from_secs(3600);
pub const DAILY_FAILURES: u32 = 50;
const DAY: Duration = Duration::from_secs(24 * 3600);

#[derive(Debug, Clone)]
struct Active {
    code: String,
    /// läuft ab (monotone Zeit seit Start)
    expires: Duration,
    attempts: u32,
}

#[derive(Debug, Default)]
pub struct Pairing {
    active: Option<Active>,
    cooldown_until: Option<Duration>,
    /// verbrannte Codes seit der letzten erfolgreichen Kopplung
    burned: u32,
    /// Beginn des aktuellen 24-h-Fensters und Fehlversuche darin
    day_start: Duration,
    day_failures: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartResult {
    /// neuer Code (anzeigen)
    New(String),
    /// derselbe Code gilt noch so lange (Gerät zeigt ihn schon)
    Same(String, Duration),
    /// zu viele Fehlversuche: so lange warten
    Wait(Duration),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VerifyResult {
    Ok,
    /// falsch, noch so viele Versuche
    Wrong(u32),
    /// falsch, Code verbraucht (Gerät blendet ihn aus)
    Burned,
    /// kein gültiger Code (abgelaufen oder nie angefordert)
    NoCode,
}

impl Pairing {
    /// Pause nach dem `n`-ten verbrannten Code (1, 2, …): 30 s · 2^(n-1), höchstens 1 h.
    pub fn cooldown_for(n: u32) -> Duration {
        let shift = n.saturating_sub(1).min(16);
        (COOLDOWN * (1u32 << shift)).min(MAX_COOLDOWN)
    }

    /// Tagesfenster abgelaufen: Fehlversuche vergessen.
    fn roll_day(&mut self, now: Duration) {
        if now >= self.day_start + DAY {
            self.day_failures = 0;
        }
    }

    pub fn start(&mut self, now: Duration, random_code: impl FnOnce() -> String) -> StartResult {
        self.roll_day(now);
        if self.day_failures >= DAILY_FAILURES {
            return StartResult::Wait(self.day_start + DAY - now);
        }
        if let Some(until) = self.cooldown_until {
            if now < until {
                return StartResult::Wait(until - now);
            }
            self.cooldown_until = None;
        }
        if let Some(a) = &self.active
            && now < a.expires
        {
            return StartResult::Same(a.code.clone(), a.expires - now);
        }
        let code = random_code();
        self.active = Some(Active {
            code: code.clone(),
            expires: now + CODE_TTL,
            attempts: 0,
        });
        StartResult::New(code)
    }

    pub fn verify(&mut self, now: Duration, input: &str) -> VerifyResult {
        let Some(a) = self.active.as_mut() else {
            return VerifyResult::NoCode;
        };
        if now >= a.expires {
            self.active = None;
            return VerifyResult::NoCode;
        }
        let input = input.trim();
        if constant_time_eq(input.as_bytes(), a.code.as_bytes()) {
            self.active = None;
            self.burned = 0;
            return VerifyResult::Ok;
        }
        a.attempts += 1;
        let attempts = a.attempts;
        self.roll_day(now);
        if self.day_failures == 0 {
            // Fenster beginnt mit dem ersten Fehlversuch
            self.day_start = now;
        }
        self.day_failures += 1;
        if attempts >= MAX_ATTEMPTS || self.day_failures >= DAILY_FAILURES {
            self.active = None;
            self.burned += 1;
            self.cooldown_until = Some(now + Self::cooldown_for(self.burned));
            return VerifyResult::Burned;
        }
        VerifyResult::Wrong(MAX_ATTEMPTS - attempts)
    }

    /// Code abgelaufen? Dann vergessen (Gerät blendet ihn selbst aus).
    pub fn expire(&mut self, now: Duration) -> bool {
        if self.active.as_ref().is_some_and(|a| now >= a.expires) {
            self.active = None;
            return true;
        }
        false
    }

    pub fn is_active(&self, now: Duration) -> bool {
        self.active.as_ref().is_some_and(|a| now < a.expires)
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// 4-stelliger Code aus dem Zufallsgenerator des Systems.
pub fn random_code() -> String {
    let mut b = [0u8; 4];
    if getrandom::fill(&mut b).is_err() {
        // ohne Zufall keine Kopplung: ein Code, den niemand erraten kann,
        // gibt es nicht; lieber einen sichtbaren Fehler im Log
        log::error!("Zufallsgenerator nicht verfügbar");
    }
    // Verwerfen statt Modulo-Schiefe ist bei 2^32 / 10^4 unnötig
    format!("{:04}", u32::from_le_bytes(b) % 10_000)
}

/// Token (256 Bit) als Hex-Text.
pub fn new_token() -> Option<String> {
    let mut b = [0u8; 32];
    getrandom::fill(&mut b).ok()?;
    Some(hex(&b))
}

pub fn token_hash(token: &str) -> String {
    hex(&Sha256::digest(token.as_bytes()))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Gültige Token-Form (64 Hex-Zeichen), bevor überhaupt gehasht wird.
pub fn plausible_token(t: &str) -> bool {
    t.len() == 64 && t.bytes().all(|b| b.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: Duration = Duration::from_secs(1);

    #[test]
    fn code_lifecycle() {
        let mut p = Pairing::default();
        assert_eq!(
            p.start(S, || "1234".into()),
            StartResult::New("1234".into())
        );
        // erneutes Anfordern: derselbe Code
        assert_eq!(
            p.start(10 * S, || "9999".into()),
            StartResult::Same("1234".into(), 111 * S)
        );
        assert_eq!(p.verify(11 * S, "0000"), VerifyResult::Wrong(4));
        assert_eq!(p.verify(12 * S, " 1234 "), VerifyResult::Ok);
        // nur einmal gültig
        assert_eq!(p.verify(13 * S, "1234"), VerifyResult::NoCode);
    }

    #[test]
    fn five_failures_burn_the_code_and_cool_down() {
        let mut p = Pairing::default();
        p.start(S, || "1234".into());
        for left in (1..5).rev() {
            assert_eq!(p.verify(2 * S, "0000"), VerifyResult::Wrong(left));
        }
        assert_eq!(p.verify(2 * S, "0000"), VerifyResult::Burned);
        // auch der richtige Code gilt nicht mehr
        assert_eq!(p.verify(3 * S, "1234"), VerifyResult::NoCode);
        assert_eq!(p.start(3 * S, || "5555".into()), StartResult::Wait(29 * S));
        assert_eq!(
            p.start(32 * S, || "5555".into()),
            StartResult::New("5555".into())
        );
    }

    fn burn(p: &mut Pairing, now: Duration) {
        p.start(now, || "1234".into());
        for _ in 0..MAX_ATTEMPTS {
            p.verify(now, "0000");
        }
    }

    #[test]
    fn cooldown_doubles_per_burned_code_and_resets_after_success() {
        assert_eq!(Pairing::cooldown_for(1), 30 * S);
        assert_eq!(Pairing::cooldown_for(2), 60 * S);
        assert_eq!(Pairing::cooldown_for(3), 120 * S);
        assert_eq!(Pairing::cooldown_for(8), 3600 * S);
        assert_eq!(Pairing::cooldown_for(40), 3600 * S);
        let mut p = Pairing::default();
        let mut t = S;
        for want in [30, 60, 120, 240] {
            burn(&mut p, t);
            assert_eq!(p.start(t, || "1".into()), StartResult::Wait(want * S));
            t += want * S;
        }
        // Erfolg setzt die Steigerung zurück
        assert_eq!(
            p.start(t, || "4711".into()),
            StartResult::New("4711".into())
        );
        assert_eq!(p.verify(t, "4711"), VerifyResult::Ok);
        burn(&mut p, t);
        assert_eq!(p.start(t, || "1".into()), StartResult::Wait(30 * S));
    }

    #[test]
    fn daily_limit_blocks_new_codes_until_the_window_ends() {
        let mut p = Pairing::default();
        let mut t = S;
        let mut failures = 0;
        while failures < DAILY_FAILURES {
            if let StartResult::Wait(d) = p.start(t, || "1234".into()) {
                t += d;
                continue;
            }
            while failures < DAILY_FAILURES {
                failures += 1;
                if p.verify(t, "0000") == VerifyResult::Burned {
                    break;
                }
            }
            // Abstand, damit die Pausen bis 1 h nicht stören
            t += MAX_COOLDOWN;
        }
        assert!(t < S + DAY, "Grenze vor Tagesende erreicht");
        // Tagesgrenze erreicht: auch nach Ablauf der Pause kein Code
        let StartResult::Wait(d) = p.start(t, || "1".into()) else {
            panic!("Tagesgrenze greift nicht");
        };
        assert_eq!(t + d, S + DAY);
        assert!(matches!(
            p.start(S + DAY, || "5".into()),
            StartResult::New(_)
        ));
    }

    #[test]
    fn code_expires_after_two_minutes() {
        let mut p = Pairing::default();
        p.start(S, || "1234".into());
        assert!(p.is_active(120 * S));
        assert!(!p.expire(100 * S));
        assert_eq!(p.verify(121 * S, "1234"), VerifyResult::NoCode);
        p.start(200 * S, || "4321".into());
        assert!(p.expire(400 * S));
    }

    #[test]
    fn tokens_and_codes() {
        let t = new_token().unwrap();
        assert!(plausible_token(&t));
        assert_ne!(t, new_token().unwrap());
        assert_eq!(token_hash(&t).len(), 64);
        assert_ne!(token_hash(&t), t);
        assert!(!plausible_token("abc"));
        let c = random_code();
        assert_eq!(c.len(), 4);
        assert!(c.bytes().all(|b| b.is_ascii_digit()));
    }
}
