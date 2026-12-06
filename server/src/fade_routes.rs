//! Fade's http routes: his switch, a chat turn, reading a conversation back,
//! the raw log, and attached screenshots. threads have their own routes in
//! `fade_threads`; the chat loop itself is `fade::chat`.

use axum::extract::{DefaultBodyLimit, Path, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use rusqlite::params;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::error::{AppError, AppResult};
use crate::fade::{ai_enabled, set_setting, setting, spent_today, Turn};
use crate::fade_images::{MAX_IMAGES_PER_MESSAGE, MAX_IMAGE_BYTES};
use crate::model::short_id;
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    // base64 grows bytes by a third; room for every image at the cap plus the words
    let chat_body_limit = MAX_IMAGES_PER_MESSAGE * MAX_IMAGE_BYTES * 4 / 3 + 64 * 1024;
    Router::new()
        .route("/api/fade", get(status).put(update_settings))
        .route("/api/fade/chat", post(chat_route).layer(DefaultBodyLimit::max(chat_body_limit)))
        .route("/api/fade/conversations/{id}", get(conversation))
        .route("/api/fade/images/{id}", get(crate::fade_images::serve))
        .route("/api/fade/log", get(recent_log))
}

async fn status(State(state): State<AppState>) -> Json<Value> {
    Json(json!({
        "enabled": ai_enabled(&state),
        "switch": setting(&state, "ai_enabled").map(|value| value == "true").unwrap_or(true),
        "has_key": state.config.ai_key.is_some(),
        "model": state.config.ai_model,
        "spent_today_usd": spent_today(&state),
        "daily_cap_usd": state.config.ai_daily_cap_usd,
        "web_search": {
            "configured": state.config.exa_key.is_some(),
            "enabled": crate::fade_web::available(&state),
        },
        "code_reading": crate::fade_code::available(&state),
    }))
}

#[derive(Deserialize)]
struct SettingsBody {
    enabled: Option<bool>,
    /// Fade's web search on its own, when a key is configured
    web_search: Option<bool>,
}

async fn update_settings(State(state): State<AppState>, Json(body): Json<SettingsBody>) -> AppResult<Json<Value>> {
    if let Some(enabled) = body.enabled {
        set_setting(&state, "ai_enabled", if enabled { "true" } else { "false" })?;
    }
    if let Some(web_search) = body.web_search {
        set_setting(&state, "web_search_enabled", if web_search { "true" } else { "false" })?;
    }
    Ok(status(State(state)).await)
}

#[derive(Deserialize)]
pub struct ScreenItem {
    target: String,
    label: String,
}

#[derive(Deserialize)]
struct ChatBody {
    conversation_id: Option<String>,
    message: String,
    /// screenshots as data urls, already shrunk by the browser
    #[serde(default)]
    images: Vec<String>,
    /// what is clickable on the person's screen right now, so drive_ui can name real targets
    #[serde(default)]
    screen: Vec<ScreenItem>,
    /// where the person is in the app ("the pack Aged"), so Fade knows what "this" means
    page: Option<String>,
}

async fn chat_route(State(state): State<AppState>, Json(body): Json<ChatBody>) -> Json<Turn> {
    let conversation_id = body.conversation_id.filter(|id| id.len() <= 40 && !id.is_empty()).unwrap_or_else(short_id);
    let images = match crate::fade_images::store(&state, &body.images) {
        Ok(images) => images,
        Err(reason) => {
            return Json(Turn { conversation_id, reply: format!("I couldn't look at that picture: {reason}."), mood: "oops".into(), spent_today_usd: spent_today(&state), ..Default::default() });
        }
    };
    let screen: Vec<String> = body
        .screen
        .iter()
        .take(80)
        .map(|item| format!("{} ({})", item.target.chars().take(60).collect::<String>(), item.label.chars().take(60).collect::<String>()))
        .collect();
    let page = format!("{}. Clickable on screen: {}", body.page.as_deref().unwrap_or("the home page"), if screen.is_empty() { "unknown".into() } else { screen.join(", ") });
    crate::fade_threads::touch(&state, &conversation_id);
    let turn = crate::fade::chat(&state, &conversation_id, &body.message, &images, Some(&page)).await;
    crate::fade_threads::name_when_new(state.clone(), conversation_id.clone());
    Json(turn)
}

/// what the person said (with their screenshots), Fade's replies and the cards, for redrawing a chat
pub async fn conversation(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Json<Value>> {
    let rows: Vec<(String, String, Option<String>)> = state.database.with(|c| {
        let mut statement = c.prepare(
            "SELECT role, content, images FROM fade_messages WHERE conversation_id = ?1 AND error IS NULL
             AND (role IN ('user', 'card') OR (role = 'assistant' AND content != '')) ORDER BY id",
        )?;
        let rows = statement.query_map(params![id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
        rows.collect()
    })?;
    if rows.is_empty() {
        return Err(AppError::NotFound("no such conversation".into()));
    }
    let messages: Vec<Value> = rows
        .into_iter()
        .map(|(role, content, images)| match role.as_str() {
            "card" => json!({ "role": "card", "card": serde_json::from_str::<Value>(&content).unwrap_or(Value::Null) }),
            _ => {
                let images: Vec<String> = images.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
                let mut message = json!({ "role": role, "content": content });
                if !images.is_empty() {
                    message["images"] = json!(images);
                }
                message
            }
        })
        .collect();
    Ok(Json(json!({ "messages": messages, "thread": crate::fade_threads::get(&state, &id) })))
}

/// the raw log, newest first, for reading conversations back (and judging the model)
async fn recent_log(State(state): State<AppState>) -> AppResult<Json<Value>> {
    let rows: Vec<Value> = state.database.with(|c| {
        let mut statement = c.prepare(
            "SELECT id, conversation_id, role, content, tool_calls, model, prompt_cache_hit_tokens, prompt_cache_miss_tokens,
             completion_tokens, cost_usd, error, created_at, images FROM fade_messages ORDER BY id DESC LIMIT 200",
        )?;
        let rows = statement.query_map([], |row| {
            Ok(json!({
                "id": row.get::<_, i64>(0)?, "conversation_id": row.get::<_, String>(1)?, "role": row.get::<_, String>(2)?,
                "content": row.get::<_, String>(3)?, "tool_calls": row.get::<_, Option<String>>(4)?, "model": row.get::<_, Option<String>>(5)?,
                "cache_hit": row.get::<_, i64>(6)?, "cache_miss": row.get::<_, i64>(7)?, "output": row.get::<_, i64>(8)?,
                "cost_usd": row.get::<_, f64>(9)?, "error": row.get::<_, Option<String>>(10)?, "created_at": row.get::<_, String>(11)?,
                "images": row.get::<_, Option<String>>(12)?,
            }))
        })?;
        rows.collect()
    })?;
    Ok(Json(json!({ "messages": rows, "context": crate::fade_history::recent_context(&state) })))
}
