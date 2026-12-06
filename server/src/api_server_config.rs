//! http routes for changing a server: its fadedcraft settings (memory, java,
//! autofix, backups), its server.properties through a validated form, its
//! config files, and its world backups.
//!
//! every save says what happens next: a stopped server just keeps the new
//! settings; a running one either restarts after a countdown or is marked
//! "restart needed" so the change applies at its next start.

use axum::extract::{Path, Query, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::api_servers::find;
use crate::backups;
use crate::diagnose::{JAVA_TAGS, MEMORY_STEPS};
use crate::error::{AppError, AppResult};
use crate::files;
use crate::lifecycle::{self, Countdown};
use crate::model::Server;
use crate::properties::{apply_edits, PropertiesFile, MANAGED_KEYS, SCHEMA};
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/servers/{id}/settings", get(get_settings).put(save_settings))
        .route("/api/servers/{id}/files", get(list_files))
        .route("/api/servers/{id}/files/content", get(read_file).put(write_file))
        .route("/api/servers/{id}/files/history", get(file_history))
        .route("/api/servers/{id}/files/keys", post(set_file_keys))
        .route("/api/servers/{id}/backups", get(list_backups).post(take_backup))
        .route("/api/servers/{id}/backups/restore", post(restore_backup))
        .route("/api/servers/{id}/new-world", post(new_world))
}

fn properties_of(state: &AppState, server: &Server) -> PropertiesFile {
    PropertiesFile::parse(&std::fs::read_to_string(state.hosting.data_directory(&server.id).join("server.properties")).unwrap_or_default())
}

async fn get_settings(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Json<Value>> {
    let server = find(&state, &id)?;
    let properties = properties_of(&state, &server);
    let entries = properties.entries();
    let level = properties.get("level-name").unwrap_or_else(|| "world".into());
    let world_exists = state.hosting.data_directory(&id).join(&level).join("level.dat").exists();
    Ok(Json(json!({
        "settings": {
            "name": server.name,
            "memory": server.memory,
            "java_tag": server.java_tag,
            "java_default": crate::docker::java_tag(&server.game_version),
            "autofix": server.autofix,
            "backup_interval_hours": server.backup_interval_hours,
            "sleep_after_minutes": server.sleep_after_minutes,
        },
        "memory_options": MEMORY_STEPS,
        "java_options": JAVA_TAGS.iter().map(|(_, tag)| tag).collect::<Vec<_>>(),
        "schema": SCHEMA,
        "values": entries.iter().filter(|(key, _)| !MANAGED_KEYS.contains(&key.as_str())).collect::<Vec<_>>(),
        "managed": entries.iter().filter(|(key, _)| MANAGED_KEYS.contains(&key.as_str()) && key != "rcon.password").collect::<Vec<_>>(),
        "world_exists": world_exists,
        "running": state.hosting.is_running(&id).await,
        "restart_needed": state.hosting.status(&id).await.restart_needed,
    })))
}

/// after a change: nothing, a countdown restart, or a note that it waits for the next start
#[derive(Deserialize, Default)]
struct Then {
    /// "save" (apply at next start) or "restart"
    #[serde(default)]
    then: String,
    #[serde(default)]
    countdown: Countdown,
}

async fn apply_then(state: &AppState, server: &Server, then: Then) -> AppResult<&'static str> {
    if !state.hosting.is_running(&server.id).await {
        return Ok("saved; it applies when the server starts");
    }
    if then.then == "restart" {
        lifecycle::schedule(state, server, "restart", then.countdown).await?;
        return Ok("saved; the server restarts to apply it");
    }
    state.hosting.mark_restart_needed(&server.id).await;
    Ok("saved; restart the server to apply it")
}

#[derive(Deserialize)]
struct SettingsBody {
    name: Option<String>,
    memory: Option<String>,
    /// "default" goes back to the game version's java
    java_tag: Option<String>,
    autofix: Option<bool>,
    backup_interval_hours: Option<u32>,
    sleep_after_minutes: Option<u32>,
    #[serde(default)]
    properties: Vec<(String, String)>,
    #[serde(flatten)]
    then: Then,
}

async fn save_settings(State(state): State<AppState>, Path(id): Path<String>, Json(body): Json<SettingsBody>) -> AppResult<Json<Value>> {
    let mut server = find(&state, &id)?;
    if let Some(memory) = body.memory.filter(|memory| memory != &server.memory) {
        if !MEMORY_STEPS.contains(&memory.as_str()) {
            return Err(AppError::BadRequest(format!("memory must be one of {}", MEMORY_STEPS.join(", "))));
        }
        server.memory = memory;
    }
    if let Some(tag) = body.java_tag {
        server.java_tag = match tag.as_str() {
            "default" | "" => None,
            tag if JAVA_TAGS.iter().any(|(_, known)| *known == tag) => Some(tag.to_string()),
            other => return Err(AppError::BadRequest(format!("{other} is not a java fadedcraft can run"))),
        };
    }
    if let Some(name) = body.name.map(|name| name.trim().to_string()).filter(|name| !name.is_empty()) {
        server.name = name;
    }
    if let Some(autofix) = body.autofix {
        server.autofix = autofix;
    }
    if let Some(hours) = body.backup_interval_hours {
        server.backup_interval_hours = hours.min(24 * 7);
    }
    if let Some(minutes) = body.sleep_after_minutes {
        server.sleep_after_minutes = minutes.min(24 * 60);
    }
    if !body.properties.is_empty() {
        let path = state.hosting.data_directory(&id).join("server.properties");
        let before = std::fs::read_to_string(&path).ok();
        let mut file = PropertiesFile::parse(before.as_deref().unwrap_or(""));
        apply_edits(&mut file, &body.properties)?;
        std::fs::create_dir_all(state.hosting.data_directory(&id)).map_err(|error| AppError::Internal(error.into()))?;
        std::fs::write(&path, file.render()).map_err(|error| AppError::Internal(error.into()))?;
        state.database.record_config_edit(&id, "server.properties", before.as_deref(), &file.render())?;
    }
    state.database.update_server(&server)?;
    let outcome = apply_then(&state, &server, body.then).await?;
    Ok(Json(json!({ "saved": true, "outcome": outcome })))
}

async fn list_files(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Json<Value>> {
    find(&state, &id)?;
    Ok(Json(json!({ "files": files::list(&state.hosting.data_directory(&id)) })))
}

#[derive(Deserialize)]
struct PathQuery {
    path: String,
}

async fn read_file(State(state): State<AppState>, Path(id): Path<String>, Query(query): Query<PathQuery>) -> AppResult<Json<Value>> {
    find(&state, &id)?;
    Ok(Json(json!({ "path": query.path, "content": files::read(&state.hosting.data_directory(&id), &query.path)? })))
}

#[derive(Deserialize)]
struct FileBody {
    path: String,
    content: String,
    #[serde(flatten)]
    then: Then,
}

async fn write_file(State(state): State<AppState>, Path(id): Path<String>, Json(body): Json<FileBody>) -> AppResult<Json<Value>> {
    let server = find(&state, &id)?;
    let before = files::write(&state.hosting.data_directory(&id), &body.path, &body.content)?;
    state.database.record_config_edit(&id, &body.path, before.as_deref(), &body.content)?;
    let outcome = apply_then(&state, &server, body.then).await?;
    Ok(Json(json!({ "saved": true, "outcome": outcome })))
}

#[derive(Deserialize)]
struct KeysBody {
    path: String,
    /// [key, new value as written in the file]
    changes: Vec<(String, String)>,
}

/// change named settings in a config file, leaving every other line alone; saved with undo history.
/// while the server runs the change waits for its next start (`config_pending`): a mod that writes its
/// settings back on shutdown would otherwise undo it on the very restart meant to apply it
async fn set_file_keys(State(state): State<AppState>, Path(id): Path<String>, Json(body): Json<KeysBody>) -> AppResult<Json<Value>> {
    let server = find(&state, &id)?;
    if body.changes.is_empty() {
        return Err(AppError::BadRequest("name at least one setting to change".into()));
    }
    let directory = state.hosting.data_directory(&id);
    let text = files::read(&directory, &body.path)?;
    // checked now either way, so a change that cannot apply is refused while the person is still here
    let changed = crate::config_keys::set(&text, &body.changes).map_err(AppError::BadRequest)?;
    let keys = body.changes.iter().map(|(key, value)| format!("{key} = {value}")).collect::<Vec<_>>().join(", ");
    if state.hosting.is_running(&server.id).await {
        crate::config_pending::queue(&state.database, &id, &body.path, &body.changes)?;
        let outcome = format!(
            "{} is running, so {keys} will be written into {} when it next starts (after its mods saved their own settings on shutdown); restart it to apply",
            server.name, body.path
        );
        return Ok(Json(json!({ "saved": false, "queued": true, "restart_needed": true, "changes": body.changes, "outcome": outcome })));
    }
    let before = files::write(&directory, &body.path, &changed)?;
    state.database.record_config_edit(&id, &body.path, before.as_deref(), &changed)?;
    Ok(Json(json!({ "saved": true, "queued": false, "restart_needed": false, "changes": body.changes, "outcome": format!("wrote {keys} into {}", body.path) })))
}

async fn file_history(State(state): State<AppState>, Path(id): Path<String>, Query(query): Query<PathQuery>) -> AppResult<Json<Value>> {
    find(&state, &id)?;
    Ok(Json(json!({ "edits": state.database.config_edits(&id, &query.path)? })))
}

async fn list_backups(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Json<Value>> {
    let server = find(&state, &id)?;
    Ok(Json(json!({
        "backups": backups::list(&state, &id),
        "interval_hours": server.backup_interval_hours,
        "kept": state.config.backups_kept,
        "remote": state.config.backup_remote,
        "last_sync": state.backups.lock().await.get(&id).cloned(),
        "directory": backups::directory(&state, &id),
    })))
}

async fn take_backup(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Json<Value>> {
    let server = find(&state, &id)?;
    Ok(Json(json!({ "backup": backups::create(&state, &server, "manual").await? })))
}

#[derive(Deserialize)]
struct RestoreBody {
    name: String,
}

async fn restore_backup(State(state): State<AppState>, Path(id): Path<String>, Json(body): Json<RestoreBody>) -> AppResult<Json<Value>> {
    let server = find(&state, &id)?;
    Ok(Json(json!({ "outcome": backups::restore(&state, &server, &body.name).await? })))
}

async fn new_world(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Json<Value>> {
    let server = find(&state, &id)?;
    Ok(Json(json!({ "outcome": backups::new_world(&state, &server).await? })))
}
