//! applying a proposal card on the server, for agents connected over MCP.
//!
//! in the app, a card's Apply button calls the app's own routes from the
//! browser (`web/src/components/fade/FadeCard.tsx`). an agent has no browser,
//! so here the same requests are made to the same routes on this machine,
//! with the same bodies: every check a route runs, it runs for agents too.
//!
//! an agent can only apply a card a `propose_*` tool made: proposals are
//! stored with an id (`fade_proposals`), applied at most once, and the outcome
//! is recorded. whether to apply is the person's call; the agent asks them
//! first in its own conversation (`mcp.rs` says so in its instructions).

use chrono::Utc;
use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};

use crate::state::AppState;

pub const TABLES: &str = "
CREATE TABLE IF NOT EXISTS fade_proposals (
    id TEXT PRIMARY KEY,
    card TEXT NOT NULL,
    origin TEXT NOT NULL,
    created_at TEXT NOT NULL,
    applied_at TEXT,
    outcome TEXT
);
";

/// keep a card so it can be applied by id; returns the id
pub fn store(state: &AppState, card: &Value, origin: &str) -> String {
    let id = crate::model::short_id();
    let _ = state.database.with(|c| {
        c.execute(
            "INSERT INTO fade_proposals (id, card, origin, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![id, card.to_string(), origin, Utc::now().to_rfc3339()],
        )
    });
    id
}

fn text(card: &Value, key: &str) -> String {
    card[key].as_str().unwrap_or_default().to_string()
}

/// one request to this machine's own api; an error status becomes its message
async fn call(state: &AppState, method: reqwest::Method, path: &str, body: Option<Value>) -> Result<Value, String> {
    let url = format!("http://127.0.0.1:{}{path}", state.config.listen.port());
    let mut request = state.http.request(method, &url).timeout(std::time::Duration::from_secs(300));
    if let Some(body) = body {
        request = request.json(&body);
    }
    let response = request.send().await.map_err(|error| format!("could not reach fadedcraft: {error}"))?;
    let status = response.status();
    let answer: Value = response.json().await.unwrap_or(Value::Null);
    if !status.is_success() {
        return Err(answer["error"].as_str().map(str::to_string).unwrap_or_else(|| format!("fadedcraft said {status}")));
    }
    Ok(answer)
}

fn join_addresses(described: &Value) -> String {
    described["addresses"].as_array().map(|addresses| addresses.iter().filter_map(|entry| entry["address"].as_str()).collect::<Vec<_>>().join(" / ")).unwrap_or_default()
}

/// what applying this card does, in the order FadeCard.tsx does it; returns the same outcome sentence
pub async fn apply_card(state: &AppState, card: &Value) -> Result<String, String> {
    use reqwest::Method;
    let kind = card["kind"].as_str().unwrap_or_default();
    let server = text(card, "server_id");
    let server_name = text(card, "server_name");
    if kind == "server_action" {
        let action = text(card, "action");
        let seconds = card["countdown_seconds"].as_u64().unwrap_or(0);
        let countdown = json!({ "delay_seconds": seconds, "announce": seconds > 0 });
        let body = if action == "start" { None } else { Some(countdown) };
        call(state, Method::POST, &format!("/api/servers/{server}/{action}"), body).await?;
        return Ok(format!("{action} {server_name}{}", if seconds > 0 { format!(" after a {seconds}s countdown") } else { String::new() }));
    }
    if kind == "preview" {
        let preview = call(state, Method::POST, &format!("/api/servers/{server}/preview"), Some(json!({ "revision": card["revision"] }))).await?;
        return Ok(format!("started a preview of {server_name} on r{} (preview id {}, join at {})", card["revision"], preview["server"]["id"].as_str().unwrap_or("?"), join_addresses(&preview)));
    }
    if kind == "move" {
        let moved = call(state, Method::POST, &format!("/api/servers/{server}/move"), Some(json!({ "reset_player_stats": true }))).await?;
        return Ok(moved["description"].as_str().unwrap_or("moved").to_string());
    }
    if kind == "end_preview" {
        call(state, Method::DELETE, &format!("/api/servers/{server}/preview"), None).await?;
        return Ok(format!("ended the preview of {server_name}"));
    }
    if kind == "new_pack" {
        let body = json!({ "name": card["name"], "game_version": card["game_version"], "loader": card["loader"], "mods": card["mods"], "allow_partial": true });
        let made = call(state, Method::POST, "/api/packs", Some(body)).await?;
        let id = made["id"].as_str().filter(|_| made["created"] == true).ok_or("the pack could not be made")?.to_string();
        let left_out: Vec<Value> = made["proposal"]["resolution"]["unavailable"].as_array().map(|entries| entries.iter().map(|entry| entry["project_id"].clone()).collect()).unwrap_or_default();
        for bundle in card["bundle_ids"].as_array().cloned().unwrap_or_default() {
            call(state, Method::POST, &format!("/api/packs/{id}/bundles"), Some(json!({ "bundle_id": bundle, "excluded": left_out }))).await?;
        }
        return Ok(format!("made the pack {} (id {id}, r{})", text(card, "name"), made["revision"]));
    }
    if kind == "verify" {
        call(state, Method::POST, &format!("/api/packs/{}/revisions/{}/verify", text(card, "pack_id"), card["revision"]), None).await?;
        return Ok(format!("started the pre-flight of {} r{}", text(card, "pack_name"), card["revision"]));
    }
    if kind == "new_server" {
        let body = json!({ "name": card["name"], "pack_id": card["pack_id"], "revision": card["revision"], "memory": card["memory"] });
        let hosted = call(state, Method::POST, "/api/servers", Some(body)).await?;
        return Ok(format!("started the server {} (id {}) at {}", hosted["server"]["name"].as_str().unwrap_or("?"), hosted["server"]["id"].as_str().unwrap_or("?"), join_addresses(&hosted)));
    }
    if kind == "bundle_change" {
        let body = json!({ "name": card["name"], "description": card["description"], "project_ids": card["project_ids"] });
        let saved = match card["bundle_id"].as_str() {
            Some(bundle) => call(state, Method::PUT, &format!("/api/bundles/{bundle}"), Some(body)).await?,
            None => call(state, Method::POST, "/api/bundles", Some(body)).await?,
        };
        return Ok(format!("saved the bundle {}", saved["name"].as_str().unwrap_or("?")));
    }
    if kind == "pack_change" {
        let result = call(state, Method::POST, &format!("/api/packs/{}/revisions", text(card, "pack_id")), Some(card["edit"].clone())).await?;
        if result["committed"] != true {
            return Err(result["reason"].as_str().unwrap_or("the pack could not take that change").to_string());
        }
        return Ok(format!("saved as r{}", result["revision"]));
    }
    if kind == "reset_player_stats" {
        let result = call(state, Method::POST, &format!("/api/servers/{server}/players/reset"), Some(json!({ "player": card["player"] }))).await?;
        let reset: Vec<&str> = result["reset"].as_array().map(|lines| lines.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
        return Ok(if reset.is_empty() { "nothing needed resetting".into() } else { reset.join("; ") });
    }
    if kind == "config_change" {
        let rows = card["changes"].as_array().cloned().unwrap_or_default();
        let changes: Vec<Value> = rows.iter().map(|row| json!([row[0], row[2]])).collect();
        let result = call(state, Method::POST, &format!("/api/servers/{server}/files/keys"), Some(json!({ "path": card["path"], "changes": changes }))).await?;
        return Ok(result["outcome"].as_str().map(str::to_string).unwrap_or_else(|| format!("changed {} in {}", rows.len(), text(card, "path"))));
    }
    if kind == "command" {
        let result = call(state, Method::POST, &format!("/api/servers/{server}/command"), Some(json!({ "command": card["command"] }))).await?;
        return Ok(format!("ran \"{}\" on {server_name}: {}", text(card, "command"), result["output"].as_str().unwrap_or("").trim()));
    }
    if kind == "server_settings" {
        let result = call(state, Method::PUT, &format!("/api/servers/{server}/settings"), Some(json!({ "properties": card["properties"], "then": "save" }))).await?;
        return Ok(result["outcome"].as_str().unwrap_or("saved").to_string());
    }
    if kind == "rating" {
        let ratings = card["ratings"].as_array().cloned().unwrap_or_default();
        for pair in &ratings {
            let body = json!({ "project_id": card["project_id"], "title": card["title"], "word": pair[0], "strength": pair[1], "who": card["who"], "pack_id": card["pack_id"] });
            call(state, Method::PUT, "/api/taste/ratings", Some(body)).await?;
        }
        let said: Vec<String> = ratings.iter().map(|pair| format!("{} {}", pair[0].as_str().unwrap_or("?"), pair[1])).collect();
        return Ok(format!("saved {}'s rating of {}: {}", text(card, "who"), text(card, "title"), said.join(", ")));
    }
    if kind == "keep" {
        let method = if card["keep"] == true { Method::PUT } else { Method::DELETE };
        let body = Some(json!({ "who": card["who"] }));
        if let Some(category) = card["category"].as_str() {
            call(state, method, &format!("/api/taste/categories/{category}"), body).await?;
            return Ok(format!("{} the {category} category {}", if card["keep"] == true { "made" } else { "took" }, if card["keep"] == true { "non-negotiable" } else { "off the non-negotiable list" }));
        }
        call(state, method, &format!("/api/packs/{}/keeps/{}", text(card, "pack_id"), text(card, "project_id")), body).await?;
        return Ok(format!("{} {} in {}", if card["keep"] == true { "kept" } else { "stopped keeping" }, text(card, "title"), text(card, "pack_name")));
    }
    if kind == "theme" {
        let result = call(state, Method::POST, &format!("/api/packs/{}/theme", text(card, "pack_id")), Some(json!({ "theme": card["theme"] }))).await?;
        return Ok(format!("set the theme of {} as r{}", text(card, "pack_name"), result["revision"]));
    }
    Err(format!("a {kind} card cannot be applied from here"))
}

/// apply a stored proposal once; the outcome (or the refusal) is the answer
pub async fn apply(state: &AppState, id: &str) -> Result<String, String> {
    let stored: Option<(String, Option<String>, Option<String>)> = state
        .database
        .with(|c| c.query_row("SELECT card, applied_at, outcome FROM fade_proposals WHERE id = ?1", params![id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?))).optional())
        .map_err(|error| error.to_string())?;
    let (card, applied_at, outcome) = stored.ok_or_else(|| format!("no proposal {id}; propose it again"))?;
    if let Some(when) = applied_at {
        return Err(format!("proposal {id} was already applied at {when}: {}", outcome.unwrap_or_default()));
    }
    let card: Value = serde_json::from_str(&card).map_err(|error| error.to_string())?;
    let result = apply_card(state, &card).await;
    let recorded = match &result {
        Ok(outcome) => outcome.clone(),
        Err(reason) => format!("refused: {reason}"),
    };
    // a refusal is recorded but leaves the proposal open, so it can be retried after fixing what stopped it
    let _ = state.database.with(|c| {
        c.execute(
            "UPDATE fade_proposals SET applied_at = CASE WHEN ?3 THEN ?2 ELSE NULL END, outcome = ?4 WHERE id = ?1",
            params![id, Utc::now().to_rfc3339(), result.is_ok(), recorded],
        )
    });
    result
}
