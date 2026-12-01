//! sqlite persistence. revisions are append-only: nothing ever updates a
//! lockfile once written, so "r3" means the same mods forever. only a
//! revision's verification verdict is filled in after the fact.

use std::path::Path;
use std::sync::{Arc, Mutex};

use anyhow::Context;
use rusqlite::{params, Connection, OptionalExtension};

use crate::model::{now, Lockfile, Pack, Revision, Server, Verification};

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
        Ok(Database { connection: Arc::new(Mutex::new(connection)) })
    }

    #[cfg(test)]
    pub fn in_memory() -> Self {
        let connection = Connection::open_in_memory().expect("in-memory sqlite opens");
        connection.execute_batch("PRAGMA foreign_keys = ON;").expect("pragma");
        connection.execute_batch(SCHEMA).expect("schema");
        Database { connection: Arc::new(Mutex::new(connection)) }
    }

    fn with<T>(&self, work: impl FnOnce(&Connection) -> rusqlite::Result<T>) -> rusqlite::Result<T> {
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
        let rows: Vec<(String, String, String, String)> = self.with(|c| {
            let mut statement =
                c.prepare("SELECT id, name, description, created_at FROM packs ORDER BY created_at DESC")?;
            let rows = statement
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(rows)
        })?;
        rows.into_iter()
            .map(|(id, name, description, created_at)| {
                let latest = self.latest_revision(&id)?;
                Ok(Pack {
                    latest_revision: latest.as_ref().map(|revision| revision.number).unwrap_or(0),
                    latest: latest.map(|revision| revision.summary()),
                    id,
                    name,
                    description,
                    created_at,
                })
            })
            .collect()
    }

    pub fn get_pack(&self, id: &str) -> rusqlite::Result<Option<Pack>> {
        Ok(self.list_packs()?.into_iter().find(|pack| pack.id == id))
    }

    /// appends the next revision number and returns it
    pub fn append_revision(&self, pack_id: &str, message: &str, lockfile: &Lockfile) -> rusqlite::Result<i64> {
        let lockfile_json = serde_json::to_string(lockfile).expect("lockfile serializes");
        self.with(|c| {
            let next: i64 = c.query_row(
                "SELECT COALESCE(MAX(number), 0) + 1 FROM revisions WHERE pack_id = ?1",
                params![pack_id],
                |row| row.get(0),
            )?;
            c.execute(
                "INSERT INTO revisions (pack_id, number, message, created_at, lockfile) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![pack_id, next, message, now(), lockfile_json],
            )?;
            Ok(next)
        })
    }

    pub fn revisions(&self, pack_id: &str) -> rusqlite::Result<Vec<Revision>> {
        self.with(|c| {
            let mut statement = c.prepare(
                "SELECT pack_id, number, message, created_at, lockfile, verification
                 FROM revisions WHERE pack_id = ?1 ORDER BY number DESC",
            )?;
            let rows = statement.query_map(params![pack_id], revision_from_row)?.collect();
            rows
        })
    }

    pub fn revision(&self, pack_id: &str, number: i64) -> rusqlite::Result<Option<Revision>> {
        self.with(|c| {
            c.query_row(
                "SELECT pack_id, number, message, created_at, lockfile, verification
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

    /// configs and scripts an imported pack shipped; every export of the pack includes them
    pub fn set_overrides(&self, pack_id: &str, zip: &[u8]) -> rusqlite::Result<()> {
        self.with(|c| {
            c.execute(
                "INSERT INTO pack_overrides (pack_id, zip) VALUES (?1, ?2) ON CONFLICT(pack_id) DO UPDATE SET zip = ?2",
                params![pack_id, zip],
            )
            .map(|_| ())
        })
    }

    pub fn overrides(&self, pack_id: &str) -> rusqlite::Result<Option<Vec<u8>>> {
        self.with(|c| {
            c.query_row("SELECT zip FROM pack_overrides WHERE pack_id = ?1", params![pack_id], |row| row.get(0))
                .optional()
        })
    }

    // ---- servers ----

    pub fn insert_server(&self, server: &Server) -> rusqlite::Result<()> {
        self.with(|c| {
            c.execute(
                "INSERT INTO servers (id, name, pack_id, revision, game_version, loader, port, memory, created_at, ephemeral)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    server.id,
                    server.name,
                    server.pack_id,
                    server.revision,
                    server.game_version,
                    serde_json::to_value(server.loader).expect("loader").as_str().unwrap_or("vanilla"),
                    server.port,
                    server.memory,
                    server.created_at,
                    server.ephemeral,
                ],
            )
            .map(|_| ())
        })
    }

    pub fn list_servers(&self) -> rusqlite::Result<Vec<Server>> {
        self.with(|c| {
            let mut statement = c.prepare(
                "SELECT id, name, pack_id, revision, game_version, loader, port, memory, created_at, ephemeral
                 FROM servers ORDER BY created_at DESC",
            )?;
            let rows = statement.query_map([], server_from_row)?.collect();
            rows
        })
    }

    pub fn get_server(&self, id: &str) -> rusqlite::Result<Option<Server>> {
        Ok(self.list_servers()?.into_iter().find(|server| server.id == id))
    }

    pub fn delete_server(&self, id: &str) -> rusqlite::Result<usize> {
        self.with(|c| c.execute("DELETE FROM servers WHERE id = ?1", params![id]))
    }

    pub fn used_ports(&self) -> rusqlite::Result<Vec<u16>> {
        Ok(self.list_servers()?.into_iter().map(|server| server.port).collect())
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
    })
}

fn server_from_row(row: &rusqlite::Row) -> rusqlite::Result<Server> {
    let loader: String = row.get(5)?;
    Ok(Server {
        id: row.get(0)?,
        name: row.get(1)?,
        pack_id: row.get(2)?,
        revision: row.get(3)?,
        game_version: row.get(4)?,
        loader: serde_json::from_value(serde_json::Value::String(loader)).map_err(json_error)?,
        port: row.get(6)?,
        memory: row.get(7)?,
        created_at: row.get(8)?,
        ephemeral: row.get(9)?,
    })
}

fn json_error(error: serde_json::Error) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(error))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Loader;

    fn lockfile(game_version: &str) -> Lockfile {
        Lockfile { game_version: game_version.into(), loader: Loader::Fabric, loader_version: Some("0.16".into()), mods: vec![] }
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
}
