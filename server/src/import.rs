//! importing a modpack as revision r1 of a new pack: from modrinth by
//! project, or from an .mrpack file someone already has.
//!
//! an .mrpack lists files by hash; every file modrinth knows by its sha1
//! becomes a pinned PackMod (so retargeting, updating and diffing work on
//! it like on any hand-built pack). files modrinth does not host, the other
//! index entries, and the pack's `overrides/` (configs, kubejs scripts,
//! resource packs) cannot be re-resolved, so they are carried verbatim into
//! every export and named in the import report.

use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read};

use serde::Serialize;
use serde_json::Value;

use crate::error::{AppError, AppResult};
use crate::model::{Loader, Lockfile, PackMod, SideSupport};
use crate::modrinth::Modrinth;

#[derive(Debug, Serialize)]
pub struct ImportReport {
    pub name: String,
    pub description: String,
    pub source_version: String,
    pub lockfile: Lockfile,
    /// mod entries modrinth could not identify by hash; kept verbatim, not editable
    pub unmatched_files: Vec<String>,
    /// how many files the pack ships in overrides/ (all carried into every export)
    pub override_files: usize,
    /// entries outside mods/ (resource packs, shaders, datapacks), kept verbatim
    pub kept_non_mods: Vec<String>,
    /// overrides/, client-overrides/ and server-overrides/ re-zipped, carried into every export
    #[serde(skip)]
    pub overrides_zip: Option<Vec<u8>>,
}

/// copy every overrides entry into a zip of its own, paths unchanged
fn extract_overrides(archive: &mut zip::ZipArchive<Cursor<Vec<u8>>>) -> AppResult<Option<Vec<u8>>> {
    use std::io::Write;
    let names: Vec<String> = archive
        .file_names()
        .filter(|name| name.contains("overrides/") && !name.ends_with('/'))
        .map(String::from)
        .collect();
    if names.is_empty() {
        return Ok(None);
    }
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for name in names {
        let mut contents = Vec::new();
        archive
            .by_name(&name)
            .and_then(|mut file| file.read_to_end(&mut contents).map_err(zip::result::ZipError::Io))
            .map_err(|error| AppError::Internal(error.into()))?;
        writer
            .start_file(name, zip::write::SimpleFileOptions::default())
            .map_err(|error| AppError::Internal(error.into()))?;
        writer.write_all(&contents).map_err(|error| AppError::Internal(error.into()))?;
    }
    Ok(Some(writer.finish().map_err(|error| AppError::Internal(error.into()))?.into_inner()))
}

fn loader_from_dependencies(dependencies: &Value) -> AppResult<(Loader, Option<String>)> {
    let candidates = [
        ("fabric-loader", Loader::Fabric),
        ("quilt-loader", Loader::Quilt),
        ("neoforge", Loader::Neoforge),
        ("forge", Loader::Forge),
    ];
    candidates
        .iter()
        .find_map(|(key, loader)| dependencies.get(*key).and_then(Value::as_str).map(|v| (*loader, Some(v.to_string()))))
        .ok_or_else(|| AppError::BadRequest("the pack names no mod loader".into()))
}

pub async fn import(modrinth: &Modrinth, project: &str, version_id: Option<&str>) -> AppResult<ImportReport> {
    let pack_project = modrinth.project(project).await?;
    if pack_project.project_type != "modpack" {
        return Err(AppError::BadRequest(format!("{} is a {}, not a modpack", pack_project.title, pack_project.project_type)));
    }
    let versions = modrinth.all_versions(&pack_project.id).await?;
    let version = match version_id {
        Some(wanted) => versions.into_iter().find(|v| v.id == wanted),
        None => versions.into_iter().find(|v| v.version_type == "release"),
    }
    .ok_or_else(|| AppError::NotFound("no such modpack version".into()))?;
    let file = version.primary_file().ok_or_else(|| AppError::Upstream("modpack version has no file".into()))?;
    let bytes = modrinth.download(&file.url).await?;
    let mut report = from_mrpack(modrinth, bytes).await?;
    // the project page knows the pack better than its own index does
    report.name = pack_project.title;
    report.description = pack_project.description;
    report.source_version = version.version_number;
    Ok(report)
}

/// read an .mrpack someone already has (an upload, or one downloaded above).
/// mod entries modrinth knows by sha1 become pinned PackMods; every other
/// index entry is kept verbatim in `extra_files`, and overrides/ is kept
/// whole, so exporting the result gives back everything that came in.
pub async fn from_mrpack(modrinth: &Modrinth, bytes: Vec<u8>) -> AppResult<ImportReport> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|error| AppError::BadRequest(format!("not an .mrpack (not a zip): {error}")))?;
    let override_files = archive.file_names().filter(|name| name.contains("overrides/") && !name.ends_with('/')).count();
    let overrides_zip = extract_overrides(&mut archive)?;
    let mut index_text = String::new();
    archive
        .by_name("modrinth.index.json")
        .map_err(|_| AppError::BadRequest("not an .mrpack: no modrinth.index.json inside".into()))?
        .read_to_string(&mut index_text)
        .map_err(|error| AppError::Internal(error.into()))?;
    let index: Value = serde_json::from_str(&index_text).map_err(|error| AppError::BadRequest(error.to_string()))?;
    let game_version = index["dependencies"]["minecraft"].as_str().unwrap_or_default().to_string();
    let (loader, loader_version) = loader_from_dependencies(&index["dependencies"])?;

    let entries: Vec<&Value> = index["files"].as_array().map(|files| files.iter().collect()).unwrap_or_default();
    let (mod_entries, other_entries): (Vec<&Value>, Vec<&Value>) =
        entries.into_iter().partition(|entry| entry["path"].as_str().unwrap_or_default().starts_with("mods/"));
    let hashes: Vec<String> =
        mod_entries.iter().filter_map(|entry| entry["hashes"]["sha1"].as_str().map(String::from)).collect();
    let by_hash = modrinth.versions_by_sha1(&hashes).await?;
    let project_ids: Vec<String> =
        by_hash.values().map(|v| v.project_id.clone()).collect::<HashSet<_>>().into_iter().collect();
    let projects: HashMap<String, _> =
        modrinth.projects(&project_ids).await?.into_iter().map(|p| (p.id.clone(), p)).collect();

    let mut mods = Vec::new();
    let mut unmatched_files = Vec::new();
    let mut extra_files: Vec<Value> = other_entries.iter().map(|entry| (*entry).clone()).collect();
    for entry in &mod_entries {
        let path = entry["path"].as_str().unwrap_or_default().to_string();
        let sha1 = entry["hashes"]["sha1"].as_str().unwrap_or_default();
        let matched = by_hash.get(sha1).and_then(|v| projects.get(&v.project_id).map(|p| (v, p)));
        let Some((matched_version, matched_project)) = matched else {
            unmatched_files.push(path);
            extra_files.push((*entry).clone());
            continue;
        };
        // the pack's own env wins over the project's declared sides
        let side = |key: &str, fallback: &str| {
            SideSupport::from_modrinth(entry["env"][key].as_str().unwrap_or(fallback))
        };
        mods.push(PackMod {
            project_id: matched_project.id.clone(),
            slug: matched_project.slug.clone(),
            title: matched_project.title.clone(),
            icon_url: matched_project.icon_url.clone(),
            version_id: matched_version.id.clone(),
            version_number: matched_version.version_number.clone(),
            file_name: path.trim_start_matches("mods/").to_string(),
            url: entry["downloads"][0].as_str().unwrap_or_default().to_string(),
            sha1: sha1.to_string(),
            sha512: entry["hashes"]["sha512"].as_str().unwrap_or_default().to_string(),
            size: entry["fileSize"].as_u64().unwrap_or(0),
            client_side: side("client", &matched_project.client_side),
            server_side: side("server", &matched_project.server_side),
            required_by: None,
        });
    }
    mods.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
    Ok(ImportReport {
        name: index["name"].as_str().unwrap_or("Imported pack").to_string(),
        description: index["summary"].as_str().unwrap_or_default().to_string(),
        source_version: index["versionId"].as_str().unwrap_or_default().to_string(),
        lockfile: Lockfile { game_version, loader, loader_version, mods, extra_files },
        unmatched_files,
        override_files,
        kept_non_mods: other_entries.iter().filter_map(|e| e["path"].as_str().map(String::from)).collect(),
        overrides_zip,
    })
}
