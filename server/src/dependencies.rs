//! a revision's dependency graph, read from each pinned build's own
//! dependency list on Modrinth rather than from the lockfile's `required_by`
//! marks: a pack imported from an .mrpack marks every mod as chosen, because
//! the file does not say which mods are dependencies (Aged: nothing showed
//! that JobsAddon needs LevelZ).
//!
//! it answers the questions the pack page and Fade ask before a removal: what
//! does this mod need, what needs it, and what would go with it.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use axum::extract::{Path, State};
use axum::Json;
use serde::Serialize;

use crate::changes::{switched_off, Edit};
use crate::error::{AppError, AppResult};
use crate::model::Lockfile;
use crate::state::AppState;

/// required edges among the mods of one lockfile: project id -> the project ids it requires
#[derive(Clone, Debug, Default)]
pub struct Graph {
    pub needs: BTreeMap<String, BTreeSet<String>>,
    /// mods the game never loads (`.jar.disabled`): their needs do not count
    pub off: HashSet<String>,
}

impl Graph {
    /// build from (project id, required project ids) pairs, keeping only edges inside the pack
    pub fn new(lockfile: &Lockfile, requirements: impl IntoIterator<Item = (String, Vec<String>)>) -> Self {
        let in_pack: HashSet<&str> = lockfile.mods.iter().map(|entry| entry.project_id.as_str()).collect();
        let mut needs: BTreeMap<String, BTreeSet<String>> = lockfile.mods.iter().map(|entry| (entry.project_id.clone(), BTreeSet::new())).collect();
        for (project, required) in requirements {
            if let Some(set) = needs.get_mut(&project) {
                set.extend(required.into_iter().filter(|id| in_pack.contains(id.as_str()) && *id != project));
            }
        }
        Graph { needs, off: switched_off(lockfile) }
    }

    /// loaded mods that require `project` directly
    pub fn needed_by(&self, project: &str) -> Vec<String> {
        self.needs.iter().filter(|(id, required)| !self.off.contains(*id) && required.contains(project)).map(|(id, _)| id.clone()).collect()
    }

    /// everything that stops working without `project`: loaded mods requiring it, and theirs, transitively
    pub fn dependents(&self, project: &str) -> BTreeSet<String> {
        let mut found = BTreeSet::new();
        let mut pending = vec![project.to_string()];
        while let Some(next) = pending.pop() {
            for needer in self.needed_by(&next) {
                if found.insert(needer.clone()) {
                    pending.push(needer);
                }
            }
        }
        found
    }

    /// what `leaving` requires, transitively, that nothing staying in the pack still requires
    pub fn exclusive_dependencies(&self, leaving: &BTreeSet<String>) -> BTreeSet<String> {
        let mut going = leaving.clone();
        loop {
            let candidates: BTreeSet<String> = going.iter().filter_map(|id| self.needs.get(id)).flatten().filter(|id| !going.contains(*id)).cloned().collect();
            let freed: Vec<String> = candidates
                .into_iter()
                .filter(|candidate| self.needed_by(candidate).iter().all(|needer| going.contains(needer)))
                .collect();
            if freed.is_empty() {
                return going.difference(leaving).cloned().collect();
            }
            going.extend(freed);
        }
    }
}

/// the graph of one lockfile, from its pinned builds on modrinth
pub async fn graph(state: &AppState, lockfile: &Lockfile) -> AppResult<Graph> {
    let ids: Vec<String> = lockfile.mods.iter().map(|entry| entry.version_id.clone()).collect();
    let versions = state.modrinth.versions(&ids).await?;
    let requirements = versions.into_iter().map(|version| {
        let required = version.dependencies.iter().filter(|d| d.dependency_type == "required").filter_map(|d| d.project_id.clone()).collect();
        (version.project_id, required)
    });
    Ok(Graph::new(lockfile, requirements))
}

/// widen an edit's removals before it is resolved: `remove_dependents` takes
/// what needs each removed mod too, `remove_exclusive_dependencies` takes what
/// only the removed mods needed. the card lists the full result before Apply.
pub async fn expand_removals(state: &AppState, lockfile: &Lockfile, edit: &Edit) -> AppResult<Edit> {
    if edit.remove.is_empty() || (!edit.remove_dependents && !edit.remove_exclusive_dependencies) {
        return Ok(edit.clone());
    }
    let graph = graph(state, lockfile).await?;
    let mut leaving: BTreeSet<String> = edit.remove.iter().cloned().collect();
    if edit.remove_dependents {
        let dependents: BTreeSet<String> = leaving.iter().flat_map(|id| graph.dependents(id)).collect();
        leaving.extend(dependents);
    }
    if edit.remove_exclusive_dependencies {
        leaving.extend(graph.exclusive_dependencies(&leaving));
    }
    Ok(Edit { remove: leaving.into_iter().collect(), ..edit.clone() })
}

#[derive(Serialize)]
struct Node {
    project_id: String,
    title: String,
    switched_off: bool,
    needs: Vec<String>,
    needed_by: Vec<String>,
    /// removing it with "and what needs it" also removes these
    dependents: Vec<String>,
    /// removing it with "and its dependencies" also removes these
    exclusive_dependencies: Vec<String>,
}

/// `GET /api/packs/{id}/revisions/{number}/dependencies`
pub async fn dependencies(State(state): State<AppState>, Path((id, number)): Path<(String, i64)>) -> AppResult<Json<serde_json::Value>> {
    let revision = state.database.revision(&id, number)?.ok_or_else(|| AppError::NotFound(format!("no revision r{number}")))?;
    let graph = graph(&state, &revision.lockfile).await?;
    let titles: HashMap<&str, &str> = revision.lockfile.mods.iter().map(|entry| (entry.project_id.as_str(), entry.title.as_str())).collect();
    let mut nodes: Vec<Node> = revision
        .lockfile
        .mods
        .iter()
        .map(|entry| {
            let one: BTreeSet<String> = [entry.project_id.clone()].into();
            Node {
                project_id: entry.project_id.clone(),
                title: entry.title.clone(),
                switched_off: graph.off.contains(&entry.project_id),
                needs: graph.needs.get(&entry.project_id).map(|set| set.iter().cloned().collect()).unwrap_or_default(),
                needed_by: graph.needed_by(&entry.project_id),
                dependents: graph.dependents(&entry.project_id).into_iter().collect(),
                exclusive_dependencies: graph.exclusive_dependencies(&one).into_iter().collect(),
            }
        })
        .collect();
    nodes.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
    let titles: HashMap<String, String> = titles.into_iter().map(|(id, title)| (id.to_string(), title.to_string())).collect();
    Ok(Json(serde_json::json!({ "mods": nodes, "titles": titles })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Loader, PackMod, SideSupport};

    fn entry(id: &str, file_name: &str) -> PackMod {
        PackMod {
            project_id: id.into(), slug: id.into(), title: id.into(), icon_url: None, version_id: format!("v-{id}"), version_number: "1".into(),
            file_name: file_name.into(), url: String::new(), sha1: String::new(), sha512: String::new(), size: 0,
            client_side: SideSupport::Required, server_side: SideSupport::Required, required_by: None,
        }
    }

    fn pack(entries: Vec<PackMod>) -> Lockfile {
        Lockfile { game_version: "1.20.1".into(), loader: Loader::Fabric, loader_version: None, mods: entries, extra_files: vec![] }
    }

    fn edges(pairs: &[(&str, &[&str])]) -> Vec<(String, Vec<String>)> {
        pairs.iter().map(|(id, needs)| (id.to_string(), needs.iter().map(|n| n.to_string()).collect())).collect()
    }

    fn set(ids: &[&str]) -> BTreeSet<String> {
        ids.iter().map(|id| id.to_string()).collect()
    }

    #[test]
    fn a_switched_off_mod_needs_nothing_that_counts() {
        // aged: jobsaddon is off and requires levelz; a live addon would block it
        let lockfile = pack(vec![entry("jobsaddon", "jobsaddon-1.1.6.jar.disabled"), entry("levelz", "levelz.jar"), entry("levelz-addon", "addon.jar")]);
        let graph = Graph::new(&lockfile, edges(&[("jobsaddon", &["levelz"]), ("levelz-addon", &["levelz", "not-in-pack"])]));
        assert_eq!(graph.needed_by("levelz"), vec!["levelz-addon"]);
        assert_eq!(graph.needs["levelz-addon"], set(&["levelz"]), "edges leave the pack only inside it");
    }

    #[test]
    fn dependents_are_followed_all_the_way_up() {
        let lockfile = pack(vec![entry("lib", "a.jar"), entry("mid", "b.jar"), entry("top", "c.jar"), entry("other", "d.jar")]);
        let graph = Graph::new(&lockfile, edges(&[("mid", &["lib"]), ("top", &["mid"])]));
        assert_eq!(graph.dependents("lib"), set(&["mid", "top"]));
        assert!(graph.dependents("other").is_empty());
    }

    #[test]
    fn only_dependencies_nothing_else_needs_go_with_a_mod() {
        let lockfile = pack(vec![entry("a", "a.jar"), entry("b", "b.jar"), entry("only-a", "1.jar"), entry("deep", "2.jar"), entry("shared", "3.jar")]);
        let graph = Graph::new(&lockfile, edges(&[("a", &["only-a", "shared"]), ("only-a", &["deep"]), ("b", &["shared"])]));
        assert_eq!(graph.exclusive_dependencies(&set(&["a"])), set(&["only-a", "deep"]));
        assert_eq!(graph.exclusive_dependencies(&set(&["a", "b"])), set(&["only-a", "deep", "shared"]));
    }
}
