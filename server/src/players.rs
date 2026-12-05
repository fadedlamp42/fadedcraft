//! what a world remembers about each player that a pack change does not undo.
//!
//! mods write player stats into the player's own save file: LevelZ set Aged's
//! max health to 6 (three hearts) with its `healthBase`, and after LevelZ was
//! removed the player still had three hearts, because nothing puts a vanilla
//! attribute back. this reads every player file (gzip NBT,
//! `world/playerdata/<uuid>.dat`), reports vanilla attributes whose base value
//! differs from vanilla with the config file that most likely set it, and
//! resets them: by editing the file while the player is offline, or as console
//! commands while they are online (the server would overwrite an edited file).

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use fastnbt::Value;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use serde::Serialize;

/// the base value of every vanilla player attribute (1.17 to 1.20.4 names)
pub const VANILLA: &[(&str, f64, &str)] = &[
    ("minecraft:generic.max_health", 20.0, "max health"),
    ("minecraft:generic.movement_speed", 0.1, "walking speed"),
    ("minecraft:generic.attack_damage", 1.0, "attack damage"),
    ("minecraft:generic.attack_speed", 4.0, "attack speed"),
    ("minecraft:generic.armor", 0.0, "armor"),
    ("minecraft:generic.armor_toughness", 0.0, "armor toughness"),
    ("minecraft:generic.knockback_resistance", 0.0, "knockback resistance"),
    ("minecraft:generic.luck", 0.0, "luck"),
];

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Changed {
    pub attribute: String,
    /// "max health"
    pub label: String,
    pub base: f64,
    pub vanilla: f64,
    /// the config file that most likely set it ("config/levelz.json5: \"healthBase\": 6.0"), when one is found
    pub likely_source: Option<String>,
}

impl Changed {
    /// "max health is 6 (vanilla 20)", with hearts for health
    pub fn describe(&self) -> String {
        let hearts = |value: f64| if self.attribute.ends_with("max_health") { format!(" ({} hearts)", value / 2.0) } else { String::new() };
        format!("{} is {}{} instead of {}{}", self.label, self.base, hearts(self.base), self.vanilla, hearts(self.vanilla))
    }

    /// the console command that puts it back while the player is online
    pub fn reset_command(&self, player: &str) -> String {
        format!("attribute {player} {} base set {}", self.attribute, self.vanilla)
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct PlayerStats {
    pub uuid: String,
    /// from usercache.json; the uuid when the server never cached a name
    pub name: String,
    pub changed: Vec<Changed>,
}

pub(crate) fn read_nbt(path: &Path) -> anyhow::Result<Value> {
    let mut bytes = Vec::new();
    GzDecoder::new(std::fs::File::open(path)?).read_to_end(&mut bytes)?;
    Ok(fastnbt::from_bytes(&bytes)?)
}

fn write_nbt(path: &Path, value: &Value) -> anyhow::Result<()> {
    let bytes = fastnbt::to_bytes(value)?;
    let partial = path.with_extension("dat.fadedcraft-partial");
    let mut encoder = GzEncoder::new(std::fs::File::create(&partial)?, Compression::default());
    encoder.write_all(&bytes)?;
    encoder.finish()?.sync_all()?;
    std::fs::rename(&partial, path)?;
    Ok(())
}

fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Double(number) => Some(*number),
        Value::Float(number) => Some(*number as f64),
        Value::Int(number) => Some(*number as f64),
        _ => None,
    }
}

fn attributes(root: &Value) -> Vec<(String, f64)> {
    let Value::Compound(root) = root else { return vec![] };
    let Some(Value::List(list)) = root.get("Attributes") else { return vec![] };
    list.iter()
        .filter_map(|attribute| match attribute {
            Value::Compound(fields) => match (fields.get("Name"), fields.get("Base").and_then(number)) {
                (Some(Value::String(name)), Some(base)) => Some((name.clone(), base)),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// vanilla attributes whose base differs from vanilla
pub fn changed_attributes(root: &Value) -> Vec<Changed> {
    attributes(root)
        .into_iter()
        .filter_map(|(name, base)| {
            let (_, vanilla, label) = VANILLA.iter().find(|(key, _, _)| *key == name)?;
            ((base - vanilla).abs() > 1e-6).then(|| Changed { attribute: name, label: label.to_string(), base, vanilla: *vanilla, likely_source: None })
        })
        .collect()
}

/// a config line naming the attribute's word ("health") with the same number: the likely culprit
pub fn likely_source(config_files: &[(String, String)], changed: &Changed) -> Option<String> {
    // the words of the attribute's own name: "movement" and "speed" for generic.movement_speed
    // ("max" says nothing: "max throughput ~6%" in a comment once matched three hearts)
    let words: Vec<&str> = changed.attribute.rsplit('.').next().unwrap_or("").split('_').filter(|word| word.len() > 2 && *word != "max").collect();
    // the number exactly as configs write it: 0.09 never matches 0.1, and 6 also matches 6.0
    let mut value_forms = vec![format!("{}", changed.base)];
    if changed.base.fract() == 0.0 {
        value_forms.push(format!("{:.1}", changed.base));
    }
    config_files.iter().find_map(|(name, text)| {
        text.lines().find_map(|line| {
            let lower = line.to_lowercase();
            // comments explain settings; they never set one
            if ["#", "//", ";"].iter().any(|mark| lower.trim_start().starts_with(mark)) {
                return None;
            }
            let mentions = words.iter().any(|word| lower.contains(word)) && value_forms.iter().any(|form| lower.split(|c: char| !(c.is_ascii_digit() || c == '.')).any(|token| token == form));
            mentions.then(|| format!("{name}: {}", line.trim()))
        })
    })
}

/// small top-level files in config/, which is where a mod's starting-stat setting lives
fn config_files(server_directory: &Path) -> Vec<(String, String)> {
    std::fs::read_dir(server_directory.join("config"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.metadata().map(|meta| meta.is_file() && meta.len() < 256 * 1024).unwrap_or(false))
        .filter_map(|entry| Some((format!("config/{}", entry.file_name().to_string_lossy()), std::fs::read_to_string(entry.path()).ok()?)))
        .collect()
}

pub(crate) fn names(server_directory: &Path) -> HashMap<String, String> {
    let text = std::fs::read_to_string(server_directory.join("usercache.json")).unwrap_or_default();
    let entries: Vec<serde_json::Value> = serde_json::from_str(&text).unwrap_or_default();
    entries.iter().filter_map(|entry| Some((entry["uuid"].as_str()?.to_string(), entry["name"].as_str()?.to_string()))).collect()
}

pub(crate) fn player_files(world: &Path) -> Vec<(String, PathBuf)> {
    let mut files: Vec<(String, PathBuf)> = std::fs::read_dir(world.join("playerdata"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "dat"))
        .filter_map(|path| Some((path.file_stem()?.to_string_lossy().into_owned(), path)))
        .collect();
    files.sort();
    files
}

/// every player of a server's world, with the vanilla stats a mod changed
pub fn inspect(server_directory: &Path, world_folder: &str) -> Vec<PlayerStats> {
    let world = server_directory.join(world_folder);
    let names = names(server_directory);
    let configs = config_files(server_directory);
    player_files(&world)
        .into_iter()
        .filter_map(|(uuid, path)| {
            let root = read_nbt(&path).ok()?;
            let changed = changed_attributes(&root).into_iter().map(|changed| Changed { likely_source: likely_source(&configs, &changed), ..changed }).collect();
            Some(PlayerStats { name: names.get(&uuid).cloned().unwrap_or_else(|| uuid.clone()), uuid, changed })
        })
        .collect()
}

/// put every changed vanilla attribute of one offline player back to vanilla, in the file; returns what changed.
/// a copy of the file is kept beside it first
pub fn reset_file(path: &Path) -> anyhow::Result<Vec<Changed>> {
    let mut root = read_nbt(path)?;
    let changed = changed_attributes(&root);
    if changed.is_empty() {
        return Ok(changed);
    }
    std::fs::copy(path, path.with_extension("dat.before-fadedcraft-reset"))?;
    if let Value::Compound(fields) = &mut root {
        if let Some(Value::List(list)) = fields.get_mut("Attributes") {
            for attribute in list.iter_mut() {
                let Value::Compound(attribute) = attribute else { continue };
                let Some(Value::String(name)) = attribute.get("Name") else { continue };
                if let Some((_, vanilla, _)) = VANILLA.iter().find(|(key, _, _)| key == name) {
                    attribute.insert("Base".into(), Value::Double(*vanilla));
                }
            }
        }
    }
    write_nbt(path, &root)?;
    Ok(changed)
}

/// reset one player's (or every player's) changed stats in a world that is not running; returns "name: what" lines
pub fn reset_offline(server_directory: &Path, world_folder: &str, only: Option<&str>) -> anyhow::Result<Vec<String>> {
    let names = names(server_directory);
    let mut done = Vec::new();
    for (uuid, path) in player_files(&server_directory.join(world_folder)) {
        let name = names.get(&uuid).cloned().unwrap_or_else(|| uuid.clone());
        if only.is_some_and(|wanted| !wanted.eq_ignore_ascii_case(&name) && wanted != uuid) {
            continue;
        }
        for changed in reset_file(&path)? {
            done.push(format!("{name}: {} reset to {}", changed.label, changed.vanilla));
        }
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// a player file shaped like aged's: max health base 6 after LevelZ, plus an unrelated modded attribute
    fn player(max_health: f64) -> Value {
        player_with(max_health, 0.1)
    }

    fn player_with(max_health: f64, speed: f64) -> Value {
        let attribute = |name: &str, base: f64| Value::Compound(HashMap::from([("Name".to_string(), Value::String(name.into())), ("Base".to_string(), Value::Double(base))])) ;
        Value::Compound(HashMap::from([
            ("Health".to_string(), Value::Float(6.0)),
            ("XpLevel".to_string(), Value::Int(30)),
            ("Attributes".to_string(), Value::List(vec![
                attribute("minecraft:generic.max_health", max_health),
                attribute("minecraft:generic.movement_speed", speed),
                attribute("combatroll:generic.rolls", 1.0),
            ])),
        ]))
    }

    fn world_with(uuid: &str, root: &Value) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("world/playerdata")).unwrap();
        std::fs::create_dir_all(dir.path().join("config")).unwrap();
        write_nbt(&dir.path().join(format!("world/playerdata/{uuid}.dat")), root).unwrap();
        std::fs::write(dir.path().join("usercache.json"), format!(r#"[{{"name":"fadedlamp42","uuid":"{uuid}","expiresOn":"x"}}]"#)).unwrap();
        // what aged's leftover levelz config says, and a cart mod whose -0.1 must not be blamed for 0.09
        std::fs::write(dir.path().join("config/levelz.json5"), "{\n\t\"healthBase\": 6.0,\n\t\"healthBonus\": 1.0,\n\t\"movementBase\": 0.09,\n}\n").unwrap();
        std::fs::write(dir.path().join("config/aaa-niftycarts-common.toml"), "pull_speed = -0.1\n").unwrap();
        // and a comment that once matched "max" and "6"
        std::fs::write(dir.path().join("config/aaa-DistantHorizons.toml"), "# At max throughput: ~16k saves per sec, ~6% disk usage\n").unwrap();
        dir
    }

    const UUID: &str = "d1eee12c-d7ff-491f-b30b-c7cd61d12130";

    #[test]
    fn three_hearts_left_by_a_removed_mod_are_found_with_their_likely_source() {
        let dir = world_with(UUID, &player(6.0));
        let players = inspect(dir.path(), "world");
        assert_eq!(players.len(), 1);
        assert_eq!(players[0].name, "fadedlamp42");
        let changed = &players[0].changed;
        assert_eq!(changed.len(), 1, "walking speed is vanilla and a modded attribute is not ours to judge");
        assert_eq!(changed[0].describe(), "max health is 6 (3 hearts) instead of 20 (10 hearts)");
        assert_eq!(changed[0].likely_source.as_deref(), Some("config/levelz.json5: \"healthBase\": 6.0,"));
        assert_eq!(changed[0].reset_command("fadedlamp42"), "attribute fadedlamp42 minecraft:generic.max_health base set 20");
    }

    #[test]
    fn an_offline_reset_fixes_the_file_keeps_everything_else_and_a_copy() {
        let dir = world_with(UUID, &player(6.0));
        let done = reset_offline(dir.path(), "world", Some("fadedlamp42")).unwrap();
        assert_eq!(done, vec!["fadedlamp42: max health reset to 20"]);
        let path = dir.path().join(format!("world/playerdata/{UUID}.dat"));
        let root = read_nbt(&path).unwrap();
        assert!(changed_attributes(&root).is_empty());
        let Value::Compound(fields) = &root else { panic!() };
        assert_eq!(fields.get("XpLevel"), Some(&Value::Int(30)), "nothing else in the file moved");
        assert_eq!(attributes(&root).len(), 3);
        assert!(path.with_extension("dat.before-fadedcraft-reset").exists());
        // a second reset finds nothing to do
        assert!(reset_offline(dir.path(), "world", None).unwrap().is_empty());
    }

    #[test]
    fn a_number_is_matched_exactly_so_the_right_config_is_blamed() {
        let dir = world_with(UUID, &player_with(6.0, 0.09));
        let changed = &inspect(dir.path(), "world")[0].changed;
        let speed = changed.iter().find(|changed| changed.label == "walking speed").unwrap();
        assert_eq!(speed.likely_source.as_deref(), Some("config/levelz.json5: \"movementBase\": 0.09,"));
    }

    #[test]
    fn a_vanilla_player_has_nothing_to_report() {
        let dir = world_with(UUID, &player(20.0));
        assert!(inspect(dir.path(), "world")[0].changed.is_empty());
        assert!(reset_offline(dir.path(), "world", Some("someone-else")).unwrap().is_empty());
    }

    /// against a real player file: FADEDCRAFT_PLAYER_FILE=/path/to/<uuid>.dat cargo test -- --ignored real_player_file
    #[test]
    #[ignore]
    fn real_player_file() {
        let source = std::env::var("FADEDCRAFT_PLAYER_FILE").expect("set FADEDCRAFT_PLAYER_FILE");
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("player.dat");
        std::fs::copy(&source, &path).unwrap();
        let before = read_nbt(&path).unwrap();
        println!("changed: {:?}", changed_attributes(&before));
        let done = reset_file(&path).unwrap();
        println!("reset: {done:?}");
        let after = read_nbt(&path).unwrap();
        assert!(changed_attributes(&after).is_empty());
        // every field but the reset bases is identical
        let (Value::Compound(before), Value::Compound(after)) = (before, after) else { panic!() };
        assert_eq!(before.len(), after.len());
        for (key, value) in &before {
            if key != "Attributes" {
                assert_eq!(Some(value), after.get(key), "{key} changed");
            }
        }
    }
}
