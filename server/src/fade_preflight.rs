//! what a pre-flight found, for Fade and every MCP agent: the whole verdict of
//! any revision, and its kept logs.
//!
//! until 12-15 the only thing he could read was `get_pack`'s `boots`: one
//! word for the server half, newest revision only. on Aged that evening he
//! told her "I have no tool that hands me that text. So the only way I get it
//! is you pasting it", her paste was cut at 2,000 characters before the fatal
//! line, and five mods were removed on guesses (r39 to r49). two read tools
//! close that:
//!
//! - `read_preflight`: one revision's verdict in full. the server half (what
//!   stopped the boot, from its fatal line on; fadedcraft's diagnoses and
//!   their fixes; what autofix repaired; options it already tested) and the
//!   client half (whether players can join; the crash with the frames that
//!   name a mod). every mod the failure names. and the pack's recent verdicts
//!   with what changed since a player last joined, which is the question he
//!   kept asking her ("do you remember the last revision where players could
//!   actually join?").
//! - `search_preflight_log`: the logs kept whole for that revision
//!   (`preflight_evidence`), for when the excerpt is not enough.
//!
//! both only read. a verdict is never restated from memory: it is read here.

use serde::Deserialize;
use serde_json::{json, Value};

use crate::client_check::{ClientCheck, ClientStatus};
use crate::crash_reading::{crash_excerpt, mods_named, what_stopped_it};
use crate::fade_tools::Outcome;
use crate::model::{Lockfile, Pack, Revision, Verification, VerificationStatus};
use crate::state::AppState;

/// earlier revisions listed beside the one asked about
const RECENT_REVISIONS: usize = 8;
/// build changes listed since a player last joined; an "update everything" is 50 of them
const CHANGES_LISTED: usize = 70;

fn refused(reason: impl Into<String>) -> Outcome {
    Outcome { for_model: json!({ "error": reason.into() }).to_string(), card: None }
}

fn said(value: Value) -> Outcome {
    Outcome { for_model: value.to_string(), card: None }
}

pub fn definitions() -> Vec<Value> {
    let text = |what: &str| json!({ "type": "string", "description": what });
    let tool = |name: &str, description: &str, properties: Value, required: &[&str]| {
        json!({ "type": "function", "function": { "name": name, "description": description,
            "parameters": { "type": "object", "properties": properties, "required": required } } })
    };
    vec![
        tool("read_preflight", "The whole verdict of a pack revision's pre-flight (the newest revision when none is given): whether the server booted and what stopped it, whether players can join and the crash that stops them, the mods the failure names, fadedcraft's diagnoses and tested options, the pack's recent verdicts, and what changed since a player last joined. Read this before saying anything about why a pre-flight failed, and before proposing any change to fix one. Nobody ever needs to paste a log to you.",
            json!({ "pack_id": text("pack id"), "revision": { "type": "integer", "description": "revision number; the newest when left out" } }), &["pack_id"]),
        tool("search_preflight_log", "Search the logs a pre-flight kept for a revision: the server's log, the joining client's log, and the client's crash report. Use it when read_preflight's excerpt does not name the cause (search for \"Caused by\", \"ERROR\", a mod's id, a class name).",
            json!({ "pack_id": text("pack id"), "revision": { "type": "integer", "description": "revision number; the newest when left out" },
                "side": { "type": "string", "enum": ["server", "client", "crash"], "description": "which log" },
                "contains": text("only lines holding this word or phrase, any case; leave out for the newest lines"),
                "lines": { "type": "integer", "description": "how many lines at most, newest last; 40 when left out, 150 at most" } }), &["pack_id", "side"]),
    ]
}

pub fn handles(name: &str) -> bool {
    matches!(name, "read_preflight" | "search_preflight_log")
}

#[derive(Deserialize)]
struct ReadArgs {
    pack_id: String,
    revision: Option<i64>,
}

#[derive(Deserialize)]
struct SearchArgs {
    pack_id: String,
    revision: Option<i64>,
    side: String,
    contains: Option<String>,
    lines: Option<usize>,
}

pub async fn run(state: &AppState, name: &str, arguments: &str) -> Outcome {
    let result = match name {
        "read_preflight" => serde_json::from_str::<ReadArgs>(arguments).map_err(|error| refused(format!("bad arguments: {error}"))).and_then(|args| read_preflight(state, args)),
        "search_preflight_log" => serde_json::from_str::<SearchArgs>(arguments).map_err(|error| refused(format!("bad arguments: {error}"))).and_then(|args| search_log(state, args)),
        other => Err(refused(format!("{other} is not a pre-flight tool"))),
    };
    result.unwrap_or_else(|outcome| outcome)
}

/// the pack and every revision of it, newest first
fn pack_and_revisions(state: &AppState, pack_id: &str) -> Result<(Pack, Vec<Revision>), Outcome> {
    let pack = state.database.get_pack(pack_id).ok().flatten().ok_or_else(|| refused(format!("no pack {pack_id}; call list_packs")))?;
    let revisions = state.database.revisions(pack_id).map_err(|error| refused(error.to_string()))?;
    if revisions.is_empty() {
        return Err(refused("that pack has no revisions"));
    }
    Ok((pack, revisions))
}

fn read_preflight(state: &AppState, args: ReadArgs) -> Result<Outcome, Outcome> {
    let (pack, revisions) = pack_and_revisions(state, &args.pack_id)?;
    let number = args.revision.unwrap_or(revisions[0].number);
    if !revisions.iter().any(|revision| revision.number == number) {
        return Err(refused(format!("{} has no r{number}; its newest is r{}", pack.name, revisions[0].number)));
    }
    let logs_kept = crate::preflight_evidence::kept(&state.config, &pack.id, number);
    Ok(said(report(&pack, &revisions, number, &logs_kept)))
}

fn search_log(state: &AppState, args: SearchArgs) -> Result<Outcome, Outcome> {
    let (pack, revisions) = pack_and_revisions(state, &args.pack_id)?;
    let number = args.revision.unwrap_or(revisions[0].number);
    if !crate::preflight_evidence::SIDES.contains(&args.side.as_str()) {
        return Err(refused("side is one of server, client, crash"));
    }
    let Some(text) = crate::preflight_evidence::read(&state.config, &pack.id, number, &args.side) else {
        let kept = crate::preflight_evidence::kept(&state.config, &pack.id, number);
        let reason = match (kept.is_empty(), args.side.as_str()) {
            (true, _) => format!("no logs are kept for {} r{number}: logs are kept from pre-flights run since 12-16, so run its pre-flight again (propose_verify) to have them", pack.name),
            (false, "crash") => format!("the client wrote no crash report for r{number}; search its client log instead. kept: {}", kept.join(", ")),
            (false, _) => format!("r{number} kept no {} log. kept: {}", args.side, kept.join(", ")),
        };
        return Err(refused(reason));
    };
    let (matching, lines) = crate::preflight_evidence::search(&text, args.contains.as_deref(), args.lines.unwrap_or(40).clamp(1, 150));
    let lines: Vec<String> = lines.into_iter().map(|line| line.chars().take(600).collect()).collect();
    Ok(said(json!({ "pack": pack.name, "revision": number, "side": args.side, "matching_lines": matching, "lines": lines })))
}

// ---- the report ----

fn server_result(verdict: &Verification) -> &'static str {
    match verdict.status {
        VerificationStatus::Running if verdict.boot_seconds.is_some() => "booted; the client check is still running",
        VerificationStatus::Running => "still booting",
        VerificationStatus::Verified => "booted",
        VerificationStatus::Broken => "did not boot",
    }
}

fn client_result(verdict: &Verification) -> &'static str {
    match (&verdict.client, verdict.status) {
        (Some(check), _) => match check.status {
            ClientStatus::Joined => "a player joined and stayed in",
            ClientStatus::Failed => "players cannot join",
            ClientStatus::Skipped => "not checked (skipped)",
        },
        (None, VerificationStatus::Running) => "not checked yet",
        (None, VerificationStatus::Broken) => "not checked: the server never came up",
        (None, VerificationStatus::Verified) => "not checked",
    }
}

fn diagnoses(found: &[crate::diagnose::Diagnosis]) -> Vec<Value> {
    found.iter().map(|diagnosis| json!({ "title": diagnosis.title, "explanation": diagnosis.explanation, "fixes": diagnosis.fixes.iter().map(|fix| fix.label.clone()).collect::<Vec<_>>() })).collect()
}

fn client_half(check: &ClientCheck, lockfile: &Lockfile) -> Value {
    let crash = crash_excerpt(&check.log_excerpt);
    json!({
        "players_can_join": check.status == ClientStatus::Joined,
        "reason": check.reason,
        "join_seconds": check.join_seconds,
        "mods_named": mods_named(&crash, Some(lockfile)),
        "crash": crash,
        "diagnoses": diagnoses(&check.diagnoses),
        "missing_textures": check.missing_textures.len(),
        "missing_models": check.missing_models.len(),
    })
}

/// one line of why a verdict failed: the exception or the loader's refusal, not a timestamped warning
fn why(verdict: &Verification) -> Option<String> {
    let telling = |lines: &[String]| {
        lines.iter().find(|line| line.contains("Exception") || line.contains("Error:") || line.contains("incompatible") || line.contains("requires") || line.contains("HARD_DEP")).or(lines.first()).map(|line| line.trim().chars().take(260).collect::<String>())
    };
    match (&verdict.client, verdict.status) {
        (_, VerificationStatus::Broken) => telling(&what_stopped_it(&verdict.log_excerpt)).or(verdict.reason.clone()),
        (Some(check), _) if check.status == ClientStatus::Failed => telling(&crash_excerpt(&check.log_excerpt)).or(check.reason.clone()),
        _ => None,
    }
}

/// the mods a verdict's failure names, whichever half failed
fn named_by(verdict: &Verification, lockfile: &Lockfile) -> Vec<String> {
    match (&verdict.client, verdict.status) {
        (_, VerificationStatus::Broken) => mods_named(&what_stopped_it(&verdict.log_excerpt), Some(lockfile)),
        (Some(check), _) if check.status == ClientStatus::Failed => mods_named(&crash_excerpt(&check.log_excerpt), Some(lockfile)),
        _ => vec![],
    }
}

fn joined(revision: &Revision) -> bool {
    revision.verification.as_ref().and_then(|verdict| verdict.client.as_ref()).is_some_and(|check| check.status == ClientStatus::Joined)
}

/// what is different in `now` compared with the last revision a player joined
fn changes_since(joined: &Revision, now: &Revision) -> Value {
    let diff = crate::changes::diff(&joined.lockfile, &now.lockfile);
    // a build is "older" when the pack went back in time; modrinth's order is by date, which a lockfile does not carry,
    // so only the direction a person can see is stated: the two version numbers, side by side
    let builds: Vec<String> = diff.changed.iter().take(CHANGES_LISTED).map(|change| format!("{}: {} -> {}", change.title, change.from, change.to)).collect();
    json!({
        "since_revision": joined.number,
        "added": diff.added.iter().map(|entry| entry.title.clone()).collect::<Vec<_>>(),
        "removed": diff.removed.iter().map(|entry| entry.title.clone()).collect::<Vec<_>>(),
        "builds_changed": builds,
        "builds_changed_count": diff.changed.len(),
        "loader": (joined.lockfile.loader_version != now.lockfile.loader_version).then(|| format!("{} -> {}", joined.lockfile.loader_version.as_deref().unwrap_or("?"), now.lockfile.loader_version.as_deref().unwrap_or("?"))),
    })
}

/// everything a pre-flight of `number` found, beside the pack's recent verdicts. `revisions` is newest first
pub fn report(pack: &Pack, revisions: &[Revision], number: i64, logs_kept: &[&str]) -> Value {
    let revision = revisions.iter().find(|revision| revision.number == number).expect("the caller checked the revision exists");
    let newest = revisions[0].number;
    let last_joined = revisions.iter().filter(|other| other.number < number).find(|other| joined(other));
    let recent: Vec<Value> = revisions
        .iter()
        .filter(|other| other.number <= number)
        .take(RECENT_REVISIONS)
        .map(|other| {
            let mut row = json!({ "revision": other.number, "change": other.message.chars().take(160).collect::<String>() });
            match &other.verification {
                None => row["preflight"] = json!("never run"),
                Some(verdict) => {
                    row["server"] = json!(server_result(verdict));
                    row["client"] = json!(client_result(verdict));
                    if let Some(why) = why(verdict) {
                        row["why"] = json!(why);
                        row["mods_named"] = json!(named_by(verdict, &other.lockfile));
                    }
                }
            }
            row
        })
        .collect();
    let mut report = json!({
        "pack": pack.name, "revision": number, "change": revision.message, "newest_revision": newest,
        "recent_revisions": recent,
        "last_revision_a_player_joined": last_joined.map(|joined| joined.number),
        "logs_kept": logs_kept,
    });
    if let Some(joined) = last_joined {
        report["changed_since_a_player_last_joined"] = changes_since(joined, revision);
    }
    let Some(verdict) = &revision.verification else {
        report["preflight"] = json!("never run for this revision (propose_verify runs it)");
        return report;
    };
    report["checked_at"] = json!(verdict.checked_at);
    let mut server = json!({ "result": server_result(verdict), "reason": verdict.reason, "boot_seconds": verdict.boot_seconds, "autofix_repairs": verdict.repairs });
    match verdict.status {
        VerificationStatus::Broken => {
            let stopped = what_stopped_it(&verdict.log_excerpt);
            server["mods_named"] = json!(mods_named(&stopped, Some(&revision.lockfile)));
            server["what_stopped_it"] = json!(stopped);
            server["diagnoses"] = json!(diagnoses(&verdict.diagnoses));
            server["options_already_tested"] = json!(verdict.tested_options.iter().map(|option| json!({ "option": option.label, "boots": option.boots, "note": option.note })).collect::<Vec<_>>());
        }
        VerificationStatus::Running => {
            report["note"] = json!("this pre-flight is still running (a big pack takes about ten minutes). there is nothing to fix or to verify again yet. when it was started from a card in a chat, the app tells that chat by itself when it finishes (a message starting \"Finished:\"), so nobody has to come back and ask");
        }
        VerificationStatus::Verified => {}
    }
    report["server"] = server;
    report["client"] = match &verdict.client {
        Some(check) => {
            let mut half = client_half(check, &revision.lockfile);
            half["result"] = json!(client_result(verdict));
            half
        }
        None => json!({ "result": client_result(verdict), "players_can_join": Value::Null }),
    };
    if verdict.status == VerificationStatus::Verified && verdict.client.as_ref().is_some_and(|check| check.status == ClientStatus::Joined) {
        report["note"] = json!("passed: the server booted and a player joined. ready to host, or to move a server to (the server page's Pack version panel previews the move on a copy of the world)");
    }
    report
}

#[cfg(test)]
#[path = "fade_preflight_tests.rs"]
mod tests;
