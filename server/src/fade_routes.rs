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
    /// who this device says is playing (Settings), for ratings
    player: Option<String>,
}

async fn chat_route(State(state): State<AppState>, Json(body): Json<ChatBody>) -> Json<Turn> {
    let conversation_id = body.conversation_id.filter(|id| id.len() <= 40 && !id.is_empty()).unwrap_or_else(short_id);
    let images = match crate::fade_images::store(&state, &body.images) {
        Ok(images) => images,
        Err(reason) => {
            let mut turn = Turn { conversation_id, spent_today_usd: spent_today(&state), ..Default::default() };
            turn.failed(crate::fade_failure::Failure::new("picture", reason.to_string()));
            return Json(turn);
        }
    };
    let screen: Vec<String> = body
        .screen
        .iter()
        .take(80)
        .map(|item| format!("{} ({})", item.target.chars().take(60).collect::<String>(), item.label.chars().take(60).collect::<String>()))
        .collect();
    let mut page = format!("{}. Clickable on screen: {}", body.page.as_deref().unwrap_or("the home page"), if screen.is_empty() { "unknown".into() } else { screen.join(", ") });
    // who is playing on this device (Settings); ratings and keep marks are written under that name
    if let Some(player) = body.player.as_deref().map(str::trim).filter(|name| !name.is_empty() && name.chars().count() <= 40) {
        page.push_str(&format!(". The person talking is {player}; their ratings and keep marks are under that name"));
    }
    crate::fade_threads::touch(&state, &conversation_id);
    // the turn runs on its own task, so it finishes even when the browser lets go of the request: a phone that
    // sleeps or a tab that closes used to cancel it mid-tool (the server owns the loop; the client only watches)
    let turn = {
        let (state, conversation_id, message) = (state.clone(), conversation_id.clone(), body.message.clone());
        tokio::spawn(async move { crate::fade::chat(&state, &conversation_id, &message, &images, Some(&page)).await })
    };
    let turn = match turn.await {
        Ok(turn) => turn,
        Err(error) => {
            tracing::error!(conversation_id, %error, "a fade turn panicked");
            let mut turn = Turn { conversation_id: conversation_id.clone(), spent_today_usd: spent_today(&state), ..Default::default() };
            turn.failed(crate::fade_failure::Failure::new("crashed", format!("the turn panicked: {error}")));
            turn
        }
    };
    crate::fade_threads::name_when_new(state.clone(), conversation_id.clone());
    Json(turn)
}

/// of a conversation's logged rows (role, content, images), the ones a person was shown: what they said, the
/// cards, and for each turn only Fade's LAST words. between tool calls he thinks out loud ("it must be a config
/// conflict... wait, the log says 3.0.1"), and a live turn only ever showed its final reply; a chat read back
/// from the log showed every one of those as its own bubble, wrong guesses included. a turn the app started
/// (a finished pre-flight) is only ever read back, so there it was all a person would have seen
pub fn as_shown(rows: Vec<(String, String, Option<String>)>) -> Vec<(String, String, Option<String>)> {
    let mut shown: Vec<(String, String, Option<String>)> = Vec::new();
    // where this turn's reply sits in `shown`, once he has said anything in it
    let mut reply_at: Option<usize> = None;
    for row in rows {
        match row.0.as_str() {
            "user" => {
                reply_at = None;
                shown.push(row);
            }
            // a failure ends the turn in his place: live, it replaced whatever he had said so far
            "assistant" | "failure" => match reply_at {
                Some(at) => {
                    // his newer words take the older ones' place, after any card that came between
                    shown.remove(at);
                    reply_at = Some(shown.len());
                    shown.push(row);
                }
                None => {
                    reply_at = Some(shown.len());
                    shown.push(row);
                }
            },
            _ => shown.push(row),
        }
    }
    shown
}

/// the rows up to and including the last thing the person (or the app) said
pub fn without_the_unfinished_turn(mut rows: Vec<(String, String, Option<String>)>) -> Vec<(String, String, Option<String>)> {
    let kept = rows.iter().rposition(|row| row.0 == "user").map(|last| last + 1).unwrap_or(0);
    rows.truncate(kept);
    rows
}

/// what the person said (with their screenshots), Fade's replies and the cards, for redrawing a chat
pub async fn conversation(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Json<Value>> {
    let rows: Vec<(String, String, Option<String>)> = state.database.with(|c| {
        let mut statement = c.prepare(
            "SELECT role, content, images, error FROM fade_messages WHERE conversation_id = ?1
             AND (role IN ('user', 'card') OR (role = 'assistant' AND (content != '' OR error IS NOT NULL))) ORDER BY id",
        )?;
        // a failed round is shown as what broke ("DeepSeek refused the request..."), the raw error in place of its images
        let rows = statement.query_map(params![id], |row| {
            let error: Option<String> = row.get(3)?;
            Ok(match error {
                Some(error) => ("failure".to_string(), String::new(), Some(error)),
                None => (row.get(0)?, row.get(1)?, row.get(2)?),
            })
        })?;
        rows.collect()
    })?;
    if rows.is_empty() {
        return Err(AppError::NotFound("no such conversation".into()));
    }
    // while he is mid-turn, what he has said and proposed so far in it is not shown: it arrives whole, like a live reply
    let thinking = crate::fade::turn_in_progress(&id);
    let rows = as_shown(rows);
    let rows = if thinking { without_the_unfinished_turn(rows) } else { rows };
    let messages: Vec<Value> = rows
        .into_iter()
        .map(|(role, content, images)| match role.as_str() {
            "card" => json!({ "role": "card", "card": serde_json::from_str::<Value>(&content).unwrap_or(Value::Null) }),
            "failure" => {
                let failure = crate::fade_failure::from_logged(images.as_deref().unwrap_or(""));
                json!({ "role": "failure", "content": failure.sentence(), "failure": failure })
            }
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
    Ok(Json(json!({ "messages": messages, "thinking": thinking, "thread": crate::fade_threads::get(&state, &id) })))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chat_read_back_shows_each_turns_last_words_not_his_thinking_out_loud() {
        let row = |role: &str, content: &str| (role.to_string(), content.to_string(), None);
        // the live check of 12-16: a finished pre-flight, a wrong guess on the way, then the answer
        let logged = vec![
            row("user", "Finished: the pre-flight of Aged r49. The server booted. Players cannot join."),
            row("assistant", "BadOptimizations is crashing players. Let me set up a pin."),
            row("assistant", "It is already at 2.4.1, so it's a config conflict."),
            row("card", r#"{"kind":"verify"}"#),
            row("assistant", "r49 ran BadOptimizations 3.0.1; r51 has the old build and passes."),
            row("user", "ok"),
            row("assistant", "Want a preview of the move?"),
        ];
        let shown: Vec<(String, String)> = as_shown(logged).into_iter().map(|(role, content, _)| (role, content)).collect();
        let expected = [
            ("user", "Finished: the pre-flight of Aged r49. The server booted. Players cannot join."),
            ("card", r#"{"kind":"verify"}"#),
            ("assistant", "r49 ran BadOptimizations 3.0.1; r51 has the old build and passes."),
            ("user", "ok"),
            ("assistant", "Want a preview of the move?"),
        ];
        assert_eq!(shown, expected.map(|(role, content)| (role.to_string(), content.to_string())));
        // mid-turn, nothing of the unfinished turn is shown yet
        // a round that failed shows as what broke, in place of what he had said before it
        let failed = vec![row("user", "get rid of the temperature mod"), row("assistant", "Let me look."), row("failure", "")];
        assert_eq!(as_shown(failed).iter().map(|(role, _, _)| role.as_str()).collect::<Vec<_>>(), ["user", "failure"]);
        let mid_turn = vec![row("user", "hi"), row("assistant", "Boo!"), row("user", "Finished: ..."), row("assistant", "Let me set up a pin."), row("card", "{}")];
        assert_eq!(without_the_unfinished_turn(as_shown(mid_turn)).len(), 3);
    }
}
