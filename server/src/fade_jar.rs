//! Fade reads what a mod really is (pieces 5 and 7 of the 12-18 plan):
//!
//! - `read_mod_report`: the stored report of the build a pack pins (what it
//!   adds, which rules it changes, where it runs, what to watch out for), read
//!   on the spot when the background pass has not reached it yet
//! - `ask_about_mod`: a question answered from the jar's own words (lang files,
//!   recipes, advancements, shipped configs) plus its report
//! - `check_overlaps`: mods in a pack that change the same rule for players
//! - `suggest_from_other_packs`: mods that show up in the Modrinth modpacks
//!   most like this pack, minus the ones a player rated low

use std::collections::HashSet;

use serde::Deserialize;
use serde_json::{json, Value};

use crate::fade_tools::Outcome;
use crate::state::AppState;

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
        tool("read_mod_report", "What a mod in a pack really is, read from its jar and its page: what it adds in plain words (with item and block names), which rules it changes for players (temperature, hunger, health, seasons, spawning...), where it runs and what to watch out for. Use it when someone asks what a mod does, especially when its Modrinth page says little.",
            json!({ "pack_id": text("pack id"), "project": text("the mod: id, slug or name in the pack") }), &["pack_id", "project"]),
        tool("ask_about_mod", "Answer one question about a mod from what its jar contains (its English item names and tooltips, recipes, advancements, default configs) and its report: \"does Small Ships need a dockyard?\", \"how do I make wine?\". The answer is a helper's reading; say so when it is unsure.",
            json!({ "pack_id": text("pack id"), "project": text("the mod: id, slug or name in the pack"), "question": text("the question, in their words") }), &["pack_id", "project", "question"]),
        tool("check_overlaps", "Mods in a pack that change the same rule for players (two temperature systems, two thirst systems, seasons plus a temperature mod), from their jars. Both can boot and join and still fight: in fall, Fabric Seasons cooled Aged's jungle and EnvironmentZ froze players there. Call it before adding a mod that changes a rule, and when players hit something strange.",
            json!({ "pack_id": text("pack id"), "revision": { "type": "integer", "description": "optional revision; the newest when left out" } }), &["pack_id"]),
        tool("suggest_from_other_packs", "Mods that appear in the Modrinth modpacks most like this pack (same version and loader, sharing many of its mods), best first, minus mods a player rated low on liking. Suggestions from real packs, not memory; still read the theme and their ratings before proposing any. The first call for a version may take half a minute.",
            json!({ "pack_id": text("pack id"), "limit": { "type": "integer", "description": "how many, default 15" } }), &["pack_id"]),
    ]
}

pub fn handles(name: &str) -> bool {
    matches!(name, "read_mod_report" | "ask_about_mod" | "check_overlaps" | "suggest_from_other_packs")
}

#[derive(Deserialize)]
struct ModArgs {
    pack_id: String,
    project: String,
    question: Option<String>,
}

#[derive(Deserialize)]
struct PackArgs {
    pack_id: String,
    revision: Option<i64>,
    limit: Option<usize>,
}

fn entry_in(state: &AppState, pack_id: &str, named: &str) -> Result<crate::model::PackMod, Outcome> {
    let revision = state.database.latest_revision(pack_id).ok().flatten().ok_or_else(|| refused(format!("no pack {pack_id}; call list_packs")))?;
    revision
        .lockfile
        .mods
        .iter()
        .find(|entry| entry.project_id == named)
        .or_else(|| crate::diagnose::find_mod(Some(&revision.lockfile), named))
        .cloned()
        .ok_or_else(|| refused(format!("{named} is not in this pack; search_pack_mods finds a mod by any word")))
}

/// a report as Fade reads it: the reading, plus the jar facts it rests on
fn report_for_model(stored: &crate::mod_reports::Stored) -> Value {
    let evidence = &stored.evidence;
    json!({
        "mod": stored.title, "report": stored.report, "could_not_read": stored.error,
        "from_the_jar": { "items": evidence.items, "blocks": evidence.blocks, "creatures": evidence.creatures, "some_names": evidence.names.iter().take(20).collect::<Vec<_>>(),
            "needs": evidence.depends, "data_files": evidence.data },
    })
}

pub async fn run(state: &AppState, name: &str, arguments: &str) -> Outcome {
    let result: Result<Outcome, Outcome> = async {
        match name {
            "read_mod_report" => {
                let args: ModArgs = serde_json::from_str(arguments).map_err(|error| refused(format!("bad arguments: {error}")))?;
                let entry = entry_in(state, &args.pack_id, args.project.trim())?;
                let stored = crate::mod_reports::build(state, &entry).await;
                Ok(said(report_for_model(&stored)))
            }
            "ask_about_mod" => {
                let args: ModArgs = serde_json::from_str(arguments).map_err(|error| refused(format!("bad arguments: {error}")))?;
                let question = args.question.as_deref().map(str::trim).filter(|question| !question.is_empty()).ok_or_else(|| refused("ask a question"))?.to_string();
                let entry = entry_in(state, &args.pack_id, args.project.trim())?;
                let stored = crate::mod_reports::build(state, &entry).await;
                let bytes = crate::mod_reports::jar_bytes(state, &entry).await.map_err(|error| refused(format!("could not read the jar: {error:#}")))?;
                let words: Vec<String> = question.split(|character: char| !character.is_alphanumeric()).filter(|word| word.len() >= 4).map(String::from).collect();
                let passages = tokio::task::spawn_blocking(move || crate::jar_evidence::passages(&bytes, &words, 12)).await.unwrap_or_default();
                let messages = vec![
                    json!({ "role": "system", "content": "Answer a player's question about one Minecraft mod in two or three plain sentences, only from the report and the passages of the mod's own files below. When they do not say, answer that you could not tell from the mod's files." }),
                    json!({ "role": "user", "content": json!({ "question": question, "report": report_for_model(&stored), "passages": passages }).to_string() }),
                ];
                let answer = crate::fade::small_completion(state, "app-mod-questions", "report", &messages, 300).await.ok_or_else(|| refused("the helper model was not reached (ai off, or today's cap)"))?;
                Ok(said(json!({ "answer": answer, "from": "a helper reading the mod's own files; say so if it sounds unsure", "passages_found": passages.len() })))
            }
            "check_overlaps" => {
                let args: PackArgs = serde_json::from_str(arguments).map_err(|error| refused(format!("bad arguments: {error}")))?;
                let revision = match args.revision {
                    Some(number) => state.database.revision(&args.pack_id, number).ok().flatten(),
                    None => state.database.latest_revision(&args.pack_id).ok().flatten(),
                }
                .ok_or_else(|| refused(format!("no pack {} (or no such revision)", args.pack_id)))?;
                let (overlaps, unread) = crate::mod_reports::overlaps_in(&state.database, &revision.lockfile);
                Ok(said(json!({ "revision": revision.number, "overlaps": overlaps, "mods_not_read_yet": unread,
                    "note": "each overlap is mods that all change that rule for players; say which and what it means for them, and let the person pick which to keep" })))
            }
            "suggest_from_other_packs" => {
                let args: PackArgs = serde_json::from_str(arguments).map_err(|error| refused(format!("bad arguments: {error}")))?;
                let revision = state.database.latest_revision(&args.pack_id).ok().flatten().ok_or_else(|| refused(format!("no pack {}", args.pack_id)))?;
                let limit = args.limit.unwrap_or(15).clamp(1, 40);
                let (suggestions, modpacks) = crate::used_together::for_lockfile(state, &revision.lockfile, limit * 2).await.map_err(|error| refused(format!("could not read Modrinth's modpacks: {error:#}")))?;
                let ratings = crate::taste::current_ratings(&state.database, None, Some(&args.pack_id)).unwrap_or_default();
                let disliked: HashSet<String> = suggestions.iter().filter(|suggestion| crate::taste::liking_of(&ratings, &suggestion.project_id).iter().any(|(_, strength)| *strength <= crate::taste::DISLIKED_AT_MOST)).map(|suggestion| suggestion.project_id.clone()).collect();
                let ids: Vec<String> = suggestions.iter().map(|suggestion| suggestion.project_id.clone()).collect();
                let projects = state.modrinth.projects(&ids).await.unwrap_or_default();
                let rows: Vec<Value> = suggestions
                    .iter()
                    .filter(|suggestion| !disliked.contains(&suggestion.project_id))
                    .filter_map(|suggestion| {
                        let project = projects.iter().find(|project| project.id == suggestion.project_id)?;
                        // libraries come in on their own when a mod needs them
                        (!project.categories.iter().any(|category| category == "library")).then(|| json!({ "id": project.id, "title": project.title, "summary": project.description, "in_modpacks": suggestion.in_modpacks, "seen_in": suggestion.seen_in }))
                    })
                    .take(limit)
                    .collect();
                Ok(said(json!({ "modpacks_read": modpacks, "suggestions": rows, "left_out_rated_low": disliked.len() })))
            }
            other => Err(refused(format!("{other} is not a jar tool"))),
        }
    }
    .await;
    result.unwrap_or_else(|outcome| outcome)
}
