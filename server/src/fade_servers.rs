//! Fade and hosted servers: what is online, who is playing, what each uses,
//! how to join (ports and addresses, previews included), and proposals to
//! start, stop or restart a server and to move its world to another pack
//! revision through the preview ("test flight") first.
//!
//! moving a world is the dangerous one, so the tools walk the same road the
//! Pack version panel does: the plan (with the world scan) is a read tool, the
//! preview is a card, and the move is only proposed once a preview booted.

use serde::Deserialize;
use serde_json::{json, Value};

use crate::fade_tools::Outcome;
use crate::model::Server;
use crate::monitor::Phase;
use crate::state::AppState;

fn refused(reason: impl Into<String>) -> Outcome {
    Outcome { for_model: json!({ "error": reason.into() }).to_string(), card: None }
}

fn said(value: Value) -> Outcome {
    Outcome { for_model: value.to_string(), card: None }
}

fn carded(for_model: Value, card: Value) -> Outcome {
    Outcome { for_model: for_model.to_string(), card: Some(card) }
}

fn parse<T: for<'a> Deserialize<'a>>(arguments: &str) -> Result<T, Outcome> {
    serde_json::from_str(arguments).map_err(|error| refused(format!("bad arguments: {error}")))
}

pub fn definitions() -> Vec<Value> {
    let text = |what: &str| json!({ "type": "string", "description": what });
    let tool = |name: &str, description: &str, properties: Value, required: &[&str]| {
        json!({ "type": "function", "function": { "name": name, "description": description,
            "parameters": { "type": "object", "properties": properties, "required": required } } })
    };
    vec![
        tool("list_servers", "Every hosted server: online or not, players (names and count of max), memory and cpu it uses right now, its join addresses (ports), pack and revision, whether a newer revision exists, and whether it is a preview (a test flight of another server's world).", json!({}), &[]),
        tool("server_upgrade_plan", "What moving a server's world to another revision of its pack would do: mods added, updated and removed, what the world holds from removed mods (they turn to air and vanish), and the preview test flight if one runs (its addresses, whether it booted, what its copy could not load). Read this before proposing any move.",
            json!({ "server_id": text("server id"), "revision": { "type": "integer", "description": "target revision; the newest when left out" } }), &["server_id"]),
        tool("propose_server_action", "Propose starting, stopping or restarting a server. Stop and restart can count down with a warning in chat so nobody is cut off. Nothing happens until Apply.",
            json!({ "server_id": text("server id"), "action": text("start, stop or restart"), "countdown_seconds": { "type": "integer", "description": "0 to 600; warn players this long before (stop and restart only)" }, "reason": text("one short sentence") }), &["server_id", "action", "reason"]),
        tool("propose_preview", "Propose a preview (test flight): a copy of a server's world and settings running another revision on its own port, so people can join and look around before the real world moves. Nothing happens until Apply.",
            json!({ "server_id": text("the real server's id"), "revision": { "type": "integer", "description": "target revision; the newest when left out" }, "reason": text("one short sentence") }), &["server_id", "reason"]),
        tool("propose_move", "Propose moving the real world to what its preview runs. Only after the preview booted and the real server is stopped; the world is backed up first. Nothing happens until Apply.",
            json!({ "server_id": text("the real server's id"), "reason": text("one short sentence") }), &["server_id", "reason"]),
        tool("propose_end_preview", "Propose ending a server's preview (the copy goes; the real world is untouched).", json!({ "server_id": text("the real server's id"), "reason": text("one short sentence") }), &["server_id", "reason"]),
    ]
}

pub fn handles(name: &str) -> bool {
    matches!(name, "list_servers" | "server_upgrade_plan" | "propose_server_action" | "propose_preview" | "propose_move" | "propose_end_preview")
}

#[derive(Deserialize)]
struct ServerArgs {
    server_id: String,
    revision: Option<i64>,
}

#[derive(Deserialize)]
struct ActionArgs {
    server_id: String,
    action: String,
    countdown_seconds: Option<u64>,
    reason: String,
}

#[derive(Deserialize)]
struct ProposalArgs {
    server_id: String,
    revision: Option<i64>,
    reason: String,
}

pub async fn run(state: &AppState, name: &str, arguments: &str) -> Outcome {
    let result = match name {
        "list_servers" => Ok(list_servers(state).await),
        "server_upgrade_plan" => match parse::<ServerArgs>(arguments) {
            Ok(args) => upgrade_plan(state, args).await,
            Err(outcome) => Err(outcome),
        },
        "propose_server_action" => match parse::<ActionArgs>(arguments) {
            Ok(args) => propose_action(state, args).await,
            Err(outcome) => Err(outcome),
        },
        "propose_preview" => match parse::<ProposalArgs>(arguments) {
            Ok(args) => propose_preview(state, args).await,
            Err(outcome) => Err(outcome),
        },
        "propose_move" => match parse::<ProposalArgs>(arguments) {
            Ok(args) => propose_move(state, args).await,
            Err(outcome) => Err(outcome),
        },
        "propose_end_preview" => match parse::<ProposalArgs>(arguments) {
            Ok(args) => propose_end_preview(state, args),
            Err(outcome) => Err(outcome),
        },
        other => Err(refused(format!("there is no tool called {other}"))),
    };
    result.unwrap_or_else(|outcome| outcome)
}

fn find(state: &AppState, server_id: &str) -> Result<Server, Outcome> {
    state.database.get_server(server_id).ok().flatten().ok_or_else(|| refused(format!("no server {server_id}; call list_servers")))
}

fn addresses(state: &AppState, server: &Server) -> Vec<String> {
    crate::api_servers::addresses(state, server)
        .iter()
        .map(|entry| format!("{} ({})", entry["address"].as_str().unwrap_or(""), entry["label"].as_str().unwrap_or("")))
        .collect()
}

async fn list_servers(state: &AppState) -> Outcome {
    let servers: Vec<Server> = state.database.list_servers().unwrap_or_default().into_iter().filter(|server| !server.ephemeral).collect();
    let mut listed = Vec::new();
    for server in &servers {
        let status = state.hosting.status(&server.id).await;
        let usage = if state.hosting.is_running(&server.id).await { crate::docker::usage(&state.hosting.docker, &server.id).await } else { None };
        let newest = server.pack_id.as_deref().and_then(|pack_id| state.database.latest_revision(pack_id).ok().flatten()).map(|revision| revision.number);
        listed.push(json!({
            "server_id": server.id, "name": server.name, "state": status.phase, "online": status.phase == Phase::Ready,
            "players": status.players,
            "players_online": status.ping.as_ref().map(|ping| ping.players_online), "players_max": status.ping.as_ref().map(|ping| ping.players_max),
            "memory_used_mb": usage.as_ref().map(|usage| usage.memory_mb), "memory_limit": server.memory,
            "cpu_percent_of_one_core": usage.as_ref().map(|usage| usage.cpu_percent),
            "join": addresses(state, server),
            "minecraft": server.game_version, "loader": server.loader, "pack_id": server.pack_id, "revision": server.revision,
            "newer_revision": newest.filter(|newest| Some(*newest) > server.revision),
            "preview_of": server.preview_of, "autofix": server.autofix,
            "sleeps_after_minutes_empty": server.sleep_after_minutes, "asleep": server.asleep,
            "empty_since": status.empty_since,
        }));
    }
    said(json!({ "servers": listed }))
}

/// the ids a preview's world could not load ("Unknown registry key ... waystones:waystone")
pub fn lost_on_load(lines: &[String]) -> Vec<String> {
    let pattern = regex::Regex::new(r"Unknown registry key in .*?\]: ([a-z0-9_.-]+:[a-z0-9_./-]+)").expect("pattern");
    let mut found: Vec<String> = lines.iter().flat_map(|line| pattern.captures_iter(line).map(|c| c[1].to_string()).collect::<Vec<_>>()).collect();
    found.sort();
    found.dedup();
    found
}

async fn upgrade_plan(state: &AppState, args: ServerArgs) -> Result<Outcome, Outcome> {
    let server = find(state, &args.server_id)?;
    if server.preview_of.is_some() {
        return Err(refused("that is a preview; ask about the real server it copies"));
    }
    let plan = crate::upgrade::plan(state, &server, args.revision).await.map_err(|error| refused(error.to_string()))?;
    let preview = match &plan.preview {
        Some(preview) => {
            let status = state.hosting.status(&preview.id).await;
            Some(json!({
                "server_id": preview.id, "revision": preview.revision, "state": status.phase, "booted": status.boot_seconds.is_some(),
                "join": addresses(state, preview), "players": status.players, "could_not_load": lost_on_load(&status.error_lines),
            }))
        }
        None => None,
    };
    Ok(said(json!({
        "from_revision": plan.from_revision, "to_revision": plan.to_revision,
        "game_change": plan.diff.target_changed,
        "added": plan.diff.added.iter().map(|m| m.title.clone()).collect::<Vec<_>>(),
        "updated": plan.diff.changed.iter().map(|c| format!("{} {} -> {}", c.title, c.from, c.to)).collect::<Vec<_>>(),
        "removed": plan.leaving.iter().map(|leaving| json!({
            "title": leaving.title,
            "in_the_world": leaving.footprints.iter().map(|f| json!({ "chunks_with_blocks": f.chunks, "chunks_with_creatures": f.entity_chunks, "look_at": f.examples, "carried_by": f.players, "dimensions": f.dimensions })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "chunks_scanned": plan.scan.chunks_read,
        "preview": preview,
        "may_move_now": plan.preview_booted && !state.hosting.is_running(&server.id).await,
        "real_server_running": state.hosting.is_running(&server.id).await,
    })))
}

async fn propose_action(state: &AppState, args: ActionArgs) -> Result<Outcome, Outcome> {
    let server = find(state, &args.server_id)?;
    let running = state.hosting.is_running(&server.id).await;
    let countdown = args.countdown_seconds.unwrap_or(0).min(600);
    match args.action.as_str() {
        "start" if running => return Err(refused(format!("{} is already running", server.name))),
        "stop" | "restart" if !running => return Err(refused(format!("{} is not running{}", server.name, if args.action == "restart" { "; propose start instead" } else { "" }))),
        "start" | "stop" | "restart" => {}
        other => return Err(refused(format!("{other} is not start, stop or restart"))),
    }
    let card = json!({ "kind": "server_action", "server_id": server.id, "server_name": server.name, "action": args.action,
        "countdown_seconds": if args.action == "start" { 0 } else { countdown }, "reason": args.reason });
    Ok(carded(json!({ "proposed": format!("{} {}", args.action, server.name), "waiting_for": "the person to tap Apply" }), card))
}

async fn propose_preview(state: &AppState, args: ProposalArgs) -> Result<Outcome, Outcome> {
    let server = find(state, &args.server_id)?;
    if server.preview_of.is_some() {
        return Err(refused("that is already a preview"));
    }
    let target = crate::upgrade::revision_of(state, &server, args.revision).map_err(|error| refused(error.to_string()))?;
    if Some(target.number) == server.revision {
        return Err(refused(format!("{} already runs r{}", server.name, target.number)));
    }
    let card = json!({ "kind": "preview", "server_id": server.id, "server_name": server.name, "revision": target.number, "reason": args.reason });
    Ok(carded(
        json!({ "proposed": format!("preview {} on r{}", server.name, target.number), "after_apply": "it boots in a minute or two on its own port; list_servers or server_upgrade_plan give its join address" }),
        card,
    ))
}

async fn propose_move(state: &AppState, args: ProposalArgs) -> Result<Outcome, Outcome> {
    let server = find(state, &args.server_id)?;
    let preview = crate::upgrade::preview_for(state, &server.id)
        .ok()
        .flatten()
        .ok_or_else(|| refused("there is no preview yet: propose_preview first, so the move is tried on a copy of the world"))?;
    if state.hosting.status(&preview.id).await.boot_seconds.is_none() {
        return Err(refused("the preview has not finished booting; wait until it says Done"));
    }
    if state.hosting.is_running(&server.id).await {
        return Err(refused(format!("{} must be stopped first: propose_server_action stop (with a countdown if people are playing)", server.name)));
    }
    let lost = lost_on_load(&state.hosting.status(&preview.id).await.error_lines);
    let card = json!({ "kind": "move", "server_id": server.id, "server_name": server.name, "revision": preview.revision, "could_not_load": lost, "reason": args.reason });
    Ok(carded(json!({ "proposed": format!("move {} to r{}", server.name, preview.revision.unwrap_or(0)), "backup": "taken automatically first" }), card))
}

fn propose_end_preview(state: &AppState, args: ProposalArgs) -> Result<Outcome, Outcome> {
    let server = find(state, &args.server_id)?;
    crate::upgrade::preview_for(state, &server.id).ok().flatten().ok_or_else(|| refused("no preview is running for that server"))?;
    let card = json!({ "kind": "end_preview", "server_id": server.id, "server_name": server.name, "reason": args.reason });
    Ok(carded(json!({ "proposed": format!("end the preview of {}", server.name) }), card))
}

#[cfg(test)]
mod tests {
    #[test]
    fn what_a_preview_could_not_load_comes_from_minecrafts_own_lines() {
        let lines = vec![
            "[09:32:40] [Server thread/ERROR]: Recoverable errors when loading section [-28, 4, -3]: (Unknown registry key in ResourceKey[minecraft:root / minecraft:block]: waystones:waystone -> using default); (Unknown registry key in ResourceKey[minecraft:root / minecraft:block]: waystones:sandy_waystone -> using default)".to_string(),
            "[09:32:40] [Server thread/ERROR]: Recoverable errors when loading section [0, 7, 0]: (Unknown registry key in ResourceKey[minecraft:root / minecraft:block]: waystones:waystone -> using default)".to_string(),
        ];
        assert_eq!(super::lost_on_load(&lines), vec!["waystones:sandy_waystone".to_string(), "waystones:waystone".to_string()]);
    }
}
