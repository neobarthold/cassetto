use super::*;

const NOW: i64 = 1_800_000_000;
const H: i64 = 3600;

fn lib_with_figure(episodes: u32) -> (Library, i64, Vec<i64>) {
    let lib = Library::open_in_memory().unwrap();
    let c = lib
        .add_character(&NewCharacter {
            name: "Bibi".into(),
            color1: 0x112233,
            color2: 0x445566,
            monogram: "Bi".into(),
            source_kind: "spotify".into(),
            source_ref: Some("spotify:artist:x".into()),
            ..Default::default()
        })
        .unwrap();
    let ids = (1..=episodes)
        .map(|n| {
            lib.add_episode(
                &NewEpisode {
                    character_id: c,
                    source_uri: format!("spotify:album:{n}"),
                    title: format!("Folge {n}"),
                    number: Some(n as i64),
                    duration_ms: 1000,
                    ..Default::default()
                },
                NOW,
            )
            .unwrap()
        })
        .collect();
    (lib, c, ids)
}

#[test]
fn crud_characters_and_episodes() {
    let (lib, c, ids) = lib_with_figure(3);
    assert!(!lib.is_empty().unwrap());
    let chars = lib.characters(false).unwrap();
    assert_eq!(chars.len(), 1);
    assert_eq!(chars[0].name, "Bibi");
    assert_eq!(chars[0].color1, 0x112233);
    lib.rename_character(c, "Bibi B.").unwrap();
    assert_eq!(lib.character(c).unwrap().name, "Bibi B.");

    let eps = lib.episodes(c, false).unwrap();
    assert_eq!(eps.iter().map(|e| e.id).collect::<Vec<_>>(), ids);
    lib.set_episode_hidden(ids[1], true).unwrap();
    assert_eq!(lib.episodes(c, false).unwrap().len(), 2);
    assert_eq!(lib.episodes(c, true).unwrap().len(), 3);
    assert_eq!(lib.next_episode(ids[0]).unwrap(), Some(ids[2]));
    assert_eq!(lib.next_episode(ids[2]).unwrap(), None);

    lib.set_character_hidden(c, true).unwrap();
    assert!(lib.characters(false).unwrap().is_empty());
    assert_eq!(lib.characters(true).unwrap().len(), 1);

    // Löschen nimmt Folgen und Hörstand mit
    lib.save_progress(ids[0], 1, 500, NOW).unwrap();
    lib.delete_character(c).unwrap();
    assert!(lib.is_empty().unwrap());
    assert!(lib.progress(ids[0]).unwrap().is_none());
    assert!(matches!(lib.episode(ids[0]), Err(Error::NotFound)));
}

#[test]
fn episodes_sorted_by_number_then_date() {
    let lib = Library::open_in_memory().unwrap();
    let c = lib
        .add_character(&NewCharacter {
            name: "X".into(),
            source_kind: "spotify".into(),
            ..Default::default()
        })
        .unwrap();
    let add = |uri: &str, number: Option<i64>, date: Option<&str>| {
        lib.add_episode(
            &NewEpisode {
                character_id: c,
                source_uri: uri.into(),
                title: uri.into(),
                number,
                release_date: date.map(Into::into),
                ..Default::default()
            },
            NOW,
        )
        .unwrap()
    };
    add("ohne-b", None, Some("2020-02-01"));
    add("zwei", Some(2), None);
    add("ohne-a", None, Some("2019-01-01"));
    add("eins", Some(1), None);
    let order: Vec<String> = lib
        .episodes(c, false)
        .unwrap()
        .into_iter()
        .map(|e| e.source_uri)
        .collect();
    assert_eq!(order, ["eins", "zwei", "ohne-a", "ohne-b"]);
}

#[test]
fn tracks_set_duration_and_count() {
    let (mut lib, _, ids) = lib_with_figure(1);
    let tracks = vec![
        Track {
            uri: "t1".into(),
            title: "A".into(),
            duration_ms: 1000,
        },
        Track {
            uri: "t2".into(),
            title: "B".into(),
            duration_ms: 2500,
        },
    ];
    lib.set_tracks(ids[0], &tracks).unwrap();
    assert_eq!(lib.tracks(ids[0]).unwrap(), tracks);
    let e = lib.episode(ids[0]).unwrap();
    assert_eq!((e.track_count, e.duration_ms), (2, 3500));
    // Ersetzen
    lib.set_tracks(ids[0], &tracks[..1]).unwrap();
    assert_eq!(lib.tracks(ids[0]).unwrap().len(), 1);
}

#[test]
fn progress_save_finish_and_counts() {
    let (lib, c, ids) = lib_with_figure(3);
    lib.save_progress(ids[0], 2, 1234, NOW).unwrap();
    let p = lib.progress(ids[0]).unwrap().unwrap();
    assert_eq!((p.track_index, p.position_ms, p.finished), (2, 1234, false));
    lib.mark_finished(ids[0], NOW + 5).unwrap();
    let p = lib.progress(ids[0]).unwrap().unwrap();
    assert_eq!((p.track_index, p.position_ms, p.finished), (0, 0, true));
    assert_eq!(p.updated_at, NOW + 5);
    assert_eq!(lib.finished_count(c).unwrap(), 1);
    // Wieder anfangen hebt "gehört" auf
    lib.save_progress(ids[0], 0, 10, NOW + 6).unwrap();
    assert!(!lib.progress(ids[0]).unwrap().unwrap().finished);
    assert_eq!(lib.finished_count(c).unwrap(), 0);
    assert_eq!(lib.progress_for_character(c).unwrap().len(), 1);
    assert_eq!(lib.last_played().unwrap().unwrap().0.id, ids[0]);
}

/// Uhr ohne RTC: Steht die Uhr nach einem Neustart zurück, bleibt der
/// zuletzt gespeicherte Hörstand trotzdem der jüngste.
#[test]
fn saved_progress_stays_newest_when_clock_goes_back() {
    let (lib, _, ids) = lib_with_figure(3);
    assert_eq!(lib.save_progress(ids[0], 1, 500, NOW).unwrap(), NOW);
    // Neustart ohne Netz: Uhr steht auf 1970
    let at = lib.save_progress(ids[1], 2, 700, 100).unwrap();
    assert_eq!(at, NOW + 1);
    assert_eq!(lib.progress(ids[1]).unwrap().unwrap().updated_at, NOW + 1);
    assert_eq!(lib.last_played().unwrap().unwrap().0.id, ids[1]);
    let at = lib.mark_finished(ids[2], 200).unwrap();
    assert_eq!(at, NOW + 2);
    assert_eq!(lib.last_played().unwrap().unwrap().0.id, ids[2]);
    // dieselbe Folge noch einmal: rückt weiter vor
    assert_eq!(lib.save_progress(ids[0], 1, 900, 300).unwrap(), NOW + 3);
    assert_eq!(lib.last_played().unwrap().unwrap().0.id, ids[0]);
    // Uhr wieder richtig: die echte Zeit gilt
    assert_eq!(lib.save_progress(ids[1], 0, 1, NOW + H).unwrap(), NOW + H);
    let p = lib.progress(ids[1]).unwrap().unwrap();
    assert_eq!((p.track_index, p.position_ms, p.finished), (0, 1, false));
    assert_eq!(lib.last_played().unwrap().unwrap().0.id, ids[1]);
}

#[test]
fn start_point_respects_resume_hours_and_finished() {
    let p = Progress {
        episode_id: 1,
        track_index: 3,
        position_ms: 9000,
        finished: false,
        updated_at: NOW - 95 * H,
    };
    assert_eq!(
        start_point(Some(&p), NOW, 96),
        StartPoint {
            track_index: 3,
            position_ms: 9000
        }
    );
    // älter als die Weiterhören-Dauer: von vorn
    assert!(start_point(Some(&p), NOW, 48).is_beginning());
    let done = Progress {
        finished: true,
        ..p
    };
    assert!(start_point(Some(&done), NOW, 96).is_beginning());
    assert!(start_point(None, NOW, 96).is_beginning());
}

#[test]
fn resume_choice_prefers_latest_started_episode() {
    let (lib, c, ids) = lib_with_figure(6);
    // nichts gehört: Als Nächstes = Folge 1
    let r = lib.resume_choice(c, NOW, 96).unwrap().unwrap();
    assert_eq!((r.episode_id, r.kind), (ids[0], ResumeKind::Next));

    lib.mark_finished(ids[0], NOW - 10 * H).unwrap();
    lib.mark_finished(ids[1], NOW - 9 * H).unwrap();
    let r = lib.resume_choice(c, NOW, 96).unwrap().unwrap();
    assert_eq!((r.episode_id, r.kind), (ids[2], ResumeKind::Next));

    // zwei angefangene: die zuletzt gehörte gewinnt
    lib.save_progress(ids[4], 1, 100, NOW - 2 * H).unwrap();
    lib.save_progress(ids[3], 2, 200, NOW - H).unwrap();
    let r = lib.resume_choice(c, NOW, 96).unwrap().unwrap();
    assert_eq!(r.episode_id, ids[3]);
    assert_eq!(r.kind, ResumeKind::Resume);
    assert_eq!(
        r.start,
        StartPoint {
            track_index: 2,
            position_ms: 200
        }
    );

    // abgelaufen: wieder "Als Nächstes" nach der letzten gehörten
    let r = lib.resume_choice(c, NOW + 200 * H, 96).unwrap().unwrap();
    assert_eq!((r.episode_id, r.kind), (ids[2], ResumeKind::Next));

    // alles gehört: Folge 1
    for id in &ids {
        lib.mark_finished(*id, NOW).unwrap();
    }
    let r = lib.resume_choice(c, NOW, 96).unwrap().unwrap();
    assert_eq!((r.episode_id, r.kind), (ids[0], ResumeKind::Next));
}

#[test]
fn several_settings_in_one_transaction() {
    let mut lib = Library::open_in_memory().unwrap();
    lib.set_settings(&[
        (settings::KEY_AUTO_PAUSE_MINUTES, "60".into()),
        (settings::KEY_RESUME_HOURS, "12".into()),
    ])
    .unwrap();
    let s = lib.settings().unwrap();
    assert_eq!((s.auto_pause_minutes, s.resume_hours), (60, 12));
    lib.set_settings(&[]).unwrap();
    // scheitert ein Schlüssel, bleibt keiner geschrieben
    lib.connection()
        .execute_batch(
            "CREATE TRIGGER no_wake BEFORE INSERT ON settings WHEN NEW.key = 'wake_time'
             BEGIN SELECT RAISE(ABORT, 'nein'); END;",
        )
        .unwrap();
    assert!(
        lib.set_settings(&[
            (settings::KEY_AUTO_PAUSE_MINUTES, "15".into()),
            (settings::KEY_WAKE_TIME, "06:00".into()),
        ])
        .is_err()
    );
    assert_eq!(lib.settings().unwrap().auto_pause_minutes, 60);
}

#[test]
fn settings_defaults_and_validation() {
    let lib = Library::open_in_memory().unwrap();
    let s = lib.settings().unwrap();
    assert_eq!(s, Settings::default());
    assert_eq!(s.volume_levels[1].speaker, 94);
    lib.set_setting(settings::KEY_AUTO_PAUSE_MINUTES, "60")
        .unwrap();
    lib.set_setting(settings::KEY_RESUME_HOURS, "7").unwrap(); // ungültig
    lib.set_setting(settings::KEY_VOLUME_LEVEL, "2").unwrap();
    lib.set_setting(
        settings::KEY_VOLUME_LEVELS,
        r#"[{"speaker":10,"bt":20},{"speaker":90,"bt":40},{"speaker":99,"bt":101}]"#,
    )
    .unwrap();
    let s = lib.settings().unwrap();
    assert_eq!(s.auto_pause_minutes, 60);
    assert_eq!(s.resume_hours, 96);
    assert_eq!(s.volume_level, 2);
    assert_eq!(s.volume_levels[0].speaker, 50); // auf den Bereich begrenzt
    assert_eq!(s.volume_levels[2].bt, 100);
    lib.set_setting(settings::KEY_AUTO_PAUSE_MINUTES, "15")
        .unwrap();
    assert_eq!(lib.settings().unwrap().auto_pause_minutes, 15);
    assert_eq!(
        lib.settings().unwrap().home_layout,
        settings::HomeLayout::Auto
    );
    lib.set_setting(
        settings::KEY_HOME_LAYOUT,
        settings::HomeLayout::OneRow.as_str(),
    )
    .unwrap();
    assert_eq!(
        lib.settings().unwrap().home_layout,
        settings::HomeLayout::OneRow
    );
    lib.set_setting(settings::KEY_HOME_LAYOUT, "quer").unwrap(); // ungültig
    assert_eq!(
        lib.settings().unwrap().home_layout,
        settings::HomeLayout::Auto
    );
    // Aussehen des Aufstehlichts: Vorgabe, gespeichert, ungültig → Vorgabe
    assert_eq!(
        lib.settings().unwrap().wake_look,
        settings::WakeLook::default()
    );
    let mut look = settings::WakeLook::default();
    look.slots[1].color = 3;
    look.slots[1].level = 12;
    lib.set_setting(settings::KEY_WAKE_LOOK, &look.to_json())
        .unwrap();
    assert_eq!(lib.settings().unwrap().wake_look, look);
    assert_eq!(
        lib.setting(settings::KEY_WAKE_LOOK).unwrap().as_deref(),
        Some(look.to_json().as_str())
    );
    lib.set_setting(settings::KEY_WAKE_LOOK, "{kaputt").unwrap();
    assert_eq!(
        lib.settings().unwrap().wake_look,
        settings::WakeLook::default()
    );
}

fn temp_db(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("cassetto-lib-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("library.db")
}

#[test]
fn schema_is_created_and_reopened() {
    let path = temp_db("reopen");
    {
        let lib = Library::open(&path).unwrap();
        assert_eq!(lib.found_version(), 0);
        assert_eq!(
            schema::user_version(lib.connection()).unwrap(),
            schema::VERSION
        );
        lib.set_setting("x", "1").unwrap();
    }
    let lib = Library::open(&path).unwrap();
    assert_eq!(lib.found_version(), schema::VERSION);
    assert!(!lib.is_read_only());
    assert_eq!(lib.setting("x").unwrap().as_deref(), Some("1"));
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn newer_schema_is_opened_read_only() {
    let path = temp_db("newer");
    {
        let lib = Library::open(&path).unwrap();
        lib.set_setting("x", "1").unwrap();
        // Eine spätere Version hat das Schema erweitert
        lib.connection()
            .execute_batch(&format!(
                "ALTER TABLE episodes ADD COLUMN future TEXT; PRAGMA user_version = {};",
                schema::VERSION + 1
            ))
            .unwrap();
    }
    let lib = Library::open(&path).unwrap();
    assert!(lib.is_read_only());
    assert_eq!(lib.found_version(), schema::VERSION + 1);
    // Lesen geht, Schreiben wird verweigert und ändert nichts
    assert_eq!(lib.setting("x").unwrap().as_deref(), Some("1"));
    assert!(matches!(lib.set_setting("x", "2"), Err(Error::ReadOnly)));
    assert!(matches!(
        lib.save_progress(1, 0, 0, NOW),
        Err(Error::ReadOnly)
    ));
    drop(lib);
    let raw = rusqlite::Connection::open(&path).unwrap();
    assert_eq!(
        schema::user_version(&raw).unwrap(),
        schema::VERSION + 1,
        "Version bleibt"
    );
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn interrupted_migration_leaves_old_version() {
    // Ein fehlschlagender Schritt darf nichts halb anlegen.
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    conn.execute_batch("CREATE TABLE characters (x INTEGER);")
        .unwrap();
    assert!(schema::migrate(&conn).is_err());
    assert_eq!(schema::user_version(&conn).unwrap(), 0);
    let tables: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE name = 'episodes'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(tables, 0);
}

#[test]
fn sample_library_matches_prototype() {
    let mut lib = Library::open_in_memory().unwrap();
    sample::seed(&mut lib, NOW).unwrap();
    let chars = lib.characters(false).unwrap();
    assert_eq!(
        chars.iter().map(|c| c.name.as_str()).collect::<Vec<_>>()[..2],
        ["Die drei ??? Kids", "Bibi Blocksberg"]
    );
    let d3k = &chars[0];
    let eps = lib.episodes(d3k.id, false).unwrap();
    assert_eq!(eps.len(), 92);
    assert_eq!(eps[0].title, "Die verlorene Krone");
    assert_eq!(lib.finished_count(d3k.id).unwrap(), 23);
    for e in &eps {
        let t = lib.tracks(e.id).unwrap();
        assert!((8..=14).contains(&t.len()));
        assert_eq!(t.iter().map(|t| t.duration_ms).sum::<i64>(), e.duration_ms);
        assert_eq!(e.track_count, t.len() as i64);
    }
    // Weiterhören: Folge 24 bei 42 %
    let r = lib.resume_choice(d3k.id, NOW, 96).unwrap().unwrap();
    assert_eq!(r.kind, ResumeKind::Resume);
    let e = lib.episode(r.episode_id).unwrap();
    assert_eq!(e.number, Some(24));
    let tracks = lib.tracks(e.id).unwrap();
    let before: i64 = tracks[..r.start.track_index as usize]
        .iter()
        .map(|t| t.duration_ms)
        .sum();
    let frac = (before + r.start.position_ms) as f64 / e.duration_ms as f64;
    assert!((frac - 0.42).abs() < 0.001, "{frac}");
    // zuletzt gehört: drei ??? Kids, Folge 24
    assert_eq!(lib.last_played().unwrap().unwrap().0.id, e.id);
}

#[test]
fn locate_maps_time_to_chapter() {
    let d = [1000, 2000, 3000];
    assert_eq!(sample::locate(&d, 0), (0, 0));
    assert_eq!(sample::locate(&d, 999), (0, 999));
    assert_eq!(sample::locate(&d, 1000), (1, 0));
    assert_eq!(sample::locate(&d, 5999), (2, 2999));
    assert_eq!(sample::locate(&d, 9999), (2, 3000));
}

#[test]
fn future_timestamp_counts_as_fresh_in_tile_and_start() {
    // Uhr steht nach einem Neustart ohne Netz zurück (kein RTC)
    let (lib, c, ids) = lib_with_figure(3);
    lib.save_progress(ids[1], 1, 500, NOW + 30 * 24 * H)
        .unwrap();
    let p = lib.progress(ids[1]).unwrap().unwrap();
    assert!(is_fresh(&p, NOW, 96));
    let r = lib.resume_choice(c, NOW, 96).unwrap().unwrap();
    assert_eq!((r.episode_id, r.kind), (ids[1], ResumeKind::Resume));
    assert_eq!(r.start, lib.start_point(ids[1], NOW, 96).unwrap());
    assert!(!r.start.is_beginning());
}

#[test]
fn sample_library_can_be_removed() {
    let mut lib = Library::open_in_memory().unwrap();
    assert!(
        !lib.only_sample_data().unwrap(),
        "leer ist nicht „nur Beispiel“"
    );
    sample::seed(&mut lib, NOW).unwrap();
    assert!(lib.only_sample_data().unwrap());
    let ep = lib.characters(false).unwrap()[0].id;
    let ep = lib.episodes(ep, false).unwrap()[0].id;
    assert_eq!(lib.remove_sample_library().unwrap(), 7);
    assert!(lib.is_empty().unwrap());
    assert!(lib.progress(ep).unwrap().is_none());
    assert!(lib.tracks(ep).unwrap().is_empty());
    // mit eigener Figur: nicht nur Beispiel
    let (lib2, _, _) = lib_with_figure(1);
    assert!(!lib2.only_sample_data().unwrap());
}

#[test]
fn shared_memory_library_is_seen_by_both_connections() {
    let a = Library::open_shared_memory("cassetto-test-shared").unwrap();
    let b = Library::open_shared_memory("cassetto-test-shared").unwrap();
    a.set_setting("k", "v").unwrap();
    assert_eq!(b.setting("k").unwrap().as_deref(), Some("v"));
}

#[test]
fn file_library_uses_full_sync() {
    let path = temp_db("sync");
    let lib = Library::open(&path).unwrap();
    let v: i64 = lib
        .connection()
        .query_row("PRAGMA synchronous", [], |r| r.get(0))
        .unwrap();
    assert_eq!(v, 2, "FULL");
}

// ---------- Phase 3: Eltern-App ----------

/// Schema 1 genau wie in Release 0.2.0 (ohne die Ergänzungen von Schema 2).
const SCHEMA_V1: &str = "CREATE TABLE characters (
        id INTEGER PRIMARY KEY, name TEXT NOT NULL, sort INTEGER NOT NULL DEFAULT 0,
        color1 INTEGER NOT NULL DEFAULT 0, color2 INTEGER NOT NULL DEFAULT 0,
        monogram TEXT NOT NULL DEFAULT '', source_kind TEXT NOT NULL, source_ref TEXT,
        auto_follow INTEGER NOT NULL DEFAULT 0, hidden INTEGER NOT NULL DEFAULT 0);
    CREATE TABLE episodes (
        id INTEGER PRIMARY KEY,
        character_id INTEGER NOT NULL REFERENCES characters(id) ON DELETE CASCADE,
        source_uri TEXT NOT NULL, title TEXT NOT NULL, number INTEGER, release_date TEXT,
        duration_ms INTEGER NOT NULL DEFAULT 0, track_count INTEGER NOT NULL DEFAULT 0,
        cover_key TEXT, hidden INTEGER NOT NULL DEFAULT 0, added_at INTEGER NOT NULL,
        UNIQUE (character_id, source_uri));
    CREATE INDEX episodes_by_character ON episodes (character_id, number);
    CREATE TABLE tracks (
        episode_id INTEGER NOT NULL REFERENCES episodes(id) ON DELETE CASCADE,
        idx INTEGER NOT NULL, uri TEXT NOT NULL, title TEXT NOT NULL DEFAULT '',
        duration_ms INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (episode_id, idx)) WITHOUT ROWID;
    CREATE TABLE progress (
        episode_id INTEGER PRIMARY KEY REFERENCES episodes(id) ON DELETE CASCADE,
        track_index INTEGER NOT NULL DEFAULT 0, position_ms INTEGER NOT NULL DEFAULT 0,
        finished INTEGER NOT NULL DEFAULT 0, updated_at INTEGER NOT NULL);
    CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
    PRAGMA user_version = 1;";

#[test]
fn schema_1_is_upgraded_to_2_keeping_data() {
    let path = temp_db("v1to2");
    {
        let raw = rusqlite::Connection::open(&path).unwrap();
        raw.execute_batch(SCHEMA_V1).unwrap();
        raw.execute_batch(
            "INSERT INTO characters (id, name, source_kind, auto_follow) VALUES (1, 'Bibi', 'spotify', 1);
             INSERT INTO episodes (id, character_id, source_uri, title, number, added_at)
                 VALUES (10, 1, 'spotify:album:a', 'Folge 1', 1, 5);
             INSERT INTO progress (episode_id, track_index, position_ms, finished, updated_at)
                 VALUES (10, 2, 3000, 0, 7);
             INSERT INTO settings VALUES ('auto_pause_minutes', '60');",
        )
        .unwrap();
    }
    let mut lib = Library::open(&path).unwrap();
    assert_eq!(lib.found_version(), 1);
    assert!(!lib.is_read_only());
    assert_eq!(
        schema::user_version(lib.connection()).unwrap(),
        schema::VERSION
    );
    let c = lib.character(1).unwrap();
    assert_eq!(c.name, "Bibi");
    assert!(c.auto_follow);
    // neue Spalten mit Standardwerten
    assert!(c.skip_music);
    assert_eq!(c.synced_at, None);
    assert_eq!(lib.progress(10).unwrap().unwrap().position_ms, 3000);
    assert_eq!(lib.settings().unwrap().auto_pause_minutes, 60);
    // neue Tabellen nutzbar
    lib.add_skipped_albums(1, &["spotify:album:z".into()])
        .unwrap();
    assert!(lib.skipped_albums(1).unwrap().contains("spotify:album:z"));
    lib.add_device("h", "iPhone", "UA", NOW).unwrap();
    assert_eq!(lib.devices().unwrap().len(), 1);
    drop(lib);

    // Eine App mit Schema 1 (Rückfall) sähe Version 2 und öffnete nur lesend:
    // dieselbe Prüfung wie in `newer_schema_is_opened_read_only`.
    let raw = rusqlite::Connection::open(&path).unwrap();
    assert!(schema::user_version(&raw).unwrap() > 1);
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn update_character_and_order() {
    let (mut lib, c, _) = lib_with_figure(3);
    let d = lib
        .add_character(&NewCharacter {
            name: "Conni".into(),
            sort: 1,
            source_kind: "spotify".into(),
            ..Default::default()
        })
        .unwrap();
    lib.update_character(
        c,
        &CharacterPatch {
            name: Some("  Bibi Blocksberg ".into()),
            auto_follow: Some(true),
            skip_music: Some(false),
            ..Default::default()
        },
    )
    .unwrap();
    let ch = lib.character(c).unwrap();
    assert_eq!(ch.name, "Bibi Blocksberg");
    assert!(ch.auto_follow && !ch.skip_music && !ch.hidden);
    assert!(matches!(
        lib.update_character(
            c,
            &CharacterPatch {
                name: Some(" ".into()),
                ..Default::default()
            }
        ),
        Err(Error::Invalid(_))
    ));
    assert!(matches!(
        lib.update_character(999, &CharacterPatch::default()),
        Err(Error::NotFound)
    ));
    lib.update_character(
        c,
        &CharacterPatch {
            hidden: Some(true),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(lib.characters(false).unwrap().len(), 1);

    // Reihenfolge: Conni vor Bibi; unbekannte/doppelte IDs werden ignoriert
    lib.set_order(&[d, 999, d, c]).unwrap();
    let order: Vec<i64> = lib.characters(true).unwrap().iter().map(|c| c.id).collect();
    assert_eq!(order, vec![d, c]);
    // unvollständige Liste: Rest bleibt in alter Reihenfolge dahinter
    lib.set_order(&[c]).unwrap();
    let order: Vec<i64> = lib.characters(true).unwrap().iter().map(|c| c.id).collect();
    assert_eq!(order, vec![c, d]);
    assert_eq!(lib.next_sort().unwrap(), 2);
}

#[test]
fn summaries_count_hidden_and_heard() {
    let (lib, c, ids) = lib_with_figure(4);
    lib.mark_finished(ids[0], NOW).unwrap();
    lib.mark_finished(ids[1], NOW).unwrap();
    lib.set_episode_hidden(ids[1], true).unwrap();
    let s = lib.character_summaries().unwrap();
    assert_eq!(s.len(), 1);
    assert_eq!(s[0].ch.id, c);
    assert_eq!((s[0].episodes, s[0].hidden_episodes, s[0].heard), (4, 1, 1));
}

#[test]
fn episode_with_tracks_is_atomic() {
    let (mut lib, c, _) = lib_with_figure(1);
    let tracks = vec![
        Track {
            uri: "spotify:track:1".into(),
            title: "Kapitel 1".into(),
            duration_ms: 1000,
        },
        Track {
            uri: "spotify:track:2".into(),
            title: "Kapitel 2".into(),
            duration_ms: 2500,
        },
    ];
    let e = NewEpisode {
        character_id: c,
        source_uri: "spotify:album:new".into(),
        title: "Neu".into(),
        number: Some(7),
        ..Default::default()
    };
    let id = lib.add_episode_with_tracks(&e, &tracks, NOW).unwrap();
    let ep = lib.episode(id).unwrap();
    assert_eq!((ep.track_count, ep.duration_ms), (2, 3500));
    assert_eq!(lib.tracks(id).unwrap(), tracks);
    // doppelt: Fehler, und es bleibt nichts halb liegen
    assert!(lib.add_episode_with_tracks(&e, &tracks, NOW).is_err());
    assert_eq!(lib.episodes(c, true).unwrap().len(), 2);
    assert!(lib.episode_uris(c).unwrap().contains("spotify:album:new"));
}

#[test]
fn devices_by_hash() {
    let lib = Library::open_in_memory().unwrap();
    let id = lib.add_device("abc", "iPhone", "Mozilla", NOW).unwrap();
    assert!(
        lib.add_device("abc", "x", "y", NOW).is_err(),
        "Hash eindeutig"
    );
    let d = lib.device_by_token_hash("abc").unwrap().unwrap();
    assert_eq!((d.id, d.name.as_str(), d.last_seen), (id, "iPhone", NOW));
    lib.touch_device(id, NOW + 60).unwrap();
    assert_eq!(lib.devices().unwrap()[0].last_seen, NOW + 60);
    assert!(lib.device_by_token_hash("zzz").unwrap().is_none());
    lib.delete_device(id).unwrap();
    assert!(matches!(lib.delete_device(id), Err(Error::NotFound)));
    assert!(lib.devices().unwrap().is_empty());
}

#[test]
fn delete_character_removes_skipped_and_reports_cover_keys() {
    let (mut lib, c, _) = lib_with_figure(2);
    lib.connection()
        .execute("UPDATE episodes SET cover_key = 'k-' || id", [])
        .unwrap();
    assert_eq!(lib.cover_keys(c).unwrap().len(), 2);
    lib.add_skipped_albums(c, &["spotify:album:x".into()])
        .unwrap();
    assert_eq!(
        lib.character_by_source("spotify:artist:x").unwrap(),
        Some(c)
    );
    lib.delete_character(c).unwrap();
    assert!(lib.skipped_albums(c).unwrap().is_empty());
    assert_eq!(lib.character_by_source("spotify:artist:x").unwrap(), None);
}

// ---------- Schema 3: Bild der Figur ----------

#[test]
fn schema_2_gets_image_columns_keeping_data() {
    let path = temp_db("v2to3");
    {
        // Schema 2 = Schema 1 plus Schritt 1 → 2 (Stand vor dem Figurenbild)
        let raw = rusqlite::Connection::open(&path).unwrap();
        raw.execute_batch(SCHEMA_V1).unwrap();
        raw.execute_batch(
            "ALTER TABLE characters ADD COLUMN skip_music INTEGER NOT NULL DEFAULT 1;
             ALTER TABLE characters ADD COLUMN synced_at INTEGER;
             CREATE TABLE skipped_albums (character_id INTEGER NOT NULL, source_uri TEXT NOT NULL,
                 PRIMARY KEY (character_id, source_uri)) WITHOUT ROWID;
             CREATE TABLE devices (id INTEGER PRIMARY KEY, token_hash TEXT NOT NULL UNIQUE,
                 name TEXT NOT NULL, user_agent TEXT NOT NULL DEFAULT '',
                 created_at INTEGER NOT NULL, last_seen INTEGER NOT NULL);
             INSERT INTO characters (id, name, source_kind, synced_at) VALUES (1, 'Bibi', 'spotify', 9);
             PRAGMA user_version = 2;",
        )
        .unwrap();
    }
    let lib = Library::open(&path).unwrap();
    assert_eq!(lib.found_version(), 2);
    assert_eq!(
        schema::user_version(lib.connection()).unwrap(),
        schema::VERSION
    );
    let c = lib.character(1).unwrap();
    assert_eq!((c.name.as_str(), c.synced_at), ("Bibi", Some(9)));
    assert_eq!((c.image_key, c.image_tried_at), (None, None));
    lib.set_character_image(1, Some("sp-artist-x")).unwrap();
    assert_eq!(
        lib.character(1).unwrap().image_key.as_deref(),
        Some("sp-artist-x")
    );
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn character_image_setter_and_key_uses() {
    let (lib, c, _) = lib_with_figure(1);
    assert_eq!(lib.character(c).unwrap().image_key, None);
    lib.set_image_tried(c, NOW).unwrap();
    assert_eq!(lib.character(c).unwrap().image_tried_at, Some(NOW));
    lib.set_character_image(c, Some("sp-artist-x")).unwrap();
    let ch = lib.character(c).unwrap();
    assert_eq!(ch.image_key.as_deref(), Some("sp-artist-x"));
    // ein Erfolg vergisst den alten Fehlversuch
    assert_eq!(ch.image_tried_at, None);
    assert_eq!(lib.characters(true).unwrap()[0].image_key, ch.image_key);
    // das Bild zählt wie ein Cover: nicht verwaist, beim Löschen dabei
    assert_eq!(lib.cover_key_uses("sp-artist-x").unwrap(), 1);
    assert!(
        lib.cover_keys(c)
            .unwrap()
            .contains(&"sp-artist-x".to_owned())
    );
    lib.set_character_image(c, None).unwrap();
    assert_eq!(lib.cover_key_uses("sp-artist-x").unwrap(), 0);
    assert!(matches!(
        lib.set_character_image(999, Some("k")),
        Err(Error::NotFound)
    ));
    assert!(matches!(
        lib.set_image_tried(999, NOW),
        Err(Error::NotFound)
    ));
}

// ---------- Schema 4: Einschlafhörbücher ----------

fn sleep_episode(lib: &Library, title: &str) -> i64 {
    let c = lib.ensure_sleep_character().unwrap();
    lib.add_episode(
        &NewEpisode {
            character_id: c,
            source_uri: format!("spotify:album:{title}"),
            title: title.into(),
            cover_key: Some(format!("sp-{title}")),
            ..Default::default()
        },
        NOW,
    )
    .unwrap()
}

#[test]
fn sleep_character_is_never_a_figure() {
    let lib = Library::open_in_memory().unwrap();
    let c = lib.ensure_sleep_character().unwrap();
    assert_eq!(lib.ensure_sleep_character().unwrap(), c);
    assert_eq!(lib.sleep_character().unwrap(), Some(c));
    // leer bleibt leer (Beispiel-Bibliothek wird trotzdem angelegt)
    assert!(lib.is_empty().unwrap());
    assert!(lib.characters(true).unwrap().is_empty());
    assert!(lib.character_summaries().unwrap().is_empty());
    assert!(matches!(lib.character(c), Err(Error::NotFound)));
    // ihre Folgen erscheinen nicht in der „läuft gerade“-Pill
    let e = sleep_episode(&lib, "mond");
    lib.save_progress(e, 2, 5000, NOW).unwrap();
    assert_eq!(lib.last_played().unwrap(), None);
    // eine Figur aus der Beispiel-Bibliothek zählt allein
    lib.add_character(&NewCharacter {
        name: "Probe".into(),
        source_kind: sample::SOURCE_KIND.into(),
        ..Default::default()
    })
    .unwrap();
    assert!(lib.only_sample_data().unwrap());
}

#[test]
fn sleep_items_add_order_and_remove() {
    let (mut lib, figure, ids) = lib_with_figure(2);
    let own = sleep_episode(&lib, "mond");
    assert!(!lib.has_sleep_items().unwrap());
    assert!(lib.add_sleep_item(own, NOW).unwrap());
    assert!(lib.has_sleep_items().unwrap());
    assert!(lib.add_sleep_item(ids[1], NOW + 1).unwrap());
    assert!(!lib.add_sleep_item(own, NOW + 2).unwrap(), "schon drin");
    assert!(matches!(lib.add_sleep_item(999, NOW), Err(Error::NotFound)));
    lib.save_progress(ids[1], 3, 1000, NOW).unwrap();

    let items = lib.sleep_items().unwrap();
    assert_eq!(
        items.iter().map(|i| i.episode.id).collect::<Vec<_>>(),
        vec![own, ids[1]]
    );
    assert_eq!(items[0].figure, None);
    assert_eq!(items[1].figure.as_deref(), Some("Bibi"));
    assert_eq!(items[1].progress.as_ref().map(|p| p.track_index), Some(3));
    assert!(lib.is_sleep_item(own).unwrap());
    assert!(!lib.is_sleep_item(ids[0]).unwrap());

    // Reihenfolge: unbekannte Ids fallen weg, fehlende rücken nach hinten
    lib.set_sleep_order(&[ids[1], 999]).unwrap();
    assert_eq!(
        lib.sleep_items()
            .unwrap()
            .iter()
            .map(|i| i.episode.id)
            .collect::<Vec<_>>(),
        vec![ids[1], own]
    );

    // Folge einer Figur: bleibt bei ihr
    let r = lib.remove_sleep_item(ids[1]).unwrap();
    assert_eq!(
        r,
        SleepRemoved {
            episode_deleted: false,
            cover_key: None
        }
    );
    assert_eq!(lib.episode(ids[1]).unwrap().character_id, figure);
    // eigene Folge: ganz weg, Cover zum Aufräumen
    let r = lib.remove_sleep_item(own).unwrap();
    assert_eq!(
        r,
        SleepRemoved {
            episode_deleted: true,
            cover_key: Some("sp-mond".into())
        }
    );
    assert!(matches!(lib.episode(own), Err(Error::NotFound)));
    assert_eq!(lib.cover_key_uses("sp-mond").unwrap(), 0);
    assert!(matches!(lib.remove_sleep_item(own), Err(Error::NotFound)));

    // Figur gelöscht: ihr Eintrag fällt mit weg
    lib.add_sleep_item(ids[0], NOW).unwrap();
    lib.delete_character(figure).unwrap();
    assert!(lib.sleep_items().unwrap().is_empty());
}

#[test]
fn sleep_settings_defaults_and_validation() {
    use crate::settings::{KEY_SLEEP_EPISODE, KEY_SLEEP_STOP};
    let lib = Library::open_in_memory().unwrap();
    let s = lib.settings().unwrap();
    assert_eq!((s.sleep_episode, s.sleep_stop), (None, 30));
    lib.set_setting(KEY_SLEEP_EPISODE, "12").unwrap();
    lib.set_setting(KEY_SLEEP_STOP, "0").unwrap();
    let s = lib.settings().unwrap();
    assert_eq!((s.sleep_episode, s.sleep_stop), (Some(12), 0));
    lib.set_setting(KEY_SLEEP_EPISODE, "").unwrap();
    lib.set_setting(KEY_SLEEP_STOP, "20").unwrap();
    let s = lib.settings().unwrap();
    assert_eq!((s.sleep_episode, s.sleep_stop), (None, 30));
}

#[test]
fn schema_3_gets_sleep_list_keeping_data() {
    let path = temp_db("v3to4");
    {
        let lib = Library::open(&path).unwrap();
        lib.add_character(&NewCharacter {
            name: "Bibi".into(),
            source_kind: "spotify".into(),
            ..Default::default()
        })
        .unwrap();
        // zurück auf Schema 3 (ohne die Ergänzungen von Schritt 4)
        lib.connection()
            .execute_batch(
                "DROP TABLE sleep_items; ALTER TABLE characters DROP COLUMN kind; PRAGMA user_version = 3;",
            )
            .unwrap();
    }
    let lib = Library::open(&path).unwrap();
    assert_eq!(lib.found_version(), 3);
    assert_eq!(schema::user_version(lib.connection()).unwrap(), 4);
    assert_eq!(lib.characters(true).unwrap()[0].name, "Bibi");
    assert!(lib.sleep_items().unwrap().is_empty());
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn figure_episode_by_uri_skips_the_hidden_sleep_figure() {
    let lib = Library::open_in_memory().unwrap();
    let kokos = lib
        .add_character(&NewCharacter {
            name: "Kokos".into(),
            source_kind: "spotify".into(),
            ..Default::default()
        })
        .unwrap();
    let sleep = lib.ensure_sleep_character().unwrap();
    let ep = |c: i64| NewEpisode {
        character_id: c,
        source_uri: "spotify:album:a".into(),
        title: "A".into(),
        ..Default::default()
    };
    let own = lib.add_episode(&ep(sleep), 1).unwrap();
    assert_eq!(lib.figure_episode_by_uri("spotify:album:a").unwrap(), None);
    let fig = lib.add_episode(&ep(kokos), 1).unwrap();
    assert_eq!(
        lib.figure_episode_by_uri("spotify:album:a").unwrap(),
        Some((fig, "Kokos".to_owned()))
    );
    assert_eq!(lib.sleep_count().unwrap(), 0);
    lib.add_sleep_item(own, 1).unwrap();
    lib.add_sleep_item(fig, 2).unwrap();
    assert_eq!(lib.sleep_count().unwrap(), 2);
}
