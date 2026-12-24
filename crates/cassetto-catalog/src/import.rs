//! Import einer Figur und täglicher Abgleich „Neue Folgen automatisch“.
//!
//! Ablauf (Konzept Abschnitt 5): Alben holen → Folgennummer aus dem Titel →
//! Lieder/Sammelboxen/Hörbücher weglassen (Schalter) → doppelte Alben
//! weglassen → je Album Kapitel holen, Cover einmal laden und in drei
//! Größen ablegen, Folge samt Kapiteln in einer Transaktion speichern.
//!
//! Die Figur bleibt während des Imports ausgeblendet und erscheint erst am
//! Ende auf dem Gerät. Scheitert der Import (Netz weg, Spotify lehnt ab),
//! wird die halb angelegte Figur samt Covern wieder entfernt.
//!
//! Bild der Figur: Am Ende des Imports holt [`fetch_character_image`] das
//! Künstlerbild ([`CatalogProvider::artist_image`]) und legt es wie ein
//! Cover im Cover-Ordner ab (`characters.image_key`). Scheitert das, bleibt
//! der Import gültig (Kachel mit Verlauf). Figuren ohne Bild bekommen es im
//! stündlichen Takt nach ([`backfill_images`]): höchstens
//! [`MAX_IMAGES_PER_TICK`] je Takt; nach einem endgültigen Fehlschlag (kein
//! Bild, unlesbar) erst nach [`IMAGE_RETRY_S`] wieder, nach Rate-Limit oder
//! ohne Netz beim nächsten Takt.
//!
//! Einschlafhörbücher ([`import_sleep_album`]): ein einzelnes Album samt
//! Kapiteln und Cover als Folge der versteckten Figur „Einschlafen“
//! (`characters.kind = 'sleep'`), hinten an die Liste gehängt. Kein
//! Lieder-Filter, kein Abgleich, kein Figurenbild. Abgleich und Nachladen der
//! Bilder laufen über [`Library::characters`] und sehen die Figur nie.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use cassetto_library::{
    Character, CharacterPatch, Library, NewCharacter, NewEpisode, SleepRemoved, Track,
};

use crate::sample::SampleCatalog;
use crate::title::{self, AlbumKind};
use crate::{Album, Artist, CatalogError, CatalogProvider, FoundAlbum, covers};

/// Abgleich höchstens einmal am Tag (etwas Spielraum, damit ein stündlicher
/// Takt nicht immer knapp daneben liegt).
pub const SYNC_EVERY_S: i64 = 24 * 3600 - 600;

/// Abgleich: höchstens so viele Figuren je Takt (stündlich). Die Albenliste
/// ist bei Spotify stark begrenzt; die übrigen fälligen Figuren kommen beim
/// nächsten Takt dran (48 am Tag).
pub const MAX_SYNC_PER_TICK: usize = 2;

/// Import: bei 429 mit so langem Retry-After höchstens warten (sonst Abbruch)
pub const IMPORT_MAX_WAIT: std::time::Duration = std::time::Duration::from_secs(120);
/// Import: höchstens so oft je Lauf auf ein Rate-Limit warten
pub const IMPORT_MAX_WAITS: u32 = 5;

/// Nachladen der Figurenbilder: höchstens so viele je Takt (stündlich)
pub const MAX_IMAGES_PER_TICK: usize = 3;
/// Nach einem endgültig erfolglosen Versuch erst so viel später wieder
pub const IMAGE_RETRY_S: i64 = 7 * 86_400;

/// Ein Album mit Auswertung (Vorschau im Import-Sheet).
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Planned {
    pub album: Album,
    pub number: Option<i64>,
    pub kind: AlbumKind,
    /// wird importiert (Filter und Doppelte berücksichtigt)
    pub keep: bool,
    /// warum nicht: `lieder`, `sammelbox`, `hörbuch`, `doppelt`
    pub reason: Option<&'static str>,
}

/// Was die Figur schon hat (Abgleich).
#[derive(Debug, Clone, Default)]
pub struct Existing {
    /// Folgennummern (dieselbe Folge in neuer Ausgabe kommt nicht doppelt)
    pub numbers: HashSet<i64>,
    /// Titel der vorhandenen Folgen (Unterreihen erkennen)
    pub titles: Vec<String>,
}

/// Alben auswerten: Art, Nummer, Filter, Doppelte. `existing_numbers`:
/// Nummern, die die Figur schon hat. Ergebnis in Anzeigereihenfolge.
pub fn plan(albums: Vec<Album>, skip_music: bool, existing_numbers: &HashSet<i64>) -> Vec<Planned> {
    plan_with(
        albums,
        skip_music,
        &Existing {
            numbers: existing_numbers.clone(),
            titles: Vec::new(),
        },
    )
}

/// Unterreihen mit eigener Zählung („Benjamin Minis - Folge 8“, „Englisch
/// lernen mit Bibi Blocksberg - Folge 3“, „Kampf um Kartoffelbrei - Teil
/// 4“): Ihre Nummern stoßen mit denen der Hauptreihe zusammen. Hauptreihe =
/// Präfix mit den meisten nummerierten Folgen (bei Gleichstand der kürzeste).
/// Eine andere Reihe mit mindestens zwei Alben, deren Nummern sich mit der
/// Hauptreihe überschneiden, ist eine Unterreihe. Ihre Alben bekommen keine
/// Nummer (sie stehen nach Erscheinen hinter der Hauptreihe und gelten nie
/// als doppelt zu einer Folge der Hauptreihe). Ausnahme Neuauflage: Tragen
/// mindestens die Hälfte der überschneidenden Nummern denselben Titel wie
/// in der Hauptreihe („Kokosnuss - Folge 1: X“ neben „Folge 1: X“), ist es
/// dieselbe Zählung – die Nummern bleiben, die neuere Ausgabe fällt als
/// doppelt weg. Ergebnis: Präfixe der Unterreihen.
fn sub_series<'a>(titles: impl Iterator<Item = &'a str>) -> HashSet<String> {
    let mut groups: HashMap<String, Vec<i64>> = HashMap::new();
    let mut rests: HashMap<(String, i64), HashSet<String>> = HashMap::new();
    for t in titles {
        if title::classify(t) != AlbumKind::Episode {
            continue;
        }
        if let (Some(n), Some(p)) = (title::episode_number(t), title::series_prefix(t)) {
            if let Some(r) = title::episode_rest(t).filter(|r| !r.is_empty()) {
                rests.entry((p.clone(), n)).or_default().insert(r);
            }
            groups.entry(p).or_default().push(n);
        }
    }
    let Some(main) = groups
        .iter()
        .max_by(|a, b| {
            a.1.len()
                .cmp(&b.1.len())
                .then(b.0.len().cmp(&a.0.len()))
                .then(b.0.cmp(a.0))
        })
        .map(|(k, _)| k.clone())
    else {
        return HashSet::new();
    };
    let main_numbers: HashSet<i64> = groups[&main].iter().copied().collect();
    let same_title = |p: &String, n: i64| {
        let (Some(a), Some(b)) = (rests.get(&(p.clone(), n)), rests.get(&(main.clone(), n))) else {
            return false;
        };
        !a.is_disjoint(b)
    };
    groups
        .into_iter()
        .filter(|(p, ns)| {
            if *p == main || ns.len() < 2 {
                return false;
            }
            let overlap: HashSet<i64> = ns
                .iter()
                .copied()
                .filter(|n| main_numbers.contains(n))
                .collect();
            if overlap.is_empty() {
                return false;
            }
            let reissued = overlap.iter().filter(|&&n| same_title(p, n)).count();
            reissued * 2 < overlap.len()
        })
        .map(|(p, _)| p)
        .collect()
}

/// Wie [`plan`], mit vorhandenen Folgen (Abgleich).
pub fn plan_with(albums: Vec<Album>, skip_music: bool, existing: &Existing) -> Vec<Planned> {
    let subs = sub_series(
        existing
            .titles
            .iter()
            .map(String::as_str)
            .chain(albums.iter().map(|a| a.name.as_str())),
    );
    let existing_numbers = &existing.numbers;
    let mut out: Vec<Planned> = albums
        .into_iter()
        .map(|album| {
            let kind = title::classify_album(&album.name, album.total_tracks);
            let number = match kind {
                AlbumKind::Collection => None,
                _ => title::episode_number(&album.name).filter(|_| {
                    title::series_prefix(&album.name).is_none_or(|p| !subs.contains(&p))
                }),
            };
            let filtered = skip_music && kind != AlbumKind::Episode;
            Planned {
                reason: filtered.then_some(match kind {
                    AlbumKind::Music => "lieder",
                    AlbumKind::Collection => "sammelbox",
                    AlbumKind::Audiobook => "hörbuch",
                    AlbumKind::Episode => "",
                }),
                keep: !filtered,
                album,
                number,
                kind,
            }
        })
        .collect();

    // Doppelte: gleiche Nummer bzw. (ohne Nummer) gleicher Titel. Die älteste
    // Ausgabe gewinnt, bei gleichem Datum die mit mehr Kapiteln.
    let mut order: Vec<usize> = (0..out.len()).filter(|&i| out[i].keep).collect();
    order.sort_by(|&a, &b| {
        let (x, y) = (&out[a].album, &out[b].album);
        date_key(x)
            .cmp(&date_key(y))
            .then(y.total_tracks.cmp(&x.total_tracks))
            .then(x.id.cmp(&y.id))
    });
    let mut seen_numbers: HashSet<i64> = existing_numbers.clone();
    // gleich benannte Alben (ohne Nummer) auch gegen vorhandene Folgen
    let mut seen_titles: HashSet<String> = existing
        .titles
        .iter()
        .map(|t| title::normalized(t))
        .collect();
    for i in order {
        // „Teil/Vol./Band N“: Nummer innerhalb einer Geschichte, nicht zum
        // Erkennen Doppelter (sonst fiele jedes zweite „Teil 1“ weg)
        let number = out[i]
            .number
            .filter(|_| !title::number_is_part(&out[i].album.name));
        let dup = match number {
            Some(n) => !seen_numbers.insert(n),
            None => !seen_titles.insert(title::normalized(&out[i].album.name)),
        };
        if dup {
            out[i].keep = false;
            out[i].reason = Some("doppelt");
        }
    }
    out.sort_by(|a, b| {
        (
            a.number.is_none(),
            a.number,
            date_key(&a.album),
            &a.album.id,
        )
            .cmp(&(
                b.number.is_none(),
                b.number,
                date_key(&b.album),
                &b.album.id,
            ))
    });
    out
}

/// Datum zum Sortieren; fehlendes Datum zählt als „sehr spät“.
fn date_key(a: &Album) -> String {
    a.release_date.clone().unwrap_or_else(|| "9999".into())
}

#[derive(Debug, Clone, Default)]
pub struct ImportOptions {
    pub auto_follow: bool,
    pub skip_music: bool,
    /// nur diese Album-IDs („Auswählen“); `None` = alle nach Filter
    pub selected: Option<HashSet<String>>,
    /// ausdrücklich abgewählte Album-IDs („Auswählen“): nur diese kommen nach
    /// `skipped_albums`. Alben, die die Eltern nicht gesehen haben (neu
    /// erschienen, fehlten in einer gespeicherten Liste), werden weder
    /// übertragen noch gesperrt; der Abgleich bringt sie als neu. `None`
    /// (ältere Eltern-App): alle nicht gewählten gelten als abgewählt.
    pub deselected: Option<HashSet<String>>,
    /// gesetzt = abbrechen (vor dem nächsten Album)
    pub cancel: Option<Arc<AtomicBool>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct ImportProgress {
    pub done: usize,
    pub total: usize,
    pub current: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportResult {
    pub character_id: i64,
    pub added: usize,
    /// Alben, deren Kapitel nicht geladen werden konnten (fehlen)
    pub failed: usize,
}

#[derive(Debug)]
pub enum ImportError {
    /// Figur ist schon auf dem Cassetto (ID)
    AlreadyThere(i64),
    /// nach dem Filter blieb nichts übrig
    Empty,
    /// Einschlafhörbuch: Album ohne abspielbare Titel
    NoTracks,
    Cancelled,
    Catalog(CatalogError),
    Library(cassetto_library::Error),
}

impl std::fmt::Display for ImportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ImportError::AlreadyThere(_) => write!(f, "Diese Figur ist schon auf Cassetto"),
            ImportError::Empty => write!(f, "Keine Folgen gefunden (nach dem Filter)"),
            ImportError::NoTracks => write!(f, "Dieses Album hat keine abspielbaren Titel"),
            ImportError::Cancelled => write!(f, "Abgebrochen"),
            ImportError::Catalog(e) => write!(f, "{e}"),
            ImportError::Library(e) => write!(f, "Bibliothek: {e}"),
        }
    }
}

impl From<CatalogError> for ImportError {
    fn from(e: CatalogError) -> Self {
        ImportError::Catalog(e)
    }
}

impl From<cassetto_library::Error> for ImportError {
    fn from(e: cassetto_library::Error) -> Self {
        ImportError::Library(e)
    }
}

/// Farbpaare der Figuren-Kacheln (aus dem Prototyp).
const PALETTE: [(u32, u32); 12] = [
    (0xff5a4e, 0x8e1630),
    (0x43b9ff, 0x2a3aa3),
    (0xffb547, 0xc2410c),
    (0xff7eb6, 0x9d1f5a),
    (0xff8a3d, 0x7c2d12),
    (0x9be15d, 0x1f7a4d),
    (0x7c5cff, 0x2b1a73),
    (0x2dd4bf, 0x0f5a63),
    (0xc084fc, 0x5b2a86),
    (0x3b82f6, 0xb91c1c),
    (0xf9a8d4, 0x6d28d9),
    (0x34d399, 0x065f46),
];

const SKIP_WORDS: &[&str] = &[
    "der", "die", "das", "den", "ein", "eine", "kleine", "kleiner", "kleines", "the",
];

/// Farben und Kürzel für eine neue Figur: Beispielkatalog nach Vorlage,
/// sonst aus dem Namen abgeleitet (gleicher Name → gleiche Farbe).
pub fn figure_style(provider: &dyn CatalogProvider, artist: &Artist) -> (u32, u32, String) {
    if provider.source_kind() == cassetto_library::sample::SOURCE_KIND
        && let Some((c1, c2, mono)) = SampleCatalog::style(&artist.id)
    {
        return (c1, c2, mono.to_owned());
    }
    let (c1, c2) = name_colors(&artist.name);
    (c1, c2, monogram(&artist.name))
}

/// Farbpaar aus einem Namen (gleicher Name → gleiche Farbe): Kacheln neuer
/// Figuren, Ersatz für fehlende Cover in der Eltern-App.
pub fn name_colors(name: &str) -> (u32, u32) {
    let h = name.bytes().fold(2_166_136_261u32, |h, b| {
        (h ^ b as u32).wrapping_mul(16_777_619)
    });
    PALETTE[h as usize % PALETTE.len()]
}

pub fn monogram(name: &str) -> String {
    if name.contains("???") {
        return "???".into();
    }
    let words: Vec<&str> = name
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let w = words
        .iter()
        .find(|w| !SKIP_WORDS.contains(&w.to_lowercase().as_str()))
        .or(words.first())
        .copied()
        .unwrap_or("?");
    let mut chars = w.chars();
    let first: String = chars
        .next()
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_default();
    let second: String = chars
        .next()
        .map(|c| c.to_lowercase().collect())
        .unwrap_or_default();
    format!("{first}{second}")
}

/// Cover eines Albums laden und in drei Größen ablegen (vor dem Eintrag in
/// die Bibliothek, siehe [`covers::store`]). Ergebnis: Schlüssel für die Folge
/// (`None` = ohne Cover). Nur Rate-Limit ist ein Fehler (später noch einmal);
/// sonst fehlt eben das Cover. `device_covers`: Beispielkatalog ohne Cover
/// behält den Schlüssel (das Gerät erzeugt Beispiel-Cover für Beispiel-Figuren).
fn store_cover(
    provider: &dyn CatalogProvider,
    covers_dir: &Path,
    artist_id: &str,
    album: &Album,
    number: Option<i64>,
    device_covers: bool,
) -> Result<Option<String>, ImportError> {
    let key = provider.cover_key(artist_id, album, number);
    if !covers::valid_key(&key) {
        return Ok(None);
    }
    match provider.cover(album) {
        Ok(Some(bytes)) => match covers::store(covers_dir, &key, &bytes) {
            Ok(()) => Ok(Some(key)),
            Err(e) => {
                log::warn!("Cover {}: {e}", album.name);
                Ok(None)
            }
        },
        // Beispielkatalog: Cover entstehen auf dem Gerät
        Ok(None)
            if device_covers && provider.source_kind() == cassetto_library::sample::SOURCE_KIND =>
        {
            Ok(Some(key))
        }
        Ok(None) => Ok(None),
        Err(e @ CatalogError::RateLimited(_)) => Err(e.into()),
        Err(e) => {
            log::warn!("Cover {} nicht geladen: {e}", album.name);
            Ok(None)
        }
    }
}

/// Ein Album als Folge speichern: Kapitel holen, Cover laden. Gibt false
/// zurück, wenn das Album keine Kapitel hat (wird übersprungen).
fn add_album(
    lib: &mut Library,
    provider: &dyn CatalogProvider,
    covers_dir: &Path,
    artist_id: &str,
    character_id: i64,
    p: &Planned,
    now: i64,
) -> Result<bool, ImportError> {
    let tracks: Vec<Track> = provider
        .album_tracks(&p.album)?
        .into_iter()
        .map(|t| Track {
            uri: t.uri,
            title: t.name,
            duration_ms: t.duration_ms,
        })
        .collect();
    if tracks.is_empty() {
        log::warn!("Album {} ohne Kapitel, übersprungen", p.album.name);
        return Ok(false);
    }
    let cover_key = store_cover(provider, covers_dir, artist_id, &p.album, p.number, true)?;
    lib.add_episode_with_tracks(
        &NewEpisode {
            character_id,
            source_uri: p.album.uri.clone(),
            title: p.album.name.clone(),
            number: p.number,
            release_date: p.album.release_date.clone(),
            duration_ms: 0,
            cover_key,
        },
        &tracks,
        now,
    )?;
    Ok(true)
}

/// Figur importieren. `progress` wird nach jedem Album aufgerufen.
pub fn import_artist(
    lib: &mut Library,
    provider: &dyn CatalogProvider,
    covers_dir: &Path,
    artist: &Artist,
    opts: &ImportOptions,
    now: i64,
    progress: &mut dyn FnMut(&ImportProgress),
) -> Result<ImportResult, ImportError> {
    let source_ref = provider.artist_ref(&artist.id);
    if let Some(id) = lib.character_by_source(&source_ref)? {
        return Err(ImportError::AlreadyThere(id));
    }
    progress(&ImportProgress {
        done: 0,
        total: 0,
        current: "Alben werden geladen …".into(),
    });
    let planned = plan(
        provider.artist_albums(&artist.id)?,
        opts.skip_music,
        &HashSet::new(),
    );
    let selected = |p: &Planned| {
        opts.selected
            .as_ref()
            .is_none_or(|s| s.contains(&p.album.id))
    };
    let chosen: Vec<&Planned> = planned.iter().filter(|p| p.keep && selected(p)).collect();
    if chosen.is_empty() {
        return Err(ImportError::Empty);
    }
    let deselected: Vec<String> = planned
        .iter()
        .filter(|p| {
            p.keep
                && !selected(p)
                && opts
                    .deselected
                    .as_ref()
                    .is_none_or(|d| d.contains(&p.album.id))
        })
        .map(|p| p.album.uri.clone())
        .collect();

    let (c1, c2, mono) = figure_style(provider, artist);
    let id = lib.add_character(&NewCharacter {
        name: artist.name.trim().to_owned(),
        sort: lib.next_sort()?,
        color1: c1,
        color2: c2,
        monogram: mono,
        source_kind: provider.source_kind().into(),
        source_ref: Some(source_ref),
        auto_follow: opts.auto_follow,
        skip_music: opts.skip_music,
    })?;
    // unsichtbar, bis alles da ist
    lib.update_character(
        id,
        &CharacterPatch {
            hidden: Some(true),
            ..Default::default()
        },
    )?;
    let result = (|| -> Result<ImportResult, ImportError> {
        lib.add_skipped_albums(id, &deselected)?;
        let mut added = 0;
        let mut failed = 0;
        let mut rate_waits = 0;
        for (i, p) in chosen.iter().enumerate() {
            if opts
                .cancel
                .as_ref()
                .is_some_and(|c| c.load(Ordering::SeqCst))
            {
                return Err(ImportError::Cancelled);
            }
            progress(&ImportProgress {
                done: i,
                total: chosen.len(),
                current: p.album.name.clone(),
            });
            let r = loop {
                match add_album(lib, provider, covers_dir, &artist.id, id, p, now) {
                    Err(ImportError::Catalog(CatalogError::RateLimited(d)))
                        if d <= IMPORT_MAX_WAIT && rate_waits < IMPORT_MAX_WAITS =>
                    {
                        rate_waits += 1;
                        log::info!(
                            "Import {}: Rate-Limit, warte {} s",
                            artist.name,
                            d.as_secs()
                        );
                        wait_cancellable(provider, d, opts.cancel.as_deref())?;
                    }
                    other => break other,
                }
            };
            match r {
                Ok(true) => added += 1,
                Ok(false) => failed += 1,
                Err(ImportError::Catalog(CatalogError::NotFound)) => failed += 1,
                Err(e) => return Err(e),
            }
            let pause = provider.album_pause();
            if !pause.is_zero() && i + 1 < chosen.len() {
                provider.sleep(pause);
            }
        }
        progress(&ImportProgress {
            done: chosen.len(),
            total: chosen.len(),
            current: String::new(),
        });
        if added == 0 {
            return Err(ImportError::Empty);
        }
        // Bild der Figur: Fehler machen den Import nicht ungültig
        if let Err(e) = fetch_character_image(
            lib,
            provider,
            covers_dir,
            id,
            &artist.id,
            artist.image_url.as_deref(),
            now,
        ) {
            log::warn!(
                "Bild {}: nicht geladen ({e}), später noch einmal",
                artist.name
            );
        }
        lib.set_synced(id, now)?;
        lib.update_character(
            id,
            &CharacterPatch {
                hidden: Some(false),
                ..Default::default()
            },
        )?;
        Ok(ImportResult {
            character_id: id,
            added,
            failed,
        })
    })();
    if result.is_err() {
        remove_character(lib, covers_dir, id);
    }
    result
}

/// Ergebnis von [`import_sleep_album`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SleepImport {
    /// Folge in der Liste der Einschlafhörbücher
    pub episode_id: i64,
    /// Titel (vom Anbieter)
    pub title: String,
    /// neu geholt; `false`: stand schon in der Liste, war schon in der Figur
    /// „Einschlafen“ oder ist eine Folge einer Figur (dann nur in die Liste
    /// gestellt)
    pub added: bool,
    /// Name der Figur, wenn die Folge einer Figur gehört
    pub figure: Option<String>,
}

/// Cover-Schlüssel des Beispielkatalogs für Einschlafhörbücher
/// (`sample-sleep-<id>`; Spotify: `sp-<id>` wie jedes Album).
pub const SLEEP_COVER_ARTIST: &str = "sleep";

/// Ein Album als Einschlafhörbuch holen: Folge der versteckten Figur
/// „Einschlafen“ (wird bei Bedarf angelegt) samt Kapiteln und Cover, hinten
/// an die Liste. Kein Lieder-Filter, kein Abgleich, kein Figurenbild.
/// Steht das Album schon in der Liste (auch als Folge einer Figur) oder in der
/// Figur „Einschlafen“, wird nichts doppelt geholt; ebenso, wenn eine Figur das
/// Album schon als Folge hat (dann kommt diese Folge in die Liste und teilt
/// den Hörstand mit der Figur). `progress`: drei
/// Schritte (Album, Kapitel, Cover). Rate-Limit: Fehler (der Aufrufer wartet
/// und versucht es noch einmal).
pub fn import_sleep_album(
    lib: &mut Library,
    provider: &dyn CatalogProvider,
    covers_dir: &Path,
    album_id: &str,
    cancel: Option<&AtomicBool>,
    now: i64,
    progress: &mut dyn FnMut(&ImportProgress),
) -> Result<SleepImport, ImportError> {
    const STEPS: usize = 3;
    let step = |done: usize, current: &str, progress: &mut dyn FnMut(&ImportProgress)| {
        progress(&ImportProgress {
            done,
            total: STEPS,
            current: current.into(),
        })
    };
    let cancelled = || cancel.is_some_and(|c| c.load(Ordering::SeqCst));
    step(0, "Album wird geladen …", progress);
    let FoundAlbum { album, .. } = provider.album(album_id)?;
    if let Some(found) = sleep_entry(lib, &album.uri)? {
        log::info!("Einschlafhörbuch {}: schon da", album.name);
        step(STEPS, "", progress);
        return Ok(found);
    }
    if cancelled() {
        return Err(ImportError::Cancelled);
    }
    step(1, &album.name, progress);
    let tracks: Vec<Track> = provider
        .album_tracks(&album)?
        .into_iter()
        .map(|t| Track {
            uri: t.uri,
            title: t.name,
            duration_ms: t.duration_ms,
        })
        .collect();
    if tracks.is_empty() {
        return Err(ImportError::NoTracks);
    }
    if cancelled() {
        return Err(ImportError::Cancelled);
    }
    step(2, &album.name, progress);
    let cover_key = store_cover(
        provider,
        covers_dir,
        SLEEP_COVER_ARTIST,
        &album,
        None,
        false,
    )?;
    // keine halbe Folge und kein verwaistes Cover zurücklassen
    let drop_cover = |lib: &Library| {
        // Notbetrieb: Dateien gehören womöglich der eigentlichen Bibliothek
        if let Some(k) = &cover_key
            && !lib.is_emergency()
            && lib.cover_key_uses(k).unwrap_or(1) == 0
        {
            covers::remove(covers_dir, k);
        }
    };
    let sleep = match lib.ensure_sleep_character() {
        Ok(id) => id,
        Err(e) => {
            drop_cover(lib);
            return Err(e.into());
        }
    };
    let new = NewEpisode {
        character_id: sleep,
        source_uri: album.uri.clone(),
        title: album.name.clone(),
        number: None,
        release_date: album.release_date.clone(),
        duration_ms: 0,
        cover_key: cover_key.clone(),
    };
    let id = match lib.add_episode_with_tracks(&new, &tracks, now) {
        Ok(id) => id,
        Err(e) => {
            drop_cover(lib);
            return Err(e.into());
        }
    };
    if let Err(e) = lib.add_sleep_item(id, now) {
        let _ = lib.delete_episode(id);
        drop_cover(lib);
        return Err(e.into());
    }
    step(STEPS, "", progress);
    log::info!(
        "Einschlafhörbuch {}: {} Kapitel geholt",
        album.name,
        tracks.len()
    );
    Ok(SleepImport {
        episode_id: id,
        title: album.name,
        added: true,
        figure: None,
    })
}

/// Album schon da? In der Liste (eigene Folge oder Folge einer Figur): diese
/// Folge. In der Figur „Einschlafen“, aber nicht in der Liste: wieder
/// hinten anhängen. Als Folge einer Figur: diese Folge hinten anhängen.
pub fn sleep_entry(lib: &Library, uri: &str) -> Result<Option<SleepImport>, ImportError> {
    if let Some(item) = lib
        .sleep_items()?
        .into_iter()
        .find(|i| i.episode.source_uri == uri)
    {
        return Ok(Some(SleepImport {
            episode_id: item.episode.id,
            title: item.episode.title,
            added: false,
            figure: item.figure,
        }));
    }
    let own = match lib.sleep_character()? {
        Some(sleep) => lib
            .episodes(sleep, true)?
            .into_iter()
            .find(|e| e.source_uri == uri),
        None => None,
    };
    let (ep, figure) = match own {
        Some(ep) => (ep, None),
        None => match lib.figure_episode_by_uri(uri)? {
            Some((id, name)) => (lib.episode(id)?, Some(name)),
            None => return Ok(None),
        },
    };
    lib.add_sleep_item(ep.id, unix_now_or(ep.added_at))?;
    Ok(Some(SleepImport {
        episode_id: ep.id,
        title: ep.title,
        added: false,
        figure,
    }))
}

fn unix_now_or(fallback: i64) -> i64 {
    let n = cassetto_library::unix_now();
    if n > 0 { n } else { fallback }
}

/// Einschlafhörbuch aus der Liste nehmen. Eigene Folge der Figur
/// „Einschlafen“: samt Kapiteln, Hörstand und Covern löschen (Cover, die eine
/// andere Folge noch nutzt, bleiben; im Notbetrieb bleiben alle). Folge einer
/// Figur: bleibt bei ihr. Nicht in der Liste: `NotFound`.
pub fn remove_sleep_item(
    lib: &mut Library,
    covers_dir: &Path,
    episode_id: i64,
) -> Result<SleepRemoved, cassetto_library::Error> {
    let r = lib.remove_sleep_item(episode_id)?;
    if let Some(k) = &r.cover_key
        && !lib.is_emergency()
        && lib.cover_key_uses(k).unwrap_or(1) == 0
    {
        covers::remove(covers_dir, k);
    }
    Ok(r)
}

/// Reste abgebrochener Importe (Stromausfall, Absturz) beim Start
/// aufräumen: ausgeblendete Figuren ohne `synced_at` (ein Import blendet die
/// Figur erst nach dem letzten Album ein und setzt vorher `synced_at`),
/// Folgen der Figur „Einschlafen“ ohne Listeneintrag,
/// verwaiste Spotify-Cover und -Figurenbilder (`sp-…`, von keiner Folge
/// und keiner Figur genutzt) und
/// liegengebliebene Zwischendateien. Nur aufrufen, wenn kein Import läuft.
/// Im Notbetrieb ([`Library::is_emergency`]) und bei schreibgeschützter
/// Bibliothek: nichts.
/// Ergebnis: (Figuren, Dateien) entfernt.
pub fn cleanup_aborted(lib: &Library, covers_dir: &Path) -> (usize, usize) {
    // Notbetrieb: Die Cover gehören der eigentlichen Bibliothek; die leere
    // Ersatz-Bibliothek hielte sie alle für verwaist
    if lib.is_emergency() || lib.is_read_only() {
        return (0, 0);
    }
    let mut figures = 0;
    for ch in lib.characters(true).unwrap_or_default() {
        if ch.hidden
            && ch.synced_at.is_none()
            && ch.source_kind != cassetto_library::sample::SOURCE_KIND
            && remove_character(lib, covers_dir, ch.id)
        {
            log::info!("Abgebrochener Import aufgeräumt: {}", ch.name);
            figures += 1;
        }
    }
    // Einschlafhörbuch zwischen Folge und Listeneintrag abgebrochen: Folge der
    // Figur „Einschlafen“ ohne Listeneintrag
    if let Ok(Some(sleep)) = lib.sleep_character() {
        for ep in lib.episodes(sleep, true).unwrap_or_default() {
            if lib.is_sleep_item(ep.id).unwrap_or(true) {
                continue;
            }
            if lib.delete_episode(ep.id).is_ok() {
                log::info!("Abgebrochenes Einschlafhörbuch aufgeräumt: {}", ep.title);
                if let Some(k) = &ep.cover_key
                    && lib.cover_key_uses(k).unwrap_or(1) == 0
                {
                    covers::remove(covers_dir, k);
                }
            }
        }
    }
    let mut files = 0;
    if let Ok(rd) = std::fs::read_dir(covers_dir) {
        for e in rd.flatten() {
            let name = e.file_name();
            let Some(name) = name.to_str() else { continue };
            let orphan = if name.contains(".tmp") {
                true
            } else if let Some(key) = name
                .strip_suffix(".png")
                .and_then(|n| n.rsplit_once('_'))
                .filter(|(k, px)| k.starts_with("sp-") && px.parse::<u32>().is_ok())
                .map(|(k, _)| k)
            {
                lib.cover_key_uses(key).is_ok_and(|n| n == 0)
            } else {
                false
            };
            if orphan && std::fs::remove_file(e.path()).is_ok() {
                files += 1;
            }
        }
    }
    if files > 0 {
        log::info!("{files} verwaiste Cover-Datei(en) entfernt");
    }
    (figures, files)
}

/// `d` warten, in Sekundenschritten, damit „Abbrechen“ wirkt.
fn wait_cancellable(
    provider: &dyn CatalogProvider,
    d: std::time::Duration,
    cancel: Option<&AtomicBool>,
) -> Result<(), ImportError> {
    let step = std::time::Duration::from_secs(1);
    let mut left = d;
    while !left.is_zero() {
        if cancel.is_some_and(|c| c.load(Ordering::SeqCst)) {
            return Err(ImportError::Cancelled);
        }
        let s = left.min(step);
        provider.sleep(s);
        left -= s;
    }
    Ok(())
}

/// Fehler, nach denen ein erneuter Versuch später gelingen kann (nichts
/// vermerken).
fn transient(e: &CatalogError) -> bool {
    matches!(
        e,
        CatalogError::Offline(_)
            | CatalogError::MissingCredentials
            | CatalogError::BadCredentials(_)
            | CatalogError::RateLimited(_)
    )
    // `Unauthorized` betrifft nur diese eine Figur (Spotify lehnt diesen
    // Künstler ab): nicht abbrechen, sonst blockiert sie jeden Takt
}

/// Bild-Fehler, nach denen auch kein anderes Bild gelingt: kein Netz (oder
/// Bild-Server gestört), Zugang fehlt oder falsch, Rate-Limit. Alles andere
/// (Bild-Server lehnt dieses Bild ab, Weiterleitung, Datei zu groß, Spotify
/// lehnt diesen Künstler ab) betrifft nur diese eine Figur.
fn image_retry_soon(e: &CatalogError) -> bool {
    matches!(
        e,
        CatalogError::Offline(_)
            | CatalogError::MissingCredentials
            | CatalogError::BadCredentials(_)
            | CatalogError::RateLimited(_)
    )
}

/// Bild der Figur holen und im Cover-Ordner ablegen (drei Größen wie ein
/// Cover, Schlüssel [`CatalogProvider::artist_image_key`]). `Ok(true)`:
/// gespeichert. `Ok(false)`: kein Bild, unbrauchbar oder unlesbar, als
/// Fehlversuch vermerkt ([`IMAGE_RETRY_S`]). `Err`: kein Netz, Zugang fehlt,
/// Rate-Limit (nichts vermerkt, beim nächsten Takt wieder) oder Bibliothek.
pub fn fetch_character_image(
    lib: &Library,
    provider: &dyn CatalogProvider,
    covers_dir: &Path,
    character_id: i64,
    artist_id: &str,
    image_url: Option<&str>,
    now: i64,
) -> Result<bool, ImportError> {
    let key = provider.artist_image_key(artist_id);
    let stored = if !covers::valid_key(&key) {
        log::warn!("Bild: ungültiger Schlüssel {key:?}");
        false
    } else {
        match provider.artist_image(artist_id, image_url) {
            Ok(Some(bytes)) => match covers::store(covers_dir, &key, &bytes) {
                Ok(()) => true,
                Err(e) => {
                    log::warn!("Bild {key}: {e}");
                    false
                }
            },
            Ok(None) => false,
            Err(e) if image_retry_soon(&e) => return Err(e.into()),
            Err(e) => {
                log::warn!("Bild {key}: {e}");
                false
            }
        }
    };
    if stored {
        lib.set_character_image(character_id, Some(&key))?;
    } else {
        lib.set_image_tried(character_id, now)?;
    }
    Ok(stored)
}

/// Braucht diese Figur (noch) ein Bild? Ohne `image_key`, oder die Dateien
/// dazu fehlen bzw. sind leer (Stromausfall, Sicherung ohne Cover-Ordner):
/// dann neu laden. Nicht während eines Imports (die Figur ist dann
/// ausgeblendet und ohne `synced_at`). Uhr ohne RTC: liegt der letzte
/// Versuch weit in der Zukunft, gilt er als vergessen.
pub fn image_due(ch: &Character, covers_dir: &Path, now: i64) -> bool {
    ch.image_key
        .as_deref()
        .is_none_or(|k| !covers::complete(covers_dir, k))
        && !(ch.hidden && ch.synced_at.is_none())
        && match ch.image_tried_at {
            None => true,
            Some(t) => now - t >= IMAGE_RETRY_S || t > now + 24 * 3600,
        }
}

/// Ergebnis des Nachladens der Figurenbilder.
#[derive(Debug, Default)]
pub struct ImageReport {
    /// Figuren, die jetzt ein Bild haben
    pub added: usize,
    /// Lauf abgebrochen (kein Netz, Zugang fehlt, Rate-Limit); Rest beim
    /// nächsten Takt
    pub aborted: Option<ImportError>,
}

/// Figuren ohne Bild (vor dem Figurenbild importiert, der Versuch beim
/// Import scheiterte, oder die Dateien fehlen) bekommen es nach: höchstens
/// [`MAX_IMAGES_PER_TICK`] je Aufruf, nie versuchte zuerst. Kein Netz,
/// fehlender Zugang oder Rate-Limit: Abbruch bis zum nächsten Takt. Ein
/// unbrauchbares Bild einer Figur (HTTP-Fehler, zu groß) wird bei ihr
/// vermerkt, der Lauf geht mit der nächsten weiter.
pub fn backfill_images(
    lib: &Library,
    provider: &dyn CatalogProvider,
    covers_dir: &Path,
    now: i64,
) -> ImageReport {
    let mut report = ImageReport::default();
    // Notbetrieb: nichts nachladen (die Ersatz-Bibliothek ist ohnehin leer)
    if lib.is_emergency() || lib.is_read_only() {
        return report;
    }
    let chars = match lib.characters(true) {
        Ok(c) => c,
        Err(e) => {
            report.aborted = Some(e.into());
            return report;
        }
    };
    let mut due: Vec<(Character, String)> = chars
        .into_iter()
        .filter(|ch| ch.source_kind == provider.source_kind() && image_due(ch, covers_dir, now))
        .filter_map(|ch| {
            let id = ch
                .source_ref
                .as_deref()
                .and_then(|r| provider.artist_id_from_ref(r))?
                .to_owned();
            Some((ch, id))
        })
        .collect();
    due.sort_by_key(|(ch, _)| ch.image_tried_at.unwrap_or(i64::MIN));
    for (ch, artist_id) in due.into_iter().take(MAX_IMAGES_PER_TICK) {
        match fetch_character_image(lib, provider, covers_dir, ch.id, &artist_id, None, now) {
            Ok(true) => {
                log::info!("Bild für {} nachgeladen", ch.name);
                report.added += 1;
            }
            Ok(false) => log::info!("{}: kein Bild, nächster Versuch in 7 Tagen", ch.name),
            // nur kein Netz, Zugang fehlt, Rate-Limit (siehe `image_retry_soon`)
            Err(e @ ImportError::Catalog(_)) => {
                report.aborted = Some(e);
                break;
            }
            Err(e) => log::warn!("Bild {}: {e}", ch.name),
        }
    }
    report
}

/// Figur samt Folgen, Hörstand, Covern und Bild löschen. Cover, die eine
/// andere Folge (oder Figur) noch nutzt, bleiben.
pub fn remove_character(lib: &Library, covers_dir: &Path, id: i64) -> bool {
    // Notbetrieb: Dateien mit demselben Schlüssel kann die eigentliche
    // Bibliothek nutzen (gleiches Album, gleicher Künstler) → liegen lassen
    let keys = if lib.is_emergency() {
        Vec::new()
    } else {
        lib.cover_keys(id).unwrap_or_default()
    };
    let ok = match lib.delete_character(id) {
        Ok(()) => true,
        Err(e) => {
            log::warn!("Figur {id} nicht gelöscht: {e}");
            false
        }
    };
    if ok {
        for k in keys {
            if lib.cover_key_uses(&k).unwrap_or(1) == 0 {
                covers::remove(covers_dir, &k);
            }
        }
    }
    ok
}

/// Täglicher Abgleich: Alben, die seit dem letzten Abgleich minus so viel
/// erschienen sind (Spotify datiert neue Folgen oft ein paar Tage voraus
/// oder zurück).
pub const RECENT_MARGIN_S: i64 = 60 * 86_400;

/// Einmal pro Woche je Figur die ganze Albenliste (verteilt über die Tage).
pub fn full_sync_day(character_id: i64, now: i64) -> bool {
    (now.div_euclid(86_400) + character_id).rem_euclid(7) == 0
}

/// `YYYY-MM-DD` (UTC) einer Unix-Zeit.
pub fn date_of(t: i64) -> String {
    // Tage seit 1970 → Kalenderdatum (H. Hinnant, „civil_from_days“)
    let z = t.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Ist der Abgleich für diese Figur fällig? (Uhr ohne RTC: liegt der letzte
/// Abgleich weit in der Zukunft, gilt er als fällig.)
pub fn sync_due(ch: &Character, now: i64) -> bool {
    ch.auto_follow
        && match ch.synced_at {
            None => true,
            Some(t) => now - t >= SYNC_EVERY_S || t > now + 24 * 3600,
        }
}

/// Neue Folgen einer Figur holen (hinten anfügen). Gibt die Titel der neuen
/// Folgen zurück. Figuren eines anderen Anbieters werden übersprungen.
pub fn sync_character(
    lib: &mut Library,
    provider: &dyn CatalogProvider,
    covers_dir: &Path,
    ch: &Character,
    now: i64,
) -> Result<Vec<String>, ImportError> {
    if ch.source_kind != provider.source_kind() {
        return Ok(Vec::new());
    }
    let Some(artist_id) = ch
        .source_ref
        .as_deref()
        .and_then(|r| provider.artist_id_from_ref(r))
        .map(str::to_owned)
    else {
        return Ok(Vec::new());
    };
    let mut known = lib.episode_uris(ch.id)?;
    known.extend(lib.skipped_albums(ch.id)?);
    let episodes = lib.episodes(ch.id, true)?;
    let existing = Existing {
        numbers: episodes.iter().filter_map(|e| e.number).collect(),
        titles: episodes.iter().map(|e| e.title.clone()).collect(),
    };
    // Täglich nur die neuesten Alben (Spotify begrenzt die Abfragen der
    // Albenliste stark), einmal pro Woche alle (nachgereichte alte Folgen)
    let listed = match ch.synced_at {
        Some(t) if !full_sync_day(ch.id, now) => {
            provider.artist_albums_since(&artist_id, &date_of(t - RECENT_MARGIN_S))?
        }
        _ => provider.artist_albums_checked(&artist_id)?,
    };
    let albums: Vec<Album> = listed
        .into_iter()
        .filter(|a| !known.contains(&a.uri))
        .collect();
    let planned = plan_with(albums, ch.skip_music, &existing);
    let mut added = Vec::new();
    for p in planned.iter().filter(|p| p.keep) {
        match add_album(lib, provider, covers_dir, &artist_id, ch.id, p, now) {
            Ok(true) => added.push(p.album.name.clone()),
            Ok(false) | Err(ImportError::Catalog(CatalogError::NotFound)) => {}
            Err(e) => return Err(e),
        }
    }
    lib.set_synced(ch.id, now)?;
    if !added.is_empty() {
        log::info!("{}: {} neue Folge(n)", ch.name, added.len());
    }
    Ok(added)
}

/// Ergebnis eines Abgleichs: Figuren mit neuen Folgen (auch wenn der Lauf
/// danach abbrach) und der Grund eines Abbruchs.
#[derive(Debug, Default)]
pub struct SyncReport {
    /// (Figur, neue Titel) je Figur mit neuen Folgen
    pub changed: HashMap<i64, (String, Vec<String>)>,
    /// Figuren, deren Abgleich fehlschlug (übersprungen, `synced_at` gesetzt)
    pub failed: usize,
    /// Lauf abgebrochen (Netz/Zugang/Rate-Limit); restliche Figuren beim nächsten Takt
    pub aborted: Option<ImportError>,
}

/// Fehler, bei denen kein Abgleich einer weiteren Figur gelingen kann.
fn aborts_sync(e: &ImportError) -> bool {
    matches!(e, ImportError::Catalog(c) if transient(c))
}

/// Abgleich fälliger Figuren, höchstens [`MAX_SYNC_PER_TICK`] je Aufruf
/// (die am längsten nicht abgeglichenen zuerst). Ein Fehler bei einer Figur wird geloggt,
/// ihr `synced_at` gesetzt (nicht bei jedem Takt erneut) und der Lauf geht
/// weiter. Fehlt der Zugang oder das Netz (oder Rate-Limit), bricht der Lauf
/// ab (nächster Versuch beim nächsten Takt; `synced_at` der übrigen bleibt);
/// bis dahin gefundene neue Folgen stehen trotzdem im Bericht.
pub fn sync_all(
    lib: &mut Library,
    provider: &dyn CatalogProvider,
    covers_dir: &Path,
    now: i64,
) -> SyncReport {
    let mut report = SyncReport::default();
    let chars = match lib.characters(true) {
        Ok(c) => c,
        Err(e) => {
            report.aborted = Some(e.into());
            return report;
        }
    };
    let mut due: Vec<Character> = chars
        .into_iter()
        .filter(|ch| sync_due(ch, now) && ch.source_kind == provider.source_kind())
        .collect();
    // nie abgeglichen zuerst, dann der älteste Abgleich (stabil: sonst
    // Reihenfolge der Bibliothek)
    due.sort_by_key(|ch| ch.synced_at.unwrap_or(i64::MIN));
    for ch in due.into_iter().take(MAX_SYNC_PER_TICK) {
        match sync_character(lib, provider, covers_dir, &ch, now) {
            Ok(added) if !added.is_empty() => {
                report.changed.insert(ch.id, (ch.name.clone(), added));
            }
            Ok(_) => {}
            Err(e) if aborts_sync(&e) => {
                report.aborted = Some(e);
                break;
            }
            Err(e) => {
                log::warn!("Abgleich {}: übersprungen ({e})", ch.name);
                report.failed += 1;
                if let Err(e) = lib.set_synced(ch.id, now) {
                    log::warn!("Abgleich {}: synced_at nicht gesetzt ({e})", ch.name);
                }
            }
        }
    }
    report
}
