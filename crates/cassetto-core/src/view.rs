//! Bibliothek im Speicher des UI-Threads: Figuren, Folgen, Hörstand.
//! Beim Start einmal aus SQLite gelesen; danach kommen Änderungen am
//! Hörstand als Ereignis vom Player-Thread ([`LibraryView::update_progress`]).
//! So liest „Figur öffnen“ nie aus der Datenbank.

use std::collections::HashMap;
use std::sync::Arc;

use cassetto_library::{
    Character, Episode, Library, Progress, ResumeChoice, Settings, choose_resume, sample,
    start_point,
};

use crate::covers::{CoverJob, CoverKey, CoverKind, SampleCover};

pub struct FigureData {
    pub ch: Character,
    pub episodes: Vec<Episode>,
    /// Figur der Beispiel-Bibliothek (Cover werden erzeugt)
    pub sample: bool,
}

pub struct LibraryView {
    pub figures: Vec<FigureData>,
    progress: HashMap<i64, Progress>,
    /// Anteil gehört (0..1) je angefangener Folge
    fractions: HashMap<i64, f32>,
    index: HashMap<i64, (usize, usize)>,
    pub settings: Settings,
}

/// Anteil der Folge bis Kapitel/Stelle.
pub fn fraction(durations: &[i64], track: i64, pos: i64) -> f32 {
    let total: i64 = durations.iter().sum();
    if total <= 0 {
        return 0.0;
    }
    let before: i64 = durations.iter().take(track.max(0) as usize).sum();
    ((before + pos) as f64 / total as f64).clamp(0.0, 1.0) as f32
}

impl LibraryView {
    /// Ohne Figuren (Bibliothek nicht lesbar).
    pub fn empty() -> Self {
        Self {
            figures: Vec::new(),
            progress: HashMap::new(),
            fractions: HashMap::new(),
            index: HashMap::new(),
            settings: Settings::default(),
        }
    }

    pub fn load(lib: &Library) -> cassetto_library::Result<Self> {
        let mut figures = Vec::new();
        for ch in lib.characters(false)? {
            let episodes = lib.episodes(ch.id, false)?;
            // alle Folgen ausgeblendet: Figur gar nicht zeigen
            if episodes.is_empty() {
                continue;
            }
            let sample = ch.source_kind == sample::SOURCE_KIND;
            figures.push(FigureData {
                ch,
                episodes,
                sample,
            });
        }
        let mut v = Self {
            figures,
            progress: HashMap::new(),
            fractions: HashMap::new(),
            index: HashMap::new(),
            settings: lib.settings()?,
        };
        for (fi, f) in v.figures.iter().enumerate() {
            for (i, e) in f.episodes.iter().enumerate() {
                v.index.insert(e.id, (fi, i));
            }
        }
        for p in lib.all_progress()?.into_values() {
            v.update_progress(p, lib);
        }
        Ok(v)
    }

    pub fn locate(&self, episode_id: i64) -> Option<(usize, usize)> {
        self.index.get(&episode_id).copied()
    }

    pub fn episode(&self, fi: usize, i: usize) -> Option<&Episode> {
        self.figures.get(fi)?.episodes.get(i)
    }

    pub fn update_progress(&mut self, p: Progress, lib: &Library) {
        if !p.finished && (p.track_index > 0 || p.position_ms > 0) {
            let durations: Vec<i64> = lib
                .tracks(p.episode_id)
                .unwrap_or_default()
                .iter()
                .map(|t| t.duration_ms)
                .collect();
            let f = if durations.is_empty() {
                let d = self
                    .locate(p.episode_id)
                    .and_then(|(fi, i)| self.episode(fi, i))
                    .map_or(0, |e| e.duration_ms);
                fraction(&[d], 0, p.position_ms)
            } else {
                fraction(&durations, p.track_index, p.position_ms)
            };
            self.fractions.insert(p.episode_id, f);
        } else {
            self.fractions.remove(&p.episode_id);
        }
        self.progress.insert(p.episode_id, p);
    }

    pub fn heard_count(&self, fi: usize) -> usize {
        self.figures[fi]
            .episodes
            .iter()
            .filter(|e| self.progress.get(&e.id).is_some_and(|p| p.finished))
            .count()
    }

    /// (gehört, angefangen-Anteil) für eine Kachel.
    pub fn tile_state(&self, episode_id: i64, now: i64) -> (bool, f32) {
        let p = self.progress.get(&episode_id);
        let heard = p.is_some_and(|p| p.finished);
        let valid = !start_point(p, now, self.settings.resume_hours).is_beginning();
        let f = if valid {
            self.fractions.get(&episode_id).copied().unwrap_or(0.0)
        } else {
            0.0
        };
        (heard, f)
    }

    pub fn resume(&self, fi: usize, now: i64) -> Option<ResumeChoice> {
        choose_resume(
            &self.figures[fi].episodes,
            &self.progress,
            now,
            self.settings.resume_hours,
        )
    }

    /// Zuletzt gehörte Folge (für die „läuft gerade“-Pill nach dem Start).
    pub fn last_played(&self) -> Option<i64> {
        self.progress
            .values()
            .filter(|p| self.index.contains_key(&p.episode_id))
            .max_by_key(|p| (p.updated_at, p.episode_id))
            .map(|p| p.episode_id)
    }

    /// Angezeigte Folgennummer: Nummer aus der Bibliothek, sonst Position.
    pub fn display_num(e: &Episode, index: usize) -> String {
        e.number
            .map_or_else(|| (index + 1).to_string(), |n| n.to_string())
    }

    /// Lichtpunkt des Platzhalter-Verlaufs.
    pub fn light(index: usize) -> (f32, f32) {
        sample::light(index as u32 + 1)
    }

    /// Cache-Schlüssel des Covers einer Folge (nach ID), falls sie eins hat.
    pub fn cover_key_of(&self, episode_id: i64, kind: CoverKind) -> Option<CoverKey> {
        let (fi, i) = self.locate(episode_id)?;
        let e = self.episode(fi, i)?;
        Some(CoverKey::new(e.id, kind, e.cover_key.as_deref()?))
    }

    /// Passt ein (früher erzeugter) Schlüssel noch zur Bibliothek? Nein, wenn
    /// die Folge fehlt oder inzwischen ein anderes Cover hat.
    pub fn cover_key_valid(&self, key: &CoverKey) -> bool {
        self.cover_key_of(key.episode, key.kind) == Some(*key)
    }

    pub fn cover_job(&self, fi: usize, i: usize, kind: CoverKind) -> Option<CoverJob> {
        let f = self.figures.get(fi)?;
        let e = f.episodes.get(i)?;
        let cover_key = e.cover_key.as_deref()?;
        let file: Arc<str> = cover_key.into();
        let sample = f.sample.then(|| {
            SampleCover::new(
                f.ch.color1,
                f.ch.color2,
                e.number.unwrap_or(i as i64 + 1) as u32,
            )
        });
        Some(CoverJob {
            key: CoverKey::new(e.id, kind, cover_key),
            file,
            sample,
        })
    }

    /// Alle Beispiel-Cover (zum Erzeugen im Hintergrund).
    pub fn sample_covers(&self) -> Vec<(Arc<str>, SampleCover)> {
        let mut out = Vec::new();
        for (fi, f) in self.figures.iter().enumerate() {
            if !f.sample {
                continue;
            }
            for i in 0..f.episodes.len() {
                if let Some(job) = self.cover_job(fi, i, CoverKind::Episode)
                    && let Some(s) = job.sample
                {
                    out.push((job.file, s));
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000;

    #[test]
    fn view_of_sample_library() {
        let mut lib = Library::open_in_memory().unwrap();
        sample::seed(&mut lib, NOW).unwrap();
        let mut v = LibraryView::load(&lib).unwrap();
        assert_eq!(v.figures.len(), 7);
        assert_eq!(v.figures[2].episodes.len(), 156);
        assert_eq!(v.heard_count(0), 23);
        let r = v.resume(0, NOW).unwrap();
        let (fi, i) = v.locate(r.episode_id).unwrap();
        assert_eq!((fi, i), (0, 23));
        let (heard, f) = v.tile_state(r.episode_id, NOW);
        assert!(!heard);
        assert!((f - 0.42).abs() < 0.01, "{f}");
        assert_eq!(v.tile_state(v.figures[0].episodes[0].id, NOW), (true, 0.0));
        assert_eq!(v.last_played(), Some(r.episode_id));
        assert_eq!(v.sample_covers().len(), 614);
        let job = v.cover_job(0, 23, CoverKind::Player).unwrap();
        assert_eq!(&*job.file, "sample-d3k-024");

        // Fortschritt kommt vom Player: Kachel und Kopf folgen
        let id = v.figures[0].episodes[30].id;
        v.update_progress(
            Progress {
                episode_id: id,
                track_index: 1,
                position_ms: 1000,
                finished: false,
                updated_at: NOW + 10,
            },
            &lib,
        );
        assert!(v.tile_state(id, NOW + 10).1 > 0.0);
        assert_eq!(v.resume(0, NOW + 10).unwrap().episode_id, id);
        v.update_progress(
            Progress {
                episode_id: id,
                track_index: 0,
                position_ms: 0,
                finished: true,
                updated_at: NOW + 20,
            },
            &lib,
        );
        assert_eq!(v.tile_state(id, NOW + 20), (true, 0.0));
        assert_eq!(v.heard_count(0), 24);
    }

    #[test]
    fn reused_episode_id_with_new_cover_invalidates_key() {
        use cassetto_library::{NewCharacter, NewEpisode};
        let lib = Library::open_in_memory().unwrap();
        let add = |lib: &Library, cover: &str| {
            let ch = lib
                .add_character(&NewCharacter {
                    name: "Figur".into(),
                    source_kind: "spotify".into(),
                    ..Default::default()
                })
                .unwrap();
            let ep = lib
                .add_episode(
                    &NewEpisode {
                        character_id: ch,
                        source_uri: "spotify:album:x".into(),
                        title: "Folge 1".into(),
                        cover_key: Some(cover.into()),
                        ..Default::default()
                    },
                    NOW,
                )
                .unwrap();
            (ch, ep)
        };
        let (ch, ep) = add(&lib, "spotify-alt-001");
        let old = LibraryView::load(&lib)
            .unwrap()
            .cover_key_of(ep, CoverKind::Episode)
            .unwrap();
        // Figur löschen, neu importieren (anderes Cover): gleiche Folgen-ID
        lib.delete_character(ch).unwrap();
        let (_, ep2) = add(&lib, "spotify-neu-001");
        assert_eq!(ep, ep2, "SQLite vergibt die ID erneut");
        let v = LibraryView::load(&lib).unwrap();
        let new = v.cover_key_of(ep2, CoverKind::Episode).unwrap();
        assert_ne!(old, new);
        assert!(!v.cover_key_valid(&old));
        assert!(v.cover_key_valid(&new));
        assert_eq!(v.cover_job(0, 0, CoverKind::Episode).unwrap().key, new);
        // Folge weg: Schlüssel ungültig
        lib.delete_character(v.figures[0].ch.id).unwrap();
        assert!(!LibraryView::load(&lib).unwrap().cover_key_valid(&new));
    }

    #[test]
    fn fraction_of_chapters() {
        assert_eq!(fraction(&[1000, 1000], 1, 500), 0.75);
        assert_eq!(fraction(&[], 0, 5), 0.0);
        assert_eq!(fraction(&[100], 3, 5000), 1.0);
    }
}
