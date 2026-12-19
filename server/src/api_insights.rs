//! http routes for what players think of mods and what fadedcraft has read
//! about them: words, ratings, keep marks and non-negotiable categories
//! (`taste`), a pack's theme, fit scores (`mod_fit`), mod reports and their
//! overlaps (`mod_reports`), and suggestions from other modpacks
//! (`used_together`). Fade's cards apply through these same routes.

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::error::{AppError, AppResult};
use crate::state::AppState;
use crate::taste::{self, Rating};

pub const MAX_THEME_CHARACTERS: usize = 400;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/taste", get(overview))
        .route("/api/taste/words", post(add_word))
        .route("/api/taste/words/{word}", axum::routing::patch(hide_word))
        .route("/api/taste/ratings", get(ratings).put(rate))
        .route("/api/taste/categories/{category}", put(protect_category).delete(unprotect_category))
        .route("/api/packs/{id}/taste", get(pack_taste))
        .route("/api/packs/{id}/keeps/{project}", put(keep).delete(unkeep))
        .route("/api/packs/{id}/theme", post(set_theme))
        .route("/api/packs/{id}/revisions/{number}/overlaps", get(overlaps))
        .route("/api/packs/{id}/suggestions", get(suggestions))
        .route("/api/packs/{id}/mods/{project}/report", get(report))
}

async fn overview(State(state): State<AppState>) -> AppResult<Json<Value>> {
    Ok(Json(json!({
        "words": taste::words(&state.database)?,
        "categories": taste::protected_categories(&state.database)?,
        "players": taste::players(&state.database)?,
    })))
}

#[derive(Deserialize)]
struct WordBody {
    word: String,
    #[serde(default)]
    who: String,
}

async fn add_word(State(state): State<AppState>, Json(body): Json<WordBody>) -> AppResult<Json<Value>> {
    let word = taste::add_word(&state.database, &body.word, &body.who)?;
    Ok(Json(json!({ "word": word })))
}

#[derive(Deserialize)]
struct HideBody {
    hidden: bool,
}

async fn hide_word(State(state): State<AppState>, Path(word): Path<String>, Json(body): Json<HideBody>) -> AppResult<Json<Value>> {
    taste::hide_word(&state.database, &word, body.hidden)?;
    Ok(Json(json!({ "word": word, "hidden": body.hidden })))
}

#[derive(Deserialize)]
struct RatingsQuery {
    project: String,
    pack: Option<String>,
}

/// one mod's ratings in force: the general ones, and with `pack` that pack's own
async fn ratings(State(state): State<AppState>, Query(query): Query<RatingsQuery>) -> AppResult<Json<Value>> {
    Ok(Json(json!({ "ratings": taste::current_ratings(&state.database, Some(std::slice::from_ref(&query.project)), query.pack.as_deref())? })))
}

#[derive(Deserialize)]
struct RateBody {
    project_id: String,
    #[serde(default)]
    title: String,
    word: String,
    /// null clears the rating
    strength: Option<i64>,
    who: String,
    #[serde(default)]
    pack_id: Option<String>,
}

async fn rate(State(state): State<AppState>, Json(body): Json<RateBody>) -> AppResult<Json<Value>> {
    let rating = Rating { project_id: body.project_id, title: body.title, word: body.word, strength: body.strength.unwrap_or(0), who: body.who, pack_id: body.pack_id, valid_from: String::new() };
    taste::rate(&state.database, &rating, body.strength)?;
    Ok(Json(json!({ "ratings": taste::current_ratings(&state.database, Some(std::slice::from_ref(&rating.project_id)), rating.pack_id.as_deref())? })))
}

#[derive(Deserialize)]
struct WhoBody {
    who: String,
    #[serde(default)]
    title: String,
}

async fn protect_category(State(state): State<AppState>, Path(category): Path<String>, Json(body): Json<WhoBody>) -> AppResult<Json<Value>> {
    taste::protect_category(&state.database, &category, &body.who, true)?;
    Ok(Json(json!({ "categories": taste::protected_categories(&state.database)? })))
}

async fn unprotect_category(State(state): State<AppState>, Path(category): Path<String>) -> AppResult<Json<Value>> {
    taste::protect_category(&state.database, &category, "", false)?;
    Ok(Json(json!({ "categories": taste::protected_categories(&state.database)? })))
}

async fn keep(State(state): State<AppState>, Path((id, project)): Path<(String, String)>, Json(body): Json<WhoBody>) -> AppResult<Json<Value>> {
    let revision = state.database.latest_revision(&id)?.ok_or_else(|| AppError::NotFound(format!("no pack {id}")))?;
    let title = revision.lockfile.mods.iter().find(|entry| entry.project_id == project).map(|entry| entry.title.clone()).unwrap_or(body.title);
    taste::keep(&state.database, &id, &project, &title, &body.who, true)?;
    Ok(Json(json!({ "kept": taste::kept(&state.database, &id)? })))
}

async fn unkeep(State(state): State<AppState>, Path((id, project)): Path<(String, String)>) -> AppResult<Json<Value>> {
    taste::keep(&state.database, &id, &project, "", "", false)?;
    Ok(Json(json!({ "kept": taste::kept(&state.database, &id)? })))
}

/// everything the pack page and the rating page show about the newest revision's mods, in one answer
async fn pack_taste(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Json<Value>> {
    let revision = state.database.latest_revision(&id)?.ok_or_else(|| AppError::NotFound(format!("no pack {id}")))?;
    let lockfile = &revision.lockfile;
    let ratings = taste::current_ratings(&state.database, None, Some(&id))?;
    let kept = taste::kept(&state.database, &id)?;
    let protected = taste::protected_categories(&state.database)?;
    let ids: Vec<String> = lockfile.mods.iter().map(|entry| entry.project_id.clone()).collect();
    let categories: HashMap<String, Vec<String>> = if ids.is_empty() { HashMap::new() } else { state.modrinth.projects(&ids).await?.into_iter().map(|project| (project.id, project.categories)).collect() };
    let leaving: Vec<(String, String)> = lockfile.mods.iter().map(|entry| (entry.project_id.clone(), entry.title.clone())).collect();
    let protections = taste::protections(&leaving, &kept, &categories, &protected);
    let fits = crate::mod_fit::for_revision(&state, &id, &revision);
    let reports = crate::mod_reports::for_lockfile(&state.database, lockfile);
    let mods: Vec<Value> = lockfile
        .mods
        .iter()
        .map(|entry| {
            let report = reports.get(&entry.project_id).and_then(|stored| stored.report.as_ref());
            json!({
                "project_id": entry.project_id, "slug": entry.slug, "title": entry.title, "icon_url": entry.icon_url, "required_by": entry.required_by,
                "categories": categories.get(&entry.project_id).cloned().unwrap_or_default(),
                "ratings": ratings.iter().filter(|rating| rating.project_id == entry.project_id).collect::<Vec<_>>(),
                "kept": kept.iter().find(|mark| mark.project_id == entry.project_id),
                "protected": protections.iter().find(|protection| protection.project_id == entry.project_id).map(|protection| protection.reason.clone()),
                "fit": fits.get(&entry.project_id).cloned().flatten(),
                "summary": report.map(|report| report.summary.clone()),
            })
        })
        .collect();
    let (overlaps, unread) = crate::mod_reports::overlaps_in(&state.database, lockfile);
    Ok(Json(json!({
        "revision": revision.number, "theme": revision.theme, "mods": mods,
        "words": taste::words(&state.database)?, "categories": protected, "overlaps": overlaps, "unread": unread,
        "fits_pending": revision.theme.is_some() && fits.values().any(Option::is_none),
    })))
}

#[derive(Deserialize)]
struct ThemeBody {
    theme: String,
}

/// a new revision with the same mods and this theme. the mods and override files are the ones the last revision
/// had, so its pre-flight verdict is carried over and the message says so
async fn set_theme(State(state): State<AppState>, Path(id): Path<String>, Json(body): Json<ThemeBody>) -> AppResult<Json<Value>> {
    let theme = body.theme.split_whitespace().collect::<Vec<_>>().join(" ");
    if theme.chars().count() > MAX_THEME_CHARACTERS {
        return Err(AppError::BadRequest(format!("a theme is at most {MAX_THEME_CHARACTERS} characters")));
    }
    let latest = state.database.latest_revision(&id)?.ok_or_else(|| AppError::NotFound(format!("no pack {id}")))?;
    if latest.theme.as_deref().unwrap_or("") == theme {
        return Ok(Json(json!({ "revision": latest.number, "changed": false })));
    }
    let shown: String = theme.chars().take(60).collect();
    let message = if theme.is_empty() { format!("Theme cleared (same mods as r{})", latest.number) } else { format!("Theme: {shown} (same mods as r{})", latest.number) };
    // an empty theme is stored as "" so it does not carry the old one forward
    let number = state.database.append_revision_with_theme(&id, &message, &latest.lockfile, Some(&theme))?;
    if let Some(verification) = latest.verification.as_ref().filter(|verdict| verdict.status != crate::model::VerificationStatus::Running) {
        state.database.set_verification(&id, number, verification)?;
    }
    Ok(Json(json!({ "revision": number, "changed": true })))
}

async fn overlaps(State(state): State<AppState>, Path((id, number)): Path<(String, i64)>) -> AppResult<Json<Value>> {
    let revision = state.database.revision(&id, number)?.ok_or_else(|| AppError::NotFound(format!("no r{number}")))?;
    let (overlaps, unread) = crate::mod_reports::overlaps_in(&state.database, &revision.lockfile);
    // the background pass reads only newest revisions; an older one asked about is read now, behind this answer
    let reading = unread > 0 && crate::insights_worker::may_spend(&state);
    if reading {
        let (state, lockfile) = (state.clone(), revision.lockfile.clone());
        tokio::spawn(async move { crate::insights_worker::read_all(&state, &lockfile).await });
    }
    Ok(Json(json!({ "overlaps": overlaps, "unread": unread, "reading": reading })))
}

#[derive(Deserialize)]
struct SuggestionQuery {
    limit: Option<usize>,
}

async fn suggestions(State(state): State<AppState>, Path(id): Path<String>, Query(query): Query<SuggestionQuery>) -> AppResult<Json<Value>> {
    let revision = state.database.latest_revision(&id)?.ok_or_else(|| AppError::NotFound(format!("no pack {id}")))?;
    let (suggestions, modpacks) = crate::used_together::for_lockfile(&state, &revision.lockfile, query.limit.unwrap_or(20).clamp(1, 60)).await.map_err(|error| AppError::Upstream(error.to_string()))?;
    Ok(Json(json!({ "suggestions": suggestions, "modpacks_read": modpacks })))
}

/// the report of the build a pack pins, read on the spot when it has not been yet
async fn report(State(state): State<AppState>, Path((id, project)): Path<(String, String)>) -> AppResult<Json<Value>> {
    let revision = state.database.latest_revision(&id)?.ok_or_else(|| AppError::NotFound(format!("no pack {id}")))?;
    let entry = revision.lockfile.mods.iter().find(|entry| entry.project_id == project || entry.slug == project).ok_or_else(|| AppError::NotFound(format!("{project} is not in this pack")))?;
    let stored = crate::mod_reports::build(&state, entry).await;
    Ok(Json(json!({ "report": stored.report, "error": stored.error, "evidence": { "items": stored.evidence.items, "blocks": stored.evidence.blocks, "creatures": stored.evidence.creatures, "names": stored.evidence.names, "needs": stored.evidence.depends } })))
}
