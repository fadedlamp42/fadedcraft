//! .mrpack export: modrinth's pack format, which prism launcher, the
//! modrinth app and itzg/minecraft-server all install directly.
//!
//! format: https://support.modrinth.com/en/articles/8802351-modrinth-modpack-format-mrpack

use std::io::{Cursor, Write};

use serde_json::{json, Map, Value};
use zip::write::SimpleFileOptions;

use crate::model::{Lockfile, Pack};

pub fn index(pack: &Pack, revision: i64, lockfile: &Lockfile) -> Value {
    let managed_mods = lockfile.mods.iter().map(|entry| {
        json!({
            "path": format!("mods/{}", entry.file_name),
            "hashes": { "sha1": entry.sha1, "sha512": entry.sha512 },
            "env": { "client": entry.client_side.mrpack_env(), "server": entry.server_side.mrpack_env() },
            "downloads": [entry.url],
            "fileSize": entry.size,
        })
    });
    // entries carried verbatim from an imported .mrpack (resource packs, unidentified jars)
    let files: Vec<Value> = managed_mods.chain(lockfile.extra_files.iter().cloned()).collect();
    let mut dependencies = Map::new();
    dependencies.insert("minecraft".into(), Value::String(lockfile.game_version.clone()));
    if let (Some(key), Some(version)) = (lockfile.loader.mrpack_dependency(), lockfile.loader_version.as_ref()) {
        dependencies.insert(key.into(), Value::String(version.clone()));
    }
    json!({
        "formatVersion": 1,
        "game": "minecraft",
        "versionId": format!("r{revision}"),
        // the name a launcher shows for the imported profile; with the revision in it,
        // r6 and r7 of the same pack can never be mistaken for each other in the Modrinth app
        "name": format!("{} r{revision}", pack.name),
        "summary": pack.description,
        "files": files,
        "dependencies": dependencies,
    })
}

/// the zipped .mrpack bytes for one revision, plus the pack's overrides when it has any
pub fn build(pack: &Pack, revision: i64, lockfile: &Lockfile, overrides: Option<&[u8]>) -> anyhow::Result<Vec<u8>> {
    let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
    archive.start_file("modrinth.index.json", SimpleFileOptions::default())?;
    archive.write_all(serde_json::to_string_pretty(&index(pack, revision, lockfile))?.as_bytes())?;
    if let Some(bytes) = overrides {
        let mut source = zip::ZipArchive::new(Cursor::new(bytes))?;
        for position in 0..source.len() {
            let entry = source.by_index_raw(position)?;
            archive.raw_copy_file(entry)?;
        }
    }
    Ok(archive.finish()?.into_inner())
}

pub fn file_name(pack: &Pack, revision: i64) -> String {
    let slug: String = pack
        .name
        .chars()
        .map(|character| if character.is_ascii_alphanumeric() { character.to_ascii_lowercase() } else { '-' })
        .collect();
    format!("{}-r{revision}.mrpack", slug.trim_matches('-'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Loader, PackMod, SideSupport};
    use std::io::Read;

    fn sample() -> (Pack, Lockfile) {
        let pack = Pack {
            id: "p".into(),
            name: "Cozy Pack!".into(),
            description: "test".into(),
            created_at: String::new(),
            latest_revision: 2,
            latest: None,
            hints: Default::default(),
        };
        let lockfile = Lockfile {
            game_version: "1.21.1".into(),
            loader: Loader::Fabric,
            loader_version: Some("0.16.9".into()),
            mods: vec![PackMod {
                project_id: "AANobbMI".into(),
                slug: "sodium".into(),
                title: "Sodium".into(),
                icon_url: None,
                version_id: "v".into(),
                version_number: "0.6.0".into(),
                file_name: "sodium.jar".into(),
                url: "https://cdn.modrinth.com/sodium.jar".into(),
                sha1: "aa".into(),
                sha512: "bb".into(),
                size: 10,
                client_side: SideSupport::Required,
                server_side: SideSupport::Unsupported,
                required_by: None,
            }],
            extra_files: vec![],
        };
        (pack, lockfile)
    }

    #[test]
    fn index_has_loader_dependency_and_server_env() {
        let (pack, lockfile) = sample();
        let value = index(&pack, 2, &lockfile);
        assert_eq!(value["versionId"], "r2");
        assert_eq!(value["name"], "Cozy Pack! r2", "the launcher profile name says which revision it is");
        assert_eq!(value["dependencies"]["fabric-loader"], "0.16.9");
        assert_eq!(value["files"][0]["env"]["server"], "unsupported");
        assert_eq!(value["files"][0]["path"], "mods/sodium.jar");
    }

    #[test]
    fn imported_entries_fadedcraft_does_not_manage_come_back_out_verbatim() {
        let (pack, mut lockfile) = sample();
        let shader = serde_json::json!({
            "path": "shaderpacks/photon_v1.3b.zip",
            "hashes": { "sha1": "a", "sha512": "b" },
            "env": { "client": "required", "server": "unsupported" },
            "downloads": ["https://cdn.modrinth.com/photon.zip"],
            "fileSize": 7,
            "someFieldWeDoNotKnow": true,
        });
        lockfile.extra_files = vec![shader.clone()];
        let value = index(&pack, 2, &lockfile);
        assert_eq!(value["files"].as_array().unwrap().len(), 2);
        assert_eq!(value["files"][1], shader);
    }

    #[test]
    fn archive_contains_the_index() {
        let (pack, lockfile) = sample();
        let bytes = build(&pack, 2, &lockfile, None).unwrap();
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut text = String::new();
        archive.by_name("modrinth.index.json").unwrap().read_to_string(&mut text).unwrap();
        assert!(text.contains("\"formatVersion\": 1"));
        assert_eq!(file_name(&pack, 2), "cozy-pack-r2.mrpack");
    }
}
