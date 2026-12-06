//! config key changes made while a server runs wait for its next start.
//!
//! some mods keep their settings in memory and write them back to their
//! config file when the server shuts down: on Aged (12-05) Distant Horizons
//! put its old generation distance back over a change made while it ran, so
//! the restart meant to apply the change undid it. so a key change to a
//! running server is queued here and written by `hosting::launch` just before
//! the container starts, which is always after the stop and after any mod
//! wrote its settings. a stopped server's file is written at once, as before.

use chrono::Utc;
use rusqlite::params;

use crate::db::Database;

pub const TABLES: &str = "
CREATE TABLE IF NOT EXISTS pending_config_keys (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    server_id TEXT NOT NULL,
    path TEXT NOT NULL,
    changes TEXT NOT NULL,
    queued_at TEXT NOT NULL
);
";

/// remember a key change to write at the server's next start
pub fn queue(database: &Database, server_id: &str, path: &str, changes: &[(String, String)]) -> rusqlite::Result<()> {
    let changes = serde_json::to_string(changes).expect("pairs of strings serialize");
    database.with(|c| {
        c.execute("INSERT INTO pending_config_keys (server_id, path, changes, queued_at) VALUES (?1, ?2, ?3, ?4)", params![server_id, path, changes, Utc::now().to_rfc3339()])
            .map(|_| ())
    })
}

/// one queued change: its row id, the file, and [key, value] pairs
type Queued = (i64, String, Vec<(String, String)>);

/// the queued changes for a server, oldest first
pub fn queued(database: &Database, server_id: &str) -> Vec<Queued> {
    database
        .with(|c| {
            let mut statement = c.prepare("SELECT id, path, changes FROM pending_config_keys WHERE server_id = ?1 ORDER BY id")?;
            let rows = statement.query_map(params![server_id], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?)))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })
        .unwrap_or_default()
        .into_iter()
        .map(|(id, path, changes)| (id, path, serde_json::from_str(&changes).unwrap_or_default()))
        .collect()
}

/// write every queued change into the stopped server's files, with undo history; returns one line per change for the console
pub fn write_queued(database: &Database, server_id: &str, data_directory: &std::path::Path) -> Vec<String> {
    queued(database, server_id)
        .into_iter()
        .map(|(id, path, changes)| {
            let written = crate::files::read(data_directory, &path)
                .map_err(|error| error.to_string())
                .and_then(|text| crate::config_keys::set(&text, &changes))
                .and_then(|changed| {
                    let before = crate::files::write(data_directory, &path, &changed).map_err(|error| error.to_string())?;
                    database.record_config_edit(server_id, &path, before.as_deref(), &changed).map_err(|error| error.to_string())
                });
            // written or not, it leaves the queue: a change that no longer fits the file is reported once, not retried forever
            let _ = database.with(|c| c.execute("DELETE FROM pending_config_keys WHERE id = ?1", params![id]));
            let keys = changes.iter().map(|(key, value)| format!("{key} = {value}")).collect::<Vec<_>>().join(", ");
            match written {
                Ok(()) => format!("[fadedcraft] wrote the queued settings into {path}: {keys}"),
                Err(reason) => format!("[fadedcraft] could not write the queued settings into {path} ({keys}): {reason}"),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_queued_change_lands_after_the_mod_rewrote_its_file() {
        let directory = tempfile::tempdir().unwrap();
        let database = Database::open(&directory.path().join("test.sqlite3")).unwrap();
        let config = directory.path().join("config");
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(config.join("DistantHorizons.toml"), "[server]\nmaxGenerationRequestDistance = 4096\n").unwrap();
        queue(&database, "s1", "config/DistantHorizons.toml", &[("maxGenerationRequestDistance".into(), "1024".into())]).unwrap();
        // the mod writes its in-memory settings back on shutdown, after the change was asked for
        std::fs::write(config.join("DistantHorizons.toml"), "[server]\nmaxGenerationRequestDistance = 4096\nthreadRunTimeRatio = \"1.0\"\n").unwrap();
        let lines = write_queued(&database, "s1", directory.path());
        assert_eq!(lines.len(), 1);
        assert!(lines[0].contains("wrote the queued settings"), "{}", lines[0]);
        let text = std::fs::read_to_string(config.join("DistantHorizons.toml")).unwrap();
        assert!(text.contains("maxGenerationRequestDistance = 1024") && text.contains("threadRunTimeRatio"), "{text}");
        assert!(queued(&database, "s1").is_empty(), "written once, then gone");
        assert_eq!(database.edited_config_paths("s1").unwrap(), vec!["config/DistantHorizons.toml".to_string()], "kept from the pack's overrides like any edit");
    }
}
