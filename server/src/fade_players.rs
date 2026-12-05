//! Fade and what a world remembers about its players, plus the console.
//!
//! born on Aged (12-05): after LevelZ left, she still had three hearts. the
//! cause was her own save file (max health base 6, written by LevelZ), not
//! anything still installed and not `initial-enabled-packs`. these tools let
//! Fade find that himself and propose the fix:
//!
//! - `inspect_players` (read): each player's vanilla stats a mod changed, with
//!   the config line that most likely set them, and who is online
//! - `propose_reset_player_stats` (card): puts them back, by console command
//!   for players online and in the save file for everyone else
//! - `propose_command` (card): one console command, shown exactly, run on Apply

use serde::Deserialize;
use serde_json::{json, Value};

use crate::fade_tools::Outcome;
use crate::state::AppState;

/// commands fadedcraft runs itself through other buttons (stopping goes through
/// the countdown, saving is how sleep and backups stay safe), or that hand out power
const NOT_FROM_A_CARD: &[&str] = &["stop", "save-off", "op", "deop", "ban", "ban-ip", "pardon", "pardon-ip", "whitelist", "reload"];
const MAX_COMMAND_CHARACTERS: usize = 256;

fn refused(reason: impl Into<String>) -> Outcome {
    Outcome { for_model: json!({ "error": reason.into() }).to_string(), card: None }
}

fn said(value: Value) -> Outcome {
    Outcome { for_model: value.to_string(), card: None }
}

fn carded(for_model: Value, card: Value) -> Outcome {
    Outcome { for_model: for_model.to_string(), card: Some(card) }
}

pub fn definitions() -> Vec<Value> {
    let text = |what: &str| json!({ "type": "string", "description": what });
    let tool = |name: &str, description: &str, properties: Value, required: &[&str]| {
        json!({ "type": "function", "function": { "name": name, "description": description,
            "parameters": { "type": "object", "properties": properties, "required": required } } })
    };
    vec![
        tool("inspect_players", "What a server's world remembers about each player that mods changed: vanilla stats like max health (hearts), speed or attack damage whose base differs from vanilla, with the config line that most likely set it, and who is online. Call this first when a player has the wrong hearts or stats, especially after a mod was removed: a removed mod's changes stay on the player.",
            json!({ "server_id": text("server id (a preview has its own copy of the players)") }), &["server_id"]),
        tool("propose_reset_player_stats", "Propose putting players' changed vanilla stats (from inspect_players) back to vanilla, e.g. three hearts back to ten. Online players are fixed by console command at once; offline players in their save file. Nothing happens until Apply.",
            json!({ "server_id": text("server id"), "player": text("optional: one player's name; everyone with changed stats when left out"), "reason": text("one short sentence") }), &["server_id", "reason"]),
        tool("propose_command", "Propose one Minecraft console command on a running server (e.g. gamerule, time, give, attribute, effect, tp), shown exactly as it will run. Not for stop, op, ban or whitelist, which have their own buttons. Nothing happens until Apply.",
            json!({ "server_id": text("server id"), "command": text("the command without a leading slash"), "reason": text("one short sentence") }), &["server_id", "command", "reason"]),
    ]
}

pub fn handles(name: &str) -> bool {
    matches!(name, "inspect_players" | "propose_reset_player_stats" | "propose_command")
}

#[derive(Deserialize)]
struct ServerArgs {
    server_id: String,
}

#[derive(Deserialize)]
struct ResetArgs {
    server_id: String,
    player: Option<String>,
    reason: String,
}

#[derive(Deserialize)]
struct CommandArgs {
    server_id: String,
    command: String,
    reason: String,
}

/// why a command cannot be proposed, or None
pub fn command_problem(command: &str) -> Option<String> {
    let command = command.trim().trim_start_matches('/');
    if command.is_empty() {
        return Some("give the command to run".into());
    }
    if command.len() > MAX_COMMAND_CHARACTERS || command.contains('\n') {
        return Some("one short command, on one line".into());
    }
    let first = command.split_whitespace().next().unwrap_or("").to_lowercase();
    NOT_FROM_A_CARD.contains(&first.as_str()).then(|| format!("{first} has its own button in the app (or is not something to do from a chat card)"))
}

pub async fn run(state: &AppState, name: &str, arguments: &str) -> Outcome {
    let server_of = |id: &str| state.database.get_server(id).ok().flatten().ok_or_else(|| refused(format!("no server {id}; call list_servers")));
    let result: Result<Outcome, Outcome> = async {
        match name {
            "inspect_players" => {
                let args: ServerArgs = serde_json::from_str(arguments).map_err(|error| refused(format!("bad arguments: {error}")))?;
                let server = server_of(&args.server_id)?;
                let players = crate::api_players::players(state, &server).await;
                Ok(said(json!({
                    "server": server.name,
                    "players": players.iter().map(|(player, online)| json!({
                        "name": player.name, "online": online,
                        "changed": player.changed.iter().map(|changed| json!({ "what": changed.describe(), "likely_set_by": changed.likely_source })).collect::<Vec<_>>(),
                    })).collect::<Vec<_>>(),
                    "note": "a changed stat stays on the player after the mod that set it is removed; propose_reset_player_stats puts it back",
                })))
            }
            "propose_reset_player_stats" => {
                let args: ResetArgs = serde_json::from_str(arguments).map_err(|error| refused(format!("bad arguments: {error}")))?;
                let server = server_of(&args.server_id)?;
                let wanted = |player: &crate::players::PlayerStats| args.player.as_deref().is_none_or(|name| name.eq_ignore_ascii_case(&player.name));
                let affected: Vec<Value> = crate::api_players::players(state, &server)
                    .await
                    .into_iter()
                    .filter(|(player, _)| wanted(player) && !player.changed.is_empty())
                    .map(|(player, online)| json!({ "name": player.name, "online": online, "changes": player.changed.iter().map(|changed| changed.describe()).collect::<Vec<_>>() }))
                    .collect();
                if affected.is_empty() {
                    return Err(refused("nobody there has changed vanilla stats; call inspect_players to see"));
                }
                let card = json!({ "kind": "reset_player_stats", "server_id": server.id, "server_name": server.name, "player": args.player, "players": affected, "reason": args.reason });
                Ok(carded(json!({ "proposed": "reset player stats", "players": affected, "waiting_for": "the person to tap Apply" }), card))
            }
            "propose_command" => {
                let args: CommandArgs = serde_json::from_str(arguments).map_err(|error| refused(format!("bad arguments: {error}")))?;
                let server = server_of(&args.server_id)?;
                if let Some(problem) = command_problem(&args.command) {
                    return Err(refused(problem));
                }
                if !state.hosting.is_running(&server.id).await {
                    return Err(refused(format!("{} is not running; a console command needs it up", server.name)));
                }
                let command = args.command.trim().trim_start_matches('/').to_string();
                let card = json!({ "kind": "command", "server_id": server.id, "server_name": server.name, "command": command, "reason": args.reason });
                Ok(carded(json!({ "proposed": command, "waiting_for": "the person to tap Apply" }), card))
            }
            other => Err(refused(format!("{other} is not a player tool"))),
        }
    }
    .await;
    result.unwrap_or_else(|outcome| outcome)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_runs_ordinary_commands_but_not_the_ones_with_their_own_buttons() {
        assert_eq!(command_problem("attribute fadedlamp42 minecraft:generic.max_health base set 20"), None);
        assert_eq!(command_problem("/gamerule keepInventory true"), None);
        assert!(command_problem("stop").is_some());
        assert!(command_problem("OP someone").is_some());
        assert!(command_problem("whitelist off").is_some());
        assert!(command_problem("say hi\nstop").is_some());
        assert!(command_problem("  ").is_some());
    }
}
