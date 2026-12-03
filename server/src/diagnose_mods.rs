//! the failure classes that come down to a particular mod: missing or
//! mismatched dependencies, client-only mods on a server, clashes, broken
//! patches, duplicates, and the mod a crash report suspects.

use std::sync::LazyLock;

use regex::Regex;

use crate::diagnose::*;
use crate::diagnose_rules::diagnosis;

pub fn client_only_mod(lines: &[String], context: &Context) -> Option<Diagnosis> {
    let evidence: Vec<String> = lines
        .iter()
        .filter(|line| {
            line.contains("invalid dist DEDICATED_SERVER")
                || line.contains("in environment type SERVER")
                || ((line.contains("net/minecraft/client/") || line.contains("net.minecraft.client."))
                    && (line.contains("NoClassDefFoundError") || line.contains("ClassNotFoundException") || line.contains("Mixin")))
        })
        .take(6)
        .cloned()
        .collect();
    if evidence.is_empty() {
        return None;
    }
    let suspects = mods_named_in(lines, context.lockfile);
    let only_one = suspects.len() == 1;
    let fixes = suspects
        .iter()
        .map(|entry| {
            fix(
                format!("Keep {} for players, skip it on the server", entry.title),
                FixAction::MakeClientOnly { project_id: entry.project_id.clone(), title: entry.title.clone() },
                only_one,
            )
        })
        .collect();
    diagnosis(
        "client_only_mod",
        "A mod meant only for players' computers was loaded on the server",
        "Some mods change only what you see (graphics, menus, minimaps) and use parts of Minecraft that a server does not have. Its author did not mark it client-only, so the server tried to load it and crashed. Marking it client-only keeps it in the pack for players and leaves it off the server.".into(),
        evidence,
        fixes,
    )
}

static FABRIC_MISSING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"requires (?:any version|version [^,]+?) of (?:mod )?'?([A-Za-z0-9_\-.]+)'?(?: \([a-z0-9_\-]+\))?,? which is missing").unwrap()
});

static FABRIC_INSTALL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*-? ?Install ([A-Za-z0-9_\-.]+),").unwrap());

pub fn fabric_missing_dependency(lines: &[String], _: &Context) -> Option<Diagnosis> {
    let mut ids: Vec<String> = Vec::new();
    let mut evidence = Vec::new();
    for line in lines {
        if let Some(id) = FABRIC_MISSING.captures(line).or_else(|| FABRIC_INSTALL.captures(line)).map(|c| c[1].to_string()) {
            evidence.push(line.clone());
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
    }
    if ids.is_empty() {
        return None;
    }
    let fixes = ids.iter().map(|id| fix(format!("Add {id}"), FixAction::AddMod { mod_id: id.clone() }, true)).collect();
    diagnosis(
        "missing_dependency",
        "A mod needs another mod that is not in the pack",
        format!("Mods often build on library mods (a dependency). {} is required but missing, usually because the mod's page did not list it. Adding it fixes the boot.", ids.join(", ")),
        evidence,
        fixes,
    )
}

static FABRIC_WRONG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:Mod '([^']+)' \(([a-z0-9_\-]+)\) \S+ )?requires (?:any version|version (.+?)) of (?:mod )?'?([A-Za-z0-9_\-.]+)'?(?: \([a-z0-9_\-]+\))?,? but only the wrong version is present").unwrap()
});

static FABRIC_REPLACE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"Replace mod '[^']+' \(([a-z0-9_\-]+)\)").unwrap());

pub fn fabric_wrong_version(lines: &[String], context: &Context) -> Option<Diagnosis> {
    let mut fixes: Vec<Fix> = Vec::new();
    let mut evidence = Vec::new();
    let mut add = |candidate: Fix| {
        if !fixes.iter().any(|existing| existing.action == candidate.action) {
            fixes.push(candidate);
        }
    };
    for line in lines {
        let (requirer, dependency) = match (FABRIC_WRONG.captures(line), FABRIC_REPLACE.captures(line)) {
            (Some(captures), _) => (captures.get(2).map(|m| m.as_str().to_string()), captures[4].to_string()),
            (None, Some(captures)) => (None, captures[1].to_string()),
            _ => continue,
        };
        evidence.push(line.clone());
        match dependency.as_str() {
            "fabricloader" | "quilt_loader" => add(fix("Use the newest stable loader build", FixAction::UpdateLoader, true)),
            "java" => {
                if let Some(tag) = java_at_least(java_number(context.image_tag) + 1) {
                    add(fix(format!("Run on {tag}"), FixAction::UseJava { tag: tag.into() }, true));
                }
            }
            "minecraft" => {
                if let Some(entry) = requirer.as_deref().and_then(|id| find_mod(context.lockfile, id)) {
                    add(fix(format!("Update {}", entry.title), FixAction::UpdateMod { project_id: entry.project_id.clone(), title: entry.title.clone() }, true));
                    add(fix(format!("Remove {}", entry.title), FixAction::RemoveMod { project_id: entry.project_id.clone(), title: entry.title.clone() }, false));
                }
            }
            other => {
                if let Some(entry) = find_mod(context.lockfile, other) {
                    add(fix(format!("Update {}", entry.title), FixAction::UpdateMod { project_id: entry.project_id.clone(), title: entry.title.clone() }, true));
                }
                if let Some(entry) = requirer.as_deref().and_then(|id| find_mod(context.lockfile, id)) {
                    add(fix(format!("Update {}", entry.title), FixAction::UpdateMod { project_id: entry.project_id.clone(), title: entry.title.clone() }, true));
                }
            }
        }
    }
    if evidence.is_empty() {
        return None;
    }
    diagnosis(
        "wrong_dependency_version",
        "A mod needs a different version of something in the pack",
        "Mods state which versions of other mods (and of the loader and Minecraft) they work with. One of them found the right thing at the wrong version. Updating the one that is out of date usually fixes it.".into(),
        evidence.into_iter().take(8).collect(),
        fixes,
    )
}

static FORGE_DEPENDENCY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"Mod ID: '([a-z0-9_\-]+)', Requested by: '([a-z0-9_\-]+)', Expected range: '([^']*)', Actual version: '([^']*)'").unwrap()
});

pub fn forge_dependency(lines: &[String], context: &Context) -> Option<Diagnosis> {
    let mut fixes: Vec<Fix> = Vec::new();
    let mut evidence = Vec::new();
    for line in lines {
        let Some(captures) = FORGE_DEPENDENCY.captures(line) else { continue };
        evidence.push(line.clone());
        let (dependency, requirer, missing) = (&captures[1], &captures[2], &captures[4] == "[MISSING]");
        let candidate = match (dependency, missing) {
            ("forge" | "neoforge", _) => Some(fix("Use the newest stable loader build", FixAction::UpdateLoader, true)),
            ("minecraft", _) => find_mod(context.lockfile, requirer).map(|entry| fix(format!("Remove {} (it is for another Minecraft)", entry.title), FixAction::RemoveMod { project_id: entry.project_id.clone(), title: entry.title.clone() }, false)),
            (_, true) => Some(fix(format!("Add {dependency}"), FixAction::AddMod { mod_id: dependency.into() }, true)),
            (_, false) => find_mod(context.lockfile, dependency)
                .map(|entry| fix(format!("Update {}", entry.title), FixAction::UpdateMod { project_id: entry.project_id.clone(), title: entry.title.clone() }, true)),
        };
        if let Some(candidate) = candidate.filter(|candidate| !fixes.iter().any(|existing| existing.action == candidate.action)) {
            fixes.push(candidate);
        }
    }
    if evidence.is_empty() {
        return None;
    }
    diagnosis(
        "forge_dependency",
        "A mod's required mods are missing or the wrong version",
        "Forge checks every mod's list of required mods before starting. At least one is missing, or present at a version outside the range the mod asked for. The lines below name each one.".into(),
        evidence.into_iter().take(8).collect(),
        fixes,
    )
}

static FABRIC_REMOVE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"Remove mod '([^']+)' \(([a-z0-9_\-]+)\)").unwrap());

static INCOMPATIBLE_PAIR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"Mod '([^']+)' \(([a-z0-9_\-]+)\).* is incompatible with .*?'?([a-z0-9_\-]+)'?(?: \(|,|$)").unwrap());

pub fn incompatible_mods(lines: &[String], context: &Context) -> Option<Diagnosis> {
    let evidence = matching(lines, &["is incompatible with", "Remove mod '", "incompatible mod set"]);
    if evidence.is_empty() {
        return None;
    }
    let mut fixes: Vec<Fix> = Vec::new();
    for line in &evidence {
        let ids: Vec<String> = FABRIC_REMOVE
            .captures(line)
            .map(|captures| vec![captures[2].to_string()])
            .or_else(|| INCOMPATIBLE_PAIR.captures(line).map(|captures| vec![captures[2].to_string(), captures[3].to_string()]))
            .unwrap_or_default();
        for entry in ids.iter().filter_map(|id| find_mod(context.lockfile, id)) {
            let candidate = fix(format!("Remove {}", entry.title), FixAction::RemoveMod { project_id: entry.project_id.clone(), title: entry.title.clone() }, false);
            if !fixes.iter().any(|existing| existing.action == candidate.action) {
                fixes.push(candidate);
            }
        }
    }
    diagnosis(
        "incompatible_mods",
        "Two mods refuse to run together",
        "A mod declared that it does not work alongside another mod in the pack. Only one of them can stay, and which one is your call, so fadedcraft does not pick for you. Removing either fixes the boot.".into(),
        evidence,
        fixes,
    )
}

pub fn duplicate_mods(lines: &[String], context: &Context) -> Option<Diagnosis> {
    let evidence = matching(lines, &["Duplicate mods found", "Found duplicate mods", "is provided by multiple", "Duplicate mod"]);
    if evidence.is_empty() {
        return None;
    }
    static JAR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"([\w.+\-]+\.jar)").unwrap());
    let in_pack = |file: &str| context.lockfile.map(|lockfile| lockfile.mods.iter().any(|entry| entry.file_name == file)).unwrap_or(true);
    let mut strays: Vec<String> = lines
        .iter()
        .flat_map(|line| JAR.captures_iter(line).map(|captures| captures[1].to_string()).collect::<Vec<_>>())
        .filter(|file| !in_pack(file))
        .collect();
    strays.dedup();
    let fixes = strays.iter().map(|file| fix(format!("Delete the extra copy {file}"), FixAction::RemoveStrayFile { file: file.clone() }, true)).collect();
    diagnosis(
        "duplicate_mods",
        "The same mod is installed twice",
        "Two jar files provide the same mod, usually because an imported modpack shipped its own copy next to the one the pack pins. The loader refuses to guess which one to use. Deleting the copy that is not part of the pack fixes it.".into(),
        evidence,
        fixes,
    )
}

/// a mod's patch did not fit. fatal when mixin itself aborts (a transformer
/// error crashes the game as the class loads). a `/WARN]` "Mixin apply for
/// mod X failed" with no transformer error is an optional patch the mod
/// marked non-required: it was skipped, the game kept going, and the r3 Aged
/// server ran for hours with one (Necronomicon). that is a warning, and its
/// fixes are offered, never applied automatically.
pub fn mixin_failure(lines: &[String], context: &Context) -> Option<Diagnosis> {
    let evidence = matching(lines, &["Mixin apply for mod", "MixinApplyError", "InvalidInjectionException", "MixinTransformerError", "Mixin transformation of"]);
    if evidence.is_empty() {
        return None;
    }
    let aborted = evidence.iter().any(|line| ["MixinTransformerError", "Mixin transformation of", "MixinApplyError"].iter().any(|marker| line.contains(marker)));
    let only_skipped = !aborted && evidence.iter().any(|line| line.contains("Mixin apply for mod") && line.contains("/WARN]"));
    let suspects = mods_named_in(&evidence, context.lockfile);
    let fixes = suspects
        .iter()
        .flat_map(|entry| {
            [
                fix(format!("Update {}", entry.title), FixAction::UpdateMod { project_id: entry.project_id.clone(), title: entry.title.clone() }, !only_skipped),
                fix(format!("Remove {}", entry.title), FixAction::RemoveMod { project_id: entry.project_id.clone(), title: entry.title.clone() }, false),
            ]
        })
        .collect();
    if only_skipped {
        return Some(Diagnosis {
            id: "mixin_skipped".into(),
            severity: Severity::Warning,
            title: "A mod skipped one of its optional patches".into(),
            explanation: "Mods work by patching Minecraft's own code as it loads (these patches are called mixins). One patch did not fit, but the mod marked it optional, so it was skipped and the game kept running. Usually harmless: at most one small feature of that mod is missing. A newer build may fix it.".into(),
            evidence,
            fixes,
        });
    }
    diagnosis(
        "mixin_failure",
        "A mod could not patch Minecraft",
        "Many mods work by patching Minecraft's own code as it loads (these patches are called mixins). One patch no longer fits, usually because the mod was built for a slightly different version of Minecraft or clashes with another mod's patch. A newer build of the mod often fixes it; otherwise it has to go.".into(),
        evidence,
        fixes,
    )
}

pub fn suspected_mods(lines: &[String], context: &Context) -> Option<Diagnosis> {
    let start = lines.iter().position(|line| line.contains("Suspected Mod"))?;
    let evidence: Vec<String> = lines[start..].iter().take(6).cloned().collect();
    let suspects = mods_named_in(&evidence, context.lockfile);
    if suspects.is_empty() {
        return None;
    }
    let fixes = suspects
        .iter()
        .flat_map(|entry| {
            [
                fix(format!("Update {}", entry.title), FixAction::UpdateMod { project_id: entry.project_id.clone(), title: entry.title.clone() }, true),
                fix(format!("Remove {}", entry.title), FixAction::RemoveMod { project_id: entry.project_id.clone(), title: entry.title.clone() }, false),
            ]
        })
        .collect();
    let names: Vec<&str> = suspects.iter().map(|entry| entry.title.as_str()).collect();
    diagnosis(
        "crash_suspect",
        "Minecraft crashed, and it names a suspect",
        format!("The crash report points at {} as the mod whose code was running when the game crashed. A newer build often fixes it.", names.join(", ")),
        evidence,
        fixes,
    )
}
