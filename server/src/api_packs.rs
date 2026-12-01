//! http routes for mods and packs.

use axum::extract::{Path, Query, State};
use axum::http::header;
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::changes::{diff, propose, Edit};
use crate::error::{AppError, AppResult};
use crate::model::{now, Loader, Server};
use crate::modrinth::SearchQuery;
use crate::state::AppState;
use crate::{import, mrpack, verify};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/meta/game-versions", get(game_versions))
        .route("/api/meta/categories", get(categories))
        .route("/api/mods/search", get(search))
        .route("/api/mods/{id}", get(project))
        .route("/api/mods/{id}/versions", get(project_versions))
        .route("/api/packs", get(list_packs).post(create_pack))
        .route("/api/packs/import", post(import_pack))
        .route("/api/packs/{id}", get(get_pack).delete(delete_pack))
        .route("/api/packs/{id}/preview", post(preview))
        .route("/api/packs/{id}/revisions", post(commit))
        .route("/api/packs/{id}/revisions/{number}", get(get_revision))
        .route("/api/packs/{id}/revisions/{number}/mrpack", get(download_mrpack))
        .route("/api/packs/{id}/revisions/{number}/verify", post(start_verification))
        .route("/api/packs/{id}/diff", get(get_diff))
        .route("/api/packs/{id}/fork", post(fork))
}

#[derive(Deserialize)]
struct VersionsQuery {
    #[serde(default)]
    all: bool,
}

async fn game_versions(State(state): State<AppState>, Query(query): Query<VersionsQuery>) -> AppResult<Json<Value>> {
    let versions = state.modrinth.game_versions().await?;
    let filtered: Vec<Value> = versions
        .into_iter()
        .filter(|version| query.all || version["version_type"] == "release")
        .map(|version| json!({ "version": version["version"], "major": version["major"], "date": version["date"] }))
        .collect();
    Ok(Json(Value::Array(filtered)))
}

async fn categories(State(state): State<AppState>) -> AppResult<Json<Value>> {
    let categories: Vec<Value> = state
        .modrinth
        .categories()
        .await?
        .into_iter()
        .filter(|category| category["project_type"] == "mod" && category["header"] == "categories")
        .collect();
    Ok(Json(Value::Array(categories)))
}

async fn search(State(state): State<AppState>, Query(query): Query<SearchQuery>) -> AppResult<Json<Value>> {
    Ok(Json(serde_json::to_value(state.modrinth.search(&query).await?).expect("serializes")))
}

async fn project(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Json<Value>> {
    Ok(Json(serde_json::to_value(state.modrinth.project(&id).await?).expect("serializes")))
}

async fn project_versions(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Json<Value>> {
    Ok(Json(serde_json::to_value(state.modrinth.all_versions(&id).await?).expect("serializes")))
}

async fn list_packs(State(state): State<AppState>) -> AppResult<Json<Value>> {
    Ok(Json(serde_json::to_value(state.database.list_packs()?).expect("serializes")))
}

#[derive(Deserialize)]
struct NewPack {
    name: String,
    #[serde(default)]
    description: String,
    game_version: String,
    loader: Loader,
    #[serde(default)]
    mods: Vec<String>,
    #[serde(default)]
    allow_partial: bool,
}

async fn create_pack(State(state): State<AppState>, Json(body): Json<NewPack>) -> AppResult<Json<Value>> {
    if body.name.trim().is_empty() {
        return Err(AppError::BadRequest("a pack needs a name".into()));
    }
    let edit = Edit {
        add: body.mods,
        game_version: Some(body.game_version),
        loader: Some(body.loader),
        allow_partial: body.allow_partial,
        message: Some("create pack".into()),
        ..Default::default()
    };
    let proposal = propose(&state.modrinth, &state.http, None, &edit, None).await?;
    if !proposal.resolution.is_clean() && !body.allow_partial {
        return Ok(Json(json!({ "created": false, "proposal": proposal })));
    }
    let id = uuid::Uuid::new_v4().simple().to_string()[..10].to_string();
    state.database.create_pack(&id, body.name.trim(), &body.description)?;
    let number = state.database.append_revision(&id, &proposal.message, &proposal.lockfile)?;
    Ok(Json(json!({ "created": true, "id": id, "revision": number, "proposal": proposal })))
}

async fn get_pack(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Json<Value>> {
    let pack = state.database.get_pack(&id)?.ok_or_else(|| AppError::NotFound(format!("no pack {id}")))?;
    let revisions: Vec<_> = state.database.revisions(&id)?.iter().map(|revision| revision.summary()).collect();
    Ok(Json(json!({ "pack": pack, "revisions": revisions })))
}

async fn delete_pack(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Json<Value>> {
    Ok(Json(json!({ "deleted": state.database.delete_pack(&id)? > 0 })))
}

async fn proposal_for(state: &AppState, id: &str, edit: &Edit) -> AppResult<crate::changes::Proposal> {
    let latest = state.database.latest_revision(id)?.ok_or_else(|| AppError::NotFound(format!("no pack {id}")))?;
    let restore = match edit.restore_from {
        Some(number) => Some(
            state
                .database
                .revision(id, number)?
                .ok_or_else(|| AppError::NotFound(format!("no revision r{number}")))?
                .lockfile,
        ),
        None => None,
    };
    propose(&state.modrinth, &state.http, Some(&latest.lockfile), edit, restore).await
}

async fn preview(State(state): State<AppState>, Path(id): Path<String>, Json(edit): Json<Edit>) -> AppResult<Json<Value>> {
    Ok(Json(serde_json::to_value(proposal_for(&state, &id, &edit).await?).expect("serializes")))
}

async fn commit(State(state): State<AppState>, Path(id): Path<String>, Json(edit): Json<Edit>) -> AppResult<Json<Value>> {
    let proposal = proposal_for(&state, &id, &edit).await?;
    if !proposal.resolution.is_clean() && !edit.allow_partial {
        return Ok(Json(json!({ "committed": false, "proposal": proposal })));
    }
    if proposal.diff.is_empty() {
        return Ok(Json(json!({ "committed": false, "reason": "nothing changed", "proposal": proposal })));
    }
    let number = state.database.append_revision(&id, &proposal.message, &proposal.lockfile)?;
    Ok(Json(json!({ "committed": true, "revision": number, "proposal": proposal })))
}

async fn get_revision(State(state): State<AppState>, Path((id, number)): Path<(String, i64)>) -> AppResult<Json<Value>> {
    let revision = state.database.revision(&id, number)?.ok_or_else(|| AppError::NotFound(format!("no revision r{number}")))?;
    Ok(Json(serde_json::to_value(revision).expect("serializes")))
}

async fn download_mrpack(State(state): State<AppState>, Path((id, number)): Path<(String, i64)>) -> AppResult<impl IntoResponse> {
    let pack = state.database.get_pack(&id)?.ok_or_else(|| AppError::NotFound(format!("no pack {id}")))?;
    let revision = state.database.revision(&id, number)?.ok_or_else(|| AppError::NotFound(format!("no revision r{number}")))?;
    let overrides = state.database.overrides(&id)?;
    let bytes = mrpack::build(&pack, number, &revision.lockfile, overrides.as_deref())?;
    let disposition = format!("attachment; filename=\"{}\"", mrpack::file_name(&pack, number));
    Ok(([(header::CONTENT_TYPE, "application/x-modrinth-modpack+zip".to_string()), (header::CONTENT_DISPOSITION, disposition)], bytes))
}

async fn start_verification(State(state): State<AppState>, Path((id, number)): Path<(String, i64)>) -> AppResult<Json<Value>> {
    let pack = state.database.get_pack(&id)?.ok_or_else(|| AppError::NotFound(format!("no pack {id}")))?;
    let revision = state.database.revision(&id, number)?.ok_or_else(|| AppError::NotFound(format!("no revision r{number}")))?;
    let server = Server {
        id: format!("verify-{}", &uuid::Uuid::new_v4().simple().to_string()[..8]),
        name: format!("verify {} r{number}", pack.name),
        pack_id: Some(id.clone()),
        revision: Some(number),
        game_version: revision.lockfile.game_version.clone(),
        loader: revision.lockfile.loader,
        port: state.next_free_port()?,
        memory: state.config.default_server_memory.clone(),
        created_at: now(),
        ephemeral: true,
    };
    state.database.insert_server(&server)?;
    tokio::spawn(verify::verify(state.hosting.clone(), state.database.clone(), pack, revision, server.clone()));
    Ok(Json(json!({ "started": true, "server_id": server.id })))
}

#[derive(Deserialize)]
struct DiffQuery {
    from: i64,
    to: i64,
}

async fn get_diff(State(state): State<AppState>, Path(id): Path<String>, Query(query): Query<DiffQuery>) -> AppResult<Json<Value>> {
    let load = |number: i64| {
        state.database.revision(&id, number)?.ok_or_else(|| AppError::NotFound(format!("no revision r{number}")))
    };
    let (from, to) = (load(query.from)?, load(query.to)?);
    Ok(Json(serde_json::to_value(diff(&from.lockfile, &to.lockfile)).expect("serializes")))
}

#[derive(Deserialize)]
struct ForkBody {
    name: String,
    revision: Option<i64>,
}

async fn fork(State(state): State<AppState>, Path(id): Path<String>, Json(body): Json<ForkBody>) -> AppResult<Json<Value>> {
    let source = match body.revision {
        Some(number) => state.database.revision(&id, number)?,
        None => state.database.latest_revision(&id)?,
    }
    .ok_or_else(|| AppError::NotFound(format!("no pack {id}")))?;
    let original = state.database.get_pack(&id)?.ok_or_else(|| AppError::NotFound(format!("no pack {id}")))?;
    let new_id = uuid::Uuid::new_v4().simple().to_string()[..10].to_string();
    state.database.create_pack(&new_id, &body.name, &original.description)?;
    let message = format!("fork of {} r{}", original.name, source.number);
    state.database.append_revision(&new_id, &message, &source.lockfile)?;
    Ok(Json(json!({ "id": new_id })))
}

#[derive(Deserialize)]
struct ImportBody {
    project: String,
    version_id: Option<String>,
    name: Option<String>,
}

async fn import_pack(State(state): State<AppState>, Json(body): Json<ImportBody>) -> AppResult<Json<Value>> {
    let report = import::import(&state.modrinth, &body.project, body.version_id.as_deref()).await?;
    let id = uuid::Uuid::new_v4().simple().to_string()[..10].to_string();
    let name = body.name.filter(|name| !name.trim().is_empty()).unwrap_or_else(|| report.name.clone());
    state.database.create_pack(&id, &name, &report.description)?;
    if let Some(zip) = &report.overrides_zip {
        state.database.set_overrides(&id, zip)?;
    }
    let message = format!("import {} {} from modrinth", report.name, report.source_version);
    let number = state.database.append_revision(&id, &message, &report.lockfile)?;
    Ok(Json(json!({ "id": id, "revision": number, "report": report })))
}
