//! Fade answers "why are we rubberbanding / why is it laggy" with evidence:
//!
//! - `measure_performance` (read): stalls from the log and what ran before
//!   them, the jvm's heap and garbage collection (read passively from its
//!   performance file), cpu and memory, the disk under the world and the
//!   machine's io pressure, the settings that matter, and findings with
//!   suggested changes (`performance.rs`)
//! - `propose_config_change` (card): set named settings in a mod's config file
//!   (Distant Horizons, TreeChop...), every other line untouched, with undo
//!   history; server.properties goes through propose_server_settings

use std::collections::HashMap;

use serde::Deserialize;
use serde_json::{json, Value};

use crate::fade_tools::Outcome;
use crate::performance::{io_pressure, judge, parse_hsperf, spinning_disk, stalls, Evidence};
use crate::properties::PropertiesFile;
use crate::state::AppState;

fn refused(reason: impl Into<String>) -> Outcome {
    Outcome { for_model: json!({ "error": reason.into() }).to_string(), card: None }
}

pub fn definitions() -> Vec<Value> {
    let text = |what: &str| json!({ "type": "string", "description": what });
    let tool = |name: &str, description: &str, properties: Value, required: &[&str]| {
        json!({ "type": "function", "function": { "name": name, "description": description,
            "parameters": { "type": "object", "properties": properties, "required": required } } })
    };
    vec![
        tool("measure_performance", "Measure why a server lags or players rubberband, without touching the game: every stall in the log (how long, whether Distant Horizons was generating, who rubberbanded), the java heap and garbage collection, cpu and memory, whether the world is on a spinning disk and how stalled the disk is, the relevant settings, and findings with suggested setting changes. Call this first for lag, rubberbanding, 'should we add memory'.",
            json!({ "server_id": text("server id") }), &["server_id"]),
        tool("propose_config_change", "Propose changing named settings in a server's mod config file (e.g. config/DistantHorizons.toml maxGenerationRequestDistance 4096 -> 1024), leaving every other line as it is; saved with undo history in the Files tab. Most mods read their config at start, so a restart applies it (propose_server_action restart with a countdown, or after everyone leaves). For server.properties use propose_server_settings. Nothing happens until Apply.",
            json!({ "server_id": text("server id"), "path": text("config file path, e.g. config/DistantHorizons.toml"),
                "changes": { "type": "object", "description": "setting name -> new value exactly as the file writes it (keep quotes if the current value has them)", "additionalProperties": { "type": "string" } },
                "reason": text("one short sentence") }), &["server_id", "path", "changes", "reason"]),
    ]
}

pub fn handles(name: &str) -> bool {
    matches!(name, "measure_performance" | "propose_config_change")
}

#[derive(Deserialize)]
struct ServerArgs {
    server_id: String,
}

#[derive(Deserialize)]
struct ConfigArgs {
    server_id: String,
    path: String,
    changes: HashMap<String, Value>,
    reason: String,
}

/// the jvm's garbage-collection counters, from its performance file inside the container
async fn gc_of(state: &AppState, server_id: &str) -> Option<crate::performance::Gc> {
    for user in ["minecraft", "root"] {
        let folder = format!("/tmp/hsperfdata_{user}");
        if let Ok(bytes) = crate::docker::read_file(&state.hosting.docker, server_id, &folder).await {
            if let Some(gc) = parse_hsperf(&bytes) {
                return Some(gc);
            }
        }
    }
    None
}

pub async fn run(state: &AppState, name: &str, arguments: &str) -> Outcome {
    let server_of = |id: &str| state.database.get_server(id).ok().flatten().ok_or_else(|| refused(format!("no server {id}; call list_servers")));
    let result: Result<Outcome, Outcome> = async {
        match name {
            "measure_performance" => {
                let args: ServerArgs = serde_json::from_str(arguments).map_err(|error| refused(format!("bad arguments: {error}")))?;
                let server = server_of(&args.server_id)?;
                let directory = state.hosting.data_directory(&server.id);
                // docker keeps the whole log since the container started; fadedcraft's own buffer starts over when it restarts
                let lines = match crate::docker::recent_logs(&state.hosting.docker, &server.id, 20_000).await {
                    Some(lines) => lines,
                    None => state.hosting.log_tail(&server.id, 4000).await,
                };
                let found = stalls(&lines);
                let running = state.hosting.is_running(&server.id).await;
                let gc = if running { gc_of(state, &server.id).await } else { None };
                let usage = crate::docker::usage(&state.hosting.docker, &server.id).await;
                let file = PropertiesFile::parse(&std::fs::read_to_string(directory.join("server.properties")).unwrap_or_default());
                let properties: HashMap<String, String> = ["view-distance", "simulation-distance", "sync-chunk-writes", "max-tick-time", "max-players"]
                    .iter()
                    .filter_map(|key| file.get(key).map(|value| (key.to_string(), value)))
                    .collect();
                let distant_horizons = std::fs::read_to_string(directory.join("config/DistantHorizons.toml")).ok();
                let disk = spinning_disk(&directory);
                let pressure = io_pressure();
                let judged = judge(&Evidence { stalls: &found, gc: gc.as_ref(), spinning_disk: disk, io_pressure: pressure, properties: &properties, distant_horizons: distant_horizons.as_deref() });
                let mods: Vec<String> = std::fs::read_dir(directory.join("mods"))
                    .into_iter()
                    .flatten()
                    .flatten()
                    .map(|entry| entry.file_name().to_string_lossy().to_lowercase())
                    .filter(|name| ["lithium", "ferritecore", "modernfix", "c2me", "spark", "chunky", "distanthorizons", "krypton"].iter().any(|known| name.contains(known)))
                    .collect();
                Ok(Outcome {
                    for_model: json!({
                        "server": server.name, "running": running, "memory_setting": server.memory,
                        "now": usage, "java": gc, "stalls": found.iter().rev().take(15).collect::<Vec<_>>(), "stall_count": found.len(),
                        "world_on_spinning_disk": disk, "disk_stalled_percent_last_minute": pressure,
                        "settings": properties, "performance_mods_present": mods,
                        "findings": judged.findings, "suggested_changes": judged.suggestions,
                        "note": "stalls come from the last 20,000 log lines since the server last started; suggested changes need a restart, best when nobody is on",
                    })
                    .to_string(),
                    card: None,
                })
            }
            "propose_config_change" => {
                let args: ConfigArgs = serde_json::from_str(arguments).map_err(|error| refused(format!("bad arguments: {error}")))?;
                let server = server_of(&args.server_id)?;
                let path = args.path.trim().to_string();
                if path == "server.properties" {
                    return Err(refused("server.properties goes through propose_server_settings"));
                }
                if args.changes.is_empty() || args.changes.len() > 10 {
                    return Err(refused("propose between 1 and 10 settings"));
                }
                let directory = state.hosting.data_directory(&server.id);
                let text = crate::files::read(&directory, &path).map_err(|error| refused(error.to_string()))?;
                let changes: Vec<(String, String)> = args
                    .changes
                    .iter()
                    .map(|(key, value)| (key.clone(), match value { Value::String(text) => text.clone(), other => other.to_string() }))
                    .collect();
                let mut rows = Vec::new();
                for (key, value) in &changes {
                    let now = crate::config_keys::value_of(&text, key).map_err(refused)?;
                    rows.push(json!([key, now, value]));
                }
                // the same checks the save will run: the key exists once and the file still parses
                let changed = crate::config_keys::set(&text, &changes).map_err(refused)?;
                if let Some(reason) = crate::files::refuse(&path, Some(&text), &changed) {
                    return Err(refused(reason));
                }
                let card = json!({ "kind": "config_change", "server_id": server.id, "server_name": server.name, "path": path, "changes": rows, "reason": args.reason });
                Ok(Outcome { for_model: json!({ "proposed": rows, "path": path, "waiting_for": "the person to tap Apply; a restart applies it" }).to_string(), card: Some(card) })
            }
            other => Err(refused(format!("{other} is not a performance tool"))),
        }
    }
    .await;
    result.unwrap_or_else(|outcome| outcome)
}
