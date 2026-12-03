//! settings presets: the reusable part of how a server is set up, saved
//! under a name and applied to new servers (or a fork) in one step.
//!
//! a preset holds three things a person chose, never things fadedcraft
//! picks per server:
//! - fadedcraft settings: memory, java, autofix, backups, sleep
//! - every server.properties value changed from minecraft's default, for
//!   the keys fadedcraft's settings form knows; managed keys (ports, rcon)
//!   and the motd fadedcraft wrote itself are left out
//! - the full text of every config file someone edited by hand (the edit
//!   history knows which), so a tuned mod config comes along
//!
//! world-shaping keys (seed, world type) are kept too; they only take
//! effect when the server generates a new world.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::AppResult;
use crate::model::Server;
use crate::properties::{apply_edits, PropertiesFile, MANAGED_KEYS, SCHEMA};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PresetSettings {
    pub memory: String,
    pub java_tag: Option<String>,
    pub autofix: bool,
    pub backup_interval_hours: u32,
    pub sleep_after_minutes: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PresetFile {
    pub path: String,
    pub content: String,
}

/// what a preset carries; stored as json, so new fields need serde defaults
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PresetBody {
    pub settings: PresetSettings,
    /// server.properties keys and their chosen values
    pub properties: Vec<(String, String)>,
    #[serde(default)]
    pub files: Vec<PresetFile>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Preset {
    pub id: String,
    pub name: String,
    pub created_at: String,
    /// the server it was saved from, if it still matters to someone reading it
    pub source_server: Option<String>,
    #[serde(flatten)]
    pub body: PresetBody,
}

/// the motd fadedcraft writes on first launch; not a choice anyone made
pub fn generated_motd(server_name: &str) -> String {
    format!("{server_name} (fadedcraft)")
}

/// the properties in `text` that differ from minecraft's defaults and are
/// worth carrying to another server
pub fn chosen_properties(text: &str, server_name: &str) -> Vec<(String, String)> {
    let file = PropertiesFile::parse(text);
    SCHEMA
        .iter()
        .filter(|setting| !MANAGED_KEYS.contains(&setting.key))
        .filter_map(|setting| file.get(setting.key).map(|value| (setting.key, value)))
        .filter(|(key, value)| SCHEMA.iter().any(|setting| setting.key == *key && setting.default != value))
        .filter(|(key, value)| !(*key == "motd" && *value == generated_motd(server_name)))
        .map(|(key, value)| (key.to_string(), value))
        .collect()
}

/// capture a server as a preset body. `edited_paths` comes from the config
/// edit history; server.properties is covered by `properties` already.
pub fn capture(server: &Server, data_directory: &Path, edited_paths: &[String]) -> PresetBody {
    let properties_text = std::fs::read_to_string(data_directory.join("server.properties")).unwrap_or_default();
    let files = edited_paths
        .iter()
        .filter(|path| path.as_str() != "server.properties")
        .filter_map(|path| crate::files::read(data_directory, path).ok().map(|content| PresetFile { path: path.clone(), content }))
        .collect();
    PresetBody {
        settings: PresetSettings {
            memory: server.memory.clone(),
            java_tag: server.java_tag.clone(),
            autofix: server.autofix,
            backup_interval_hours: server.backup_interval_hours,
            sleep_after_minutes: server.sleep_after_minutes,
        },
        properties: chosen_properties(&properties_text, &server.name),
        files,
    }
}

/// apply a preset to a server that is not running: its settings go on the
/// server row (the caller saves it), its properties and files into its
/// data directory. returns the config paths written, for the edit history.
pub fn apply(body: &PresetBody, server: &mut Server, data_directory: &Path) -> AppResult<Vec<(String, Option<String>, String)>> {
    server.memory = body.settings.memory.clone();
    server.java_tag = body.settings.java_tag.clone();
    server.autofix = body.settings.autofix;
    server.backup_interval_hours = body.settings.backup_interval_hours;
    server.sleep_after_minutes = body.settings.sleep_after_minutes;
    std::fs::create_dir_all(data_directory).map_err(|error| crate::error::AppError::Internal(error.into()))?;
    let mut written = Vec::new();
    if !body.properties.is_empty() {
        let path = data_directory.join("server.properties");
        let before = std::fs::read_to_string(&path).ok();
        let mut file = PropertiesFile::parse(before.as_deref().unwrap_or(""));
        apply_edits(&mut file, &body.properties)?;
        std::fs::write(&path, file.render()).map_err(|error| crate::error::AppError::Internal(error.into()))?;
        written.push(("server.properties".to_string(), before, file.render()));
    }
    for file in &body.files {
        let before = crate::files::write(data_directory, &file.path, &file.content)?;
        written.push((file.path.clone(), before, file.content.clone()));
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_choices_are_captured_not_defaults_ports_or_the_generated_motd() {
        // the aged r3 server's real edits: player limit and spawn protection
        let text = "motd=Aged r3 (fadedcraft)\nmax-players=2\nspawn-protection=0\nserver-port=25567\ndifficulty=easy\nenable-rcon=true\n";
        let chosen = chosen_properties(text, "Aged r3");
        assert_eq!(chosen, vec![("max-players".to_string(), "2".to_string()), ("spawn-protection".to_string(), "0".to_string())]);
    }

    #[test]
    fn a_motd_someone_wrote_is_kept() {
        let chosen = chosen_properties("motd=Aged with friends\n", "Aged r3");
        assert_eq!(chosen, vec![("motd".to_string(), "Aged with friends".to_string())]);
    }

    #[test]
    fn applying_writes_properties_and_files_and_settings() {
        let directory = std::env::temp_dir().join(format!("fadedcraft-preset-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        let body = PresetBody {
            settings: PresetSettings { memory: "6G".into(), java_tag: None, autofix: false, backup_interval_hours: 12, sleep_after_minutes: 45 },
            properties: vec![("max-players".into(), "2".into())],
            files: vec![PresetFile { path: "config/example.json".into(), content: "{\"a\": 1}".into() }],
        };
        let mut server = Server::hosted("Fork".into(), "1.20.1".into(), crate::model::Loader::Fabric, 25599, "3G".into());
        let written = apply(&body, &mut server, &directory).unwrap();
        assert_eq!(server.memory, "6G");
        assert!(!server.autofix);
        assert_eq!(server.sleep_after_minutes, 45);
        assert!(std::fs::read_to_string(directory.join("server.properties")).unwrap().contains("max-players=2"));
        assert_eq!(std::fs::read_to_string(directory.join("config/example.json")).unwrap(), "{\"a\": 1}");
        assert_eq!(written.len(), 2);
        let _ = std::fs::remove_dir_all(&directory);
    }
}
