//! sqlite persistence. revisions are append-only: nothing ever updates a
//! lockfile once written, so "r3" means the same mods forever. only a
//! revision's verification verdict is filled in after the fact.

use std::path::Path;
use std::sync::{Arc, Mutex};

use anyhow::Context;
use rusqlite::{params, Connection, OptionalExtension};

use crate::model::{now, Lockfile, Pack, Revision, RuntimeHints, Verification};

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS packs (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS revisions (
    pack_id TEXT NOT NULL REFERENCES packs(id) ON DELETE CASCADE,
    number INTEGER NOT NULL,
    message TEXT NOT NULL,
    created_at TEXT NOT NULL,
    lockfile TEXT NOT NULL,
    verification TEXT,
    PRIMARY KEY (pack_id, number)
);
CREATE TABLE IF NOT EXISTS pack_overrides (
    pack_id TEXT PRIMARY KEY REFERENCES packs(id) ON DELETE CASCADE,
    zip BLOB NOT NULL
);
CREATE TABLE IF NOT EXISTS servers (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    pack_id TEXT,
    revision INTEGER,
    game_version TEXT NOT NULL,
    loader TEXT NOT NULL,
    port INTEGER NOT NULL UNIQUE,
    memory TEXT NOT NULL,
    created_at TEXT NOT NULL,
    ephemeral INTEGER NOT NULL DEFAULT 0
);
";

/// columns and tables added after the first release, applied to older databases in place
const ADDED_COLUMNS: &[(&str, &str, &str)] = &[
    ("servers", "java_tag", "TEXT"),
    ("servers", "autofix", "INTEGER NOT NULL DEFAULT 1"),
    ("servers", "backup_interval_hours", "INTEGER NOT NULL DEFAULT 6"),
    ("servers", "rcon_password", "TEXT NOT NULL DEFAULT ''"),
    ("servers", "preview_of", "TEXT"),
    ("servers", "sleep_after_minutes", "INTEGER NOT NULL DEFAULT 30"),
    ("servers", "asleep", "INTEGER NOT NULL DEFAULT 0"),
    ("servers", "wake_seconds", "REAL"),
    ("packs", "hint_memory", "TEXT"),
    ("packs", "hint_java_tag", "TEXT"),
    ("fade_messages", "images", "TEXT"),
    ("revisions", "theme", "TEXT"),
];

const ADDED_TABLES: &str = "
CREATE TABLE IF NOT EXISTS http_cache (
    key TEXT PRIMARY KEY,
    fetched_at INTEGER NOT NULL,
    body TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS config_edits (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    server_id TEXT NOT NULL,
    path TEXT NOT NULL,
    before TEXT,
    after TEXT NOT NULL,
    edited_at TEXT NOT NULL
);
";

fn migrate(connection: &Connection) -> rusqlite::Result<()> {
    // tables first: a column added to a table that a fresh database has not created yet would fail
    connection.execute_batch(ADDED_TABLES)?;
    connection.execute_batch(crate::bundles::TABLES)?;
    connection.execute_batch(crate::db_presets::TABLES)?;
    connection.execute_batch(crate::db_overrides::TABLES)?;
    connection.execute_batch(crate::fade::TABLES)?;
    connection.execute_batch(crate::fade_history::TABLES)?;
    connection.execute_batch(crate::fade_threads::TABLES)?;
    connection.execute_batch(crate::fade_apply::TABLES)?;
    connection.execute_batch(crate::config_pending::TABLES)?;
    connection.execute_batch(crate::taste::TABLES)?;
    crate::taste::seed(connection)?;
    connection.execute_batch(crate::mod_reports::TABLES)?;
    connection.execute_batch(crate::mod_fit::TABLES)?;
    connection.execute_batch(crate::used_together::TABLES)?;
    for (table, column, definition) in ADDED_COLUMNS {
        let present: bool = connection
            .prepare(&format!("SELECT 1 FROM pragma_table_info('{table}') WHERE name = ?1"))?
            .exists(params![column])?;
        if !present {
            connection.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column} {definition}"))?;
        }
    }
    Ok(())
}

#[derive(Clone)]
pub struct Database {
    connection: Arc<Mutex<Connection>>,
}

impl Database {
    pub fn open(path: &Path) -> anyhow::Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).context("creating the data directory")?;
        }
        let connection = Connection::open(path).context("opening the sqlite database")?;
        connection.execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL;")?;
        connection.execute_batch(SCHEMA)?;
        migrate(&connection)?;
        Ok(Database { connection: Arc::new(Mutex::new(connection)) })
    }

    #[cfg(test)]
    pub fn in_memory() -> Self {
        let connection = Connection::open_in_memory().expect("in-memory sqlite opens");
        connection.execute_batch("PRAGMA foreign_keys = ON;").expect("pragma");
        connection.execute_batch(SCHEMA).expect("schema");
        migrate(&connection).expect("migrations");
        Database { connection: Arc::new(Mutex::new(connection)) }
    }

    pub(crate) fn with<T>(&self, work: impl FnOnce(&Connection) -> rusqlite::Result<T>) -> rusqlite::Result<T> {
        let connection = self.connection.lock().expect("database mutex is never poisoned by design");
        work(&connection)
    }

    // ---- packs and revisions ----

    pub fn create_pack(&self, id: &str, name: &str, description: &str) -> rusqlite::Result<()> {
        self.with(|c| {
            c.execute(
                "INSERT INTO packs (id, name, description, created_at) VALUES (?1, ?2, ?3, ?4)",
                params![id, name, description, now()],
            )
            .map(|_| ())
        })
    }

    pub fn delete_pack(&self, id: &str) -> rusqlite::Result<usize> {
        self.with(|c| c.execute("DELETE FROM packs WHERE id = ?1", params![id]))
    }

    pub fn list_packs(&self) -> rusqlite::Result<Vec<Pack>> {
        type PackRow = (String, String, String, String, Option<String>, Option<String>);
        let rows: Vec<PackRow> = self.with(|c| {
            let mut statement = c.prepare(
                "SELECT id, name, description, created_at, hint_memory, hint_java_tag FROM packs ORDER BY created_at DESC",
            )?;
            let rows = statement
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?)))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(rows)
        })?;
        rows.into_iter()
            .map(|(id, name, description, created_at, memory, java_tag)| {
                let latest = self.latest_revision(&id)?;
                Ok(Pack {
                    latest_revision: latest.as_ref().map(|revision| revision.number).unwrap_or(0),
                    latest: latest.map(|revision| revision.summary()),
                    id,
                    name,
                    description,
                    created_at,
                    hints: RuntimeHints { memory, java_tag },
                })
            })
            .collect()
    }

    pub fn set_hints(&self, pack_id: &str, hints: &RuntimeHints) -> rusqlite::Result<()> {
        self.with(|c| {
            c.execute(
                "UPDATE packs SET hint_memory = ?2, hint_java_tag = ?3 WHERE id = ?1",
                params![pack_id, hints.memory, hints.java_tag],
            )
            .map(|_| ())
        })
    }

    /// a pack's name and description; revisions keep their messages, and servers keep their own names
    pub fn rename_pack(&self, id: &str, name: &str, description: Option<&str>) -> rusqlite::Result<usize> {
        self.with(|c| match description {
            Some(description) => c.execute("UPDATE packs SET name = ?2, description = ?3 WHERE id = ?1", params![id, name, description]),
            None => c.execute("UPDATE packs SET name = ?2 WHERE id = ?1", params![id, name]),
        })
    }

    pub fn get_pack(&self, id: &str) -> rusqlite::Result<Option<Pack>> {
        Ok(self.list_packs()?.into_iter().find(|pack| pack.id == id))
    }

    /// appends the next revision number and returns it; the pack's theme carries forward like its overrides
    pub fn append_revision(&self, pack_id: &str, message: &str, lockfile: &Lockfile) -> rusqlite::Result<i64> {
        self.append_revision_with_theme(pack_id, message, lockfile, None)
    }

    /// a revision with a new theme (`Some`), or the previous revision's theme carried forward (`None`)
    pub fn append_revision_with_theme(&self, pack_id: &str, message: &str, lockfile: &Lockfile, theme: Option<&str>) -> rusqlite::Result<i64> {
        let lockfile_json = serde_json::to_string(lockfile).expect("lockfile serializes");
        self.with(|c| {
            let next: i64 = c.query_row(
                "SELECT COALESCE(MAX(number), 0) + 1 FROM revisions WHERE pack_id = ?1",
                params![pack_id],
                |row| row.get(0),
            )?;
            let carried: Option<String> = c
                .query_row("SELECT theme FROM revisions WHERE pack_id = ?1 ORDER BY number DESC LIMIT 1", params![pack_id], |row| row.get(0))
                .optional()?
                .flatten();
            let theme = theme.map(String::from).or(carried).filter(|theme| !theme.trim().is_empty());
            c.execute(
                "INSERT INTO revisions (pack_id, number, message, created_at, lockfile, theme) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![pack_id, next, message, now(), lockfile_json, theme],
            )?;
            Ok(next)
        })
    }

    pub fn revisions(&self, pack_id: &str) -> rusqlite::Result<Vec<Revision>> {
        self.with(|c| {
            let mut statement = c.prepare(
                "SELECT pack_id, number, message, created_at, lockfile, verification, theme
                 FROM revisions WHERE pack_id = ?1 ORDER BY number DESC",
            )?;
            let rows = statement.query_map(params![pack_id], revision_from_row)?.collect();
            rows
        })
    }

    pub fn revision(&self, pack_id: &str, number: i64) -> rusqlite::Result<Option<Revision>> {
        self.with(|c| {
            c.query_row(
                "SELECT pack_id, number, message, created_at, lockfile, verification, theme
                 FROM revisions WHERE pack_id = ?1 AND number = ?2",
                params![pack_id, number],
                revision_from_row,
            )
            .optional()
        })
    }

    pub fn latest_revision(&self, pack_id: &str) -> rusqlite::Result<Option<Revision>> {
        Ok(self.revisions(pack_id)?.into_iter().next())
    }

    pub fn set_verification(&self, pack_id: &str, number: i64, verification: &Verification) -> rusqlite::Result<()> {
        let json = serde_json::to_string(verification).expect("verification serializes");
        self.with(|c| {
            c.execute(
                "UPDATE revisions SET verification = ?3 WHERE pack_id = ?1 AND number = ?2",
                params![pack_id, number, json],
            )
            .map(|_| ())
        })
    }
}

fn revision_from_row(row: &rusqlite::Row) -> rusqlite::Result<Revision> {
    let lockfile_json: String = row.get(4)?;
    let verification_json: Option<String> = row.get(5)?;
    Ok(Revision {
        pack_id: row.get(0)?,
        number: row.get(1)?,
        message: row.get(2)?,
        created_at: row.get(3)?,
        lockfile: serde_json::from_str(&lockfile_json).map_err(json_error)?,
        verification: verification_json
            .map(|json| serde_json::from_str(&json))
            .transpose()
            .map_err(json_error)?,
        theme: row.get(6)?,
    })
}

pub(crate) fn json_error(error: serde_json::Error) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(error))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Loader;

    fn lockfile(game_version: &str) -> Lockfile {
        Lockfile { game_version: game_version.into(), loader: Loader::Fabric, loader_version: Some("0.16".into()), mods: vec![], extra_files: vec![] }
    }

    #[test]
    fn revisions_append_in_order_and_never_change() {
        let database = Database::in_memory();
        database.create_pack("p", "pack", "").unwrap();
        assert_eq!(database.append_revision("p", "first", &lockfile("1.20.1")).unwrap(), 1);
        assert_eq!(database.append_revision("p", "second", &lockfile("1.21.1")).unwrap(), 2);
        let revisions = database.revisions("p").unwrap();
        assert_eq!(revisions[0].number, 2, "newest first");
        assert_eq!(database.revision("p", 1).unwrap().unwrap().lockfile.game_version, "1.20.1");
        let packs = database.list_packs().unwrap();
        assert_eq!(packs[0].latest_revision, 2);
    }

    #[test]
    fn deleting_a_pack_deletes_its_revisions() {
        let database = Database::in_memory();
        database.create_pack("p", "pack", "").unwrap();
        database.append_revision("p", "first", &lockfile("1.20.1")).unwrap();
        database.delete_pack("p").unwrap();
        assert!(database.revisions("p").unwrap().is_empty());
    }

    #[test]
    fn a_theme_belongs_to_a_revision_and_carries_forward() {
        let database = Database::in_memory();
        database.create_pack("p", "Aged", "").unwrap();
        database.append_revision("p", "import", &lockfile("1.20.1")).unwrap();
        database.append_revision_with_theme("p", "Theme: cozy adventure", &lockfile("1.20.1"), Some("cozy adventure")).unwrap();
        database.append_revision("p", "add a mod", &lockfile("1.20.1")).unwrap();
        let themes: Vec<Option<String>> = database.revisions("p").unwrap().into_iter().rev().map(|revision| revision.theme).collect();
        assert_eq!(themes, vec![None, Some("cozy adventure".to_string()), Some("cozy adventure".to_string())]);
    }

    #[test]
    fn renaming_a_pack_keeps_its_revisions_and_description_unless_given() {
        let database = Database::in_memory();
        database.create_pack("p", "Aged 1.0.0_broken", "her export").unwrap();
        database.append_revision("p", "import", &lockfile("1.20.1")).unwrap();
        assert_eq!(database.rename_pack("p", "Aged", None).unwrap(), 1);
        let pack = database.get_pack("p").unwrap().unwrap();
        assert_eq!((pack.name.as_str(), pack.description.as_str(), pack.latest_revision), ("Aged", "her export", 1));
        database.rename_pack("p", "Aged", Some("our copy")).unwrap();
        assert_eq!(database.get_pack("p").unwrap().unwrap().description, "our copy");
        assert_eq!(database.rename_pack("missing", "x", None).unwrap(), 0);
    }
}
