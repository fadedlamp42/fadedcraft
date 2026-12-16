//! Fade reads about mods the way a person reads Modrinth:
//!
//! - `get_mod_page`: a mod's whole page (its description, in pages of 8,000
//!   characters), links (wiki, source, issues, discord), sides, downloads, when
//!   it was updated, its builds for a pack's version and loader, and the
//!   changelog of the build the pack pins
//! - `search_pack_mods`: a word or phrase through every mod in a pack: title,
//!   summary, categories and full page text, with the passage that matched.
//!   "which mod adds thirst / changes health / chops trees" in one call
//! - `pack_history`: every revision with when, why, and which mods it added
//!   and removed. "this started recently" points at what was added recently:
//!   Aged's treasure barrels while mining came from Mine Treasure, added in r11,
//!   while a search for "chest" pointed at Lootr instead
//!
//! pages come through the same cached Modrinth client as the rest of the app.

use serde::Deserialize;
use serde_json::{json, Value};

use crate::fade_tools::Outcome;
use crate::state::AppState;

const PAGE_CHARACTERS: usize = 8000;
const MAX_MATCHES: usize = 30;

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
        tool("get_mod_page", "A mod's whole Modrinth page: its full description (in pages of 8,000 characters; ask for page 2 and on), links to its wiki, source, issues and discord, which sides it runs on, downloads, when it was updated, and, with pack_id, its builds for that pack's version and loader plus the changelog of the build the pack uses.",
            json!({ "project": text("modrinth project id or slug; with pack_id, also a mod in that pack by its title or the id a log uses (\"Small Ships\", \"smallships\")"), "pack_id": text("optional pack id, for the builds and changelog that matter to it"), "page": { "type": "integer", "description": "which 8,000-character page of the description, 1 when left out" } }), &["project"]),
        tool("search_pack_mods", "Search every mod in a pack for a word or phrase (case-insensitive) through their titles, summaries, categories and full Modrinth pages, with the passage that matched. Use it to find which mod does something: thirst, health, tree chopping, item magnets, a block or item name.",
            json!({ "pack_id": text("pack id"), "phrase": text("what to look for"), "revision": { "type": "integer", "description": "optional revision; the newest when left out" } }), &["pack_id", "phrase"]),
        tool("pack_history", "A pack's revisions, newest first: number, date, message, and the mods each one added and removed. When something started happening recently, the mods added around then are the first suspects.",
            json!({ "pack_id": text("pack id"), "limit": { "type": "integer", "description": "how many revisions, newest first (default 20)" } }), &["pack_id"]),
    ]
}

pub fn handles(name: &str) -> bool {
    matches!(name, "get_mod_page" | "search_pack_mods" | "pack_history")
}

#[derive(Deserialize)]
struct PageArgs {
    project: String,
    pack_id: Option<String>,
    page: Option<usize>,
}

#[derive(Deserialize)]
struct HistoryArgs {
    pack_id: String,
    limit: Option<usize>,
}

/// titles a later lockfile added and removed compared with an earlier one
pub fn added_and_removed(earlier: &crate::model::Lockfile, later: &crate::model::Lockfile) -> (Vec<String>, Vec<String>) {
    let ids = |lockfile: &crate::model::Lockfile| lockfile.mods.iter().map(|entry| entry.project_id.clone()).collect::<std::collections::HashSet<_>>();
    let (before, after) = (ids(earlier), ids(later));
    let mut added: Vec<String> = later.mods.iter().filter(|entry| !before.contains(&entry.project_id)).map(|entry| entry.title.clone()).collect();
    let mut removed: Vec<String> = earlier.mods.iter().filter(|entry| !after.contains(&entry.project_id)).map(|entry| entry.title.clone()).collect();
    added.sort();
    removed.sort();
    (added, removed)
}

#[derive(Deserialize)]
struct SearchArgs {
    pack_id: String,
    phrase: String,
    revision: Option<i64>,
}

/// one page of a long text, by characters
pub fn page_of(text: &str, page: usize) -> (String, usize) {
    let characters: Vec<char> = text.chars().collect();
    let pages = characters.len().div_ceil(PAGE_CHARACTERS).max(1);
    let start = (page.max(1) - 1) * PAGE_CHARACTERS;
    (characters.iter().skip(start).take(PAGE_CHARACTERS).collect(), pages)
}

/// where `phrase` appears in a mod's page, and the passage around it
pub fn match_in(project: &Value, phrase: &str) -> Option<(&'static str, String)> {
    let needle = phrase.to_lowercase();
    let field = |key: &str| project[key].as_str().unwrap_or("");
    if field("title").to_lowercase().contains(&needle) {
        return Some(("title", field("description").to_string()));
    }
    if field("description").to_lowercase().contains(&needle) {
        return Some(("summary", field("description").to_string()));
    }
    let categories: Vec<&str> = project["categories"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    if categories.iter().any(|category| category.to_lowercase().contains(&needle)) {
        return Some(("category", categories.join(", ")));
    }
    let body = field("body");
    let lower = body.to_lowercase();
    let at = lower.find(&needle)?;
    // a passage around the match, on character boundaries
    let before: String = body[..at].chars().rev().take(140).collect::<Vec<_>>().into_iter().rev().collect();
    let after: String = body[at..].chars().take(needle.chars().count() + 160).collect();
    Some(("page", format!("...{}{}...", before, after).split_whitespace().collect::<Vec<_>>().join(" ")))
}

pub async fn run(state: &AppState, name: &str, arguments: &str) -> Outcome {
    let result: Result<Outcome, Outcome> = async {
        match name {
            "get_mod_page" => {
                let args: PageArgs = serde_json::from_str(arguments).map_err(|error| refused(format!("bad arguments: {error}")))?;
                // a mod in the pack may be asked for by what a log or a person calls it ("smallships", "Small Ships"); modrinth only
                // knows its slug and id, and three guesses at a slug used to cost three of his eight rounds (Aged, 12-15)
                let pack_lockfile = args.pack_id.as_deref().and_then(|pack_id| state.database.latest_revision(pack_id).ok().flatten()).map(|revision| revision.lockfile);
                let in_pack = crate::diagnose::find_mod(pack_lockfile.as_ref(), args.project.trim()).map(|entry| entry.project_id.clone());
                let wanted = in_pack.as_deref().unwrap_or(args.project.trim());
                let project = state.modrinth.project_page(wanted).await.map_err(|error| refused(format!("no such mod on Modrinth: {error}. search_pack_mods finds a mod in the pack by any word; search_mods searches Modrinth")))?;
                let (description, pages) = page_of(project["body"].as_str().unwrap_or(""), args.page.unwrap_or(1));
                let mut answer = json!({
                    "id": project["id"], "slug": project["slug"], "title": project["title"], "summary": project["description"],
                    "client_side": project["client_side"], "server_side": project["server_side"], "categories": project["categories"],
                    "downloads": project["downloads"], "followers": project["followers"], "updated": project["updated"], "license": project["license"]["id"],
                    "links": { "wiki": project["wiki_url"], "source": project["source_url"], "issues": project["issues_url"], "discord": project["discord_url"] },
                    "description": description, "description_page": format!("{} of {pages}", args.page.unwrap_or(1).max(1)),
                });
                if let Some(pack_id) = args.pack_id.as_deref() {
                    let revision = state.database.latest_revision(pack_id).ok().flatten().ok_or_else(|| refused(format!("no pack {pack_id}")))?;
                    let lockfile = &revision.lockfile;
                    let id = project["id"].as_str().unwrap_or("");
                    let builds = state.modrinth.compatible_versions(id, &lockfile.game_version, lockfile.loader.modrinth_name()).await.unwrap_or_default();
                    let pinned = lockfile.mods.iter().find(|entry| entry.project_id == id);
                    answer["builds_for_pack"] = json!(builds.iter().take(10).map(|build| json!({ "version": build.version_number, "type": build.version_type, "published": build.date_published })).collect::<Vec<_>>());
                    answer["in_pack"] = json!(pinned.map(|entry| json!({ "version": entry.version_number, "file": entry.file_name, "switched_off": entry.file_name.ends_with(".disabled") })));
                    if let Some(entry) = pinned {
                        if let Ok(version) = state.modrinth.get_json(&format!("/version/{}", entry.version_id)).await {
                            answer["changelog_of_pinned_build"] = json!(version["changelog"].as_str().unwrap_or("").chars().take(3000).collect::<String>());
                        }
                    }
                }
                Ok(said(answer))
            }
            "search_pack_mods" => {
                let args: SearchArgs = serde_json::from_str(arguments).map_err(|error| refused(format!("bad arguments: {error}")))?;
                if args.phrase.trim().len() < 3 {
                    return Err(refused("search for at least three characters"));
                }
                let revision = match args.revision {
                    Some(number) => state.database.revision(&args.pack_id, number).ok().flatten(),
                    None => state.database.latest_revision(&args.pack_id).ok().flatten(),
                }
                .ok_or_else(|| refused(format!("no pack {} (or no such revision)", args.pack_id)))?;
                let ids: Vec<String> = revision.lockfile.mods.iter().map(|entry| entry.project_id.clone()).collect();
                let mut projects: Vec<Value> = Vec::new();
                for chunk in ids.chunks(100) {
                    let query = serde_json::to_string(chunk).expect("ids serialize");
                    let encoded: String = query.bytes().map(|byte| if byte.is_ascii_alphanumeric() { (byte as char).to_string() } else { format!("%{byte:02X}") }).collect();
                    if let Ok(Value::Array(batch)) = state.modrinth.get_json(&format!("/projects?ids={encoded}")).await {
                        projects.extend(batch);
                    }
                }
                let phrase = args.phrase.trim();
                let matches: Vec<Value> = projects
                    .iter()
                    .filter_map(|project| {
                        let (place, passage) = match_in(project, phrase)?;
                        let entry = revision.lockfile.mods.iter().find(|entry| Some(entry.project_id.as_str()) == project["id"].as_str());
                        Some(json!({ "title": project["title"], "id": project["id"], "found_in": place, "passage": passage, "switched_off": entry.is_some_and(|entry| entry.file_name.ends_with(".disabled")) }))
                    })
                    .collect();
                let total = matches.len();
                Ok(said(json!({ "pack_revision": revision.number, "mods_searched": projects.len(), "matches": total, "mods": matches.into_iter().take(MAX_MATCHES).collect::<Vec<_>>() })))
            }
            "pack_history" => {
                let args: HistoryArgs = serde_json::from_str(arguments).map_err(|error| refused(format!("bad arguments: {error}")))?;
                let mut revisions = state.database.revisions(&args.pack_id).map_err(|error| refused(error.to_string()))?;
                if revisions.is_empty() {
                    return Err(refused(format!("no pack {}", args.pack_id)));
                }
                revisions.sort_by_key(|revision| revision.number);
                let rows: Vec<Value> = revisions
                    .iter()
                    .enumerate()
                    .map(|(index, revision)| {
                        let (added, removed) = match index {
                            0 => (vec![], vec![]),
                            _ => added_and_removed(&revisions[index - 1].lockfile, &revision.lockfile),
                        };
                        json!({ "revision": revision.number, "date": revision.created_at.get(..16), "message": revision.message, "added": added, "removed": removed })
                    })
                    .rev()
                    .take(args.limit.unwrap_or(20).clamp(1, 60))
                    .collect();
                let servers: Vec<Value> = state.database.list_servers().unwrap_or_default().into_iter().filter(|server| server.pack_id.as_deref() == Some(args.pack_id.as_str()) && !server.ephemeral).map(|server| json!({ "server": server.name, "on_revision": server.revision })).collect();
                Ok(said(json!({ "revisions": rows, "servers_on_this_pack": servers })))
            }
            other => Err(refused(format!("{other} is not a mod tool"))),
        }
    }
    .await;
    result.unwrap_or_else(|outcome| outcome)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_match_says_where_it_was_found_with_the_passage_around_it() {
        let treechop = json!({ "title": "HT's TreeChop", "description": "Chop down trees bit by bit", "categories": ["utility"],
            "body": "## Features\nTrees are chopped one log at a time. The tree falls when enough chops are made, and only then do the logs drop. Sneak to break a log normally." });
        let (place, passage) = match_in(&treechop, "logs drop").unwrap();
        assert_eq!(place, "page");
        assert!(passage.contains("only then do the logs drop. Sneak"), "{passage}");
        assert_eq!(match_in(&treechop, "treechop").unwrap().0, "title");
        assert_eq!(match_in(&treechop, "bit by bit").unwrap().0, "summary");
        assert_eq!(match_in(&treechop, "UTILITY").unwrap().0, "category");
        assert!(match_in(&treechop, "thirst").is_none());
    }

    #[test]
    fn history_says_what_each_revision_added_and_removed() {
        let mod_entry = |id: &str, title: &str| crate::model::PackMod {
            project_id: id.into(), slug: id.into(), title: title.into(), icon_url: None, version_id: format!("v-{id}"), version_number: "1".into(),
            file_name: format!("{id}.jar"), url: String::new(), sha1: String::new(), sha512: String::new(), size: 0,
            client_side: crate::model::SideSupport::Required, server_side: crate::model::SideSupport::Required, required_by: None,
        };
        let lockfile = |mods: Vec<crate::model::PackMod>| crate::model::Lockfile { game_version: "1.20.1".into(), loader: crate::model::Loader::Fabric, loader_version: None, mods, extra_files: vec![] };
        let r10 = lockfile(vec![mod_entry("lootr", "Lootr"), mod_entry("levelz", "LevelZ")]);
        let r11 = lockfile(vec![mod_entry("lootr", "Lootr"), mod_entry("levelz", "LevelZ"), mod_entry("mt", "Mine Treasure")]);
        assert_eq!(added_and_removed(&r10, &r11), (vec!["Mine Treasure".to_string()], vec![]));
        assert_eq!(added_and_removed(&r11, &lockfile(vec![mod_entry("lootr", "Lootr")])), (vec![], vec!["LevelZ".to_string(), "Mine Treasure".to_string()]));
    }

    #[test]
    fn long_pages_come_in_parts() {
        let long = "é".repeat(PAGE_CHARACTERS + 5);
        let (first, pages) = page_of(&long, 1);
        assert_eq!((first.chars().count(), pages), (PAGE_CHARACTERS, 2));
        assert_eq!(page_of(&long, 2).0.chars().count(), 5);
        assert_eq!(page_of("", 1), (String::new(), 1));
    }
}
