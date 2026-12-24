//! Datenschema und seine Umstellungen.
//!
//! Die Schema-Version steht in `PRAGMA user_version`. Jede Umstellung ist ein
//! Schritt `n-1 → n` in [`STEPS`] und läuft in einer eigenen Transaktion
//! (Stromausfall mittendrin: der Schritt fehlt ganz und läuft beim nächsten
//! Start erneut). Neue Schritte nur anhängen, nie bestehende ändern.
//!
//! Regeln für spätere Schritte: möglichst nur ergänzen (neue Tabellen,
//! Spalten mit Standardwert), damit eine ältere App die Daten nach einem
//! Rückfall noch lesen kann. Sie öffnet eine neuere Datenbank ohnehin nur
//! lesend (siehe `Library::open`).

use rusqlite::Connection;

/// Schema-Version dieser App.
pub const VERSION: i64 = 4;

const STEPS: &[&str] = &[
    // 0 → 1: Grundschema (Konzept Abschnitt 4, plus Kapitel)
    "CREATE TABLE characters (
        id          INTEGER PRIMARY KEY,
        name        TEXT    NOT NULL,
        sort        INTEGER NOT NULL DEFAULT 0,
        color1      INTEGER NOT NULL DEFAULT 0,
        color2      INTEGER NOT NULL DEFAULT 0,
        monogram    TEXT    NOT NULL DEFAULT '',
        source_kind TEXT    NOT NULL,
        source_ref  TEXT,
        auto_follow INTEGER NOT NULL DEFAULT 0,
        hidden      INTEGER NOT NULL DEFAULT 0
    );
    CREATE TABLE episodes (
        id           INTEGER PRIMARY KEY,
        character_id INTEGER NOT NULL REFERENCES characters(id) ON DELETE CASCADE,
        source_uri   TEXT    NOT NULL,
        title        TEXT    NOT NULL,
        number       INTEGER,
        release_date TEXT,
        duration_ms  INTEGER NOT NULL DEFAULT 0,
        track_count  INTEGER NOT NULL DEFAULT 0,
        cover_key    TEXT,
        hidden       INTEGER NOT NULL DEFAULT 0,
        added_at     INTEGER NOT NULL,
        UNIQUE (character_id, source_uri)
    );
    CREATE INDEX episodes_by_character ON episodes (character_id, number);
    CREATE TABLE tracks (
        episode_id  INTEGER NOT NULL REFERENCES episodes(id) ON DELETE CASCADE,
        idx         INTEGER NOT NULL,
        uri         TEXT    NOT NULL,
        title       TEXT    NOT NULL DEFAULT '',
        duration_ms INTEGER NOT NULL DEFAULT 0,
        PRIMARY KEY (episode_id, idx)
    ) WITHOUT ROWID;
    CREATE TABLE progress (
        episode_id  INTEGER PRIMARY KEY REFERENCES episodes(id) ON DELETE CASCADE,
        track_index INTEGER NOT NULL DEFAULT 0,
        position_ms INTEGER NOT NULL DEFAULT 0,
        finished    INTEGER NOT NULL DEFAULT 0,
        updated_at  INTEGER NOT NULL
    );
    CREATE TABLE settings (
        key   TEXT PRIMARY KEY,
        value TEXT NOT NULL
    );",
    // 1 → 2: Eltern-App (Phase 3). Nur Ergänzungen: Eine App mit Schema 1
    // öffnet die Datei danach nur lesend (siehe `Library::open`).
    // - skip_music: Lieder-Alben beim Import/Abgleich weglassen
    // - synced_at: letzter Abgleich „Neue Folgen automatisch“ (Unix-Sekunden)
    // - skipped_albums: beim Import abgewählte Alben, die der Abgleich nicht
    //   wieder als „neu“ hinzufügen darf
    // - devices: gekoppelte Handys (nur der SHA-256 des Tokens)
    "ALTER TABLE characters ADD COLUMN skip_music INTEGER NOT NULL DEFAULT 1;
    ALTER TABLE characters ADD COLUMN synced_at INTEGER;
    CREATE TABLE skipped_albums (
        character_id INTEGER NOT NULL REFERENCES characters(id) ON DELETE CASCADE,
        source_uri   TEXT    NOT NULL,
        PRIMARY KEY (character_id, source_uri)
    ) WITHOUT ROWID;
    CREATE TABLE devices (
        id         INTEGER PRIMARY KEY,
        token_hash TEXT    NOT NULL UNIQUE,
        name       TEXT    NOT NULL,
        user_agent TEXT    NOT NULL DEFAULT '',
        created_at INTEGER NOT NULL,
        last_seen  INTEGER NOT NULL
    );",
    // 2 → 3: Bild der Figur (Künstlerbild von Spotify). Nur Ergänzungen.
    // - image_key: Schlüssel der Bilddateien im Cover-Ordner
    //   (`covers/<key>_<größe>.png`, z. B. `sp-artist-<ID>`); NULL = Verlauf
    // - image_tried_at: letzter erfolgloser Versuch, das Bild zu holen
    //   (Unix-Sekunden; das Nachladen versucht es erst Tage später wieder)
    "ALTER TABLE characters ADD COLUMN image_key TEXT;
    ALTER TABLE characters ADD COLUMN image_tried_at INTEGER;",
    // 3 → 4: Einschlafhörbücher (docs/einschlafhoerbuch.html). Nur Ergänzungen.
    // - kind: `figure` (Startseite, Eltern-App) oder `sleep` (versteckte Figur
    //   „Einschlafen“: von Spotify geholte Einschlafhörbücher, nie auf der
    //   Startseite, nie in der Figurenliste)
    // - sleep_items: Liste der Einschlafhörbücher, Verweis auf eine Folge
    //   (eigene der Figur „Einschlafen“ oder eine Folge einer Figur)
    "ALTER TABLE characters ADD COLUMN kind TEXT NOT NULL DEFAULT 'figure';
    CREATE TABLE sleep_items (
        episode_id INTEGER PRIMARY KEY REFERENCES episodes(id) ON DELETE CASCADE,
        sort       INTEGER NOT NULL DEFAULT 0,
        added_at   INTEGER NOT NULL
    );",
];

pub fn user_version(conn: &Connection) -> rusqlite::Result<i64> {
    conn.query_row("PRAGMA user_version", [], |r| r.get(0))
}

/// Bringt das Schema auf [`VERSION`]. Eine neuere Datenbank fasst diese
/// Funktion nicht an (das prüft `Library::open` vorher).
pub fn migrate(conn: &Connection) -> rusqlite::Result<()> {
    debug_assert_eq!(STEPS.len() as i64, VERSION);
    let mut v = user_version(conn)?;
    while v < VERSION {
        let step = STEPS[v as usize];
        conn.execute_batch(&format!(
            "BEGIN IMMEDIATE; {step}; PRAGMA user_version = {}; COMMIT;",
            v + 1
        ))
        .inspect_err(|_| {
            let _ = conn.execute_batch("ROLLBACK");
        })?;
        log::info!("Bibliothek: Schema {v} → {}", v + 1);
        v += 1;
    }
    Ok(())
}
