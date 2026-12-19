//! "people who play with these also add this" (piece 7 of the 12-18 plan):
//! suggestions grounded in real modpacks rather than the model's memory.
//!
//! Modrinth lists thousands of modpacks per Minecraft version and loader, and
//! each modpack build names the mods it embeds (`dependencies` of type
//! embedded, read 12-19: Fabulously Optimized 5.4.1 lists 51). the most
//! downloaded `MODPACKS_READ` of them are read once and kept for
//! `REFRESH_DAYS`; a pack's suggestions are the mods that appear in the
//! modpacks most like it, weighted by how much of each modpack it shares.

use std::collections::{HashMap, HashSet};

use futures_util::{stream, StreamExt};
use rusqlite::params;
use serde::Serialize;
use serde_json::Value;

use crate::db::Database;
use crate::model::{now, Lockfile};
use crate::state::AppState;

pub const TABLES: &str = "
CREATE TABLE IF NOT EXISTS used_together (
    game_version TEXT NOT NULL,
    loader TEXT NOT NULL,
    modpack_id TEXT NOT NULL,
    modpack_title TEXT NOT NULL,
    downloads INTEGER NOT NULL,
    project_ids TEXT NOT NULL,
    fetched_at TEXT NOT NULL,
    PRIMARY KEY (game_version, loader, modpack_id)
);
";

pub const MODPACKS_READ: usize = 200;
const REFRESH_DAYS: i64 = 7;
const PARALLEL_REQUESTS: usize = 12;

#[derive(Clone, Debug, PartialEq)]
pub struct Modpack {
    pub id: String,
    pub title: String,
    pub project_ids: HashSet<String>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Suggestion {
    pub project_id: String,
    /// how many of the modpacks that share mods with this pack include it
    pub in_modpacks: usize,
    /// the share-weighted score suggestions are ordered by
    pub score: f64,
    /// a few of those modpacks, by name
    pub seen_in: Vec<String>,
}

pub fn stored(database: &Database, game_version: &str, loader: &str) -> Vec<Modpack> {
    database
        .with(|c| {
            let mut statement = c.prepare("SELECT modpack_id, modpack_title, project_ids FROM used_together WHERE game_version = ?1 AND loader = ?2 ORDER BY downloads DESC")?;
            let rows = statement.query_map(params![game_version, loader], |row| {
                let ids: String = row.get(2)?;
                Ok(Modpack { id: row.get(0)?, title: row.get(1)?, project_ids: serde_json::from_str(&ids).unwrap_or_default() })
            })?;
            rows.collect()
        })
        .unwrap_or_default()
}

fn is_fresh(database: &Database, game_version: &str, loader: &str) -> bool {
    let newest: Option<String> = database
        .with(|c| c.query_row("SELECT MAX(fetched_at) FROM used_together WHERE game_version = ?1 AND loader = ?2", params![game_version, loader], |row| row.get(0)))
        .ok()
        .flatten();
    newest
        .and_then(|stamp| chrono::DateTime::parse_from_rfc3339(&stamp).ok())
        .is_some_and(|stamp| chrono::Utc::now().signed_duration_since(stamp).num_days() < REFRESH_DAYS)
}

/// the embedded mods of a modpack's newest build for this version and loader
async fn modpack_mods(state: &AppState, modpack_id: &str, game_version: &str, loader: &str) -> Option<HashSet<String>> {
    let path = format!("/project/{modpack_id}/version?game_versions=%5B%22{game_version}%22%5D&loaders=%5B%22{loader}%22%5D");
    let versions = state.modrinth.get_json(&path).await.ok()?;
    let newest = versions.as_array()?.first()?;
    let ids: HashSet<String> = newest["dependencies"].as_array()?.iter().filter_map(|dependency| dependency["project_id"].as_str().map(String::from)).collect();
    (!ids.is_empty()).then_some(ids)
}

/// read the most downloaded modpacks for a version and loader, unless they were read this week
pub async fn refresh(state: &AppState, game_version: &str, loader: &str) -> anyhow::Result<usize> {
    if is_fresh(&state.database, game_version, loader) {
        return Ok(0);
    }
    let mut hits: Vec<Value> = Vec::new();
    for offset in (0..MODPACKS_READ).step_by(100) {
        let facets = format!("%5B%5B%22project_type%3Amodpack%22%5D%2C%5B%22versions%3A{game_version}%22%5D%2C%5B%22categories%3A{loader}%22%5D%5D");
        let page = state.modrinth.get_json(&format!("/search?facets={facets}&index=downloads&limit=100&offset={offset}")).await?;
        hits.extend(page["hits"].as_array().cloned().unwrap_or_default());
    }
    let read: Vec<(Value, Option<HashSet<String>>)> = stream::iter(hits.into_iter().take(MODPACKS_READ))
        .map(|hit| async move {
            let id = hit["project_id"].as_str().unwrap_or("").to_string();
            let mods = modpack_mods(state, &id, game_version, loader).await;
            (hit, mods)
        })
        .buffer_unordered(PARALLEL_REQUESTS)
        .collect()
        .await;
    let stamp = now();
    let written = read.iter().filter(|(_, mods)| mods.is_some()).count();
    state.database.with(|c| {
        let found = read.iter().filter_map(|(hit, mods)| mods.as_ref().map(|mods| (hit, mods)));
        for (hit, mods) in found {
            c.execute(
                "INSERT OR REPLACE INTO used_together (game_version, loader, modpack_id, modpack_title, downloads, project_ids, fetched_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![game_version, loader, hit["project_id"].as_str().unwrap_or(""), hit["title"].as_str().unwrap_or(""), hit["downloads"].as_i64().unwrap_or(0), serde_json::to_string(mods).expect("ids serialize"), stamp],
            )?;
        }
        Ok(())
    })?;
    Ok(written)
}

/// mods in the modpacks most like this pack's mods that it does not have, best first. a modpack counts in
/// proportion to how much of it this pack already shares, so a 300-mod kitchen sink sharing 20 says less than a
/// 60-mod pack sharing 20
pub fn suggestions(pack_mods: &HashSet<String>, modpacks: &[Modpack], limit: usize) -> Vec<Suggestion> {
    let mut found: HashMap<String, Suggestion> = HashMap::new();
    let alike = modpacks.iter().filter(|modpack| modpack.project_ids.intersection(pack_mods).count() >= 3);
    for modpack in alike {
        let shared = modpack.project_ids.intersection(pack_mods).count() as f64;
        let weight = shared / modpack.project_ids.len() as f64;
        for candidate in modpack.project_ids.difference(pack_mods) {
            let entry = found.entry(candidate.clone()).or_insert_with(|| Suggestion { project_id: candidate.clone(), in_modpacks: 0, score: 0.0, seen_in: vec![] });
            entry.in_modpacks += 1;
            entry.score += weight;
            if entry.seen_in.len() < 3 {
                entry.seen_in.push(modpack.title.clone());
            }
        }
    }
    let mut ranked: Vec<Suggestion> = found.into_values().filter(|suggestion| suggestion.in_modpacks >= 2).collect();
    ranked.sort_by(|a, b| b.score.total_cmp(&a.score).then(a.project_id.cmp(&b.project_id)));
    ranked.truncate(limit);
    ranked
}

/// suggestions for a lockfile, reading the modpacks first when they are not fresh
pub async fn for_lockfile(state: &AppState, lockfile: &Lockfile, limit: usize) -> anyhow::Result<(Vec<Suggestion>, usize)> {
    let loader = lockfile.loader.modrinth_name();
    refresh(state, &lockfile.game_version, loader).await?;
    let modpacks = stored(&state.database, &lockfile.game_version, loader);
    let mods: HashSet<String> = lockfile.mods.iter().map(|entry| entry.project_id.clone()).collect();
    Ok((suggestions(&mods, &modpacks, limit), modpacks.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn modpack(id: &str, mods: &[&str]) -> Modpack {
        Modpack { id: id.into(), title: id.into(), project_ids: mods.iter().map(|id| id.to_string()).collect() }
    }

    #[test]
    fn a_mod_in_the_modpacks_most_like_this_one_comes_first() {
        let mine: HashSet<String> = ["vinery", "farm", "furniture", "candle"].iter().map(|id| id.to_string()).collect();
        let modpacks = vec![
            modpack("cozy-a", &["vinery", "farm", "furniture", "bakery"]),
            modpack("cozy-b", &["vinery", "farm", "candle", "bakery", "meadow"]),
            modpack("kitchen-sink", &["vinery", "farm", "furniture", "create", "meadow", "a", "b", "c", "d", "e", "f", "g"]),
            modpack("tech", &["create", "ae2", "mekanism"]),
        ];
        let found = suggestions(&mine, &modpacks, 10);
        assert_eq!(found[0].project_id, "bakery", "{found:?}");
        assert_eq!(found[0].in_modpacks, 2);
        assert!(found.iter().any(|suggestion| suggestion.project_id == "meadow"));
        assert!(!found.iter().any(|suggestion| suggestion.project_id == "ae2"), "a modpack sharing nothing says nothing");
        assert!(!found.iter().any(|suggestion| suggestion.project_id == "a"), "one modpack alone is not a pattern");
    }
}
