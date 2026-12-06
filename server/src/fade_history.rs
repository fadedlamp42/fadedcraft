//! what of a conversation Fade is sent each round, bounded by size rather
//! than by message count.
//!
//! a count limit (it was the last 24 messages) let 24 big tool results reach
//! about 100k tokens, close to the model's limit, while silently forgetting
//! everything older. now:
//!
//! - the newest messages are sent until a token budget is spent, never
//!   splitting a tool call from its results;
//! - tool results older than the last few turns are cut to their opening,
//!   with a note that the full answer can be asked for again;
//! - what falls out of the budget is kept as one short running summary
//!   (decisions, revisions saved, mods removed, servers moved), written by the
//!   same cheap model only when enough new history has fallen out;
//! - each round records what it sent (`fade_context`), readable in the log.
//! - screenshots are sent as pictures only in the newest few turns; older
//!   ones become a one-line note, since every image costs tokens every round.

use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};

use crate::state::AppState;

pub const TABLES: &str = "
CREATE TABLE IF NOT EXISTS fade_summaries (
    conversation_id TEXT PRIMARY KEY,
    through_message_id INTEGER NOT NULL,
    summary TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS fade_context (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    conversation_id TEXT NOT NULL,
    history_tokens INTEGER NOT NULL,
    messages_sent INTEGER NOT NULL,
    messages_left_out INTEGER NOT NULL,
    tool_results_trimmed INTEGER NOT NULL,
    summarized_through INTEGER,
    created_at TEXT NOT NULL
);
";

/// tokens of history sent per round, about a quarter of the model's window
pub const HISTORY_TOKEN_BUDGET: usize = 32_000;
/// tool results in the newest this-many person turns are sent whole
const FULL_TOOL_RESULT_TURNS: usize = 3;
/// screenshots in the newest this-many person turns are sent as pictures
const IMAGE_TURNS: usize = 3;
/// a picture part points at a stored image until `for_round` turns it into a data url
const IMAGE_REFERENCE_PREFIX: &str = "fade-image:";
/// an older tool result keeps this many characters
const TRIMMED_TOOL_RESULT_CHARACTERS: usize = 600;
/// how many messages may fall out of the budget before the summary is rewritten
const SUMMARY_EVERY_MESSAGES: i64 = 10;
/// how far back a conversation is read at all
const MESSAGES_READ: i64 = 400;

/// one logged message as the model saw it
#[derive(Clone, Debug, PartialEq)]
pub struct Stored {
    pub id: i64,
    pub role: String,
    pub content: String,
    pub tool_calls: Option<String>,
    pub tool_call_id: Option<String>,
    /// screenshot ids, on a person's message
    pub images: Vec<String>,
}

/// what one round sends, before the summary
#[derive(Debug, PartialEq)]
pub struct Window {
    pub messages: Vec<Value>,
    pub tokens: usize,
    pub tool_results_trimmed: usize,
    /// id of the newest message left out, when anything was
    pub left_out_through: Option<i64>,
    pub left_out_count: usize,
}

/// a conservative token estimate: about three characters per token for english and json
pub fn estimate_tokens(text: &str) -> usize {
    text.chars().count().div_ceil(3) + 4
}

fn trimmed(content: &str) -> String {
    let opening: String = content.chars().take(TRIMMED_TOOL_RESULT_CHARACTERS).collect();
    format!("{opening} ... (trimmed: an older tool result; call the tool again for the full answer)")
}

/// a person's words with their screenshots: pictures while recent, a note once old
fn with_images(text: &str, images: &[String], recent: bool) -> (Value, usize) {
    if images.is_empty() {
        return (json!(text), 0);
    }
    if !recent {
        let note = format!("{text}\n(they attached {} screenshot{} here; it is no longer shown)", images.len(), if images.len() == 1 { "" } else { "s" });
        return (json!(note), 0);
    }
    let words = if text.is_empty() { "(a screenshot, no words)" } else { text };
    let mut parts = vec![json!({ "type": "text", "text": words })];
    parts.extend(images.iter().map(|id| json!({ "type": "image_url", "image_url": { "url": format!("{IMAGE_REFERENCE_PREFIX}{id}") } })));
    (Value::Array(parts), images.len() * crate::fade_images::ESTIMATED_TOKENS_PER_IMAGE)
}

fn as_message(stored: &Stored, content: Value) -> Value {
    let mut message = json!({ "role": stored.role, "content": content });
    if let Some(calls) = stored.tool_calls.as_deref().and_then(|calls| serde_json::from_str::<Value>(calls).ok()) {
        message["tool_calls"] = calls;
    }
    if let Some(id) = &stored.tool_call_id {
        message["tool_call_id"] = json!(id);
    }
    message
}

/// choose the window from a conversation's messages, oldest first
pub fn window(stored: &[Stored], budget: usize) -> Window {
    // person turns counted from the end: tool results inside the newest few stay whole
    let mut turns_from_end = vec![0usize; stored.len()];
    let mut turns = 0;
    for (index, message) in stored.iter().enumerate().rev() {
        turns_from_end[index] = turns;
        if message.role == "user" {
            turns += 1;
        }
    }
    let mut picked: Vec<(usize, Value, usize)> = Vec::new();
    let mut tokens = 0;
    let mut tool_results_trimmed = 0;
    for (index, message) in stored.iter().enumerate().rev() {
        let shrink = message.role == "tool" && turns_from_end[index] >= FULL_TOOL_RESULT_TURNS && message.content.chars().count() > TRIMMED_TOOL_RESULT_CHARACTERS;
        let text = if shrink { trimmed(&message.content) } else { message.content.clone() };
        let (content, image_cost) = with_images(&text, &message.images, turns_from_end[index] < IMAGE_TURNS);
        let cost = estimate_tokens(&text) + image_cost + message.tool_calls.as_deref().map(estimate_tokens).unwrap_or(0);
        if tokens + cost > budget && !picked.is_empty() {
            break;
        }
        tokens += cost;
        tool_results_trimmed += usize::from(shrink);
        picked.push((index, as_message(message, content), cost));
    }
    picked.reverse();
    // a cut history starts at a person's message, never inside a tool exchange
    while picked.first().is_some_and(|(_, message, _)| message["role"] != "user") {
        let (_, message, cost) = picked.remove(0);
        tokens -= cost;
        if message["role"] == "tool" && message["content"].as_str().is_some_and(|text| text.ends_with("for the full answer)")) {
            tool_results_trimmed -= 1;
        }
    }
    let first_kept = picked.first().map(|(index, _, _)| *index).unwrap_or(stored.len());
    Window {
        messages: picked.into_iter().map(|(_, message, _)| message).collect(),
        tokens,
        tool_results_trimmed,
        left_out_through: first_kept.checked_sub(1).map(|index| stored[index].id),
        left_out_count: first_kept,
    }
}

fn read(state: &AppState, conversation_id: &str) -> Vec<Stored> {
    let rows: Vec<Stored> = state
        .database
        .with(|c| {
            let mut statement = c.prepare(
                "SELECT id, role, content, tool_calls, tool_call_id, images FROM fade_messages
                 WHERE conversation_id = ?1 AND error IS NULL AND role IN ('user', 'assistant', 'tool') ORDER BY id DESC LIMIT ?2",
            )?;
            let rows = statement.query_map(params![conversation_id, MESSAGES_READ], |row| {
                let images: Option<String> = row.get(5)?;
                let images = images.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
                Ok(Stored { id: row.get(0)?, role: row.get(1)?, content: row.get(2)?, tool_calls: row.get(3)?, tool_call_id: row.get(4)?, images })
            })?;
            rows.collect()
        })
        .unwrap_or_default();
    rows.into_iter().rev().collect()
}

fn stored_summary(state: &AppState, conversation_id: &str) -> Option<(i64, String)> {
    state
        .database
        .with(|c| {
            c.query_row("SELECT through_message_id, summary FROM fade_summaries WHERE conversation_id = ?1", params![conversation_id], |row| Ok((row.get(0)?, row.get(1)?)))
                .optional()
        })
        .ok()
        .flatten()
}

/// the prompt that turns left-out messages into the running summary
fn summary_request(previous: Option<&str>, left_out: &[Stored]) -> Vec<Value> {
    let lines: Vec<String> = left_out
        .iter()
        .filter(|message| message.role != "tool" || message.content.len() < 400)
        .map(|message| {
            let pictures = if message.images.is_empty() { String::new() } else { format!(" (with {} screenshot(s))", message.images.len()) };
            format!("{}: {}{pictures}", message.role, message.content.chars().take(500).collect::<String>())
        })
        .collect();
    vec![
        json!({ "role": "system", "content": "You keep a running summary of a chat between a person and Fade, the assistant in fadedcraft (a Minecraft modpack and server app). \
            Write at most 120 words of plain facts that matter later: what the person wanted, decisions, revisions saved (r numbers), mods added or removed or kept and why, \
            servers moved or changed, and open questions. No greetings, no opinions." }),
        json!({ "role": "user", "content": format!("Summary so far: {}\n\nNewer messages:\n{}", previous.unwrap_or("(none)"), lines.join("\n")) }),
    ]
}

/// the messages for one round: summary (when history fell out), then the window. writes the summary and the round's stats.
pub async fn for_round(state: &AppState, conversation_id: &str) -> Vec<Value> {
    let stored = read(state, conversation_id);
    let window = window(&stored, HISTORY_TOKEN_BUDGET);
    let mut summary = stored_summary(state, conversation_id);
    if let Some(left_out_through) = window.left_out_through {
        let covered = summary.as_ref().map(|(through, _)| *through).unwrap_or(0);
        if left_out_through - covered >= SUMMARY_EVERY_MESSAGES || (summary.is_none() && window.left_out_count > 0) {
            let new_messages: Vec<Stored> = stored.iter().filter(|message| message.id > covered && message.id <= left_out_through).cloned().collect();
            let request = summary_request(summary.as_ref().map(|(_, text)| text.as_str()), &new_messages);
            if let Some(text) = crate::fade::summarize(state, conversation_id, &request).await {
                let _ = state.database.with(|c| {
                    c.execute(
                        "INSERT INTO fade_summaries (conversation_id, through_message_id, summary, updated_at) VALUES (?1, ?2, ?3, ?4)
                         ON CONFLICT(conversation_id) DO UPDATE SET through_message_id = ?2, summary = ?3, updated_at = ?4",
                        params![conversation_id, left_out_through, text, chrono::Utc::now().to_rfc3339()],
                    )
                });
                summary = Some((left_out_through, text));
            }
        }
    }
    let _ = state.database.with(|c| {
        c.execute(
            "INSERT INTO fade_context (conversation_id, history_tokens, messages_sent, messages_left_out, tool_results_trimmed, summarized_through, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                conversation_id,
                window.tokens as i64,
                window.messages.len() as i64,
                window.left_out_count as i64,
                window.tool_results_trimmed as i64,
                summary.as_ref().map(|(through, _)| *through),
                chrono::Utc::now().to_rfc3339()
            ],
        )
    });
    let mut messages = Vec::new();
    if let (Some((_, text)), true) = (&summary, window.left_out_count > 0) {
        messages.push(json!({ "role": "system", "content": format!("Earlier in this conversation (summary, older messages are not shown): {text}") }));
    }
    messages.extend(window.messages.into_iter().map(|message| resolve_images(state, message)));
    messages
}

/// picture parts pointing at stored images become data urls; a missing image becomes a note
fn resolve_images(state: &AppState, mut message: Value) -> Value {
    let Some(parts) = message["content"].as_array_mut() else { return message };
    for part in parts.iter_mut() {
        let Some(reference) = part["image_url"]["url"].as_str().and_then(|url| url.strip_prefix(IMAGE_REFERENCE_PREFIX)) else { continue };
        *part = match crate::fade_images::data_url(state, reference) {
            Some(url) => json!({ "type": "image_url", "image_url": { "url": url } }),
            None => json!({ "type": "text", "text": "(a screenshot that is no longer stored)" }),
        };
    }
    message
}

/// the newest rounds' stats, for the log
pub fn recent_context(state: &AppState) -> Vec<Value> {
    state
        .database
        .with(|c| {
            let mut statement = c.prepare(
                "SELECT conversation_id, history_tokens, messages_sent, messages_left_out, tool_results_trimmed, summarized_through, created_at
                 FROM fade_context ORDER BY id DESC LIMIT 200",
            )?;
            let rows = statement.query_map([], |row| {
                Ok(json!({
                    "conversation_id": row.get::<_, String>(0)?, "history_tokens": row.get::<_, i64>(1)?, "messages_sent": row.get::<_, i64>(2)?,
                    "messages_left_out": row.get::<_, i64>(3)?, "tool_results_trimmed": row.get::<_, i64>(4)?,
                    "summarized_through": row.get::<_, Option<i64>>(5)?, "created_at": row.get::<_, String>(6)?,
                }))
            })?;
            rows.collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(id: i64, role: &str, content: &str) -> Stored {
        Stored { id, role: role.into(), content: content.into(), tool_calls: None, tool_call_id: (role == "tool").then(|| format!("call-{id}")), images: Vec::new() }
    }

    /// a person turn: question, a tool call, its result, an answer
    fn turn(first_id: i64, result: &str) -> Vec<Stored> {
        let mut call = message(first_id + 1, "assistant", "");
        call.tool_calls = Some(r#"[{"id":"c","function":{"name":"get_pack","arguments":"{}"}}]"#.into());
        vec![message(first_id, "user", "what is in my pack?"), call, message(first_id + 2, "tool", result), message(first_id + 3, "assistant", "lots of mods")]
    }

    #[test]
    fn a_short_conversation_is_sent_whole() {
        let stored: Vec<Stored> = (0..3).flat_map(|n| turn(n * 4 + 1, "small result")).collect();
        let window = window(&stored, HISTORY_TOKEN_BUDGET);
        assert_eq!(window.messages.len(), 12);
        assert_eq!(window.left_out_count, 0);
        assert_eq!(window.left_out_through, None);
        assert_eq!(window.tool_results_trimmed, 0);
    }

    #[test]
    fn old_big_tool_results_shrink_and_the_newest_stay_whole() {
        let big = "x".repeat(16_000); // one listing of a 257-mod pack
        let stored: Vec<Stored> = (0..5).flat_map(|n| turn(n * 4 + 1, &big)).collect();
        let window = window(&stored, HISTORY_TOKEN_BUDGET);
        assert_eq!(window.messages.len(), 20, "everything fits once old results shrink");
        assert_eq!(window.tool_results_trimmed, 2, "the two oldest turns' results");
        let results: Vec<&str> = window.messages.iter().filter(|m| m["role"] == "tool").map(|m| m["content"].as_str().unwrap()).collect();
        assert!(results[0].ends_with("call the tool again for the full answer)") && results[0].len() < 800);
        assert_eq!(results[4].len(), 16_000);
    }

    #[test]
    fn a_long_conversation_stops_at_the_budget_on_a_persons_message() {
        let stored: Vec<Stored> = (0..60).flat_map(|n| turn(n * 4 + 1, &"y".repeat(500))).collect();
        let window = window(&stored, 4_000);
        assert!(window.tokens <= 4_000, "{}", window.tokens);
        assert_eq!(window.messages[0]["role"], "user");
        assert!(window.left_out_count > 0);
        // the newest left-out message is the one right before the first one sent
        let first_sent = stored.len() - window.messages.len();
        assert_eq!(window.left_out_through, Some(stored[first_sent - 1].id));
        // a tool call is never sent without its result
        let calls = window.messages.iter().filter(|m| m.get("tool_calls").is_some()).count();
        let results = window.messages.iter().filter(|m| m["role"] == "tool").count();
        assert_eq!(calls, results);
    }

    #[test]
    fn screenshots_are_pictures_while_recent_and_notes_once_old() {
        let mut stored: Vec<Stored> = (0..5).flat_map(|n| turn(n * 4 + 1, "small")).collect();
        stored[0].images = vec!["old1".into()];
        stored[16].images = vec!["new1".into(), "new2".into()];
        let window = window(&stored, HISTORY_TOKEN_BUDGET);
        let old = window.messages[0]["content"].as_str().unwrap();
        assert!(old.contains("attached 1 screenshot here"), "{old}");
        let parts = window.messages[16]["content"].as_array().unwrap();
        assert_eq!(parts.len(), 3);
        assert_eq!(parts[1]["image_url"]["url"], "fade-image:new1");
        assert!(window.tokens > 2 * crate::fade_images::ESTIMATED_TOKENS_PER_IMAGE, "pictures count toward the budget");
    }

    #[test]
    fn the_summary_prompt_carries_the_old_summary_and_skips_big_results() {
        let left_out = vec![message(1, "user", "remove LevelZ"), message(2, "tool", &"z".repeat(5_000)), message(3, "assistant", "LevelZ stays: JobsAddon needs it")];
        let request = summary_request(Some("They play Aged."), &left_out);
        let text = request[1]["content"].as_str().unwrap();
        assert!(text.contains("They play Aged.") && text.contains("remove LevelZ") && text.contains("JobsAddon needs it"));
        assert!(!text.contains("zzzz"), "a big tool result is not resent to the summarizer");
    }
}
