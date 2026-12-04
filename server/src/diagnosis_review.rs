//! diagnoses as a person sees them on a server page: warnings they have
//! already read and marked as seen are folded away, and an "Update X" fix is
//! dropped when X already runs the newest build for its Minecraft version and
//! loader, since pressing it could change nothing.
//!
//! the rules in `diagnose*.rs` stay pure (log lines in, diagnoses out); this
//! is the async half that asks the database and Modrinth.

use std::collections::HashSet;
use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;
use sha1::{Digest, Sha1};

use crate::diagnose::{Diagnosis, FixAction, Severity};
use crate::model::Lockfile;
use crate::modrinth::Version;
use crate::state::AppState;

#[derive(Clone, Debug, Serialize)]
pub struct Reviewed {
    #[serde(flatten)]
    pub diagnosis: Diagnosis,
    /// set on warnings only: what "mark as seen" remembers for the pack
    pub key: Option<String>,
    /// a warning this pack's owner already read and marked as seen
    pub seen: bool,
}

/// "[22:33:07] [Server thread/WARN]: Mixin apply..." -> "Mixin apply...", so a key survives restarts
fn without_timestamp(line: &str) -> &str {
    static PREFIX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\[[^\]]*\] \[[^\]]*\]: ").expect("static regex"));
    PREFIX.find(line).map(|found| &line[found.end()..]).unwrap_or(line).trim()
}

/// the same warning about the same lines gets the same key; a new skipped patch gets a new one and shows again
pub fn warning_key(diagnosis: &Diagnosis) -> String {
    let mut lines: Vec<&str> = diagnosis.evidence.iter().map(|line| without_timestamp(line)).filter(|line| !line.is_empty()).collect();
    lines.sort_unstable();
    lines.dedup();
    let digest: String = Sha1::digest(lines.join("\n").as_bytes()).iter().take(6).map(|byte| format!("{byte:02x}")).collect();
    format!("{}:{digest}", diagnosis.id)
}

/// the explanation without its sentences promising a newer build, which the next sentence rules out
pub fn without_newer_build_hope(explanation: &str) -> String {
    explanation.split_inclusive(". ").filter(|sentence| !sentence.contains("newer build")).collect::<String>().trim_end().to_string()
}

/// the build an "Update" would move to: the newest release, else the newest of anything (the resolver's choice)
pub fn update_target(versions: &[Version]) -> Option<&Version> {
    let newest_release = versions.iter().filter(|version| version.version_type == "release").max_by(|a, b| a.date_published.cmp(&b.date_published));
    newest_release.or_else(|| versions.iter().max_by(|a, b| a.date_published.cmp(&b.date_published)))
}

/// whether the pack's pinned build of a project is already what an update would pick
async fn already_newest(state: &AppState, lockfile: &Lockfile, project_id: &str) -> bool {
    let Some(pinned) = lockfile.mods.iter().find(|entry| entry.project_id == project_id) else { return false };
    let Ok(versions) = state.modrinth.compatible_versions(project_id, &lockfile.game_version, lockfile.loader.modrinth_name()).await else { return false };
    update_target(&versions).is_some_and(|target| target.id == pinned.version_id)
}

pub async fn review(state: &AppState, pack_id: Option<&str>, lockfile: Option<&Lockfile>, diagnoses: Vec<Diagnosis>) -> Vec<Reviewed> {
    let seen: HashSet<String> = pack_id.and_then(|id| state.database.seen_warnings(id).ok()).unwrap_or_default();
    let mut reviewed = Vec::new();
    for mut diagnosis in diagnoses {
        if let Some(lockfile) = lockfile {
            let mut newest_titles = Vec::new();
            let mut kept = Vec::new();
            for fix in diagnosis.fixes {
                if let FixAction::UpdateMod { project_id, title } = &fix.action {
                    if already_newest(state, lockfile, project_id).await {
                        newest_titles.push(title.clone());
                        continue;
                    }
                }
                kept.push(fix);
            }
            diagnosis.fixes = kept;
            if !newest_titles.is_empty() {
                diagnosis.explanation = format!("{} {} already runs the newest build for this Minecraft version, so there is nothing to update to.", without_newer_build_hope(&diagnosis.explanation), newest_titles.join(" and "));
            }
        }
        let key = (diagnosis.severity == Severity::Warning).then(|| warning_key(&diagnosis));
        let is_seen = key.as_ref().is_some_and(|key| seen.contains(key));
        reviewed.push(Reviewed { diagnosis, key, seen: is_seen });
    }
    reviewed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn warning(evidence: &[&str]) -> Diagnosis {
        Diagnosis { id: "mixin_skipped".into(), severity: Severity::Warning, title: String::new(), explanation: String::new(), evidence: evidence.iter().map(|line| line.to_string()).collect(), fixes: vec![] }
    }

    #[test]
    fn a_warning_keeps_its_key_across_restarts_and_a_new_patch_gets_a_new_one() {
        // necronomicon's two skipped patches, as the aged server logged them on two different boots
        let first = warning(&[
            "[19:05:43] [main/WARN]: Mixin apply for mod necronomicon failed necronomicon-common.mixins.json:item.AnimatedItemNameMixin",
            "[19:05:44] [main/WARN]: Mixin apply for mod necronomicon failed necronomicon-common.mixins.json:client.DebugScreenMixin",
        ]);
        let later = warning(&[
            "[22:33:01] [main/WARN]: Mixin apply for mod necronomicon failed necronomicon-common.mixins.json:client.DebugScreenMixin",
            "[22:33:00] [main/WARN]: Mixin apply for mod necronomicon failed necronomicon-common.mixins.json:item.AnimatedItemNameMixin",
        ]);
        assert_eq!(warning_key(&first), warning_key(&later));
        assert!(warning_key(&first).starts_with("mixin_skipped:"));
        let other = warning(&["[22:33:00] [main/WARN]: Mixin apply for mod lithium failed lithium.mixins.json:SomethingElse"]);
        assert_ne!(warning_key(&first), warning_key(&other));
    }

    #[test]
    fn the_newer_build_hope_goes_when_the_newest_build_is_already_there() {
        let skipped = "One patch did not fit, so it was skipped. Usually harmless: at most one small feature is missing. A newer build may fix it.";
        assert_eq!(without_newer_build_hope(skipped), "One patch did not fit, so it was skipped. Usually harmless: at most one small feature is missing.");
        let failed = "One patch no longer fits. A newer build of the mod often fixes it; otherwise it has to go.";
        assert_eq!(without_newer_build_hope(failed), "One patch no longer fits.");
    }

    fn version(id: &str, kind: &str, date: &str) -> Version {
        serde_json::from_value(serde_json::json!({
            "id": id, "project_id": "p", "name": id, "version_number": id, "version_type": kind,
            "game_versions": ["1.20.1"], "loaders": ["fabric"], "date_published": date, "files": [], "dependencies": []
        }))
        .unwrap()
    }

    #[test]
    fn an_update_would_pick_the_newest_release_before_any_beta() {
        let versions = vec![version("old", "release", "2024-01-16T00:00:00Z"), version("newest", "release", "2024-10-01T00:00:00Z"), version("beta", "beta", "2024-12-01T00:00:00Z")];
        assert_eq!(update_target(&versions).unwrap().id, "newest");
        let only_betas = vec![version("b1", "beta", "2024-01-01T00:00:00Z"), version("b2", "beta", "2024-02-01T00:00:00Z")];
        assert_eq!(update_target(&only_betas).unwrap().id, "b2");
        assert!(update_target(&[]).is_none());
    }
}
