//! adding files to a pack's overrides (configs, scripts, menu art) as a new
//! revision: the lockfile stays the same, the overrides zip gains or replaces
//! the files, and earlier revisions keep exporting what they had.
//!
//! born on Aged r7: the pack was imported from an export that left out
//! upstream's `resources/aged` folder (the title screen art), so the fix was
//! files, not mods.

use std::collections::HashSet;
use std::io::{Cursor, Read, Write};

use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use zip::write::SimpleFileOptions;

use crate::client_stage::safe_relative_path;
use crate::error::{AppError, AppResult};
use crate::state::AppState;

/// where a .mrpack's override files may live
const PREFIXES: [&str; 3] = ["overrides/", "client-overrides/", "server-overrides/"];

/// whether a path in an addition is an override file a pack may carry
pub fn is_override_path(name: &str) -> bool {
    PREFIXES.iter().any(|prefix| name.strip_prefix(prefix).and_then(safe_relative_path).is_some())
}

/// the base overrides with every file of `addition` added or replaced; returns the zip and the paths it added or replaced
pub fn merge(base: Option<&[u8]>, addition: &[u8]) -> anyhow::Result<(Vec<u8>, Vec<String>)> {
    let mut adding = zip::ZipArchive::new(Cursor::new(addition))?;
    let mut added: Vec<(String, Vec<u8>)> = Vec::new();
    for position in 0..adding.len() {
        let mut entry = adding.by_index(position)?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().to_string();
        anyhow::ensure!(is_override_path(&name), "{name} is not under overrides/, client-overrides/ or server-overrides/");
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes)?;
        added.push((name, bytes));
    }
    anyhow::ensure!(!added.is_empty(), "the zip has no files to add");
    let replaced: HashSet<&str> = added.iter().map(|(name, _)| name.as_str()).collect();
    let mut merged = zip::ZipWriter::new(Cursor::new(Vec::new()));
    if let Some(bytes) = base {
        let mut source = zip::ZipArchive::new(Cursor::new(bytes))?;
        for position in 0..source.len() {
            let entry = source.by_index_raw(position)?;
            if !replaced.contains(entry.name()) {
                merged.raw_copy_file(entry)?;
            }
        }
    }
    for (name, bytes) in &added {
        merged.start_file(name.as_str(), SimpleFileOptions::default())?;
        merged.write_all(bytes)?;
    }
    let names = added.into_iter().map(|(name, _)| name).collect();
    Ok((merged.finish()?.into_inner(), names))
}

#[derive(Deserialize)]
pub struct AddFilesQuery {
    /// the new revision's message ("add the menu art the export left out")
    message: String,
}

/// `POST /api/packs/{id}/overrides?message=...` with a zip of files under
/// overrides/ (or client-/server-overrides/) as the body: a new revision with
/// the same mods and those files added or replaced
pub async fn add_files(State(state): State<AppState>, Path(id): Path<String>, Query(query): Query<AddFilesQuery>, body: Bytes) -> AppResult<Json<Value>> {
    if query.message.trim().is_empty() {
        return Err(AppError::BadRequest("say what the files are for: the revision needs a message".into()));
    }
    let latest = state.database.latest_revision(&id)?.ok_or_else(|| AppError::NotFound(format!("no pack {id}")))?;
    let base = state.database.overrides(&id, latest.number)?;
    let (merged, files) = merge(base.as_deref(), &body).map_err(|error| AppError::BadRequest(error.to_string()))?;
    let number = state.database.append_revision(&id, query.message.trim(), &latest.lockfile)?;
    state.database.set_overrides(&id, number, &merged)?;
    Ok(Json(json!({ "revision": number, "files": files })))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zip_of(entries: &[(&str, &str)]) -> Vec<u8> {
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, body) in entries {
            writer.start_file(*name, SimpleFileOptions::default()).unwrap();
            writer.write_all(body.as_bytes()).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    fn contents(bytes: &[u8]) -> Vec<(String, String)> {
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut all: Vec<(String, String)> = (0..archive.len())
            .map(|position| {
                let mut entry = archive.by_index(position).unwrap();
                let mut text = String::new();
                entry.read_to_string(&mut text).unwrap();
                (entry.name().to_string(), text)
            })
            .collect();
        all.sort();
        all
    }

    #[test]
    fn added_files_join_the_base_and_replace_same_named_ones() {
        let base = zip_of(&[("overrides/config/fancymenu/layout.txt", "menu"), ("overrides/config/lmft.json", "old")]);
        let addition = zip_of(&[("overrides/resources/aged/textures/main_menu_background.png", "art"), ("overrides/config/lmft.json", "{\"disableIngameError\": true}")]);
        let (merged, names) = merge(Some(&base), &addition).unwrap();
        assert_eq!(names, vec!["overrides/resources/aged/textures/main_menu_background.png", "overrides/config/lmft.json"]);
        assert_eq!(
            contents(&merged),
            vec![
                ("overrides/config/fancymenu/layout.txt".to_string(), "menu".to_string()),
                ("overrides/config/lmft.json".to_string(), "{\"disableIngameError\": true}".to_string()),
                ("overrides/resources/aged/textures/main_menu_background.png".to_string(), "art".to_string()),
            ]
        );
    }

    #[test]
    fn a_pack_with_no_overrides_gets_its_first_ones() {
        let (merged, _) = merge(None, &zip_of(&[("client-overrides/options.txt", "x")])).unwrap();
        assert_eq!(contents(&merged).len(), 1);
    }

    #[test]
    fn files_outside_the_override_folders_are_refused() {
        assert!(merge(None, &zip_of(&[("mods/sneaky.jar", "x")])).is_err());
        assert!(merge(None, &zip_of(&[("overrides/../escape", "x")])).is_err());
        assert!(merge(None, &zip_of(&[])).is_err(), "nothing to add");
    }
}
