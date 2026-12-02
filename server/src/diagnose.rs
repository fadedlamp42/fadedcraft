//! reading a failed (or struggling) server's log and saying, in plain
//! words, what went wrong and what would fix it.
//!
//! every failure class is one rule in diagnose_rules.rs: a pattern over
//! real log lines, an explanation written for someone who has never run a
//! server, and the fixes on offer. a fix marked `automatic` is one
//! fadedcraft applies by itself (autofix.rs); the others are one click
//! away, because they change what the person chose (removing a mod) or
//! cannot be undone by the next boot (restoring a world).
//!
//! pure: lines and context in, diagnoses out, so every rule is tested
//! against real log lines.

use serde::{Deserialize, Serialize};

use crate::model::{Lockfile, PackMod};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FixAction {
    RaiseMemory { to: String },
    LowerMemory { to: String },
    UseJava { tag: String },
    ChangePort,
    /// boot again unchanged: the failure was outside the pack (a download, the eula)
    Relaunch,
    UpdateLoader,
    AddMod { mod_id: String },
    UpdateMod { project_id: String, title: String },
    /// move a mod to one particular build (offered after a trial boot proved it works)
    PinMod { project_id: String, title: String, version_id: String, version_number: String },
    RemoveMod { project_id: String, title: String },
    /// keep the mod for players but stop installing it on the server
    MakeClientOnly { project_id: String, title: String },
    RemoveStrayFile { file: String },
    SetProperty { key: String, value: String },
    RestoreBackup,
}

impl FixAction {
    /// fixes that write a new pack revision rather than change the server
    pub fn changes_pack(&self) -> bool {
        matches!(
            self,
            FixAction::UpdateLoader
                | FixAction::AddMod { .. }
                | FixAction::UpdateMod { .. }
                | FixAction::PinMod { .. }
                | FixAction::RemoveMod { .. }
                | FixAction::MakeClientOnly { .. }
        )
    }

    /// a stable identity, so autofix never tries the same repair twice
    pub fn key(&self) -> String {
        serde_json::to_string(self).expect("fix serializes")
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fix {
    pub label: String,
    pub action: FixAction,
    pub automatic: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// the server will not come up (or went down) because of this
    Fatal,
    /// the server runs, but this is hurting it
    Warning,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Diagnosis {
    /// the failure class, e.g. "out_of_memory"
    pub id: String,
    pub severity: Severity,
    pub title: String,
    /// what happened and why, for someone who has never run a server
    pub explanation: String,
    /// the log lines that matched
    pub evidence: Vec<String>,
    pub fixes: Vec<Fix>,
}

/// what a rule may know besides the log
pub struct Context<'a> {
    pub lockfile: Option<&'a Lockfile>,
    pub memory: &'a str,
    pub image_tag: &'a str,
    /// the java the game version normally runs on (a too-new java goes straight back to it)
    pub default_image_tag: &'a str,
    pub exit_code: Option<i64>,
    /// fadedcraft asked the server to stop (so exit 137 is the stop timeout, not a kill)
    pub stopping: bool,
}

pub fn diagnose(lines: &[String], context: &Context) -> Vec<Diagnosis> {
    let mut found: Vec<Diagnosis> = Vec::new();
    for rule in crate::diagnose_rules::RULES {
        if let Some(diagnosis) = rule(lines, context) {
            if !found.iter().any(|existing| existing.id == diagnosis.id) {
                found.push(diagnosis);
            }
        }
    }
    found
}

/// the first automatic fix not already tried, across every diagnosis in order
pub fn next_automatic_fix<'a>(diagnoses: &'a [Diagnosis], tried: &[String]) -> Option<(&'a Diagnosis, &'a Fix)> {
    diagnoses.iter().find_map(|diagnosis| {
        diagnosis
            .fixes
            .iter()
            .find(|fix| fix.automatic && !tried.contains(&fix.action.key()))
            .map(|fix| (diagnosis, fix))
    })
}

// ---- helpers the rules share ----

pub const MEMORY_STEPS: &[&str] = &["2G", "3G", "4G", "6G", "8G"];

fn gigabytes(memory: &str) -> u32 {
    memory.trim_end_matches(['G', 'g']).parse().unwrap_or(3)
}

pub fn memory_above(memory: &str) -> Option<String> {
    let current = gigabytes(memory);
    MEMORY_STEPS.iter().find(|step| gigabytes(step) > current).map(|step| step.to_string())
}

pub fn memory_below(memory: &str) -> Option<String> {
    let current = gigabytes(memory);
    MEMORY_STEPS.iter().rev().find(|step| gigabytes(step) < current).map(|step| step.to_string())
}

/// itzg's java image tags, oldest first
pub const JAVA_TAGS: &[(u32, &str)] = &[(8, "java8"), (11, "java11"), (17, "java17"), (21, "java21"), (25, "java25")];

pub fn java_number(tag: &str) -> u32 {
    tag.trim_start_matches("java").parse().unwrap_or(21)
}

/// the oldest image whose java is at least `needed`
pub fn java_at_least(needed: u32) -> Option<&'static str> {
    JAVA_TAGS.iter().find(|(number, _)| *number >= needed).map(|(_, tag)| *tag)
}

pub fn java_below(tag: &str) -> Option<&'static str> {
    let current = java_number(tag);
    JAVA_TAGS.iter().rev().find(|(number, _)| *number < current).map(|(_, tag)| *tag)
}

fn normalized(text: &str) -> String {
    text.chars().filter(|character| character.is_ascii_alphanumeric()).collect::<String>().to_lowercase()
}

/// the pack mod a log calls `token` (a mod id, a slug, a title or a jar name)
pub fn find_mod<'a>(lockfile: Option<&'a Lockfile>, token: &str) -> Option<&'a PackMod> {
    let wanted = normalized(token.trim_end_matches(".jar"));
    if wanted.len() < 3 {
        return None;
    }
    let stripped = |value: &str| {
        let value = normalized(value);
        ["fabric", "forge", "neoforge", "quilt"].iter().fold(value, |value, suffix| value.trim_end_matches(suffix).to_string())
    };
    let mods = &lockfile?.mods;
    mods.iter()
        .find(|entry| normalized(&entry.slug) == wanted || normalized(&entry.title) == wanted)
        .or_else(|| mods.iter().find(|entry| stripped(&entry.slug) == stripped(token) && !stripped(token).is_empty()))
        .or_else(|| mods.iter().find(|entry| wanted.len() >= 4 && normalized(&entry.file_name).starts_with(&wanted)))
}

/// every pack mod a set of lines names, by jar file, "(modid)", "from mod x" or a mixin config
pub fn mods_named_in<'a>(lines: &[String], lockfile: Option<&'a Lockfile>) -> Vec<&'a PackMod> {
    let Some(lockfile) = lockfile else { return vec![] };
    let mut named: Vec<&PackMod> = Vec::new();
    let mut add = |entry: &'a PackMod| {
        if !named.iter().any(|existing| existing.project_id == entry.project_id) {
            named.push(entry);
        }
    };
    for line in lines {
        for entry in &lockfile.mods {
            if line.contains(&entry.file_name) {
                add(entry);
            }
        }
        for token in crate::diagnose_rules::mod_tokens(line) {
            if let Some(entry) = find_mod(Some(lockfile), &token) {
                add(entry);
            }
        }
    }
    named
}

pub fn fix(label: impl Into<String>, action: FixAction, automatic: bool) -> Fix {
    Fix { label: label.into(), action, automatic }
}

pub fn matching(lines: &[String], needles: &[&str]) -> Vec<String> {
    lines.iter().filter(|line| needles.iter().any(|needle| line.contains(needle))).take(8).cloned().collect()
}
