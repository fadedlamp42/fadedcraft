//! http routes for hosted servers, including a live log stream (sse).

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

use crate::error::{AppError, AppResult};
use crate::model::{now, Loader, Server};
use crate::ping::ping;
use crate::state::AppState;
use crate::verify::{server_environment, stage_pack};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/servers", get(list_servers).post(create_server))
        .route("/api/servers/{id}", get(get_server).delete(delete_server))
        .route("/api/servers/{id}/stop", post(stop_server))
        .route("/api/servers/{id}/start", post(start_server))
        .route("/api/servers/{id}/ping", post(ping_server))
        .route("/api/servers/{id}/logs", get(logs))
        .route("/api/servers/{id}/logs/stream", get(log_stream))
}

async fn describe(state: &AppState, server: &Server) -> Value {
    json!({
        "server": server,
        "status": state.hosting.status(&server.id).await,
        "address": format!("{}:{}", state.config.public_host, server.port),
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
    let server = Server {
        id: uuid::Uuid::new_v4().simple().to_string()[..10].to_string(),
        name: if body.name.trim().is_empty() { format!("{loader:?} {game_version}") } else { body.name.trim().to_string() },
        pack_id: pack.as_ref().map(|p| p.id.clone()),
        revision: revision.as_ref().map(|r| r.number),
        game_version,
        loader,
        port: state.next_free_port()?,
        memory: body.memory.unwrap_or_else(|| state.config.default_server_memory.clone()),
        created_at: now(),
        ephemeral: false,
    };
    state.database.insert_server(&server)?;
    if let (Some(pack), Some(revision)) = (&pack, &revision) {
        stage_pack(&state.hosting, &server, pack, revision)?;
    }
    let motd = match (&pack, &revision) {
        (Some(pack), Some(revision)) => format!("{} r{} (fadedcraft)", pack.name, revision.number),
        _ => format!("{} (fadedcraft)", server.name),
    };
    let environment = server_environment(&server, revision.as_ref(), &motd);
    let hosting = state.hosting.clone();
    let launched = server.clone();
    tokio::spawn(async move {
        if let Err(error) = hosting.launch(&launched, environment).await {
            hosting.note(&launched.id, format!("[fadedcraft] ERROR launching: {error}")).await;
        }
    });
    Ok(Json(describe(&state, &server).await))
}

fn find(state: &AppState, id: &str) -> AppResult<Server> {
    state.database.get_server(id)?.ok_or_else(|| AppError::NotFound(format!("no server {id}")))
}

async fn get_server(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Json<Value>> {
    let server = find(&state, &id)?;
    Ok(Json(describe(&state, &server).await))
}

async fn delete_server(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Json<Value>> {
    find(&state, &id)?;
    state.hosting.remove(&id).await?;
    state.database.delete_server(&id)?;
    Ok(Json(json!({ "deleted": true })))
}

async fn stop_server(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Json<Value>> {
    find(&state, &id)?;
    state.hosting.stop(&id).await?;
    Ok(Json(json!({ "stopping": true })))
}

async fn start_server(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Json<Value>> {
    let server = find(&state, &id)?;
    state.hosting.restart(&server).await?;
    Ok(Json(describe(&state, &server).await))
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
