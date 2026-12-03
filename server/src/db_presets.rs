//! sqlite persistence for settings presets, and the one question presets ask
//! of the config edit history: which files did someone edit by hand.

use rusqlite::{params, OptionalExtension};

use crate::db::{json_error, Database};
use crate::model::{now, short_id};
use crate::presets::{Preset, PresetBody};

pub const TABLES: &str = "
CREATE TABLE IF NOT EXISTS presets (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    created_at TEXT NOT NULL,
    source_server TEXT,
    body TEXT NOT NULL
);
";

fn preset_from_row(row: &rusqlite::Row) -> rusqlite::Result<Preset> {
    let body: String = row.get(4)?;
    Ok(Preset {
        id: row.get(0)?,
        name: row.get(1)?,
        created_at: row.get(2)?,
        source_server: row.get(3)?,
        body: serde_json::from_str::<PresetBody>(&body).map_err(json_error)?,
    })
}

impl Database {
    pub fn insert_preset(&self, name: &str, source_server: Option<&str>, body: &PresetBody) -> rusqlite::Result<Preset> {
        let preset = Preset { id: short_id(), name: name.to_string(), created_at: now(), source_server: source_server.map(String::from), body: body.clone() };
        let text = serde_json::to_string(body).map_err(json_error)?;
        self.with(|c| {
            c.execute(
                "INSERT INTO presets (id, name, created_at, source_server, body) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![preset.id, preset.name, preset.created_at, preset.source_server, text],
            )
        })?;
        Ok(preset)
    }

    pub fn presets(&self) -> rusqlite::Result<Vec<Preset>> {
        self.with(|c| {
            let mut statement = c.prepare("SELECT id, name, created_at, source_server, body FROM presets ORDER BY created_at DESC")?;
            let rows = statement.query_map([], preset_from_row)?;
            rows.collect()
        })
    }

    pub fn preset(&self, id: &str) -> rusqlite::Result<Option<Preset>> {
        self.with(|c| {
            c.query_row("SELECT id, name, created_at, source_server, body FROM presets WHERE id = ?1", params![id], preset_from_row).optional()
        })
    }

    pub fn delete_preset(&self, id: &str) -> rusqlite::Result<bool> {
        self.with(|c| c.execute("DELETE FROM presets WHERE id = ?1", params![id]).map(|count| count > 0))
    }

    /// every config file someone saved through fadedcraft for this server, oldest edit first
    pub fn edited_config_paths(&self, server_id: &str) -> rusqlite::Result<Vec<String>> {
        self.with(|c| {
            let mut statement = c.prepare("SELECT path FROM config_edits WHERE server_id = ?1 GROUP BY path ORDER BY MIN(id)")?;
            let rows = statement.query_map(params![server_id], |row| row.get(0))?;
            rows.collect()
        })
    }
}
