//! Import und Abgleich mit dem Beispielkatalog (ohne Netz).

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use cassetto_catalog::import::{self, ImportError, ImportOptions};
use cassetto_catalog::sample::SampleCatalog;
use cassetto_catalog::{Album, AlbumTrack, Artist, CatalogError, CatalogProvider};
use cassetto_library::{CharacterPatch, Library, sample as lib_sample};

const NOW: i64 = 1_800_000_000;

fn artist(c: &SampleCatalog, q: &str) -> Artist {
    c.search_artists(q).unwrap().remove(0)
}

fn covers() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("cassetto-import-{}", std::process::id()))
}

#[test]
fn sample_import_filters_music_and_appears_last() {
    let c = SampleCatalog::with_extra(0);
    let mut lib = Library::open_in_memory().unwrap();
    lib_sample::seed(&mut lib, NOW).unwrap();
    let a = artist(&c, "Kokosnuss");
    let mut seen = Vec::new();
    let r = import::import_artist(
        &mut lib,
        &c,
        &covers(),
        &a,
        &ImportOptions {
            auto_follow: true,
            skip_music: true,
            ..Default::default()
        },
        NOW,
        &mut |p| seen.push(p.clone()),
    )
    .unwrap();
    assert_eq!(r.added, 32);
    let figures = lib.characters(false).unwrap();
    // hinten angefügt, sichtbar, Farben aus dem Prototyp
    let last = figures.last().unwrap();
    assert_eq!(last.id, r.character_id);
    assert_eq!(last.name, "Der kleine Drache Kokosnuss");
    assert_eq!(
        (last.color1, last.color2, last.monogram.as_str()),
        (0x2dd4bf, 0x0f5a63, "Ko")
    );
    assert_eq!(last.source_kind, "sample");
    let eps = lib.episodes(r.character_id, false).unwrap();
    assert_eq!(eps.len(), 32);
    assert_eq!(eps[0].number, Some(1));
    assert_eq!(eps[31].number, Some(32));
    assert_eq!(eps[0].cover_key.as_deref(), Some("sample-ko-001"));
    assert!(eps.iter().all(|e| e.track_count >= 8));
    assert!(!eps.iter().any(|e| e.title.contains("Lieder")));
    assert!(seen.iter().any(|p| p.total == 32));

    // ohne Filter kommen Lieder und Box dazu (andere Figur)
    let a = artist(&c, "Leo");
    let r = import::import_artist(
        &mut lib,
        &c,
        &covers(),
        &a,
        &ImportOptions::default(),
        NOW,
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(r.added, 44);
}

#[test]
fn selected_albums_only_and_deselected_are_not_synced_later() {
    let c = SampleCatalog::with_extra(0);
    let mut lib = Library::open_in_memory().unwrap();
    let a = artist(&c, "Bobo");
    let selected: HashSet<String> = ["bobo-1", "bobo-2", "bobo-3"].map(String::from).into();
    let r = import::import_artist(
        &mut lib,
        &c,
        &covers(),
        &a,
        &ImportOptions {
            auto_follow: true,
            skip_music: true,
            selected: Some(selected),
            ..Default::default()
        },
        NOW,
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(r.added, 3);
    let ch = lib.character(r.character_id).unwrap();
    // Abgleich am nächsten Tag: nichts Neues (abgewählte bleiben weg)
    assert!(!import::sync_due(&ch, NOW + 3600));
    assert!(import::sync_due(&ch, NOW + 86_400));
    let added = import::sync_character(&mut lib, &c, &covers(), &ch, NOW + 86_400).unwrap();
    assert!(added.is_empty(), "{added:?}");
    // eine neue Folge erscheint
    c.grow().fetch_add(1, Ordering::SeqCst);
    let ch = lib.character(r.character_id).unwrap();
    let added = import::sync_character(&mut lib, &c, &covers(), &ch, NOW + 2 * 86_400).unwrap();
    assert_eq!(added, vec!["Folge 19: Das große Rennen".to_owned()]);
    let eps = lib.episodes(r.character_id, false).unwrap();
    assert_eq!(eps.last().unwrap().number, Some(19));
    assert_eq!(
        lib.character(r.character_id).unwrap().synced_at,
        Some(NOW + 2 * 86_400)
    );
}

#[test]
fn sync_all_only_touches_due_auto_follow_figures() {
    let c = SampleCatalog::with_extra(0);
    let mut lib = Library::open_in_memory().unwrap();
    let opts = |auto| ImportOptions {
        auto_follow: auto,
        skip_music: true,
        ..Default::default()
    };
    let a = import::import_artist(
        &mut lib,
        &c,
        &covers(),
        &artist(&c, "Paw"),
        &opts(true),
        NOW,
        &mut |_| {},
    )
    .unwrap();
    let b = import::import_artist(
        &mut lib,
        &c,
        &covers(),
        &artist(&c, "Sternen"),
        &opts(false),
        NOW,
        &mut |_| {},
    )
    .unwrap();
    // Ausgeblendete Folge bleibt beim Abgleich ausgeblendet und kommt nicht doppelt
    let first = lib.episodes(a.character_id, true).unwrap()[0].id;
    lib.set_episode_hidden(first, true).unwrap();
    c.grow().fetch_add(2, Ordering::SeqCst);
    let res = import::sync_all(&mut lib, &c, &covers(), NOW + 86_400).changed;
    assert_eq!(res.len(), 1);
    let (name, titles) = &res[&a.character_id];
    assert_eq!(name, "Paw Patrol");
    assert_eq!(titles.len(), 2);
    assert_eq!(lib.episodes(a.character_id, true).unwrap().len(), 62);
    assert_eq!(lib.episodes(a.character_id, false).unwrap().len(), 61);
    assert_eq!(lib.episodes(b.character_id, true).unwrap().len(), 70);
    // sofort danach: nicht fällig
    assert!(
        import::sync_all(&mut lib, &c, &covers(), NOW + 86_400 + 60)
            .changed
            .is_empty()
    );
    // Auto-Follow aus: nie
    lib.update_character(
        a.character_id,
        &CharacterPatch {
            auto_follow: Some(false),
            ..Default::default()
        },
    )
    .unwrap();
    c.grow().fetch_add(1, Ordering::SeqCst);
    assert!(
        import::sync_all(&mut lib, &c, &covers(), NOW + 9 * 86_400)
            .changed
            .is_empty()
    );
}

#[test]
fn cancel_and_duplicates() {
    let c = SampleCatalog::with_extra(0);
    let mut lib = Library::open_in_memory().unwrap();
    lib_sample::seed(&mut lib, NOW).unwrap();
    // Figur der Beispiel-Bibliothek ist schon da (gleiche Herkunft)
    let e = import::import_artist(
        &mut lib,
        &c,
        &covers(),
        &artist(&c, "Conni"),
        &ImportOptions::default(),
        NOW,
        &mut |_| {},
    )
    .unwrap_err();
    assert!(matches!(e, ImportError::AlreadyThere(_)));
    let cancel = Arc::new(AtomicBool::new(true));
    let before = lib.characters(true).unwrap().len();
    let e = import::import_artist(
        &mut lib,
        &c,
        &covers(),
        &artist(&c, "Sternen"),
        &ImportOptions {
            cancel: Some(cancel),
            ..Default::default()
        },
        NOW,
        &mut |_| {},
    )
    .unwrap_err();
    assert!(matches!(e, ImportError::Cancelled));
    assert_eq!(lib.characters(true).unwrap().len(), before);
}

#[test]
fn plan_marks_reasons() {
    let c = SampleCatalog::with_extra(0);
    let planned = import::plan(c.artist_albums("sm").unwrap(), true, &HashSet::new());
    let reasons: Vec<_> = planned.iter().filter_map(|p| p.reason).collect();
    assert_eq!(reasons.len(), 3);
    assert!(reasons.contains(&"lieder") && reasons.contains(&"sammelbox"));
    let kept: Vec<i64> = planned
        .iter()
        .filter(|p| p.keep)
        .filter_map(|p| p.number)
        .collect();
    assert_eq!(kept, (1..=24).collect::<Vec<_>>());
    assert_eq!(import::monogram("Die drei ??? Kids"), "???");
    assert_eq!(import::monogram("Paw Patrol"), "Pa");
    assert_eq!(import::monogram("Leo Lausemaus"), "Le");
}

/// Katalog, der für eine Figur (Künstler-ID) mit einem festen Fehler antwortet.
struct Failing<'a> {
    inner: &'a SampleCatalog,
    artist: String,
    err: fn() -> CatalogError,
}

impl CatalogProvider for Failing<'_> {
    fn source_kind(&self) -> &'static str {
        self.inner.source_kind()
    }
    fn label(&self) -> &'static str {
        self.inner.label()
    }
    fn artist_ref(&self, artist_id: &str) -> String {
        self.inner.artist_ref(artist_id)
    }
    fn artist_id_from_ref<'a>(&self, source_ref: &'a str) -> Option<&'a str> {
        self.inner.artist_id_from_ref(source_ref)
    }
    fn search_artists(&self, query: &str) -> Result<Vec<Artist>, CatalogError> {
        self.inner.search_artists(query)
    }
    fn artist_albums(&self, artist_id: &str) -> Result<Vec<Album>, CatalogError> {
        if artist_id == self.artist {
            return Err((self.err)());
        }
        self.inner.artist_albums(artist_id)
    }
    fn album_tracks(&self, album: &Album) -> Result<Vec<AlbumTrack>, CatalogError> {
        self.inner.album_tracks(album)
    }
    fn cover(&self, album: &Album) -> Result<Option<Vec<u8>>, CatalogError> {
        self.inner.cover(album)
    }
    fn cover_key(&self, artist_id: &str, album: &Album, number: Option<i64>) -> String {
        self.inner.cover_key(artist_id, album, number)
    }
}

#[test]
fn sync_all_skips_a_failing_figure_and_aborts_only_when_offline() {
    let c = SampleCatalog::with_extra(0);
    let mut lib = Library::open_in_memory().unwrap();
    let opts = ImportOptions {
        auto_follow: true,
        skip_music: true,
        ..Default::default()
    };
    let mut ids = Vec::new();
    let mut artists = Vec::new();
    for q in ["Paw", "Sternen"] {
        let a = artist(&c, q);
        let r =
            import::import_artist(&mut lib, &c, &covers(), &a, &opts, NOW, &mut |_| {}).unwrap();
        ids.push(r.character_id);
        artists.push(a.id);
    }
    // Sortierung der Figuren: die erste fällige Figur schlägt fehl
    let first = lib.characters(true).unwrap()[0].clone();
    let first_artist = artists[ids.iter().position(|&i| i == first.id).unwrap()].clone();
    let other = *ids.iter().find(|&&i| i != first.id).unwrap();

    // Offline bei der ersten Figur: ganzer Lauf bricht ab, nichts gesetzt
    c.grow().fetch_add(1, Ordering::SeqCst);
    let off = Failing {
        inner: &c,
        artist: first_artist.clone(),
        err: || CatalogError::Offline("kein Netz".into()),
    };
    let r = import::sync_all(&mut lib, &off, &covers(), NOW + 86_400);
    assert!(matches!(
        r.aborted,
        Some(ImportError::Catalog(CatalogError::Offline(_)))
    ));
    assert!(r.changed.is_empty());
    assert!(import::sync_due(
        &lib.characters(true).unwrap()[0],
        NOW + 86_400
    ));

    // Anderer Fehler: Figur übersprungen (synced_at gesetzt), die andere läuft weiter
    let bad = Failing {
        inner: &c,
        artist: first_artist,
        err: || CatalogError::Other("kaputtes Album".into()),
    };
    let r = import::sync_all(&mut lib, &bad, &covers(), NOW + 86_400);
    assert!(r.aborted.is_none());
    assert_eq!(r.failed, 1);
    assert_eq!(r.changed.len(), 1);
    assert!(r.changed.contains_key(&other));
    let chars = lib.characters(true).unwrap();
    assert!(chars.iter().all(|ch| !import::sync_due(ch, NOW + 86_400)));
}

#[test]
fn part_numbers_do_not_mark_duplicates() {
    let album = |id: &str, name: &str| Album {
        id: id.into(),
        uri: format!("spotify:album:{id}"),
        name: name.into(),
        release_date: Some("2020-01-01".into()),
        total_tracks: 10,
        image_url: None,
    };
    let planned = import::plan(
        vec![
            album("a", "Die Burg – Teil 1"),
            album("b", "Der Wald – Teil 1"),
            album("c", "Folge 3: Der Schatz"),
            album("d", "Folge 3: Der Schatz (Neuauflage)"),
        ],
        true,
        &HashSet::new(),
    );
    let kept: Vec<&str> = planned
        .iter()
        .filter(|p| p.keep)
        .map(|p| p.album.id.as_str())
        .collect();
    assert!(kept.contains(&"a") && kept.contains(&"b"), "{kept:?}");
    assert_eq!(kept.iter().filter(|&&id| id == "c" || id == "d").count(), 1);
}

/// Katalog, der die ersten `limit` Kapitel-Anfragen mit 429 (30 s) beantwortet.
struct Limited<'a> {
    inner: &'a SampleCatalog,
    limit: u32,
    calls: std::sync::atomic::AtomicU32,
    slept: std::sync::Mutex<std::time::Duration>,
}

impl CatalogProvider for Limited<'_> {
    fn source_kind(&self) -> &'static str {
        self.inner.source_kind()
    }
    fn label(&self) -> &'static str {
        self.inner.label()
    }
    fn artist_ref(&self, artist_id: &str) -> String {
        self.inner.artist_ref(artist_id)
    }
    fn artist_id_from_ref<'a>(&self, source_ref: &'a str) -> Option<&'a str> {
        self.inner.artist_id_from_ref(source_ref)
    }
    fn search_artists(&self, query: &str) -> Result<Vec<Artist>, CatalogError> {
        self.inner.search_artists(query)
    }
    fn artist_albums(&self, artist_id: &str) -> Result<Vec<Album>, CatalogError> {
        self.inner.artist_albums(artist_id)
    }
    fn album_tracks(&self, album: &Album) -> Result<Vec<AlbumTrack>, CatalogError> {
        if self.calls.fetch_add(1, Ordering::SeqCst) < self.limit {
            return Err(CatalogError::RateLimited(std::time::Duration::from_secs(
                30,
            )));
        }
        self.inner.album_tracks(album)
    }
    fn cover(&self, album: &Album) -> Result<Option<Vec<u8>>, CatalogError> {
        self.inner.cover(album)
    }
    fn cover_key(&self, artist_id: &str, album: &Album, number: Option<i64>) -> String {
        self.inner.cover_key(artist_id, album, number)
    }
    fn sleep(&self, d: std::time::Duration) {
        *self.slept.lock().unwrap() += d;
    }
}

#[test]
fn import_waits_out_rate_limits_instead_of_failing() {
    let c = SampleCatalog::with_extra(0);
    let opts = ImportOptions {
        skip_music: true,
        ..Default::default()
    };
    let limited = |limit| Limited {
        inner: &c,
        limit,
        calls: Default::default(),
        slept: Default::default(),
    };
    // zweimal 429: abgewartet, Import vollständig
    let p = limited(2);
    let mut lib = Library::open_in_memory().unwrap();
    let r = import::import_artist(
        &mut lib,
        &p,
        &covers(),
        &artist(&c, "Paw"),
        &opts,
        NOW,
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(lib.episodes(r.character_id, true).unwrap().len(), r.added);
    assert_eq!(*p.slept.lock().unwrap(), std::time::Duration::from_secs(60));
    // dauerhaft 429: nach IMPORT_MAX_WAITS Abbruch, keine Halb-Figur
    let p = limited(u32::MAX);
    let mut lib = Library::open_in_memory().unwrap();
    let e = import::import_artist(
        &mut lib,
        &p,
        &covers(),
        &artist(&c, "Paw"),
        &opts,
        NOW,
        &mut |_| {},
    )
    .unwrap_err();
    assert!(matches!(
        e,
        ImportError::Catalog(CatalogError::RateLimited(_))
    ));
    assert!(lib.characters(true).unwrap().is_empty());
}

#[test]
fn cleanup_removes_half_imported_figures_and_orphan_covers() {
    let c = SampleCatalog::with_extra(0);
    let dir = std::env::temp_dir().join(format!("cassetto-cleanup-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut lib = Library::open_in_memory().unwrap();
    // fertige Figur, vom Nutzer ausgeblendet: bleibt
    let done = import::import_artist(
        &mut lib,
        &c,
        &dir,
        &artist(&c, "Paw"),
        &ImportOptions::default(),
        NOW,
        &mut |_| {},
    )
    .unwrap();
    lib.update_character(
        done.character_id,
        &CharacterPatch {
            hidden: Some(true),
            ..Default::default()
        },
    )
    .unwrap();
    // Halb-Figur (Import abgebrochen): ausgeblendet, nie abgeglichen
    let half = lib
        .add_character(&cassetto_library::NewCharacter {
            name: "Halb".into(),
            source_kind: "spotify".into(),
            ..Default::default()
        })
        .unwrap();
    lib.update_character(
        half,
        &CharacterPatch {
            hidden: Some(true),
            ..Default::default()
        },
    )
    .unwrap();
    for f in [
        "sp-weg_236.png",
        "sp-weg_480.png",
        "x.tmp123-4",
        "sample-a-001_236.png",
    ] {
        std::fs::write(dir.join(f), b"x").unwrap();
    }
    let (figures, files) = import::cleanup_aborted(&lib, &dir);
    assert_eq!((figures, files), (1, 3));
    let ids: Vec<i64> = lib.characters(true).unwrap().iter().map(|c| c.id).collect();
    assert!(ids.contains(&done.character_id) && !ids.contains(&half));
    assert!(dir.join("sample-a-001_236.png").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

fn album(id: &str, name: &str, date: &str, tracks: u32) -> Album {
    Album {
        id: id.into(),
        uri: format!("spotify:album:{id}"),
        name: name.into(),
        release_date: Some(date.into()),
        total_tracks: tracks,
        image_url: None,
    }
}

/// Unterreihen mit eigener Zählung (echte Muster aus „Bibi Blocksberg“)
/// fallen nicht als „doppelt“ weg und stehen hinter der Hauptreihe.
#[test]
fn sub_series_keep_their_albums_but_not_their_numbers() {
    let albums = vec![
        album("m1", "Folge 1: Hexen gibt es doch", "1980-01-01", 32),
        album("m2", "Folge 2: Hexerei in der Schule", "1980-01-01", 35),
        album("m3", "Folge 3: Die Zauberlimonade", "1980-01-01", 41),
        album("m3b", "Folge 3: Die Zauberlimonade", "2020-01-01", 41),
        album(
            "e1",
            "Englisch lernen mit Bibi Blocksberg - Folge 1: Der Schatz",
            "2012-03-01",
            13,
        ),
        album(
            "e2",
            "Englisch lernen mit Bibi Blocksberg - Folge 2 - Hexenfest",
            "2012-04-01",
            13,
        ),
        album(
            "k1",
            "Kampf um Kartoffelbrei (Special) - Teil 1: Malicias Rache",
            "2025-01-01",
            5,
        ),
        album(
            "k2",
            "Kampf um Kartoffelbrei (Special) - Teil 2: Auf heißer Spur",
            "2025-02-01",
            6,
        ),
        album("w", "Weihnachtsfolgen", "2026-11-20", 273),
        album("g", "Grusel-Fälle", "2024-10-01", 369),
    ];
    let p = import::plan(albums, true, &HashSet::new());
    let kept: Vec<(&str, Option<i64>)> = p
        .iter()
        .filter(|x| x.keep)
        .map(|x| (x.album.id.as_str(), x.number))
        .collect();
    assert_eq!(
        kept,
        vec![
            ("m1", Some(1)),
            ("m2", Some(2)),
            ("m3", Some(3)),
            ("e1", None),
            ("e2", None),
            ("k1", None),
            ("k2", None),
        ]
    );
    let reason = |id: &str| p.iter().find(|x| x.album.id == id).unwrap().reason;
    assert_eq!(reason("m3b"), Some("doppelt"));
    assert_eq!(reason("w"), Some("sammelbox"));
    assert_eq!(reason("g"), Some("sammelbox"));

    // Abgleich: neue Folge der Unterreihe, Kontext aus den vorhandenen Titeln
    let existing = import::Existing {
        numbers: [1, 2, 3].into(),
        titles: p
            .iter()
            .filter(|x| x.keep)
            .map(|x| x.album.name.clone())
            .collect(),
    };
    let new = vec![album(
        "e3",
        "Englisch lernen mit Bibi Blocksberg - Folge 3 - Das Hex-Tagebuch",
        "2012-05-01",
        14,
    )];
    let p = import::plan_with(new, true, &existing);
    assert!(p[0].keep, "{p:?}");
    assert_eq!(p[0].number, None);
}

#[test]
fn daily_sync_reads_recent_albums_and_all_once_a_week() {
    assert_eq!(import::date_of(0), "1970-01-01");
    assert_eq!(import::date_of(1_795_418_685), "2026-11-23");
    assert_eq!(import::date_of(951_782_400), "2000-02-29");
    // genau einer von sieben Tagen je Figur
    let days: Vec<bool> = (0..7)
        .map(|d| import::full_sync_day(5, 1_795_418_685 + d * 86_400))
        .collect();
    assert_eq!(days.iter().filter(|x| **x).count(), 1);
}

#[test]
fn sync_takes_at_most_two_figures_per_tick() {
    let c = SampleCatalog::with_extra(0);
    let mut lib = Library::open_in_memory().unwrap();
    let opts = ImportOptions {
        auto_follow: true,
        skip_music: true,
        ..Default::default()
    };
    for q in ["Paw", "Sternen", "Leo"] {
        import::import_artist(
            &mut lib,
            &c,
            &covers(),
            &artist(&c, q),
            &opts,
            NOW,
            &mut |_| {},
        )
        .unwrap();
    }
    let due = |lib: &Library, t| {
        lib.characters(true)
            .unwrap()
            .iter()
            .filter(|ch| import::sync_due(ch, t))
            .count()
    };
    let t = NOW + 86_400;
    assert_eq!(due(&lib, t), 3);
    let r = import::sync_all(&mut lib, &c, &covers(), t);
    assert!(r.aborted.is_none());
    assert_eq!(due(&lib, t), 1, "nur zwei je Takt");
    // nächster Takt: die übrige
    import::sync_all(&mut lib, &c, &covers(), t + 3600);
    assert_eq!(due(&lib, t + 3600), 0);
}

#[test]
fn reissues_with_series_prefix_are_duplicates_not_a_sub_series() {
    let albums = vec![
        album("o1", "Folge 1: Der Vulkan", "2004-01-01", 20),
        album("o2", "Folge 2: Das Baumhaus", "2004-02-01", 21),
        album("o3", "Folge 3: Die Insel", "2004-03-01", 22),
        album(
            "n1",
            "Der kleine Drache Kokosnuss - Folge 1: Der Vulkan",
            "2021-01-01",
            20,
        ),
        album(
            "n2",
            "Der kleine Drache Kokosnuss - Folge 2: Das Baumhaus (Neuauflage)",
            "2021-02-01",
            21,
        ),
        // Unterreihe mit eigener Zählung bleibt eine
        album("m1", "Kokosnuss Minis - Folge 1: Der Ball", "2022-01-01", 6),
        album(
            "m2",
            "Kokosnuss Minis - Folge 2: Die Muschel",
            "2022-02-01",
            6,
        ),
    ];
    let p = import::plan(albums, true, &HashSet::new());
    let kept: Vec<(&str, Option<i64>)> = p
        .iter()
        .filter(|x| x.keep)
        .map(|x| (x.album.id.as_str(), x.number))
        .collect();
    assert_eq!(
        kept,
        vec![
            ("o1", Some(1)),
            ("o2", Some(2)),
            ("o3", Some(3)),
            ("m1", None),
            ("m2", None),
        ]
    );
    let reason = |id: &str| p.iter().find(|x| x.album.id == id).unwrap().reason;
    assert_eq!(reason("n1"), Some("doppelt"));
    assert_eq!(reason("n2"), Some("doppelt"));
}

#[test]
fn only_explicitly_deselected_albums_are_skipped_and_unknown_ones_come_later() {
    let c = SampleCatalog::with_extra(0);
    let mut lib = Library::open_in_memory().unwrap();
    let a = artist(&c, "Bobo");
    // Die Eltern sahen eine ältere Liste (bis Folge 17); Folge 18 kam
    // während des Wartens dazu und ist ihnen unbekannt
    let selected: HashSet<String> = ["bobo-1", "bobo-2", "bobo-3"].map(String::from).into();
    let deselected: HashSet<String> = (4..=17).map(|n| format!("bobo-{n}")).collect();
    let r = import::import_artist(
        &mut lib,
        &c,
        &covers(),
        &a,
        &ImportOptions {
            auto_follow: true,
            skip_music: true,
            selected: Some(selected),
            deselected: Some(deselected),
            ..Default::default()
        },
        NOW,
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(r.added, 3, "unbekannte Folge nicht übertragen");
    let skipped = lib.skipped_albums(r.character_id).unwrap();
    assert_eq!(skipped.len(), 14);
    assert!(!skipped.contains("sample:bobo:18"));
    // Abgleich bringt Folge 18 als neu, die abgewählten nicht
    let ch = lib.character(r.character_id).unwrap();
    let added = import::sync_character(&mut lib, &c, &covers(), &ch, NOW + 86_400).unwrap();
    assert_eq!(added.len(), 1, "{added:?}");
    assert!(added[0].starts_with("Folge 18:"), "{added:?}");
}

/// Katalog, dessen geprüfte ganze Liste an der Grenze scheitert (die
/// gewöhnliche liefert eine gespeicherte).
struct StrictLimited<'a>(&'a SampleCatalog);

impl CatalogProvider for StrictLimited<'_> {
    fn source_kind(&self) -> &'static str {
        self.0.source_kind()
    }
    fn label(&self) -> &'static str {
        self.0.label()
    }
    fn artist_ref(&self, artist_id: &str) -> String {
        self.0.artist_ref(artist_id)
    }
    fn artist_id_from_ref<'a>(&self, source_ref: &'a str) -> Option<&'a str> {
        self.0.artist_id_from_ref(source_ref)
    }
    fn search_artists(&self, query: &str) -> Result<Vec<Artist>, CatalogError> {
        self.0.search_artists(query)
    }
    fn artist_albums(&self, artist_id: &str) -> Result<Vec<Album>, CatalogError> {
        self.0.artist_albums(artist_id)
    }
    fn artist_albums_checked(&self, _artist_id: &str) -> Result<Vec<Album>, CatalogError> {
        Err(CatalogError::RateLimited(std::time::Duration::from_secs(
            600,
        )))
    }
    fn album_tracks(&self, album: &Album) -> Result<Vec<AlbumTrack>, CatalogError> {
        self.0.album_tracks(album)
    }
    fn cover(&self, album: &Album) -> Result<Option<Vec<u8>>, CatalogError> {
        self.0.cover(album)
    }
    fn cover_key(&self, artist_id: &str, album: &Album, number: Option<i64>) -> String {
        self.0.cover_key(artist_id, album, number)
    }
}

#[test]
fn weekly_full_sync_does_not_settle_for_an_unchecked_list() {
    let c = SampleCatalog::with_extra(0);
    let mut lib = Library::open_in_memory().unwrap();
    let r = import::import_artist(
        &mut lib,
        &c,
        &covers(),
        &artist(&c, "Leo"),
        &ImportOptions {
            auto_follow: true,
            ..Default::default()
        },
        NOW,
        &mut |_| {},
    )
    .unwrap();
    let id = r.character_id;
    let full = (1..=7)
        .map(|d| NOW + d * 86_400)
        .find(|&t| import::full_sync_day(id, t))
        .unwrap();
    let daily = (1..=7)
        .map(|d| NOW + d * 86_400)
        .find(|&t| !import::full_sync_day(id, t))
        .unwrap();
    let p = StrictLimited(&c);
    let ch = lib.character(id).unwrap();
    // Wochentag: Fehler, synced_at bleibt (nächster Takt versucht es wieder)
    let e = import::sync_character(&mut lib, &p, &covers(), &ch, full).unwrap_err();
    assert!(matches!(
        e,
        ImportError::Catalog(CatalogError::RateLimited(_))
    ));
    assert_eq!(lib.character(id).unwrap().synced_at, Some(NOW));
    // täglicher Abgleich nimmt die gewöhnliche Liste
    import::sync_character(&mut lib, &p, &covers(), &ch, daily).unwrap();
    assert_eq!(lib.character(id).unwrap().synced_at, Some(daily));
}

/// Figurenbilder (`sp-artist-…`) liegen wie Cover im Cover-Ordner: Das
/// Aufräumen lässt genutzte stehen, Löschen der Figur nimmt ihr Bild mit.
#[test]
fn character_images_are_kept_while_used_and_deleted_with_the_figure() {
    let c = SampleCatalog::with_extra(0);
    let dir = std::env::temp_dir().join(format!("cassetto-cleanup-img-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut lib = Library::open_in_memory().unwrap();
    let done = import::import_artist(
        &mut lib,
        &c,
        &dir,
        &artist(&c, "Paw"),
        &ImportOptions::default(),
        NOW,
        &mut |_| {},
    )
    .unwrap()
    .character_id;
    // Halb-Figur eines abgebrochenen Imports, schon mit Bild
    let half = lib
        .add_character(&cassetto_library::NewCharacter {
            name: "Halb".into(),
            source_kind: "spotify".into(),
            ..Default::default()
        })
        .unwrap();
    lib.update_character(
        half,
        &CharacterPatch {
            hidden: Some(true),
            ..Default::default()
        },
    )
    .unwrap();
    lib.set_character_image(done, Some("sp-artist-done"))
        .unwrap();
    lib.set_character_image(half, Some("sp-artist-half"))
        .unwrap();
    for key in ["sp-artist-done", "sp-artist-half", "sp-artist-weg"] {
        for px in cassetto_catalog::covers::SIZES {
            std::fs::write(dir.join(format!("{key}_{px}.png")), b"x").unwrap();
        }
    }
    let (figures, files) = import::cleanup_aborted(&lib, &dir);
    // Halb-Figur samt Bild (3 Dateien beim Löschen), verwaistes Bild (3)
    assert_eq!((figures, files), (1, 3));
    assert!(!dir.join("sp-artist-half_262.png").exists());
    assert!(!dir.join("sp-artist-weg_262.png").exists());
    for px in cassetto_catalog::covers::SIZES {
        assert!(dir.join(format!("sp-artist-done_{px}.png")).exists());
    }
    // Figur löschen: Bild weg
    assert!(import::remove_character(&lib, &dir, done));
    assert!(!dir.join("sp-artist-done_262.png").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Notbetrieb (leere Ersatz-Bibliothek im Speicher): Die Cover gehören der
/// eigentlichen Bibliothek. Aufräumen, Löschen und Nachladen lassen den
/// Cover-Ordner in Ruhe.
#[test]
fn emergency_library_never_deletes_covers() {
    let c = SampleCatalog::with_extra(0);
    let dir = std::env::temp_dir().join(format!("cassetto-emergency-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let files = [
        "sp-album1_262.png",
        "sp-artist-x_262.png",
        "sp-artist-x_480.png",
        "x.tmp123-4",
    ];
    for f in files {
        std::fs::write(dir.join(f), b"x").unwrap();
    }
    let mut lib = Library::open_in_memory().unwrap().into_emergency();
    assert!(lib.is_emergency());
    assert_eq!(import::cleanup_aborted(&lib, &dir), (0, 0));
    // eine Figur im Notbetrieb mit demselben Bild-Schlüssel wie eine der
    // eigentlichen Bibliothek: Löschen lässt die Dateien liegen
    let id = import::import_artist(
        &mut lib,
        &c,
        &dir,
        &artist(&c, "Paw"),
        &ImportOptions::default(),
        NOW,
        &mut |_| {},
    )
    .unwrap()
    .character_id;
    lib.set_character_image(id, Some("sp-artist-x")).unwrap();
    assert!(import::remove_character(&lib, &dir, id));
    assert!(lib.characters(true).unwrap().is_empty());
    let r = import::backfill_images(&lib, &c, &dir, NOW);
    assert_eq!(r.added, 0);
    for f in files {
        assert!(dir.join(f).exists(), "{f}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------- Einschlafhörbücher

fn sleep_dir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("cassetto-sleep-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Zeile der Figur „Einschlafen“ direkt aus der Datenbank (`character()`
/// sieht sie nicht): (auto_follow, synced_at, image_key, image_tried_at)
fn sleep_row(lib: &Library) -> (bool, Option<i64>, Option<String>, Option<i64>) {
    lib.connection()
        .query_row(
            "SELECT auto_follow, synced_at, image_key, image_tried_at FROM characters WHERE kind = 'sleep'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .unwrap()
}

#[test]
fn sleep_album_lands_in_the_hidden_figure_and_at_the_end_of_the_list() {
    let c = SampleCatalog::with_extra(0);
    let dir = sleep_dir("import");
    let mut lib = Library::open_in_memory().unwrap();
    lib_sample::seed(&mut lib, NOW).unwrap();
    let figures = lib.characters(true).unwrap().len();
    // eine Folge einer Figur steht schon in der Liste
    let conni = lib.characters(true).unwrap()[3].id;
    let first = lib.episodes(conni, false).unwrap()[0].id;
    assert!(lib.add_sleep_item(first, NOW).unwrap());

    let mut steps = Vec::new();
    let r = import::import_sleep_album(&mut lib, &c, &dir, "mondbaer", None, NOW + 10, &mut |p| {
        steps.push(p.clone())
    })
    .unwrap();
    assert!(r.added);
    assert_eq!(r.title, "Mondbär – Gute-Nacht-Geschichten");
    assert_eq!(steps.first().unwrap().done, 0);
    assert_eq!(steps.last().unwrap().done, steps.last().unwrap().total);
    let items = lib.sleep_items().unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[1].episode.id, r.episode_id);
    assert_eq!(items[1].figure, None);
    assert_eq!(items[0].figure.as_deref(), Some("Conni"));
    let ep = &items[1].episode;
    assert_eq!(ep.track_count, 8);
    assert_eq!(ep.duration_ms, 52 * 60_000);
    assert_eq!(ep.source_uri, "sample:sleep:mondbaer");
    assert_eq!(ep.cover_key.as_deref(), Some("sample-sleep-mondbaer"));
    for px in [236, 262, 480] {
        assert!(
            dir.join(format!("sample-sleep-mondbaer_{px}.png")).exists(),
            "{px}"
        );
    }
    assert_eq!(lib.tracks(ep.id).unwrap().len(), 8);
    // nie auf der Startseite oder in der Figurenliste
    assert_eq!(lib.characters(true).unwrap().len(), figures);
    assert!(lib.only_sample_data().unwrap());
    // versteckte Figur: ausgeblendet, ohne Abgleich, ohne Lieder-Filter
    assert_eq!(sleep_row(&lib), (false, None, None, None));

    // zweites Mal: nicht doppelt
    let again =
        import::import_sleep_album(&mut lib, &c, &dir, "mondbaer", None, NOW + 20, &mut |_| {})
            .unwrap();
    assert!(!again.added);
    assert_eq!(again.episode_id, r.episode_id);
    assert_eq!(lib.sleep_items().unwrap().len(), 2);
    let sleep = lib.sleep_character().unwrap().unwrap();
    assert_eq!(lib.episodes(sleep, true).unwrap().len(), 1);

    // in der Figur, aber nicht mehr in der Liste: nur wieder hinten anhängen
    lib.connection()
        .execute(
            "DELETE FROM sleep_items WHERE episode_id = ?1",
            [r.episode_id],
        )
        .unwrap();
    let back =
        import::import_sleep_album(&mut lib, &c, &dir, "mondbaer", None, NOW + 30, &mut |_| {})
            .unwrap();
    assert!(!back.added);
    assert_eq!(back.episode_id, r.episode_id);
    assert_eq!(lib.episodes(sleep, true).unwrap().len(), 1);
    assert_eq!(
        lib.sleep_items().unwrap().last().unwrap().episode.id,
        r.episode_id
    );

    // als Folge einer Figur schon in der Liste: diese Folge, nichts geholt
    let fig = lib
        .add_episode(
            &cassetto_library::NewEpisode {
                character_id: conni,
                source_uri: "sample:sleep:wald".into(),
                title: "Leise Waldgeschichten".into(),
                ..Default::default()
            },
            NOW,
        )
        .unwrap();
    lib.add_sleep_item(fig, NOW).unwrap();
    let w = import::import_sleep_album(&mut lib, &c, &dir, "wald", None, NOW, &mut |_| {}).unwrap();
    assert_eq!((w.added, w.episode_id), (false, fig));
    assert_eq!(w.figure.as_deref(), Some("Conni"));
    assert_eq!(lib.episodes(sleep, true).unwrap().len(), 1);
    assert!(!dir.join("sample-sleep-wald_236.png").exists());

    // Folge einer Figur, aber nicht in der Liste: diese Folge aufnehmen statt
    // das Album ein zweites Mal zu holen
    let meer = lib
        .add_episode(
            &cassetto_library::NewEpisode {
                character_id: conni,
                source_uri: "sample:sleep:meer".into(),
                title: "Traumreise ans Meer".into(),
                ..Default::default()
            },
            NOW,
        )
        .unwrap();
    let m = import::import_sleep_album(&mut lib, &c, &dir, "meer", None, NOW, &mut |_| {}).unwrap();
    assert_eq!(
        (m.added, m.episode_id, m.figure.as_deref()),
        (false, meer, Some("Conni"))
    );
    assert_eq!(lib.sleep_items().unwrap().last().unwrap().episode.id, meer);
    assert_eq!(lib.episodes(sleep, true).unwrap().len(), 1);
    assert!(!dir.join("sample-sleep-meer_236.png").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sleep_import_errors_leave_nothing_behind() {
    let c = SampleCatalog::with_extra(0);
    let dir = sleep_dir("errors");
    let mut lib = Library::open_in_memory().unwrap();
    let e = import::import_sleep_album(&mut lib, &c, &dir, "gibts-nicht", None, NOW, &mut |_| {})
        .unwrap_err();
    assert!(matches!(e, ImportError::Catalog(CatalogError::NotFound)));
    let cancel = AtomicBool::new(true);
    let e = import::import_sleep_album(&mut lib, &c, &dir, "meer", Some(&cancel), NOW, &mut |_| {})
        .unwrap_err();
    assert!(matches!(e, ImportError::Cancelled));
    assert!(lib.sleep_items().unwrap().is_empty());
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
    // ohne abspielbare Titel: Fehler, keine leere Folge, kein Cover
    let e = import::import_sleep_album(
        &mut lib,
        &NoTracks(&c),
        &dir,
        "meer",
        None,
        NOW,
        &mut |_| {},
    )
    .unwrap_err();
    assert!(matches!(e, ImportError::NoTracks), "{e:?}");
    assert!(lib.sleep_items().unwrap().is_empty());
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Albensuche wie der Beispielkatalog, aber ohne abspielbare Titel.
struct NoTracks<'a>(&'a SampleCatalog);

impl CatalogProvider for NoTracks<'_> {
    fn source_kind(&self) -> &'static str {
        self.0.source_kind()
    }
    fn label(&self) -> &'static str {
        self.0.label()
    }
    fn artist_ref(&self, artist_id: &str) -> String {
        self.0.artist_ref(artist_id)
    }
    fn artist_id_from_ref<'a>(&self, source_ref: &'a str) -> Option<&'a str> {
        self.0.artist_id_from_ref(source_ref)
    }
    fn search_artists(&self, query: &str) -> Result<Vec<Artist>, CatalogError> {
        self.0.search_artists(query)
    }
    fn artist_albums(&self, artist_id: &str) -> Result<Vec<Album>, CatalogError> {
        self.0.artist_albums(artist_id)
    }
    fn album(&self, album_id: &str) -> Result<cassetto_catalog::FoundAlbum, CatalogError> {
        self.0.album(album_id)
    }
    fn album_tracks(&self, _album: &Album) -> Result<Vec<AlbumTrack>, CatalogError> {
        Ok(Vec::new())
    }
    fn cover(&self, album: &Album) -> Result<Option<Vec<u8>>, CatalogError> {
        self.0.cover(album)
    }
    fn cover_key(&self, artist_id: &str, album: &Album, number: Option<i64>) -> String {
        self.0.cover_key(artist_id, album, number)
    }
}

#[test]
fn sync_backfill_and_cleanup_never_touch_the_hidden_figure() {
    let c = SampleCatalog::with_extra(0);
    let dir = sleep_dir("sync");
    let mut lib = Library::open_in_memory().unwrap();
    lib_sample::seed(&mut lib, NOW).unwrap();
    let r =
        import::import_sleep_album(&mut lib, &c, &dir, "stern", None, NOW, &mut |_| {}).unwrap();
    // die Figur sähe für Abgleich und Bild fällig aus, wäre sie eine Figur
    // des Beispielkatalogs mit „Neue Folgen automatisch“
    lib.connection()
        .execute(
            "UPDATE characters SET auto_follow = 1, source_kind = 'sample', source_ref = 'sample:ko'
             WHERE kind = 'sleep'",
            [],
        )
        .unwrap();
    c.grow().fetch_add(1, Ordering::SeqCst);
    let sync = import::sync_all(&mut lib, &c, &dir, NOW + 2 * 86_400);
    assert!(sync.aborted.is_none());
    let images = import::backfill_images(&lib, &c, &dir, NOW + 2 * 86_400);
    assert!(images.aborted.is_none());
    assert_eq!(sleep_row(&lib), (true, None, None, None));
    let sleep = lib.sleep_character().unwrap().unwrap();
    assert_eq!(lib.episodes(sleep, true).unwrap().len(), 1);
    // Aufräumen beim Start: Liste bleibt, die Figur auch
    assert_eq!(import::cleanup_aborted(&lib, &dir), (0, 0));
    assert_eq!(lib.sleep_items().unwrap()[0].episode.id, r.episode_id);
    assert!(dir.join("sample-sleep-stern_480.png").exists());

    // abgebrochen zwischen Folge und Listeneintrag: Folge und Cover weg
    let orphan =
        import::import_sleep_album(&mut lib, &c, &dir, "fuchs", None, NOW, &mut |_| {}).unwrap();
    lib.connection()
        .execute(
            "DELETE FROM sleep_items WHERE episode_id = ?1",
            [orphan.episode_id],
        )
        .unwrap();
    import::cleanup_aborted(&lib, &dir);
    assert!(lib.episode(orphan.episode_id).is_err());
    assert!(!dir.join("sample-sleep-fuchs_236.png").exists());
    assert!(lib.episode(r.episode_id).is_ok());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn removing_a_sleep_item_deletes_own_episodes_and_unused_covers_only() {
    let c = SampleCatalog::with_extra(0);
    let dir = sleep_dir("remove");
    let mut lib = Library::open_in_memory().unwrap();
    lib_sample::seed(&mut lib, NOW).unwrap();
    let own =
        import::import_sleep_album(&mut lib, &c, &dir, "ruhe", None, NOW, &mut |_| {}).unwrap();
    let conni = lib.characters(true).unwrap()[3].id;
    let fig = lib.episodes(conni, false).unwrap()[2].id;
    lib.add_sleep_item(fig, NOW).unwrap();
    // Folge einer Figur: bleibt bei ihr
    let r = import::remove_sleep_item(&mut lib, &dir, fig).unwrap();
    assert!(!r.episode_deleted);
    assert!(lib.episode(fig).is_ok());
    // eigene Folge: samt Kapiteln und Covern weg
    let r = import::remove_sleep_item(&mut lib, &dir, own.episode_id).unwrap();
    assert!(r.episode_deleted);
    assert!(lib.episode(own.episode_id).is_err());
    assert!(lib.tracks(own.episode_id).unwrap().is_empty());
    assert!(!dir.join("sample-sleep-ruhe_480.png").exists());
    assert!(matches!(
        import::remove_sleep_item(&mut lib, &dir, own.episode_id),
        Err(cassetto_library::Error::NotFound)
    ));
    // Cover, das eine andere Folge noch nutzt, bleibt
    let a = import::import_sleep_album(&mut lib, &c, &dir, "meer", None, NOW, &mut |_| {}).unwrap();
    lib.add_episode(
        &cassetto_library::NewEpisode {
            character_id: conni,
            source_uri: "x".into(),
            title: "x".into(),
            cover_key: Some("sample-sleep-meer".into()),
            ..Default::default()
        },
        NOW,
    )
    .unwrap();
    import::remove_sleep_item(&mut lib, &dir, a.episode_id).unwrap();
    assert!(dir.join("sample-sleep-meer_480.png").exists());
    let _ = std::fs::remove_dir_all(&dir);
}
