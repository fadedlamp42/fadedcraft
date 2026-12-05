//! facts about a world that answer "why does the game behave like this",
//! read from its files so they work whether the server runs or not:
//!
//! - game rules and the data packs the world has on (`level.dat`; the
//!   world's own list, not server.properties' world-creation-only line)
//! - each player's game mode and what they mined versus picked up
//!   (`world/stats/<uuid>.json`): "we break blocks and nothing drops" on Aged
//!   (12-05) was mushroom stems, glow lichen, grass and leaves, which drop
//!   nothing by hand, while their wool and wood came back one for one
//! - a phrase searched through every mod's bundled data (functions, loot
//!   tables, tags), data packs and config files: how a mod that deletes items
//!   or changes drops is found

use std::collections::HashMap;
use std::io::Read;
use std::path::Path;

use fastnbt::Value;
use serde::Serialize;

use crate::players::{names, player_files, read_nbt};

/// blocks that drop nothing (or only by luck) when broken by hand in vanilla, and what they need
pub const NO_HAND_DROPS: &[(&str, &str)] = &[
    ("mushroom_stem", "Silk Touch"),
    ("glow_lichen", "shears"),
    ("grass", "shears (seeds only by chance)"),
    ("tall_grass", "shears"),
    ("fern", "shears"),
    ("leaves", "shears or Silk Touch (saplings and sticks only by chance)"),
    ("vine", "shears"),
    ("glass", "Silk Touch"),
    ("glass_pane", "Silk Touch"),
    ("ice", "Silk Touch"),
    ("cobweb", "shears or a sword"),
    ("dead_bush", "shears (sticks by chance)"),
    ("budding_amethyst", "nothing (never drops)"),
    ("spawner", "nothing (never drops)"),
    ("infested_", "Silk Touch"),
    ("mushroom_block", "Silk Touch (mushrooms by chance)"),
];

/// what a block needs to drop itself when broken by hand, or None for an ordinary block
pub fn needs_to_drop(block: &str) -> Option<&'static str> {
    let name = block.trim_start_matches("minecraft:");
    NO_HAND_DROPS.iter().find(|(pattern, _)| name == *pattern || name.ends_with(pattern) || (pattern.ends_with('_') && name.starts_with(pattern))).map(|(_, needs)| *needs)
}

#[derive(Debug, Serialize, PartialEq)]
pub struct PlayerActivity {
    pub name: String,
    /// survival, creative, adventure or spectator, from their save
    pub game_mode: Option<String>,
    pub mined_total: u64,
    pub picked_up_total: u64,
    /// the most mined blocks, each with what it needs to drop when it drops nothing by hand
    pub mined: Vec<(String, u64, Option<String>)>,
    pub picked_up: Vec<(String, u64)>,
}

#[derive(Debug, Serialize)]
pub struct WorldFacts {
    pub game_rules: HashMap<String, String>,
    pub data_packs_enabled: Vec<String>,
    pub data_packs_disabled: Vec<String>,
    pub players: Vec<PlayerActivity>,
}

fn game_mode_name(number: i64) -> &'static str {
    match number {
        1 => "creative",
        2 => "adventure",
        3 => "spectator",
        _ => "survival",
    }
}

fn strings(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::List(items)) => items.iter().filter_map(|item| if let Value::String(text) = item { Some(text.clone()) } else { None }).collect(),
        _ => vec![],
    }
}

fn compound<'a>(value: Option<&'a Value>, key: &str) -> Option<&'a Value> {
    match value {
        Some(Value::Compound(fields)) => fields.get(key),
        _ => None,
    }
}

/// a stats file's "minecraft:mined" or "minecraft:picked_up", biggest first
pub fn stat_counts(stats: &serde_json::Value, kind: &str) -> Vec<(String, u64)> {
    let mut counts: Vec<(String, u64)> = stats["stats"][kind]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(item, count)| Some((item.trim_start_matches("minecraft:").to_string(), count.as_u64()?)))
        .collect();
    counts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    counts
}

pub fn read(server_directory: &Path, world_folder: &str) -> anyhow::Result<WorldFacts> {
    let world = server_directory.join(world_folder);
    let level = read_nbt(&world.join("level.dat"))?;
    let data = compound(Some(&level), "Data");
    let game_rules = match compound(data, "GameRules") {
        Some(Value::Compound(rules)) => rules.iter().filter_map(|(key, value)| if let Value::String(text) = value { Some((key.clone(), text.clone())) } else { None }).collect(),
        _ => HashMap::new(),
    };
    let packs = compound(data, "DataPacks");
    let names = names(server_directory);
    let players = player_files(&world)
        .into_iter()
        .map(|(uuid, path)| {
            let game_mode = read_nbt(&path).ok().and_then(|root| match compound(Some(&root), "playerGameType") {
                Some(Value::Int(number)) => Some(game_mode_name(*number as i64).to_string()),
                _ => None,
            });
            let stats: serde_json::Value = std::fs::read_to_string(world.join("stats").join(format!("{uuid}.json"))).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
            let mined = stat_counts(&stats, "minecraft:mined");
            let picked_up = stat_counts(&stats, "minecraft:picked_up");
            PlayerActivity {
                name: names.get(&uuid).cloned().unwrap_or(uuid),
                game_mode,
                mined_total: mined.iter().map(|(_, count)| count).sum(),
                picked_up_total: picked_up.iter().map(|(_, count)| count).sum(),
                mined: mined.into_iter().take(12).map(|(block, count)| { let needs = needs_to_drop(&block).map(String::from); (block, count, needs) }).collect(),
                picked_up: picked_up.into_iter().take(12).collect(),
            }
        })
        .collect();
    Ok(WorldFacts { game_rules, data_packs_enabled: strings(compound(packs, "Enabled")), data_packs_disabled: strings(compound(packs, "Disabled")), players })
}

const MAX_HITS: usize = 40;
const SEARCHED_EXTENSIONS: &[&str] = &[".mcfunction", ".json", ".json5", ".toml", ".cfg", ".properties", ".txt", ".yml", ".yaml", ".snbt"];

fn searched(name: &str) -> bool {
    SEARCHED_EXTENSIONS.iter().any(|extension| name.ends_with(extension))
}

/// every line containing `phrase` (case-insensitive) in mod jars' data/, data packs and config/, as "where: line"
pub fn search(server_directory: &Path, phrase: &str) -> (Vec<String>, bool) {
    let needle = phrase.to_lowercase();
    let mut hits = Vec::new();
    let mut add = |place: String, text: &str| -> bool {
        for line in text.lines() {
            if line.to_lowercase().contains(&needle) {
                if hits.len() == MAX_HITS {
                    return false;
                }
                hits.push(format!("{place}: {}", line.trim().chars().take(200).collect::<String>()));
            }
        }
        true
    };
    let mut jars: Vec<_> = std::fs::read_dir(server_directory.join("mods")).into_iter().flatten().flatten().map(|entry| entry.path()).filter(|path| path.extension().is_some_and(|extension| extension == "jar")).collect();
    jars.sort();
    for jar in jars {
        let Ok(mut archive) = std::fs::File::open(&jar).map_err(anyhow::Error::from).and_then(|file| Ok(zip::ZipArchive::new(file)?)) else { continue };
        let jar_name = jar.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        for position in 0..archive.len() {
            let Ok(mut entry) = archive.by_index(position) else { continue };
            let name = entry.name().to_string();
            if !(name.starts_with("data/") && searched(&name)) || entry.size() > 512 * 1024 {
                continue;
            }
            let mut text = String::new();
            if entry.read_to_string(&mut text).is_ok() && !add(format!("{jar_name}!{name}"), &text) {
                return (hits, true);
            }
        }
    }
    let mut pending = vec![server_directory.join("config"), server_directory.join("world/datapacks")];
    while let Some(directory) = pending.pop() {
        for entry in std::fs::read_dir(&directory).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
                continue;
            }
            let name = path.strip_prefix(server_directory).map(|relative| relative.to_string_lossy().into_owned()).unwrap_or_default();
            if !searched(&name) || entry.metadata().map(|meta| meta.len() > 512 * 1024).unwrap_or(true) {
                continue;
            }
            if let Ok(text) = std::fs::read_to_string(&path) {
                if !add(name, &text) {
                    return (hits, true);
                }
            }
        }
    }
    (hits, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::GzEncoder;
    use std::collections::HashMap;
    use std::io::Write;

    fn gzip_nbt(path: &Path, value: &Value) {
        let mut encoder = GzEncoder::new(std::fs::File::create(path).unwrap(), flate2::Compression::default());
        encoder.write_all(&fastnbt::to_bytes(value).unwrap()).unwrap();
        encoder.finish().unwrap();
    }

    #[test]
    fn blocks_that_never_drop_by_hand_are_named_with_what_they_need() {
        assert_eq!(needs_to_drop("minecraft:mushroom_stem"), Some("Silk Touch"));
        assert_eq!(needs_to_drop("dark_oak_leaves"), Some("shears or Silk Touch (saplings and sticks only by chance)"));
        assert_eq!(needs_to_drop("red_mushroom_block"), Some("Silk Touch (mushrooms by chance)"));
        assert_eq!(needs_to_drop("infested_stone"), Some("Silk Touch"));
        assert_eq!(needs_to_drop("red_wool"), None);
        assert_eq!(needs_to_drop("dark_oak_wood"), None);
    }

    #[test]
    fn a_world_says_its_rules_packs_and_what_each_player_mined_and_picked_up() {
        let dir = tempfile::tempdir().unwrap();
        let world = dir.path().join("world");
        for folder in ["playerdata", "stats"] {
            std::fs::create_dir_all(world.join(folder)).unwrap();
        }
        let uuid = "9b66b83b-3c64-46bb-bc2f-32b4f00cf53d";
        let level = Value::Compound(HashMap::from([(
            "Data".to_string(),
            Value::Compound(HashMap::from([
                ("GameRules".to_string(), Value::Compound(HashMap::from([("doTileDrops".to_string(), Value::String("true".into()))]))),
                ("DataPacks".to_string(), Value::Compound(HashMap::from([
                    ("Enabled".to_string(), Value::List(vec![Value::String("vanilla".into()), Value::String("aged".into())])),
                    ("Disabled".to_string(), Value::List(vec![])),
                ]))),
            ])),
        )]));
        gzip_nbt(&world.join("level.dat"), &level);
        gzip_nbt(&world.join(format!("playerdata/{uuid}.dat")), &Value::Compound(HashMap::from([("playerGameType".to_string(), Value::Int(0))])));
        // aged's second player on 12-05, as her stats file said
        std::fs::write(world.join(format!("stats/{uuid}.json")), r#"{"stats":{"minecraft:mined":{"minecraft:red_mushroom_block":78,"minecraft:mushroom_stem":12,"minecraft:red_wool":8},"minecraft:picked_up":{"minecraft:red_mushroom":33,"minecraft:red_wool":8}}}"#).unwrap();
        std::fs::write(dir.path().join("usercache.json"), format!(r#"[{{"name":"pimpalicious_ho_","uuid":"{uuid}"}}]"#)).unwrap();
        let facts = read(dir.path(), "world").unwrap();
        assert_eq!(facts.game_rules["doTileDrops"], "true");
        assert_eq!(facts.data_packs_enabled, vec!["vanilla", "aged"]);
        let player = &facts.players[0];
        assert_eq!((player.name.as_str(), player.game_mode.as_deref(), player.mined_total, player.picked_up_total), ("pimpalicious_ho_", Some("survival"), 98, 41));
        assert_eq!(player.mined[1], ("mushroom_stem".to_string(), 12, Some("Silk Touch".to_string())));
        assert_eq!(player.mined[2], ("red_wool".to_string(), 8, None));
    }

    #[test]
    fn search_reaches_into_mod_jars_data_packs_and_configs() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("mods")).unwrap();
        std::fs::create_dir_all(dir.path().join("config")).unwrap();
        let mut jar = zip::ZipWriter::new(std::fs::File::create(dir.path().join("mods/mine-treasure.jar")).unwrap());
        jar.start_file("data/mt/functions/treasure/delete.mcfunction", zip::write::SimpleFileOptions::default()).unwrap();
        jar.write_all(b"kill @e[type=item,distance=..0.8]\n").unwrap();
        jar.start_file("assets/mt/lang/en_us.json", zip::write::SimpleFileOptions::default()).unwrap();
        jar.write_all(b"{\"kill @e[type=item\": \"not data\"}").unwrap();
        jar.finish().unwrap();
        std::fs::write(dir.path().join("config/levelz.json5"), "\"healthBase\": 6.0,\n").unwrap();
        let (hits, more) = search(dir.path(), "KILL @e[type=item");
        assert_eq!(hits, vec!["mine-treasure.jar!data/mt/functions/treasure/delete.mcfunction: kill @e[type=item,distance=..0.8]"]);
        assert!(!more);
        assert_eq!(search(dir.path(), "healthbase").0, vec!["config/levelz.json5: \"healthBase\": 6.0,"]);
    }
}
