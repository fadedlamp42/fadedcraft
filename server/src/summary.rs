//! what a pack changes, by topic, in plain words: health and survival, mobs,
//! the world, items, tech, magic, building, the interface, performance.
//!
//! this is the version that needs no ai: topics come from each mod's modrinth
//! categories and its own one-line summary. mods whose summary talks about
//! health, hunger, thirst or temperature are also called out as changing the
//! rules for players, because those apply to everyone at once (the
//! three-hearts mod that broke Aged is exactly that kind). Fade, when the ai is
//! on, can explain a summary further; this answer is what he reads.

use axum::extract::{Path, State};
use axum::routing::get;
use axum::{Json, Router};
use regex::Regex;
use serde::Serialize;

use crate::error::{AppError, AppResult};
use crate::model::Lockfile;
use crate::modrinth::Project;
use crate::state::AppState;

pub struct Topic {
    pub key: &'static str,
    pub title: &'static str,
    /// modrinth categories that put a mod here; the first topic that matches wins
    pub categories: &'static [&'static str],
}

pub const TOPICS: &[Topic] = &[
    Topic { key: "survival", title: "Health, hunger and survival", categories: &["food", "game-mechanics"] },
    Topic { key: "mobs", title: "Creatures", categories: &["mobs"] },
    Topic { key: "world", title: "The world and exploring", categories: &["worldgen", "adventure"] },
    Topic { key: "items", title: "Items, tools and weapons", categories: &["equipment"] },
    Topic { key: "tech", title: "Tech and machines", categories: &["technology", "transportation"] },
    Topic { key: "magic", title: "Magic", categories: &["magic"] },
    Topic { key: "building", title: "Building and home", categories: &["decoration", "storage"] },
    Topic { key: "interface", title: "Inventory and interface", categories: &["utility", "management", "social", "economy", "minigame"] },
    Topic { key: "performance", title: "Performance", categories: &["optimization"] },
    Topic { key: "behind", title: "Behind the scenes (libraries other mods need)", categories: &["library"] },
];

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct SummaryMod {
    pub project_id: String,
    pub title: String,
    pub summary: String,
    pub icon_url: Option<String>,
    /// pulled in because another mod needs it
    pub required_by: Option<String>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct SummaryTopic {
    pub key: String,
    pub title: String,
    pub mods: Vec<SummaryMod>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Summary {
    /// mods that change health, hunger, thirst, temperature or difficulty for every player
    pub rule_changers: Vec<SummaryMod>,
    pub topics: Vec<SummaryTopic>,
}

fn rules_pattern() -> Regex {
    Regex::new(r"(?i)\b(hearts?|max(imum)? health|health|hunger|thirst|temperature|stamina|hardcore|permadeath|difficulty|damage taken)\b").expect("pattern")
}

/// group a lockfile's mods by topic using their modrinth projects
pub fn summarize(lockfile: &Lockfile, projects: &[Project]) -> Summary {
    let rules = rules_pattern();
    let mut topics: Vec<SummaryTopic> = TOPICS.iter().map(|topic| SummaryTopic { key: topic.key.into(), title: topic.title.into(), mods: vec![] }).collect();
    topics.push(SummaryTopic { key: "other".into(), title: "Everything else".into(), mods: vec![] });
    let mut rule_changers = Vec::new();
    for chosen in &lockfile.mods {
        let project = projects.iter().find(|project| project.id == chosen.project_id);
        let entry = SummaryMod {
            project_id: chosen.project_id.clone(),
            title: chosen.title.clone(),
            summary: project.map(|project| project.description.clone()).unwrap_or_default(),
            icon_url: chosen.icon_url.clone(),
            required_by: chosen.required_by.clone(),
        };
        let categories: &[String] = project.map(|project| project.categories.as_slice()).unwrap_or(&[]);
        let index = TOPICS
            .iter()
            .position(|topic| topic.categories.iter().any(|category| categories.iter().any(|found| found == category)))
            .unwrap_or(TOPICS.len());
        if index != TOPICS.len() - 1 && rules.is_match(&entry.summary) {
            rule_changers.push(entry.clone());
        }
        topics[index].mods.push(entry);
    }
    topics.retain(|topic| !topic.mods.is_empty());
    Summary { rule_changers, topics }
}

pub fn routes() -> Router<AppState> {
    Router::new().route("/api/packs/{id}/revisions/{number}/summary", get(revision_summary))
}

async fn revision_summary(State(state): State<AppState>, Path((id, number)): Path<(String, i64)>) -> AppResult<Json<Summary>> {
    let revision = state.database.revision(&id, number)?.ok_or_else(|| AppError::NotFound(format!("no revision r{number}")))?;
    let ids: Vec<String> = revision.lockfile.mods.iter().map(|chosen| chosen.project_id.clone()).collect();
    let projects = if ids.is_empty() { vec![] } else { state.modrinth.projects(&ids).await? };
    Ok(Json(summarize(&revision.lockfile, &projects)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Loader, PackMod, SideSupport};

    fn chosen(id: &str, title: &str) -> PackMod {
        PackMod {
            project_id: id.into(),
            slug: id.into(),
            title: title.into(),
            icon_url: None,
            version_id: "v".into(),
            version_number: "1".into(),
            file_name: format!("{id}.jar"),
            url: String::new(),
            sha1: String::new(),
            sha512: String::new(),
            size: 1,
            client_side: SideSupport::Required,
            server_side: SideSupport::Required,
            required_by: None,
        }
    }

    fn project(id: &str, description: &str, categories: &[&str]) -> Project {
        serde_json::from_value(serde_json::json!({
            "id": id, "slug": id, "title": id, "description": description, "icon_url": null,
            "client_side": "required", "server_side": "required", "project_type": "mod",
            "categories": categories,
        }))
        .unwrap()
    }

    #[test]
    fn mods_land_in_their_topic_and_rule_changers_are_called_out() {
        let lockfile = Lockfile {
            game_version: "1.20.1".into(),
            loader: Loader::Fabric,
            loader_version: None,
            mods: vec![chosen("tan", "Tough As Nails"), chosen("ice", "Ice and Fire"), chosen("sodium", "Sodium"), chosen("balm", "Balm"), chosen("odd", "Odd")],
            extra_files: vec![],
        };
        let projects = vec![
            project("tan", "Adds thirst and temperature to survival", &["game-mechanics"]),
            project("ice", "Dragons and other mythical creatures", &["mobs", "adventure"]),
            project("sodium", "A modern rendering engine", &["optimization"]),
            project("balm", "Abstraction layer; reduces the damage taken by porting", &["library"]),
        ];
        let summary = summarize(&lockfile, &projects);
        let titles: Vec<(&str, Vec<&str>)> = summary.topics.iter().map(|topic| (topic.key.as_str(), topic.mods.iter().map(|m| m.title.as_str()).collect())).collect();
        assert_eq!(
            titles,
            vec![("survival", vec!["Tough As Nails"]), ("mobs", vec!["Ice and Fire"]), ("performance", vec!["Sodium"]), ("behind", vec!["Balm"]), ("other", vec!["Odd"])]
        );
        let rule_titles: Vec<&str> = summary.rule_changers.iter().map(|m| m.title.as_str()).collect();
        assert_eq!(rule_titles, vec!["Tough As Nails"], "a library mentioning damage is not a rule change");
    }
}
