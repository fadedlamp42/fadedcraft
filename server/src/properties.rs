//! server.properties: reading it without losing a line, a schema for the
//! settings people actually change (type, range, plain-words meaning), and
//! validation, so a value minecraft would reject can never be saved.
//!
//! fadedcraft owns the file (itzg is told SKIP_SERVER_PROPERTIES), writes
//! the few keys it depends on before every launch, and leaves every other
//! key exactly as the person or minecraft last wrote it.

use serde::Serialize;

use crate::error::{AppError, AppResult};

/// keys fadedcraft sets on every launch; shown read-only, never editable
pub const MANAGED_KEYS: &[&str] = &["server-port", "enable-rcon", "rcon.port", "rcon.password", "query.port", "enable-query"];
pub const RCON_PORT: u16 = 25575;

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Kind {
    Boolean,
    Integer { min: i64, max: i64 },
    Choice { options: &'static [&'static str] },
    Text,
}

#[derive(Clone, Debug, Serialize)]
pub struct Setting {
    pub key: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    #[serde(flatten)]
    pub kind: Kind,
    pub default: &'static str,
    /// only takes effect when a new world is generated
    pub new_world_only: bool,
    pub group: &'static str,
}

const fn setting(key: &'static str, label: &'static str, group: &'static str, kind: Kind, default: &'static str, help: &'static str) -> Setting {
    Setting { key, label, help, kind, default, new_world_only: false, group }
}

const fn world_setting(key: &'static str, label: &'static str, kind: Kind, default: &'static str, help: &'static str) -> Setting {
    Setting { key, label, help, kind, default, new_world_only: true, group: "World" }
}

pub const SCHEMA: &[Setting] = &[
    setting("motd", "Server list message", "Basics", Kind::Text, "A Minecraft Server", "The line players see under the server's name in their multiplayer list."),
    setting("max-players", "Player limit", "Basics", Kind::Integer { min: 1, max: 500 }, "20", "How many people can be online at once."),
    setting("gamemode", "Game mode", "Gameplay", Kind::Choice { options: &["survival", "creative", "adventure", "spectator"] }, "survival", "What mode new players start in. Survival is the normal game; creative gives unlimited blocks and flight."),
    setting("force-gamemode", "Force game mode", "Gameplay", Kind::Boolean, "false", "Put every player back into the game mode above each time they join."),
    setting("difficulty", "Difficulty", "Gameplay", Kind::Choice { options: &["peaceful", "easy", "normal", "hard"] }, "easy", "How dangerous mobs are. Peaceful removes hostile mobs entirely."),
    setting("hardcore", "Hardcore", "Gameplay", Kind::Boolean, "false", "One life: players who die become spectators. Also locks difficulty to hard."),
    setting("pvp", "Player vs player", "Gameplay", Kind::Boolean, "true", "Whether players can hurt each other."),
    setting("allow-flight", "Allow flight", "Gameplay", Kind::Boolean, "false", "Let survival players fly without being kicked. Turn this on when a mod adds jetpacks or flying, or the server will kick them for cheating."),
    setting("spawn-monsters", "Spawn monsters", "Gameplay", Kind::Boolean, "true", "Whether hostile mobs appear at night and in caves."),
    setting("allow-nether", "Allow the Nether", "Gameplay", Kind::Boolean, "true", "Whether Nether portals work."),
    setting("enable-command-block", "Command blocks", "Gameplay", Kind::Boolean, "false", "Let command blocks run. Map makers need this; most worlds do not."),
    setting("spawn-protection", "Spawn protection radius", "Gameplay", Kind::Integer { min: 0, max: 256 }, "16", "Blocks around spawn that only operators can change. 0 turns it off."),
    setting("view-distance", "View distance", "Performance", Kind::Integer { min: 3, max: 32 }, "10", "How many chunks (16-block squares) around each player the server sends. Lower it if the server lags."),
    setting("simulation-distance", "Simulation distance", "Performance", Kind::Integer { min: 3, max: 32 }, "10", "How far from players crops grow and mobs move. Lower it first when the server lags."),
    setting("max-tick-time", "Watchdog timeout (ms)", "Performance", Kind::Integer { min: -1, max: 600000 }, "60000", "If one game tick takes longer than this, the server assumes it froze and stops itself. -1 turns the watchdog off, which heavy modpacks sometimes need while generating the world."),
    setting("entity-broadcast-range-percentage", "Entity visibility range (%)", "Performance", Kind::Integer { min: 10, max: 1000 }, "100", "How far away players can see mobs and items, as a percentage of normal."),
    setting("white-list", "Whitelist", "Access", Kind::Boolean, "false", "Only players on the whitelist can join. Add them with the console command: whitelist add <name>."),
    setting("enforce-whitelist", "Kick non-whitelisted players", "Access", Kind::Boolean, "false", "When the whitelist turns on, kick anyone online who is not on it."),
    setting("online-mode", "Check Minecraft accounts", "Access", Kind::Boolean, "true", "Verify every player owns Minecraft with Mojang. Keep this on: turning it off lets anyone join under any name."),
    setting("player-idle-timeout", "Idle kick (minutes)", "Access", Kind::Integer { min: 0, max: 1440 }, "0", "Kick players who do nothing for this long. 0 never kicks."),
    setting("level-name", "World folder", "World", Kind::Text, "world", "The folder the world lives in. Changing it starts (or switches to) a different world; the old one is kept."),
    world_setting("level-seed", "Seed", Kind::Text, "", "The number the world is generated from. The same seed makes the same terrain. Empty picks a random one."),
    world_setting("level-type", "World type", Kind::Choice { options: &["minecraft:normal", "minecraft:flat", "minecraft:large_biomes", "minecraft:amplified", "minecraft:single_biome_surface"] }, "minecraft:normal", "The shape of new terrain: normal, flat, huge biomes, or amplified mountains."),
    world_setting("generate-structures", "Generate structures", Kind::Boolean, "true", "Villages, temples and other built structures in new terrain."),
    world_setting("initial-enabled-packs", "Data packs for a new world", Kind::Text, "vanilla", "Only read when the world is first created. After that the world itself remembers which data packs are on (in level.dat), and packs from removed mods drop out on their own, so editing this does nothing to an existing world."),
    world_setting("initial-disabled-packs", "Data packs off in a new world", Kind::Text, "", "Only read when the world is first created; an existing world keeps its own list. Editing it does nothing to a world that already exists."),
];

/// the file as lines, so saving changes only the lines whose values changed
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PropertiesFile {
    lines: Vec<String>,
}

impl PropertiesFile {
    pub fn parse(text: &str) -> Self {
        PropertiesFile { lines: text.lines().map(String::from).collect() }
    }

    pub fn get(&self, key: &str) -> Option<String> {
        self.lines.iter().find_map(|line| split(line).filter(|(name, _)| *name == key).map(|(_, value)| unescape(value)))
    }

    pub fn entries(&self) -> Vec<(String, String)> {
        self.lines.iter().filter_map(|line| split(line).map(|(key, value)| (key.to_string(), unescape(value)))).collect()
    }

    pub fn set(&mut self, key: &str, value: &str) {
        let rendered = format!("{key}={}", escape(value));
        match self.lines.iter_mut().find(|line| split(line).map(|(name, _)| name == key).unwrap_or(false)) {
            Some(line) => *line = rendered,
            None => self.lines.push(rendered),
        }
    }

    pub fn render(&self) -> String {
        let mut text = self.lines.join("\n");
        text.push('\n');
        text
    }
}

fn split(line: &str) -> Option<(&str, &str)> {
    let trimmed = line.trim_start();
    if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('!') {
        return None;
    }
    let (key, value) = trimmed.split_once('=')?;
    Some((key.trim(), value))
}

/// java properties escape ':' '=' and '\'; minecraft writes `minecraft\:normal`
fn unescape(value: &str) -> String {
    let mut plain = String::with_capacity(value.len());
    let mut characters = value.chars();
    while let Some(character) = characters.next() {
        if character == '\\' {
            if let Some(next) = characters.next() {
                plain.push(match next {
                    'n' => '\n',
                    't' => '\t',
                    other => other,
                });
            }
            continue;
        }
        plain.push(character);
    }
    plain
}

fn escape(value: &str) -> String {
    value.replace('\\', "\\\\").replace(':', "\\:").replace('=', "\\=").replace('\n', "\\n")
}

/// the error a person should see for a value, or None when minecraft accepts it
pub fn invalid(key: &str, value: &str) -> Option<String> {
    if MANAGED_KEYS.contains(&key) {
        return Some(format!("{key} is managed by fadedcraft (it is how the server is reached), so it cannot be changed here"));
    }
    if key.is_empty() || key.contains(char::is_whitespace) || key.contains('=') {
        return Some(format!("\"{key}\" is not a valid setting name"));
    }
    let setting = SCHEMA.iter().find(|setting| setting.key == key)?;
    match setting.kind {
        Kind::Boolean if value != "true" && value != "false" => Some(format!("{} must be on or off", setting.label)),
        Kind::Integer { min, max } => match value.trim().parse::<i64>() {
            Ok(number) if number < min || number > max => Some(format!("{} must be between {min} and {max}", setting.label)),
            Ok(_) => None,
            Err(_) => Some(format!("{} must be a whole number", setting.label)),
        },
        Kind::Choice { options } if !options.contains(&value) => Some(format!("{} must be one of: {}", setting.label, options.join(", "))),
        Kind::Text if setting.key == "level-name" && (value.is_empty() || value.contains(['/', '\\', '.'])) => {
            Some("World folder must be a plain folder name".into())
        }
        Kind::Text if value.contains('\n') => Some(format!("{} must be one line", setting.label)),
        _ => None,
    }
}

/// apply edits only when every one of them is valid; nothing is half-saved
pub fn apply_edits(file: &mut PropertiesFile, edits: &[(String, String)]) -> AppResult<()> {
    let problems: Vec<String> = edits.iter().filter_map(|(key, value)| invalid(key, value)).collect();
    if !problems.is_empty() {
        return Err(AppError::BadRequest(problems.join("; ")));
    }
    for (key, value) in edits {
        file.set(key, value);
    }
    Ok(())
}

/// the keys fadedcraft relies on, written before every launch; a missing
/// motd is filled once, after that it is the person's
pub fn prepare_for_launch(file: &mut PropertiesFile, rcon_password: &str, default_motd: &str) {
    file.set("server-port", "25565");
    file.set("enable-rcon", "true");
    file.set("rcon.port", &RCON_PORT.to_string());
    file.set("rcon.password", rcon_password);
    if file.get("motd").is_none() {
        file.set("motd", default_motd);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "#Minecraft server properties\n#Mon Dec 01 2026\nmotd=old\nlevel-type=minecraft\\:normal\nview-distance=10\n";

    #[test]
    fn editing_keeps_comments_order_and_escapes() {
        let mut file = PropertiesFile::parse(SAMPLE);
        assert_eq!(file.get("level-type").as_deref(), Some("minecraft:normal"));
        apply_edits(&mut file, &[("view-distance".into(), "8".into()), ("level-type".into(), "minecraft:flat".into())]).unwrap();
        let text = file.render();
        assert!(text.starts_with("#Minecraft server properties\n#Mon Dec 01 2026\nmotd=old\n"));
        assert!(text.contains("level-type=minecraft\\:flat\n"));
        assert!(text.contains("view-distance=8\n"));
    }

    #[test]
    fn invalid_values_are_refused_and_nothing_is_written() {
        let mut file = PropertiesFile::parse(SAMPLE);
        let result = apply_edits(&mut file, &[("view-distance".into(), "8".into()), ("difficulty".into(), "nightmare".into())]);
        assert!(result.unwrap_err().to_string().contains("Difficulty must be one of"));
        assert_eq!(file.get("view-distance").as_deref(), Some("10"), "the valid edit was not applied either");
        assert!(invalid("view-distance", "99").is_some());
        assert!(invalid("pvp", "yes").is_some());
        assert!(invalid("rcon.password", "x").is_some());
        assert!(invalid("some-mod-setting", "anything").is_none(), "unknown keys pass through");
    }

    #[test]
    fn launch_preparation_sets_managed_keys_and_keeps_a_chosen_motd() {
        let mut file = PropertiesFile::parse(SAMPLE);
        prepare_for_launch(&mut file, "secret", "fresh");
        assert_eq!(file.get("enable-rcon").as_deref(), Some("true"));
        assert_eq!(file.get("rcon.password").as_deref(), Some("secret"));
        assert_eq!(file.get("motd").as_deref(), Some("old"));
        let mut empty = PropertiesFile::default();
        prepare_for_launch(&mut empty, "secret", "fresh");
        assert_eq!(empty.get("motd").as_deref(), Some("fresh"));
    }
}
