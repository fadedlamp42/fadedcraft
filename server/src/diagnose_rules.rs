//! the failure classes fadedcraft recognizes, most specific first. each rule
//! reads the log lines and returns at most one diagnosis.

use std::sync::LazyLock;

use regex::Regex;

use crate::diagnose::*;

type Rule = fn(&[String], &Context) -> Option<Diagnosis>;

pub const RULES: &[Rule] = &[
    eula,
    port_in_use,
    download_failed,
    loader_build_missing,
    java_too_old,
    java_too_new,
    out_of_memory,
    killed_by_the_system,
    crate::diagnose_mods::client_only_mod,
    crate::diagnose_mods::fabric_missing_dependency,
    crate::diagnose_mods::fabric_wrong_version,
    crate::diagnose_mods::forge_dependency,
    crate::diagnose_mods::incompatible_mods,
    crate::diagnose_mods::duplicate_mods,
    crate::diagnose_crashes::mod_crashed_starting,
    crate::diagnose_crashes::crashed_in_a_mods_patch,
    crate::diagnose_mods::mixin_failure,
    watchdog,
    world_unreadable,
    crate::diagnose_mods::suspected_mods,
    lagging,
];

pub fn diagnosis(id: &str, title: &str, explanation: String, evidence: Vec<String>, fixes: Vec<Fix>) -> Option<Diagnosis> {
    Some(Diagnosis { id: id.into(), severity: Severity::Fatal, title: title.into(), explanation, evidence, fixes })
}

static TOKEN_PATTERNS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        r"from mod ([a-z0-9_\-]+)",
        r"Mod '[^']+' \(([a-z0-9_\-]+)\)",
        r"Mixin \[([a-z0-9_\-]+?)[.\-](?:common\.)?mixins\.json",
        r"([a-z0-9_\-]+)\.mixins\.json",
        r"Mod File: \S*/([^/\s]+\.jar)",
        r"Failure message: [^(]+\(([a-z0-9_\-]+)\)",
        r"Mod ID: '([a-z0-9_\-]+)'",
        r"Requested by: '([a-z0-9_\-]+)'",
        r"^\s*([A-Za-z][\w ']+?) \(([a-z0-9_\-]+)\), Version",
    ]
    .iter()
    .map(|pattern| Regex::new(pattern).expect("token pattern compiles"))
    .collect()
});

/// mod ids, jar names and titles a log line mentions
pub fn mod_tokens(line: &str) -> Vec<String> {
    TOKEN_PATTERNS
        .iter()
        .flat_map(|pattern| pattern.captures_iter(line).flat_map(|captures| captures.iter().skip(1).flatten().map(|m| m.as_str().to_string()).collect::<Vec<_>>()))
        .collect()
}

fn eula(lines: &[String], _: &Context) -> Option<Diagnosis> {
    let evidence = matching(lines, &["You need to agree to the EULA"]);
    if evidence.is_empty() {
        return None;
    }
    diagnosis(
        "eula",
        "Mojang's license was not accepted",
        "Every Minecraft server has to accept Mojang's EULA (the license for running the game) before it starts. fadedcraft accepts it for you; booting again writes the acceptance.".into(),
        evidence,
        vec![fix("Accept the EULA and boot again", FixAction::Relaunch, true)],
    )
}

fn port_in_use(lines: &[String], _: &Context) -> Option<Diagnosis> {
    let evidence = matching(lines, &["FAILED TO BIND TO PORT", "Failed to bind to port", "Address already in use"]);
    if evidence.is_empty() {
        return None;
    }
    diagnosis(
        "port_in_use",
        "Another program is using this server's port",
        "A port is the numbered door players connect through. Something else on this computer already holds this server's door, so it could not open. Moving the server to a free port fixes it; the join address changes accordingly.".into(),
        evidence,
        vec![fix("Move the server to a free port", FixAction::ChangePort, true)],
    )
}

fn download_failed(lines: &[String], _: &Context) -> Option<Diagnosis> {
    let network = ["Connection reset", "timed out", "UnknownHostException", "Premature EOF", "SSLHandshakeException", "502 Bad Gateway", "503 Service", "Connection refused", "Failed to download", "failed to download"];
    let evidence: Vec<String> = lines
        .iter()
        .filter(|line| (line.starts_with("[init]") || line.contains("mc-image-helper")) && network.iter().any(|needle| line.contains(needle)))
        .take(6)
        .cloned()
        .collect();
    if evidence.is_empty() {
        return None;
    }
    diagnosis(
        "download_failed",
        "A download failed while installing",
        "Before the game starts, the server downloads Minecraft, the mod loader and every mod. One of those downloads broke off (the network or the download site hiccuped). Nothing is wrong with the pack; trying again usually works.".into(),
        evidence,
        vec![fix("Try the install again", FixAction::Relaunch, true)],
    )
}

fn loader_build_missing(lines: &[String], _: &Context) -> Option<Diagnosis> {
    let evidence: Vec<String> = lines
        .iter()
        .filter(|line| line.starts_with("[init]") && line.contains("ERROR") && line.to_lowercase().contains("loader"))
        .take(4)
        .cloned()
        .collect();
    if evidence.is_empty() {
        return None;
    }
    diagnosis(
        "loader_build_missing",
        "The pinned mod loader build could not be installed",
        "The pack pins an exact build of its mod loader (the program that loads mods into Minecraft). That build could not be found or installed. Moving the pack to the newest stable build of the same loader fixes it and changes nothing else.".into(),
        evidence,
        vec![fix("Use the newest stable loader build", FixAction::UpdateLoader, true)],
    )
}

static CLASS_VERSION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"class file version (\d+)(?:\.0)?").unwrap());

fn java_too_old(lines: &[String], context: &Context) -> Option<Diagnosis> {
    let evidence = matching(lines, &["UnsupportedClassVersionError", "compiled by a more recent version of the Java Runtime"]);
    if evidence.is_empty() {
        return None;
    }
    let needed = evidence
        .iter()
        .filter_map(|line| CLASS_VERSION.captures(line))
        .filter_map(|captures| captures[1].parse::<u32>().ok())
        .max()
        .map(|class_version| class_version.saturating_sub(44))
        .unwrap_or(java_number(context.image_tag) + 1);
    let fixes = java_at_least(needed)
        .filter(|tag| *tag != context.image_tag)
        .map(|tag| vec![fix(format!("Run on {tag}"), FixAction::UseJava { tag: tag.into() }, true)])
        .unwrap_or_default();
    diagnosis(
        "java_too_old",
        "This server's Java is too old for a mod",
        format!("Minecraft runs on Java, and each mod is built for a minimum Java version. Something here needs Java {needed} or newer, but the server runs {}. Switching the server to a newer Java fixes it.", context.image_tag),
        evidence,
        fixes,
    )
}

fn java_too_new(lines: &[String], context: &Context) -> Option<Diagnosis> {
    let evidence = matching(lines, &["Unsupported class file major version", "cannot be cast to class java.net.URLClassLoader"]);
    if evidence.is_empty() {
        return None;
    }
    let usual_is_older = java_number(context.default_image_tag) < java_number(context.image_tag);
    let target = if usual_is_older { Some(context.default_image_tag) } else { java_below(context.image_tag) };
    let fixes = target.map(|tag| vec![fix(format!("Run on {tag}"), FixAction::UseJava { tag: tag.into() }, true)]).unwrap_or_default();
    diagnosis(
        "java_too_new",
        "This server's Java is too new for its mod loader",
        format!("Older mod loaders can only read Java up to a certain version, and this one does not understand {}. Running the server on an older Java fixes it.", context.image_tag),
        evidence,
        fixes,
    )
}

fn out_of_memory(lines: &[String], context: &Context) -> Option<Diagnosis> {
    let evidence = matching(lines, &["java.lang.OutOfMemoryError", "insufficient memory for the Java Runtime"]);
    if evidence.is_empty() {
        return None;
    }
    let fixes = memory_above(context.memory)
        .map(|to| vec![fix(format!("Give it {to} of memory"), FixAction::RaiseMemory { to }, true)])
        .unwrap_or_default();
    diagnosis(
        "out_of_memory",
        "The server ran out of memory",
        format!("Every mod needs some memory (RAM), and this server was given {}. That was not enough to hold the game and all its mods. Giving it more fixes it; past 8G, the pack has more mods than this computer can comfortably run.", context.memory),
        evidence,
        fixes,
    )
}

fn killed_by_the_system(lines: &[String], context: &Context) -> Option<Diagnosis> {
    if context.exit_code != Some(137) || context.stopping || lines.iter().any(|line| line.contains("OutOfMemoryError")) {
        return None;
    }
    let fixes = memory_below(context.memory)
        .map(|to| vec![fix(format!("Ask for {to} instead"), FixAction::LowerMemory { to }, false)])
        .unwrap_or_default();
    diagnosis(
        "killed_by_the_system",
        "The computer stopped the server to free memory",
        "The server was killed from outside (exit code 137): the computer ran low on memory and ended the biggest program. That usually means several servers are running at once, or this one asks for more memory than the computer has free. Stop other servers, or ask for less memory.".into(),
        vec!["exit code 137 (killed)".into()],
        fixes,
    )
}

fn watchdog(lines: &[String], context: &Context) -> Option<Diagnosis> {
    let evidence = matching(lines, &["A single server tick took", "Considering it to be crashed", "ServerHangWatchdog"]);
    if evidence.is_empty() {
        return None;
    }
    let mut fixes = vec![fix("Turn off the freeze watchdog", FixAction::SetProperty { key: "max-tick-time".into(), value: "-1".into() }, true)];
    if let Some(to) = memory_above(context.memory) {
        fixes.push(fix(format!("Give it {to} of memory"), FixAction::RaiseMemory { to }, false));
    }
    diagnosis(
        "watchdog",
        "The server froze for a minute and stopped itself",
        "Minecraft has a watchdog: if one game tick takes over 60 seconds, it assumes the server is stuck and shuts it down. Big modpacks can legitimately take that long while generating a new world. Turning the watchdog off lets it finish; if it keeps freezing after the world exists, it needs more memory or fewer mods.".into(),
        evidence,
        fixes,
    )
}

fn world_unreadable(lines: &[String], _: &Context) -> Option<Diagnosis> {
    let evidence = matching(lines, &["Failed to load level", "Exception reading", "Failed to read level", "level.dat is corrupted", "Failed to load data for world"]);
    if evidence.is_empty() {
        return None;
    }
    diagnosis(
        "world_unreadable",
        "The world's save files could not be read",
        "The world on disk is damaged or was saved by mods that are no longer in the pack. fadedcraft will not touch a world on its own. Restoring the latest backup brings back the last good copy; the damaged one is kept beside it.".into(),
        evidence,
        vec![fix("Restore the latest backup", FixAction::RestoreBackup, false)],
    )
}

fn lagging(lines: &[String], context: &Context) -> Option<Diagnosis> {
    let evidence = matching(lines, &["Can't keep up!"]);
    if lines.iter().filter(|line| line.contains("Can't keep up!")).count() < 3 {
        return None;
    }
    let mut fixes = vec![fix("Simulate less of the world (distance 6)", FixAction::SetProperty { key: "simulation-distance".into(), value: "6".into() }, false)];
    if let Some(to) = memory_above(context.memory) {
        fixes.push(fix(format!("Give it {to} of memory"), FixAction::RaiseMemory { to }, false));
    }
    Some(Diagnosis {
        id: "lagging".into(),
        severity: Severity::Warning,
        title: "The server is falling behind".into(),
        explanation: "Minecraft runs 20 ticks a second; \"Can't keep up\" means it is running slower than that, which players feel as lag. Simulating fewer chunks around players or giving it more memory helps.".into(),
        evidence,
        fixes,
    })
}

#[cfg(test)]
#[path = "diagnose_tests.rs"]
mod tests;
