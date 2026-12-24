//! Beispielkatalog für die simulierte Quelle (`source = "fake"`): die
//! Suchtreffer aus dem Prototyp (Die Schule der magischen Tiere, Kokosnuss,
//! Leo Lausemaus, Paw Patrol, Sternenschweif …) plus die Figuren der
//! Beispiel-Bibliothek. Jede Figur hat nummerierte Folgen mit Kapiteln, dazu
//! zwei Lieder-Alben und eine Sammelbox (damit der Filter etwas zu tun hat).
//! Cover liefert der Katalog nicht: Das Gerät erzeugt Beispiel-Cover in den
//! Farben der Figur (wie bei der Beispiel-Bibliothek, `source_kind = sample`).
//!
//! Einschlafhörbücher: [`SLEEP_ALBUMS`] sind ruhige Beispiel-Alben für die
//! Albensuche ([`CatalogProvider::search_albums`]). Ihre Cover entstehen hier
//! (Verlauf in Nachtfarben), denn die Figur „Einschlafen“ ist keine
//! Beispiel-Figur und bekommt am Gerät keine erzeugten Cover.
//!
//! „Neue Folge erscheint“ lässt sich simulieren: [`SampleCatalog::grow`]
//! (Tests) bzw. `CASSETTO_SAMPLE_GROW=<n>` (n zusätzliche Folgen je Figur).

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use cassetto_library::sample as lib_sample;

use crate::{Album, AlbumTrack, Artist, CatalogError, CatalogProvider, FoundAlbum};

#[derive(Debug, Clone, Copy)]
pub struct SampleArtist {
    pub id: &'static str,
    pub name: &'static str,
    pub mono: &'static str,
    pub c1: u32,
    pub c2: u32,
    pub count: u32,
}

/// Treffer aus dem Prototyp (`RESULTS`) und weitere Beispiele.
pub const ARTISTS: &[SampleArtist] = &[
    SampleArtist {
        id: "sm",
        name: "Die Schule der magischen Tiere",
        mono: "Sm",
        c1: 0x7c5cff,
        c2: 0x2b1a73,
        count: 24,
    },
    SampleArtist {
        id: "ko",
        name: "Der kleine Drache Kokosnuss",
        mono: "Ko",
        c1: 0x2dd4bf,
        c2: 0x0f5a63,
        count: 32,
    },
    SampleArtist {
        id: "leo",
        name: "Leo Lausemaus",
        mono: "Le",
        c1: 0xc084fc,
        c2: 0x5b2a86,
        count: 41,
    },
    SampleArtist {
        id: "paw",
        name: "Paw Patrol",
        mono: "Pa",
        c1: 0x3b82f6,
        c2: 0xb91c1c,
        count: 60,
    },
    SampleArtist {
        id: "stern",
        name: "Sternenschweif",
        mono: "St",
        c1: 0xf9a8d4,
        c2: 0x6d28d9,
        count: 70,
    },
    SampleArtist {
        id: "bobo",
        name: "Bobo Siebenschläfer",
        mono: "Bo",
        c1: 0xfbbf24,
        c2: 0x92400e,
        count: 18,
    },
    SampleArtist {
        id: "tina",
        name: "Bibi & Tina",
        mono: "Ti",
        c1: 0x34d399,
        c2: 0x065f46,
        count: 40,
    },
];

const TITLES: [&str; 20] = [
    "Das Rätsel am See",
    "Der verschwundene Schlüssel",
    "Ein Gespenst im Garten",
    "Der geheime Tunnel",
    "Sturm auf der Insel",
    "Das große Sommerfest",
    "Die Spur im Schnee",
    "Ein neuer Freund",
    "Der Zirkus ist da",
    "Die alte Schatzkarte",
    "Abenteuer im Zoo",
    "Das große Rennen",
    "Die Erfindung",
    "Ferien am Meer",
    "Der Wackelzahn",
    "Nachts im Wald",
    "Das Baumhaus",
    "Der Drachenflug",
    "Ein Tag auf dem Hof",
    "Die verlorene Krone",
];

pub struct SampleCatalog {
    grow: Arc<AtomicU32>,
}

impl Default for SampleCatalog {
    fn default() -> Self {
        let extra = std::env::var("CASSETTO_SAMPLE_GROW")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        Self::with_extra(extra)
    }
}

/// Figur des Katalogs: eigene Beispiele und die der Beispiel-Bibliothek.
fn all() -> impl Iterator<Item = SampleArtist> {
    ARTISTS
        .iter()
        .copied()
        .chain(lib_sample::FIGURES.iter().map(|f| SampleArtist {
            id: f.id,
            name: f.name,
            mono: f.mono,
            c1: f.c1,
            c2: f.c2,
            count: f.count,
        }))
}

pub fn find(id: &str) -> Option<SampleArtist> {
    all().find(|a| a.id == id)
}

/// Ein ruhiges Beispiel-Album (Einschlafhörbücher).
#[derive(Debug, Clone, Copy)]
pub struct SleepAlbum {
    pub id: &'static str,
    pub name: &'static str,
    pub artist: &'static str,
    /// Länge der Kapitel in Minuten
    pub chapters: &'static [u32],
    /// zusätzliche Suchwörter
    pub tags: &'static str,
    /// Farben des erzeugten Covers
    pub c1: u32,
    pub c2: u32,
}

/// Ruhige Beispiel-Alben (wie im Konzept-Mockup, docs/einschlafhoerbuch.html).
pub const SLEEP_ALBUMS: &[SleepAlbum] = &[
    SleepAlbum {
        id: "mondbaer",
        name: "Mondbär – Gute-Nacht-Geschichten",
        artist: "Mondbär",
        chapters: &[7, 6, 7, 6, 7, 6, 7, 6],
        tags: "gute nacht einschlafen schlafen",
        c1: 0x7c5cff,
        c2: 0x2b1a73,
    },
    SleepAlbum {
        id: "wald",
        name: "Leise Waldgeschichten",
        artist: "Erzählt von Anna Linde",
        chapters: &[3, 3, 4, 3, 3, 3, 3, 4, 3, 3, 3, 3],
        tags: "einschlafen schlafen ruhig wald",
        c1: 0x34d399,
        c2: 0x065f46,
    },
    SleepAlbum {
        id: "meer",
        name: "Traumreise ans Meer",
        artist: "Kinder-Traumreisen",
        chapters: &[5, 5, 5, 5, 5],
        tags: "einschlafen schlafen traumreise entspannung",
        c1: 0x43b9ff,
        c2: 0x2a3aa3,
    },
    SleepAlbum {
        id: "stern",
        name: "Sternenschiff",
        artist: "Die Sternenschiff-Crew",
        chapters: &[5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5],
        tags: "einschlafen schlafen sterne weltraum",
        c1: 0xf9a8d4,
        c2: 0x6d28d9,
    },
    SleepAlbum {
        id: "fuchs",
        name: "Schlaf gut, kleiner Fuchs",
        artist: "Lena Sommer",
        chapters: &[7, 7, 7, 7, 7, 6],
        tags: "gute nacht einschlafen",
        c1: 0xff8a3d,
        c2: 0x7c2d12,
    },
    SleepAlbum {
        id: "ruhe",
        name: "Meditation für Kinder",
        artist: "Kleine Ruhepause",
        chapters: &[4, 3, 4, 3, 4, 3, 4, 3, 4, 3],
        tags: "einschlafen entspannung ruhig",
        c1: 0x2dd4bf,
        c2: 0x0f5a63,
    },
];

/// Präfix der URIs der Beispiel-Alben für Einschlafhörbücher
const SLEEP_URI: &str = "sample:sleep:";

pub fn sleep_album(id: &str) -> Option<SleepAlbum> {
    SLEEP_ALBUMS.iter().copied().find(|a| a.id == id)
}

fn sleep_found(a: &SleepAlbum) -> FoundAlbum {
    FoundAlbum {
        album: Album {
            id: a.id.into(),
            uri: format!("{SLEEP_URI}{}", a.id),
            name: a.name.into(),
            release_date: Some("2024-10-01".into()),
            total_tracks: a.chapters.len() as u32,
            image_url: None,
        },
        artist: a.artist.into(),
    }
}

/// Cover eines Beispiel-Albums: Verlauf von oben links nach unten rechts mit
/// einem hellen Mond (PNG, 480 px).
pub fn sleep_cover(a: &SleepAlbum) -> Vec<u8> {
    const PX: u32 = 480;
    let rgb = |c: u32| {
        [
            (c >> 16) as f32,
            ((c >> 8) & 0xff) as f32,
            (c & 0xff) as f32,
        ]
    };
    let (c1, c2) = (rgb(a.c1), rgb(a.c2));
    let img = image::RgbImage::from_fn(PX, PX, |x, y| {
        let t = (x + y) as f32 / (2 * PX) as f32;
        let (dx, dy) = (x as f32 - 330.0, y as f32 - 150.0);
        let (ex, ey) = (x as f32 - 362.0, y as f32 - 128.0);
        // Sichel: Kreis ohne versetzten Kreis
        let moon = dx * dx + dy * dy < 70.0 * 70.0 && ex * ex + ey * ey >= 62.0 * 62.0;
        if moon {
            return image::Rgb([255, 244, 214]);
        }
        image::Rgb(std::array::from_fn(|i| {
            (c1[i] * (1.0 - t) + c2[i] * t) as u8
        }))
    });
    let mut out = Vec::new();
    // in den Speicher schreiben scheitert nicht
    let _ = image::DynamicImage::ImageRgb8(img)
        .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png);
    out
}

/// Lieder-Alben und Sammelbox je Figur (fallen beim Filter weg).
const EXTRA_ALBUMS: [&str; 3] = ["Das Liederalbum", "Die größten Hits", "Folgen 1-3"];

impl SampleCatalog {
    pub fn with_extra(extra: u32) -> Self {
        Self {
            grow: Arc::new(AtomicU32::new(extra)),
        }
    }

    /// Zähler „zusätzliche Folgen je Figur“ (simuliert neue Veröffentlichungen).
    pub fn grow(&self) -> Arc<AtomicU32> {
        self.grow.clone()
    }

    fn count(&self, a: &SampleArtist) -> u32 {
        a.count + self.grow.load(Ordering::SeqCst)
    }

    /// Farben und Kürzel einer Katalog-Figur.
    pub fn style(id: &str) -> Option<(u32, u32, &'static str)> {
        find(id).map(|a| (a.c1, a.c2, a.mono))
    }
}

fn episode_title(a: &SampleArtist, n: u32) -> String {
    let t = TITLES[((n * 7 + a.count) as usize) % TITLES.len()];
    format!("Folge {n}: {t}")
}

impl CatalogProvider for SampleCatalog {
    fn source_kind(&self) -> &'static str {
        lib_sample::SOURCE_KIND
    }

    fn label(&self) -> &'static str {
        "Beispielkatalog"
    }

    fn artist_ref(&self, artist_id: &str) -> String {
        format!("sample:{artist_id}")
    }

    fn artist_id_from_ref<'a>(&self, source_ref: &'a str) -> Option<&'a str> {
        source_ref.strip_prefix("sample:")
    }

    fn search_artists(&self, query: &str) -> Result<Vec<Artist>, CatalogError> {
        let q = query.trim().to_lowercase();
        let words: Vec<&str> = q.split_whitespace().filter(|w| w.len() > 2).collect();
        Ok(all()
            .filter(|a| {
                let name = a.name.to_lowercase();
                q.is_empty() || name.contains(&q) || words.iter().any(|w| name.contains(w))
            })
            .take(10)
            .map(|a| Artist {
                id: a.id.into(),
                name: a.name.into(),
                image_url: None,
                album_count: Some(self.count(&a) + EXTRA_ALBUMS.len() as u32),
                genres: vec!["Hörspiel".into()],
            })
            .collect())
    }

    fn artist_albums(&self, artist_id: &str) -> Result<Vec<Album>, CatalogError> {
        let a = find(artist_id).ok_or(CatalogError::NotFound)?;
        let count = self.count(&a);
        // Neueste zuerst, wie Spotify
        let mut out: Vec<Album> = (1..=count)
            .rev()
            .map(|n| Album {
                id: format!("{}-{n}", a.id),
                uri: format!("sample:{}:{n}", a.id),
                name: episode_title(&a, n),
                release_date: Some(format!("{:04}-{:02}-01", 2005 + n / 8, 1 + n % 12)),
                total_tracks: lib_sample::chapter_durations(n).len() as u32,
                image_url: None,
            })
            .collect();
        for (i, name) in EXTRA_ALBUMS.iter().enumerate() {
            out.insert(
                (i * 2).min(out.len()),
                Album {
                    id: format!("{}-x{i}", a.id),
                    uri: format!("sample:{}:x{i}", a.id),
                    name: format!("{} – {name}", a.name),
                    release_date: Some(format!("{:04}-06-01", 2010 + i)),
                    total_tracks: 12,
                    image_url: None,
                },
            );
        }
        Ok(out)
    }

    fn search_albums(&self, query: &str) -> Result<Vec<FoundAlbum>, CatalogError> {
        let q = query.trim().to_lowercase();
        let words: Vec<&str> = q.split_whitespace().filter(|w| w.len() > 2).collect();
        Ok(SLEEP_ALBUMS
            .iter()
            .filter(|a| {
                let text = format!("{} {} {}", a.name, a.artist, a.tags).to_lowercase();
                q.is_empty() || text.contains(&q) || words.iter().any(|w| text.contains(w))
            })
            .take(10)
            .map(sleep_found)
            .collect())
    }

    fn album(&self, album_id: &str) -> Result<FoundAlbum, CatalogError> {
        sleep_album(album_id)
            .map(|a| sleep_found(&a))
            .ok_or(CatalogError::NotFound)
    }

    fn album_tracks(&self, album: &Album) -> Result<Vec<AlbumTrack>, CatalogError> {
        if let Some(id) = album.uri.strip_prefix(SLEEP_URI) {
            let a = sleep_album(id).ok_or(CatalogError::NotFound)?;
            return Ok(a
                .chapters
                .iter()
                .enumerate()
                .map(|(i, m)| AlbumTrack {
                    uri: format!("{}:{}", album.uri, i + 1),
                    name: format!("Kapitel {}", i + 1),
                    duration_ms: i64::from(*m) * 60_000,
                })
                .collect());
        }
        let n: u32 = album
            .id
            .rsplit('-')
            .next()
            .and_then(|n| n.parse().ok())
            .unwrap_or(1);
        Ok(lib_sample::chapter_durations(n)
            .into_iter()
            .enumerate()
            .map(|(i, d)| AlbumTrack {
                uri: format!("{}:{}", album.uri, i + 1),
                name: format!("Kapitel {}", i + 1),
                duration_ms: d,
            })
            .collect())
    }

    fn cover(&self, album: &Album) -> Result<Option<Vec<u8>>, CatalogError> {
        // Einschlafhörbücher: Cover hier erzeugen (die Figur „Einschlafen“
        // ist keine Beispiel-Figur, das Gerät erzeugt ihr keine)
        Ok(album
            .uri
            .strip_prefix(SLEEP_URI)
            .and_then(sleep_album)
            .map(|a| sleep_cover(&a)))
    }

    fn cover_key(&self, artist_id: &str, album: &Album, number: Option<i64>) -> String {
        match number {
            Some(n) => format!("sample-{artist_id}-{n:03}"),
            None => format!("sample-{artist_id}-{}", album.id),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_like_prototype() {
        let c = SampleCatalog::with_extra(0);
        let r = c.search_artists("kokosnuss").unwrap();
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].name, "Der kleine Drache Kokosnuss");
        assert_eq!(r[0].album_count, Some(35));
        assert!(c.search_artists("").unwrap().len() >= 6);
        // Wörter einzeln (wie im Prototyp)
        let r = c.search_artists("magische schule").unwrap();
        assert_eq!(r[0].id, "sm");
        // Figur der Beispiel-Bibliothek ist auch dabei
        assert!(
            c.search_artists("bibi")
                .unwrap()
                .iter()
                .any(|a| a.id == "bibi")
        );
    }

    #[test]
    fn sleep_albums_are_found_and_have_chapters_and_covers() {
        let c = SampleCatalog::with_extra(0);
        assert_eq!(c.search_albums("").unwrap().len(), SLEEP_ALBUMS.len());
        let r = c.search_albums("einschlafen").unwrap();
        assert!(r.len() >= 4);
        let r = c.search_albums("Mondbär").unwrap();
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].album.name, "Mondbär – Gute-Nacht-Geschichten");
        assert_eq!(r[0].album.total_tracks, 8);
        let a = c.album("meer").unwrap();
        assert_eq!(a.album.uri, "sample:sleep:meer");
        let tracks = c.album_tracks(&a.album).unwrap();
        assert_eq!(tracks.len(), 5);
        assert_eq!(
            tracks.iter().map(|t| t.duration_ms).sum::<i64>(),
            25 * 60_000
        );
        let png = c.cover(&a.album).unwrap().unwrap();
        assert!(png.starts_with(b"\x89PNG"));
        assert_eq!(c.album("nope"), Err(CatalogError::NotFound));
        // Figuren-Alben behalten ihre Kapitel und bekommen kein Cover
        let ko = &c.artist_albums("ko").unwrap()[1];
        assert!(c.cover(ko).unwrap().is_none());
    }

    #[test]
    fn albums_grow() {
        let c = SampleCatalog::with_extra(0);
        assert_eq!(c.artist_albums("ko").unwrap().len(), 35);
        c.grow().fetch_add(1, Ordering::SeqCst);
        let albums = c.artist_albums("ko").unwrap();
        assert_eq!(albums.len(), 36);
        assert!(albums.iter().any(|a| a.name.starts_with("Folge 33:")));
        let tracks = c.album_tracks(&albums[1]).unwrap();
        assert!(tracks.len() >= 8);
        assert!(matches!(
            c.artist_albums("nope"),
            Err(CatalogError::NotFound)
        ));
    }
}
