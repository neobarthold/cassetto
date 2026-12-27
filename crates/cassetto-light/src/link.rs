//! Funk zwischen Cassetto und Nachtlicht: gegenseitig ausweisen und Nachrichten
//! unterschreiben. Der Weg selbst (WLAN, später auch Bluetooth) zählt hier nicht.
//!
//! - Auf der Rückseite der Lampe steht ein [`Code`]. Er geht nie über Funk.
//! - **Koppeln:** Die Lampe meldet sich mit ihrer Kennung ([`Hello`]). Kennt der
//!   Cassetto den Code dazu, beweist er das ([`Welcome`]), und beide rechnen
//!   daraus denselben neuen [`Key`]. Die erste Frage damit nennt beide Zufallswerte
//!   ([`Pair`]), der Cassetto merkt sich bis dahin nichts. Mit der zweiten ist der
//!   Schlüssel bestätigt, und der Cassetto vergisst den Code.
//! - **Danach** fragt die Lampe nach ihrem Plan ([`Sync`], [`Reply`]). Beide
//!   Richtungen sind unterschrieben, die Antwort gilt nur für genau diese Frage.
//!   `ticket` verhindert, dass eine mitgeschnittene Frage später noch zählt.
//! - Verschlüsselt ist nichts: Im Plan stehen Uhrzeiten und Farben. Das WLAN-
//!   Passwort gehört nicht hierher.

use alloc::string::String;

use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};
use sha2::{Digest, Sha256};

use crate::plan::Plan;

/// Kopfzeilen
pub const LAMP_HEADER: &str = "x-cassetto-lamp";
pub const MAC_HEADER: &str = "x-cassetto-mac";
/// So lange wartet der Cassetto höchstens auf eine Änderung (Sekunden)
pub const WAIT_MAX_S: u32 = 25;

/// Ziffern und Buchstaben ohne I, L, O, U (leicht zu verwechseln)
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const CODE_LEN: usize = 16;

/// Code auf der Rückseite: 15 zufällige Zeichen (75 Bit) und ein Prüfzeichen.
/// `Debug` zeigt ihn nie, er gehört in kein Protokoll.
#[derive(Clone, PartialEq, Eq)]
pub struct Code([u8; CODE_LEN]);

impl core::fmt::Debug for Code {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "Code(…)")
    }
}

impl Code {
    pub fn new(random: [u8; CODE_LEN - 1]) -> Self {
        let mut c = [0; CODE_LEN];
        for (c, r) in c.iter_mut().zip(random) {
            *c = ALPHABET[r as usize % 32];
        }
        c[CODE_LEN - 1] = check_char(&c);
        Self(c)
    }

    /// Eingabe: Leerzeichen und Striche egal, O zählt als 0, I und L als 1. Auch
    /// die ganze Adresse aus dem QR-Code geht. `None`: vertippt.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.rsplit("lampe=").next()?;
        let mut c = [0; CODE_LEN];
        let mut n = 0;
        for b in text.bytes() {
            let b = match b.to_ascii_uppercase() {
                b' ' | b'-' | b'\n' | b'\t' => continue,
                b'O' => b'0',
                b'I' | b'L' => b'1',
                b => b,
            };
            if n == CODE_LEN || !ALPHABET.contains(&b) {
                return None;
            }
            c[n] = b;
            n += 1;
        }
        (n == CODE_LEN && c[CODE_LEN - 1] == check_char(&c)).then_some(Self(c))
    }

    /// Kennung der Lampe. Verrät den Code nicht.
    pub fn lamp(&self) -> String {
        hex(&Sha256::new()
            .chain_update(b"cassetto-nachtlicht kennung ")
            .chain_update(self.0)
            .finalize()[..6])
    }

    /// Für den Aufkleber: vier Gruppen zu vier Zeichen
    pub fn grouped(&self) -> String {
        let mut s = String::new();
        for (i, c) in self.0.iter().enumerate() {
            if i > 0 && i % 4 == 0 {
                s.push('-');
            }
            s.push(*c as char);
        }
        s
    }

    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.0).unwrap_or_default()
    }

    /// Beweis des Cassetto, dass er den Code kennt
    pub fn proof(&self, hello: &Hello, nonce: &str) -> String {
        hex(&self.derive("cassetto", hello, nonce))
    }

    pub fn proof_is(&self, hello: &Hello, w: &Welcome) -> bool {
        verify(&self.0, &parts("cassetto", hello, &w.nonce), &w.proof)
    }

    pub fn key(&self, hello: &Hello, nonce: &str) -> Key {
        Key(self.derive("schluessel", hello, nonce))
    }

    fn derive(&self, what: &str, hello: &Hello, nonce: &str) -> [u8; 32] {
        mac(&self.0, &parts(what, hello, nonce))
    }
}

fn check_char(c: &[u8; CODE_LEN]) -> u8 {
    ALPHABET[Sha256::digest(&c[..CODE_LEN - 1])[0] as usize % 32]
}

fn parts<'a>(what: &'a str, hello: &'a Hello, nonce: &'a str) -> [&'a [u8]; 4] {
    [
        what.as_bytes(),
        hello.lamp.as_bytes(),
        hello.nonce.as_bytes(),
        nonce.as_bytes(),
    ]
}

/// Gemeinsamer Schlüssel. `Debug` zeigt ihn nie.
#[derive(Clone, PartialEq, Eq)]
pub struct Key(pub [u8; 32]);

impl core::fmt::Debug for Key {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "Key(…)")
    }
}

impl Key {
    pub fn to_hex(&self) -> String {
        hex(&self.0)
    }

    pub fn parse(v: &str) -> Option<Self> {
        unhex(v).map(Self)
    }

    /// Unterschrift einer Frage der Lampe
    pub fn sign_sync(&self, body: &[u8]) -> String {
        hex(&mac(&self.0, &[b"frage", body]))
    }

    pub fn sync_is(&self, body: &[u8], given: &str) -> bool {
        verify(&self.0, &[b"frage", body], given)
    }

    /// Unterschrift der Antwort auf die Frage mit `nonce`
    pub fn sign_reply(&self, nonce: &str, body: &[u8]) -> String {
        hex(&mac(&self.0, &[b"antwort", nonce.as_bytes(), body]))
    }

    pub fn reply_is(&self, nonce: &str, body: &[u8], given: &str) -> bool {
        verify(&self.0, &[b"antwort", nonce.as_bytes(), body], given)
    }
}

impl Serialize for Key {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_hex())
    }
}

impl<'de> Deserialize<'de> for Key {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Self::parse(&String::deserialize(d)?).ok_or_else(|| D::Error::custom("Schlüssel"))
    }
}

/// HMAC-SHA256 über alle Teile. Vor jedem steht seine Länge, sonst ließe sich
/// zwischen zwei Teilen schieben.
fn hmac(key: &[u8], parts: &[&[u8]]) -> Hmac<Sha256> {
    let mut m = Hmac::<Sha256>::new_from_slice(key).expect("jede Länge geht");
    m.update(b"cassetto-nachtlicht-1");
    for p in parts {
        m.update(&(p.len() as u32).to_be_bytes());
        m.update(p);
    }
    m
}

fn mac(key: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    hmac(key, parts).finalize().into_bytes().into()
}

/// vergleicht in immer gleicher Zeit
fn verify(key: &[u8], parts: &[&[u8]], given: &str) -> bool {
    unhex(given).is_some_and(|g| hmac(key, parts).verify_slice(&g).is_ok())
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| alloc::format!("{x:02x}")).collect()
}

fn unhex(v: &str) -> Option<[u8; 32]> {
    if v.len() != 64 || !v.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut out = [0; 32];
    for (i, o) in out.iter_mut().enumerate() {
        *o = u8::from_str_radix(&v[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

/// „Hier bin ich“ einer Lampe ohne Schlüssel
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hello {
    pub lamp: String,
    /// Zufall der Lampe
    pub nonce: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Welcome {
    /// Zufall des Cassetto
    pub nonce: String,
    pub proof: String,
}

/// Woraus der neue Schlüssel entstanden ist
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pair {
    /// Zufall der Lampe
    pub lamp: String,
    /// Zufall des Cassetto
    pub cassetto: String,
}

/// Frage der Lampe nach ihrem Plan, zugleich Bestätigung und Meldung
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sync {
    pub nonce: String,
    /// aus der letzten Antwort; leer nach dem Einschalten
    #[serde(default)]
    pub ticket: String,
    /// Nummer des Plans, der auf der Lampe gespeichert ist
    pub revision: u64,
    /// so lange auf eine Änderung warten (Sekunden)
    #[serde(default)]
    pub wait: u32,
    /// alles vergessen, wie verlangt
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub forgotten: bool,
    /// nur in der ersten Frage mit einem neuen Schlüssel
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pair: Option<Pair>,
    pub report: Report,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub version: String,
    /// was die Lampe gerade zeigt ([`crate::lamp::Show::code`])
    pub shows: String,
    /// am Netzteil, °C
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reply {
    /// für die nächste Frage
    pub ticket: String,
    /// Uhrzeit (Unix-Sekunden); ohne: Der Cassetto kennt sie selbst nicht sicher
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub now: Option<f64>,
    /// neuer Plan; ohne: keine Änderung
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<Plan>,
    /// „Entfernen“ in der Eltern-App: Schlüssel und Plan löschen
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub forget: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code() -> Code {
        Code::new(core::array::from_fn(|i| (i * 37 + 5) as u8))
    }

    #[test]
    fn code_survives_typing_and_catches_typos() {
        let c = code();
        let shown = c.grouped();
        assert_eq!((shown.len(), c.as_str().len()), (19, 16));
        for typed in [
            shown.clone(),
            shown.to_lowercase(),
            shown.replace('-', " "),
            std::format!("http://cassetto.local/#lampe={}", c.as_str()),
            shown.replace('0', "O").replace('1', "l"),
        ] {
            assert_eq!(Code::parse(&typed).as_ref(), Some(&c), "{typed}");
        }
        // ein falsches Zeichen fällt fast immer auf
        let caught = (0..15)
            .flat_map(|i| ALPHABET.iter().map(move |a| (i, *a)))
            .filter(|(i, a)| {
                let mut t = c.0;
                let same = t[*i] == *a;
                t[*i] = *a;
                !same && Code::parse(core::str::from_utf8(&t).unwrap()).is_none()
            })
            .count();
        assert!(caught > 430, "{caught} von 465");
        for bad in ["", "abc", &shown[1..], "7K3M-9QXA-7K3M-9QX!"] {
            assert_eq!(Code::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn secrets_never_show_up_in_logs() {
        let c = code();
        assert_eq!(std::format!("{c:?} {:?}", Key([9; 32])), "Code(…) Key(…)");
        assert!(!c.as_str().contains(&c.lamp().to_uppercase()));
        assert_eq!(c.lamp().len(), 12);
    }

    #[test]
    fn both_sides_agree_only_with_the_same_code() {
        let c = code();
        let hello = Hello {
            lamp: c.lamp(),
            nonce: "aa".into(),
        };
        let w = Welcome {
            nonce: "bb".into(),
            proof: c.proof(&hello, "bb"),
        };
        assert!(c.proof_is(&hello, &w));
        let other = Code::new([3; 15]);
        assert!(!other.proof_is(&hello, &w));
        assert_ne!(other.key(&hello, "bb"), c.key(&hello, "bb"));
        // jeder Zufall zählt: neuer Schlüssel bei jedem Koppeln
        assert_ne!(c.key(&hello, "bb"), c.key(&hello, "bc"));
        let again = Hello {
            nonce: "ab".into(),
            ..hello.clone()
        };
        assert!(!c.proof_is(&again, &w));
        assert_ne!(c.key(&hello, "bb"), c.key(&again, "bb"));
        // der Beweis ist nicht der Schlüssel
        assert_ne!(w.proof, c.key(&hello, "bb").to_hex());
    }

    #[test]
    fn signatures_hold_only_for_their_message() {
        let k = Key([1; 32]);
        let s = k.sign_sync(b"hallo");
        assert!(k.sync_is(b"hallo", &s) && !k.sync_is(b"hallp", &s));
        assert!(!Key([2; 32]).sync_is(b"hallo", &s));
        for bad in ["", "zz", &s[1..], &std::format!("{s}0")] {
            assert!(!k.sync_is(b"hallo", bad));
        }
        let r = k.sign_reply("n1", b"plan");
        assert!(k.reply_is("n1", b"plan", &r));
        assert!(!k.reply_is("n2", b"plan", &r), "nur für diese Frage");
        assert!(!k.reply_is("n1p", b"lan", &r), "Grenze der Teile zählt");
        assert!(!k.sync_is(b"plan", &r));
        assert_eq!(Key::parse(&k.to_hex()), Some(k));
    }
}
