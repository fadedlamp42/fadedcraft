//! routes for what a world remembers about its players (`players.rs`): which
//! vanilla stats a mod changed, and putting them back.

use axum::extract::{Path, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::error::{AppError, AppResult};
use crate::model::Server;
use crate::players::{inspect, reset_offline, PlayerStats};
use crate::properties::PropertiesFile;
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/servers/{id}/players", get(list))
        .route("/api/servers/{id}/players/reset", post(reset))
}

fn find(state: &AppState, id: &str) -> AppResult<Server> {
    state.database.get_server(id)?.ok_or_else(|| AppError::NotFound(format!("no server {id}")))
}

/// the world folder a server's server.properties names
pub fn world_folder(state: &AppState, server: &Server) -> String {
    let path = state.hosting.data_directory(&server.id).join("server.properties");
    PropertiesFile::parse(&std::fs::read_to_string(path).unwrap_or_default()).get("level-name").unwrap_or_else(|| "world".into())
}

/// every player, with the vanilla stats a mod changed and whether they are online now
pub async fn players(state: &AppState, server: &Server) -> Vec<(PlayerStats, bool)> {
    let online = state.hosting.status(&server.id).await.players;
    inspect(&state.hosting.data_directory(&server.id), &world_folder(state, server))
        .into_iter()
        .map(|player| {
            let here = online.iter().any(|name| name.eq_ignore_ascii_case(&player.name));
            (player, here)
        })
        .collect()
}

async fn list(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Json<Value>> {
    let server = find(&state, &id)?;
    let all = players(&state, &server).await;
    Ok(Json(json!({ "players": all.iter().map(|(player, online)| json!({ "player": player, "online": online })).collect::<Vec<_>>() })))
}

#[derive(Deserialize, Default)]
pub struct ResetBody {
    /// one player's name or uuid; everyone when left out
    pub player: Option<String>,
}

/// put changed vanilla stats back: console commands for players online now (the
/// server would overwrite their file), the save file for everyone else
pub async fn reset_players(state: &AppState, server: &Server, only: Option<&str>) -> AppResult<Vec<String>> {
    let wanted = |player: &PlayerStats| only.is_none_or(|name| name.eq_ignore_ascii_case(&player.name) || name == player.uuid);
    let mut done = Vec::new();
    let running = state.hosting.is_running(&server.id).await;
    for (player, online) in players(state, server).await.into_iter().filter(|(player, _)| wanted(player) && !player.changed.is_empty()) {
        if running && online {
            for changed in &player.changed {
                crate::lifecycle::command(state, server, &changed.reset_command(&player.name)).await?;
                done.push(format!("{}: {} reset to {} (they are online, so it applies now)", player.name, changed.label, changed.vanilla));
            }
        } else {
            let lines = reset_offline(&state.hosting.data_directory(&server.id), &world_folder(state, server), Some(&player.uuid)).map_err(AppError::Internal)?;
            done.extend(lines);
        }
    }
    let note = if done.is_empty() { "nothing to reset: every player's stats are vanilla".to_string() } else { format!("reset player stats: {}", done.join("; ")) };
    state.hosting.note(&server.id, format!("[fadedcraft] {note}")).await;
    Ok(done)
}

async fn reset(State(state): State<AppState>, Path(id): Path<String>, body: Option<Json<ResetBody>>) -> AppResult<Json<Value>> {
    let server = find(&state, &id)?;
    let body = body.map(|Json(body)| body).unwrap_or_default();
    let done = reset_players(&state, &server, body.player.as_deref()).await?;
    Ok(Json(json!({ "reset": done })))
}
