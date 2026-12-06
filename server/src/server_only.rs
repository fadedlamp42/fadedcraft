//! mods a pack could keep off players' computers.
//!
//! a pack imported from an .mrpack, or resolved from Modrinth's version files,
//! often installs everything everywhere, while mod authors label many mods as
//! server work only: Aged r16 had 28 labeled server-only and 36 more labeled
//! optional on clients but required on servers, and none placed server only.
//! each one on a client is a download, startup time, and a chance to break
//! the join (C2ME did, 12-05).
//!
//! a label is only a claim. so nothing here changes a pack: the suggestions
//! go into a new revision as one placement change, and that revision's
//! pre-flight (its client check) is the proof. a mod the client turns out to
//! need shows up as the client check's crash, and goes back on both sides.

use axum::extract::{Path, State};
use axum::routing::get;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::error::{AppError, AppResult};
use crate::fade_tools::Outcome;
use std::collections::BTreeSet;

use crate::dependencies::Graph;
use crate::model::{Lockfile, SideSupport};
use crate::modrinth::Project;
use crate::placement::Placement;
use crate::state::AppState;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Candidate {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    /// "server only" when the author says clients cannot use it; "optional on clients" when they say clients can do without it
    pub label: String,
    pub why: String,
    /// ticked on the pack page: only author-labeled server-only mods. "optional" often still does something
    /// on players' computers (a hud, voice, performance, far scenery), so those are listed unticked
    pub suggested: bool,
}

const SERVER_ONLY_WHY: &str = "its author says it does nothing on players' computers";
const OPTIONAL_WHY: &str = "its author says players' games run without it, but it may still add something there (a hud, voice, visuals, performance); move it only if you know it is server work";

/// mods placed on both sides whose authors say clients do not need them, author-labeled server-only first.
/// a mod that something staying on players' computers requires (by the pinned builds' own dependencies) is
/// left out, since moving it would break that mod; that is checked again after each one left out.
pub fn candidates(lockfile: &Lockfile, projects: &[Project], graph: &Graph) -> Vec<Candidate> {
    let label_of = |project_id: &str| projects.iter().find(|project| project.id == project_id);
    let mut moving: BTreeSet<String> = lockfile
        .mods
        .iter()
        .filter(|entry| Placement::of(entry) == Placement::Both)
        .filter(|entry| label_of(&entry.project_id).is_some_and(|project| project.server_side != "unsupported" && matches!(project.client_side.as_str(), "unsupported" | "optional")))
        .map(|entry| entry.project_id.clone())
        .collect();
    let stays_on_clients = |project_id: &str, moving: &BTreeSet<String>| {
        !moving.contains(project_id) && lockfile.mods.iter().any(|entry| entry.project_id == project_id && entry.client_side != SideSupport::Unsupported)
    };
    let slug_of = |project_id: &str| lockfile.mods.iter().find(|entry| entry.project_id == project_id).map(|entry| entry.slug.as_str()).unwrap_or("");
    loop {
        let needed: Vec<String> = moving
            .iter()
            .filter(|id| {
                let required = graph.dependents(id).iter().any(|dependent| stays_on_clients(dependent, &moving));
                // addons often use the mod they extend without declaring it: Birds | Boids Addon loads Boids' classes on clients
                let named_by_an_addon = lockfile.mods.iter().any(|entry| stays_on_clients(&entry.project_id, &moving) && names_as_a_word(&entry.slug, slug_of(id)));
                required || named_by_an_addon
            })
            .cloned()
            .collect();
        if needed.is_empty() {
            break;
        }
        for id in needed {
            moving.remove(&id);
        }
    }
    let mut found: Vec<Candidate> = lockfile
        .mods
        .iter()
        .filter(|entry| moving.contains(&entry.project_id))
        .filter_map(|entry| {
            let server_only = label_of(&entry.project_id)?.client_side == "unsupported";
            Some(Candidate {
                project_id: entry.project_id.clone(),
                slug: entry.slug.clone(),
                title: entry.title.clone(),
                label: if server_only { "server only" } else { "optional on clients" }.into(),
                why: if server_only { SERVER_ONLY_WHY } else { OPTIONAL_WHY }.into(),
                suggested: server_only,
            })
        })
        .collect();
    found.sort_by(|a, b| b.suggested.cmp(&a.suggested).then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase())));
    found
}

/// whether `slug` holds `word` as whole hyphen-separated parts ("birds-boids-addon" names "boids")
pub fn names_as_a_word(slug: &str, word: &str) -> bool {
    if word.len() < 4 || slug == word {
        return false;
    }
    let parts: Vec<&str> = slug.split('-').collect();
    let wanted: Vec<&str> = word.split('-').collect();
    parts.windows(wanted.len()).any(|window| window == wanted.as_slice())
}

/// the suggestions for one revision (the newest when `number` is None)
pub async fn for_revision(state: &AppState, pack_id: &str, number: Option<i64>) -> AppResult<(i64, Vec<Candidate>)> {
    let revision = match number {
        Some(number) => state.database.revision(pack_id, number)?,
        None => state.database.latest_revision(pack_id)?,
    }
    .ok_or_else(|| AppError::NotFound("no such pack revision".into()))?;
    let ids: Vec<String> = revision.lockfile.mods.iter().filter(|entry| Placement::of(entry) == Placement::Both).map(|entry| entry.project_id.clone()).collect();
    let projects = state.modrinth.projects(&ids).await?;
    let graph = crate::dependencies::graph(state, &revision.lockfile).await?;
    Ok((revision.number, candidates(&revision.lockfile, &projects, &graph)))
}

pub fn routes() -> Router<AppState> {
    Router::new().route("/api/packs/{id}/revisions/{number}/server-only", get(route))
}

async fn route(State(state): State<AppState>, Path((id, number)): Path<(String, i64)>) -> AppResult<Json<Value>> {
    let (number, candidates) = for_revision(&state, &id, Some(number)).await?;
    Ok(Json(json!({ "revision": number, "candidates": candidates })))
}

// ---- Fade's tool ----

pub fn definitions() -> Vec<Value> {
    vec![json!({ "type": "function", "function": {
        "name": "suggest_server_only",
        "description": "Mods in a pack that run on players' computers although their authors say only the server needs them. Only the ones with suggested true are labeled server only by their authors; \"optional on clients\" often still does something players see or use (a hud, voice chat, far scenery, performance), so never move those without the person saying so. Mods that something staying on clients requires are already left out. Moving them server only (propose_pack_change placements) means smaller downloads and fewer client crashes, but a label is only a claim: after the change, propose_verify, and only call it done when get_pack's client_check says players_can_join. Never move anything players see, hold or hear.",
        "parameters": { "type": "object", "properties": {
            "pack_id": { "type": "string", "description": "pack id" },
            "revision": { "type": "integer", "description": "optional revision; the newest when left out" } }, "required": ["pack_id"] } } })]
}

pub fn handles(name: &str) -> bool {
    name == "suggest_server_only"
}

#[derive(Deserialize)]
struct Args {
    pack_id: String,
    revision: Option<i64>,
}

pub async fn run(state: &AppState, arguments: &str) -> Outcome {
    let said = |value: Value| Outcome { for_model: value.to_string(), card: None };
    let Ok(args) = serde_json::from_str::<Args>(arguments) else { return said(json!({ "error": "needs pack_id" })) };
    match for_revision(state, &args.pack_id, args.revision).await {
        Ok((revision, candidates)) => said(json!({ "revision": revision, "count": candidates.len(), "candidates": candidates })),
        Err(error) => said(json!({ "error": error.to_string() })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Loader, PackMod};

    fn entry(project_id: &str, client: SideSupport, server: SideSupport, required_by: Option<&str>) -> PackMod {
        PackMod {
            project_id: project_id.into(), slug: project_id.into(), title: project_id.to_uppercase(), icon_url: None, version_id: "v".into(), version_number: "1".into(),
            file_name: format!("{project_id}.jar"), url: String::new(), sha1: String::new(), sha512: String::new(), size: 1,
            client_side: client, server_side: server, required_by: required_by.map(str::to_string),
        }
    }

    fn project(id: &str, client: &str, server: &str) -> Project {
        serde_json::from_value(json!({ "id": id, "slug": id, "title": id, "description": "", "icon_url": null, "client_side": client, "server_side": server, "project_type": "mod" })).unwrap()
    }

    #[test]
    fn author_labels_suggest_and_what_clients_need_stays() {
        use SideSupport::{Required, Unsupported};
        let lockfile = Lockfile {
            game_version: "1.20.1".into(), loader: Loader::Fabric, loader_version: None, extra_files: vec![],
            mods: vec![
                entry("chunky", Required, Required, None),     // author: server only
                entry("c2me", Unsupported, Required, None),    // already server only
                entry("structures", Required, Required, None), // author: optional on clients
                entry("sodium", Required, Unsupported, None),  // clients only
                entry("jei", Required, Required, None),        // needed on both
                entry("lib", Required, Required, None),        // optional label, but jei needs it
                entry("deeplib", Required, Required, None),    // optional label, needed by lib, which jei needs
            ],
        };
        let projects = vec![
            project("chunky", "unsupported", "required"), project("c2me", "optional", "required"), project("structures", "optional", "required"),
            project("sodium", "required", "unsupported"), project("jei", "required", "required"), project("lib", "optional", "required"), project("deeplib", "optional", "required"),
        ];
        let graph = Graph::new(&lockfile, vec![("jei".to_string(), vec!["lib".to_string()]), ("lib".to_string(), vec!["deeplib".to_string()])]);
        let found = candidates(&lockfile, &projects, &graph);
        let ids: Vec<&str> = found.iter().map(|candidate| candidate.project_id.as_str()).collect();
        assert_eq!(ids, ["chunky", "structures"], "server-only labels first; placed, client-only, needed and needed-through-a-library mods stay");
        assert!(found[0].suggested && !found[1].suggested, "only author server-only labels are ticked");
    }

    #[test]
    fn an_addon_staying_on_clients_keeps_the_mod_it_extends() {
        use SideSupport::Required;
        let lockfile = Lockfile {
            game_version: "1.20.1".into(), loader: Loader::Fabric, loader_version: None, extra_files: vec![],
            mods: vec![entry("boids", Required, Required, None), entry("birds-boids-addon", Required, Required, None)],
        };
        let projects = vec![project("boids", "unsupported", "required"), project("birds-boids-addon", "required", "required")];
        // the addon declares nothing on modrinth: only its name says it
        let found = candidates(&lockfile, &projects, &Graph::new(&lockfile, vec![]));
        assert!(found.is_empty(), "{found:?}");
        assert!(names_as_a_word("birds-boids-addon", "boids"));
        assert!(!names_as_a_word("lithostitched", "lith"));
        assert!(!names_as_a_word("structory-towers", "towers-x"));
    }
}
