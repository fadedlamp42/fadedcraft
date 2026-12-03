//! http routes for settings presets and forking.
//!
//! save a server's setup as a preset, list and delete presets, apply one to
//! a stopped server, and fork a server onto another pack revision (its
//! settings come along; the original is never changed).

use axum::extract::{Path, State};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::api_servers::{describe, find};
use crate::error::{AppError, AppResult};
use crate::fork::{fork, ForkRequest};
use crate::monitor::Phase;
use crate::presets;
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/presets", get(list_presets).post(save_preset))
        .route("/api/presets/{id}", delete(delete_preset))
        .route("/api/servers/{id}/preset", post(apply_preset))
        .route("/api/servers/{id}/fork", post(fork_server))
}

async fn list_presets(State(state): State<AppState>) -> AppResult<Json<Value>> {
    Ok(Json(json!(state.database.presets()?)))
}

#[derive(Deserialize)]
struct SavePresetBody {
    name: String,
    server_id: String,
}

/// capture a server's setup under a name
async fn save_preset(State(state): State<AppState>, Json(body): Json<SavePresetBody>) -> AppResult<Json<Value>> {
    let name = body.name.trim();
    if name.is_empty() {
        return Err(AppError::BadRequest("give the preset a name".into()));
    }
    let server = find(&state, &body.server_id)?;
    let edited = state.database.edited_config_paths(&server.id)?;
    let captured = presets::capture(&server, &state.hosting.data_directory(&server.id), &edited);
    let preset = state.database.insert_preset(name, Some(&server.id), &captured)?;
    Ok(Json(json!(preset)))
}

async fn delete_preset(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Json<Value>> {
    Ok(Json(json!({ "deleted": state.database.delete_preset(&id)? })))
}

#[derive(Deserialize)]
struct ApplyPresetBody {
    preset_id: String,
}

/// a preset rewrites config files, so only onto a server that is not running
pub async fn apply_to(state: &AppState, server_id: &str, preset_id: &str) -> AppResult<crate::model::Server> {
    let mut server = find(state, server_id)?;
    let preset = state.database.preset(preset_id)?.ok_or_else(|| AppError::NotFound(format!("no preset {preset_id}")))?;
    let phase = state.hosting.status(&server.id).await.phase;
    if !matches!(phase, Phase::Stopped | Phase::Sleeping | Phase::Crashed) {
        return Err(AppError::BadRequest(format!("stop {} first; a preset rewrites its config files", server.name)));
    }
    let directory = state.hosting.data_directory(&server.id);
    let written = presets::apply(&preset.body, &mut server, &directory)?;
    for (path, before, after) in &written {
        state.database.record_config_edit(&server.id, path, before.as_deref(), after)?;
    }
    state.database.update_server(&server)?;
    Ok(server)
}

async fn apply_preset(State(state): State<AppState>, Path(id): Path<String>, Json(body): Json<ApplyPresetBody>) -> AppResult<Json<Value>> {
    let server = apply_to(&state, &id, &body.preset_id).await?;
    Ok(Json(describe(&state, &server).await))
}

async fn fork_server(State(state): State<AppState>, Path(id): Path<String>, Json(body): Json<ForkRequest>) -> AppResult<Json<Value>> {
    let original = find(&state, &id)?;
    let forked = fork(&state, &original, body).await?;
    Ok(Json(describe(&state, &forked).await))
}
