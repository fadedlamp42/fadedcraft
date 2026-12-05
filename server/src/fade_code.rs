//! Fade reads fadedcraft's own source, read-only: list a folder, search for a
//! phrase, read part of a file. it explains how the app actually behaves,
//! where the guide only says what it does.
//!
//! only files git tracks can be read, and a path must match one exactly, so
//! built output, node_modules, the database, logs and any key file are out of
//! reach whatever path is asked for. nothing is written and nothing runs except
//! `git ls-files` itself. the checkout is the one the running binary was built
//! from (the service's working directory, or FADEDCRAFT_SOURCE).

use std::path::Path;

use serde::Deserialize;
use serde_json::{json, Value};

use crate::fade_tools::Outcome;
use crate::state::AppState;

const MAX_LINES: usize = 200;
const MAX_CHARACTERS: usize = 12_000;
const MAX_HITS: usize = 40;
/// files bigger than this are not searched or read (lockfiles, generated data)
const MAX_FILE_BYTES: u64 = 512 * 1024;

fn refused(reason: impl Into<String>) -> Outcome {
    Outcome { for_model: json!({ "error": reason.into() }).to_string(), card: None }
}

fn said(value: Value) -> Outcome {
    Outcome { for_model: value.to_string(), card: None }
}

/// the files git tracks in the checkout, or None when it is not a git checkout
pub fn tracked_files(source: &Path) -> Option<Vec<String>> {
    let output = std::process::Command::new("git").arg("-C").arg(source).args(["ls-files", "-z"]).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let files: Vec<String> = output.stdout.split(|byte| *byte == 0).filter(|name| !name.is_empty()).map(|name| String::from_utf8_lossy(name).into_owned()).collect();
    (!files.is_empty()).then_some(files)
}

/// whether Fade gets the code tools at all
pub fn available(state: &AppState) -> bool {
    tracked_files(&state.config.source_directory).is_some()
}

pub fn definitions() -> Vec<Value> {
    let text = |what: &str| json!({ "type": "string", "description": what });
    let tool = |name: &str, description: &str, properties: Value, required: &[&str]| {
        json!({ "type": "function", "function": { "name": name, "description": description,
            "parameters": { "type": "object", "properties": properties, "required": required } } })
    };
    vec![
        tool("list_code", "List fadedcraft's own source files and folders in one folder (read-only). server/src is the Rust backend, web/src the React app. Start here to find where something lives.",
            json!({ "folder": text("folder path inside the repository, e.g. server/src; empty for the top") }), &[]),
        tool("search_code", "Find where a word or phrase appears in fadedcraft's source (case-insensitive), as file:line with the line. Use it to check how a feature really behaves before explaining it.",
            json!({ "phrase": text("the text to find, e.g. HOLD_LIMIT or 'nothing changed'"), "folder": text("optional folder to search in") }), &["phrase"]),
        tool("read_code", "Read up to 200 lines of one fadedcraft source file (read-only), with line numbers.",
            json!({ "path": text("file path from list_code or search_code"), "start_line": { "type": "integer", "description": "first line to read, 1 when left out" } }), &["path"]),
    ]
}

pub fn handles(name: &str) -> bool {
    matches!(name, "list_code" | "search_code" | "read_code")
}

#[derive(Deserialize, Default)]
struct ListArgs {
    #[serde(default)]
    folder: String,
}

#[derive(Deserialize)]
struct SearchArgs {
    phrase: String,
    #[serde(default)]
    folder: String,
}

#[derive(Deserialize)]
struct ReadArgs {
    path: String,
    start_line: Option<usize>,
}

fn folder_prefix(folder: &str) -> String {
    let trimmed = folder.trim().trim_matches('/');
    if trimmed.is_empty() || trimmed == "." { String::new() } else { format!("{trimmed}/") }
}

/// the files and folders directly inside `folder`
pub fn list(files: &[String], folder: &str) -> Value {
    let prefix = folder_prefix(folder);
    let mut folders: Vec<String> = Vec::new();
    let mut entries: Vec<String> = Vec::new();
    for file in files.iter().filter(|file| file.starts_with(&prefix)) {
        let rest = &file[prefix.len()..];
        match rest.split_once('/') {
            Some((child, _)) => {
                let child = format!("{child}/");
                if !folders.contains(&child) {
                    folders.push(child);
                }
            }
            None => entries.push(rest.to_string()),
        }
    }
    json!({ "folder": if prefix.is_empty() { "(top)".to_string() } else { prefix }, "folders": folders, "files": entries })
}

/// every line containing `phrase` (case-insensitive), as "path:line: text"
pub fn search(source: &Path, files: &[String], phrase: &str, folder: &str) -> Value {
    let needle = phrase.to_lowercase();
    let prefix = folder_prefix(folder);
    let mut hits: Vec<String> = Vec::new();
    let mut more = false;
    for file in files.iter().filter(|file| file.starts_with(&prefix)) {
        let path = source.join(file);
        if std::fs::metadata(&path).map(|meta| meta.len() > MAX_FILE_BYTES).unwrap_or(true) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        for (number, line) in text.lines().enumerate() {
            if line.to_lowercase().contains(&needle) {
                if hits.len() == MAX_HITS {
                    more = true;
                    break;
                }
                hits.push(format!("{file}:{}: {}", number + 1, line.trim().chars().take(160).collect::<String>()));
            }
        }
        if more {
            break;
        }
    }
    json!({ "phrase": phrase, "hits": hits, "more_not_shown": more })
}

/// up to MAX_LINES lines of one tracked file, numbered
pub fn read(source: &Path, files: &[String], path: &str, start_line: usize) -> Result<Value, String> {
    let path = path.trim().trim_start_matches("./");
    if !files.iter().any(|file| file == path) {
        return Err(format!("{path} is not a tracked source file; use list_code or search_code to find one"));
    }
    let full = source.join(path);
    if std::fs::metadata(&full).map(|meta| meta.len() > MAX_FILE_BYTES).unwrap_or(true) {
        return Err(format!("{path} is too big to read"));
    }
    let text = std::fs::read_to_string(&full).map_err(|_| format!("{path} is not text"))?;
    let lines: Vec<&str> = text.lines().collect();
    let start = start_line.max(1);
    let mut shown = String::new();
    let mut last = start - 1;
    for (index, line) in lines.iter().enumerate().skip(start - 1).take(MAX_LINES) {
        let numbered = format!("{:>5}  {line}\n", index + 1);
        if shown.len() + numbered.len() > MAX_CHARACTERS {
            break;
        }
        shown.push_str(&numbered);
        last = index + 1;
    }
    Ok(json!({ "path": path, "lines": format!("{start}-{last} of {}", lines.len()), "text": shown, "more": last < lines.len() }))
}

pub async fn run(state: &AppState, name: &str, arguments: &str) -> Outcome {
    let source = &state.config.source_directory;
    let Some(files) = tracked_files(source) else { return refused("the source is not available on this machine") };
    let parse = |arguments: &str| serde_json::from_str::<Value>(arguments).unwrap_or(Value::Null);
    match name {
        "list_code" => {
            let args: ListArgs = serde_json::from_value(parse(arguments)).unwrap_or_default();
            said(list(&files, &args.folder))
        }
        "search_code" => match serde_json::from_value::<SearchArgs>(parse(arguments)) {
            Ok(args) if args.phrase.trim().len() >= 2 => said(search(source, &files, args.phrase.trim(), &args.folder)),
            Ok(_) => refused("search for at least two characters"),
            Err(error) => refused(format!("bad arguments: {error}")),
        },
        "read_code" => match serde_json::from_value::<ReadArgs>(parse(arguments)) {
            Ok(args) => read(source, &files, &args.path, args.start_line.unwrap_or(1)).map(said).unwrap_or_else(refused),
            Err(error) => refused(format!("bad arguments: {error}")),
        },
        other => refused(format!("{other} is not a code tool")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checkout() -> (tempfile::TempDir, Vec<String>) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("server/src")).unwrap();
        std::fs::write(root.join("server/src/wake.rs"), "pub const HOLD_LIMIT: u64 = 75;\nfn other() {}\n").unwrap();
        std::fs::write(root.join("README.md"), "fadedcraft\n").unwrap();
        // never tracked: a key file next to the code
        std::fs::write(root.join(".env"), "FADEDCRAFT_EXA_KEY=secret\n").unwrap();
        let git = |args: &[&str]| assert!(std::process::Command::new("git").arg("-C").arg(root).args(args).output().unwrap().status.success());
        git(&["init", "-q"]);
        git(&["add", "server/src/wake.rs", "README.md"]);
        let files = tracked_files(root).unwrap();
        (dir, files)
    }

    #[test]
    fn only_tracked_files_are_listed_and_readable() {
        let (dir, files) = checkout();
        assert_eq!(files, vec!["README.md", "server/src/wake.rs"]);
        assert_eq!(list(&files, ""), json!({ "folder": "(top)", "folders": ["server/"], "files": ["README.md"] }));
        assert_eq!(list(&files, "server/src/")["files"], json!(["wake.rs"]));
        for sneaky in [".env", "../.env", "server/src/../../.env", "/etc/passwd"] {
            assert!(read(dir.path(), &files, sneaky, 1).is_err(), "{sneaky}");
        }
        let wake = read(dir.path(), &files, "./server/src/wake.rs", 1).unwrap();
        assert!(wake["text"].as_str().unwrap().contains("    1  pub const HOLD_LIMIT"));
        assert_eq!(wake["lines"], "1-2 of 2");
    }

    #[test]
    fn search_finds_lines_case_insensitively_and_never_in_untracked_files() {
        let (dir, files) = checkout();
        assert_eq!(search(dir.path(), &files, "hold_limit", "")["hits"], json!(["server/src/wake.rs:1: pub const HOLD_LIMIT: u64 = 75;"]));
        assert_eq!(search(dir.path(), &files, "secret", "")["hits"], json!([]));
        assert_eq!(search(dir.path(), &files, "fadedcraft", "server")["hits"], json!([]), "folder narrows the search");
    }

    #[test]
    fn a_read_starts_where_asked_and_says_what_is_left() {
        let (dir, mut files) = checkout();
        let long: String = (1..=450).map(|n| format!("line {n}\n")).collect();
        std::fs::write(dir.path().join("long.txt"), long).unwrap();
        files.push("long.txt".into());
        let middle = read(dir.path(), &files, "long.txt", 201).unwrap();
        assert_eq!(middle["lines"], "201-400 of 450");
        assert_eq!(middle["more"], true);
    }
}
