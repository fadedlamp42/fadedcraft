//! how well each mod fits a pack's theme, 1 to 10 with one line of why
//! (piece 4 of the 12-18 plan).
//!
//! a score is worked out by the small model in the background after each
//! revision, only for mods whose inputs changed (Peter, 12-19): the theme, the
//! build, the player's ratings of it, and its report. those inputs are hashed,
//! and a score is stored under its hash, so a revision that changes one mod
//! re-scores one mod, and going back to an earlier theme finds its scores
//! again. a fit score never removes anything by itself: it is what the mod
//! list sorts by and what Fade looks at first when a pack is too heavy.

use std::collections::HashMap;

use rusqlite::{params, OptionalExtension};
use serde::Serialize;
use serde_json::{json, Value};
use sha1::{Digest, Sha1};

use crate::db::Database;
use crate::model::{now, PackMod};
use crate::mod_reports::Stored;
use crate::state::AppState;
use crate::taste::Rating;

pub const TABLES: &str = "
CREATE TABLE IF NOT EXISTS mod_fit (
    pack_id TEXT NOT NULL,
    project_id TEXT NOT NULL,
    inputs TEXT NOT NULL,
    revision INTEGER NOT NULL,
    version_id TEXT NOT NULL,
    score INTEGER NOT NULL CHECK (score BETWEEN 1 AND 10),
    reason TEXT NOT NULL,
    model TEXT NOT NULL,
    computed_at TEXT NOT NULL,
    PRIMARY KEY (pack_id, project_id, inputs)
);
";

/// mods per small-model call: one call reads a dozen short descriptions as well as one
pub const MODS_PER_CALL: usize = 12;

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Fit {
    pub score: i64,
    pub reason: String,
}

/// what one mod's score depends on, as a hash: change any of it and the score is worked out again
pub fn inputs(theme: &str, entry: &PackMod, ratings: &[Rating], report: Option<&Stored>) -> String {
    let mut ratings: Vec<String> = ratings.iter().filter(|rating| rating.project_id == entry.project_id).map(|rating| format!("{}:{}:{}:{:?}", rating.who, rating.word, rating.strength, rating.pack_id)).collect();
    ratings.sort();
    let summary = report.and_then(|stored| stored.report.as_ref()).map(|report| report.summary.as_str()).unwrap_or("");
    let text = format!("{theme}\u{0}{}\u{0}{}\u{0}{summary}", entry.version_id, ratings.join(","));
    Sha1::digest(text.as_bytes()).iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn get(database: &Database, pack_id: &str, project_id: &str, inputs: &str) -> Option<Fit> {
    database
        .with(|c| {
            c.query_row("SELECT score, reason FROM mod_fit WHERE pack_id = ?1 AND project_id = ?2 AND inputs = ?3", params![pack_id, project_id, inputs], |row| Ok(Fit { score: row.get(0)?, reason: row.get(1)? }))
                .optional()
        })
        .ok()
        .flatten()
}

pub fn put(database: &Database, pack_id: &str, revision: i64, entry: &PackMod, inputs: &str, fit: &Fit, model: &str) {
    let _ = database.with(|c| {
        c.execute(
            "INSERT OR REPLACE INTO mod_fit (pack_id, project_id, inputs, revision, version_id, score, reason, model, computed_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![pack_id, entry.project_id, inputs, revision, entry.version_id, fit.score, fit.reason, model, now()],
        )
    });
}

/// every mod's score for a revision as it stands now (None: not worked out for these inputs yet)
pub fn for_revision(state: &AppState, pack_id: &str, revision: &crate::model::Revision) -> HashMap<String, Option<Fit>> {
    let Some(theme) = revision.theme.as_deref() else { return HashMap::new() };
    let ratings = crate::taste::current_ratings(&state.database, None, Some(pack_id)).unwrap_or_default();
    let reports = crate::mod_reports::for_lockfile(&state.database, &revision.lockfile);
    revision
        .lockfile
        .mods
        .iter()
        .map(|entry| {
            let hash = inputs(theme, entry, &ratings, reports.get(&entry.project_id));
            (entry.project_id.clone(), get(&state.database, pack_id, &entry.project_id, &hash))
        })
        .collect()
}

const INSTRUCTIONS: &str = "You score how well Minecraft mods fit a modpack's theme, written by the player. For each mod give a score from 1 \
(works against the theme) to 10 (exactly what the theme is about), 5 when it is neutral (a library or a performance mod), and one short line of why \
in plain words. Her own ratings of a mod (word: strength 1-10, liking 1 means she never wants it) weigh more than your reading. Answer with one json \
object only: {\"fits\": [{\"id\": \"the mod's id\", \"score\": 7, \"reason\": \"one short line\"}]}";

/// one batch's request
fn prompt(theme: &str, batch: &[(&PackMod, Option<&Stored>, Vec<&Rating>)], summaries: &HashMap<String, String>) -> Vec<Value> {
    let mods: Vec<Value> = batch
        .iter()
        .map(|(entry, report, ratings)| {
            let read = report.and_then(|stored| stored.report.as_ref());
            json!({
                "id": entry.project_id, "title": entry.title,
                "what_it_is": read.map(|report| report.summary.clone()).or_else(|| summaries.get(&entry.project_id).cloned()).unwrap_or_default(),
                "adds": read.map(|report| report.adds.clone()).unwrap_or_default(),
                "needed_by_another_mod": entry.required_by.is_some(),
                "her_ratings": ratings.iter().map(|rating| format!("{} ({}): {}", rating.word, rating.who, rating.strength)).collect::<Vec<_>>(),
            })
        })
        .collect();
    vec![json!({ "role": "system", "content": INSTRUCTIONS }), json!({ "role": "user", "content": json!({ "theme": theme, "mods": mods }).to_string() })]
}

/// the scores in a model's answer, kept to mods that were asked about and scores from 1 to 10
pub fn checked_fits(answer: &Value, asked: &[&str]) -> HashMap<String, Fit> {
    answer["fits"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|fit| {
            let id = fit["id"].as_str()?;
            let score = fit["score"].as_i64().filter(|score| (1..=10).contains(score))?;
            let reason: String = fit["reason"].as_str().unwrap_or("").chars().take(200).collect();
            asked.contains(&id).then(|| (id.to_string(), Fit { score, reason }))
        })
        .collect()
}

/// work out the missing scores of a pack's newest revision, at most `budget` mods this pass; returns how many were scored
pub async fn fill(state: &AppState, pack_id: &str, budget: usize) -> usize {
    let Some(revision) = state.database.latest_revision(pack_id).ok().flatten() else { return 0 };
    let Some(theme) = revision.theme.clone() else { return 0 };
    let ratings = crate::taste::current_ratings(&state.database, None, Some(pack_id)).unwrap_or_default();
    let reports = crate::mod_reports::for_lockfile(&state.database, &revision.lockfile);
    let missing: Vec<(&PackMod, String)> = revision
        .lockfile
        .mods
        .iter()
        .map(|entry| (entry, inputs(&theme, entry, &ratings, reports.get(&entry.project_id))))
        .filter(|(entry, hash)| get(&state.database, pack_id, &entry.project_id, hash).is_none())
        .take(budget)
        .collect();
    let ids: Vec<String> = missing.iter().map(|(entry, _)| entry.project_id.clone()).collect();
    let summaries: HashMap<String, String> = state.modrinth.projects(&ids).await.unwrap_or_default().into_iter().map(|project| (project.id, project.description)).collect();
    let mut scored = 0;
    for chunk in missing.chunks(MODS_PER_CALL) {
        let batch: Vec<(&PackMod, Option<&Stored>, Vec<&Rating>)> = chunk.iter().map(|(entry, _)| (*entry, reports.get(&entry.project_id), ratings.iter().filter(|rating| rating.project_id == entry.project_id).collect())).collect();
        let asked: Vec<&str> = chunk.iter().map(|(entry, _)| entry.project_id.as_str()).collect();
        let answer = crate::fade::small_completion(state, "app-mod-fit", "fit", &prompt(&theme, &batch, &summaries), 1400).await;
        let fits = answer.as_deref().and_then(crate::mod_reports::first_json_object).map(|answer| checked_fits(&answer, &asked)).unwrap_or_default();
        for (entry, hash) in chunk {
            if let Some(fit) = fits.get(&entry.project_id) {
                put(&state.database, pack_id, revision.number, entry, hash, fit, &state.config.ai_small_model);
                scored += 1;
            }
        }
        // the model was not reached (ai off, or today's cap): stop instead of asking again and again
        if answer.is_none() {
            return scored;
        }
    }
    scored
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(project_id: &str, version_id: &str) -> PackMod {
        PackMod {
            project_id: project_id.into(), slug: project_id.into(), title: project_id.into(), icon_url: None, version_id: version_id.into(), version_number: "1".into(),
            file_name: format!("{project_id}.jar"), url: String::new(), sha1: String::new(), sha512: String::new(), size: 0,
            client_side: crate::model::SideSupport::Required, server_side: crate::model::SideSupport::Required, required_by: None,
        }
    }

    #[test]
    fn a_score_is_redone_only_when_the_theme_the_build_or_her_rating_changes() {
        let rating = |strength: i64| Rating { project_id: "vinery".into(), title: String::new(), word: "cozy".into(), strength, who: "Bri".into(), pack_id: None, valid_from: "later".into() };
        let before = inputs("cozy adventure", &entry("vinery", "v1"), &[rating(8)], None);
        assert_eq!(before, inputs("cozy adventure", &entry("vinery", "v1"), &[rating(8), Rating { project_id: "other".into(), ..rating(1) }], None), "another mod's rating changes nothing");
        assert_ne!(before, inputs("hardcore survival", &entry("vinery", "v1"), &[rating(8)], None));
        assert_ne!(before, inputs("cozy adventure", &entry("vinery", "v2"), &[rating(8)], None));
        assert_ne!(before, inputs("cozy adventure", &entry("vinery", "v1"), &[rating(3)], None));
    }

    #[test]
    fn only_scores_for_mods_asked_about_and_in_range_are_kept() {
        let answer = json!({ "fits": [{ "id": "vinery", "score": 9, "reason": "wine is the cozy half" }, { "id": "vinery-typo", "score": 9 }, { "id": "c2me", "score": 11 }, { "id": "c2me", "score": "5" }] });
        let fits = checked_fits(&answer, &["vinery", "c2me"]);
        assert_eq!(fits.len(), 1);
        assert_eq!(fits["vinery"], Fit { score: 9, reason: "wine is the cozy half".into() });
    }

    #[test]
    fn a_stored_score_is_found_under_its_inputs() {
        let database = Database::in_memory();
        put(&database, "aged", 52, &entry("vinery", "v1"), "abc", &Fit { score: 9, reason: "wine".into() }, "deepseek-flash");
        assert_eq!(get(&database, "aged", "vinery", "abc").map(|fit| fit.score), Some(9));
        assert!(get(&database, "aged", "vinery", "abd").is_none());
    }
}
