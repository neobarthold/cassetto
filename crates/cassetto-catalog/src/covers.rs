//! Cover einmal laden und in den drei Größen des Geräts ablegen:
//! `<app>/covers/<key>_<236|262|480>.png` (Folgen-Kachel, Figuren-Kachel,
//! Player). Gleiches Format wie die Beispiel-Cover (RGB-PNG); runde Ecken
//! backt das Gerät beim Dekodieren ein.
//!
//! Stromausfall: Erst entstehen alle drei Zwischendateien, dann gehen sie auf
//! die Karte (`fsync`), dann bekommen sie ihre Namen, dann einmal `fsync`
//! des Ordners. So liegt unter einem endgültigen Namen nie eine leere Datei,
//! und nach der Rückkehr von [`store`] fehlt keine (der Aufrufer trägt den
//! Schlüssel erst danach in die Bibliothek ein). Ein Ausfall mittendrin
//! hinterlässt höchstens Zwischendateien (räumt `import::cleanup_aborted`
//! weg) oder einen unvollständigen Satz, den [`complete`] erkennt.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use image::codecs::png::{CompressionType, FilterType as PngFilter, PngEncoder};
use image::imageops::FilterType;
use image::{DynamicImage, RgbImage};

/// Größen wie `CoverSize` in cassetto-core
pub const SIZES: [u32; 3] = [236, 262, 480];

/// Größte Kantenlänge eines geladenen Covers (Spotify liefert 640 px).
pub const MAX_EDGE: u32 = 3000;

/// Schlüssel landen in Dateinamen: nur Buchstaben, Ziffern, `-`, `_`.
pub fn valid_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 96
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

pub fn path(dir: &Path, key: &str, px: u32) -> PathBuf {
    dir.join(format!("{key}_{px}.png"))
}

/// Bild (JPEG/PNG) dekodieren, mittig quadratisch zuschneiden, in drei
/// Größen als PNG schreiben (atomar: tmp + rename).
pub fn store(dir: &Path, key: &str, bytes: &[u8]) -> io::Result<()> {
    if !valid_key(key) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("ungültiger Cover-Schlüssel {key:?}"),
        ));
    }
    let bad =
        |e: String| io::Error::new(io::ErrorKind::InvalidData, format!("Cover unlesbar: {e}"));
    // Maße begrenzen, bevor dekodiert wird (Bild-Bombe: winzige Datei,
    // riesige Fläche – der Pi hat 1 GB RAM)
    let mut reader = image::ImageReader::new(io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| bad(e.to_string()))?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_EDGE);
    limits.max_image_height = Some(MAX_EDGE);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    let img = reader.decode().map_err(|e| bad(e.to_string()))?;
    let square = crop_square(img);
    fs::create_dir_all(dir)?;
    // (Zwischendatei, offene Datei, endgültiger Name)
    let mut written: Vec<(PathBuf, fs::File, PathBuf)> = Vec::with_capacity(SIZES.len());
    let result = (|| -> io::Result<()> {
        for px in SIZES {
            // Triangle reicht für das Verkleinern von 640 px und ist auf dem
            // Pi deutlich schneller als Lanczos.
            let scaled = if square.width() == px {
                square.clone()
            } else {
                image::imageops::resize(&square, px, px, FilterType::Triangle)
            };
            let target = path(dir, key, px);
            let (tmp, file) = write_tmp_png(&target, &scaled)?;
            written.push((tmp, file, target));
        }
        // erst alle Inhalte auf die Karte, dann die Namen, dann der Ordner
        for (_, file, _) in &written {
            file.sync_all()?;
        }
        for (tmp, _, target) in &written {
            fs::rename(tmp, target)?;
        }
        // Dateien liegen vollständig unter ihrem Namen: ein Fehler hier
        // ist kein Grund, das Bild zu verwerfen
        if let Err(e) = fs::File::open(dir).and_then(|d| d.sync_all()) {
            log::warn!("{}: Ordner nicht gesichert: {e}", dir.display());
        }
        Ok(())
    })();
    if result.is_err() {
        for (tmp, _, _) in &written {
            let _ = fs::remove_file(tmp);
        }
    }
    result
}

fn crop_square(img: DynamicImage) -> RgbImage {
    let rgb = img.into_rgb8();
    let (w, h) = rgb.dimensions();
    if w == h {
        return rgb;
    }
    let s = w.min(h);
    image::imageops::crop_imm(&rgb, (w - s) / 2, (h - s) / 2, s, s).to_image()
}

/// PNG in eine Zwischendatei neben `path` schreiben (noch ohne `fsync`).
/// Gibt Zwischendatei und offene Datei zurück; bei Fehler ist sie weg.
fn write_tmp_png(path: &Path, img: &RgbImage) -> io::Result<(PathBuf, fs::File)> {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let tmp = path.with_extension(format!(
        "tmp{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let mut file = io::BufWriter::new(fs::File::create(&tmp)?);
    let encoder =
        PngEncoder::new_with_quality(&mut file, CompressionType::Fast, PngFilter::Adaptive);
    let written = img
        .write_with_encoder(encoder)
        .map_err(io::Error::other)
        .and_then(|()| file.into_inner().map_err(|e| e.into_error()));
    match written {
        Ok(f) => Ok((tmp, f)),
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            Err(e)
        }
    }
}

/// Liegen alle Größen dieses Schlüssels vor (nicht leer)?
pub fn complete(dir: &Path, key: &str) -> bool {
    valid_key(key)
        && SIZES
            .iter()
            .all(|&px| fs::metadata(path(dir, key, px)).is_ok_and(|m| m.len() > 0))
}

/// Alle Größen eines Covers löschen (fehlende Dateien sind kein Fehler).
pub fn remove(dir: &Path, key: &str) {
    if !valid_key(key) {
        return;
    }
    for px in SIZES {
        let _ = fs::remove_file(path(dir, key, px));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn jpeg(w: u32, h: u32) -> Vec<u8> {
        let img = RgbImage::from_fn(w, h, |x, y| {
            image::Rgb([(x % 256) as u8, (y % 256) as u8, 90])
        });
        let mut out = Vec::new();
        DynamicImage::ImageRgb8(img)
            .write_to(&mut io::Cursor::new(&mut out), image::ImageFormat::Jpeg)
            .unwrap();
        out
    }

    #[test]
    fn stores_three_square_sizes() {
        let dir = std::env::temp_dir().join(format!("cassetto-cat-covers-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        store(&dir, "sp-abc", &jpeg(640, 600)).unwrap();
        for px in SIZES {
            let img = image::open(path(&dir, "sp-abc", px)).unwrap();
            assert_eq!((img.width(), img.height()), (px, px));
        }
        assert!(complete(&dir, "sp-abc"));
        // keine Zwischendateien übrig
        let names: Vec<String> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert!(names.iter().all(|n| !n.contains(".tmp")), "{names:?}");
        // ersetzen (Nachladen fehlender Dateien) geht ebenso
        fs::write(path(&dir, "sp-abc", 262), b"").unwrap();
        assert!(!complete(&dir, "sp-abc"));
        store(&dir, "sp-abc", &jpeg(300, 300)).unwrap();
        assert!(complete(&dir, "sp-abc"));
        assert!(store(&dir, "../x", &jpeg(10, 10)).is_err());
        assert!(store(&dir, "bad", b"kein bild").is_err());
        // zu große Fläche: abgelehnt, ohne zu dekodieren
        assert!(store(&dir, "huge", &jpeg(MAX_EDGE + 1, 8)).is_err());
        assert!(!path(&dir, "huge", 236).exists());
        remove(&dir, "sp-abc");
        assert!(!path(&dir, "sp-abc", 480).exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
