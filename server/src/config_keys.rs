//! changing named settings in a mod's config file without rewriting the rest
//! of it: `maxGenerationRequestDistance = 4096` becomes `= 1024` on its own
//! line, comments, order and every other value untouched. works for toml,
//! json/json5 and .properties/.cfg lines. the result still passes the file
//! editor's parse check (`files::write`) and lands in its undo history.

/// the line index and the byte range of the value for `key`, when exactly one line sets it
fn locate(text: &str, key: &str) -> Result<(usize, usize, usize), String> {
    let mut found = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let trimmed = line.trim_start();
        if trimmed.starts_with('#') || trimmed.starts_with("//") {
            continue;
        }
        let indent = line.len() - trimmed.len();
        let quoted = trimmed.strip_prefix('"').and_then(|rest| rest.strip_prefix(key)).and_then(|rest| rest.strip_prefix('"'));
        let bare = trimmed.strip_prefix(key).filter(|rest| rest.starts_with([' ', '\t', '=', ':']));
        let Some(rest) = quoted.or(bare) else { continue };
        let after_key = line.len() - rest.len();
        let separator = rest.find(['=', ':']).filter(|at| rest[..*at].trim().is_empty());
        let Some(separator) = separator else { continue };
        let value_start = after_key + separator + 1 + (rest[separator + 1..].len() - rest[separator + 1..].trim_start().len());
        // the value ends before a trailing comma (json) or comment
        let tail = &line[value_start..];
        let mut end = tail.len();
        let mut in_quotes = false;
        for (at, character) in tail.char_indices() {
            if character == '"' {
                in_quotes = !in_quotes;
            }
            if !in_quotes && (character == '#' || (character == ',' && tail[at + 1..].trim().is_empty())) {
                end = at;
                break;
            }
        }
        let value_end = value_start + tail[..end].trim_end().len();
        let _ = indent;
        found.push((index, value_start, value_end));
    }
    match found.len() {
        1 => Ok(found[0]),
        0 => Err(format!("{key} is not set in this file")),
        count => Err(format!("{key} is set on {count} lines; change it in the Files tab instead")),
    }
}

/// the current value of a key, as written ("4096", "\"1.0\"")
pub fn value_of(text: &str, key: &str) -> Result<String, String> {
    let (index, start, end) = locate(text, key)?;
    Ok(text.lines().nth(index).map(|line| line[start..end].to_string()).unwrap_or_default())
}

/// the text with each key's value replaced, everything else byte for byte the same
pub fn set(text: &str, changes: &[(String, String)]) -> Result<String, String> {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    for (key, value) in changes {
        let rebuilt = lines.join("\n");
        let (index, start, end) = locate(&rebuilt, key)?;
        let line = &lines[index];
        lines[index] = format!("{}{}{}", &line[..start], value, &line[end..]);
    }
    let mut out = lines.join("\n");
    if text.ends_with('\n') {
        out.push('\n');
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DH: &str = "[server]\n\t#Comment about maxGenerationRequestDistance = 9\n\tmaxGenerationRequestDistance = 4096\n\trealTimeUpdateDistanceRadiusInChunks = 256\n[threading]\n\tthreadRunTimeRatio = \"1.0\"\n";

    #[test]
    fn a_toml_value_changes_on_its_own_line_and_comments_stay() {
        let changed = set(DH, &[("maxGenerationRequestDistance".into(), "1024".into()), ("threadRunTimeRatio".into(), "\"0.5\"".into())]).unwrap();
        assert_eq!(changed, "[server]\n\t#Comment about maxGenerationRequestDistance = 9\n\tmaxGenerationRequestDistance = 1024\n\trealTimeUpdateDistanceRadiusInChunks = 256\n[threading]\n\tthreadRunTimeRatio = \"0.5\"\n");
        assert_eq!(value_of(DH, "threadRunTimeRatio").unwrap(), "\"1.0\"");
    }

    #[test]
    fn json_keeps_its_commas_and_properties_lines_work() {
        let json = "{\n\t\"healthBase\": 6.0,\n\t\"movementBase\": 0.09\n}\n";
        assert_eq!(set(json, &[("healthBase".into(), "20.0".into())]).unwrap(), "{\n\t\"healthBase\": 20.0,\n\t\"movementBase\": 0.09\n}\n");
        assert_eq!(set("dropLootOnFirstChop=false\n", &[("dropLootOnFirstChop".into(), "true".into())]).unwrap(), "dropLootOnFirstChop=true\n");
    }

    #[test]
    fn a_missing_or_ambiguous_key_is_refused() {
        assert!(set(DH, &[("nope".into(), "1".into())]).unwrap_err().contains("not set"));
        assert!(set("a = 1\n[x]\na = 2\n", &[("a".into(), "3".into())]).unwrap_err().contains("2 lines"));
        // a key that only starts another key's name does not match it
        assert!(set("maxGenerationRequestDistanceExtra = 1\n", &[("maxGenerationRequestDistance".into(), "2".into())]).is_err());
    }
}
