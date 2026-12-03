//! sqlite persistence for hosted servers, the config edit history, and the
//! response cache that keeps modrinth pages loading when modrinth is slow.

use rusqlite::{params, OptionalExtension};
use serde::Serialize;

use crate::db::{json_error, Database};
use crate::model::{now, Server};

const SERVER_COLUMNS: &str = "id, name, pack_id, revision, game_version, loader, port, memory, created_at, ephemeral,
     java_tag, autofix, backup_interval_hours, rcon_password, preview_of, sleep_after_minutes, asleep, wake_seconds";

/// one saved change to a server's config file, kept so any edit can be undone
#[derive(Clone, Debug, Serialize)]
pub struct ConfigEdit {
    pub id: i64,
    pub path: String,
    pub before: Option<String>,
    pub after: String,
    pub edited_at: String,
}

impl Database {
    pub fn insert_server(&self, server: &Server) -> rusqlite::Result<()> {
        self.with(|c| {
            c.execute(
                &format!("INSERT INTO servers ({SERVER_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)"),
                params![
                    server.id,
                    server.name,
                    server.pack_id,
                    server.revision,
                    server.game_version,
                    loader_text(server),
                    server.port,
                    server.memory,
                    server.created_at,
                    server.ephemeral,
                    server.java_tag,
                    server.autofix,
                    server.backup_interval_hours,
                    server.rcon_password,
                    server.preview_of,
                    server.sleep_after_minutes,
                    server.asleep,
                    server.wake_seconds,
                ],
            )
            .map(|_| ())
        })
    }

    /// write every field a server can change after creation (everything but id and created_at)
    pub fn update_server(&self, server: &Server) -> rusqlite::Result<()> {
        self.with(|c| {
            c.execute(
                "UPDATE servers SET name = ?2, pack_id = ?3, revision = ?4, game_version = ?5, loader = ?6, port = ?7,
                 memory = ?8, java_tag = ?9, autofix = ?10, backup_interval_hours = ?11, rcon_password = ?12,
                 sleep_after_minutes = ?13, asleep = ?14, wake_seconds = ?15
                 WHERE id = ?1",
                params![
                    server.id,
                    server.name,
                    server.pack_id,
                    server.revision,
                    server.game_version,
                    loader_text(server),
                    server.port,
                    server.memory,
                    server.java_tag,
                    server.autofix,
                    server.backup_interval_hours,
                    server.rcon_password,
                    server.sleep_after_minutes,
                    server.asleep,
                    server.wake_seconds,
                ],
            )
            .map(|_| ())
        })
    }

    pub fn list_servers(&self) -> rusqlite::Result<Vec<Server>> {
        self.with(|c| {
            let mut statement = c.prepare(&format!("SELECT {SERVER_COLUMNS} FROM servers ORDER BY created_at DESC"))?;
            let rows = statement.query_map([], server_from_row)?.collect();
            rows
        })
    }

    pub fn get_server(&self, id: &str) -> rusqlite::Result<Option<Server>> {
        self.with(|c| {
            c.query_row(&format!("SELECT {SERVER_COLUMNS} FROM servers WHERE id = ?1"), params![id], server_from_row)
                .optional()
        })
    }

    pub fn delete_server(&self, id: &str) -> rusqlite::Result<usize> {
        self.with(|c| c.execute("DELETE FROM servers WHERE id = ?1", params![id]))
    }

    pub fn used_ports(&self) -> rusqlite::Result<Vec<u16>> {
        Ok(self.list_servers()?.into_iter().map(|server| server.port).collect())
    }

    // ---- config edit history ----

    pub fn record_config_edit(&self, server_id: &str, path: &str, before: Option<&str>, after: &str) -> rusqlite::Result<()> {
        self.with(|c| {
            c.execute(
                "INSERT INTO config_edits (server_id, path, before, after, edited_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![server_id, path, before, after, now()],
            )
            .map(|_| ())
        })
    }

    pub fn config_edits(&self, server_id: &str, path: &str) -> rusqlite::Result<Vec<ConfigEdit>> {
        self.with(|c| {
            let mut statement = c.prepare(
                "SELECT id, path, before, after, edited_at FROM config_edits
                 WHERE server_id = ?1 AND path = ?2 ORDER BY id DESC LIMIT 50",
            )?;
            let rows = statement
                .query_map(params![server_id, path], |row| {
                    Ok(ConfigEdit { id: row.get(0)?, path: row.get(1)?, before: row.get(2)?, after: row.get(3)?, edited_at: row.get(4)? })
                })?
                .collect();
            rows
        })
    }

    // ---- response cache ----

    /// a cached body and its age in seconds
    pub fn cache_get(&self, key: &str) -> rusqlite::Result<Option<(String, i64)>> {
        self.with(|c| {
            c.query_row("SELECT body, fetched_at FROM http_cache WHERE key = ?1", params![key], |row| {
                let fetched_at: i64 = row.get(1)?;
                Ok((row.get(0)?, chrono::Utc::now().timestamp() - fetched_at))
            })
            .optional()
        })
    }

    pub fn cache_put(&self, key: &str, body: &str) -> rusqlite::Result<()> {
        self.with(|c| {
            c.execute(
                "INSERT INTO http_cache (key, fetched_at, body) VALUES (?1, ?2, ?3)
                 ON CONFLICT(key) DO UPDATE SET fetched_at = ?2, body = ?3",
                params![key, chrono::Utc::now().timestamp(), body],
            )
            .map(|_| ())
        })
    }
}

fn loader_text(server: &Server) -> String {
    serde_json::to_value(server.loader).expect("loader").as_str().unwrap_or("vanilla").to_string()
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
        java_tag: row.get(10)?,
        autofix: row.get(11)?,
        backup_interval_hours: row.get(12)?,
        rcon_password: row.get(13)?,
        preview_of: row.get(14)?,
        sleep_after_minutes: row.get(15)?,
        asleep: row.get(16)?,
        wake_seconds: row.get(17)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Loader;

    #[test]
    fn servers_round_trip_with_their_settings() {
        let database = Database::in_memory();
        let mut server = Server::hosted("s".into(), "1.21.1".into(), Loader::Fabric, 25565, "3G".into());
        database.insert_server(&server).unwrap();
        server.memory = "6G".into();
        server.java_tag = Some("java17".into());
        server.autofix = false;
        database.update_server(&server).unwrap();
        let stored = database.get_server(&server.id).unwrap().unwrap();
        assert_eq!(stored.memory, "6G");
        assert_eq!(stored.java_tag.as_deref(), Some("java17"));
        assert!(!stored.autofix);
        assert_eq!(stored.rcon_password, server.rcon_password);
    }

    #[test]
    fn the_cache_returns_what_was_stored() {
        let database = Database::in_memory();
        assert!(database.cache_get("k").unwrap().is_none());
        database.cache_put("k", "{}").unwrap();
        let (body, age) = database.cache_get("k").unwrap().unwrap();
        assert_eq!(body, "{}");
        assert!(age < 5);
    }
}
