//! before fadedcraft suggests removing a mod you chose, it proves the removal
//! (or something gentler) actually makes the pack boot.
//!
//! when a verification ends broken and the only fixes left remove mods, each
//! suspect mod is tried, gentlest first, on the throwaway server without
//! writing anything: other builds of the same mod, then the pack without it.
//! the first option that boots ends that mod's trials. every result is
//! recorded on the verdict as a tested option, and nothing is applied: a person
//! approves one with a click, which writes it as the next revision.

use serde::{Deserialize, Serialize};

use crate::changes::{propose, Edit};
use crate::diagnose::{Diagnosis, FixAction};
use crate::model::{Lockfile, Pack, Revision, Server, VerificationStatus};
use crate::state::AppState;

/// boots spent on trials per verification; each is a real server start
const MAX_TRIAL_BOOTS: usize = 4;
/// other builds of a suspect mod tried before its removal is
const OTHER_BUILDS_TRIED: usize = 2;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TestedOption {
    pub label: String,
    /// what approving it writes (a pin to another build, or a removal)
    pub action: FixAction,
    pub boots: bool,
    /// why it did not boot, or what it costs ("Create Addons would go too")
    pub note: String,
}

/// the mods the remaining (manual) fixes would remove, in the order they were suggested
pub fn removal_suspects(diagnoses: &[Diagnosis]) -> Vec<(String, String)> {
    let mut suspects: Vec<(String, String)> = Vec::new();
    for fix in diagnoses.iter().flat_map(|diagnosis| &diagnosis.fixes) {
        if let FixAction::RemoveMod { project_id, title } = &fix.action {
            if !suspects.iter().any(|(id, _)| id == project_id) {
                suspects.push((project_id.clone(), title.clone()));
            }
        }
    }
    suspects
}

/// run the trials for every suspect, gentlest option first, within MAX_TRIAL_BOOTS
pub async fn run(state: &AppState, pack: &Pack, base: &Revision, server: &Server, diagnoses: &[Diagnosis]) -> Vec<TestedOption> {
    let mut results: Vec<TestedOption> = Vec::new();
    let mut boots = 0;
    for (project_id, title) in removal_suspects(diagnoses) {
        for option in options_for(state, base, &project_id, &title).await {
            if boots >= MAX_TRIAL_BOOTS {
                return results;
            }
            let Some((lockfile, cost)) = candidate(state, base, &option).await else { continue };
            state.hosting.note(&server.id, format!("[fadedcraft] trying, without saving anything: {}", option.label)).await;
            boots += 1;
            let candidate_revision = Revision { lockfile, ..base.clone() };
            let verdict = crate::verify::boot_once(&state.hosting, pack, &candidate_revision, server).await;
            // a trial only asks whether it boots; free its memory before the next one
            let _ = state.hosting.stop(&server.id).await;
            let boots_now = verdict.status == VerificationStatus::Verified;
            let note = if boots_now { cost } else { verdict.reason.unwrap_or_else(|| "still does not boot".into()) };
            results.push(TestedOption { label: option.label, action: option.action, boots: boots_now, note });
            if boots_now {
                break; // a gentler option worked; removing it is not worth a boot
            }
        }
    }
    results
}

struct Option_ {
    label: String,
    action: FixAction,
}

/// other builds of the mod for this target (newest first, not the pinned one), then its removal
async fn options_for(state: &AppState, base: &Revision, project_id: &str, title: &str) -> Vec<Option_> {
    let lockfile = &base.lockfile;
    let current = lockfile.mods.iter().find(|entry| entry.project_id == project_id).map(|entry| entry.version_id.clone());
    let builds = state
        .modrinth
        .compatible_versions(project_id, &lockfile.game_version, lockfile.loader.modrinth_name())
        .await
        .unwrap_or_default();
    let mut options: Vec<Option_> = builds
        .into_iter()
        .filter(|version| Some(&version.id) != current.as_ref())
        .take(OTHER_BUILDS_TRIED)
        .map(|version| Option_ {
            label: format!("{title} {} instead", version.version_number),
            action: FixAction::PinMod { project_id: project_id.into(), title: title.into(), version_id: version.id, version_number: version.version_number },
        })
        .collect();
    options.push(Option_ { label: format!("the pack without {title}"), action: FixAction::RemoveMod { project_id: project_id.into(), title: title.into() } });
    options
}

/// the lockfile an option would produce (nothing written), and what it costs besides the mod itself
async fn candidate(state: &AppState, base: &Revision, option: &Option_) -> Option<(Lockfile, String)> {
    let edit = match &option.action {
        FixAction::PinMod { project_id, version_id, .. } => Edit { pin: [(project_id.clone(), version_id.clone())].into(), ..Default::default() },
        FixAction::RemoveMod { project_id, .. } => Edit { remove: vec![project_id.clone()], ..Default::default() },
        _ => return None,
    };
    let proposal = propose(&state.modrinth, &state.http, Some(&base.lockfile), &edit, None).await.ok()?;
    if !proposal.resolution.is_clean() || proposal.diff.is_empty() {
        return None;
    }
    let also_removed: Vec<&str> = proposal.diff.removed.iter().filter(|entry| entry.required_by.is_none()).map(|entry| entry.title.as_str()).collect();
    let cost = match (&option.action, also_removed.len()) {
        (FixAction::RemoveMod { title, .. }, count) if count > 1 => format!("removes {} (everything that needed {title} goes with it)", also_removed.join(", ")),
        (FixAction::RemoveMod { .. }, _) => "boots without it".into(),
        _ => "boots with this build".into(),
    };
    Some((proposal.lockfile, cost))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnose::{Fix, Severity};

    #[test]
    fn suspects_come_from_removal_fixes_once_each() {
        let removal = |id: &str| Fix { label: format!("Remove {id}"), action: FixAction::RemoveMod { project_id: id.into(), title: id.into() }, automatic: false };
        let diagnosis = |fixes: Vec<Fix>| Diagnosis { id: "x".into(), severity: Severity::Fatal, title: String::new(), explanation: String::new(), evidence: vec![], fixes };
        let found = removal_suspects(&[diagnosis(vec![removal("a"), removal("b")]), diagnosis(vec![removal("a")])]);
        assert_eq!(found.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), vec!["a", "b"]);
    }
}
