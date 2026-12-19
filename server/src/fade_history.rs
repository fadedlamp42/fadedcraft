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
//!   small model;
//! - the window starts right after what the summary covers and STAYS there
//!   until it no longer fits; then it jumps forward far enough to leave room
//!   again (`plan`). it used to slide a little every round, which changed the
//!   start of the request every round, and deepseek only gives its cached
//!   price to a request that starts like the one before: on 12-15, 2.7M of
//!   7M input tokens were billed in full. at the big model's prices that is
//!   nearly the whole bill. a start that stands still also closes a hole: up
//!   to nine messages used to be in neither the summary nor the window;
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
/// when the window no longer fits, it restarts at this share of the budget, so the next overflow is many rounds away
const REFILL_PERCENT: usize = 60;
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

/// what one round sends and what has to be summarized first
#[derive(Debug, PartialEq)]
pub struct Plan {
    pub window: Window,
    /// messages that just fell out of the window and are not in the summary yet, oldest first
    pub to_summarize: Vec<Stored>,
    /// the id the summary covers through once `to_summarize` is in it
    pub covered_through: i64,
}

/// the window for a conversation whose summary covers messages through `covered`: everything after it while
/// that fits, otherwise a fresh start further on with the messages in between handed back for the summary
pub fn plan(stored: &[Stored], covered: i64, budget: usize) -> Plan {
    let after: Vec<Stored> = stored.iter().filter(|message| message.id > covered).cloned().collect();
    let whole = window(&after, budget);
    if whole.left_out_count == 0 {
        return Plan { window: whole, to_summarize: vec![], covered_through: covered };
    }
    let restarted = window(&after, budget * REFILL_PERCENT / 100);
    let covered_through = restarted.left_out_through.unwrap_or(covered);
    let to_summarize = after.into_iter().filter(|message| message.id <= covered_through).collect();
    Plan { window: restarted, to_summarize, covered_through }
}

/// what Fade is told about a call of his that never got its answer
pub const INTERRUPTED: &str = "{\"error\":\"this call was interrupted before it finished (the chat was cut off or the app restarted), so it did nothing and showed nothing. call it again if it is still needed\"}";

/// the ids of an assistant message's tool calls, in order
fn call_ids(message: &Stored) -> Vec<String> {
    message
        .tool_calls
        .as_deref()
        .and_then(|calls| serde_json::from_str::<Value>(calls).ok())
        .and_then(|calls| calls.as_array().map(|calls| calls.iter().filter_map(|call| call["id"].as_str().map(String::from)).collect()))
        .unwrap_or_default()
}

/// the log as deepseek will accept it: every tool call followed by exactly one answer.
///
/// a turn that stops between logging his calls and logging their answers (the request was dropped mid-tool,
/// the app restarted) leaves calls with no answer, and deepseek refuses every later request of that
/// conversation with a 400 ("insufficient tool messages following tool_calls message"). on Aged (12-16) a
/// removal took 76 s to resolve, her phone let go of the request, and from then on every message she sent
/// failed at once, for two days, with plenty of balance left. the log stays as it happened; what is sent
/// gets an honest answer in place of each missing one, and drops answers to calls it cannot see.
pub fn answered(stored: Vec<Stored>) -> Vec<Stored> {
    let mut repaired: Vec<Stored> = Vec::with_capacity(stored.len());
    // calls of the latest assistant message still waiting for their answer
    let mut waiting: Vec<String> = Vec::new();
    let mut last_id = 0;
    let close = |repaired: &mut Vec<Stored>, waiting: &mut Vec<String>, at: i64| {
        for id in waiting.drain(..) {
            repaired.push(Stored { id: at, role: "tool".into(), content: INTERRUPTED.into(), tool_calls: None, tool_call_id: Some(id), images: vec![] });
        }
    };
    for message in stored {
        if message.role == "tool" {
            let answers = message.tool_call_id.as_ref().and_then(|id| waiting.iter().position(|waiting| waiting == id));
            if let Some(position) = answers {
                waiting.remove(position);
                last_id = message.id;
                repaired.push(message);
            }
            continue;
        }
        close(&mut repaired, &mut waiting, last_id);
        if message.role == "assistant" {
            waiting = call_ids(&message);
        }
        last_id = message.id;
        repaired.push(message);
    }
    close(&mut repaired, &mut waiting, last_id);
    repaired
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
    answered(rows.into_iter().rev().collect())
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
    let mut summary = stored_summary(state, conversation_id);
    let covered = summary.as_ref().map(|(through, _)| *through).unwrap_or(0);
    let plan = plan(&stored, covered, HISTORY_TOKEN_BUDGET);
    if !plan.to_summarize.is_empty() {
        let request = summary_request(summary.as_ref().map(|(_, text)| text.as_str()), &plan.to_summarize);
        if let Some(text) = crate::fade::summarize(state, conversation_id, &request).await {
            let _ = state.database.with(|c| {
                c.execute(
                    "INSERT INTO fade_summaries (conversation_id, through_message_id, summary, updated_at) VALUES (?1, ?2, ?3, ?4)
                     ON CONFLICT(conversation_id) DO UPDATE SET through_message_id = ?2, summary = ?3, updated_at = ?4",
                    params![conversation_id, plan.covered_through, text, chrono::Utc::now().to_rfc3339()],
                )
            });
            summary = Some((plan.covered_through, text));
        }
    }
    let window = plan.window;
    let left_out = stored.len() - window.messages.len();
    let _ = state.database.with(|c| {
        c.execute(
            "INSERT INTO fade_context (conversation_id, history_tokens, messages_sent, messages_left_out, tool_results_trimmed, summarized_through, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                conversation_id,
                window.tokens as i64,
                window.messages.len() as i64,
                left_out as i64,
                window.tool_results_trimmed as i64,
                summary.as_ref().map(|(through, _)| *through),
                chrono::Utc::now().to_rfc3339()
            ],
        )
    });
    let mut messages = Vec::new();
    if let (Some((_, text)), true) = (&summary, left_out > 0) {
        messages.push(json!({ "role": "system", "content": format!("Earlier in this conversation (summary, older messages are not shown): {text}") }));
    }
    for message in window.messages {
        messages.push(resolve_images(state, conversation_id, message).await);
    }
    messages
}

/// picture parts pointing at stored images become data urls for a model that reads images, and a helper's
/// reading of the picture, in words, for one that does not; a missing image becomes a note
async fn resolve_images(state: &AppState, conversation_id: &str, mut message: Value) -> Value {
    let sees = crate::fade_model::facts(&state.config.ai_model).reads_images;
    let Some(parts) = message["content"].as_array_mut() else { return message };
    for part in parts.iter_mut() {
        let Some(reference) = part["image_url"]["url"].as_str().and_then(|url| url.strip_prefix(IMAGE_REFERENCE_PREFIX)).map(String::from) else { continue };
        *part = match (sees, crate::fade_images::data_url(state, &reference)) {
            (_, None) => json!({ "type": "text", "text": "(a screenshot that is no longer stored)" }),
            (true, Some(url)) => json!({ "type": "image_url", "image_url": { "url": url } }),
            (false, Some(_)) => json!({ "type": "text", "text": read_for_him(crate::fade_images::described(state, conversation_id, &reference).await) }),
        };
    }
    if !sees {
        // a model that takes only text gets one string, not a list of parts
        let words: Vec<&str> = parts.iter().filter_map(|part| part["text"].as_str()).collect();
        message["content"] = json!(words.join("\n\n"));
    }
    message
}

/// how a screenshot reaches a chat model that cannot look at it
fn read_for_him(reading: Option<String>) -> String {
    match reading {
        Some(words) => format!("(they attached a screenshot. you cannot look at pictures yourself; a helper that can read it for you, and this is everything it saw:)\n{words}"),
        None => "(they attached a screenshot, and it could not be read for you. say so, and ask them to type the words in it)".into(),
    }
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
    fn the_window_start_stands_still_until_it_overflows_then_jumps_and_nothing_is_lost() {
        let turns = |count: i64| -> Vec<Stored> { (0..count).flat_map(|n| turn(n * 4 + 1, &"y".repeat(600))).collect() };
        // while everything after the summary fits, the request starts at the same message every round
        let small = plan(&turns(6), 0, 4_000);
        assert!(small.to_summarize.is_empty());
        let grown = plan(&turns(7), 0, 4_000);
        assert_eq!(small.window.messages[0], grown.window.messages[0], "the start did not move as a turn was added");
        assert_eq!(grown.covered_through, 0);
        // once it no longer fits it restarts at part of the budget, so the next overflow is many rounds away
        let stored = turns(40);
        let overflowed = plan(&stored, 0, 4_000);
        assert!(overflowed.window.tokens <= 4_000 * REFILL_PERCENT / 100, "{}", overflowed.window.tokens);
        assert_eq!(overflowed.window.messages[0]["role"], "user");
        // every message is either handed to the summary or sent: none is in neither
        assert_eq!(overflowed.to_summarize.len() + overflowed.window.messages.len(), stored.len());
        assert_eq!(overflowed.to_summarize.last().unwrap().id, overflowed.covered_through);
        // and with that summary written, the next rounds start where this one did
        let mut later = stored.clone();
        later.extend(turn(40 * 4 + 1, "small"));
        let next = plan(&later, overflowed.covered_through, 4_000);
        assert!(next.to_summarize.is_empty());
        assert_eq!(next.window.messages[0], overflowed.window.messages[0]);
    }

    /// Aged, 12-16 (rows 1842 to 1847): a call logged, its answer never logged, then three days of 400s
    #[test]
    fn a_call_that_never_got_its_answer_is_answered_as_interrupted_and_strays_are_dropped() {
        let mut first = message(1842, "assistant", "Found it: EnvironmentZ.");
        first.tool_calls = Some(r#"[{"id":"a","function":{"name":"get_dependencies","arguments":"{}"}}]"#.into());
        let mut second = message(1844, "assistant", "Nothing else needs it.");
        second.tool_calls = Some(r#"[{"id":"b","function":{"name":"propose_pack_change","arguments":"{}"}},{"id":"c","function":{"name":"get_pack","arguments":"{}"}}]"#.into());
        let mut answer_a = message(1843, "tool", "{}");
        answer_a.tool_call_id = Some("a".into());
        let mut answer_c = message(1845, "tool", "{}");
        answer_c.tool_call_id = Some("c".into());
        let mut stray = message(1846, "tool", "{}");
        stray.tool_call_id = Some("nobody-asked".into());
        let logged = vec![message(1838, "user", "KILL WHATEVER TEMPERATURE MOD"), first, answer_a, second, answer_c, stray, message(1847, "user", "okay sounds good")];
        let sent = answered(logged);
        let shape: Vec<(String, Option<String>)> = sent.iter().map(|m| (m.role.clone(), m.tool_call_id.clone())).collect();
        let tool = |id: &str| ("tool".to_string(), Some(id.to_string()));
        assert_eq!(shape, vec![("user".into(), None), ("assistant".into(), None), tool("a"), ("assistant".into(), None), tool("c"), tool("b"), ("user".into(), None)]);
        assert_eq!(sent[5].content, INTERRUPTED);
        // a turn cut off at its very end is answered too
        let mut last = message(9, "assistant", "");
        last.tool_calls = Some(r#"[{"id":"z","function":{"name":"x","arguments":"{}"}}]"#.into());
        assert_eq!(answered(vec![message(8, "user", "hi"), last]).last().unwrap().tool_call_id.as_deref(), Some("z"));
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
    fn a_screenshot_reaches_a_blind_model_as_a_helpers_reading_or_an_honest_note() {
        let read = read_for_him(Some("Prism Launcher. Error: Could not find or load main class".into()));
        assert!(read.contains("a helper that can read it for you") && read.ends_with("Could not find or load main class"));
        assert!(read_for_him(None).contains("could not be read for you"));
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
