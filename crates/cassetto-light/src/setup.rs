//! Was die Lampe vom Rechner mitbekommt, bevor sie zugeht: ihren Code und das
//! WLAN. Steht in einem eigenen Bereich, den die Lampe selbst nie beschreibt.

use alloc::string::{String, ToString};
use alloc::vec::Vec;

use serde::{Deserialize, Serialize};

use crate::link::Code;
use crate::store::{self, Flash, SECTOR};

/// `Debug` fehlt mit Absicht: Das Passwort gehört in kein Protokoll.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Setup {
    code: String,
    /// Name des WLANs (2,4 GHz)
    pub wlan: String,
    /// leer: offenes WLAN
    #[serde(default)]
    pub password: String,
    /// Adresse des Cassetto, ohne `http://`
    #[serde(default = "cassetto")]
    pub cassetto: String,
}

fn cassetto() -> String {
    "cassetto.local".into()
}

impl Setup {
    /// `Err`: Satz für die Person am Rechner
    pub fn new(code: &Code, wlan: &str, password: &str) -> Result<Self, &'static str> {
        if !(1..=32).contains(&wlan.len()) {
            return Err("Der Name des WLANs hat 1 bis 32 Zeichen.");
        }
        if !password.is_empty() && !(8..=63).contains(&password.len()) {
            return Err("Ein WLAN-Passwort hat 8 bis 63 Zeichen.");
        }
        Ok(Self {
            code: code.as_str().to_string(),
            wlan: wlan.into(),
            password: password.into(),
            cassetto: cassetto(),
        })
    }

    pub fn code(&self) -> Option<Code> {
        Code::parse(&self.code)
    }

    /// Abbild des Bereichs (ein Block, [`SECTOR`])
    pub fn image(&self) -> Option<Vec<u8>> {
        let mut image = store::pack(1, &serde_json::to_vec(self).ok()?)?;
        if image.len() > SECTOR as usize {
            return None;
        }
        image.resize(SECTOR as usize, 0xFF);
        Some(image)
    }

    /// `None`: Die Lampe ist noch nicht eingerichtet.
    pub fn read<F: Flash>(flash: &mut F) -> Option<Self> {
        let (_, data) = store::read(flash, 0)?;
        serde_json::from_slice(&data).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Image(Vec<u8>);

    impl Flash for Image {
        type Error = ();
        fn read(&mut self, at: u32, to: &mut [u8]) -> Result<(), ()> {
            let at = at as usize;
            to.copy_from_slice(self.0.get(at..at + to.len()).ok_or(())?);
            Ok(())
        }
        fn erase(&mut self, _: u32, _: u32) -> Result<(), ()> {
            Err(())
        }
        fn write(&mut self, _: u32, _: &[u8]) -> Result<(), ()> {
            Err(())
        }
    }

    #[test]
    fn the_lamp_reads_what_the_computer_wrote() {
        let code = Code::new([9; 15]);
        let s = Setup::new(&code, "Zuhause ❤", "geheim \"123\"").unwrap();
        let mut image = Image(s.image().unwrap());
        assert_eq!(image.0.len(), SECTOR as usize);
        let read = Setup::read(&mut image).unwrap();
        assert!(read == s && read.code() == Some(code.clone()));
        assert_eq!(read.cassetto, "cassetto.local");
        image.0[40] ^= 4;
        assert!(Setup::read(&mut image).is_none(), "beschädigt");
        assert!(Setup::read(&mut Image(alloc::vec![0xFF; 4096])).is_none());
        for (name, password) in [("", "12345678"), ("a", "1234567"), (&"x".repeat(33), "")] {
            assert!(Setup::new(&code, name, password).is_err());
        }
        assert!(Setup::new(&code, "a", "").is_ok(), "offen");
    }
}
