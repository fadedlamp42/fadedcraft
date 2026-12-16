//! compatibility resolution: from "these projects, on this game version and
//! loader" to an exact lockfile, or an honest list of what cannot be had.
//!
//! the rules:
//!   - a pinned version is kept whenever it still runs on the target, so
//!     adding one mod never silently upgrades the others
//!   - otherwise the newest release wins (then beta, then alpha), unless the
//!     build the pack already runs was published after it: an update never
//!     goes back in time. Aged ran Fabric Seasons 2.4.2-BETA (a beta, newer
//!     than the last release); "update everything" (r38, 12-14) moved it back
//!     to release 2.3, and SeasonHud, which needs the beta, refused the pack
//!   - required dependencies are followed recursively and recorded with the
//!     project that needed them; optional and embedded ones are not installed
//!   - a mod the pack ships switched off (`.jar.disabled`) is never loaded by
//!     the game, so its dependencies are not followed
//!   - a declared `incompatible` dependency on something in the pack is a
//!     conflict, reported, never silently dropped

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use serde::Serialize;

use crate::error::AppResult;
use crate::model::{Loader, PackMod, SideSupport};
use crate::modrinth::{Modrinth, Project, Version};

/// where the resolver reads projects and versions from (modrinth, or fixtures in tests)
pub trait Source {
    async fn project(&self, id: &str) -> AppResult<Project>;
    async fn compatible_versions(&self, project: &str, game_version: &str, loader: &str) -> AppResult<Vec<Version>>;
}

impl Source for Modrinth {
    async fn project(&self, id: &str) -> AppResult<Project> {
        Modrinth::project(self, id).await
    }
    async fn compatible_versions(&self, project: &str, game_version: &str, loader: &str) -> AppResult<Vec<Version>> {
        Modrinth::compatible_versions(self, project, game_version, loader).await
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Unavailable {
    pub project_id: String,
    pub title: String,
    pub required_by: Option<String>,
    pub reason: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Conflict {
    pub project_id: String,
    pub title: String,
    pub incompatible_with: String,
    pub incompatible_with_title: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Resolution {
    pub mods: Vec<PackMod>,
    pub unavailable: Vec<Unavailable>,
    pub conflicts: Vec<Conflict>,
}

impl Resolution {
    pub fn is_clean(&self) -> bool {
        self.unavailable.is_empty() && self.conflicts.is_empty()
    }
}

/// newest release first, then beta, then alpha; ties broken by publish date
fn best_version(mut versions: Vec<Version>) -> Option<Version> {
    let channel_rank = |version: &Version| match version.version_type.as_str() {
        "release" => 0,
        "beta" => 1,
        _ => 2,
    };
    versions.sort_by(|a, b| {
        channel_rank(a).cmp(&channel_rank(b)).then_with(|| b.date_published.cmp(&a.date_published))
    });
    versions.into_iter().next()
}

fn pack_mod(project: &Project, version: &Version, required_by: Option<String>) -> Option<PackMod> {
    let file = version.primary_file()?;
    Some(PackMod {
        project_id: project.id.clone(),
        slug: project.slug.clone(),
        title: project.title.clone(),
        icon_url: project.icon_url.clone(),
        version_id: version.id.clone(),
        version_number: version.version_number.clone(),
        file_name: file.filename.clone(),
        url: file.url.clone(),
        sha1: file.hashes.get("sha1").cloned().unwrap_or_default(),
        sha512: file.hashes.get("sha512").cloned().unwrap_or_default(),
        size: file.size,
        client_side: SideSupport::from_modrinth(&project.client_side),
        server_side: SideSupport::from_modrinth(&project.server_side),
        required_by,
    })
}

/// the build the pack runs now, when it was published after the one an update would pick
fn newer_than_the_pick(running: Option<&String>, pick: &Option<Version>, candidates: &[Version]) -> Option<Version> {
    let running = candidates.iter().find(|version| Some(&version.id) == running)?;
    let pick = pick.as_ref()?;
    (running.date_published > pick.date_published).then(|| running.clone())
}

/// resolve `chosen` project ids for a target. `pins` maps project id to a
/// version id to keep when it still fits (usually the previous lockfile);
/// `running` maps project id to the version id the pack runs now, which an
/// unpinned mod never moves back from; `switched_off` names projects the pack
/// ships disabled.
pub async fn resolve<S: Source>(
    source: &S,
    game_version: &str,
    loader: Loader,
    chosen: &[String],
    pins: &HashMap<String, String>,
    running: &HashMap<String, String>,
    switched_off: &HashSet<String>,
) -> AppResult<Resolution> {
    let loader_name = loader.modrinth_name();
    let mut resolved: BTreeMap<String, (PackMod, Version)> = BTreeMap::new();
    let mut unavailable = Vec::new();
    let mut seen = HashSet::new();
    let mut queue: VecDeque<(String, Option<String>, Option<String>)> =
        chosen.iter().map(|id| (id.clone(), None, None)).collect();

    while let Some((project_reference, required_by, wanted_version)) = queue.pop_front() {
        let project = match source.project(&project_reference).await {
            Ok(project) => project,
            Err(error) => {
                unavailable.push(Unavailable {
                    project_id: project_reference.clone(),
                    title: project_reference.clone(),
                    required_by,
                    reason: format!("project not found: {error}"),
                });
                continue;
            }
        };
        if !seen.insert(project.id.clone()) {
            continue;
        }
        let candidates = source.compatible_versions(&project.id, game_version, loader_name).await?;
        let pinned = pins.get(&project.id).or(wanted_version.as_ref());
        let chosen_version = pinned.and_then(|pin| candidates.iter().find(|version| &version.id == pin).cloned()).or_else(|| {
            let pick = best_version(candidates.clone());
            newer_than_the_pick(running.get(&project.id), &pick, &candidates).or(pick)
        });
        let Some(version) = chosen_version else {
            unavailable.push(Unavailable {
                project_id: project.id.clone(),
                title: project.title.clone(),
                required_by,
                reason: format!("no version for {game_version} on {loader_name}"),
            });
            continue;
        };
        let Some(entry) = pack_mod(&project, &version, required_by) else {
            unavailable.push(Unavailable {
                project_id: project.id.clone(),
                title: project.title.clone(),
                required_by: None,
                reason: format!("version {} has no downloadable file", version.version_number),
            });
            continue;
        };
        let loaded = !switched_off.contains(&project.id);
        for dependency in version.dependencies.iter().filter(|d| loaded && d.dependency_type == "required") {
            if let Some(dependency_project) = &dependency.project_id {
                queue.push_back((dependency_project.clone(), Some(project.id.clone()), dependency.version_id.clone()));
            }
        }
        resolved.insert(project.id.clone(), (entry, version));
    }

    let conflicts = find_conflicts(&resolved);
    let mut mods: Vec<PackMod> = resolved.into_values().map(|(entry, _)| entry).collect();
    mods.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
    Ok(Resolution { mods, unavailable, conflicts })
}

fn find_conflicts(resolved: &BTreeMap<String, (PackMod, Version)>) -> Vec<Conflict> {
    resolved
        .values()
        .flat_map(|(entry, version)| {
            version
                .dependencies
                .iter()
                .filter(|dependency| dependency.dependency_type == "incompatible")
                .filter_map(|dependency| dependency.project_id.as_ref())
                .filter_map(|other| resolved.get(other))
                .map(|(other, _)| Conflict {
                    project_id: entry.project_id.clone(),
                    title: entry.title.clone(),
                    incompatible_with: other.project_id.clone(),
                    incompatible_with_title: other.title.clone(),
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

#[cfg(test)]
#[path = "resolve_tests.rs"]
mod tests;
