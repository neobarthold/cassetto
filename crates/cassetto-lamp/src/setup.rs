//! Einen Chip vorbereiten, bevor die Lampe zugeht: Code würfeln, Aufkleber und
//! Speicherabbild mit Code und WLAN schreiben (`nachtlicht-einrichten`).

use std::fs::OpenOptions;
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::Path;

use cassetto_light::link::Code;
use cassetto_light::setup::Setup;
use cassetto_light::store::Flash;

use crate::{qr, random};

/// Bereich `fest` im Speicher der Lampe
pub const IMAGE: &str = "fest.bin";
/// für die Rückseite, zum Ausdrucken
pub const STICKER: &str = "aufkleber.svg";

/// Schreibt [`IMAGE`] und [`STICKER`] nach `dir`. Liegt dort schon ein Abbild,
/// bleiben sein Code und, ohne `cassetto`, auch die Adresse: So lässt sich das WLAN
/// ändern, ohne neu zu kleben. Beide Dateien enthalten Geheimes, nur der eigene
/// Benutzer darf sie lesen.
pub fn prepare(
    dir: &Path,
    wlan: &str,
    password: &str,
    cassetto: Option<&str>,
) -> Result<(), String> {
    let image = dir.join(IMAGE);
    let label = dir.join(STICKER);
    // nie einen Code wegwerfen, der schon irgendwo klebt
    let (code, before) = match std::fs::read(&image) {
        Ok(old) => Setup::read(&mut Bytes(old))
            .and_then(|s| Some((s.code()?, Some(s.cassetto))))
            .ok_or_else(|| format!("{} ist beschädigt.", image.display()))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if label.exists() {
                return Err(format!("Zu {} fehlt {IMAGE}.", label.display()));
            }
            (Code::new(random()), None)
        }
        Err(e) => return Err(format!("{}: {e}", image.display())),
    };
    let mut setup = Setup::new(&code, wlan, password)?;
    let address = |c: &str| String::from(c.trim_start_matches("http://").trim_end_matches('/'));
    let given = cassetto.map(address).filter(|c| !c.is_empty());
    if let Some(c) = given.or(before) {
        setup.cassetto = c;
    }
    let bytes = setup.image().ok_or("Name und Passwort sind zu lang.")?;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?;
    write(&image, &bytes)?;
    write(&label, sticker(&code, &setup.cassetto).as_bytes())
}

/// Erst daneben schreiben, dann tauschen: Der alte Code geht nie verloren.
fn write(to: &Path, data: &[u8]) -> Result<(), String> {
    let new = to.with_extension("neu");
    let _ = std::fs::remove_file(&new);
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&new)
        .and_then(|mut f| f.write_all(data).and_then(|()| f.sync_all()))
        .and_then(|()| std::fs::rename(&new, to))
        .map_err(|e| format!("{}: {e}", to.display()))
}

/// QR-Code und Code in Buchstaben, 30 × 36 mm
fn sticker(code: &Code, cassetto: &str) -> String {
    let (size, path) =
        qr(&format!("http://{cassetto}/#lampe={}", code.as_str())).unwrap_or_default();
    let grouped = code.grouped();
    let (a, b) = grouped.split_at(grouped.len() / 2);
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="30mm" height="36mm" viewBox="0 0 30 36">
<rect width="30" height="36" fill="#fff"/>
<path transform="translate(3 3) scale({scale})" fill="#000" d="{path}"/>
<text x="15" y="31" font-family="Menlo, Consolas, monospace" font-size="2.7" text-anchor="middle">{a}</text>
<text x="15" y="34.4" font-family="Menlo, Consolas, monospace" font-size="2.7" text-anchor="middle">{b}</text>
</svg>
"##,
        scale = 24.0 / size.max(1) as f64,
        a = a.trim_matches('-'),
        b = b.trim_matches('-'),
    )
}

/// Gelesenes Abbild
struct Bytes(Vec<u8>);

impl Flash for Bytes {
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

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    fn read_sticker(dir: &Path) -> String {
        std::fs::read_to_string(dir.join(STICKER)).unwrap()
    }

    #[test]
    fn a_new_wlan_keeps_the_sticker() {
        let dir = std::env::temp_dir().join(format!("cassetto-einrichten-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let read = || {
            let bytes = std::fs::read(dir.join(IMAGE)).unwrap();
            (Setup::read(&mut Bytes(bytes)).unwrap(), read_sticker(&dir))
        };
        assert!(prepare(&dir, "", "geheim123", None).is_err());
        assert!(!dir.exists(), "erst prüfen, dann schreiben");

        prepare(&dir, "Zuhause", "geheim123", None).unwrap();
        let (first, sticker) = read();
        assert_eq!(first.cassetto, "cassetto.local");
        assert!(sticker.contains("<path") && !sticker.contains("geheim123"));
        for file in [IMAGE, STICKER] {
            let mode = std::fs::metadata(dir.join(file))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600, "{file}");
        }

        prepare(&dir, "Zuhause", "geheim123", Some("http://192.168.1.20/")).unwrap();
        let (second, sticker) = read();
        assert!(second.code() == first.code() && second.code().is_some());
        assert_eq!(second.cassetto, "192.168.1.20");
        // nur ein neues WLAN: Der geklebte Aufkleber stimmt weiter
        prepare(&dir, "Oma", "anders4567", Some("")).unwrap();
        prepare(&dir, "Oma", "anders4567", None).unwrap();
        let (third, same) = read();
        assert_eq!((&*third.wlan, &*third.cassetto), ("Oma", "192.168.1.20"));
        assert_eq!(same, sticker);

        std::fs::write(dir.join(IMAGE), [0; 64]).unwrap();
        assert!(prepare(&dir, "Oma", "anders4567", None).is_err());
        std::fs::remove_file(dir.join(IMAGE)).unwrap();
        assert!(prepare(&dir, "Oma", "anders4567", None).is_err());
        assert_eq!(read_sticker(&dir), sticker);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
