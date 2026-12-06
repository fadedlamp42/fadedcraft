//! Fade's threads: every conversation, named and listed on every device.
//!
//! a thread is a conversation id (the `fade_messages` rows sharing it) plus
//! a row here: its title, where the title came from, and when it was made and
//! last used. conversations from before threads existed are filled in by the
//! table definition itself (`INSERT OR IGNORE ... SELECT`), so the backfill is
//! idempotent and runs with every migration.
//!
//! naming: after a thread's first reply, one small flash call names it in five
//! words or fewer (`title_source` "auto"). a person renaming it sets "person",
//! and a person's title is never replaced. `rose-check-*` conversations are
//! test runs and stay out of the list.

use axum::extract::{Path, State};
use axum::routing;
use axum::{Json, Router};
use chrono::Utc;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::error::{AppError, AppResult};
use crate::state::AppState;

/// conversations whose id starts with this are test runs, hidden from the list
pub const HIDDEN_PREFIX: &str = "rose-check-";
/// the longest title a person may set
const MAX_TITLE_CHARACTERS: usize = 80;

pub const TABLES: &str = "
CREATE TABLE IF NOT EXISTS fade_threads (
    id TEXT PRIMARY KEY,
    title TEXT,
    title_source TEXT,
    created_at TEXT NOT NULL,
    last_active_at TEXT NOT NULL,
    hidden INTEGER NOT NULL DEFAULT 0
);
INSERT OR IGNORE INTO fade_threads (id, created_at, last_active_at, hidden)
    SELECT conversation_id, MIN(created_at), MAX(created_at), conversation_id LIKE 'rose-check-%'
    FROM fade_messages GROUP BY conversation_id;
";

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Thread {
    pub id: String,
    pub title: Option<String>,
    /// "auto" (Fade named it) or "person" (renamed by hand; never renamed again)
    pub title_source: Option<String>,
    pub created_at: String,
    pub last_active_at: String,
    /// the opening words of the first message, for untitled threads and the list
    pub opening: Option<String>,
    pub messages: i64,
}

/// note that a thread was used now, creating its row the first time
pub fn touch(state: &AppState, id: &str) {
    let now = Utc::now().to_rfc3339();
    let _ = state.database.with(|c| {
        c.execute(
            "INSERT INTO fade_threads (id, created_at, last_active_at, hidden) VALUES (?1, ?2, ?2, ?3)
             ON CONFLICT(id) DO UPDATE SET last_active_at = excluded.last_active_at",
            params![id, now, id.starts_with(HIDDEN_PREFIX)],
        )
    });
}

const THREAD_COLUMNS: &str = "t.id, t.title, t.title_source, t.created_at, t.last_active_at,
    (SELECT content FROM fade_messages m WHERE m.conversation_id = t.id AND m.role = 'user' ORDER BY m.id LIMIT 1),
    (SELECT COUNT(*) FROM fade_messages m WHERE m.conversation_id = t.id AND m.role IN ('user', 'assistant') AND m.content != '')";

fn thread_from_row(row: &rusqlite::Row) -> rusqlite::Result<Thread> {
    let opening: Option<String> = row.get(5)?;
    Ok(Thread {
        id: row.get(0)?,
        title: row.get(1)?,
        title_source: row.get(2)?,
        created_at: row.get(3)?,
        last_active_at: row.get(4)?,
        opening: opening.map(|text| text.chars().take(100).collect()),
        messages: row.get(6)?,
    })
}

pub fn get(state: &AppState, id: &str) -> Option<Thread> {
    state
        .database
        .with(|c| c.query_row(&format!("SELECT {THREAD_COLUMNS} FROM fade_threads t WHERE t.id = ?1"), params![id], thread_from_row).optional())
        .ok()
        .flatten()
}

/// visible threads, most recently used first
pub fn list(state: &AppState, limit: i64) -> Vec<Thread> {
    state
        .database
        .with(|c| {
            let mut statement = c.prepare(&format!("SELECT {THREAD_COLUMNS} FROM fade_threads t WHERE t.hidden = 0 ORDER BY t.last_active_at DESC LIMIT ?1"))?;
            let rows = statement.query_map(params![limit], thread_from_row)?;
            rows.collect()
        })
        .unwrap_or_default()
}

/// a title as a person or the model wrote it: one line, no quotes or trailing punctuation, bounded
pub fn clean_title(raw: &str) -> Option<String> {
    let line = raw.lines().map(str::trim).find(|line| !line.is_empty())?;
    let unquoted = line.trim_matches(|character: char| matches!(character, '"' | '\'' | '*' | '#' | '`') || character.is_whitespace());
    let unpunctuated = unquoted.trim_end_matches(['.', '!', ':']).trim();
    let title: String = unpunctuated.strip_prefix("Title:").unwrap_or(unpunctuated).trim().chars().take(MAX_TITLE_CHARACTERS).collect();
    (!title.is_empty()).then_some(title)
}

pub fn rename(state: &AppState, id: &str, title: &str) -> AppResult<Thread> {
    let title = clean_title(title).ok_or_else(|| AppError::BadRequest("a thread's name cannot be empty".into()))?;
    let changed = state.database.with(|c| c.execute("UPDATE fade_threads SET title = ?2, title_source = 'person' WHERE id = ?1", params![id, title]))?;
    if changed == 0 {
        return Err(AppError::NotFound("no such thread".into()));
    }
    get(state, id).ok_or_else(|| AppError::NotFound("no such thread".into()))
}

/// the first exchange of a thread that has no title yet, or None when it is named or has no reply
fn untitled_opening(state: &AppState, id: &str) -> Option<(String, String)> {
    let thread = get(state, id)?;
    if thread.title.is_some() || id.starts_with(HIDDEN_PREFIX) {
        return None;
    }
    state
        .database
        .with(|c| {
            c.query_row(
                "SELECT (SELECT content FROM fade_messages WHERE conversation_id = ?1 AND role = 'user' ORDER BY id LIMIT 1),
                        (SELECT content FROM fade_messages WHERE conversation_id = ?1 AND role = 'assistant' AND content != '' ORDER BY id LIMIT 1)",
                params![id],
                |row| Ok((row.get::<_, Option<String>>(0)?, row.get::<_, Option<String>>(1)?)),
            )
        })
        .ok()
        .and_then(|(question, answer)| Some((question?, answer?)))
}

fn naming_request(question: &str, answer: &str) -> Vec<Value> {
    vec![
        json!({ "role": "system", "content": "Name this chat in five words or fewer, like a short title a person would give it (\"Aged lag and rubberbanding\", \"Why treasure chests appear\"). Plain words, no quotes, no punctuation at the end. Reply with the title only." }),
        json!({ "role": "user", "content": format!("Person: {}\n\nAssistant: {}", question.chars().take(600).collect::<String>(), answer.chars().take(400).collect::<String>()) }),
    ]
}

/// name a thread once it has its first reply; costs one small flash call, in the background
pub async fn name_if_untitled(state: &AppState, id: &str) {
    let Some((question, answer)) = untitled_opening(state, id) else { return };
    let Some(raw) = crate::fade::small_completion(state, id, "title", &naming_request(&question, &answer), 20).await else { return };
    let Some(title) = clean_title(&raw) else { return };
    let title: String = title.split_whitespace().take(6).collect::<Vec<_>>().join(" ");
    // only fills an empty title: a person who renamed it meanwhile wins
    let _ = state.database.with(|c| c.execute("UPDATE fade_threads SET title = ?2, title_source = 'auto' WHERE id = ?1 AND title IS NULL", params![id, title]));
}

pub fn name_when_new(state: AppState, id: String) {
    tokio::spawn(async move { name_if_untitled(&state, &id).await });
}

/// threads from before naming existed, named one at a time at startup
pub fn name_untitled(state: AppState) {
    tokio::spawn(async move {
        let untitled: Vec<String> = list(&state, 500).into_iter().filter(|thread| thread.title.is_none()).map(|thread| thread.id).collect();
        for id in untitled {
            name_if_untitled(&state, &id).await;
        }
    });
}

// ---- routes ----

pub fn routes() -> Router<AppState> {
    Router::new().route("/api/fade/threads", routing::get(list_route)).route("/api/fade/threads/{id}", routing::get(get_route).patch(rename_route))
}

async fn list_route(State(state): State<AppState>) -> Json<Value> {
    Json(json!({ "threads": list(&state, 200) }))
}

async fn get_route(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Json<Thread>> {
    get(&state, &id).map(Json).ok_or_else(|| AppError::NotFound("no such thread".into()))
}

#[derive(Deserialize)]
struct RenameBody {
    title: String,
}

async fn rename_route(State(state): State<AppState>, Path(id): Path<String>, Json(body): Json<RenameBody>) -> AppResult<Json<Thread>> {
    rename(&state, &id, &body.title).map(Json)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_lose_quotes_labels_and_trailing_punctuation() {
        assert_eq!(clean_title("\"Aged lag and rubberbanding.\"").as_deref(), Some("Aged lag and rubberbanding"));
        assert_eq!(clean_title("Title: Treasure chests while mining").as_deref(), Some("Treasure chests while mining"));
        assert_eq!(clean_title("\n\n**Startup crash help**\nmore").as_deref(), Some("Startup crash help"));
        assert_eq!(clean_title("   "), None);
        assert_eq!(clean_title(&"x".repeat(200)).map(|title| title.len()), Some(MAX_TITLE_CHARACTERS));
    }

    #[test]
    fn the_backfill_finds_old_conversations_and_hides_test_runs() {
        let connection = rusqlite::Connection::open_in_memory().unwrap();
        connection.execute_batch(crate::fade::TABLES).unwrap();
        for (conversation, at) in [("abc", "2026-12-01T00:00:00Z"), ("abc", "2026-12-02T00:00:00Z"), ("rose-check-chests", "2026-12-03T00:00:00Z")] {
            connection.execute("INSERT INTO fade_messages (conversation_id, role, content, created_at) VALUES (?1, 'user', 'hi', ?2)", params![conversation, at]).unwrap();
        }
        connection.execute_batch(TABLES).unwrap();
        connection.execute_batch(TABLES).unwrap();
        let rows: Vec<(String, String, String, bool)> = connection
            .prepare("SELECT id, created_at, last_active_at, hidden FROM fade_threads ORDER BY id")
            .unwrap()
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(rows, vec![
            ("abc".into(), "2026-12-01T00:00:00Z".into(), "2026-12-02T00:00:00Z".into(), false),
            ("rose-check-chests".into(), "2026-12-03T00:00:00Z".into(), "2026-12-03T00:00:00Z".into(), true),
        ]);
    }
}
