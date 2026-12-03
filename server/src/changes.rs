//! turning an edit ("add sodium", "move to 1.21.4", "restore r2") into the
//! next revision's lockfile, and describing how two lockfiles differ.

use std::collections::{BTreeMap, HashMap};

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
}

impl Diff {
    pub fn is_empty(&self) -> bool {
        self.target_changed.is_none() && self.added.is_empty() && self.removed.is_empty() && self.changed.is_empty()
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
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Proposal {
    pub lockfile: Lockfile,
    pub resolution: Resolution,
    pub diff: Diff,
    pub message: String,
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
        return Ok(Proposal { lockfile: restored, resolution, diff, message });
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
    let resolution = resolve(source, &game_version, loader, &chosen, &pins).await?;
    let same_target = before.game_version == game_version && before.loader == loader;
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
    Ok(Proposal { lockfile, resolution, diff, message })
}
