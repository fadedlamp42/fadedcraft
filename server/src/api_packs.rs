//! http routes for mods and packs.

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::header;
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::changes::{diff, propose, Edit};
use crate::error::{AppError, AppResult};
use crate::model::{Loader, Server};
use crate::modrinth::SearchQuery;
use crate::state::AppState;
use crate::{import, mrpack, verify};

/// big modpacks ship hundreds of megabytes of overrides; axum's default 2 MB would refuse them
const MRPACK_UPLOAD_LIMIT: usize = 512 * 1024 * 1024;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/meta/game-versions", get(game_versions))
        .route("/api/meta/categories", get(categories))
        .route("/api/meta/targets", get(targets))
        .route("/api/mods/search", get(search))
        .route("/api/mods/{id}", get(project))
        .route("/api/mods/{id}/versions", get(project_versions))
        .route("/api/mods/{id}/page", get(project_page))
        .route("/api/mods/{id}/fit", get(project_fit))
        .route("/api/packs", get(list_packs).post(create_pack))
        .route("/api/packs/import", post(import_pack))
        .route("/api/packs/import-file", post(import_file).layer(DefaultBodyLimit::max(MRPACK_UPLOAD_LIMIT)))
        .route("/api/packs/{id}", get(get_pack).patch(rename_pack).delete(delete_pack))
        .route("/api/packs/{id}/preview", post(preview))
        .route("/api/packs/{id}/revisions", post(commit))
        .route("/api/packs/{id}/revisions/{number}", get(get_revision))
        .route("/api/packs/{id}/revisions/{number}/mrpack", get(download_mrpack))
        .route("/api/packs/{id}/revisions/{number}/verify", post(start_verification))
        .route("/api/packs/{id}/revisions/{number}/fix", post(fix_revision))
        .route("/api/packs/{id}/revisions/{number}/dependencies", get(crate::dependencies::dependencies))
        .route("/api/packs/{id}/diff", get(get_diff))
        .route("/api/packs/{id}/fork", post(fork))
        .route("/api/packs/{id}/overrides", post(crate::overrides::add_files).layer(DefaultBodyLimit::max(MRPACK_UPLOAD_LIMIT)))
        .route("/api/packs/{id}/seen-warnings/{key}", axum::routing::put(mark_seen).delete(unmark_seen))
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

async fn targets(State(state): State<AppState>) -> AppResult<Json<Value>> {
    Ok(Json(serde_json::to_value(state.targets.get(&state.modrinth, &state.http).await?).expect("serializes")))
}

/// everything a mod's own page shows, so the ui never sends anyone to another site
async fn project_page(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Json<Value>> {
    let project = state.modrinth.project_page(&id).await?;
    let members = state.modrinth.members(&id).await.unwrap_or(Value::Array(vec![]));
    let versions: Vec<Value> = state
        .modrinth
        .all_versions(&id)
        .await
        .unwrap_or_default()
        .into_iter()
        .take(200)
        .map(|version| {
            json!({
                "id": version.id,
                "name": version.name,
                "version_number": version.version_number,
                "version_type": version.version_type,
                "game_versions": version.game_versions,
                "loaders": version.loaders,
                "date_published": version.date_published,
                "dependencies": version.dependencies,
            })
        })
        .collect();
    Ok(Json(json!({ "project": project, "members": members, "versions": versions })))
}

#[derive(Deserialize)]
struct FitQuery {
    pack: String,
}

/// whether a mod can join a pack, and what else it would bring, without writing anything
async fn project_fit(State(state): State<AppState>, Path(id): Path<String>, Query(query): Query<FitQuery>) -> AppResult<Json<Value>> {
    let latest = state.database.latest_revision(&query.pack)?.ok_or_else(|| AppError::NotFound(format!("no pack {}", query.pack)))?;
    let project = state.modrinth.project(&id).await?;
    if latest.lockfile.mods.iter().any(|entry| entry.project_id == project.id) {
        return Ok(Json(json!({ "fits": true, "already": true })));
    }
    let edit = Edit { add: vec![project.id.clone()], ..Default::default() };
    let proposal = propose(&state.modrinth, &state.http, Some(&latest.lockfile), &edit, None).await?;
    let brings: Vec<&str> = proposal.diff.added.iter().filter(|entry| entry.project_id != project.id).map(|entry| entry.title.as_str()).collect();
    Ok(Json(json!({
        "fits": proposal.resolution.is_clean(),
        "already": false,
        "brings": brings,
        "unavailable": proposal.resolution.unavailable,
        "conflicts": proposal.resolution.conflicts,
        "changes_others": proposal.diff.changed,
    })))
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
    state.targets.get(&state.modrinth, &state.http).await?.check(body.loader, &body.game_version)?;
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

#[derive(Deserialize)]
struct RenameBody {
    name: String,
    description: Option<String>,
}

/// rename a pack (and optionally change its description); exports use the new name from now on
async fn rename_pack(State(state): State<AppState>, Path(id): Path<String>, Json(body): Json<RenameBody>) -> AppResult<Json<Value>> {
    let name = body.name.trim();
    if name.is_empty() || name.chars().count() > 80 {
        return Err(AppError::BadRequest("a pack name needs 1 to 80 characters".into()));
    }
    let description = body.description.as_deref().map(str::trim);
    if state.database.rename_pack(&id, name, description)? == 0 {
        return Err(AppError::NotFound(format!("no pack {id}")));
    }
    let pack = state.database.get_pack(&id)?.ok_or_else(|| AppError::NotFound(format!("no pack {id}")))?;
    Ok(Json(serde_json::to_value(pack).expect("serializes")))
}

async fn delete_pack(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Json<Value>> {
    Ok(Json(json!({ "deleted": state.database.delete_pack(&id)? > 0 })))
}

pub(crate) async fn proposal_for(state: &AppState, id: &str, edit: &Edit) -> AppResult<crate::changes::Proposal> {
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
    if restore.is_none() {
        let lockfile = &latest.lockfile;
        let ids: Vec<String> = lockfile.mods.iter().map(|entry| entry.project_id.clone()).chain(edit.add.iter().cloned()).collect();
        let game_version = edit.game_version.clone().unwrap_or_else(|| lockfile.game_version.clone());
        let loader = edit.loader.unwrap_or(lockfile.loader);
        state.modrinth.warm(&ids, &game_version, loader.modrinth_name()).await;
    }
    let edit = crate::dependencies::expand_removals(state, &latest.lockfile, edit).await?;
    propose(&state.modrinth, &state.http, Some(&latest.lockfile), &edit, restore).await
}

/// a version or loader change must land on a combination that exists
pub(crate) async fn check_target(state: &AppState, id: &str, edit: &Edit) -> AppResult<()> {
    if edit.game_version.is_none() && edit.loader.is_none() {
        return Ok(());
    }
    let latest = state.database.latest_revision(id)?.ok_or_else(|| AppError::NotFound(format!("no pack {id}")))?;
    let game_version = edit.game_version.clone().unwrap_or(latest.lockfile.game_version);
    state.targets.get(&state.modrinth, &state.http).await?.check(edit.loader.unwrap_or(latest.lockfile.loader), &game_version)
}

async fn preview(State(state): State<AppState>, Path(id): Path<String>, Json(edit): Json<Edit>) -> AppResult<Json<Value>> {
    check_target(&state, &id, &edit).await?;
    Ok(Json(serde_json::to_value(proposal_for(&state, &id, &edit).await?).expect("serializes")))
}

async fn commit(State(state): State<AppState>, Path(id): Path<String>, Json(edit): Json<Edit>) -> AppResult<Json<Value>> {
    check_target(&state, &id, &edit).await?;
    let proposal = proposal_for(&state, &id, &edit).await?;
    if !proposal.resolution.is_clean() && !edit.allow_partial {
        return Ok(Json(json!({ "committed": false, "proposal": proposal })));
    }
    if proposal.diff.is_empty() {
        // say why a removal did not take instead of a bare "nothing changed"
        let reason = match proposal.kept.is_empty() {
            true => "nothing changed".to_string(),
            false => proposal.kept.iter().map(|kept| kept.sentence()).collect::<Vec<_>>().join("; "),
        };
        return Ok(Json(json!({ "committed": false, "reason": reason, "proposal": proposal })));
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
    let overrides = state.database.overrides(&id, number)?;
    let bytes = mrpack::build(&pack, number, &revision.lockfile, overrides.as_deref())?;
    let disposition = format!("attachment; filename=\"{}\"", mrpack::file_name(&pack, number));
    Ok(([(header::CONTENT_TYPE, "application/x-modrinth-modpack+zip".to_string()), (header::CONTENT_DISPOSITION, disposition)], bytes))
}

#[derive(Deserialize, Default)]
struct VerifyBody {
    /// repair what it can and verify the repaired revision (default on)
    autofix: Option<bool>,
    /// the Fade conversation whose card started this; it is told when the verdict is in (`fade_reports`)
    conversation_id: Option<String>,
}

async fn start_verification(
    State(state): State<AppState>,
    Path((id, number)): Path<(String, i64)>,
    body: Option<Json<VerifyBody>>,
) -> AppResult<Json<Value>> {
    let pack = state.database.get_pack(&id)?.ok_or_else(|| AppError::NotFound(format!("no pack {id}")))?;
    let revision = state.database.revision(&id, number)?.ok_or_else(|| AppError::NotFound(format!("no revision r{number}")))?;
    let body = body.map(|Json(body)| body).unwrap_or_default();
    let autofix = body.autofix.unwrap_or(true);
    let report_to = body.conversation_id.filter(|id| !id.is_empty() && id.len() <= 40);
    let mut server = Server::hosted(
        format!("verify {} r{number}", pack.name),
        revision.lockfile.game_version.clone(),
        revision.lockfile.loader,
        state.next_free_port()?,
        state.config.default_server_memory.clone(),
    );
    // one verification server per pack, so its installed files can be reused (verify.rs keeps them warm)
    server.id = format!("verify-{id}");
    if state.database.get_server(&server.id)?.is_some() {
        return Err(AppError::BadRequest("this pack is already being verified; wait for that verdict".into()));
    }
    server.pack_id = Some(id.clone());
    server.revision = Some(number);
    server.ephemeral = true;
    server.autofix = false;
    server.backup_interval_hours = 0;
    state.database.insert_server(&server)?;
    tokio::spawn(verify::verify(state.clone(), pack, revision, server.clone(), autofix, report_to));
    Ok(Json(json!({ "started": true, "server_id": server.id, "autofix": autofix })))
}

#[derive(Deserialize)]
struct RevisionFixBody {
    action: crate::diagnose::FixAction,
}

/// apply a fix a broken verdict offered (removing a mod, say) as the next revision
async fn fix_revision(State(state): State<AppState>, Path((id, number)): Path<(String, i64)>, Json(body): Json<RevisionFixBody>) -> AppResult<Json<Value>> {
    let base = state.database.revision(&id, number)?.ok_or_else(|| AppError::NotFound(format!("no revision r{number}")))?;
    if !body.action.changes_pack() {
        return Err(AppError::BadRequest("that fix belongs to a server, not the pack; verifying again with autofix applies it".into()));
    }
    let (revision, message) = crate::autofix::fix_pack(&state, &id, &base, &body.action, "fix").await?;
    Ok(Json(json!({ "revision": revision, "message": message })))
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
    let new_id = crate::model::short_id();
    state.database.create_pack(&new_id, &body.name, &original.description)?;
    let message = format!("fork of {} r{}", original.name, source.number);
    let number = state.database.append_revision(&new_id, &message, &source.lockfile)?;
    // the fork exports the same configs and art as the revision it came from
    if let Some(zip) = state.database.overrides(&id, source.number)? {
        state.database.set_overrides(&new_id, number, &zip)?;
    }
    Ok(Json(json!({ "id": new_id })))
}

/// a warning read and set aside for this pack: folded away until it changes
async fn mark_seen(State(state): State<AppState>, Path((id, key)): Path<(String, String)>) -> AppResult<Json<Value>> {
    state.database.get_pack(&id)?.ok_or_else(|| AppError::NotFound(format!("no pack {id}")))?;
    state.database.mark_warning_seen(&id, &key, true)?;
    Ok(Json(json!({ "seen": true })))
}

async fn unmark_seen(State(state): State<AppState>, Path((id, key)): Path<(String, String)>) -> AppResult<Json<Value>> {
    state.database.mark_warning_seen(&id, &key, false)?;
    Ok(Json(json!({ "seen": false })))
}

#[derive(Deserialize)]
struct ImportBody {
    project: String,
    version_id: Option<String>,
    name: Option<String>,
}

async fn import_pack(State(state): State<AppState>, Json(body): Json<ImportBody>) -> AppResult<Json<Value>> {
    let report = import::import(&state.modrinth, &body.project, body.version_id.as_deref()).await?;
    let message = format!("import {} {} from modrinth", report.name, report.source_version);
    create_from_import(&state, report, body.name, message)
}

#[derive(Deserialize)]
struct ImportFileQuery {
    /// the uploaded file's name, for the revision message
    file_name: Option<String>,
    name: Option<String>,
}

/// an .mrpack dropped onto the packs page: the raw file is the body
async fn import_file(State(state): State<AppState>, Query(query): Query<ImportFileQuery>, bytes: Bytes) -> AppResult<Json<Value>> {
    let report = import::from_mrpack(&state.modrinth, bytes.to_vec()).await?;
    let source = query.file_name.unwrap_or_else(|| format!("{} {}", report.name, report.source_version));
    let message = format!("import {source}");
    create_from_import(&state, report, query.name, message)
}

fn create_from_import(state: &AppState, report: import::ImportReport, name: Option<String>, message: String) -> AppResult<Json<Value>> {
    let id = uuid::Uuid::new_v4().simple().to_string()[..10].to_string();
    let name = name.filter(|name| !name.trim().is_empty()).unwrap_or_else(|| report.name.clone());
    state.database.create_pack(&id, &name, &report.description)?;
    let number = state.database.append_revision(&id, &message, &report.lockfile)?;
    if let Some(zip) = &report.overrides_zip {
        state.database.set_overrides(&id, number, zip)?;
    }
    Ok(Json(json!({ "id": id, "revision": number, "report": report })))
}
