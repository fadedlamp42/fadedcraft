//! what a world holds from a given set of mods, read straight from its files
//! (no game running), so a person sees what removing a mod would delete
//! before they remove it.
//!
//! minecraft stores every block, item and creature under a namespaced id like
//! `create:brass_block`, where the namespace is the mod's id. so the scan
//! decompresses every chunk of every region file and looks for `<mod id>:`.
//! it reports chunks and player files that mention a mod, not exact block
//! counts: a chunk section stores each block type once in its palette, so
//! "mentions" undercounts blocks and overcounts nothing a person cares about.
//!
//! mod ids come from the jars themselves (fabric.mod.json, quilt.mod.json,
//! mods.toml, neoforge.mods.toml, mcmod.info), because a modrinth slug and
//! the id the game uses often differ ("create-fabric" vs `create`).

use std::collections::{BTreeMap, HashMap};
use std::io::Read;
use std::path::{Path, PathBuf};

use flate2::read::{GzDecoder, ZlibDecoder};
use regex::bytes::Regex;
use serde::Serialize;

/// ids that belong to the game or a loader, never to a removable mod
const NOT_MOD_IDS: &[&str] = &["minecraft", "java", "forge", "neoforge", "fabricloader", "fabric", "quilt_loader", "mixinextras"];

/// the namespaces a mod jar declares
pub fn mod_ids_in_jar(path: &Path) -> Vec<String> {
    let Ok(file) = std::fs::File::open(path) else { return vec![] };
    let Ok(mut archive) = zip::ZipArchive::new(file) else { return vec![] };
    let mut text_of = |name: &str| -> Option<String> {
        let mut entry = archive.by_name(name).ok()?;
        let mut text = String::new();
        entry.read_to_string(&mut text).ok()?;
        Some(text)
    };
    let mut ids = Vec::new();
    if let Some(json) = text_of("fabric.mod.json").and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok()) {
        ids.extend(json["id"].as_str().map(String::from));
    }
    if let Some(json) = text_of("quilt.mod.json").and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok()) {
        ids.extend(json["quilt_loader"]["id"].as_str().map(String::from));
    }
    let mod_id_line = Regex::new(r#"modId\s*=\s*"([^"]+)""#).expect("pattern");
    for toml in ["META-INF/mods.toml", "META-INF/neoforge.mods.toml"] {
        if let Some(text) = text_of(toml) {
            ids.extend(mod_id_line.captures_iter(text.as_bytes()).filter_map(|c| std::str::from_utf8(&c[1]).ok().map(String::from)));
        }
    }
    if let Some(json) = text_of("mcmod.info").and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok()) {
        let list = json.as_array().cloned().or_else(|| json["modList"].as_array().cloned()).unwrap_or_default();
        ids.extend(list.iter().filter_map(|entry| entry["modid"].as_str().map(String::from)));
    }
    ids.retain(|id| !NOT_MOD_IDS.contains(&id.as_str()));
    ids.sort();
    ids.dedup();
    ids
}

/// where in the world a mod shows up
#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct ModFootprint {
    pub mod_id: String,
    /// chunks whose blocks or block entities mention the mod
    pub chunks: usize,
    /// chunks whose creatures mention it (the entities/ folder, 1.17+)
    pub entity_chunks: usize,
    /// a few places to go and look, as "dimension x, z" in block coordinates
    pub examples: Vec<String>,
    /// players carrying something from it (inventory, ender chest, worn)
    pub players: Vec<String>,
    /// whole dimensions the mod added
    pub dimensions: Vec<String>,
    /// every mention across the world, for a sense of scale
    pub mentions: usize,
}

impl ModFootprint {
    pub fn is_empty(&self) -> bool {
        self.chunks == 0 && self.entity_chunks == 0 && self.players.is_empty() && self.dimensions.is_empty()
    }
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct WorldScan {
    pub worlds: Vec<String>,
    pub chunks_read: usize,
    pub footprints: Vec<ModFootprint>,
    /// chunks the scan could not read (an unknown compression, a torn write)
    pub unreadable_chunks: usize,
}

/// folders under a server directory that hold a world (they have a level.dat)
pub fn worlds_in(server_directory: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(server_directory) else { return vec![] };
    let mut worlds: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).filter(|path| path.join("level.dat").exists()).collect();
    worlds.sort();
    worlds
}

/// which dimension a region folder belongs to, from its path inside the world
fn dimension_of(world: &Path, region_folder: &Path) -> String {
    let relative = region_folder.strip_prefix(world).unwrap_or(region_folder);
    let parts: Vec<String> = relative.components().map(|part| part.as_os_str().to_string_lossy().into_owned()).collect();
    let world_name = world.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    match parts.as_slice() {
        [first, ..] if first == "DIM-1" => "the nether".into(),
        [first, ..] if first == "DIM1" => "the end".into(),
        [first, namespace, name, ..] if first == "dimensions" => format!("{namespace}:{name}"),
        _ if world_name.ends_with("_nether") => "the nether".into(),
        _ if world_name.ends_with("_the_end") => "the end".into(),
        _ => "the overworld".into(),
    }
}

fn files_with_extension(directory: &Path, extension: &str, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(directory) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            files_with_extension(&path, extension, found);
        }
        if path.extension().is_some_and(|found_extension| found_extension == extension) {
            found.push(path);
        }
    }
}

/// a chunk's coordinates and its decompressed nbt
pub type Chunk = ((i32, i32), Vec<u8>);

/// every chunk of one region file, decompressed, and how many could not be read
pub fn read_region(path: &Path) -> (Vec<Chunk>, usize) {
    let Ok(bytes) = std::fs::read(path) else { return (vec![], 0) };
    let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let coordinates: Vec<i32> = name.split('.').skip(1).take(2).filter_map(|part| part.parse().ok()).collect();
    let (region_x, region_z) = match coordinates.as_slice() {
        [x, z] => (*x, *z),
        _ => return (vec![], 0),
    };
    let mut chunks = Vec::new();
    let mut unreadable = 0;
    for index in 0..1024usize {
        let Some(header) = bytes.get(index * 4..index * 4 + 4) else { break };
        let offset = ((header[0] as usize) << 16 | (header[1] as usize) << 8 | header[2] as usize) * 4096;
        if offset == 0 {
            continue;
        }
        let Some(length_bytes) = bytes.get(offset..offset + 5) else {
            unreadable += 1;
            continue;
        };
        let length = u32::from_be_bytes([length_bytes[0], length_bytes[1], length_bytes[2], length_bytes[3]]) as usize;
        let compression = length_bytes[4];
        let Some(payload) = bytes.get(offset + 5..offset + 4 + length) else {
            unreadable += 1;
            continue;
        };
        let mut data = Vec::new();
        let decoded = match compression {
            1 => GzDecoder::new(payload).read_to_end(&mut data).is_ok(),
            2 => ZlibDecoder::new(payload).read_to_end(&mut data).is_ok(),
            3 => {
                data.extend_from_slice(payload);
                true
            }
            _ => false,
        };
        if !decoded {
            unreadable += 1;
            continue;
        }
        let chunk = (region_x * 32 + (index % 32) as i32, region_z * 32 + (index / 32) as i32);
        chunks.push((chunk, data));
    }
    (chunks, unreadable)
}

/// one regex finding any of the ids followed by ':' (the namespace separator)
fn namespace_pattern(mod_ids: &[String]) -> Option<Regex> {
    if mod_ids.is_empty() {
        return None;
    }
    let alternatives: Vec<String> = mod_ids.iter().map(|id| regex::escape(id)).collect();
    // a namespace starts after a non-id character (nbt strings are length-prefixed, so a control byte)
    Regex::new(&format!(r"(?-u)(?:^|[^a-z0-9_.\-])({}):[a-z0-9_./\-]", alternatives.join("|"))).ok()
}

/// players' names by uuid, from the server's usercache.json
fn player_names(server_directory: &Path) -> HashMap<String, String> {
    let text = std::fs::read_to_string(server_directory.join("usercache.json")).unwrap_or_default();
    let entries: Vec<serde_json::Value> = serde_json::from_str(&text).unwrap_or_default();
    entries
        .iter()
        .filter_map(|entry| Some((entry["uuid"].as_str()?.to_string(), entry["name"].as_str()?.to_string())))
        .collect()
}

/// scan every world under a server directory for the given mods
pub fn scan(server_directory: &Path, mod_ids: &[String]) -> WorldScan {
    let mut result = WorldScan::default();
    let Some(pattern) = namespace_pattern(mod_ids) else { return result };
    let mut footprints: BTreeMap<String, ModFootprint> =
        mod_ids.iter().map(|id| (id.clone(), ModFootprint { mod_id: id.clone(), ..Default::default() })).collect();
    let names = player_names(server_directory);
    for world in worlds_in(server_directory) {
        result.worlds.push(world.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default());
        for footprint in footprints.values_mut() {
            let dimension_folder = world.join("dimensions").join(&footprint.mod_id);
            if dimension_folder.is_dir() {
                for dimension in std::fs::read_dir(&dimension_folder).into_iter().flatten().flatten() {
                    footprint.dimensions.push(format!("{}:{}", footprint.mod_id, dimension.file_name().to_string_lossy()));
                }
            }
        }
        let mut regions = Vec::new();
        files_with_extension(&world, "mca", &mut regions);
        for region in regions {
            let folder = region.parent().unwrap_or(&world).to_path_buf();
            let kind = folder.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
            if kind == "poi" {
                continue;
            }
            let dimension = dimension_of(&world, &folder);
            let (chunks, unreadable) = read_region(&region);
            result.unreadable_chunks += unreadable;
            for ((chunk_x, chunk_z), data) in chunks {
                result.chunks_read += 1;
                let mut seen_here: BTreeMap<String, usize> = BTreeMap::new();
                for found in pattern.captures_iter(&data) {
                    let id = String::from_utf8_lossy(&found[1]).into_owned();
                    *seen_here.entry(id).or_default() += 1;
                }
                for (id, mentions) in seen_here {
                    let Some(footprint) = footprints.get_mut(&id) else { continue };
                    footprint.mentions += mentions;
                    if kind == "entities" {
                        footprint.entity_chunks += 1;
                    } else {
                        footprint.chunks += 1;
                    }
                    if footprint.examples.len() < 3 {
                        footprint.examples.push(format!("{dimension} {}, {}", chunk_x * 16 + 8, chunk_z * 16 + 8));
                    }
                }
            }
        }
        for player_file in std::fs::read_dir(world.join("playerdata")).into_iter().flatten().flatten() {
            let path = player_file.path();
            if path.extension().is_none_or(|extension| extension != "dat") {
                continue;
            }
            let mut data = Vec::new();
            let Ok(compressed) = std::fs::read(&path) else { continue };
            if GzDecoder::new(compressed.as_slice()).read_to_end(&mut data).is_err() {
                continue;
            }
            let uuid = path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
            let player = names.get(&uuid).cloned().unwrap_or(uuid);
            let mut seen_here: BTreeMap<String, usize> = BTreeMap::new();
            for found in pattern.captures_iter(&data) {
                *seen_here.entry(String::from_utf8_lossy(&found[1]).into_owned()).or_default() += 1;
            }
            for (id, mentions) in seen_here {
                if let Some(footprint) = footprints.get_mut(&id) {
                    footprint.mentions += mentions;
                    footprint.players.push(player.clone());
                }
            }
        }
    }
    result.footprints = footprints.into_values().collect();
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::{GzEncoder, ZlibEncoder};
    use flate2::Compression;
    use std::io::Write;

    /// a region file holding one zlib chunk at the given index
    fn region_with(chunk_index: usize, payload: &[u8]) -> Vec<u8> {
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(payload).unwrap();
        let compressed = encoder.finish().unwrap();
        let mut file = vec![0u8; 8192];
        file[chunk_index * 4..chunk_index * 4 + 4].copy_from_slice(&[0, 0, 2, 1]);
        file.extend_from_slice(&((compressed.len() + 1) as u32).to_be_bytes());
        file.push(2);
        file.extend_from_slice(&compressed);
        file.resize(file.len().div_ceil(4096) * 4096, 0);
        file
    }

    /// an nbt string as it sits in a chunk: a two-byte length, then the text
    fn nbt_string(text: &str) -> Vec<u8> {
        let mut bytes = (text.len() as u16).to_be_bytes().to_vec();
        bytes.extend_from_slice(text.as_bytes());
        bytes
    }

    #[test]
    fn a_removed_mods_blocks_items_and_dimension_are_found_with_where_to_look() {
        let directory = tempfile::tempdir().unwrap();
        let world = directory.path().join("world");
        std::fs::create_dir_all(world.join("region")).unwrap();
        std::fs::create_dir_all(world.join("playerdata")).unwrap();
        std::fs::create_dir_all(world.join("dimensions/twilightforest/twilight_forest/region")).unwrap();
        std::fs::write(world.join("level.dat"), b"").unwrap();
        let mut chunk = nbt_string("minecraft:stone");
        chunk.extend(nbt_string("create:brass_block"));
        chunk.extend(nbt_string("create:cogwheel"));
        chunk.extend(nbt_string("notcreate:thing"));
        // chunk index 33 of region (-1, 0) is chunk (-31, 1)
        std::fs::write(world.join("region/r.-1.0.mca"), region_with(33, &chunk)).unwrap();
        let uuid = "11111111-2222-3333-4444-555555555555";
        let mut player = GzEncoder::new(Vec::new(), Compression::default());
        player.write_all(&nbt_string("create:wrench")).unwrap();
        std::fs::write(world.join("playerdata").join(format!("{uuid}.dat")), player.finish().unwrap()).unwrap();
        std::fs::write(directory.path().join("usercache.json"), format!(r#"[{{"name":"Ana","uuid":"{uuid}"}}]"#)).unwrap();

        let result = scan(directory.path(), &["create".into(), "twilightforest".into(), "sodium".into()]);
        let create = &result.footprints.iter().find(|footprint| footprint.mod_id == "create").unwrap();
        assert_eq!(create.chunks, 1);
        assert_eq!(create.mentions, 3, "two block types in the chunk and the wrench, never notcreate:");
        assert_eq!(create.examples, vec!["the overworld -488, 24".to_string()]);
        assert_eq!(create.players, vec!["Ana".to_string()]);
        let twilight = result.footprints.iter().find(|footprint| footprint.mod_id == "twilightforest").unwrap();
        assert_eq!(twilight.dimensions, vec!["twilightforest:twilight_forest".to_string()]);
        assert!(result.footprints.iter().find(|footprint| footprint.mod_id == "sodium").unwrap().is_empty());
        assert_eq!(result.chunks_read, 1);
    }

    #[test]
    fn mod_ids_come_from_the_jar_not_the_file_name() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("create-fabric-0.5.1.jar");
        let mut writer = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        writer.start_file("fabric.mod.json", options).unwrap();
        writer.write_all(br#"{"id":"create","depends":{"minecraft":"1.20.1"}}"#).unwrap();
        writer.start_file("META-INF/mods.toml", options).unwrap();
        writer.write_all(b"[[mods]]\nmodId=\"create\"\n[[dependencies.create]]\nmodId=\"forge\"\n").unwrap();
        writer.finish().unwrap();
        assert_eq!(mod_ids_in_jar(&path), vec!["create".to_string()]);
    }

    #[test]
    fn dimensions_are_named_from_their_folders() {
        let world = Path::new("/s/world");
        assert_eq!(dimension_of(world, Path::new("/s/world/region")), "the overworld");
        assert_eq!(dimension_of(world, Path::new("/s/world/DIM-1/region")), "the nether");
        assert_eq!(dimension_of(world, Path::new("/s/world/dimensions/aether/the_aether/region")), "aether:the_aether");
    }
}

#[cfg(test)]
mod real_world {
    /// scan a real server directory: FADEDCRAFT_SCAN_DIR=<dir> FADEDCRAFT_SCAN_IDS=a,b cargo test real_world -- --ignored --nocapture
    #[test]
    #[ignore]
    fn scan_a_real_server_directory() {
        let directory = std::env::var("FADEDCRAFT_SCAN_DIR").expect("FADEDCRAFT_SCAN_DIR");
        let ids: Vec<String> = std::env::var("FADEDCRAFT_SCAN_IDS").expect("FADEDCRAFT_SCAN_IDS").split(',').map(String::from).collect();
        println!("{:#?}", super::scan(std::path::Path::new(&directory), &ids));
    }
}
