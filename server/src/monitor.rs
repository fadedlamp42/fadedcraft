//! reading a server's log as it streams: which phase it is in, whether it
//! came up, and when it fails, the lines that say why.
//!
//! the classifier is pure (line in, observation out) so every rule is
//! tested against real log lines below; servers.rs feeds it the container's
//! output and keeps the resulting state.

use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    /// the container is being created or its image pulled
    Preparing,
    /// itzg's init is downloading the server jar, the loader, the pack
    Installing,
    /// the jvm is up and minecraft is loading mods and the world
    Starting,
    /// "Done (x)s!" was logged: the server accepts players
    Ready,
    /// a fatal error was logged or the process exited before ready
    Crashed,
    Stopped,
    /// stopped to free its memory after nobody was on; fadedcraft answers on its port and wakes it on a join
    Sleeping,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Observation {
    Phase(Phase),
    Ready { boot_seconds: f64 },
    Fatal { reason: String },
    Player { name: String, joined: bool },
    Nothing,
}

static DONE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"Done \(([\d.,]+)s\)! For help").unwrap());
static JOINED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\]: (\w{3,16}) joined the game").unwrap());
static LEFT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\]: (\w{3,16}) left the game").unwrap());

/// substrings that mean the server will not come up, each with the
/// sentence shown to the person reading the verdict
const FATAL_PATTERNS: &[(&str, &str)] = &[
    ("Incompatible mods found!", "fabric found incompatible mods"),
    ("Mod resolution failed", "fabric could not resolve the mod set"),
    ("Missing or unsupported mandatory dependencies", "forge: a required dependency is missing or the wrong version"),
    ("LoadingFailedException", "forge failed while loading mods"),
    ("ModLoadingException", "a mod threw while loading"),
    ("Unsupported class file major version", "the java version is too old for a mod or the server"),
    ("UnsupportedClassVersionError", "the java version is too old for a mod or the server"),
    ("java.lang.OutOfMemoryError", "the server ran out of memory"),
    ("Exception in server tick loop", "the server crashed while running"),
    ("This crash report has been saved to", "minecraft wrote a crash report"),
    ("Failed to start the minecraft server", "minecraft refused to start"),
    ("Failed to bind to port", "the port is already in use"),
    ("You need to agree to the EULA", "the eula was not accepted"),
    ("is not a valid version", "that minecraft version does not exist"),
];

/// a line that by itself means the server will not come up
pub fn is_fatal_line(line: &str) -> bool {
    FATAL_PATTERNS.iter().any(|(needle, _)| line.contains(needle))
}

pub fn classify(line: &str) -> Observation {
    if let Some(captures) = DONE.captures(line) {
        let seconds = captures[1].replace(',', ".").parse().unwrap_or(0.0);
        return Observation::Ready { boot_seconds: seconds };
    }
    if let Some((_, reason)) = FATAL_PATTERNS.iter().find(|(needle, _)| line.contains(needle)) {
        return Observation::Fatal { reason: (*reason).to_string() };
    }
    // itzg's own fatal exits: "[init] ERROR ..." / "[mc-image-helper] ... ERROR"
    if (line.starts_with("[init]") || line.contains("mc-image-helper")) && line.contains("ERROR") {
        return Observation::Fatal { reason: line.trim().to_string() };
    }
    if let Some(captures) = JOINED.captures(line) {
        return Observation::Player { name: captures[1].to_string(), joined: true };
    }
    if let Some(captures) = LEFT.captures(line) {
        return Observation::Player { name: captures[1].to_string(), joined: false };
    }
    if line.starts_with("[init]") || line.contains("mc-image-helper") {
        return Observation::Phase(Phase::Installing);
    }
    if line.contains("Starting minecraft server version")
        || line.contains("Loading Minecraft")
        || (line.contains("Loading ") && line.contains(" mods:"))
        || line.contains("ModLauncher running")
    {
        return Observation::Phase(Phase::Starting);
    }
    Observation::Nothing
}

/// lines worth showing beside a crash verdict: the fatal line and the
/// error-ish lines around it
pub fn is_error_line(line: &str) -> bool {
    line.contains("ERROR")
        || line.contains("Exception")
        || line.contains("FATAL")
        || line.contains("Caused by")
        || FATAL_PATTERNS.iter().any(|(needle, _)| line.contains(needle))
        || (line.trim_start().starts_with("- ") && (line.contains("requires") || line.contains("Mod '")))
}

static LOADED_MOD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*-+ ([a-z0-9_.\-]+) (\S+)$").unwrap());

/// fabric/quilt's "Loading N mods:" list entries: "\t- sodium 0.6.0"
pub fn loaded_mod(line: &str) -> Option<String> {
    LOADED_MOD.captures(line).map(|captures| format!("{} {}", &captures[1], &captures[2]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn done_line_means_ready_with_boot_time() {
        let line = r#"[12:00:01] [Server thread/INFO]: Done (7.351s)! For help, type "help""#;
        assert_eq!(classify(line), Observation::Ready { boot_seconds: 7.351 });
    }

    #[test]
    fn fabric_incompatibility_is_fatal() {
        let line = "[main/ERROR]: Incompatible mods found!";
        assert!(matches!(classify(line), Observation::Fatal { .. }));
    }

    #[test]
    fn java_mismatch_is_named() {
        let line = "java.lang.UnsupportedClassVersionError: net/minecraft/server/Main has been compiled by a more recent version";
        assert_eq!(
            classify(line),
            Observation::Fatal { reason: "the java version is too old for a mod or the server".into() }
        );
    }

    #[test]
    fn itzg_init_lines_mean_installing() {
        assert_eq!(classify("[init] Resolving type given MODRINTH"), Observation::Phase(Phase::Installing));
        assert!(matches!(classify("[init] ERROR: failed to download pack"), Observation::Fatal { .. }));
    }

    #[test]
    fn players_are_tracked() {
        let line = "[12:01:00] [Server thread/INFO]: fadedlamp joined the game";
        assert_eq!(classify(line), Observation::Player { name: "fadedlamp".into(), joined: true });
    }

    #[test]
    fn loaded_mod_lines_are_not_errors() {
        assert_eq!(loaded_mod("\t- lithium 0.15.4+mc1.21.1"), Some("lithium 0.15.4+mc1.21.1".into()));
        assert!(!is_error_line("\t- lithium 0.15.4+mc1.21.1"));
        assert!(is_error_line("\t - Mod 'Sodium' (sodium) 0.6 requires fabricloader 0.17"));
    }

    #[test]
    fn starting_lines() {
        assert_eq!(
            classify("[Server thread/INFO]: Starting minecraft server version 1.21.1"),
            Observation::Phase(Phase::Starting)
        );
        assert_eq!(classify("random chatter"), Observation::Nothing);
    }
}
