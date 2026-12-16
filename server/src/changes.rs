//! turning an edit ("add sodium", "move to 1.21.4", "restore r2") into the
//! next revision's lockfile, and describing how two lockfiles differ.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::loaders::latest_loader_version;
use crate::model::{Loader, Lockfile, PackMod};
use crate::resolve::{resolve, Resolution, Source};

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Edit {
    #[serde(default)]
    pub add: Vec<String>,
    #[serde(default)]
    pub remove: Vec<String>,
    pub game_version: Option<String>,
    pub loader: Option<Loader>,
    /// re-resolve every mod to its newest compatible build instead of keeping pins
    #[serde(default)]
    pub update_all: bool,
    /// project id -> version id to install, overriding the current pin (must fit the target)
    #[serde(default)]
    pub pin: HashMap<String, String>,
    /// project ids to move to their newest compatible build, keeping every other pin
    #[serde(default)]
    pub unpin: Vec<String>,
    /// copy an earlier revision's lockfile verbatim
    pub restore_from: Option<i64>,
    pub message: Option<String>,
    /// write the revision even when some mods are unavailable (they are left out)
    #[serde(default)]
    pub allow_partial: bool,
    /// also remove every mod that needs a removed one (`dependencies::expand_removals`)
    #[serde(default)]
    pub remove_dependents: bool,
    /// also remove what only the removed mods needed
    #[serde(default)]
    pub remove_exclusive_dependencies: bool,
    /// project id or slug -> where the mod runs (`placement.rs`)
    #[serde(default)]
    pub placements: HashMap<String, crate::placement::Placement>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct VersionChange {
    pub project_id: String,
    pub title: String,
    pub from: String,
    pub to: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Diff {
    pub target_changed: Option<String>,
    pub added: Vec<PackMod>,
    pub removed: Vec<PackMod>,
    pub changed: Vec<VersionChange>,
    /// mods that moved between both sides, server only and clients only
    pub placements: Vec<crate::placement::PlacementChange>,
}

impl Diff {
    pub fn is_empty(&self) -> bool {
        self.target_changed.is_none() && self.added.is_empty() && self.removed.is_empty() && self.changed.is_empty() && self.placements.is_empty()
    }

    /// a commit-message-like sentence, used when the edit names none
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if let Some(target) = &self.target_changed {
            parts.push(format!("retarget to {target}"));
        }
        let titles = |mods: &[PackMod]| {
            let names: Vec<&str> = mods.iter().filter(|m| m.required_by.is_none()).map(|m| m.title.as_str()).collect();
            match names.len() {
                0 => None,
                1..=3 => Some(names.join(", ")),
                count => Some(format!("{} and {} more", names[..2].join(", "), count - 2)),
            }
        };
        if let Some(added) = titles(&self.added) {
            parts.push(format!("add {added}"));
        }
        if let Some(removed) = titles(&self.removed) {
            parts.push(format!("remove {removed}"));
        }
        if self.changed.len() == 1 && self.target_changed.is_none() && self.added.is_empty() {
            let change = &self.changed[0];
            parts.push(format!("set {} to {}", change.title, change.to));
        } else if !self.changed.is_empty() && self.target_changed.is_none() {
            parts.push(format!("update {} mod{}", self.changed.len(), if self.changed.len() == 1 { "" } else { "s" }));
        }
        for placed in &self.placements {
            parts.push(format!("{} runs on {}", placed.title, placed.to.words()));
        }
        if parts.is_empty() {
            return "no changes".into();
        }
        parts.join("; ")
    }
}

pub fn diff(before: &Lockfile, after: &Lockfile) -> Diff {
    let index = |lockfile: &Lockfile| -> BTreeMap<String, PackMod> {
        lockfile.mods.iter().map(|m| (m.project_id.clone(), m.clone())).collect()
    };
    let (old, new) = (index(before), index(after));
    let target_changed = (before.game_version != after.game_version || before.loader != after.loader).then(|| {
        format!("{} {}", serde_json::to_value(after.loader).unwrap().as_str().unwrap_or(""), after.game_version)
    });
    Diff {
        target_changed,
        added: new.iter().filter(|(id, _)| !old.contains_key(*id)).map(|(_, m)| m.clone()).collect(),
        removed: old.iter().filter(|(id, _)| !new.contains_key(*id)).map(|(_, m)| m.clone()).collect(),
        changed: new
            .iter()
            .filter_map(|(id, m)| old.get(id).filter(|o| o.version_id != m.version_id).map(|o| (o, m)))
            .map(|(o, m)| VersionChange {
                project_id: m.project_id.clone(),
                title: m.title.clone(),
                from: o.version_number.clone(),
                to: m.version_number.clone(),
            })
            .collect(),
        placements: crate::placement::changes(before, after),
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Proposal {
    pub lockfile: Lockfile,
    pub resolution: Resolution,
    pub diff: Diff,
    pub message: String,
    /// mods the edit removed that came back because another mod needs them
    pub kept: Vec<Kept>,
}

/// a removal that could not happen, and why
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Kept {
    pub project_id: String,
    pub title: String,
    /// the mod that requires it
    pub required_by: Option<String>,
    pub required_by_title: Option<String>,
}

impl Kept {
    /// "LevelZ stays: JobsAddon needs it"
    pub fn sentence(&self) -> String {
        match &self.required_by_title {
            Some(needer) => format!("{} stays: {needer} needs it", self.title),
            None => format!("{} stays", self.title),
        }
    }
}

/// removed mods still in the new lockfile, each with the mod that pulled it back
pub fn kept_removals(removed: &[String], lockfile: &Lockfile) -> Vec<Kept> {
    lockfile
        .mods
        .iter()
        .filter(|entry| removed.contains(&entry.project_id))
        .map(|entry| {
            let needer = entry.required_by.as_ref().and_then(|id| lockfile.mods.iter().find(|other| &other.project_id == id));
            Kept {
                project_id: entry.project_id.clone(),
                title: entry.title.clone(),
                required_by: entry.required_by.clone(),
                required_by_title: needer.map(|needer| needer.title.clone()),
            }
        })
        .collect()
}

/// project ids the pack ships switched off; the game never loads them, so their dependencies do not count
pub fn switched_off(lockfile: &Lockfile) -> HashSet<String> {
    lockfile.mods.iter().filter(|entry| entry.file_name.ends_with(".disabled")).map(|entry| entry.project_id.clone()).collect()
}

/// on an unchanged target, nothing the previous revision already shipped
/// counts as a new problem. two cases, both common in imported packs:
///
/// - a mod it pinned that modrinth's listing no longer offers for this exact
///   target (a quilt-tagged library in a fabric pack) keeps its pinned file.
/// - a dependency modrinth declares for a mod whose pinned version did not
///   change, that the previous revision never had (aged's Smooth Animated
///   Doors and QSL, quilt-only), stays absent: the pack already ran without it.
///
/// a retarget really does need compatible builds, so this is never called for one.
fn keep_pinned_files_modrinth_cannot_relist(before: &Lockfile, removed: &[String], resolution: &mut Resolution) {
    let pinned_unchanged = |project_id: &str| {
        let previous = before.mods.iter().find(|entry| entry.project_id == project_id);
        let now = resolution.mods.iter().find(|entry| entry.project_id == project_id);
        matches!((previous, now), (Some(previous), Some(now)) if previous.version_id == now.version_id)
    };
    let already_shipped_without = |missing: &crate::resolve::Unavailable| {
        let never_had_it = !before.mods.iter().any(|entry| entry.project_id == missing.project_id);
        never_had_it && missing.required_by.as_deref().is_some_and(pinned_unchanged)
    };
    let forgiven: Vec<String> =
        resolution.unavailable.iter().filter(|missing| already_shipped_without(missing)).map(|missing| missing.project_id.clone()).collect();
    resolution.unavailable.retain(|missing| !forgiven.contains(&missing.project_id));
    let (kept, still_unavailable): (Vec<_>, Vec<_>) = resolution.unavailable.drain(..).partition(|missing| {
        !removed.contains(&missing.project_id) && before.mods.iter().any(|entry| entry.project_id == missing.project_id)
    });
    resolution.unavailable = still_unavailable;
    for missing in kept {
        let pinned = before.mods.iter().find(|entry| entry.project_id == missing.project_id).expect("partitioned on presence");
        if !resolution.mods.iter().any(|entry| entry.project_id == pinned.project_id) {
            resolution.mods.push(pinned.clone());
        }
    }
    resolution.mods.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
}

/// a mod whose pinned version did not change keeps its previous entry
/// exactly. resolving rebuilds every entry from modrinth's project data, which
/// silently rewrote what the pack itself had decided: an imported pack's
/// client/server sides (Aged: 102 mods changed side and 28 vanished from the
/// client when PartyAddon was removed) and file names, including a jar its
/// author had switched off as `.jar.disabled`, which came back on.
///
/// "who needs it" (`required_by`) is the one field taken from the fresh
/// resolution: it describes this revision's dependency graph, and keeping the
/// old value hid why a removed mod came back (Aged's LevelZ, 12-05).
fn keep_unchanged_entries(before: &Lockfile, resolution: &mut Resolution) {
    for entry in resolution.mods.iter_mut() {
        if let Some(previous) = before.mods.iter().find(|old| old.project_id == entry.project_id && old.version_id == entry.version_id) {
            let required_by = entry.required_by.take();
            *entry = PackMod { required_by, ..previous.clone() };
        }
    }
}

/// apply an edit to `base` (None for a brand-new pack) without writing anything
pub async fn propose<S: Source>(
    source: &S,
    http: &reqwest::Client,
    base: Option<&Lockfile>,
    edit: &Edit,
    restore: Option<Lockfile>,
) -> AppResult<Proposal> {
    let empty = Lockfile { game_version: String::new(), loader: Loader::Fabric, loader_version: None, mods: vec![], extra_files: vec![] };
    let before = base.cloned().unwrap_or(empty);
    if let Some(restored) = restore {
        let diff = diff(&before, &restored);
        let message = edit.message.clone().unwrap_or_else(|| format!("restore r{}", edit.restore_from.unwrap_or(0)));
        let resolution = Resolution { mods: restored.mods.clone(), unavailable: vec![], conflicts: vec![] };
        return Ok(Proposal { lockfile: restored, resolution, diff, message, kept: vec![] });
    }
    let game_version = edit.game_version.clone().unwrap_or_else(|| before.game_version.clone());
    let loader = edit.loader.unwrap_or(before.loader);
    if game_version.is_empty() {
        return Err(AppError::BadRequest("a pack needs a game version".into()));
    }
    let mut chosen: Vec<String> =
        before.mods.iter().filter(|m| m.required_by.is_none()).map(|m| m.project_id.clone()).collect();
    chosen.retain(|id| !edit.remove.contains(id));
    chosen.extend(edit.add.iter().filter(|id| !chosen.contains(id)).cloned().collect::<Vec<_>>());
    if !loader.takes_mods() && !chosen.is_empty() {
        return Err(AppError::BadRequest(format!("{loader:?} servers do not load mods")));
    }
    let mut pins: HashMap<String, String> = if edit.update_all {
        HashMap::new()
    } else {
        before.mods.iter().map(|m| (m.project_id.clone(), m.version_id.clone())).collect()
    };
    pins.extend(edit.pin.clone());
    for project_id in &edit.unpin {
        pins.remove(project_id);
    }
    let running: HashMap<String, String> = before.mods.iter().map(|m| (m.project_id.clone(), m.version_id.clone())).collect();
    let mut resolution = resolve(source, &game_version, loader, &chosen, &pins, &running, &switched_off(&before)).await?;
    let same_target = before.game_version == game_version && before.loader == loader;
    if same_target && !edit.update_all {
        keep_pinned_files_modrinth_cannot_relist(&before, &edit.remove, &mut resolution);
    }
    keep_unchanged_entries(&before, &mut resolution);
    crate::placement::keep_sides_across_updates(&before, &mut resolution);
    crate::placement::apply(&mut resolution.mods, &edit.placements)?;
    let loader_version = match (same_target && !edit.update_all, before.loader_version.clone()) {
        (true, Some(pinned)) => Some(pinned),
        _ => latest_loader_version(http, loader, &game_version).await?,
    };
    if loader.mrpack_dependency().is_some() && loader_version.is_none() {
        return Err(AppError::BadRequest(format!("{loader:?} has no build for minecraft {game_version}")));
    }
    // entries fadedcraft does not manage ride along unchanged through every edit
    let lockfile = Lockfile { game_version, loader, loader_version, mods: resolution.mods.clone(), extra_files: before.extra_files.clone() };
    let diff = diff(&before, &lockfile);
    let message = edit.message.clone().filter(|m| !m.trim().is_empty()).unwrap_or_else(|| diff.summary());
    let kept = kept_removals(&edit.remove, &lockfile);
    Ok(Proposal { lockfile, resolution, diff, message, kept })
}

#[cfg(test)]
mod pinned_file_tests {
    use super::*;
    use crate::model::{PackMod, SideSupport};
    use crate::resolve::Unavailable;

    fn pinned(slug: &str) -> PackMod {
        PackMod {
            project_id: format!("id-{slug}"),
            slug: slug.into(),
            title: slug.into(),
            icon_url: None,
            version_id: format!("v-{slug}"),
            version_number: "1.0".into(),
            file_name: format!("{slug}.jar"),
            url: String::new(),
            sha1: String::new(),
            sha512: String::new(),
            size: 0,
            client_side: SideSupport::Required,
            server_side: SideSupport::Required,
            required_by: None,
        }
    }

    fn missing(slug: &str) -> Unavailable {
        Unavailable { project_id: format!("id-{slug}"), title: slug.into(), required_by: None, reason: "no version for 1.20.1 on fabric".into() }
    }

    #[test]
    fn a_pinned_file_modrinth_no_longer_lists_is_kept_unless_removed() {
        let before = Lockfile { game_version: "1.20.1".into(), loader: Loader::Fabric, loader_version: None, mods: vec![pinned("qsl"), pinned("doors"), pinned("sodium")], extra_files: vec![] };
        let mut resolution = Resolution { mods: vec![pinned("sodium")], unavailable: vec![missing("qsl"), missing("doors"), missing("brand-new")], conflicts: vec![] };
        keep_pinned_files_modrinth_cannot_relist(&before, &["id-doors".to_string()], &mut resolution);
        let kept: Vec<&str> = resolution.mods.iter().map(|entry| entry.slug.as_str()).collect();
        assert_eq!(kept, vec!["qsl", "sodium"]);
        // a mod the person removed stays gone, and one never pinned is still reported
        let still: Vec<&str> = resolution.unavailable.iter().map(|entry| entry.title.as_str()).collect();
        assert_eq!(still, vec!["doors", "brand-new"]);
    }

    #[test]
    fn an_unmet_dependency_the_pack_always_shipped_without_does_not_block() {
        let before = Lockfile { game_version: "1.20.1".into(), loader: Loader::Fabric, loader_version: None, mods: vec![pinned("doorsmod")], extra_files: vec![] };
        let mut needs_qsl = missing("qsl");
        needs_qsl.required_by = Some("id-doorsmod".into());
        let mut needs_new = missing("newlib");
        needs_new.required_by = Some("id-freshly-added".into());
        let mut resolution = Resolution { mods: vec![pinned("doorsmod"), pinned("freshly-added")], unavailable: vec![needs_qsl, needs_new], conflicts: vec![] };
        keep_pinned_files_modrinth_cannot_relist(&before, &[], &mut resolution);
        // qsl was already missing under the same doorsmod version; newlib is a new problem
        let still: Vec<&str> = resolution.unavailable.iter().map(|entry| entry.title.as_str()).collect();
        assert_eq!(still, vec!["newlib"]);
    }

    #[test]
    fn an_unchanged_mod_keeps_the_sides_and_file_name_the_pack_chose() {
        let mut chosen = pinned("jobs");
        chosen.file_name = "jobs.jar.disabled".into();
        chosen.client_side = SideSupport::Required;
        let mut updated = pinned("sodium");
        updated.version_id = "v-sodium-old".into();
        let before = Lockfile { game_version: "1.20.1".into(), loader: Loader::Fabric, loader_version: None, mods: vec![chosen.clone(), updated], extra_files: vec![] };
        // what modrinth's project data rebuilds: other sides, the plain file name
        let mut rebuilt = pinned("jobs");
        rebuilt.client_side = SideSupport::Unsupported;
        let mut resolution = Resolution { mods: vec![rebuilt, pinned("sodium")], unavailable: vec![], conflicts: vec![] };
        keep_unchanged_entries(&before, &mut resolution);
        assert_eq!(resolution.mods[0], chosen);
        // except who needs it, which describes this revision
        let mut needed = pinned("jobs");
        needed.required_by = Some("id-levelz-addon".into());
        let mut fresh = Resolution { mods: vec![needed], unavailable: vec![], conflicts: vec![] };
        keep_unchanged_entries(&before, &mut fresh);
        assert_eq!(fresh.mods[0].file_name, "jobs.jar.disabled");
        assert_eq!(fresh.mods[0].required_by.as_deref(), Some("id-levelz-addon"));
        // a mod whose version really changed takes the new entry
        assert_eq!(resolution.mods[1].version_id, "v-sodium");
    }

    #[test]
    fn a_removal_that_came_back_says_who_needs_it() {
        let mut levelz = pinned("levelz");
        levelz.title = "LevelZ".into();
        levelz.required_by = Some("id-jobs".into());
        let mut jobs = pinned("jobs");
        jobs.title = "JobsAddon".into();
        let lockfile = Lockfile { game_version: "1.20.1".into(), loader: Loader::Fabric, loader_version: None, mods: vec![jobs, levelz, pinned("sodium")], extra_files: vec![] };
        let kept = kept_removals(&["id-levelz".to_string(), "id-gone".to_string()], &lockfile);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].sentence(), "LevelZ stays: JobsAddon needs it");
    }

    #[test]
    fn switched_off_mods_are_read_from_their_file_names() {
        let mut jobs = pinned("jobs");
        jobs.file_name = "jobsaddon-1.1.6.jar.disabled".into();
        let lockfile = Lockfile { game_version: "1.20.1".into(), loader: Loader::Fabric, loader_version: None, mods: vec![jobs, pinned("sodium")], extra_files: vec![] };
        assert_eq!(switched_off(&lockfile), ["id-jobs".to_string()].into());
    }
}
