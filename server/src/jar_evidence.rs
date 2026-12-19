//! what a mod jar shows about itself, read mechanically, before any model
//! looks at it (piece 5 of the 12-18 plan).
//!
//! - its own description and dependencies (`fabric.mod.json`, `quilt.mod.json`,
//!   `META-INF/mods.toml`)
//! - what it adds: items, blocks and creatures by their English names (the
//!   `en_us.json` lang file), and counts of recipes, loot tables, advancements
//!   and world generation files under `data/`
//! - which parts of Minecraft it patches: its mixin classes and the targets
//!   its refmap names ("PlayerEntity.tick", "Biome.getGrassColorAt")
//! - which game mechanics it touches, per mechanic: how many of its classes are
//!   named for it, how many mention it, and which patches point at it
//!
//! the overlap check (`mod_reports::overlaps`) only believes a mechanic the
//! model names when this evidence backs it, so a guess never warns. measured
//! on Aged r51 (12-19): "temperature" is named in 8 of EnvironmentZ's 60
//! classes and mentioned in 8 of Fabric Seasons' 55; Lithium mentions it too
//! (biome caching), which is why a mention alone is weak evidence.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Read};

use regex::bytes::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// the mechanics a player feels everywhere at once; the same list the model must choose from
pub const MECHANICS: &[(&str, &str)] = &[
    ("temperature", r"(?i)temperature|frostbite|hypotherm|heatstroke|freezing"),
    ("thirst", r"(?i)thirst|hydrat"),
    ("hunger", r"HungerManager|foodLevel|exhaustion|saturationLevel"),
    ("health", r"(?i)maxhealth|max_health|healthBase|GENERIC_MAX_HEALTH"),
    ("seasons", r"(?i)season"),
    ("sleep", r"trySleep|wakeUp|sleepTimer|isSleeping"),
    ("stamina", r"(?i)stamina"),
    ("time", r"setTimeOfDay|timeOfDay|doDaylightCycle"),
    ("weather", r"(?i)precipitation|isRaining|setWeather|thunder"),
    ("spawning", r"SpawnHelper|NaturalSpawner|SpawnRestriction|spawnGroup"),
    ("damage", r"DamageSource|damageTypes|applyDamage"),
];

/// mechanics that no class text shows but a folder does
const WORLDGEN_FOLDERS: &[&str] = &["worldgen", "structures", "structure", "dimension", "dimension_type"];

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct MechanicEvidence {
    pub mechanic: String,
    /// classes or files whose own name says it ("TemperatureManager")
    pub named: usize,
    /// classes whose code mentions it
    pub mentioned: usize,
    /// patches of Minecraft that point at it
    pub patches: Vec<String>,
}

impl MechanicEvidence {
    /// strong enough to believe a model that says the mod changes this
    pub fn backs_a_claim(&self) -> bool {
        self.named > 0 || !self.patches.is_empty() || self.mentioned >= 2
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Evidence {
    pub mod_ids: Vec<String>,
    pub name: Option<String>,
    pub description: Option<String>,
    /// client, server or * (both)
    pub environment: Option<String>,
    /// mod ids it needs, and mods it says go well with it (companions, not rivals)
    pub depends: Vec<String>,
    pub companions: Vec<String>,
    pub items: usize,
    pub blocks: usize,
    pub creatures: usize,
    /// English names of what it adds, up to 40
    pub names: Vec<String>,
    /// files under data/<namespace>/<kind>/, by kind (recipes, loot_tables, worldgen...)
    pub data: BTreeMap<String, usize>,
    pub classes: usize,
    /// Minecraft classes and methods its mixins patch
    pub patches: Vec<String>,
    pub mechanics: Vec<MechanicEvidence>,
    /// config files it ships defaults for
    pub configs: Vec<String>,
}

fn file_name_of(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// "Lnet/minecraft/entity/player/PlayerEntity;tick()V" -> "PlayerEntity.tick"
fn readable_target(key: &str, mixin_class: &str) -> Option<String> {
    let target_from_mixin = || file_name_of(mixin_class).trim_end_matches("Mixin").trim_end_matches("Accessor").trim_end_matches("Invoker").to_string();
    if let Some(rest) = key.strip_prefix('L') {
        let (class, member) = rest.split_once(';')?;
        let member = member.split(['(', ':']).next().unwrap_or(member);
        return Some(format!("{}.{member}", file_name_of(class)));
    }
    let member = key.split(['(', ':']).next().unwrap_or(key);
    // a bare intermediary name says nothing a person can read
    if member.starts_with("method_") || member.starts_with("field_") || member.is_empty() {
        return Some(target_from_mixin());
    }
    Some(format!("{}.{member}", target_from_mixin()))
}

fn ids_of(table: Option<&Value>) -> Vec<String> {
    let mut ids: Vec<String> = table.and_then(Value::as_object).map(|object| object.keys().cloned().collect()).unwrap_or_default();
    ids.retain(|id| !["minecraft", "java", "fabricloader", "fabric", "fabric-api", "quilt_loader"].contains(&id.as_str()));
    ids
}

fn read_metadata(evidence: &mut Evidence, path: &str, bytes: &[u8]) {
    if path == "fabric.mod.json" || path == "quilt.mod.json" {
        // fabric allows comments and control characters some mods ship; a broken file only costs the metadata
        let Ok(json) = serde_json::from_slice::<Value>(bytes) else { return };
        let root = json.get("quilt_loader").unwrap_or(&json);
        let meta = root.get("metadata").unwrap_or(root);
        if let Some(id) = root["id"].as_str() {
            evidence.mod_ids.push(id.to_string());
        }
        evidence.name = meta["name"].as_str().map(String::from);
        evidence.description = meta["description"].as_str().map(|text| text.chars().take(600).collect());
        evidence.environment = json["environment"].as_str().map(String::from);
        evidence.depends = ids_of(json.get("depends"));
        evidence.companions = [ids_of(json.get("recommends")), ids_of(json.get("suggests"))].concat();
    }
    if path == "META-INF/mods.toml" {
        let text = String::from_utf8_lossy(bytes);
        let field = |key: &str| text.lines().find_map(|line| line.trim().strip_prefix(key).and_then(|rest| rest.trim().strip_prefix('=')).map(|value| value.trim().trim_matches('"').to_string()));
        evidence.mod_ids.extend(field("modId"));
        evidence.name = field("displayName");
        evidence.description = field("description").map(|text| text.chars().take(600).collect());
    }
}

/// English names of items, blocks and creatures from one en_us.json
fn read_lang(evidence: &mut Evidence, bytes: &[u8]) {
    let Ok(Value::Object(entries)) = serde_json::from_slice::<Value>(bytes) else { return };
    // "item.vinery.red_wine" is a thing; "item.vinery.red_wine.tooltip" is words about it
    let things = entries.iter().filter(|(key, _)| key.split('.').count() == 3);
    for (key, value) in things {
        let kind = key.split('.').next().unwrap_or("");
        if kind == "item" {
            evidence.items += 1;
        }
        if kind == "block" {
            evidence.blocks += 1;
        }
        if kind == "entity" {
            evidence.creatures += 1;
        }
        let is_named_thing = ["item", "block", "entity"].contains(&kind);
        if is_named_thing && evidence.names.len() < 40 {
            evidence.names.extend(value.as_str().map(String::from));
        }
    }
}

/// targets a refmap names, readable
fn read_refmap(bytes: &[u8]) -> Vec<String> {
    let Ok(json) = serde_json::from_slice::<Value>(bytes) else { return vec![] };
    let mut targets = BTreeSet::new();
    for (mixin_class, mappings) in json["mappings"].as_object().into_iter().flatten() {
        for key in mappings.as_object().into_iter().flatten().map(|(key, _)| key) {
            targets.extend(readable_target(key, mixin_class));
        }
    }
    targets.into_iter().collect()
}

/// what reading the entries found so far, before it is summed up
#[derive(Default)]
struct Tally {
    named: BTreeMap<&'static str, usize>,
    mentioned: BTreeMap<&'static str, usize>,
    patches: BTreeSet<String>,
}

/// the entries worth opening: code, json, and forge's metadata
fn is_worth_reading(path: &str) -> bool {
    path.ends_with(".class") || path.ends_with(".json") || path == "META-INF/mods.toml"
}

/// read one entry of the jar into the evidence
fn read_entry(archive: &mut zip::ZipArchive<Cursor<&[u8]>>, index: usize, patterns: &[(&'static str, Regex)], evidence: &mut Evidence, tally: &mut Tally) {
    let Ok(mut file) = archive.by_index(index) else { return };
    let path = file.name().to_string();
    if file.is_dir() {
        return;
    }
    if path.starts_with("config/") || path.contains("/defaultconfigs/") {
        evidence.configs.push(path.clone());
    }
    // a file bigger than this is generated data, not code
    let mut bytes = Vec::new();
    if !is_worth_reading(&path) || file.size() > 4_000_000 || file.read_to_end(&mut bytes).is_err() {
        return;
    }
    read_metadata(evidence, &path, &bytes);
    if path.ends_with("/lang/en_us.json") && path.starts_with("assets/") {
        read_lang(evidence, &bytes);
    }
    if path.ends_with("refmap.json") {
        tally.patches.extend(read_refmap(&bytes));
    }
    let parts: Vec<&str> = path.split('/').collect();
    if parts.len() >= 4 && parts[0] == "data" {
        let kind = if WORLDGEN_FOLDERS.contains(&parts[2]) { "worldgen" } else { parts[2] };
        *evidence.data.entry(kind.to_string()).or_default() += 1;
    }
    if path.ends_with(".class") {
        evidence.classes += 1;
        for (mechanic, pattern) in patterns {
            if pattern.is_match(file_name_of(&path).as_bytes()) {
                *tally.named.entry(mechanic).or_default() += 1;
            }
            if pattern.is_match(&bytes) {
                *tally.mentioned.entry(mechanic).or_default() += 1;
            }
        }
    }
}

/// everything mechanical a jar shows; a jar that is not a zip shows nothing
pub fn read(jar: &[u8]) -> Evidence {
    let mut evidence = Evidence::default();
    let Ok(mut archive) = zip::ZipArchive::new(Cursor::new(jar)) else { return evidence };
    let patterns: Vec<(&'static str, Regex)> = MECHANICS.iter().map(|(name, pattern)| (*name, Regex::new(pattern).expect("pattern"))).collect();
    let mut tally = Tally::default();
    for index in 0..archive.len() {
        read_entry(&mut archive, index, &patterns, &mut evidence, &mut tally);
    }
    evidence.patches = tally.patches.into_iter().take(80).collect();
    for (mechanic, pattern) in &patterns {
        let pointing: Vec<String> = evidence.patches.iter().filter(|target| pattern.is_match(target.as_bytes())).cloned().collect();
        let found = MechanicEvidence { mechanic: mechanic.to_string(), named: tally.named.get(mechanic).copied().unwrap_or(0), mentioned: tally.mentioned.get(mechanic).copied().unwrap_or(0), patches: pointing };
        if found.named > 0 || found.mentioned > 0 || !found.patches.is_empty() {
            evidence.mechanics.push(found);
        }
    }
    if let Some(count) = evidence.data.get("worldgen").copied() {
        evidence.mechanics.push(MechanicEvidence { mechanic: "worldgen".into(), named: count, mentioned: 0, patches: vec![] });
    }
    evidence.configs.truncate(20);
    evidence
}

/// the evidence for one mechanic, if any
pub fn for_mechanic<'a>(evidence: &'a Evidence, mechanic: &str) -> Option<&'a MechanicEvidence> {
    evidence.mechanics.iter().find(|found| found.mechanic == mechanic)
}

/// the jar's own words (lang files, recipes, advancements, shipped configs) around any of these words, for
/// answering a question about the mod from what it really contains ("does Small Ships need a dockyard?")
pub fn passages(jar: &[u8], words: &[String], limit: usize) -> Vec<(String, String)> {
    let Ok(mut archive) = zip::ZipArchive::new(Cursor::new(jar)) else { return vec![] };
    let wanted: Vec<String> = words.iter().map(|word| word.to_lowercase()).filter(|word| word.chars().count() >= 3).collect();
    let is_text = |path: &str| [".json", ".toml", ".txt", ".md", ".json5", ".properties", ".cfg"].iter().any(|ending| path.ends_with(ending));
    let mut found = Vec::new();
    for index in 0..archive.len() {
        let Ok(mut file) = archive.by_index(index) else { return found };
        let path = file.name().to_string();
        let mut text = String::new();
        let readable = is_text(&path) && !path.ends_with("refmap.json") && file.size() < 400_000 && file.read_to_string(&mut text).is_ok();
        let lower = text.to_lowercase();
        let hit = wanted.iter().find_map(|word| lower.find(word.as_str()));
        if let Some(at) = hit.filter(|_| readable && found.len() < limit) {
            let start = lower[..at].char_indices().rev().nth(160).map(|(index, _)| index).unwrap_or(0);
            // lower-casing can change a non-ascii text's byte offsets; then the lower-case text is quoted
            let source = text.get(start..).filter(|_| text.len() == lower.len()).unwrap_or(&lower[start..]);
            let passage: String = source.chars().take(420).collect();
            found.push((path, passage.split_whitespace().collect::<Vec<_>>().join(" ")));
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    fn jar(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, body) in entries {
            writer.start_file(*name, SimpleFileOptions::default()).unwrap();
            writer.write_all(body).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    #[test]
    fn a_temperature_mod_shows_it_in_its_names_and_patches() {
        // the shape of EnvironmentZ 1.2.x, cut down
        let bytes = jar(&[
            ("fabric.mod.json", br#"{"id":"environmentz","name":"EnvironmentZ","description":"Adds harsh environments","environment":"*","depends":{"fabricloader":">=0.14","minecraft":"1.20.1","cloth-config":"*"},"recommends":{"seasonhud":"*"}}"#),
            ("net/environmentz/temperature/TemperatureManager.class", b"\xca\xfe\xba\xbe getTemperature freezing"),
            ("net/environmentz/item/HeatingStones.class", b"\xca\xfe\xba\xbe temperature"),
            ("environmentz-refmap.json", br#"{"mappings":{"net/environmentz/mixin/PlayerEntityMixin":{"tick":"Lnet/minecraft/class_1657;method_5773()V"},"net/environmentz/mixin/ServerPlayerEntityMixin":{"Lnet/minecraft/server/network/ServerPlayerEntity;syncedFoodLevel:I":"x"}}}"#),
            ("assets/environmentz/lang/en_us.json", br#"{"item.environmentz.heating_stones":"Heating Stones","item.environmentz.heating_stones.tooltip":"warm","block.environmentz.stove":"Stove","death.attack.freezing":"froze"}"#),
            ("data/environmentz/recipes/heating_stones.json", b"{}"),
        ]);
        let evidence = read(&bytes);
        assert_eq!(evidence.mod_ids, ["environmentz"]);
        assert_eq!(evidence.depends, ["cloth-config"], "loader and minecraft are not dependencies a person cares about");
        assert_eq!(evidence.companions, ["seasonhud"]);
        assert_eq!((evidence.items, evidence.blocks), (1, 1), "a tooltip is not an item");
        assert_eq!(evidence.names.iter().collect::<BTreeSet<_>>(), ["Heating Stones".to_string(), "Stove".to_string()].iter().collect());
        assert_eq!(evidence.data.get("recipes"), Some(&1));
        assert!(evidence.patches.contains(&"PlayerEntity.tick".to_string()), "{:?}", evidence.patches);
        assert!(evidence.patches.contains(&"ServerPlayerEntity.syncedFoodLevel".to_string()));
        let temperature = for_mechanic(&evidence, "temperature").unwrap();
        assert_eq!((temperature.named, temperature.mentioned), (1, 2));
        assert!(temperature.backs_a_claim());
    }

    #[test]
    fn one_passing_mention_does_not_back_a_claim() {
        let bytes = jar(&[("me/lithium/BiomeCache.class", b"temperature")]);
        let evidence = read(&bytes);
        let temperature = for_mechanic(&evidence, "temperature").unwrap();
        assert_eq!((temperature.named, temperature.mentioned), (0, 1));
        assert!(!temperature.backs_a_claim());
        assert_eq!(read(b"not a zip"), Evidence::default());
    }

    #[test]
    fn a_question_finds_the_jars_own_words_about_it() {
        let bytes = jar(&[
            ("assets/smallships/lang/en_us.json", br#"{"item.smallships.oak_cog":"Oak Cog","tooltip.smallships.cog":"Place it in water. No dockyard needed."}"#),
            ("data/smallships/recipes/oak_cog.json", br#"{"type":"minecraft:crafting_shaped","result":{"item":"smallships:oak_cog"}}"#),
            ("smallships-refmap.json", br#"{"mappings":{"dockyard":"x"}}"#),
        ]);
        let found = passages(&bytes, &["dockyard".into()], 5);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].0, "assets/smallships/lang/en_us.json");
        assert!(found[0].1.contains("No dockyard needed"));
    }

    #[test]
    fn world_generation_shows_in_its_data_folders() {
        let bytes = jar(&[("data/terralith/worldgen/biome/moonlight_grove.json", b"{}"), ("data/terralith/worldgen/biome/yellowstone.json", b"{}")]);
        let evidence = read(&bytes);
        assert_eq!(evidence.data.get("worldgen"), Some(&2));
        assert!(for_mechanic(&evidence, "worldgen").unwrap().backs_a_claim());
    }
}
