//! a report for every mod build: what it adds in plain words, which game
//! mechanics it changes, where it runs, and what to watch out for (piece 5 of
//! the 12-18 plan: "I don't know what this does").
//!
//! a report is one small-model call over the jar's mechanical evidence
//! (`jar_evidence`) and its Modrinth page, stored per build (`version_id`), so
//! each build is read once, for every pack that pins it. the background worker
//! (`insights_worker`) fills them for every pack's newest revision.
//!
//! the overlap check is what this all started from: Fabric Seasons changes
//! biome temperatures and EnvironmentZ hurts players from biome temperature,
//! both boot, both join, and in fall they froze her in a jungle (12-16). two
//! mods that change the same rule for players get a warning, but only when the
//! jar's own evidence backs what the model read, and never for a mod and its
//! own add-on (SeasonHud shows Fabric Seasons' season; it is not a rival).

use std::collections::{BTreeMap, HashMap};

use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::db::Database;
use crate::jar_evidence::{Evidence, MECHANICS};
use crate::model::{now, Lockfile, PackMod};
use crate::state::AppState;

pub const TABLES: &str = "
CREATE TABLE IF NOT EXISTS mod_reports (
    version_id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL,
    title TEXT NOT NULL,
    evidence TEXT NOT NULL,
    report TEXT,
    model TEXT,
    error TEXT,
    created_at TEXT NOT NULL
);
";

/// the mechanics where two mods fight over one value for every player. spawning and weather are left out: on Aged
/// r51 (12-19) they listed every mod that adds a creature or a storm event (six "spawning" rivals, a thunder sound
/// mod among the weather ones), which is adding, not fighting
pub const RULE_MECHANICS: &[&str] = &["temperature", "thirst", "hunger", "health", "seasons", "sleep", "stamina", "time"];

/// one mechanic the model says a mod touches, and how
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Claim {
    pub mechanic: String,
    /// "changes" (it alters the rule) or "shows" (it only displays or reads it: a hud, a tooltip)
    pub kind: String,
    pub how: String,
}

/// what the small model read from the evidence
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Report {
    /// what it is, one or two plain sentences
    pub summary: String,
    /// what it adds, short lines
    #[serde(default)]
    pub adds: Vec<String>,
    #[serde(default)]
    pub mechanics: Vec<Claim>,
    /// both, server or client
    #[serde(default)]
    pub runs_on: String,
    /// foot-guns: what surprises players or breaks worlds
    #[serde(default)]
    pub watch_out: Vec<String>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Stored {
    pub version_id: String,
    pub project_id: String,
    pub title: String,
    pub evidence: Evidence,
    pub report: Option<Report>,
    pub model: Option<String>,
    pub error: Option<String>,
    pub created_at: String,
}

/// a mod_reports row as sqlite gives it back
type Row = (String, String, String, String, Option<String>, Option<String>, Option<String>, String);

pub fn get(database: &Database, version_id: &str) -> Option<Stored> {
    let row: Option<Row> = database
        .with(|c| {
            c.query_row(
                "SELECT version_id, project_id, title, evidence, report, model, error, created_at FROM mod_reports WHERE version_id = ?1",
                params![version_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?, row.get(6)?, row.get(7)?)),
            )
            .optional()
        })
        .ok()
        .flatten();
    let (version_id, project_id, title, evidence, report, model, error, created_at) = row?;
    Some(Stored {
        version_id,
        project_id,
        title,
        evidence: serde_json::from_str(&evidence).unwrap_or_default(),
        report: report.and_then(|text| serde_json::from_str(&text).ok()),
        model,
        error,
        created_at,
    })
}

fn put(database: &Database, stored: &Stored) {
    let _ = database.with(|c| {
        c.execute(
            "INSERT INTO mod_reports (version_id, project_id, title, evidence, report, model, error, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(version_id) DO UPDATE SET evidence = excluded.evidence, report = excluded.report, model = excluded.model, error = excluded.error, created_at = excluded.created_at",
            params![
                stored.version_id,
                stored.project_id,
                stored.title,
                serde_json::to_string(&stored.evidence).expect("evidence serializes"),
                stored.report.as_ref().map(|report| serde_json::to_string(report).expect("report serializes")),
                stored.model,
                stored.error,
                stored.created_at
            ],
        )
    });
}

/// the reports a lockfile's builds have, by project id
pub fn for_lockfile(database: &Database, lockfile: &Lockfile) -> HashMap<String, Stored> {
    lockfile.mods.iter().filter_map(|entry| get(database, &entry.version_id).map(|stored| (entry.project_id.clone(), stored))).collect()
}

/// the first json object in a model's answer (it sometimes wraps it in a code fence)
pub fn first_json_object(text: &str) -> Option<Value> {
    let start = text.find('{')?;
    let end = text.rfind('}')?;
    serde_json::from_str(text.get(start..=end)?).ok()
}

/// a report the model wrote, kept to the shape and vocabulary the app relies on
pub fn checked_report(answer: &Value) -> Option<Report> {
    let mut report: Report = serde_json::from_value(answer.clone()).ok()?;
    let known: Vec<&str> = MECHANICS.iter().map(|(name, _)| *name).chain(["worldgen"]).collect();
    report.mechanics.retain(|claim| known.contains(&claim.mechanic.as_str()) && (claim.kind == "changes" || claim.kind == "shows"));
    report.summary = report.summary.chars().take(400).collect();
    report.adds.truncate(8);
    report.watch_out.truncate(4);
    (!report.summary.trim().is_empty()).then_some(report)
}

const INSTRUCTIONS: &str = "You read a Minecraft mod for a player who wants to know what it does. You get its Modrinth page and what its jar contains \
(item and block names, data files, which parts of Minecraft it patches, and how often its code names each game mechanic). Answer with one json object only:\n\
{\"summary\": \"what it is, one or two plain sentences, no marketing\", \"adds\": [\"short lines: what a player gets\"], \
\"mechanics\": [{\"mechanic\": \"one of: temperature, thirst, hunger, health, seasons, sleep, stamina, time, weather, spawning, damage, worldgen\", \
\"kind\": \"changes or shows\", \"how\": \"one short line\"}], \"runs_on\": \"both, server or client\", \"watch_out\": [\"what surprises players or breaks worlds, only if real\"]}\n\
A mechanic is listed only when this mod itself changes that rule for players (kind changes) or only displays it (kind shows: a hud, a tooltip). \
A library, or code that merely reads a value, lists nothing. Say only what the page or the jar shows; never guess.";

/// what the model is given for one build
fn prompt(entry: &PackMod, page: &Value, evidence: &Evidence) -> Vec<Value> {
    let body: String = page["body"].as_str().unwrap_or("").chars().take(2500).collect();
    let mechanics: Vec<String> = evidence.mechanics.iter().map(|found| format!("{}: named in {} classes, mentioned in {}, patches {:?}", found.mechanic, found.named, found.mentioned, found.patches)).collect();
    let facts = json!({
        "title": entry.title, "modrinth_summary": page["description"], "modrinth_categories": page["categories"],
        "modrinth_sides": { "client": page["client_side"], "server": page["server_side"] }, "page": body,
        "jar": { "description": evidence.description, "environment": evidence.environment, "needs": evidence.depends, "goes_with": evidence.companions,
            "items": evidence.items, "blocks": evidence.blocks, "creatures": evidence.creatures, "names": evidence.names, "data_files": evidence.data,
            "classes": evidence.classes, "patches": evidence.patches.iter().take(40).collect::<Vec<_>>(), "mechanics": mechanics },
    });
    vec![json!({ "role": "system", "content": INSTRUCTIONS }), json!({ "role": "user", "content": facts.to_string() })]
}

/// the jar of one build, from the client check's sha1 cache (downloaded once)
pub async fn jar_bytes(state: &AppState, entry: &PackMod) -> anyhow::Result<Vec<u8>> {
    let cache = state.config.client_test_cache.join("files");
    std::fs::create_dir_all(&cache)?;
    let sha1 = (!entry.sha1.is_empty()).then_some(entry.sha1.as_str());
    let path = crate::client_stage::cached_download(&state.http, &cache, &entry.url, sha1).await?;
    Ok(tokio::fs::read(path).await?)
}

/// read one build and store its report; a build already read is returned as stored
pub async fn build(state: &AppState, entry: &PackMod) -> Stored {
    if let Some(stored) = get(&state.database, &entry.version_id).filter(|stored| stored.report.is_some()) {
        return stored;
    }
    let mut stored = Stored { version_id: entry.version_id.clone(), project_id: entry.project_id.clone(), title: entry.title.clone(), evidence: Evidence::default(), report: None, model: None, error: None, created_at: now() };
    match jar_bytes(state, entry).await {
        Ok(bytes) => stored.evidence = tokio::task::spawn_blocking(move || crate::jar_evidence::read(&bytes)).await.unwrap_or_default(),
        Err(error) => stored.error = Some(format!("could not download the jar: {error:#}")),
    }
    let page = state.modrinth.project_page(&entry.project_id).await.unwrap_or(Value::Null);
    let answer = crate::fade::small_completion(state, "app-mod-reports", "report", &prompt(entry, &page, &stored.evidence), 700).await;
    match answer.as_deref().and_then(first_json_object).as_ref().and_then(checked_report) {
        Some(report) => {
            stored.report = Some(report);
            stored.model = Some(state.config.ai_small_model.clone());
        }
        None => stored.error = stored.error.clone().or(Some(if answer.is_some() { "the model's answer was not a report".into() } else { "the model was not reached (ai off, or today's cap)".into() })),
    }
    put(&state.database, &stored);
    stored
}

/// two or more mods changing one rule for players
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Overlap {
    pub mechanic: String,
    /// "Fabric Seasons: changes biome temperatures by season"
    pub mods: Vec<String>,
    pub project_ids: Vec<String>,
}

/// a claim the overlap check believes: the mod changes a rule for players, and its jar backs that
fn believed<'a>(stored: &'a Stored) -> impl Iterator<Item = &'a Claim> + 'a {
    stored.report.iter().flat_map(|report| report.mechanics.iter()).filter(move |claim| {
        claim.kind == "changes" && RULE_MECHANICS.contains(&claim.mechanic.as_str()) && crate::jar_evidence::for_mechanic(&stored.evidence, &claim.mechanic).is_some_and(|found| found.backs_a_claim())
    })
}

/// whether `one` is built on `other` (needs it, or says it goes with it): an add-on is not a rival
fn is_add_on_of(one: &Stored, other: &Stored) -> bool {
    let wants = one.evidence.depends.iter().chain(&one.evidence.companions);
    wants.into_iter().any(|wanted| other.evidence.mod_ids.contains(wanted))
}

/// which mods change the same rule: a claim of "changes" that the jar's evidence backs, minus a mod's own add-ons
pub fn overlaps(mods: &[(String, String, Stored)]) -> Vec<Overlap> {
    let mut by_mechanic: BTreeMap<String, Vec<(&String, &String, &Stored, String)>> = BTreeMap::new();
    for (project_id, title, stored) in mods {
        for claim in believed(stored) {
            by_mechanic.entry(claim.mechanic.clone()).or_default().push((project_id, title, stored, claim.how.clone()));
        }
    }
    by_mechanic
        .into_iter()
        .filter_map(|(mechanic, claims)| {
            let rivals: Vec<&(&String, &String, &Stored, String)> =
                claims.iter().filter(|(id, _, stored, _)| !claims.iter().any(|(other_id, _, other, _)| other_id != id && is_add_on_of(stored, other))).collect();
            (rivals.len() >= 2).then(|| Overlap {
                mechanic,
                mods: rivals.iter().map(|(_, title, _, how)| format!("{title}: {how}")).collect(),
                project_ids: rivals.iter().map(|(id, _, _, _)| id.to_string()).collect(),
            })
        })
        .collect()
}

/// the overlaps in a lockfile from the reports there are, and how many of its mods have none yet
pub fn overlaps_in(database: &Database, lockfile: &Lockfile) -> (Vec<Overlap>, usize) {
    let reports = for_lockfile(database, lockfile);
    let read: Vec<(String, String, Stored)> = lockfile
        .mods
        .iter()
        .filter(|entry| !entry.file_name.ends_with(".disabled"))
        .filter_map(|entry| reports.get(&entry.project_id).map(|stored| (entry.project_id.clone(), entry.title.clone(), stored.clone())))
        .collect();
    let unread = lockfile.mods.iter().filter(|entry| reports.get(&entry.project_id).is_none_or(|stored| stored.report.is_none())).count();
    (overlaps(&read), unread)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jar_evidence::MechanicEvidence;

    fn stored(mod_id: &str, depends: &[&str], claims: &[(&str, &str)], evidence: &[(&str, usize, usize)]) -> Stored {
        Stored {
            version_id: format!("v-{mod_id}"),
            project_id: mod_id.into(),
            title: mod_id.into(),
            evidence: Evidence {
                mod_ids: vec![mod_id.into()],
                depends: depends.iter().map(|id| id.to_string()).collect(),
                mechanics: evidence.iter().map(|(mechanic, named, mentioned)| MechanicEvidence { mechanic: mechanic.to_string(), named: *named, mentioned: *mentioned, patches: vec![] }).collect(),
                ..Default::default()
            },
            report: Some(Report {
                summary: "x".into(),
                mechanics: claims.iter().map(|(mechanic, kind)| Claim { mechanic: mechanic.to_string(), kind: kind.to_string(), how: format!("{kind} {mechanic}") }).collect(),
                ..Default::default()
            }),
            model: None,
            error: None,
            created_at: String::new(),
        }
    }

    #[test]
    fn aged_r51_warns_that_seasons_and_environmentz_both_change_temperature() {
        // the numbers jar_evidence measured on Aged r51's real jars (12-19)
        let mods = vec![
            ("TggYmc6t".to_string(), "EnvironmentZ".to_string(), stored("environmentz", &[], &[("temperature", "changes"), ("thirst", "changes")], &[("temperature", 8, 20), ("thirst", 0, 2)])),
            ("KJe6y9Eu".to_string(), "Fabric Seasons".to_string(), stored("seasons", &[], &[("seasons", "changes"), ("temperature", "changes")], &[("seasons", 55, 55), ("temperature", 0, 8)])),
            ("iDiIfZLX".to_string(), "SeasonHud".to_string(), stored("seasonhud", &["seasons"], &[("seasons", "changes")], &[("seasons", 86, 86)])),
            ("lithium".to_string(), "Lithium".to_string(), stored("lithium", &[], &[("temperature", "changes")], &[("temperature", 0, 1)])),
            ("appleskin".to_string(), "AppleSkin".to_string(), stored("appleskin", &[], &[("hunger", "shows")], &[("hunger", 0, 11)])),
        ];
        let found = overlaps(&mods);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].mechanic, "temperature");
        assert_eq!(found[0].project_ids, ["TggYmc6t", "KJe6y9Eu"], "Lithium's one mention does not back the model's guess");
        assert!(found[0].mods[1].starts_with("Fabric Seasons: "));
        // seasons: SeasonHud is Fabric Seasons' add-on, so one mod changes seasons and nothing warns
        assert!(!found.iter().any(|overlap| overlap.mechanic == "seasons"));
        // two mods adding storm events or creatures are not fighting over a rule
        let adders = vec![
            ("a".to_string(), "AdventureZ".to_string(), stored("adventurez", &[], &[("spawning", "changes"), ("weather", "changes")], &[("spawning", 3, 9), ("weather", 1, 4)])),
            ("g".to_string(), "The Graveyard".to_string(), stored("graveyard", &[], &[("spawning", "changes"), ("weather", "changes")], &[("spawning", 2, 6), ("weather", 1, 2)])),
        ];
        assert!(overlaps(&adders).is_empty());
    }

    #[test]
    fn a_report_keeps_to_the_vocabulary_and_a_fenced_answer_is_read() {
        let text = "```json\n{\"summary\": \"Seasons that change crops and temperatures.\", \"mechanics\": [{\"mechanic\": \"temperature\", \"kind\": \"changes\", \"how\": \"by season\"}, {\"mechanic\": \"vibes\", \"kind\": \"changes\", \"how\": \"?\"}, {\"mechanic\": \"weather\", \"kind\": \"maybe\", \"how\": \"?\"}]}\n```";
        let report = checked_report(&first_json_object(text).unwrap()).unwrap();
        assert_eq!(report.mechanics.len(), 1);
        assert!(checked_report(&json!({ "summary": " " })).is_none(), "a report says what the mod is");
    }

    #[test]
    fn a_report_is_stored_per_build() {
        let database = Database::in_memory();
        let report = stored("vinery", &[], &[], &[]);
        put(&database, &report);
        assert_eq!(get(&database, "v-vinery").unwrap().report, report.report);
        assert!(get(&database, "v-other").is_none());
    }
}
