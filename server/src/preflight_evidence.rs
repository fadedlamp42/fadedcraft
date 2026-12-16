//! what a pre-flight saw, kept whole.
//!
//! a verdict used to keep an excerpt and throw the rest away with the
//! throwaway server: 40 server lines, the first 60 lines of a client crash
//! report minus every Minecraft frame. on Aged r45 to r49 (12-15) that
//! excerpt was five lines naming no mod, while the report's first frame was
//! `class_742.handler$bge000$badoptimizations$onGetFovModifier`: the answer
//! had been written down and deleted, five times, and three mods were removed
//! on guesses instead.
//!
//! now each side of a pre-flight is written under
//! `<data>/preflights/<pack>/r<revision>/` when its verdict is recorded:
//!
//! - `server.log`: the verification server's log (the newest few thousand lines)
//! - `client.log`: the joining client's `logs/latest.log`
//! - `crash.txt`: the client's crash report, when it wrote one
//!
//! a later verification of the same revision replaces them, like its verdict.
//! Fade and every MCP agent read them with `search_preflight_log`
//! (`fade_preflight.rs`). only the newest revisions of a pack keep theirs.

use std::path::PathBuf;

use crate::config::Config;

pub const SIDES: &[&str] = &["server", "client", "crash"];
/// revisions per pack whose evidence is kept; a 260-mod pack writes about 1 MB per pre-flight
const REVISIONS_KEPT: usize = 30;

fn file_name(side: &str) -> Option<&'static str> {
    match side {
        "server" => Some("server.log"),
        "client" => Some("client.log"),
        "crash" => Some("crash.txt"),
        _ => None,
    }
}

/// pack ids are short ids; anything else could climb out of the folder
fn is_pack_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 40 && id.chars().all(|character| character.is_ascii_alphanumeric() || character == '-')
}

fn pack_directory(config: &Config, pack_id: &str) -> Option<PathBuf> {
    is_pack_id(pack_id).then(|| config.data_directory.join("preflights").join(pack_id))
}

fn directory(config: &Config, pack_id: &str, revision: i64) -> Option<PathBuf> {
    Some(pack_directory(config, pack_id)?.join(format!("r{revision}")))
}

/// forget what an earlier verification of this revision kept, so a new verdict never sits beside an old crash
pub fn start(config: &Config, pack_id: &str, revision: i64) {
    if let Some(folder) = directory(config, pack_id, revision) {
        let _ = std::fs::remove_dir_all(folder);
    }
}

/// keep one side's whole text for a revision; best effort, a full disk never fails a verification
pub fn keep(config: &Config, pack_id: &str, revision: i64, side: &str, text: &str) {
    let (Some(folder), Some(name)) = (directory(config, pack_id, revision), file_name(side)) else { return };
    if text.trim().is_empty() || std::fs::create_dir_all(&folder).is_err() {
        return;
    }
    if let Err(error) = std::fs::write(folder.join(name), text) {
        tracing::warn!(pack_id, revision, side, %error, "could not keep pre-flight evidence");
    }
    prune(config, pack_id);
}

/// which sides a revision has evidence for
pub fn kept(config: &Config, pack_id: &str, revision: i64) -> Vec<&'static str> {
    let Some(folder) = directory(config, pack_id, revision) else { return vec![] };
    SIDES.iter().copied().filter(|side| file_name(side).is_some_and(|name| folder.join(name).is_file())).collect()
}

pub fn read(config: &Config, pack_id: &str, revision: i64, side: &str) -> Option<String> {
    std::fs::read_to_string(directory(config, pack_id, revision)?.join(file_name(side)?)).ok()
}

/// the lines of `text` that hold `contains` (any case; every line when None): how many there are, and the newest `limit`
pub fn search(text: &str, contains: Option<&str>, limit: usize) -> (usize, Vec<String>) {
    let needle = contains.map(str::to_lowercase).filter(|needle| !needle.is_empty());
    let matching: Vec<&str> = text.lines().filter(|line| needle.as_ref().is_none_or(|needle| line.to_lowercase().contains(needle))).collect();
    (matching.len(), matching[matching.len().saturating_sub(limit)..].iter().map(|line| line.to_string()).collect())
}

/// drop the evidence of all but the newest revisions of a pack
fn prune(config: &Config, pack_id: &str) {
    let Some(folder) = pack_directory(config, pack_id) else { return };
    let mut revisions: Vec<i64> = std::fs::read_dir(&folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().to_string_lossy().strip_prefix('r').and_then(|number| number.parse().ok()))
        .collect();
    revisions.sort_unstable();
    for revision in revisions.iter().rev().skip(REVISIONS_KEPT) {
        let _ = std::fs::remove_dir_all(folder.join(format!("r{revision}")));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(data: &std::path::Path) -> Config {
        Config { data_directory: data.to_path_buf(), ..Config::from_environment() }
    }

    #[test]
    fn each_side_is_kept_whole_and_a_new_verification_starts_clean() {
        let data = tempfile::tempdir().unwrap();
        let config = config(data.path());
        keep(&config, "a19419f91d", 49, "crash", "---- Minecraft Crash Report ----\n\tat knot//net.minecraft.class_742.handler$bge000$badoptimizations$onGetFovModifier(class_742.java:5521)\n");
        keep(&config, "a19419f91d", 49, "server", "[01:03:12] [Server thread/INFO]: Starting minecraft server version 1.20.1\n");
        keep(&config, "a19419f91d", 49, "client", "   ");
        assert_eq!(kept(&config, "a19419f91d", 49), vec!["server", "crash"], "an empty side is not kept");
        assert!(read(&config, "a19419f91d", 49, "crash").unwrap().contains("badoptimizations"));
        start(&config, "a19419f91d", 49);
        assert!(kept(&config, "a19419f91d", 49).is_empty());
    }

    #[test]
    fn only_the_newest_revisions_keep_their_evidence_and_ids_cannot_climb_out() {
        let data = tempfile::tempdir().unwrap();
        let config = config(data.path());
        for revision in 1..=(REVISIONS_KEPT as i64 + 3) {
            keep(&config, "pack", revision, "server", "a line");
        }
        assert!(kept(&config, "pack", 3).is_empty());
        assert_eq!(kept(&config, "pack", 4), vec!["server"]);
        keep(&config, "../elsewhere", 1, "server", "a line");
        assert!(!data.path().join("elsewhere").exists());
        assert!(read(&config, "pack", 4, "../../fadedcraft.sqlite3").is_none());
    }

    #[test]
    fn searching_finds_a_word_in_any_case_and_returns_the_newest_lines() {
        let text = "one\nCaused by: java.lang.NullPointerException\ntwo\ncaused by: another\nthree";
        assert_eq!(search(text, Some("CAUSED BY"), 10), (2, vec!["Caused by: java.lang.NullPointerException".to_string(), "caused by: another".to_string()]));
        assert_eq!(search(text, None, 2), (5, vec!["caused by: another".to_string(), "three".to_string()]));
        assert_eq!(search(text, Some("nothing like it"), 10).0, 0);
    }
}
