//! Cover: liegen vorskaliert in `app/covers/<key>_<größe>.png` (236/262/480),
//! werden im Hintergrund dekodiert, runde Ecken eingebacken. Die UI fordert
//! nur Cover im Ladefenster an; Worker-Threads dekodieren und geben das
//! Ergebnis als `SharedPixelBuffer` an den UI-Thread.
//!
//! Für die Beispiel-Bibliothek werden fehlende Cover erzeugt (Verlauf in den
//! Farben der Figur, wie die Kacheln im Prototyp). Leere oder unlesbare
//! Dateien (z. B. abgeschnitten durch einen Stromausfall beim Kopieren)
//! werden dabei wie fehlende behandelt.
//!
//! Figuren-Kacheln: Verlauf ([`render_figure_art`]) oder, wenn die Figur ein
//! Bild hat (`characters.image_key`), das Bild aus
//! `covers/<key>_262.png` bzw. für große Kacheln `_480.png`
//! ([`load_figure_photo`]), beides in Kachelgröße ([`figure_px`]) mit
//! eingebackenen runden Ecken. Der UI-Thread dekodiert es einmal je Schlüssel und behält
//! es (`App::figure_art`); unlesbar → Verlauf.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{ImageFormat, RgbImage};
use slint::{Rgba8Pixel, SharedPixelBuffer};

/// Die drei vorskalierten Größen aus dem Konzept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CoverSize {
    /// Folgen-Kachel
    Episode,
    /// Figuren-Kachel
    Figure,
    /// Player und große "Weiterhören"-Kachel
    Player,
}

impl CoverSize {
    pub const ALL: [CoverSize; 3] = [CoverSize::Episode, CoverSize::Figure, CoverSize::Player];

    pub fn px(self) -> u32 {
        match self {
            CoverSize::Episode => 236,
            CoverSize::Figure => 262,
            CoverSize::Player => 480,
        }
    }
}

/// Wofür ein Cover dekodiert wird. Bestimmt die Datei (Größe) und den
/// Eckenradius, der beim Dekodieren in die Bitmap eingebacken wird. Die
/// Oberfläche zeichnet Cover deshalb ohne `clip: true` (femtovg legt für jeden
/// runden Clip ein Zwischenbild im GPU-Speicher an).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CoverKind {
    /// Folgen-Kachel (236 px, `Theme.episode-radius` 28 px)
    Episode,
    /// Große "Weiterhören"-Kachel: 480er-Datei auf 492 px (`ResumeCard`, Radius 36 px)
    Resume,
    /// Player: wie `Resume` (Cover springt beim Öffnen nicht, `Theme.cover-large`)
    Player,
    /// „Läuft gerade“-Pill: 236er-Datei, beim Dekodieren auf 68 px
    /// verkleinert (`topbar.slint`, Radius 16 px). Klein genug, um neben dem
    /// Cover-Cache gehalten zu werden (siehe main.rs `State::pill`).
    Pill,
}

impl CoverKind {
    pub fn size(self) -> CoverSize {
        match self {
            CoverKind::Episode | CoverKind::Pill => CoverSize::Episode,
            CoverKind::Resume | CoverKind::Player => CoverSize::Player,
        }
    }

    /// Kantenlänge der fertigen Bitmap: nur die Pill wird verkleinert (der
    /// Pi zeichnet mit Skalierung 1), die anderen behalten die Dateigröße.
    pub fn scaled_px(self) -> Option<u32> {
        match self {
            CoverKind::Pill => Some(68),
            _ => None,
        }
    }

    /// (angezeigte Kantenlänge, Eckenradius) in logischen Pixeln, wie in den .slint-Dateien.
    fn display(self) -> (f32, f32) {
        match self {
            CoverKind::Episode => (236.0, 28.0),
            CoverKind::Resume | CoverKind::Player => (2.0 * 236.0 + 20.0, 36.0),
            CoverKind::Pill => (68.0, 16.0),
        }
    }

    /// Eckenradius in Bitmap-Pixeln (Bild wird mit `image-fit: cover` skaliert).
    pub fn corner_radius_px(self) -> f32 {
        let (shown, radius) = self.display();
        let px = self.scaled_px().unwrap_or(self.size().px());
        radius * px as f32 / shown
    }
}

/// Ein dekodiertes Cover im Speicher: Folge + Verwendung + Datei.
///
/// Folgen-IDs werden nach „Figur löschen → neu importieren“ wiederverwendet;
/// darum gehört der `cover_key` der Folge (als Hash, damit der Schlüssel
/// `Copy` bleibt) mit in den Schlüssel. Sonst zeigte die neue Folge das alte,
/// noch im Speicher liegende Cover.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CoverKey {
    pub episode: i64,
    pub kind: CoverKind,
    pub file: u64,
}

impl CoverKey {
    pub fn new(episode: i64, kind: CoverKind, cover_key: &str) -> Self {
        Self {
            episode,
            kind,
            file: file_hash(cover_key),
        }
    }
}

/// Stabiler Hash (FNV-1a) eines `cover_key`.
pub fn file_hash(cover_key: &str) -> u64 {
    cover_key.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ b as u64).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Wie ein Beispiel-Cover aussieht (Verlauf c1 → c2, Lichtpunkt, Korn).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SampleCover {
    pub c1: u32,
    pub c2: u32,
    pub hx: f32,
    pub hy: f32,
    pub seed: u32,
}

impl SampleCover {
    /// Wie die Beispiel-Cover aus Phase 0 (Folge `n`, Farben der Figur).
    pub fn new(c1: u32, c2: u32, n: u32) -> Self {
        let (hx, hy) = cassetto_library::sample::light(n);
        Self {
            c1,
            c2,
            hx,
            hy,
            seed: n.wrapping_mul(2_654_435_761) ^ c1,
        }
    }
}

/// Auftrag an den Lader.
#[derive(Debug, Clone, PartialEq)]
pub struct CoverJob {
    pub key: CoverKey,
    /// `cover_key` der Folge (Dateiname ohne Größe)
    pub file: Arc<str>,
    /// fehlt die Datei: so erzeugen (nur Beispiel-Bibliothek)
    pub sample: Option<SampleCover>,
}

/// 0xRRGGBB → (r, g, b)
pub fn rgb(c: u32) -> (u8, u8, u8) {
    ((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

/// `<app>/covers/<key>_<größe>.png`
pub fn cover_path(dir: &Path, file: &str, size: CoverSize) -> PathBuf {
    dir.join(format!("{file}_{}.png", size.px()))
}

/// Deckung (0 … 1) des Pixels (x, y) in einem `w` × `h`-Bild mit runden Ecken
/// vom Radius `r`. Kantenglättung über den Abstand der Pixelmitte zum
/// Eckkreis (± 0,5 px), wie ein Rasterizer mit Antialiasing.
pub fn corner_coverage(x: u32, y: u32, w: u32, h: u32, r: f32) -> f32 {
    if r <= 0.0 {
        return 1.0;
    }
    let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
    let (w, h) = (w as f32, h as f32);
    // Abstand zur nächsten Kante je Achse; nur im Eckquadrat zählt der Kreis
    let dx = fx.min(w - fx);
    let dy = fy.min(h - fy);
    if dx >= r || dy >= r {
        return 1.0;
    }
    let d = (r - dx).hypot(r - dy);
    (r - d + 0.5).clamp(0.0, 1.0)
}

/// RGB → RGBA (vormultipliziert) mit transparenten, geglätteten Ecken.
/// Nur die vier Eckquadrate werden gesondert berechnet.
pub fn round_corners(img: &RgbImage, r: f32) -> SharedPixelBuffer<Rgba8Pixel> {
    let (w, h) = img.dimensions();
    let mut buf = SharedPixelBuffer::<Rgba8Pixel>::new(w, h);
    let px = buf.make_mut_slice();
    for (dst, src) in px.iter_mut().zip(img.pixels()) {
        *dst = Rgba8Pixel::new(src[0], src[1], src[2], 255);
    }
    let rc = (r.ceil() as u32).min(w / 2).min(h / 2);
    let corner_rows = (0..rc).chain(h - rc..h);
    for y in corner_rows {
        for x in (0..rc).chain(w - rc..w) {
            let a = corner_coverage(x, y, w, h, r);
            if a >= 1.0 {
                continue;
            }
            let p = &mut px[(y * w + x) as usize];
            let m = |c: u8| (c as f32 * a).round() as u8;
            *p = Rgba8Pixel::new(m(p.r), m(p.g), m(p.b), (255.0 * a).round() as u8);
        }
    }
    buf
}

/// Deterministisches Rauschen je Position (Hash), damit Bilder reproduzierbar sind.
fn hash(seed: u32, x: u32, y: u32) -> u32 {
    let mut h = seed ^ x.wrapping_mul(0x9e37_79b1) ^ y.wrapping_mul(0x85eb_ca77);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297a_2d39);
    h ^ (h >> 15)
}

/// Linearer Verlauf c1 → c2 unter `angle_deg` (CSS/Slint-Richtung) plus weißer
/// Lichtpunkt (radial, `circle at lx ly`, farthest-corner), wie die Kacheln im
/// Prototyp. `light` = (x, y als Anteil 0..1, Alpha in der Mitte, Endstopp
/// als Anteil des Radius). `grain` gibt die Stärke des Helligkeitskorns an.
struct GradientSpec {
    c1: u32,
    c2: u32,
    angle_deg: f32,
    light: (f32, f32, f32, f32),
    grain: f32,
    seed: u32,
}

fn render_gradient(spec: &GradientSpec, px: u32) -> RgbImage {
    let (r1, g1, b1) = rgb(spec.c1);
    let (r2, g2, b2) = rgb(spec.c2);
    let s = px as f32;
    let a = spec.angle_deg.to_radians();
    // Richtung (sin, -cos); Länge der Verlaufslinie wie in CSS
    let (dx, dy) = (a.sin(), -a.cos());
    let len = s * (dx.abs() + dy.abs());
    let (hx, hy, alpha, stop) = spec.light;
    let (lx, ly) = (hx * s, hy * s);
    let far = (lx.max(s - lx)).hypot(ly.max(s - ly));
    let light_r = stop * far;

    RgbImage::from_fn(px, px, |x, y| {
        let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
        let t = (((fx - s / 2.0) * dx + (fy - s / 2.0) * dy) / len + 0.5).clamp(0.0, 1.0);
        let d = (fx - lx).hypot(fy - ly);
        let a = (alpha * (1.0 - d / light_r)).max(0.0);
        let luma = if spec.grain > 0.0 {
            // Helligkeitskorn auf 2×2-Blöcken: sieht nach Foto aus, komprimiert
            // aber so, dass die PNGs nicht ausufern (≈ 1 B/px statt 1,5)
            let rnd = hash(spec.seed, x / 2, y / 2);
            ((rnd & 0xff) as f32 / 255.0 - 0.5) * spec.grain
        } else {
            0.0
        };
        let mix = |c1: u8, c2: u8| {
            let base = c1 as f32 + (c2 as f32 - c1 as f32) * t;
            let lit = base + (255.0 - base) * a;
            (lit + luma).round().clamp(0.0, 255.0) as u8
        };
        image::Rgb([mix(r1, r2), mix(g1, g2), mix(b1, b2)])
    })
}

/// Verlauf c1 → c2 unter 150° (wie CSS/Slint), Lichtpunkt bei (hx, hy) und
/// leichtes Rauschen, damit das PNG nicht trivial komprimiert und das
/// Dekodieren ungefähr so viel kostet wie bei einem Foto-Cover.
pub fn render_cover(spec: &SampleCover, px: u32) -> RgbImage {
    // CSS circle → farthest-corner; Licht fällt bis 46 % davon auf 0
    render_gradient(
        &GradientSpec {
            c1: spec.c1,
            c2: spec.c2,
            angle_deg: 150.0,
            light: (spec.hx, spec.hy, 0.38, 0.46),
            grain: 8.0,
            seed: spec.seed,
        },
        px,
    )
}

/// Hintergrund einer Figuren-Kachel (`FigureCard` in home.slint): Verlauf 160°,
/// Lichtpunkt bei 70 % / 18 % (#ffffff66 → 0 bei 50 %), runde Ecken
/// (`Theme.figure-radius` 44 px) schon eingebacken. Ersetzt zwei Verlaufsflächen
/// je Kachel in Slint durch ein Bild; jede Verlaufsfläche kostet auf dem Pi
/// spürbar GPU-Zeit.
pub fn render_figure_art(c1: u32, c2: u32, px: u32) -> SharedPixelBuffer<Rgba8Pixel> {
    let img = render_gradient(
        &GradientSpec {
            c1,
            c2,
            angle_deg: 160.0,
            light: (0.7, 0.18, 0x66 as f32 / 255.0, 0.5),
            grain: 0.0,
            seed: 0,
        },
        px,
    );
    round_corners(&img, figure_radius(px))
}

/// Eckenradius einer Figuren-Kachel (`Theme.figure-radius` 44 px bei 262 px).
fn figure_radius(px: u32) -> f32 {
    44.0 * px as f32 / 262.0
}

/// Größte Kantenlänge eines Figurenbilds beim Dekodieren (normal: 262 px,
/// vom Import schon zugeschnitten; von Hand abgelegte Dateien dürfen größer
/// sein).
const PHOTO_MAX_EDGE: u32 = 3000;

/// Bild einer Figur als Kachel-Hintergrund: mittig quadratisch zuschneiden,
/// auf `px` skalieren (nur wenn nötig), runde Ecken wie
/// [`render_figure_art`].
pub fn render_figure_photo(img: &RgbImage, px: u32) -> SharedPixelBuffer<Rgba8Pixel> {
    render_photo(img, px, figure_radius(px))
}

/// Bild mittig quadratisch zuschneiden, auf `px` skalieren (nur wenn nötig),
/// Ecken mit Radius `radius` (px) eingebacken.
fn render_photo(img: &RgbImage, px: u32, radius: f32) -> SharedPixelBuffer<Rgba8Pixel> {
    let (w, h) = img.dimensions();
    let s = w.min(h);
    let square = if w == h {
        std::borrow::Cow::Borrowed(img)
    } else {
        std::borrow::Cow::Owned(
            image::imageops::crop_imm(img, (w - s) / 2, (h - s) / 2, s, s).to_image(),
        )
    };
    let scaled = if s == px {
        square
    } else {
        std::borrow::Cow::Owned(image::imageops::resize(
            &*square,
            px,
            px,
            image::imageops::FilterType::Triangle,
        ))
    };
    round_corners(&scaled, radius)
}

/// Kantenlänge der Figuren-Kacheln auf der Startseite: zwei Reihen à 262 px
/// (`Theme.figure-tile`) oder, bei wenigen Figuren, eine Reihe großer Kacheln
/// (`Theme.figure-tile-large`). Muss zu theme.slint passen; der Pi zeichnet
/// mit Skalierung 1, logische Pixel = Bildpunkte.
pub fn figure_px(large: bool) -> u32 {
    if large { 420 } else { CoverSize::Figure.px() }
}

/// Bild der Figur laden und als Kachel-Hintergrund in `px` aufbereiten.
/// Quelle: `<key>_262.png`; für große Kacheln `<key>_480.png` (verkleinert
/// statt hochgezogen, der Import legt alle Cover-Größen ab), fehlt die, doch
/// die 262er. Fehler (Datei fehlt, unlesbar, zu groß): Aufrufer nimmt den
/// Verlauf.
pub fn load_figure_photo(
    dir: &Path,
    key: &str,
    px: u32,
) -> io::Result<SharedPixelBuffer<Rgba8Pixel>> {
    let small = cover_path(dir, key, CoverSize::Figure);
    let big = cover_path(dir, key, CoverSize::Player);
    let img = if px > CoverSize::Figure.px() && non_empty(&big) {
        // 480er unlesbar (z. B. abgeschnitten): lieber die 262er hochziehen
        // als gar kein Bild
        decode_photo(&big).or_else(|e| {
            log::warn!("{}: {e}, nehme die 262er", big.display());
            decode_photo(&small)
        })?
    } else {
        decode_photo(&small)?
    };
    Ok(render_figure_photo(&img, px))
}

/// Kleines Bild der Figur (Kopf der Folgen-Ebene, Player) aus der 262er,
/// `px` Kantenlänge, Ecken mit `radius` wie die Fläche in Slint. Fehler wie
/// [`load_figure_photo`]: Aufrufer zeigt die Farbfläche mit Kürzel.
pub fn load_figure_thumb(
    dir: &Path,
    key: &str,
    px: u32,
    radius: f32,
) -> io::Result<SharedPixelBuffer<Rgba8Pixel>> {
    let img = decode_photo(&cover_path(dir, key, CoverSize::Figure))?;
    Ok(render_photo(&img, px, radius))
}

/// Figurenbild dekodieren (Maße begrenzt, leer = Fehler).
fn decode_photo(path: &Path) -> io::Result<RgbImage> {
    let bytes = fs::read(path)?;
    let mut reader = image::ImageReader::new(io::Cursor::new(bytes)).with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(PHOTO_MAX_EDGE);
    limits.max_image_height = Some(PHOTO_MAX_EDGE);
    reader.limits(limits);
    let img = reader.decode().map_err(io::Error::other)?.into_rgb8();
    if img.width() == 0 || img.height() == 0 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "leeres Bild"));
    }
    Ok(img)
}

/// Schreibt atomar (tmp + rename), damit zwei Threads sich nicht in die Quere kommen.
fn write_png(path: &Path, img: &RgbImage) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let tmp = path.with_extension(format!(
        "tmp{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let file = io::BufWriter::new(fs::File::create(&tmp)?);
    let encoder = PngEncoder::new_with_quality(file, CompressionType::Fast, FilterType::Adaptive);
    img.write_with_encoder(encoder).map_err(io::Error::other)?;
    fs::rename(&tmp, path)
}

/// Erzeugt alle fehlenden Beispiel-Cover. Gibt (erzeugt, vorhanden) zurück.
pub fn ensure_all(dir: &Path, samples: &[(Arc<str>, SampleCover)]) -> io::Result<(usize, usize)> {
    let (mut made, mut present) = (0, 0);
    for (file, spec) in samples {
        for size in CoverSize::ALL {
            let path = cover_path(dir, file, size);
            if non_empty(&path) {
                present += 1;
            } else {
                write_png(&path, &render_cover(spec, size.px()))?;
                made += 1;
            }
        }
    }
    Ok((made, present))
}

pub struct Decoded {
    pub key: CoverKey,
    /// RGBA, vormultipliziert, Ecken schon rund (siehe [`CoverKind`])
    pub pixels: SharedPixelBuffer<Rgba8Pixel>,
    /// Lesen + PNG-Dekodieren (ohne evtl. Erzeugen)
    pub decode: Duration,
    /// true, wenn das Bild erst erzeugt werden musste
    pub generated: bool,
}

fn non_empty(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|m| m.len() > 0)
}

fn decode_png(path: &Path) -> io::Result<RgbImage> {
    let bytes = fs::read(path)?;
    Ok(
        image::load_from_memory_with_format(&bytes, ImageFormat::Png)
            .map_err(io::Error::other)?
            .into_rgb8(),
    )
}

/// Lädt ein Cover; fehlt die Datei eines Beispiel-Covers oder ist sie leer
/// bzw. unlesbar, wird sie (neu) erzeugt.
pub fn load(dir: &Path, job: &CoverJob) -> io::Result<Decoded> {
    let key = job.key;
    let size = key.kind.size();
    let path = cover_path(dir, &job.file, size);
    let mut generated = false;
    if !non_empty(&path)
        && let Some(spec) = &job.sample
    {
        write_png(&path, &render_cover(spec, size.px()))?;
        generated = true;
    }
    let t0 = Instant::now();
    let img = match (decode_png(&path), &job.sample) {
        (Ok(img), _) => img,
        (Err(e), Some(spec)) if !generated => {
            log::warn!("Cover {} unlesbar ({e}), erzeuge es neu", path.display());
            write_png(&path, &render_cover(spec, size.px()))?;
            generated = true;
            decode_png(&path)?
        }
        (Err(e), _) => return Err(e),
    };
    let img = match key.kind.scaled_px() {
        Some(px) => scale_square(&img, px),
        None => img,
    };
    let pixels = round_corners(&img, key.kind.corner_radius_px());
    Ok(Decoded {
        key,
        pixels,
        decode: t0.elapsed(),
        generated,
    })
}

/// Mittig quadratisch zuschneiden (falls nötig) und auf `px` verkleinern.
fn scale_square(img: &RgbImage, px: u32) -> RgbImage {
    let (w, h) = img.dimensions();
    let s = w.min(h);
    let square = image::imageops::crop_imm(img, (w - s) / 2, (h - s) / 2, s, s).to_image();
    if s == px {
        return square;
    }
    image::imageops::resize(&square, px, px, image::imageops::FilterType::Triangle)
}

pub enum LoadResult {
    Loaded(Decoded),
    /// Nicht mehr gebraucht (aus dem Fenster gescrollt) oder Fehler.
    Dropped(CoverKey),
}

/// Worker-Pool fürs Dekodieren. Vor jedem Auftrag prüft ein Worker, ob das
/// Cover noch gebraucht wird; so laufen beim schnellen Wischen keine
/// veralteten Aufträge auf.
pub struct CoverLoader {
    tx: mpsc::Sender<CoverJob>,
    wanted: Arc<Mutex<HashSet<CoverKey>>>,
}

impl CoverLoader {
    /// `deliver` wird im Worker-Thread aufgerufen und muss das Ergebnis selbst
    /// an den UI-Thread übergeben (z. B. per `slint::invoke_from_event_loop`).
    pub fn new(
        root: PathBuf,
        workers: usize,
        deliver: impl Fn(LoadResult) + Send + Sync + 'static,
    ) -> Self {
        let (tx, rx) = mpsc::channel::<CoverJob>();
        let rx = Arc::new(Mutex::new(rx));
        let wanted: Arc<Mutex<HashSet<CoverKey>>> = Arc::default();
        let deliver = Arc::new(deliver);
        for i in 0..workers {
            let rx = Arc::clone(&rx);
            let wanted = Arc::clone(&wanted);
            let deliver = Arc::clone(&deliver);
            let root = root.clone();
            thread::Builder::new()
                .name(format!("cover-{i}"))
                .spawn(move || {
                    loop {
                        let job = match rx.lock().map(|r| r.recv()) {
                            Ok(Ok(job)) => job,
                            _ => return,
                        };
                        let key = job.key;
                        let still_wanted = wanted.lock().map(|w| w.contains(&key)).unwrap_or(false);
                        if !still_wanted {
                            deliver(LoadResult::Dropped(key));
                            continue;
                        }
                        match load(&root, &job) {
                            Ok(d) => deliver(LoadResult::Loaded(d)),
                            Err(e) => {
                                log::warn!("Cover {key:?} nicht ladbar: {e}");
                                deliver(LoadResult::Dropped(key));
                            }
                        }
                    }
                })
                .expect("Cover-Thread starten");
        }
        Self { tx, wanted }
    }

    /// Ersetzt die Menge der gebrauchten Cover.
    pub fn set_wanted(&self, keys: HashSet<CoverKey>) {
        if let Ok(mut w) = self.wanted.lock() {
            *w = keys;
        }
    }

    pub fn request(&self, job: CoverJob) {
        // Fehler nur, wenn alle Worker beendet sind – dann gibt es nichts zu tun.
        let _ = self.tx.send(job);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BIBI: SampleCover = SampleCover {
        c1: 0x43b9ff,
        c2: 0x2a3aa3,
        hx: 0.11,
        hy: 0.69,
        seed: 7,
    };

    #[test]
    fn rendered_cover_has_size_and_gradient() {
        let img = render_cover(&BIBI, 64);
        assert_eq!(img.dimensions(), (64, 64));
        // oben links heller/blauer Anfang, unten rechts dunkles Ende
        let tl = img.get_pixel(0, 0);
        let br = img.get_pixel(63, 63);
        assert!(tl[2] > br[2]);
    }

    #[test]
    fn figure_art_is_rounded_and_lit() {
        let buf = render_figure_art(0xff5a4e, 0x8e1630, 262);
        assert_eq!((buf.width(), buf.height()), (262, 262));
        let px = buf.as_slice();
        assert_eq!(px[0].a, 0);
        // Lichtpunkt (70 % / 18 %) heller als die Mitte unten
        let light = px[47 * 262 + 183];
        let below = px[230 * 262 + 131];
        assert_eq!(light.a, 255);
        assert!(
            light.r as u32 + light.g as u32 + light.b as u32
                > below.r as u32 + below.g as u32 + below.b as u32
        );
    }

    #[test]
    fn figure_photo_is_cropped_scaled_and_rounded() {
        // 400 × 200: links und rechts je 100 px rot, Mitte (200 × 200) grün
        let img = RgbImage::from_fn(400, 200, |x, _| {
            if (100..300).contains(&x) {
                image::Rgb([0, 200, 0])
            } else {
                image::Rgb([220, 0, 0])
            }
        });
        let buf = render_figure_photo(&img, 262);
        assert_eq!((buf.width(), buf.height()), (262, 262));
        let px = buf.as_slice();
        // Ecken transparent wie bei der Verlaufs-Kachel, Rand mittig deckend
        for (x, y) in [(0, 0), (261, 0), (0, 261), (261, 261)] {
            assert_eq!(px[y * 262 + x].a, 0, "({x},{y})");
        }
        assert_eq!(
            render_figure_art(1, 2, 262).as_slice()[262 * 3 + 3].a,
            px[262 * 3 + 3].a
        );
        // mittig zugeschnitten: auch die Ränder links/rechts sind grün
        for x in [0, 131, 261] {
            let p = px[131 * 262 + x];
            assert_eq!(p.a, 255);
            assert!(p.g > 150 && p.r < 40, "x={x}: {p:?}");
        }
        // schon quadratisch in Zielgröße: unverändert bis auf die Ecken
        let sq = RgbImage::from_pixel(262, 262, image::Rgb([10, 20, 30]));
        let buf = render_figure_photo(&sq, 262);
        assert_eq!(
            buf.as_slice()[131 * 262 + 131],
            Rgba8Pixel::new(10, 20, 30, 255)
        );
    }

    #[test]
    fn figure_photo_loads_png_and_rejects_broken_files() {
        let root = std::env::temp_dir().join(format!("cassetto-test-photo-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let img = RgbImage::from_pixel(300, 300, image::Rgb([1, 2, 3]));
        img.save(root.join("sp-artist-x_262.png")).unwrap();
        let buf = load_figure_photo(&root, "sp-artist-x", 262).unwrap();
        assert_eq!((buf.width(), buf.height()), (262, 262));
        // große Kachel ohne 480er: aus der 262er
        let buf = load_figure_photo(&root, "sp-artist-x", figure_px(true)).unwrap();
        assert_eq!((buf.width(), buf.height()), (420, 420));
        // mit 480er: aus der großen Datei (andere Farbe)
        RgbImage::from_pixel(480, 480, image::Rgb([200, 100, 50]))
            .save(root.join("sp-artist-x_480.png"))
            .unwrap();
        let buf = load_figure_photo(&root, "sp-artist-x", 420).unwrap();
        assert_eq!(
            buf.as_slice()[210 * 420 + 210],
            Rgba8Pixel::new(200, 100, 50, 255)
        );
        // kaputte 480er: aus der 262er (Farbe der 262er)
        fs::write(root.join("sp-artist-x_480.png"), b"kein bild").unwrap();
        let buf = load_figure_photo(&root, "sp-artist-x", 420).unwrap();
        assert_eq!((buf.width(), buf.height()), (420, 420));
        assert_eq!(
            buf.as_slice()[210 * 420 + 210],
            Rgba8Pixel::new(1, 2, 3, 255)
        );
        assert!(load_figure_photo(&root, "fehlt", 262).is_err());
        fs::write(root.join("kaputt_262.png"), b"kein bild").unwrap();
        assert!(load_figure_photo(&root, "kaputt", 262).is_err());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn figure_thumb_is_small_with_its_own_corners() {
        let root = std::env::temp_dir().join(format!("cassetto-test-thumb-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        RgbImage::from_pixel(262, 262, image::Rgb([10, 20, 30]))
            .save(root.join("sp-artist-y_262.png"))
            .unwrap();
        let buf = load_figure_thumb(&root, "sp-artist-y", 72, 22.0).unwrap();
        assert_eq!((buf.width(), buf.height()), (72, 72));
        // Ecke außerhalb des Bogens durchsichtig, Mitte deckend
        assert_eq!(buf.as_slice()[0].a, 0);
        assert_eq!(
            buf.as_slice()[36 * 72 + 36],
            Rgba8Pixel::new(10, 20, 30, 255)
        );
        // Radius 22 bei 72 px: 4 px vom Rand auf der Diagonalen noch außerhalb
        // (bei Kachel-Radius 72·44/262 ≈ 12 wäre das schon deckend)
        assert!(buf.as_slice()[4 * 72 + 4].a < 128);
        assert!(load_figure_thumb(&root, "fehlt", 72, 22.0).is_err());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn render_is_deterministic() {
        let spec = SampleCover::new(0xff5a4e, 0x8e1630, 7);
        assert_eq!(render_cover(&spec, 32), render_cover(&spec, 32));
    }

    #[test]
    fn load_generates_missing_file() {
        let root = std::env::temp_dir().join(format!("cassetto-test-{}", std::process::id()));
        let job = CoverJob {
            key: CoverKey::new(1, CoverKind::Episode, "sample-petro-001"),
            file: "sample-petro-001".into(),
            sample: Some(SampleCover::new(0x9be15d, 0x1f7a4d, 1)),
        };
        let d = load(&root, &job).expect("laden");
        assert!(d.generated);
        assert!(root.join("sample-petro-001_236.png").exists());
        assert_eq!((d.pixels.width(), d.pixels.height()), (236, 236));
        let again = load(&root, &job).expect("laden");
        assert!(!again.generated);
        // Ohne Datei und ohne Beispiel: Fehler (Platzhalter bleibt)
        let real = CoverJob {
            file: "spotify-x".into(),
            sample: None,
            ..job.clone()
        };
        assert!(load(&root, &real).is_err());
        // Ecke transparent, Mitte deckend
        let px = d.pixels.as_slice();
        assert_eq!(px[0].a, 0);
        assert_eq!(px[118 * 236 + 118].a, 255);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn pill_cover_is_scaled_from_the_episode_file_with_its_own_corners() {
        let root = std::env::temp_dir().join(format!("cassetto-test-pill-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        RgbImage::from_pixel(236, 236, image::Rgb([200, 100, 50]))
            .save(root.join("sp-album-1_236.png"))
            .unwrap();
        let job = CoverJob {
            key: CoverKey::new(7, CoverKind::Pill, "sp-album-1"),
            file: "sp-album-1".into(),
            sample: None,
        };
        let d = load(&root, &job).expect("laden");
        assert_eq!((d.pixels.width(), d.pixels.height()), (68, 68));
        let px = d.pixels.as_slice();
        // Ecke außerhalb des 16-px-Bogens transparent, Mitte deckend
        assert_eq!(px[0].a, 0);
        assert_eq!(px[34 * 68 + 34], Rgba8Pixel::new(200, 100, 50, 255));
        // Rand mittig deckend (Bogen nur in den Ecken)
        assert_eq!(px[34 * 68].a, 255);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn empty_or_truncated_sample_cover_is_regenerated() {
        let root = std::env::temp_dir().join(format!("cassetto-test-trunc-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let spec = SampleCover::new(0x9be15d, 0x1f7a4d, 2);
        let job = CoverJob {
            key: CoverKey::new(2, CoverKind::Episode, "sample-petro-002"),
            file: "sample-petro-002".into(),
            sample: Some(spec),
        };
        let path = root.join("sample-petro-002_236.png");
        // leer
        fs::write(&path, b"").unwrap();
        assert!(load(&root, &job).unwrap().generated);
        // abgeschnitten
        let full = fs::read(&path).unwrap();
        fs::write(&path, &full[..full.len() / 3]).unwrap();
        let d = load(&root, &job).unwrap();
        assert!(d.generated);
        assert_eq!(fs::read(&path).unwrap(), full);
        // ensure_all ersetzt leere Dateien
        fs::write(&path, b"").unwrap();
        let samples = vec![(Arc::<str>::from("sample-petro-002"), spec)];
        let (made, _) = ensure_all(&root, &samples).unwrap();
        assert!(made >= 1);
        assert!(non_empty(&path));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn coverage_inside_outside_and_edge() {
        let (w, h, r) = (100, 100, 20.0);
        // Ecken außen: transparent
        for (x, y) in [(0, 0), (99, 0), (0, 99), (99, 99)] {
            assert_eq!(corner_coverage(x, y, w, h, r), 0.0, "({x},{y})");
        }
        // Mitte, Kantenmitte und knapp innerhalb des Kreises: deckend
        for (x, y) in [(50, 50), (0, 50), (50, 0), (99, 50), (10, 10)] {
            assert_eq!(corner_coverage(x, y, w, h, r), 1.0, "({x},{y})");
        }
        // Auf dem Kreisbogen: teilweise
        // Pixelmitte (6.5, 6.5) → Abstand zum Mittelpunkt (20, 20) = 19.09 → 1.0 (innen)
        // Pixelmitte (5.5, 5.5) → 20.51 → (20 - 20.51 + 0.5) = 0
        let a = corner_coverage(6, 5, w, h, r);
        assert!(a > 0.0 && a < 1.0, "Kante {a}");
        // Ohne Radius alles deckend
        assert_eq!(corner_coverage(0, 0, w, h, 0.0), 1.0);
    }

    #[test]
    fn coverage_is_symmetric() {
        let (w, h, r) = (64, 48, 12.0);
        for y in 0..h {
            for x in 0..w {
                let a = corner_coverage(x, y, w, h, r);
                assert_eq!(a, corner_coverage(w - 1 - x, y, w, h, r));
                assert_eq!(a, corner_coverage(x, h - 1 - y, w, h, r));
            }
        }
    }

    #[test]
    fn round_corners_premultiplies_and_keeps_center() {
        let img = RgbImage::from_pixel(40, 40, image::Rgb([200, 100, 50]));
        let buf = round_corners(&img, 10.0);
        let px = buf.as_slice();
        assert_eq!(px[0], Rgba8Pixel::new(0, 0, 0, 0));
        assert_eq!(px[20 * 40 + 20], Rgba8Pixel::new(200, 100, 50, 255));
        // Teildeckende Pixel: Farbe ≤ Alpha-Anteil (vormultipliziert)
        for p in px {
            let a = p.a as f32 / 255.0;
            assert!(p.r as f32 <= 200.0 * a + 1.0);
        }
    }

    #[test]
    fn radius_matches_slint() {
        assert_eq!(CoverKind::Episode.corner_radius_px(), 28.0);
        assert_eq!(
            CoverKind::Player.corner_radius_px(),
            CoverKind::Resume.corner_radius_px()
        );
        assert_eq!(CoverKind::Pill.corner_radius_px(), 16.0);
        let r = CoverKind::Resume.corner_radius_px();
        assert!((r - 35.12).abs() < 0.01, "{r}");
    }
}
