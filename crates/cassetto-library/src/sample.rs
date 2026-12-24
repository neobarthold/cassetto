//! Beispiel-Bibliothek aus `docs/prototyp.html`: 7 Figuren, 614 Folgen mit
//! je 8–14 Kapiteln, Hörstand wie im Prototyp (die ersten Folgen gehört, die
//! nächste zu 42 % angefangen). Wird angelegt, wenn die Bibliothek leer ist
//! und die simulierte Quelle läuft, damit das Gerät sofort bedienbar ist.

use rusqlite::params;

use crate::{Library, Result};

/// Herkunft der Beispiel-Figuren (`characters.source_kind`).
pub const SOURCE_KIND: &str = "sample";

#[derive(Debug, Clone, Copy)]
pub struct SampleFigure {
    pub id: &'static str,
    pub name: &'static str,
    pub mono: &'static str,
    pub c1: u32,
    pub c2: u32,
    pub count: u32,
    pub heard: u32,
}

pub const FIGURES: [SampleFigure; 7] = [
    SampleFigure {
        id: "d3k",
        name: "Die drei ??? Kids",
        mono: "???",
        c1: 0xff5a4e,
        c2: 0x8e1630,
        count: 92,
        heard: 23,
    },
    SampleFigure {
        id: "bibi",
        name: "Bibi Blocksberg",
        mono: "Bi",
        c1: 0x43b9ff,
        c2: 0x2a3aa3,
        count: 148,
        heard: 61,
    },
    SampleFigure {
        id: "benj",
        name: "Benjamin Blümchen",
        mono: "Be",
        c1: 0xffb547,
        c2: 0xc2410c,
        count: 156,
        heard: 12,
    },
    SampleFigure {
        id: "conni",
        name: "Conni",
        mono: "Co",
        c1: 0xff7eb6,
        c2: 0x9d1f5a,
        count: 64,
        heard: 30,
    },
    SampleFigure {
        id: "pumu",
        name: "Pumuckl",
        mono: "Pu",
        c1: 0xff8a3d,
        c2: 0x7c2d12,
        count: 104,
        heard: 4,
    },
    SampleFigure {
        id: "sam",
        name: "Feuerwehrmann Sam",
        mono: "Sa",
        c1: 0xf05252,
        c2: 0x3b3f4a,
        count: 38,
        heard: 9,
    },
    SampleFigure {
        id: "petro",
        name: "Petronella Apfelmus",
        mono: "Pe",
        c1: 0x9be15d,
        c2: 0x1f7a4d,
        count: 12,
        heard: 2,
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

/// Titel wie `ep()` im Prototyp.
pub fn title(fig: &SampleFigure, n: u32) -> &'static str {
    TITLES[((n * 7 + fig.count) as usize) % TITLES.len()]
}

/// Dauer in ms wie im Prototyp (38–61 min).
pub fn duration_ms(n: u32) -> i64 {
    (38 + ((n * 13) % 24)) as i64 * 60_000
}

/// Kapiteldauern: 8–14 Kapitel (Prototyp: 8 + n % 7), ungleich lang,
/// Summe genau [`duration_ms`].
pub fn chapter_durations(n: u32) -> Vec<i64> {
    let count = 8 + (n % 7) as usize;
    let weights: Vec<i64> = (0..count)
        .map(|i| 10 + ((n as i64 * 31 + i as i64 * 17) % 7))
        .collect();
    let total_w: i64 = weights.iter().sum();
    let total = duration_ms(n);
    let mut out: Vec<i64> = weights.iter().map(|w| total * w / total_w).collect();
    let rest = total - out.iter().sum::<i64>();
    *out.last_mut().expect("mindestens 8 Kapitel") += rest;
    out
}

pub fn cover_key(fig: &SampleFigure, n: u32) -> String {
    format!("sample-{}-{n:03}", fig.id)
}

/// Lichtpunkt des Cover-Verlaufs (0..1) wie im Prototyp.
pub fn light(n: u32) -> (f32, f32) {
    (
        ((n * 37) % 100) as f32 / 100.0,
        ((n * 53) % 90) as f32 / 100.0,
    )
}

/// Kapitel und Stelle für einen Anteil der Folge.
pub fn locate(durations: &[i64], at_ms: i64) -> (i64, i64) {
    let mut start = 0;
    for (i, d) in durations.iter().enumerate() {
        if at_ms < start + d {
            return (i as i64, at_ms - start);
        }
        start += d;
    }
    let last = durations.len().saturating_sub(1);
    (last as i64, durations.last().copied().unwrap_or(0))
}

/// Legt die Beispiel-Bibliothek an (eine Transaktion, ≈ 0,1 s am Mac).
pub fn seed(lib: &mut Library, now: i64) -> Result<()> {
    lib.writable()?;
    let tx = lib.conn.transaction()?;
    for (fi, fig) in FIGURES.iter().enumerate() {
        tx.execute(
            "INSERT INTO characters (name, sort, color1, color2, monogram, source_kind, source_ref)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                fig.name,
                fi as i64,
                fig.c1,
                fig.c2,
                fig.mono,
                SOURCE_KIND,
                format!("sample:{}", fig.id)
            ],
        )?;
        let character_id = tx.last_insert_rowid();
        for n in 1..=fig.count {
            let chapters = chapter_durations(n);
            tx.execute(
                "INSERT INTO episodes (character_id, source_uri, title, number, release_date, duration_ms, track_count, cover_key, added_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    character_id,
                    format!("sample:{}:{n}", fig.id),
                    title(fig, n),
                    n as i64,
                    format!("{:04}-01-01", 1990 + n / 6),
                    duration_ms(n),
                    chapters.len() as i64,
                    cover_key(fig, n),
                    now
                ],
            )?;
            let episode_id = tx.last_insert_rowid();
            {
                let mut st = tx.prepare_cached(
                    "INSERT INTO tracks (episode_id, idx, uri, title, duration_ms) VALUES (?1, ?2, ?3, ?4, ?5)",
                )?;
                for (i, d) in chapters.iter().enumerate() {
                    st.execute(params![
                        episode_id,
                        i as i64,
                        format!("sample:{}:{n}:{}", fig.id, i + 1),
                        format!("Kapitel {}", i + 1),
                        d
                    ])?;
                }
            }
            if n <= fig.heard {
                tx.execute(
                    "INSERT INTO progress (episode_id, track_index, position_ms, finished, updated_at)
                     VALUES (?1, 0, 0, 1, ?2)",
                    params![episode_id, now - 86_400 * (fig.heard - n + 1) as i64],
                )?;
            } else if n == fig.heard + 1 {
                // 42 % gehört; die drei ??? Kids zuletzt (wie der Startzustand
                // im Prototyp: diese Folge steht in der „läuft gerade“-Pill)
                let (track, pos) = locate(&chapters, duration_ms(n) * 42 / 100);
                tx.execute(
                    "INSERT INTO progress (episode_id, track_index, position_ms, finished, updated_at)
                     VALUES (?1, ?2, ?3, 0, ?4)",
                    params![episode_id, track, pos, now - 600 - 3600 * fi as i64],
                )?;
            }
        }
    }
    tx.commit()?;
    log::info!(
        "Beispiel-Bibliothek angelegt: {} Figuren, {} Folgen",
        FIGURES.len(),
        FIGURES.iter().map(|f| f.count).sum::<u32>()
    );
    Ok(())
}

/// Figur der Beispiel-Bibliothek zu einer Figur aus der Datenbank.
pub fn figure_for(source_ref: Option<&str>) -> Option<&'static SampleFigure> {
    let id = source_ref?.strip_prefix("sample:")?;
    FIGURES.iter().find(|f| f.id == id)
}
