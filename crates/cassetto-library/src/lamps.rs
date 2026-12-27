//! Nachtlichter in der Datenbank.
//!
//! Die Tabelle `lamps` gehört nicht zu den nummerierten Schritten in
//! [`crate::schema`]: Sie entsteht erst mit der ersten Lampe. Ein Cassetto ohne
//! Lampe behält so sein Schema, und nach einem Rückfall kann eine ältere Version
//! seine Daten weiter lesen **und schreiben** (eine höhere Nummer öffnet sie nur
//! lesend). Die ältere Version kennt die Tabelle nicht und lässt sie in Ruhe.
//!
//! Der Schlüssel jeder Lampe steht hier im Klartext, beide Seiten brauchen ihn zum
//! Unterschreiben. Er verlässt die Datenbank nie, auch nicht ins Protokoll.

use cassetto_light::link::{Code, Key};
use cassetto_light::plan::Plan;
use rusqlite::{OptionalExtension, params};

use crate::lamp::{LampSettings, Manual};
use crate::wake::Date;
use crate::{Error, Library, Result};

const TABLE: &str = "CREATE TABLE IF NOT EXISTS lamps (
    id          INTEGER PRIMARY KEY,
    -- Kennung aus dem Code auf der Rückseite
    lamp        TEXT    NOT NULL UNIQUE,
    name        TEXT    NOT NULL,
    settings    TEXT    NOT NULL,
    manual      TEXT,
    -- Morgen, vor dem das eigene Licht abends wegbleibt (Inputs::no_own)
    no_own      TEXT,
    -- Koppeln: Code, bis die Lampe sich damit ausgewiesen hat, und der neue
    -- Schlüssel, bis sie ihn sicher gespeichert hat
    code        TEXT,
    new_key     TEXT,
    key         TEXT,
    -- zuletzt erstellter Plan und wofür (Inputs::signature)
    plan        TEXT,
    signature   TEXT    NOT NULL DEFAULT '',
    revision    INTEGER NOT NULL DEFAULT 0,
    -- von der Lampe bestätigt: Nummer, Ablauf und wofür
    confirmed   INTEGER NOT NULL DEFAULT 0,
    confirmed_expires INTEGER,
    confirmed_signature TEXT NOT NULL DEFAULT '',
    created_at  INTEGER NOT NULL,
    -- entfernt, aber die Lampe weiß es noch nicht
    removed     INTEGER NOT NULL DEFAULT 0
)";

const COLUMNS: &str = "id, lamp, name, settings, manual, code, new_key, key, plan, signature, \
     revision, confirmed, confirmed_expires, confirmed_signature, removed, no_own";

/// Höchstens so viele Lampen
pub const LAMPS_MAX: usize = 8;

#[derive(Debug, Clone, PartialEq)]
pub struct StoredLamp {
    pub id: i64,
    pub lamp: String,
    pub name: String,
    pub settings: LampSettings,
    pub manual: Option<Manual>,
    pub no_own: Option<Date>,
    pub code: Option<Code>,
    pub new_key: Option<Key>,
    pub key: Option<Key>,
    pub plan: Option<Plan>,
    pub signature: String,
    pub revision: u64,
    pub confirmed: u64,
    pub confirmed_expires: Option<i64>,
    pub confirmed_signature: String,
    pub removed: bool,
}

fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<StoredLamp> {
    let text = |i: usize| r.get::<_, Option<String>>(i);
    let settings: String = r.get(3)?;
    Ok(StoredLamp {
        id: r.get(0)?,
        lamp: r.get(1)?,
        name: r.get(2)?,
        settings: serde_json::from_str(&settings).unwrap_or_else(|e| {
            log::warn!("Nachtlicht: Einstellungen unlesbar ({e}), nehme die Vorgaben");
            LampSettings::default()
        }),
        manual: text(4)?.and_then(|v| serde_json::from_str(&v).ok()),
        code: text(5)?.and_then(|v| Code::parse(&v)),
        new_key: text(6)?.and_then(|v| Key::parse(&v)),
        key: text(7)?.and_then(|v| Key::parse(&v)),
        plan: text(8)?.and_then(|v| serde_json::from_str(&v).ok()),
        signature: r.get(9)?,
        revision: r.get::<_, i64>(10)?.max(0) as u64,
        confirmed: r.get::<_, i64>(11)?.max(0) as u64,
        confirmed_expires: r.get(12)?,
        confirmed_signature: r.get(13)?,
        removed: r.get(14)?,
        no_own: text(15)?.and_then(|v| Date::parse(&v)),
    })
}

fn json<T: serde::Serialize>(v: &T) -> Result<String> {
    serde_json::to_string(v)
        .map_err(|e| Error::Sqlite(rusqlite::Error::ToSqlConversionFailure(e.into())))
}

impl Library {
    fn has_lamps(&self) -> Result<bool> {
        Ok(self
            .conn
            .prepare_cached("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'lamps'")?
            .exists([])?)
    }

    /// Alle Lampen, ohne entfernte
    pub fn lamps(&self) -> Result<Vec<StoredLamp>> {
        if !self.has_lamps()? {
            return Ok(Vec::new());
        }
        let mut st = self.conn.prepare_cached(&format!(
            "SELECT {COLUMNS} FROM lamps WHERE removed = 0 ORDER BY created_at, id"
        ))?;
        let rows = st.query_map([], row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Lampe mit dieser Kennung, auch entfernte
    pub fn lamp_by_code(&self, lamp: &str) -> Result<Option<StoredLamp>> {
        if !self.has_lamps()? {
            return Ok(None);
        }
        Ok(self
            .conn
            .prepare_cached(&format!("SELECT {COLUMNS} FROM lamps WHERE lamp = ?1"))?
            .query_row([lamp], row)
            .optional()?)
    }

    pub fn lamp(&self, id: i64) -> Result<StoredLamp> {
        self.lamps()?
            .into_iter()
            .find(|l| l.id == id)
            .ok_or(Error::NotFound)
    }

    /// Lampe hinzufügen oder noch einmal koppeln. Bei einer bekannten bleiben
    /// Einstellungen und der alte Schlüssel, bis die Lampe den neuen benutzt.
    pub fn add_lamp(&self, code: &Code, name: &str, now: i64) -> Result<i64> {
        self.writable()?;
        self.conn.execute_batch(TABLE)?;
        self.conn.execute(
            "INSERT INTO lamps (lamp, name, settings, code, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(lamp) DO UPDATE SET name = ?2, code = ?4, new_key = NULL, removed = 0",
            params![
                code.lamp(),
                name,
                json(&LampSettings::default())?,
                code.as_str(),
                now
            ],
        )?;
        Ok(self
            .conn
            .query_row("SELECT id FROM lamps WHERE lamp = ?1", [code.lamp()], |r| {
                r.get(0)
            })?)
    }

    /// Name, Einstellungen, „von Hand“ und `no_own`
    pub fn save_lamp(&self, l: &StoredLamp) -> Result<()> {
        self.writable()?;
        self.changed(self.conn.execute(
            "UPDATE lamps SET name = ?2, settings = ?3, manual = ?4, no_own = ?5 WHERE id = ?1",
            params![
                l.id,
                l.name,
                json(&l.settings)?,
                l.manual.as_ref().map(json).transpose()?,
                l.no_own.map(|d| d.to_string())
            ],
        )?)
    }

    /// Die Lampe hat zum ersten Mal mit dem neuen Schlüssel unterschrieben. Bis
    /// sie ihn sicher gespeichert hat, gilt auch der alte noch.
    pub fn offer_lamp_key(&self, id: i64, key: &Key) -> Result<()> {
        self.writable()?;
        self.changed(self.conn.execute(
            "UPDATE lamps SET new_key = ?2 WHERE id = ?1",
            params![id, key.to_hex()],
        )?)
    }

    /// Die Lampe hat den neuen Schlüssel gespeichert: Der alte und der Code gelten
    /// nicht mehr, die Pläne zählen wieder von vorn.
    pub fn confirm_lamp_key(&self, id: i64, key: &Key) -> Result<()> {
        self.writable()?;
        self.changed(self.conn.execute(
            "UPDATE lamps SET key = ?2, new_key = NULL, code = NULL, plan = NULL,
                signature = '', revision = 0, confirmed = 0, confirmed_expires = NULL,
                confirmed_signature = ''
             WHERE id = ?1",
            params![id, key.to_hex()],
        )?)
    }

    pub fn save_lamp_plan(&self, id: i64, plan: &Plan, signature: &str) -> Result<()> {
        self.writable()?;
        self.changed(self.conn.execute(
            "UPDATE lamps SET plan = ?2, revision = ?3, signature = ?4 WHERE id = ?1",
            params![id, json(plan)?, plan.revision as i64, signature],
        )?)
    }

    /// Die Lampe hat den Plan `revision` gespeichert.
    pub fn confirm_lamp_plan(&self, id: i64, plan: &Plan, signature: &str) -> Result<()> {
        self.writable()?;
        self.changed(self.conn.execute(
            "UPDATE lamps SET confirmed = ?2, confirmed_expires = ?3, confirmed_signature = ?4
             WHERE id = ?1",
            params![id, plan.revision as i64, plan.expires, signature],
        )?)
    }

    /// Noch einmal hinzugefügt, aber die Lampe benutzt weiter ihren alten
    /// Schlüssel: Der Code wird nicht mehr gebraucht.
    pub fn forget_lamp_code(&self, id: i64) -> Result<()> {
        self.writable()?;
        self.changed(self.conn.execute(
            "UPDATE lamps SET code = NULL, new_key = NULL WHERE id = ?1",
            [id],
        )?)
    }

    /// „Entfernen“: Eine gekoppelte Lampe bleibt vorgemerkt, bis sie selbst alles
    /// vergessen hat ([`Self::drop_lamp`]); eine nie gekoppelte ist gleich weg.
    pub fn remove_lamp(&self, id: i64) -> Result<()> {
        self.writable()?;
        let l = self.lamp(id)?;
        if l.key.is_none() && l.new_key.is_none() {
            return self.drop_lamp(id);
        }
        self.changed(self.conn.execute(
            "UPDATE lamps SET removed = 1, code = NULL, plan = NULL, settings = '{}',
                manual = NULL, no_own = NULL, signature = '', confirmed = 0, confirmed_expires = NULL,
                confirmed_signature = '' WHERE id = ?1",
            [id],
        )?)
    }

    pub fn drop_lamp(&self, id: i64) -> Result<()> {
        self.writable()?;
        self.changed(self.conn.execute("DELETE FROM lamps WHERE id = ?1", [id])?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lamp;
    use crate::schema;
    use cassetto_light::plan::{Kind, Step};

    fn code(n: u8) -> Code {
        Code::new([n; 15])
    }

    #[test]
    fn without_a_lamp_the_database_stays_as_it_was() {
        let lib = Library::open_in_memory().unwrap();
        assert!(lib.lamps().unwrap().is_empty());
        assert_eq!(lib.lamp_by_code("x").unwrap(), None);
        assert!(!lib.has_lamps().unwrap());
        lib.add_lamp(&code(1), "Kinderzimmer", 5).unwrap();
        assert!(lib.has_lamps().unwrap());
        // auch dann keine neue Nummer: Ältere Versionen schreiben weiter
        assert_eq!(
            schema::user_version(lib.connection()).unwrap(),
            schema::VERSION
        );
        assert_eq!(schema::VERSION, 4);
    }

    #[test]
    fn pairing_twice_keeps_settings_and_old_key_until_confirmed() {
        let lib = Library::open_in_memory().unwrap();
        let id = lib.add_lamp(&code(1), "Lina", 5).unwrap();
        assert_ne!(id, lib.add_lamp(&code(2), "Bad", 6).unwrap());
        let none = lib.confirm_lamp_key(77, &Key([1; 32]));
        assert!(matches!(none, Err(Error::NotFound)));
        lib.offer_lamp_key(id, &Key([1; 32])).unwrap();
        assert_eq!(lib.lamp(id).unwrap().key, None);
        lib.confirm_lamp_key(id, &Key([1; 32])).unwrap();
        let settings = LampSettings {
            red: false,
            ..LampSettings::default()
        };
        let l = StoredLamp {
            settings: settings.clone(),
            manual: Some(Manual {
                on: true,
                at: 900,
                kind: Kind::Off,
                until: Some(950),
            }),
            no_own: Date::parse("2026-12-25"),
            ..lib.lamp(id).unwrap()
        };
        lib.save_lamp(&l).unwrap();
        assert_eq!(lib.lamp(id).unwrap(), l);
        let p = lamp::plan(7, 1000, vec![Step::dark(0, Kind::Off)]);
        lib.save_lamp_plan(id, &p, "a").unwrap();
        lib.confirm_lamp_plan(id, &p, "a").unwrap();
        let l = lib.lamp(id).unwrap();
        assert_eq!((l.key.clone(), l.code), (Some(Key([1; 32])), None));
        assert_eq!((l.revision, l.confirmed), (7, 7));
        assert_eq!(l.plan, Some(p));
        // noch einmal gekoppelt
        assert_eq!(lib.add_lamp(&code(1), "Lina oben", 9).unwrap(), id);
        lib.offer_lamp_key(id, &Key([2; 32])).unwrap();
        let l = lib.lamp(id).unwrap();
        assert_eq!((l.key, l.revision), (Some(Key([1; 32])), 7));
        assert_eq!((l.name.as_str(), l.settings), ("Lina oben", settings));
        lib.confirm_lamp_key(id, &Key([2; 32])).unwrap();
        let l = lib.lamp(id).unwrap();
        assert_eq!((l.key, l.new_key, l.code), (Some(Key([2; 32])), None, None));
        assert_eq!((l.revision, l.confirmed, l.plan), (0, 0, None));
    }

    #[test]
    fn removed_lamps_wait_until_they_know() {
        let lib = Library::open_in_memory().unwrap();
        let id = lib.add_lamp(&code(1), "Lina", 5).unwrap();
        lib.remove_lamp(id).unwrap();
        assert_eq!(lib.lamp_by_code(&code(1).lamp()).unwrap(), None);
        let id = lib.add_lamp(&code(1), "Lina", 5).unwrap();
        lib.offer_lamp_key(id, &Key([1; 32])).unwrap();
        lib.confirm_lamp_key(id, &Key([1; 32])).unwrap();
        let p = lamp::plan(7, 1000, vec![Step::dark(0, Kind::Off)]);
        lib.save_lamp_plan(id, &p, "a").unwrap();
        lib.confirm_lamp_plan(id, &p, "a").unwrap();
        lib.remove_lamp(id).unwrap();
        assert!(lib.lamps().unwrap().is_empty());
        assert!(matches!(lib.lamp(id), Err(Error::NotFound)));
        let l = lib.lamp_by_code(&code(1).lamp()).unwrap().unwrap();
        assert!(l.removed && l.key.is_some());
        // vorher neu gekoppelt: wieder da
        lib.add_lamp(&code(1), "Lina", 6).unwrap();
        assert_eq!(lib.lamps().unwrap().len(), 1);
        let l = lib.lamp(id).unwrap();
        assert_eq!((l.confirmed, l.confirmed_expires), (0, None));
        assert_eq!((l.confirmed_signature.as_str(), l.plan), ("", None));
        assert_eq!(l.revision, 7, "Nummern nie zweimal");
        lib.drop_lamp(id).unwrap();
        assert!(matches!(lib.drop_lamp(id), Err(Error::NotFound)));
    }
}
