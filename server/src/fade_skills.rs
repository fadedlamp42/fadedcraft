//! what Fade knows about fadedcraft, as skills shared with every agent.
//!
//! each `server/skills/<name>/SKILL.md` is one topic (frontmatter `name` and
//! `description`, then markdown). they are compiled in, so the binary carries
//! them wherever it runs, and used twice from the same text:
//!
//! - Fade's system prompt holds every skill's body (plus the app's glossary),
//!   in deepseek's cache, so he never has to go looking;
//! - `/mcp` serves them through MCP's skills extension (`mcp.rs`), written out
//!   to `<data>/skills/` at startup for rmcp's `SkillCatalog`, and through the
//!   `list_skills` / `read_skill` tools for clients without that extension.
//!
//! a lesson learned on a server becomes an edit here, so Fade and every other
//! agent learn it at once. a test fails if a skill folder is not listed below.

use std::path::{Path, PathBuf};

/// every skill, in the order Fade reads them
const SKILLS: &[(&str, &str)] = &[
    ("fadedcraft-app", include_str!("../skills/fadedcraft-app/SKILL.md")),
    ("idea-to-playing", include_str!("../skills/idea-to-playing/SKILL.md")),
    ("hosting-servers", include_str!("../skills/hosting-servers/SKILL.md")),
    ("changing-a-played-world", include_str!("../skills/changing-a-played-world/SKILL.md")),
    ("when-a-pre-flight-fails", include_str!("../skills/when-a-pre-flight-fails/SKILL.md")),
    ("investigating-servers", include_str!("../skills/investigating-servers/SKILL.md")),
    ("lag-and-rubberbanding", include_str!("../skills/lag-and-rubberbanding/SKILL.md")),
    ("where-mods-run", include_str!("../skills/where-mods-run/SKILL.md")),
    ("what-players-like", include_str!("../skills/what-players-like/SKILL.md")),
];

/// the ui's glossary, read at build time so Fade, agents and the tooltips can never disagree
const GLOSSARY_SOURCE: &str = include_str!("../../web/src/glossary.ts");
pub const GLOSSARY_SKILL: &str = "glossary";

#[derive(Clone, Debug, PartialEq)]
pub struct Skill {
    pub name: String,
    pub description: String,
    /// the markdown after the frontmatter
    pub body: String,
}

/// a SKILL.md's frontmatter fields and body; None when it has no frontmatter
pub fn parse(text: &str) -> Option<Skill> {
    let rest = text.strip_prefix("---\n")?;
    let (frontmatter, body) = rest.split_once("\n---\n")?;
    // values are plain or double-quoted (a description holding ": " must be quoted to stay valid yaml)
    let unquoted = |value: &str| serde_json::from_str::<String>(value).unwrap_or_else(|_| value.to_string());
    let field = |key: &str| frontmatter.lines().find_map(|line| line.strip_prefix(&format!("{key}:")).map(|value| unquoted(value.trim())));
    Some(Skill { name: field("name")?, description: field("description")?, body: body.trim().to_string() })
}

/// "term: short long" lines from web/src/glossary.ts
pub fn glossary_lines(source: &str) -> Vec<String> {
    let entry = regex::Regex::new(r"term: '((?:[^'\\]|\\.)*)',\s*short:\s*'((?:[^'\\]|\\.)*)'(?:,\s*long:\s*'((?:[^'\\]|\\.)*)')?").expect("pattern");
    let plain = |text: &str| text.replace("\\u2019", "'").replace("\\'", "'");
    entry
        .captures_iter(source)
        .map(|found| {
            let long = found.get(3).map(|long| format!(" {}", plain(long.as_str()))).unwrap_or_default();
            format!("- **{}**: {}{long}", plain(&found[1]), plain(&found[2]))
        })
        .collect()
}

fn glossary() -> Skill {
    Skill {
        name: GLOSSARY_SKILL.into(),
        description: "The words fadedcraft's tooltips explain (revision, placement, pre-flight, preview, loader...), in the same wording the app uses.".into(),
        body: format!("## Glossary (the same words the app's tooltips use)\n\n{}", glossary_lines(GLOSSARY_SOURCE).join("\n")),
    }
}

/// every skill, the glossary last
pub fn all() -> Vec<Skill> {
    let mut skills: Vec<Skill> = SKILLS.iter().map(|(name, text)| parse(text).unwrap_or_else(|| panic!("skills/{name}/SKILL.md has no frontmatter"))).collect();
    skills.push(glossary());
    skills
}

pub fn find(name: &str) -> Option<Skill> {
    all().into_iter().find(|skill| skill.name == name)
}

/// what Fade's system prompt carries: every skill's body, in order
pub fn for_prompt() -> String {
    all().iter().map(|skill| skill.body.as_str()).collect::<Vec<_>>().join("\n\n")
}

fn as_file(skill: &Skill) -> String {
    format!("---\nname: {}\ndescription: {}\n---\n\n{}\n", skill.name, serde_json::Value::String(skill.description.clone()), skill.body)
}

/// write every skill under `directory` (replacing what was there), for rmcp's SkillCatalog
pub fn write_to(directory: &Path) -> std::io::Result<PathBuf> {
    if directory.exists() {
        std::fs::remove_dir_all(directory)?;
    }
    for skill in all() {
        let folder = directory.join(&skill.name);
        std::fs::create_dir_all(&folder)?;
        std::fs::write(folder.join("SKILL.md"), as_file(&skill))?;
    }
    Ok(directory.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_skill_folder_is_compiled_in_under_its_own_name() {
        let folders: std::collections::BTreeSet<String> = std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/skills"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        let listed: std::collections::BTreeSet<String> = SKILLS.iter().map(|(name, _)| name.to_string()).collect();
        assert_eq!(folders, listed, "a folder under server/skills is missing from SKILLS, or the other way round");
        for (name, text) in SKILLS {
            let skill = parse(text).expect("frontmatter");
            assert_eq!(&skill.name, name, "the frontmatter name matches the folder (MCP requires it)");
            assert!(skill.description.len() > 40, "{name} says when to use it");
            assert!(skill.name.chars().all(|character| character.is_ascii_lowercase() || character.is_ascii_digit() || character == '-'));
        }
    }

    #[test]
    fn written_skills_load_as_an_mcp_catalog() {
        let directory = tempfile::tempdir().unwrap();
        let root = write_to(&directory.path().join("skills")).unwrap();
        let catalog = rmcp::handler::server::skill_catalog::SkillCatalog::from_dir(&root).expect("valid catalog");
        let names: Vec<String> = catalog.skills().iter().map(|skill| skill.name().to_string()).collect();
        assert_eq!(names.len(), SKILLS.len() + 1);
        assert!(names.contains(&"glossary".to_string()) && names.contains(&"where-mods-run".to_string()));
    }

    #[test]
    fn the_player_crash_lesson_reaches_every_agent() {
        let text = find("where-mods-run").unwrap().body;
        assert!(text.contains("aged-r21") && text.contains("fresh instance"));
        assert!(!text.contains("needed Essential"), "the disproved theory is gone");
    }
}
