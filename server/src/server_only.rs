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
use crate::model::{Lockfile, SideSupport};
use crate::modrinth::Project;
use crate::placement::Placement;
use crate::state::AppState;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Candidate {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    /// "server only" when the author says clients cannot use it; "optional on clients" when they say clients do not need it
    pub label: String,
    pub why: String,
}

/// mods placed on both sides whose authors say clients do not need them, author-labeled server-only first.
/// a mod another client-side mod in the pack needs stays out: moving it would break that mod.
pub fn candidates(lockfile: &Lockfile, projects: &[Project]) -> Vec<Candidate> {
    let label_of = |project_id: &str| projects.iter().find(|project| project.id == project_id);
    // mods that stay on players' computers: anything they pulled in as a dependency must stay too
    let stays_on_clients: std::collections::HashSet<&str> = lockfile
        .mods
        .iter()
        .filter(|entry| entry.client_side != SideSupport::Unsupported)
        .filter(|entry| label_of(&entry.project_id).is_none_or(|project| project.client_side == "required"))
        .map(|entry| entry.project_id.as_str())
        .collect();
    let needed_by_clients = |entry: &crate::model::PackMod| entry.required_by.as_deref().is_some_and(|parent| stays_on_clients.contains(parent));
    let mut found: Vec<(u8, Candidate)> = lockfile
        .mods
        .iter()
        .filter(|entry| Placement::of(entry) == Placement::Both && !needed_by_clients(entry))
        .filter_map(|entry| {
            let project = label_of(&entry.project_id)?;
            if project.server_side == "unsupported" {
                return None;
            }
            let (rank, label, why) = match project.client_side.as_str() {
                "unsupported" => (0, "server only", "its author says it does nothing on players' computers"),
                "optional" => (1, "optional on clients", "its author says players do not need it; it only does work on the server"),
                _ => return None,
            };
            Some((rank, Candidate { project_id: entry.project_id.clone(), slug: entry.slug.clone(), title: entry.title.clone(), label: label.into(), why: why.into() }))
        })
        .collect();
    found.sort_by(|(rank_a, a), (rank_b, b)| rank_a.cmp(rank_b).then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase())));
    found.into_iter().map(|(_, candidate)| candidate).collect()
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
    Ok((revision.number, candidates(&revision.lockfile, &projects)))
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
        "description": "Mods in a pack that run on players' computers although their authors say only the server needs them. Moving them server only (propose_pack_change placements) means smaller downloads and fewer client crashes, but a label is only a claim: after the change, propose_verify, and only call it done when get_pack's client_check says players_can_join. Never move anything players see, hold or hear.",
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
    fn author_labels_suggest_and_placements_already_made_are_left_alone() {
        use SideSupport::{Required, Unsupported};
        let lockfile = Lockfile {
            game_version: "1.20.1".into(), loader: Loader::Fabric, loader_version: None, extra_files: vec![],
            mods: vec![
                entry("chunky", Required, Required, None),        // author: server only
                entry("c2me", Unsupported, Required, None),       // already server only
                entry("structures", Required, Required, None),    // author: optional on clients
                entry("sodium", Required, Unsupported, None),     // clients only
                entry("jei", Required, Required, None),           // needed on both
                entry("lib", Required, Required, Some("jei")),    // optional label, but jei on clients needs it
            ],
        };
        let projects = vec![
            project("chunky", "unsupported", "required"), project("c2me", "optional", "required"), project("structures", "optional", "required"),
            project("sodium", "required", "unsupported"), project("jei", "required", "required"), project("lib", "optional", "required"),
        ];
        let found = candidates(&lockfile, &projects);
        let ids: Vec<&str> = found.iter().map(|candidate| candidate.project_id.as_str()).collect();
        assert_eq!(ids, ["chunky", "structures"], "server-only labels first; placed, client-only, needed and depended-on mods stay");
        assert_eq!(found[0].label, "server only");
    }
}
