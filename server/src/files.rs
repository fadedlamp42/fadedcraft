//! editing a server's config files from the browser: which files are
//! editable, reading them, and saving only what parses.
//!
//! "only what parses" means: a .json or .toml file that was valid before an
//! edit must still be valid after it, and server.properties edits pass the
//! same checks as the settings form. a file that was already unparseable
//! (some mods write json with comments) is saved as typed. every save is
//! recorded with its previous text, so any edit can be undone.

use std::path::{Component, Path, PathBuf};

use serde::Serialize;

use crate::error::{AppError, AppResult};
use crate::properties::{invalid, PropertiesFile, MANAGED_KEYS};

const EDITABLE_ROOT_FILES: &[&str] = &["server.properties", "ops.json", "whitelist.json", "banned-players.json", "banned-ips.json"];
const EDITABLE_DIRECTORIES: &[&str] = &["config", "defaultconfigs", "kubejs"];
const EDITABLE_EXTENSIONS: &[&str] = &["toml", "json", "json5", "jsonc", "properties", "cfg", "conf", "yml", "yaml", "txt", "snbt", "js", "ini"];
const MAX_SIZE: u64 = 1024 * 1024;
const MAX_DEPTH: usize = 6;

#[derive(Clone, Debug, Serialize)]
pub struct EditableFile {
    pub path: String,
    pub size: u64,
    pub modified: Option<String>,
}

fn editable_extension(path: &Path) -> bool {
    path.extension().and_then(|extension| extension.to_str()).map(|extension| EDITABLE_EXTENSIONS.contains(&extension.to_lowercase().as_str())).unwrap_or(false)
}

/// the server-relative path, checked to stay inside the editable places
pub fn checked_path(data_directory: &Path, relative: &str) -> AppResult<PathBuf> {
    let relative_path = Path::new(relative);
    let clean = relative_path.components().all(|component| matches!(component, Component::Normal(_)));
    let allowed_place = EDITABLE_ROOT_FILES.contains(&relative)
        || relative_path.components().next().map(|first| EDITABLE_DIRECTORIES.iter().any(|directory| first.as_os_str() == *directory)).unwrap_or(false)
        || relative.starts_with("world/serverconfig/");
    if !clean || !allowed_place || !editable_extension(relative_path) {
        return Err(AppError::BadRequest(format!("{relative} is not an editable config file")));
    }
    Ok(data_directory.join(relative_path))
}

pub fn list(data_directory: &Path) -> Vec<EditableFile> {
    let mut found = Vec::new();
    for file in EDITABLE_ROOT_FILES {
        push_if_editable(data_directory, &data_directory.join(file), &mut found);
    }
    let mut roots: Vec<PathBuf> = EDITABLE_DIRECTORIES.iter().map(|directory| data_directory.join(directory)).collect();
    roots.push(data_directory.join("world/serverconfig"));
    for root in roots {
        walk(data_directory, &root, 0, &mut found);
    }
    found
}

fn walk(data_directory: &Path, directory: &Path, depth: usize, found: &mut Vec<EditableFile>) {
    if depth > MAX_DEPTH {
        return;
    }
    let mut entries: Vec<PathBuf> = std::fs::read_dir(directory).into_iter().flatten().flatten().map(|entry| entry.path()).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            walk(data_directory, &path, depth + 1, found);
        }
        if path.is_file() {
            push_if_editable(data_directory, &path, found);
        }
    }
}

fn push_if_editable(data_directory: &Path, path: &Path, found: &mut Vec<EditableFile>) {
    let Ok(meta) = std::fs::metadata(path) else { return };
    if !meta.is_file() || meta.len() > MAX_SIZE || !editable_extension(path) {
        return;
    }
    let Ok(relative) = path.strip_prefix(data_directory) else { return };
    found.push(EditableFile {
        path: relative.to_string_lossy().replace('\\', "/"),
        size: meta.len(),
        modified: meta.modified().ok().map(|time| chrono::DateTime::<chrono::Utc>::from(time).to_rfc3339()),
    });
}

pub fn read(data_directory: &Path, relative: &str) -> AppResult<String> {
    let path = checked_path(data_directory, relative)?;
    let meta = std::fs::metadata(&path).map_err(|_| AppError::NotFound(format!("{relative} does not exist")))?;
    if meta.len() > MAX_SIZE {
        return Err(AppError::BadRequest(format!("{relative} is too large to edit here")));
    }
    std::fs::read_to_string(&path).map_err(|_| AppError::BadRequest(format!("{relative} is not a text file")))
}

/// why `after` cannot be saved over `before`, or None when it can
pub fn refuse(relative: &str, before: Option<&str>, after: &str) -> Option<String> {
    let extension = Path::new(relative).extension().and_then(|extension| extension.to_str()).unwrap_or("").to_lowercase();
    if relative == "server.properties" {
        let old = PropertiesFile::parse(before.unwrap_or(""));
        let problems: Vec<String> = PropertiesFile::parse(after)
            .entries()
            .into_iter()
            .filter(|(key, value)| !MANAGED_KEYS.contains(&key.as_str()) || old.get(key).as_deref() != Some(value.as_str()))
            .filter_map(|(key, value)| invalid(&key, &value))
            .collect();
        return (!problems.is_empty()).then(|| problems.join("; "));
    }
    let parses = |text: &str| -> Result<(), String> {
        match extension.as_str() {
            "json" => serde_json::from_str::<serde_json::Value>(text).map(|_| ()).map_err(|error| format!("this is not valid JSON any more: {error}")),
            "toml" => text.parse::<toml::Table>().map(|_| ()).map_err(|error| format!("this is not valid TOML any more: {}", error.message())),
            _ => Ok(()),
        }
    };
    let was_valid = before.map(|text| parses(text).is_ok()).unwrap_or(true);
    if was_valid {
        return parses(after).err();
    }
    None
}

/// save a config file (atomically); returns the previous text for the history
pub fn write(data_directory: &Path, relative: &str, content: &str) -> AppResult<Option<String>> {
    let path = checked_path(data_directory, relative)?;
    let before = std::fs::read_to_string(&path).ok();
    if let Some(reason) = refuse(relative, before.as_deref(), content) {
        return Err(AppError::BadRequest(reason));
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| AppError::Internal(error.into()))?;
    }
    let partial = path.with_extension("fadedcraft-partial");
    std::fs::write(&partial, content).and_then(|_| std::fs::rename(&partial, &path)).map_err(|error| AppError::Internal(error.into()))?;
    Ok(before)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_config_places_are_reachable() {
        let root = Path::new("/data");
        assert!(checked_path(root, "config/sodium-options.json").is_ok());
        assert!(checked_path(root, "server.properties").is_ok());
        assert!(checked_path(root, "world/serverconfig/create-server.toml").is_ok());
        assert!(checked_path(root, "../etc/passwd").is_err());
        assert!(checked_path(root, "config/../../secret.toml").is_err());
        assert!(checked_path(root, "mods/sodium.jar").is_err());
        assert!(checked_path(root, "config/tool.exe").is_err());
        assert!(checked_path(root, "/config/x.toml").is_err());
    }

    #[test]
    fn a_valid_file_cannot_be_saved_broken_but_an_already_broken_one_can_be_edited() {
        assert!(refuse("config/a.json", Some("{\"a\": 1}"), "{\"a\": 1,").is_some());
        assert!(refuse("config/a.json", Some("{\"a\": 1}"), "{\"a\": 2}").is_none());
        assert!(refuse("config/a.json", Some("// comment\n{}"), "// comment\n{\"b\": 1}").is_none());
        assert!(refuse("config/a.toml", Some("x = 1"), "x = ").is_some());
        assert!(refuse("config/a.toml", None, "x = 2").is_none());
    }

    #[test]
    fn raw_server_properties_edits_get_the_form_checks() {
        let before = "rcon.password=abc\nview-distance=10\n";
        assert!(refuse("server.properties", Some(before), "rcon.password=abc\nview-distance=12\n").is_none());
        assert!(refuse("server.properties", Some(before), "rcon.password=abc\nview-distance=99\n").is_some());
        assert!(refuse("server.properties", Some(before), "rcon.password=changed\nview-distance=10\n").is_some());
    }
}
