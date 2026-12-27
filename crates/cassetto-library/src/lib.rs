//! Bibliothek des Cassetto in SQLite: Figuren, Folgen, Kapitel, Hörstand und
//! Einstellungen.
//!
//! Eigenes Crate, damit später auch der Web-Server der Eltern-App (Phase 3)
//! dieselbe Bibliothek nutzt. Jede Thread-Instanz öffnet ihre eigene
//! Verbindung ([`Library::open`]); SQLite läuft im WAL-Modus, Lesen und
//! Schreiben aus verschiedenen Threads blockieren sich nicht.
//!
//! Datenschema: siehe [`schema`]. Die App stellt das Schema beim Start selbst
//! um (`PRAGMA user_version`). Findet eine ältere App eine neuere Datenbank
//! (z. B. nach einem Rückfall ohne Datenrestore), öffnet sie sie nur lesend
//! und schreibt nichts ([`Library::is_read_only`]).

pub mod lamp;
pub mod lamps;
pub mod light;
pub mod sample;
pub mod schema;
pub mod settings;
pub mod wake;

use std::collections::{HashMap, HashSet};
use std::path::Path;

use rusqlite::{Connection, OpenFlags, OptionalExtension, params};

pub use settings::{Settings, VolumeLevel};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug)]
pub enum Error {
    Sqlite(rusqlite::Error),
    /// Schreiben verweigert: Die Datenbank stammt von einer neueren Version.
    ReadOnly,
    NotFound,
    /// ungültige Eingabe (Text für Eltern lesbar)
    Invalid(&'static str),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Sqlite(e) => write!(f, "SQLite: {e}"),
            Error::ReadOnly => write!(f, "Bibliothek ist schreibgeschützt (neueres Datenschema)"),
            Error::NotFound => write!(f, "nicht gefunden"),
            Error::Invalid(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Error::Sqlite(e)
    }
}

/// Eine Figur (Kachel auf der ersten Ebene).
#[derive(Debug, Clone, PartialEq)]
pub struct Character {
    pub id: i64,
    pub name: String,
    pub sort: i64,
    /// Verlaufsfarben 0xRRGGBB
    pub color1: u32,
    pub color2: u32,
    pub monogram: String,
    /// Herkunft: `sample` (Beispiel-Bibliothek), `spotify`, …
    pub source_kind: String,
    /// z. B. `spotify:artist:…`
    pub source_ref: Option<String>,
    pub auto_follow: bool,
    pub hidden: bool,
    /// Lieder-Alben beim Import/Abgleich weglassen
    pub skip_music: bool,
    /// Letzter Abgleich „Neue Folgen automatisch“ (Unix-Sekunden)
    pub synced_at: Option<i64>,
    /// Bild der Figur im Cover-Ordner (`covers/<key>_<größe>.png`, wie die
    /// Folgen-Cover); `None` = Kachel mit Verlauf und Kürzel
    pub image_key: Option<String>,
    /// Letzter erfolgloser Versuch, das Bild zu holen (Unix-Sekunden)
    pub image_tried_at: Option<i64>,
}

/// Änderung an einer Figur (Eltern-App); `None` = bleibt.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CharacterPatch {
    pub name: Option<String>,
    pub hidden: Option<bool>,
    pub auto_follow: Option<bool>,
    pub skip_music: Option<bool>,
}

/// Figur mit Zählern für die Eltern-App.
#[derive(Debug, Clone, PartialEq)]
pub struct CharacterSummary {
    pub ch: Character,
    /// alle Folgen (auch ausgeblendete)
    pub episodes: i64,
    pub hidden_episodes: i64,
    /// gehörte sichtbare Folgen
    pub heard: i64,
}

/// `characters.kind` der versteckten Figur „Einschlafen“.
pub const KIND_SLEEP: &str = "sleep";
/// `characters.source_kind` der Figur „Einschlafen“ (ihre Folgen kommen von
/// Spotify, die Figur selbst hat keinen Künstler).
pub const SLEEP_SOURCE_KIND: &str = "sleep";

/// Ein Einschlafhörbuch (Liste der Eltern-App, Seite „Gute Nacht“ am Gerät).
#[derive(Debug, Clone, PartialEq)]
pub struct SleepItem {
    pub episode: Episode,
    pub progress: Option<Progress>,
    pub sort: i64,
    pub added_at: i64,
    /// Name der Figur, wenn die Folge aus der Bibliothek kommt; `None` = eigene
    /// Folge der Figur „Einschlafen“ (von Spotify geholt)
    pub figure: Option<String>,
}

/// Ergebnis von [`Library::remove_sleep_item`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SleepRemoved {
    /// Folge gehörte der Figur „Einschlafen“ und ist gelöscht
    pub episode_deleted: bool,
    /// Cover-Schlüssel der gelöschten Folge (zum Aufräumen)
    pub cover_key: Option<String>,
}

/// Gekoppeltes Handy (Eltern-App). Vom Token steht nur der Hash in der
/// Datenbank.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    pub id: i64,
    pub name: String,
    pub user_agent: String,
    pub created_at: i64,
    pub last_seen: i64,
}

#[derive(Debug, Clone, Default)]
pub struct NewCharacter {
    pub name: String,
    pub sort: i64,
    pub color1: u32,
    pub color2: u32,
    pub monogram: String,
    pub source_kind: String,
    pub source_ref: Option<String>,
    pub auto_follow: bool,
    pub skip_music: bool,
}

/// Eine Folge (Album) einer Figur.
#[derive(Debug, Clone, PartialEq)]
pub struct Episode {
    pub id: i64,
    pub character_id: i64,
    pub source_uri: String,
    pub title: String,
    /// Folgennummer laut Titel; `None` = unbekannt (dann zählt das Datum)
    pub number: Option<i64>,
    pub release_date: Option<String>,
    pub duration_ms: i64,
    pub track_count: i64,
    /// Dateiname der Cover ohne Größe: `covers/<key>_<größe>.png`
    pub cover_key: Option<String>,
    pub hidden: bool,
    pub added_at: i64,
}

#[derive(Debug, Clone, Default)]
pub struct NewEpisode {
    pub character_id: i64,
    pub source_uri: String,
    pub title: String,
    pub number: Option<i64>,
    pub release_date: Option<String>,
    pub duration_ms: i64,
    pub cover_key: Option<String>,
}

/// Ein Kapitel (Track) einer Folge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Track {
    pub uri: String,
    pub title: String,
    pub duration_ms: i64,
}

/// Hörstand einer Folge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    pub episode_id: i64,
    pub track_index: i64,
    pub position_ms: i64,
    pub finished: bool,
    /// Unix-Sekunden
    pub updated_at: i64,
}

/// Wo eine Folge beim Antippen startet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StartPoint {
    pub track_index: i64,
    pub position_ms: i64,
}

impl StartPoint {
    pub fn is_beginning(&self) -> bool {
        self.track_index == 0 && self.position_ms == 0
    }
}

/// Was die große Kachel einer Figur zeigt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResumeKind {
    /// angefangene Folge, Hörstand noch gültig
    Resume,
    /// nächste nicht gehörte Folge
    Next,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ResumeChoice {
    pub episode_id: i64,
    pub kind: ResumeKind,
    pub start: StartPoint,
}

/// Zeitpunkt eines gespeicherten Hörstands (`?4` = jetzt):
/// `max(jetzt, jüngster Hörstand + 1)`. Der Pi hat keine Echtzeituhr; steht
/// sie nach einem Neustart zurück, bliebe ein neu gespeicherter Hörstand
/// sonst hinter älteren, und „zuletzt gehört“ zeigte die falsche Folge.
const STAMP_SQL: &str = "MAX(?4, COALESCE((SELECT MAX(updated_at) + 1 FROM progress), ?4))";

/// Hörstand noch gültig: nicht fertig gehört und jünger als `resume_hours`.
///
/// Ein Zeitpunkt in der Zukunft gilt als frisch. Der Pi hat keine Echtzeituhr:
/// Nach einem Neustart ohne Netz steht die Uhr zurück (fake-hwclock oder
/// 1970), der zuletzt gespeicherte Hörstand liegt dann „in der Zukunft“ und
/// ist trotzdem der jüngste. [`start_point`] und [`choose_resume`] nutzen
/// beide diese Regel, damit Kachel und Wiedergabe übereinstimmen.
pub fn is_fresh(p: &Progress, now: i64, resume_hours: u32) -> bool {
    !p.finished && now.saturating_sub(p.updated_at) <= resume_hours as i64 * 3600
}

/// Startpunkt einer Folge aus ihrem Hörstand: gespeicherte Stelle, wenn
/// gültig ([`is_fresh`]), sonst von vorn.
pub fn start_point(progress: Option<&Progress>, now: i64, resume_hours: u32) -> StartPoint {
    match progress {
        Some(p) if is_fresh(p, now, resume_hours) => StartPoint {
            track_index: p.track_index.max(0),
            position_ms: p.position_ms.max(0),
        },
        _ => StartPoint::default(),
    }
}

/// Auswahl für die große Kachel (rein, für Tests und Aufrufer mit eigenem
/// Zwischenspeicher): die zuletzt gehörte angefangene Folge mit gültigem
/// Hörstand („Weiterhören“), sonst die erste nicht gehörte Folge nach der
/// höchsten gehörten („Als Nächstes“), sonst die erste Folge.
/// `episodes` in Anzeigereihenfolge.
pub fn choose_resume(
    episodes: &[Episode],
    progress: &HashMap<i64, Progress>,
    now: i64,
    resume_hours: u32,
) -> Option<ResumeChoice> {
    let resumable = episodes
        .iter()
        .filter_map(|e| progress.get(&e.id).map(|p| (e, p)))
        .filter(|(_, p)| {
            is_fresh(p, now, resume_hours)
                && !start_point(Some(p), now, resume_hours).is_beginning()
        })
        .max_by_key(|(_, p)| p.updated_at);
    if let Some((e, p)) = resumable {
        return Some(ResumeChoice {
            episode_id: e.id,
            kind: ResumeKind::Resume,
            start: start_point(Some(p), now, resume_hours),
        });
    }
    let last_finished = episodes
        .iter()
        .rposition(|e| progress.get(&e.id).is_some_and(|p| p.finished));
    let from = last_finished.map_or(0, |i| i + 1);
    let next = episodes[from.min(episodes.len())..]
        .iter()
        .find(|e| !progress.get(&e.id).is_some_and(|p| p.finished))
        .or_else(|| episodes.first())?;
    Some(ResumeChoice {
        episode_id: next.id,
        kind: ResumeKind::Next,
        start: StartPoint::default(),
    })
}

pub struct Library {
    conn: Connection,
    read_only: bool,
    found_version: i64,
    /// Notbetrieb (siehe [`Library::into_emergency`])
    emergency: bool,
}

impl Library {
    /// Öffnet (oder legt an) die Bibliothek und stellt das Schema um.
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        let found = schema::user_version(&conn)?;
        if found > schema::VERSION {
            log::error!(
                "Bibliothek {} hat Schema {found}, diese Version kennt nur {} – nur lesend geöffnet, nichts wird gespeichert",
                path.display(),
                schema::VERSION
            );
            drop(conn);
            let conn = Connection::open_with_flags(
                path,
                OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
            )?;
            conn.busy_timeout(std::time::Duration::from_secs(5))?;
            return Ok(Self {
                conn,
                read_only: true,
                found_version: found,
                emergency: false,
            });
        }
        // WAL: Lesen (UI) und Schreiben (Wiedergabe-Thread) gleichzeitig.
        // FULL: Jeder gespeicherte Hörstand ist nach einem Stromausfall noch
        // da (Kinder ziehen den Stecker). Geschrieben wird selten (alle 10 s
        // während der Wiedergabe), der zusätzliche fsync kostet kaum etwas.
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "FULL")?;
        Self::finish_open(conn, found)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::finish_open(Connection::open_in_memory()?, 0)
    }

    /// Bibliothek nur im Speicher, die mehrere Verbindungen (Threads) dieses
    /// Prozesses unter `name` teilen. Notbetrieb, wenn die Datei nicht
    /// nutzbar ist; weg, sobald die letzte Verbindung schließt.
    pub fn open_shared_memory(name: &str) -> Result<Self> {
        let conn = Connection::open_with_flags(
            format!("file:{name}?mode=memory&cache=shared"),
            OpenFlags::SQLITE_OPEN_READ_WRITE
                | OpenFlags::SQLITE_OPEN_CREATE
                | OpenFlags::SQLITE_OPEN_URI
                | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        Self::finish_open(conn, 0)
    }

    fn finish_open(conn: Connection, found: i64) -> Result<Self> {
        conn.pragma_update(None, "foreign_keys", "ON")?;
        schema::migrate(&conn)?;
        Ok(Self {
            conn,
            read_only: false,
            found_version: found,
            emergency: false,
        })
    }

    /// Als Notbetrieb kennzeichnen: leere Ersatz-Bibliothek (nur im Speicher),
    /// weil die eigentliche Datei nicht nutzbar ist. Die Dateien im
    /// Cover-Ordner gehören dann der eigentlichen Bibliothek, die diese
    /// Verbindung nicht kennt: Aufräumen und Löschen von Cover-Dateien
    /// unterbleibt (siehe `cassetto_catalog::import`).
    pub fn into_emergency(mut self) -> Self {
        self.emergency = true;
        self
    }

    /// true im Notbetrieb ([`Self::into_emergency`])
    pub fn is_emergency(&self) -> bool {
        self.emergency
    }

    /// true, wenn die Datenbank von einer neueren Version stammt: Dann wird
    /// nichts geschrieben (jede Änderung liefert [`Error::ReadOnly`]).
    pub fn is_read_only(&self) -> bool {
        self.read_only
    }

    /// Schema-Version beim Öffnen (vor einer Umstellung).
    pub fn found_version(&self) -> i64 {
        self.found_version
    }

    fn writable(&self) -> Result<()> {
        if self.read_only {
            Err(Error::ReadOnly)
        } else {
            Ok(())
        }
    }

    /// true, wenn es Figuren gibt und alle aus der Beispiel-Bibliothek stammen.
    pub fn only_sample_data(&self) -> Result<bool> {
        let (all, samples): (i64, i64) = self.conn.query_row(
            "SELECT COUNT(*), COALESCE(SUM(source_kind = ?1), 0) FROM characters WHERE kind = 'figure'",
            [sample::SOURCE_KIND],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        Ok(all > 0 && all == samples)
    }

    /// Beispiel-Bibliothek entfernen (Figuren, Folgen, Kapitel, Hörstand).
    /// Gibt die Zahl der entfernten Figuren zurück.
    pub fn remove_sample_library(&self) -> Result<usize> {
        self.writable()?;
        Ok(self.conn.execute(
            "DELETE FROM characters WHERE source_kind = ?1",
            [sample::SOURCE_KIND],
        )?)
    }

    pub fn is_empty(&self) -> Result<bool> {
        let n: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM characters WHERE kind = 'figure'",
            [],
            |r| r.get(0),
        )?;
        Ok(n == 0)
    }

    // ---------- Figuren ----------

    pub fn add_character(&self, c: &NewCharacter) -> Result<i64> {
        self.writable()?;
        self.conn.execute(
            "INSERT INTO characters (name, sort, color1, color2, monogram, source_kind, source_ref, auto_follow, skip_music)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                c.name,
                c.sort,
                c.color1,
                c.color2,
                c.monogram,
                c.source_kind,
                c.source_ref,
                c.auto_follow,
                c.skip_music
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Figuren in Anzeigereihenfolge (`sort`, dann id). Nie die versteckte
    /// Figur „Einschlafen“ (`kind = 'sleep'`, siehe [`Library::sleep_character`]).
    pub fn characters(&self, include_hidden: bool) -> Result<Vec<Character>> {
        let mut st = self.conn.prepare_cached(
            "SELECT id, name, sort, color1, color2, monogram, source_kind, source_ref, auto_follow, hidden, skip_music, synced_at,
                    image_key, image_tried_at
             FROM characters WHERE (?1 OR hidden = 0) AND kind = 'figure' ORDER BY sort, id",
        )?;
        let rows = st.query_map([include_hidden], character_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn character(&self, id: i64) -> Result<Character> {
        self.conn
            .prepare_cached(
                "SELECT id, name, sort, color1, color2, monogram, source_kind, source_ref, auto_follow, hidden, skip_music, synced_at,
                    image_key, image_tried_at
                 FROM characters WHERE id = ?1 AND kind = 'figure'",
            )?
            .query_row([id], character_row)
            .optional()?
            .ok_or(Error::NotFound)
    }

    /// Alle Figuren (auch ausgeblendete) mit Zählern, Anzeigereihenfolge.
    pub fn character_summaries(&self) -> Result<Vec<CharacterSummary>> {
        let mut st = self.conn.prepare_cached(
            "SELECT e.character_id, COUNT(*), COALESCE(SUM(e.hidden), 0),
                    COALESCE(SUM(e.hidden = 0 AND p.finished = 1), 0)
             FROM episodes e LEFT JOIN progress p ON p.episode_id = e.id
             GROUP BY e.character_id",
        )?;
        let counts: HashMap<i64, (i64, i64, i64)> = st
            .query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?, r.get(3)?))))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(self
            .characters(true)?
            .into_iter()
            .map(|ch| {
                let (episodes, hidden_episodes, heard) =
                    counts.get(&ch.id).copied().unwrap_or_default();
                CharacterSummary {
                    ch,
                    episodes,
                    hidden_episodes,
                    heard,
                }
            })
            .collect())
    }

    /// Figur ändern (Eltern-App). Ein leerer Name wird abgelehnt.
    pub fn update_character(&mut self, id: i64, p: &CharacterPatch) -> Result<()> {
        self.writable()?;
        if p.name.as_deref().is_some_and(|n| n.trim().is_empty()) {
            return Err(Error::Invalid("Name darf nicht leer sein"));
        }
        let tx = self.conn.transaction()?;
        let n = tx.execute(
            "UPDATE characters SET
                name = COALESCE(?2, name),
                hidden = COALESCE(?3, hidden),
                auto_follow = COALESCE(?4, auto_follow),
                skip_music = COALESCE(?5, skip_music)
             WHERE id = ?1",
            params![
                id,
                p.name.as_deref().map(str::trim),
                p.hidden,
                p.auto_follow,
                p.skip_music
            ],
        )?;
        if n == 0 {
            return Err(Error::NotFound);
        }
        tx.commit()?;
        Ok(())
    }

    /// Reihenfolge der Figuren setzen: `ids` in der gewünschten Reihenfolge.
    /// Nicht genannte Figuren kommen in ihrer bisherigen Reihenfolge dahinter.
    pub fn set_order(&mut self, ids: &[i64]) -> Result<()> {
        self.writable()?;
        let all: Vec<i64> = self.characters(true)?.iter().map(|c| c.id).collect();
        let mut order: Vec<i64> = Vec::with_capacity(all.len());
        for id in ids {
            if all.contains(id) && !order.contains(id) {
                order.push(*id);
            }
        }
        for id in &all {
            if !order.contains(id) {
                order.push(*id);
            }
        }
        let tx = self.conn.transaction()?;
        {
            let mut st = tx.prepare_cached("UPDATE characters SET sort = ?2 WHERE id = ?1")?;
            for (i, id) in order.iter().enumerate() {
                st.execute(params![id, i as i64])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Sortierwert für eine neue Figur (hinten anfügen).
    pub fn next_sort(&self) -> Result<i64> {
        Ok(self.conn.query_row(
            "SELECT COALESCE(MAX(sort) + 1, 0) FROM characters",
            [],
            |r| r.get(0),
        )?)
    }

    /// Figur mit dieser Herkunft (z. B. `spotify:artist:…`), falls vorhanden.
    pub fn character_by_source(&self, source_ref: &str) -> Result<Option<i64>> {
        Ok(self
            .conn
            .query_row(
                "SELECT id FROM characters WHERE source_ref = ?1 ORDER BY id LIMIT 1",
                [source_ref],
                |r| r.get(0),
            )
            .optional()?)
    }

    pub fn set_synced(&self, id: i64, now: i64) -> Result<()> {
        self.writable()?;
        self.changed(self.conn.execute(
            "UPDATE characters SET synced_at = ?2 WHERE id = ?1",
            params![id, now],
        )?)
    }

    /// Quellen-URIs aller Folgen einer Figur (auch ausgeblendete).
    pub fn episode_uris(&self, character_id: i64) -> Result<HashSet<String>> {
        let mut st = self
            .conn
            .prepare_cached("SELECT source_uri FROM episodes WHERE character_id = ?1")?;
        let rows = st.query_map([character_id], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Beim Import abgewählte Alben merken (der Abgleich fügt sie nicht hinzu).
    pub fn add_skipped_albums(&mut self, character_id: i64, uris: &[String]) -> Result<()> {
        self.writable()?;
        let tx = self.conn.transaction()?;
        {
            let mut st = tx.prepare_cached(
                "INSERT OR IGNORE INTO skipped_albums (character_id, source_uri) VALUES (?1, ?2)",
            )?;
            for u in uris {
                st.execute(params![character_id, u])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn skipped_albums(&self, character_id: i64) -> Result<HashSet<String>> {
        let mut st = self
            .conn
            .prepare_cached("SELECT source_uri FROM skipped_albums WHERE character_id = ?1")?;
        let rows = st.query_map([character_id], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Cover-Schlüssel aller Folgen einer Figur plus ihr Bild (zum Löschen
    /// der Dateien).
    pub fn cover_keys(&self, character_id: i64) -> Result<Vec<String>> {
        let mut st = self.conn.prepare_cached(
            "SELECT cover_key FROM episodes WHERE character_id = ?1 AND cover_key IS NOT NULL
             UNION ALL
             SELECT image_key FROM characters WHERE id = ?1 AND image_key IS NOT NULL",
        )?;
        let rows = st.query_map([character_id], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Wie oft dieser Schlüssel im Cover-Ordner genutzt wird: als Cover einer
    /// Folge oder als Bild einer Figur (Dateien nur löschen, wenn nichts sie
    /// mehr braucht).
    pub fn cover_key_uses(&self, key: &str) -> Result<i64> {
        Ok(self.conn.query_row(
            "SELECT (SELECT COUNT(*) FROM episodes WHERE cover_key = ?1)
                  + (SELECT COUNT(*) FROM characters WHERE image_key = ?1)",
            [key],
            |r| r.get(0),
        )?)
    }

    /// Bild der Figur setzen (`None`: wieder Verlauf). Setzt den letzten
    /// erfolglosen Versuch zurück.
    pub fn set_character_image(&self, id: i64, key: Option<&str>) -> Result<()> {
        self.writable()?;
        self.changed(self.conn.execute(
            "UPDATE characters SET image_key = ?2, image_tried_at = NULL WHERE id = ?1",
            params![id, key],
        )?)
    }

    /// Bild nicht bekommen (Anbieter hat keins, Datei unlesbar): merken, damit
    /// das Nachladen es nicht bei jedem Takt erneut versucht.
    pub fn set_image_tried(&self, id: i64, now: i64) -> Result<()> {
        self.writable()?;
        self.changed(self.conn.execute(
            "UPDATE characters SET image_tried_at = ?2 WHERE id = ?1",
            params![id, now],
        )?)
    }

    // ---------- Gekoppelte Handys ----------

    pub fn add_device(
        &self,
        token_hash: &str,
        name: &str,
        user_agent: &str,
        now: i64,
    ) -> Result<i64> {
        self.writable()?;
        self.conn.execute(
            "INSERT INTO devices (token_hash, name, user_agent, created_at, last_seen)
             VALUES (?1, ?2, ?3, ?4, ?4)",
            params![token_hash, name, user_agent, now],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn device_by_token_hash(&self, token_hash: &str) -> Result<Option<Device>> {
        Ok(self
            .conn
            .prepare_cached(
                "SELECT id, name, user_agent, created_at, last_seen FROM devices WHERE token_hash = ?1",
            )?
            .query_row([token_hash], device_row)
            .optional()?)
    }

    /// Zuletzt gesehen (höchstens einmal je Minute schreiben, macht der Aufrufer).
    pub fn touch_device(&self, id: i64, now: i64) -> Result<()> {
        self.writable()?;
        self.conn.execute(
            "UPDATE devices SET last_seen = ?2 WHERE id = ?1",
            params![id, now],
        )?;
        Ok(())
    }

    pub fn devices(&self) -> Result<Vec<Device>> {
        let mut st = self.conn.prepare_cached(
            "SELECT id, name, user_agent, created_at, last_seen FROM devices ORDER BY created_at, id",
        )?;
        let rows = st.query_map([], device_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn delete_device(&self, id: i64) -> Result<()> {
        self.writable()?;
        self.changed(
            self.conn
                .execute("DELETE FROM devices WHERE id = ?1", [id])?,
        )
    }

    pub fn set_character_hidden(&self, id: i64, hidden: bool) -> Result<()> {
        self.writable()?;
        self.changed(self.conn.execute(
            "UPDATE characters SET hidden = ?2 WHERE id = ?1",
            params![id, hidden],
        )?)
    }

    pub fn set_character_sort(&self, id: i64, sort: i64) -> Result<()> {
        self.writable()?;
        self.changed(self.conn.execute(
            "UPDATE characters SET sort = ?2 WHERE id = ?1",
            params![id, sort],
        )?)
    }

    pub fn rename_character(&self, id: i64, name: &str) -> Result<()> {
        self.writable()?;
        self.changed(self.conn.execute(
            "UPDATE characters SET name = ?2 WHERE id = ?1",
            params![id, name],
        )?)
    }

    /// Löscht die Figur samt Folgen, Kapiteln und Hörstand.
    pub fn delete_character(&self, id: i64) -> Result<()> {
        self.writable()?;
        self.changed(
            self.conn
                .execute("DELETE FROM characters WHERE id = ?1", [id])?,
        )
    }

    fn changed(&self, rows: usize) -> Result<()> {
        if rows == 0 {
            Err(Error::NotFound)
        } else {
            Ok(())
        }
    }

    // ---------- Folgen ----------

    pub fn add_episode(&self, e: &NewEpisode, now: i64) -> Result<i64> {
        self.writable()?;
        self.conn.execute(
            "INSERT INTO episodes (character_id, source_uri, title, number, release_date, duration_ms, cover_key, added_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                e.character_id,
                e.source_uri,
                e.title,
                e.number,
                e.release_date,
                e.duration_ms,
                e.cover_key,
                now
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Folge samt Kapiteln in einer Transaktion anlegen (Import: nie eine
    /// Folge ohne Kapitel, auch nach einem Stromausfall nicht).
    pub fn add_episode_with_tracks(
        &mut self,
        e: &NewEpisode,
        tracks: &[Track],
        now: i64,
    ) -> Result<i64> {
        self.writable()?;
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO episodes (character_id, source_uri, title, number, release_date, duration_ms, track_count, cover_key, added_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                e.character_id,
                e.source_uri,
                e.title,
                e.number,
                e.release_date,
                tracks.iter().map(|t| t.duration_ms).sum::<i64>(),
                tracks.len() as i64,
                e.cover_key,
                now
            ],
        )?;
        let id = tx.last_insert_rowid();
        {
            let mut st = tx.prepare_cached(
                "INSERT INTO tracks (episode_id, idx, uri, title, duration_ms) VALUES (?1, ?2, ?3, ?4, ?5)",
            )?;
            for (i, t) in tracks.iter().enumerate() {
                st.execute(params![id, i as i64, t.uri, t.title, t.duration_ms])?;
            }
        }
        tx.commit()?;
        Ok(id)
    }

    /// Folgen einer Figur in Anzeigereihenfolge: Folgennummer, dann
    /// Erscheinungsdatum, dann Reihenfolge des Hinzufügens.
    pub fn episodes(&self, character_id: i64, include_hidden: bool) -> Result<Vec<Episode>> {
        let mut st = self.conn.prepare_cached(
            "SELECT id, character_id, source_uri, title, number, release_date, duration_ms, track_count, cover_key, hidden, added_at
             FROM episodes WHERE character_id = ?1 AND (?2 OR hidden = 0)
             ORDER BY number IS NULL, number, release_date IS NULL, release_date, id",
        )?;
        let rows = st.query_map(params![character_id, include_hidden], episode_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn episode(&self, id: i64) -> Result<Episode> {
        self.conn
            .prepare_cached(
                "SELECT id, character_id, source_uri, title, number, release_date, duration_ms, track_count, cover_key, hidden, added_at
                 FROM episodes WHERE id = ?1",
            )?
            .query_row([id], episode_row)
            .optional()?
            .ok_or(Error::NotFound)
    }

    pub fn set_episode_hidden(&self, id: i64, hidden: bool) -> Result<()> {
        self.writable()?;
        self.changed(self.conn.execute(
            "UPDATE episodes SET hidden = ?2 WHERE id = ?1",
            params![id, hidden],
        )?)
    }

    pub fn delete_episode(&self, id: i64) -> Result<()> {
        self.writable()?;
        self.changed(
            self.conn
                .execute("DELETE FROM episodes WHERE id = ?1", [id])?,
        )
    }

    /// Nächste sichtbare Folge derselben Figur (Anzeigereihenfolge).
    pub fn next_episode(&self, id: i64) -> Result<Option<i64>> {
        let e = self.episode(id)?;
        let list = self.episodes(e.character_id, false)?;
        let pos = list.iter().position(|x| x.id == id);
        Ok(pos.and_then(|i| list.get(i + 1)).map(|x| x.id))
    }

    // ---------- Kapitel ----------

    /// Ersetzt die Kapitel einer Folge; Dauer und Kapitelzahl der Folge
    /// werden daraus übernommen.
    pub fn set_tracks(&mut self, episode_id: i64, tracks: &[Track]) -> Result<()> {
        self.writable()?;
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM tracks WHERE episode_id = ?1", [episode_id])?;
        {
            let mut st = tx.prepare_cached(
                "INSERT INTO tracks (episode_id, idx, uri, title, duration_ms) VALUES (?1, ?2, ?3, ?4, ?5)",
            )?;
            for (i, t) in tracks.iter().enumerate() {
                st.execute(params![episode_id, i as i64, t.uri, t.title, t.duration_ms])?;
            }
        }
        let total: i64 = tracks.iter().map(|t| t.duration_ms).sum();
        let n = tx.execute(
            "UPDATE episodes SET track_count = ?2, duration_ms = ?3 WHERE id = ?1",
            params![episode_id, tracks.len() as i64, total],
        )?;
        if n == 0 {
            return Err(Error::NotFound);
        }
        tx.commit()?;
        Ok(())
    }

    pub fn tracks(&self, episode_id: i64) -> Result<Vec<Track>> {
        let mut st = self.conn.prepare_cached(
            "SELECT uri, title, duration_ms FROM tracks WHERE episode_id = ?1 ORDER BY idx",
        )?;
        let rows = st.query_map([episode_id], |r| {
            Ok(Track {
                uri: r.get(0)?,
                title: r.get(1)?,
                duration_ms: r.get(2)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    // ---------- Hörstand ----------

    pub fn progress(&self, episode_id: i64) -> Result<Option<Progress>> {
        Ok(self
            .conn
            .prepare_cached(
                "SELECT episode_id, track_index, position_ms, finished, updated_at FROM progress WHERE episode_id = ?1",
            )?
            .query_row([episode_id], progress_row)
            .optional()?)
    }

    /// Hörstand aller Folgen einer Figur.
    pub fn progress_for_character(&self, character_id: i64) -> Result<HashMap<i64, Progress>> {
        let mut st = self.conn.prepare_cached(
            "SELECT p.episode_id, p.track_index, p.position_ms, p.finished, p.updated_at
             FROM progress p JOIN episodes e ON e.id = p.episode_id WHERE e.character_id = ?1",
        )?;
        let rows = st.query_map([character_id], progress_row)?;
        rows.map(|r| r.map(|p| (p.episode_id, p)).map_err(Error::from))
            .collect()
    }

    /// Hörstand aller Folgen.
    pub fn all_progress(&self) -> Result<HashMap<i64, Progress>> {
        let mut st = self.conn.prepare_cached(
            "SELECT episode_id, track_index, position_ms, finished, updated_at FROM progress",
        )?;
        let rows = st.query_map([], progress_row)?;
        rows.map(|r| r.map(|p| (p.episode_id, p)).map_err(Error::from))
            .collect()
    }

    /// Stelle speichern (angefangen, nicht fertig). Gibt den gespeicherten
    /// Zeitpunkt zurück (siehe [`STAMP_SQL`]).
    pub fn save_progress(
        &self,
        episode_id: i64,
        track_index: i64,
        position_ms: i64,
        now: i64,
    ) -> Result<i64> {
        self.writable()?;
        Ok(self.conn.query_row(
            &format!(
                "INSERT INTO progress (episode_id, track_index, position_ms, finished, updated_at)
                 VALUES (?1, ?2, ?3, 0, {STAMP_SQL})
                 ON CONFLICT(episode_id) DO UPDATE SET track_index = excluded.track_index,
                     position_ms = excluded.position_ms, finished = 0, updated_at = excluded.updated_at
                 RETURNING updated_at"
            ),
            params![episode_id, track_index.max(0), position_ms.max(0), now],
            |r| r.get(0),
        )?)
    }

    /// Als gehört markieren; die Stelle geht auf den Anfang zurück. Gibt den
    /// gespeicherten Zeitpunkt zurück (siehe [`STAMP_SQL`]).
    pub fn mark_finished(&self, episode_id: i64, now: i64) -> Result<i64> {
        self.writable()?;
        Ok(self.conn.query_row(
            &format!(
                "INSERT INTO progress (episode_id, track_index, position_ms, finished, updated_at)
                 VALUES (?1, ?2, ?3, 1, {STAMP_SQL})
                 ON CONFLICT(episode_id) DO UPDATE SET track_index = 0, position_ms = 0,
                     finished = 1, updated_at = excluded.updated_at
                 RETURNING updated_at"
            ),
            params![episode_id, 0, 0, now],
            |r| r.get(0),
        )?)
    }

    pub fn clear_progress(&self, episode_id: i64) -> Result<()> {
        self.writable()?;
        self.conn
            .execute("DELETE FROM progress WHERE episode_id = ?1", [episode_id])?;
        Ok(())
    }

    pub fn finished_count(&self, character_id: i64) -> Result<i64> {
        Ok(self.conn.query_row(
            "SELECT COUNT(*) FROM progress p JOIN episodes e ON e.id = p.episode_id
             WHERE e.character_id = ?1 AND e.hidden = 0 AND p.finished = 1",
            [character_id],
            |r| r.get(0),
        )?)
    }

    /// Zuletzt gehörte Folge (sichtbare Figur und Folge), für die
    /// „läuft gerade“-Pill nach dem Start.
    pub fn last_played(&self) -> Result<Option<(Episode, Progress)>> {
        let id: Option<i64> = self
            .conn
            .query_row(
                "SELECT p.episode_id FROM progress p
                 JOIN episodes e ON e.id = p.episode_id
                 JOIN characters c ON c.id = e.character_id
                 WHERE e.hidden = 0 AND c.hidden = 0 AND c.kind = 'figure'
                 ORDER BY p.updated_at DESC, p.episode_id DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .optional()?;
        let Some(id) = id else { return Ok(None) };
        let p = self.progress(id)?.ok_or(Error::NotFound)?;
        Ok(Some((self.episode(id)?, p)))
    }

    /// Startpunkt für eine Folge, siehe [`start_point`].
    pub fn start_point(&self, episode_id: i64, now: i64, resume_hours: u32) -> Result<StartPoint> {
        Ok(start_point(
            self.progress(episode_id)?.as_ref(),
            now,
            resume_hours,
        ))
    }

    /// Große Kachel einer Figur, siehe [`choose_resume`].
    pub fn resume_choice(
        &self,
        character_id: i64,
        now: i64,
        resume_hours: u32,
    ) -> Result<Option<ResumeChoice>> {
        let episodes = self.episodes(character_id, false)?;
        let progress = self.progress_for_character(character_id)?;
        Ok(choose_resume(&episodes, &progress, now, resume_hours))
    }

    // ---------- Einschlafhörbücher ----------

    /// Id der versteckten Figur „Einschlafen“, falls es sie gibt.
    pub fn sleep_character(&self) -> Result<Option<i64>> {
        Ok(self
            .conn
            .query_row(
                "SELECT id FROM characters WHERE kind = 'sleep' ORDER BY id LIMIT 1",
                [],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Versteckte Figur „Einschlafen“ holen oder anlegen. Sie nimmt die von
    /// Spotify geholten Einschlafhörbücher auf: ausgeblendet, ohne Abgleich,
    /// ohne Lieder-Filter, nie auf der Startseite oder in der Figurenliste.
    pub fn ensure_sleep_character(&self) -> Result<i64> {
        if let Some(id) = self.sleep_character()? {
            return Ok(id);
        }
        self.writable()?;
        self.conn.execute(
            "INSERT INTO characters (name, sort, color1, color2, monogram, source_kind, auto_follow, hidden, skip_music, kind)
             VALUES ('Einschlafen', 0, 3825510, 1446442, 'E', ?1, 0, 1, 0, 'sleep')",
            [SLEEP_SOURCE_KIND],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Einschlafhörbücher in Reihenfolge (`sort`, dann Zeitpunkt).
    pub fn sleep_items(&self) -> Result<Vec<SleepItem>> {
        let mut st = self.conn.prepare_cached(
            "SELECT s.episode_id, s.sort, s.added_at, c.name, c.kind
             FROM sleep_items s
             JOIN episodes e ON e.id = s.episode_id
             JOIN characters c ON c.id = e.character_id
             ORDER BY s.sort, s.added_at, s.episode_id",
        )?;
        let rows: Vec<(i64, i64, i64, String, String)> = st
            .query_map([], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
            })?
            .collect::<rusqlite::Result<_>>()?;
        rows.into_iter()
            .map(|(id, sort, added_at, name, kind)| {
                let from_figure = kind != KIND_SLEEP;
                Ok(SleepItem {
                    episode: self.episode(id)?,
                    progress: self.progress(id)?,
                    sort,
                    added_at,
                    figure: from_figure.then_some(name),
                })
            })
            .collect()
    }

    /// Zahl der Einschlafhörbücher (Zeile über den Figuren in der Eltern-App).
    pub fn sleep_count(&self) -> Result<i64> {
        Ok(self
            .conn
            .query_row("SELECT COUNT(*) FROM sleep_items", [], |r| r.get(0))?)
    }

    /// Folge einer Figur (nicht der Figur „Einschlafen“) mit dieser Quelle,
    /// sichtbare zuerst: (Folge, Name der Figur). Ein Album, das schon als Folge
    /// einer Figur da ist, kommt so ohne zweiten Import in die Liste.
    pub fn figure_episode_by_uri(&self, uri: &str) -> Result<Option<(i64, String)>> {
        Ok(self
            .conn
            .query_row(
                "SELECT e.id, c.name FROM episodes e
                 JOIN characters c ON c.id = e.character_id
                 WHERE e.source_uri = ?1 AND c.kind = 'figure'
                 ORDER BY e.hidden, c.hidden, c.sort, e.id LIMIT 1",
                [uri],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?)
    }

    /// Steht mindestens ein Hörbuch in der Liste?
    pub fn has_sleep_items(&self) -> Result<bool> {
        Ok(self
            .conn
            .query_row("SELECT EXISTS(SELECT 1 FROM sleep_items)", [], |r| r.get(0))?)
    }

    pub fn is_sleep_item(&self, episode_id: i64) -> Result<bool> {
        let n: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM sleep_items WHERE episode_id = ?1",
            [episode_id],
            |r| r.get(0),
        )?;
        Ok(n > 0)
    }

    /// Folge hinten an die Liste hängen. `Ok(false)`: stand schon drin.
    /// Unbekannte Folge: [`Error::NotFound`].
    pub fn add_sleep_item(&self, episode_id: i64, now: i64) -> Result<bool> {
        self.writable()?;
        self.episode(episode_id)?;
        let n = self.conn.execute(
            "INSERT OR IGNORE INTO sleep_items (episode_id, sort, added_at)
             VALUES (?1, (SELECT COALESCE(MAX(sort) + 1, 0) FROM sleep_items), ?2)",
            params![episode_id, now],
        )?;
        Ok(n > 0)
    }

    /// Folge aus der Liste nehmen. Gehört sie der Figur „Einschlafen“, wird
    /// sie ganz gelöscht (samt Kapiteln und Hörstand); ihre Cover räumt der
    /// Aufrufer weg, wenn [`Library::cover_key_uses`] danach 0 ist. Eine Folge
    /// einer Figur bleibt bei ihr. Nicht in der Liste: [`Error::NotFound`].
    pub fn remove_sleep_item(&mut self, episode_id: i64) -> Result<SleepRemoved> {
        self.writable()?;
        let tx = self.conn.transaction()?;
        let found: Option<(String, Option<String>)> = tx
            .query_row(
                "SELECT c.kind, e.cover_key FROM sleep_items s
                 JOIN episodes e ON e.id = s.episode_id
                 JOIN characters c ON c.id = e.character_id
                 WHERE s.episode_id = ?1",
                [episode_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((kind, cover_key)) = found else {
            return Err(Error::NotFound);
        };
        tx.execute(
            "DELETE FROM sleep_items WHERE episode_id = ?1",
            [episode_id],
        )?;
        let deleted = kind == KIND_SLEEP;
        if deleted {
            tx.execute("DELETE FROM episodes WHERE id = ?1", [episode_id])?;
        }
        tx.commit()?;
        Ok(SleepRemoved {
            episode_deleted: deleted,
            cover_key: if deleted { cover_key } else { None },
        })
    }

    /// Reihenfolge der Liste setzen, wie [`Library::set_order`]: unbekannte
    /// Ids fallen weg, fehlende Einträge rücken in alter Reihenfolge nach hinten.
    pub fn set_sleep_order(&mut self, ids: &[i64]) -> Result<()> {
        self.writable()?;
        let all: Vec<i64> = self.sleep_items()?.iter().map(|i| i.episode.id).collect();
        let mut order: Vec<i64> = Vec::with_capacity(all.len());
        for id in ids {
            if all.contains(id) && !order.contains(id) {
                order.push(*id);
            }
        }
        for id in &all {
            if !order.contains(id) {
                order.push(*id);
            }
        }
        let tx = self.conn.transaction()?;
        {
            let mut st =
                tx.prepare_cached("UPDATE sleep_items SET sort = ?2 WHERE episode_id = ?1")?;
            for (i, id) in order.iter().enumerate() {
                st.execute(params![id, i as i64])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    // ---------- Einstellungen ----------

    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .prepare_cached("SELECT value FROM settings WHERE key = ?1")?
            .query_row([key], |r| r.get(0))
            .optional()?)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.writable()?;
        self.conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = ?2",
            params![key, value],
        )?;
        Ok(())
    }

    /// Mehrere Einstellungen zusammen (eine Transaktion: alle oder keine).
    pub fn set_settings(&mut self, pairs: &[(&str, String)]) -> Result<()> {
        if pairs.is_empty() {
            return Ok(());
        }
        self.writable()?;
        let tx = self.conn.transaction()?;
        {
            let mut st = tx.prepare_cached(
                "INSERT INTO settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = ?2",
            )?;
            for (k, v) in pairs {
                st.execute(params![k, v])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Einstellungen der Eltern mit Standardwerten für fehlende oder
    /// ungültige Einträge.
    pub fn settings(&self) -> Result<Settings> {
        let mut st = self
            .conn
            .prepare_cached("SELECT key, value FROM settings")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let map: HashMap<String, String> = rows.collect::<rusqlite::Result<_>>()?;
        Ok(Settings::from_map(&map))
    }

    /// Zugriff für Erweiterungen (Import, Web-Server) und Tests.
    pub fn connection(&self) -> &Connection {
        &self.conn
    }
}

fn character_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Character> {
    Ok(Character {
        id: r.get(0)?,
        name: r.get(1)?,
        sort: r.get(2)?,
        color1: r.get(3)?,
        color2: r.get(4)?,
        monogram: r.get(5)?,
        source_kind: r.get(6)?,
        source_ref: r.get(7)?,
        auto_follow: r.get(8)?,
        hidden: r.get(9)?,
        skip_music: r.get(10)?,
        synced_at: r.get(11)?,
        image_key: r.get(12)?,
        image_tried_at: r.get(13)?,
    })
}

fn device_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Device> {
    Ok(Device {
        id: r.get(0)?,
        name: r.get(1)?,
        user_agent: r.get(2)?,
        created_at: r.get(3)?,
        last_seen: r.get(4)?,
    })
}

fn episode_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Episode> {
    Ok(Episode {
        id: r.get(0)?,
        character_id: r.get(1)?,
        source_uri: r.get(2)?,
        title: r.get(3)?,
        number: r.get(4)?,
        release_date: r.get(5)?,
        duration_ms: r.get(6)?,
        track_count: r.get(7)?,
        cover_key: r.get(8)?,
        hidden: r.get(9)?,
        added_at: r.get(10)?,
    })
}

fn progress_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Progress> {
    Ok(Progress {
        episode_id: r.get(0)?,
        track_index: r.get(1)?,
        position_ms: r.get(2)?,
        finished: r.get(3)?,
        updated_at: r.get(4)?,
    })
}

/// Aktuelle Zeit in Unix-Sekunden.
pub fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests;
