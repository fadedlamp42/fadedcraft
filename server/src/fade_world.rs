//! Fade investigates a server the way a person at the console would, and
//! none of it needs Apply because none of it changes the world:
//!
//! - `read_server_log`: the newest log lines, optionally only those with a word
//! - `inspect_world`: game rules, the world's data packs, each player's game
//!   mode, and what they mined versus picked up, with the blocks that never
//!   drop by hand marked (`world_facts.rs`)
//! - `search_server_files` / `read_server_file`: a phrase through every mod's
//!   bundled data, data packs and configs; then one config file
//! - `query_console`: read-only console commands (`data get`, `execute ... if`,
//!   `gamerule <name>`, `list` ...), checked by `read_only_command`
//! - `test_block_drop`: places a block high above spawn, breaks it the way
//!   mining does, counts what dropped and removes it, leaving the world as it
//!   was; proves whether a block's loot works apart from the player
//!
//! while anyone is playing, nothing here touches the world: `inspect_world`
//! reads the last autosave instead of saving (a save can stall a big world for
//! a second) and `test_block_drop` refuses.
//!
//! born on Aged (12-05), where "nothing drops" needed every one of these.

use serde::Deserialize;
use serde_json::{json, Value};

use crate::fade_tools::Outcome;
use crate::state::AppState;

fn refused(reason: impl Into<String>) -> Outcome {
    Outcome { for_model: json!({ "error": reason.into() }).to_string(), card: None }
}

fn said(value: Value) -> Outcome {
    Outcome { for_model: value.to_string(), card: None }
}

pub fn definitions() -> Vec<Value> {
    let text = |what: &str| json!({ "type": "string", "description": what });
    let tool = |name: &str, description: &str, properties: Value, required: &[&str]| {
        json!({ "type": "function", "function": { "name": name, "description": description,
            "parameters": { "type": "object", "properties": properties, "required": required } } })
    };
    vec![
        tool("read_server_log", "A server's newest log lines (up to 300), optionally only lines containing a word (case-insensitive), e.g. ERROR, a mod id, a player's name, 'loot'.",
            json!({ "server_id": text("server id"), "contains": text("optional word or phrase to keep only matching lines"), "lines": { "type": "integer", "description": "how many lines, at most 300" } }), &["server_id"]),
        tool("inspect_world", "A world's facts: game rules (doTileDrops, keepInventory...), the data packs the world actually has on, each player's game mode, and what each player mined versus picked up, with blocks that never drop by hand marked (mushroom stems, glow lichen, grass, leaves, glass...). Use it for 'nothing drops', 'items vanish', 'wrong game mode'.",
            json!({ "server_id": text("server id") }), &["server_id"]),
        tool("search_server_files", "Search a server's installed mods' bundled data (functions, loot tables, tags), its data packs and its config files for a word or phrase (case-insensitive). Finds which mod or config does something, e.g. 'kill @e[type=item', 'healthBase', 'dropLoot', a block or item id.",
            json!({ "server_id": text("server id"), "phrase": text("what to find") }), &["server_id", "phrase"]),
        tool("read_server_file", "Read one of a server's config files (config/, defaultconfigs/, kubejs/, server.properties, ops.json...), as found by search_server_files.",
            json!({ "server_id": text("server id"), "path": text("path inside the server folder, e.g. config/treechop-common.toml") }), &["server_id", "path"]),
        tool("query_console", "Run one read-only console command on a running server and get its answer: list, data get ..., execute ... if/unless ... (or execute ... run <another read-only command>), gamerule <name> (no value), time query, difficulty, seed, attribute <player> <attribute> get, scoreboard players list. Anything that would change the world is refused; propose_command is for those.",
            json!({ "server_id": text("server id"), "command": text("the command without a leading slash") }), &["server_id", "command"]),
        tool("test_block_drop", "Check whether a block's loot works apart from any player: places the block high above spawn, breaks it the way mining by hand does, reports what dropped, removes it, and leaves the world as it was. If it drops here but not for a player, something about the player or the mining (a mod like TreeChop, the wrong tool, game mode) is the cause. Only runs with nobody on the server.",
            json!({ "server_id": text("server id"), "block": text("block id, e.g. minecraft:oak_log") }), &["server_id", "block"]),
    ]
}

pub fn handles(name: &str) -> bool {
    matches!(name, "read_server_log" | "inspect_world" | "search_server_files" | "read_server_file" | "query_console" | "test_block_drop")
}

/// commands that only report; `execute` must end in a test or run another of these
const READ_ONLY_COMMANDS: &[&str] = &["list", "seed", "help"];

/// whether a console command only reads; Fade runs these without asking
pub fn read_only_command(command: &str) -> bool {
    let command = command.trim().trim_start_matches('/');
    if command.is_empty() || command.contains('\n') || command.len() > 300 {
        return false;
    }
    let words: Vec<&str> = command.split_whitespace().collect();
    let first = words[0].to_lowercase();
    match first.as_str() {
        word if READ_ONLY_COMMANDS.contains(&word) => true,
        "data" => words.get(1) == Some(&"get"),
        "gamerule" => words.len() == 2,
        "time" => words.get(1) == Some(&"query"),
        "difficulty" => words.len() == 1,
        "attribute" => matches!((words.get(3), words.get(4)), (Some(&"get"), _) | (Some(&"base"), Some(&"get"))),
        "scoreboard" => words.get(1) == Some(&"players") && matches!(words.get(2), Some(&"list") | Some(&"get")) || (words.get(1) == Some(&"objectives") && words.get(2) == Some(&"list")),
        "execute" => match words.iter().position(|word| *word == "run") {
            // "execute at X run data get ..." is read-only when what it runs is
            Some(at) => !words[..at].contains(&"store") && read_only_command(&words[at + 1..].join(" ")),
            // a test that ends the command ("execute if entity ...") only reports a count
            None => words.iter().any(|word| *word == "if" || *word == "unless") && !words.contains(&"store"),
        },
        _ => false,
    }
}

/// a block id that is safe to put into a command
fn plain_block_id(block: &str) -> Option<String> {
    let block = block.trim();
    let valid = !block.is_empty() && block.len() < 100 && block.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, ':' | '_' | '.' | '/' | '-'));
    valid.then(|| if block.contains(':') { block.to_string() } else { format!("minecraft:{block}") })
}

#[derive(Deserialize)]
struct LogArgs {
    server_id: String,
    contains: Option<String>,
    lines: Option<usize>,
}

#[derive(Deserialize)]
struct ServerArgs {
    server_id: String,
}

#[derive(Deserialize)]
struct SearchArgs {
    server_id: String,
    phrase: String,
}

#[derive(Deserialize)]
struct FileArgs {
    server_id: String,
    path: String,
}

#[derive(Deserialize)]
struct CommandArgs {
    server_id: String,
    command: String,
}

#[derive(Deserialize)]
struct BlockArgs {
    server_id: String,
    block: String,
}

/// the place the drop test uses: the top of the world above spawn, where nobody builds
const TEST_SPOT: &str = "0 318 0";

async fn console(state: &AppState, server: &crate::model::Server, command: &str) -> Result<String, Outcome> {
    crate::lifecycle::command(state, server, command).await.map_err(|error| refused(error.to_string()))
}

pub async fn run(state: &AppState, name: &str, arguments: &str) -> Outcome {
    let parse = |arguments: &str| serde_json::from_str::<Value>(arguments).unwrap_or(Value::Null);
    let server_of = |id: &str| state.database.get_server(id).ok().flatten().ok_or_else(|| refused(format!("no server {id}; call list_servers")));
    let result: Result<Outcome, Outcome> = async {
        match name {
            "read_server_log" => {
                let args: LogArgs = serde_json::from_value(parse(arguments)).map_err(|error| refused(format!("bad arguments: {error}")))?;
                let server = server_of(&args.server_id)?;
                let wanted = args.lines.unwrap_or(120).clamp(1, 300);
                let tail = match crate::docker::recent_logs(&state.hosting.docker, &server.id, 20_000).await {
                    Some(lines) => lines,
                    None => state.hosting.log_tail(&server.id, 4000).await,
                };
                let needle = args.contains.as_deref().map(str::to_lowercase).filter(|needle| !needle.trim().is_empty());
                let matching: Vec<String> = tail.into_iter().filter(|line| needle.as_ref().is_none_or(|needle| line.to_lowercase().contains(needle))).collect();
                let shown: Vec<String> = matching[matching.len().saturating_sub(wanted)..].iter().map(|line| line.chars().take(300).collect()).collect();
                Ok(said(json!({ "server": server.name, "matching_lines": matching.len(), "lines": shown, "note": "the newest 20,000 lines since the server last started are searched" })))
            }
            "inspect_world" => {
                let args: ServerArgs = serde_json::from_value(parse(arguments)).map_err(|error| refused(format!("bad arguments: {error}")))?;
                let server = server_of(&args.server_id)?;
                let directory = state.hosting.data_directory(&server.id);
                let world = crate::api_players::world_folder(state, &server);
                // a running server keeps the newest stats in memory. with nobody on, ask it to write them
                // first; with players on, read the last autosave instead, since saving a big world can stall
                // the game for a second and players would feel it
                let players_online = !state.hosting.status(&server.id).await.players.is_empty();
                if state.hosting.is_running(&server.id).await && !players_online {
                    let _ = crate::lifecycle::command(state, &server, "save-all").await;
                    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                }
                let facts = crate::world_facts::read(&directory, &world).map_err(|error| refused(format!("could not read the world: {error}")))?;
                let properties = crate::properties::PropertiesFile::parse(&std::fs::read_to_string(directory.join("server.properties")).unwrap_or_default());
                let setting = |key: &str| properties.get(key);
                let notable: Vec<(String, String)> = {
                    let mut rules: Vec<(String, String)> = facts.game_rules.iter().map(|(key, value)| (key.clone(), value.clone())).collect();
                    rules.sort();
                    rules
                };
                Ok(said(json!({
                    "server": server.name,
                    "game_rules": notable,
                    "data_packs_on": facts.data_packs_enabled,
                    "data_packs_off": facts.data_packs_disabled,
                    "server_properties": { "gamemode": setting("gamemode"), "force-gamemode": setting("force-gamemode"), "difficulty": setting("difficulty"), "spawn-protection": setting("spawn-protection"), "pvp": setting("pvp") },
                    "operators": std::fs::read_to_string(directory.join("ops.json")).ok().and_then(|text| serde_json::from_str::<Value>(&text).ok()),
                    "players": facts.players,
                    "note": "mined vs picked_up: a block mined but never picked up may simply drop nothing by hand (needs_to_drop says what it needs)",
                    "freshness": if players_online { "players are on, so this is the last autosave (up to about 5 minutes old); the world was not saved for this" } else { "saved just now" },
                })))
            }
            "search_server_files" => {
                let args: SearchArgs = serde_json::from_value(parse(arguments)).map_err(|error| refused(format!("bad arguments: {error}")))?;
                if args.phrase.trim().len() < 3 {
                    return Err(refused("search for at least three characters"));
                }
                let server = server_of(&args.server_id)?;
                let directory = state.hosting.data_directory(&server.id);
                let phrase = args.phrase.trim().to_string();
                let (hits, more) = tokio::task::spawn_blocking(move || crate::world_facts::search(&directory, &phrase)).await.map_err(|error| refused(error.to_string()))?;
                Ok(said(json!({ "phrase": args.phrase, "hits": hits, "more_not_shown": more })))
            }
            "read_server_file" => {
                let args: FileArgs = serde_json::from_value(parse(arguments)).map_err(|error| refused(format!("bad arguments: {error}")))?;
                let server = server_of(&args.server_id)?;
                let text = crate::files::read(&state.hosting.data_directory(&server.id), args.path.trim()).map_err(|error| refused(error.to_string()))?;
                let shown: String = text.chars().take(12_000).collect();
                Ok(said(json!({ "path": args.path, "text": shown, "truncated": text.chars().count() > 12_000 })))
            }
            "query_console" => {
                let args: CommandArgs = serde_json::from_value(parse(arguments)).map_err(|error| refused(format!("bad arguments: {error}")))?;
                if !read_only_command(&args.command) {
                    return Err(refused("that command could change the world, so it is not a query; use propose_command for it"));
                }
                let server = server_of(&args.server_id)?;
                let output = console(state, &server, args.command.trim().trim_start_matches('/')).await?;
                Ok(said(json!({ "command": args.command, "output": output.chars().take(4000).collect::<String>() })))
            }
            "test_block_drop" => {
                let args: BlockArgs = serde_json::from_value(parse(arguments)).map_err(|error| refused(format!("bad arguments: {error}")))?;
                let block = plain_block_id(&args.block).ok_or_else(|| refused("give a block id like minecraft:oak_log"))?;
                let server = server_of(&args.server_id)?;
                // nothing Fade does on his own may touch a world while people are playing in it
                let online = state.hosting.status(&server.id).await.players;
                if !online.is_empty() {
                    return Err(refused(format!("{} is playing on {} right now; the drop test only runs with nobody on", online.join(" and "), server.name)));
                }
                // only ever over air: the test must leave the world exactly as it found it
                let empty = console(state, &server, &format!("execute if block {TEST_SPOT} minecraft:air")).await?;
                if !empty.contains("passed") {
                    return Err(refused("the test spot above spawn is not empty, so the test will not run there"));
                }
                let placed = console(state, &server, &format!("setblock {TEST_SPOT} {block}")).await?;
                if !placed.to_lowercase().contains("changed") {
                    return Err(refused(format!("could not place {block}: {placed}")));
                }
                console(state, &server, &format!("setblock {TEST_SPOT} minecraft:air destroy")).await?;
                let dropped = console(state, &server, &format!("execute positioned {TEST_SPOT} run data get entity @e[type=item,limit=1,sort=nearest,distance=..3] Item")).await.unwrap_or_default();
                let count = console(state, &server, &format!("execute positioned {TEST_SPOT} if entity @e[type=item,distance=..3]")).await.unwrap_or_default();
                let _ = console(state, &server, "kill @e[type=item,x=0,y=318,z=0,distance=..4]").await;
                let _ = console(state, &server, &format!("setblock {TEST_SPOT} minecraft:air")).await;
                let drops = !dropped.contains("No entity");
                Ok(said(json!({
                    "block": block, "dropped_something": drops, "item_entities": count, "what": if drops { dropped } else { "nothing".into() },
                    "note": "broken as if mined by hand without a tool; the drop was removed and the spot is air again",
                })))
            }
            other => Err(refused(format!("{other} is not a world tool"))),
        }
    }
    .await;
    result.unwrap_or_else(|outcome| outcome)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queries_that_only_read_are_allowed_and_anything_else_is_not() {
        for allowed in [
            "list",
            "data get entity fadedlamp42 playerGameType",
            "execute at fadedlamp42 if entity @e[type=item,distance=..24]",
            "execute at pimpalicious_ho_ run data get entity @e[type=item,limit=1,sort=nearest]",
            "gamerule doTileDrops",
            "time query daytime",
            "attribute fadedlamp42 minecraft:generic.max_health base get",
            "scoreboard players list",
            "/seed",
        ] {
            assert!(read_only_command(allowed), "{allowed}");
        }
        for refused in [
            "gamerule doTileDrops false",
            "data merge entity @e[type=item] {}",
            "execute at fadedlamp42 run kill @e[type=item]",
            "execute store result score x y run data get entity fadedlamp42 Health",
            "execute as @a run give @s diamond",
            "setblock 0 0 0 air",
            "difficulty hard",
            "attribute fadedlamp42 minecraft:generic.max_health base set 20",
            "list\nstop",
            "",
        ] {
            assert!(!read_only_command(refused), "{refused}");
        }
    }

    #[test]
    fn only_plain_block_ids_reach_a_command() {
        assert_eq!(plain_block_id("oak_log").as_deref(), Some("minecraft:oak_log"));
        assert_eq!(plain_block_id("minecraft:dark_oak_log").as_deref(), Some("minecraft:dark_oak_log"));
        assert_eq!(plain_block_id("stone destroy\nstop"), None);
        assert_eq!(plain_block_id("Stone"), None);
    }
}
