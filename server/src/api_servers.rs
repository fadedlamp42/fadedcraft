//! http routes for hosted servers: create, start, stop and restart (with an
//! in-game countdown), the console, the live log stream (sse), and the
//! diagnoses and fixes for a server that will not stay up.

use std::convert::Infallible;
use std::time::Duration;

use axum::extract::{Path, Query, State};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures_util::Stream;
use serde::Deserialize;
use serde_json::{json, Value};
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::StreamExt;

use crate::autofix::{diagnose_server, fix_server};
use crate::diagnose::FixAction;
use crate::error::{AppError, AppResult};
use crate::lifecycle::{self, Countdown};
use crate::model::{Loader, Server};
use crate::ping::ping;
use crate::state::AppState;
use crate::verify::stage_pack;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/servers", get(list_servers).post(create_server))
        .route("/api/servers/{id}", get(get_server).delete(delete_server))
        .route("/api/servers/{id}/stop", post(stop_server))
        .route("/api/servers/{id}/start", post(start_server))
        .route("/api/servers/{id}/restart", post(restart_server))
        .route("/api/servers/{id}/scheduled", axum::routing::delete(cancel_scheduled))
        .route("/api/servers/{id}/command", post(run_command))
        .route("/api/servers/{id}/fix", post(apply_fix))
        .route("/api/servers/{id}/ping", post(ping_server))
        .route("/api/servers/{id}/logs", get(logs))
        .route("/api/servers/{id}/logs/stream", get(log_stream))
        .route("/api/servers/{id}/upgrade", get(upgrade_plan))
        .route("/api/servers/{id}/preview", post(start_preview).delete(end_preview))
        .route("/api/servers/{id}/move", post(move_server))
        .route("/api/servers/{id}/spawn", post(set_spawn))
}

/// every way to reach a server, most useful first
pub fn addresses(state: &AppState, server: &Server) -> Vec<Value> {
    let mut addresses = vec![json!({ "label": state.config.public_label, "address": format!("{}:{}", state.config.public_host, server.port) })];
    if let Some(lan) = state.config.lan_address() {
        addresses.push(json!({ "label": "On your home network", "address": format!("{lan}:{}", server.port) }));
    }
    addresses
}

pub async fn describe(state: &AppState, server: &Server) -> Value {
    let found = if server.ephemeral { vec![] } else { diagnose_server(state, server).await };
    let revision = match (&server.pack_id, server.revision) {
        (Some(pack_id), Some(number)) => state.database.revision(pack_id, number).ok().flatten(),
        _ => None,
    };
    let diagnoses = crate::diagnosis_review::review(state, server.pack_id.as_deref(), revision.as_ref().map(|revision| &revision.lockfile), found).await;
    let addresses = addresses(state, server);
    json!({
        "server": server,
        "status": state.hosting.status(&server.id).await,
        "address": addresses[0]["address"],
        "addresses": addresses,
        "diagnoses": diagnoses,
    })
}

async fn list_servers(State(state): State<AppState>) -> AppResult<Json<Value>> {
    let mut described = Vec::new();
    for server in state.database.list_servers()? {
        described.push(describe(&state, &server).await);
    }
    Ok(Json(Value::Array(described)))
}

#[derive(Deserialize)]
struct NewServer {
    name: String,
    pack_id: Option<String>,
    revision: Option<i64>,
    game_version: Option<String>,
    loader: Option<Loader>,
    memory: Option<String>,
    /// start set up like a saved preset (its memory wins over `memory`)
    preset_id: Option<String>,
}

async fn create_server(State(state): State<AppState>, Json(body): Json<NewServer>) -> AppResult<Json<Value>> {
    let (pack, revision) = match &body.pack_id {
        Some(pack_id) => {
            let pack = state.database.get_pack(pack_id)?.ok_or_else(|| AppError::NotFound(format!("no pack {pack_id}")))?;
            let revision = match body.revision {
                Some(number) => state.database.revision(pack_id, number)?,
                None => state.database.latest_revision(pack_id)?,
            }
            .ok_or_else(|| AppError::NotFound("no such revision".into()))?;
            (Some(pack), Some(revision))
        }
        None => (None, None),
    };
    let game_version = revision
        .as_ref()
        .map(|r| r.lockfile.game_version.clone())
        .or(body.game_version.clone())
        .ok_or_else(|| AppError::BadRequest("pick a pack or a game version".into()))?;
    let loader = revision.as_ref().map(|r| r.lockfile.loader).or(body.loader).unwrap_or(Loader::Vanilla);
    if pack.is_none() {
        state.targets.get(&state.modrinth, &state.http).await?.check(loader, &game_version)?;
    }
    let requested = body.memory.unwrap_or_else(|| state.config.default_server_memory.clone());
    let hints = pack.as_ref().map(|pack| pack.hints.clone()).unwrap_or_default();
    let name = if body.name.trim().is_empty() { format!("{} {game_version}", crate::model::loader_label(loader)) } else { body.name.trim().to_string() };
    let mut server = Server::hosted(name, game_version, loader, state.next_free_port()?, requested);
    // a pack that proved it needs more memory (autofix learned it) gets at least that
    server.memory = crate::verify::larger_memory(&server.memory, hints.memory.as_deref().unwrap_or(""));
    server.java_tag = hints.java_tag;
    server.pack_id = pack.as_ref().map(|p| p.id.clone());
    server.revision = revision.as_ref().map(|r| r.number);
    let preset = match &body.preset_id {
        Some(preset_id) => Some(state.database.preset(preset_id)?.ok_or_else(|| AppError::NotFound(format!("no preset {preset_id}")))?),
        None => None,
    };
    let written = match &preset {
        Some(preset) => {
            let directory = state.hosting.data_directory(&server.id);
            crate::presets::apply(&preset.body, &mut server, &directory)?
        }
        None => vec![],
    };
    state.database.insert_server(&server)?;
    for (path, before, after) in &written {
        state.database.record_config_edit(&server.id, path, before.as_deref(), after)?;
    }
    if let (Some(pack), Some(revision)) = (&pack, &revision) {
        stage_pack(&state.hosting, &server, pack, revision)?;
    }
    let background = state.clone();
    let launched = server.clone();
    tokio::spawn(async move {
        if let Err(error) = lifecycle::start(&background, &launched).await {
            background.hosting.note(&launched.id, format!("[fadedcraft] ERROR launching: {error}")).await;
        }
    });
    Ok(Json(describe(&state, &server).await))
}

pub fn find(state: &AppState, id: &str) -> AppResult<Server> {
    state.database.get_server(id)?.ok_or_else(|| AppError::NotFound(format!("no server {id}")))
}

async fn get_server(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Json<Value>> {
    let server = find(&state, &id)?;
    Ok(Json(describe(&state, &server).await))
}

/// the server and its world go; its backups stay, in case the delete was a mistake
async fn delete_server(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Json<Value>> {
    find(&state, &id)?;
    if let Some(preview) = crate::upgrade::preview_for(&state, &id)? {
        crate::upgrade::end_preview(&state, &preview).await?;
    }
    state.hosting.set_scheduled(&id, None).await;
    crate::sleep::release_port(&id).await;
    state.hosting.remove(&id).await?;
    state.database.delete_server(&id)?;
    Ok(Json(json!({ "deleted": true, "backups_kept_in": crate::backups::directory(&state, &id) })))
}

async fn stop_server(State(state): State<AppState>, Path(id): Path<String>, body: Option<Json<Countdown>>) -> AppResult<Json<Value>> {
    let server = find(&state, &id)?;
    let countdown = body.map(|Json(countdown)| countdown).unwrap_or_default();
    if countdown.delay_seconds == 0 {
        state.hosting.set_scheduled(&id, None).await;
        state.hosting.stop(&id).await?;
        return Ok(Json(json!({ "stopping": true })));
    }
    lifecycle::schedule(&state, &server, "stop", countdown).await?;
    Ok(Json(describe(&state, &server).await))
}

async fn start_server(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Json<Value>> {
    let server = find(&state, &id)?;
    state.hosting.forget_repairs(&id).await;
    lifecycle::start(&state, &server).await?;
    Ok(Json(describe(&state, &server).await))
}

async fn restart_server(State(state): State<AppState>, Path(id): Path<String>, body: Option<Json<Countdown>>) -> AppResult<Json<Value>> {
    let server = find(&state, &id)?;
    lifecycle::schedule(&state, &server, "restart", body.map(|Json(countdown)| countdown).unwrap_or_default()).await?;
    Ok(Json(describe(&state, &server).await))
}

async fn cancel_scheduled(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Json<Value>> {
    let server = find(&state, &id)?;
    lifecycle::cancel(&state, &server).await?;
    Ok(Json(describe(&state, &server).await))
}

#[derive(Deserialize)]
struct CommandBody {
    command: String,
}

async fn run_command(State(state): State<AppState>, Path(id): Path<String>, Json(body): Json<CommandBody>) -> AppResult<Json<Value>> {
    let server = find(&state, &id)?;
    Ok(Json(json!({ "output": lifecycle::command(&state, &server, &body.command).await? })))
}

#[derive(Deserialize)]
struct FixBody {
    action: FixAction,
    /// when the server is running: restart it after this countdown so the fix applies
    countdown: Option<Countdown>,
}

/// apply a fix by hand; a stopped or crashed server boots again with it
async fn apply_fix(State(state): State<AppState>, Path(id): Path<String>, Json(body): Json<FixBody>) -> AppResult<Json<Value>> {
    let description = fix_server(&state, &id, &body.action, "fix").await?;
    let server = find(&state, &id)?;
    state.hosting.note(&id, format!("[fadedcraft] fix: {description}")).await;
    if state.hosting.is_running(&id).await {
        match body.countdown {
            Some(countdown) => lifecycle::schedule(&state, &server, "restart", countdown).await?,
            None => state.hosting.mark_restart_needed(&id).await,
        }
    } else {
        state.hosting.forget_repairs(&id).await;
        lifecycle::start(&state, &server).await?;
    }
    Ok(Json(json!({ "description": description, "server": describe(&state, &server).await })))
}

async fn ping_server(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Json<Value>> {
    let server = find(&state, &id)?;
    match ping("127.0.0.1", server.port).await {
        Ok(result) => Ok(Json(json!({ "reachable": true, "ping": result }))),
        Err(error) => Ok(Json(json!({ "reachable": false, "error": error.to_string() }))),
    }
}

#[derive(Deserialize)]
struct LogQuery {
    lines: Option<usize>,
}

async fn logs(State(state): State<AppState>, Path(id): Path<String>, Query(query): Query<LogQuery>) -> AppResult<Json<Value>> {
    find(&state, &id)?;
    Ok(Json(json!({ "lines": state.hosting.log_tail(&id, query.lines.unwrap_or(500)).await })))
}

async fn log_stream(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Sse<impl Stream<Item = Result<Event, Infallible>>>> {
    find(&state, &id)?;
    let receiver = state.hosting.subscribe(&id).await;
    let stream = BroadcastStream::new(receiver)
        .filter_map(|line| line.ok())
        .map(|line| Ok(Event::default().data(line)));
    Ok(Sse::new(stream).keep_alive(KeepAlive::new().interval(Duration::from_secs(15))))
}

#[derive(Deserialize)]
struct RevisionQuery {
    revision: Option<i64>,
}

/// what moving this server to another revision would add, remove and update,
/// with its world scanned for everything the removed mods own
async fn upgrade_plan(State(state): State<AppState>, Path(id): Path<String>, Query(query): Query<RevisionQuery>) -> AppResult<Json<Value>> {
    let server = find(&state, &id)?;
    Ok(Json(json!(crate::upgrade::plan(&state, &server, query.revision).await?)))
}

#[derive(Deserialize, Default)]
struct PreviewBody {
    revision: Option<i64>,
}

async fn start_preview(State(state): State<AppState>, Path(id): Path<String>, body: Option<Json<PreviewBody>>) -> AppResult<Json<Value>> {
    let server = find(&state, &id)?;
    let body = body.map(|Json(body)| body).unwrap_or_default();
    let preview = crate::upgrade::start_preview(&state, &server, body.revision).await?;
    Ok(Json(describe(&state, &preview).await))
}

/// `id` is the real server; its preview goes, the real world is untouched
async fn end_preview(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Json<Value>> {
    find(&state, &id)?;
    let preview = crate::upgrade::preview_for(&state, &id)?.ok_or_else(|| AppError::NotFound("no preview running".into()))?;
    crate::upgrade::end_preview(&state, &preview).await?;
    Ok(Json(json!({ "ended": preview.id })))
}

#[derive(Deserialize, Default)]
struct MoveBody {
    /// put players' changed vanilla stats back while the world is stopped (on unless said otherwise)
    reset_player_stats: Option<bool>,
}

async fn move_server(State(state): State<AppState>, Path(id): Path<String>, body: Option<Json<MoveBody>>) -> AppResult<Json<Value>> {
    let server = find(&state, &id)?;
    let reset = body.and_then(|Json(body)| body.reset_player_stats).unwrap_or(true);
    let description = crate::upgrade::move_to_preview(&state, &server, reset).await?;
    let server = find(&state, &id)?;
    Ok(Json(json!({ "description": description, "server": describe(&state, &server).await })))
}

#[derive(Deserialize)]
struct SpawnBody {
    player: String,
}

/// a minecraft name: letters, digits and underscores, at most 16
fn is_player_name(name: &str) -> bool {
    (1..=16).contains(&name.len()) && name.chars().all(|character| character.is_ascii_alphanumeric() || character == '_')
}

/// make the world's spawn the spot a player is standing on. on a server this
/// never turns achievements off; that only happens with cheats in single player.
async fn set_spawn(State(state): State<AppState>, Path(id): Path<String>, Json(body): Json<SpawnBody>) -> AppResult<Json<Value>> {
    let server = find(&state, &id)?;
    if !is_player_name(&body.player) {
        return Err(AppError::BadRequest(format!("{} is not a minecraft player name", body.player)));
    }
    if !state.hosting.status(&id).await.players.contains(&body.player) {
        return Err(AppError::BadRequest(format!("{} is not online", body.player)));
    }
    let output = lifecycle::command(&state, &server, &format!("execute at {} run setworldspawn ~ ~ ~", body.player)).await?;
    Ok(Json(json!({ "output": output })))
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_real_player_names_reach_the_console() {
        assert!(super::is_player_name("Ana_42"));
        assert!(!super::is_player_name("Ana; op everyone"));
        assert!(!super::is_player_name(""));
        assert!(!super::is_player_name("a_name_that_is_far_too_long"));
    }
}
