//! DeepSeek sometimes writes its tool calls as text in its own markup ("DSML")
//! instead of returning them as `tool_calls`; nothing runs and the person sees
//! the raw markup. Seen on Aged (12-05) after a long investigation: a reply
//! ending in three invokes (get_dependencies, propose_server_settings,
//! propose_config_change) that never became cards. This turns that markup into
//! ordinary tool calls so the chat loop runs them, and keeps the words before it.

use regex::Regex;
use serde_json::{json, Value};
use std::sync::LazyLock;

/// the bars around DSML are fullwidth (｜), sometimes doubled; ascii bars are accepted too
const BARS: &str = r"[｜|]+\s*DSML\s*[｜|]+\s*";

static INVOKE: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r#"(?s)<{BARS}invoke\s+name="([^"]+)"\s*>(.*?)</{BARS}invoke>"#)).expect("invoke pattern"));
static PARAMETER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r#"(?s)<{BARS}parameter\s+name="([^"]+)"(?:\s+string="(true|false)")?\s*>(.*?)</{BARS}parameter>"#)).expect("parameter pattern"));
static FIRST_TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"<{BARS}")).expect("tag pattern"));

/// the words before the markup, and the calls it describes in the `tool_calls` shape;
/// None when the text holds no complete invoke
pub fn calls_written_as_text(content: &str) -> Option<(String, Vec<Value>)> {
    let calls: Vec<Value> = INVOKE
        .captures_iter(content)
        .enumerate()
        .map(|(index, invoke)| {
            let arguments: serde_json::Map<String, Value> = PARAMETER
                .captures_iter(&invoke[2])
                .map(|parameter| {
                    let raw = parameter[3].trim();
                    // string="false" marks a json value (numbers, objects); anything unparseable stays text
                    let value = match parameter.get(2).map(|flag| flag.as_str()) {
                        Some("false") => serde_json::from_str(raw).unwrap_or_else(|_| Value::String(raw.to_string())),
                        _ => Value::String(raw.to_string()),
                    };
                    (parameter[1].to_string(), value)
                })
                .collect();
            json!({ "id": format!("dsml-{index}"), "type": "function", "function": { "name": &invoke[1], "arguments": Value::Object(arguments).to_string() } })
        })
        .collect();
    if calls.is_empty() {
        return None;
    }
    Some((words_before_markup(content), calls))
}

/// the text before any DSML markup, trimmed; the whole text when there is none
pub fn words_before_markup(content: &str) -> String {
    FIRST_TAG.find(content).map_or(content, |tag| &content[..tag.start()]).trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// the reply Fade gave on Aged, byte for byte in its markup
    const AGED_REPLY: &str = "Both mods check out. Let me confirm the dependency picture for removing Noisium, then propose the settings files first.\n\n<｜｜DSML｜｜ calls>\n<｜｜DSML｜｜ invoke name=\"get_dependencies\">\n<｜｜DSML｜｜ parameter name=\"pack_id\" string=\"true\">a19419f91d</｜｜DSML｜｜ parameter>\n<｜｜DSML｜｜ parameter name=\"mod\" string=\"true\">KuNKN7d2</｜｜DSML｜｜ parameter>\n</｜｜DSML｜｜ invoke>\n<｜｜DSML｜｜ invoke name=\"propose_server_settings\">\n<｜｜DSML｜｜ parameter name=\"server_id\" string=\"true\">d9fe4449a8</｜｜DSML｜｜ parameter>\n<｜｜DSML｜｜ parameter name=\"settings\" string=\"false\">{\"sync-chunk-writes\": \"false\"}</｜｜DSML｜｜ parameter>\n</｜｜DSML｜｜ invoke>\n<｜｜DSML｜｜ invoke name=\"propose_config_change\">\n<｜｜DSML｜｜ parameter name=\"file\" string=\"true\">config/DistantHorizons.toml</｜｜DSML｜｜ parameter>\n<｜｜DSML｜｜ parameter name=\"changes\" string=\"false\">{\"maxGenerationRequestDistance\": 1024, \"threadRunTimeRatio\": \"0.5\"}</｜｜DSML｜｜ parameter>\n</｜｜DSML｜｜ invoke>\n</｜｜DSML｜｜ calls>";

    #[test]
    fn calls_written_as_markup_become_tool_calls() {
        let (words, calls) = calls_written_as_text(AGED_REPLY).expect("three calls");
        assert_eq!(words, "Both mods check out. Let me confirm the dependency picture for removing Noisium, then propose the settings files first.");
        let names: Vec<&str> = calls.iter().map(|call| call["function"]["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["get_dependencies", "propose_server_settings", "propose_config_change"]);
        let settings: Value = serde_json::from_str(calls[1]["function"]["arguments"].as_str().unwrap()).unwrap();
        assert_eq!(settings, json!({ "server_id": "d9fe4449a8", "settings": { "sync-chunk-writes": "false" } }));
        let changes: Value = serde_json::from_str(calls[2]["function"]["arguments"].as_str().unwrap()).unwrap();
        assert_eq!(changes["changes"]["maxGenerationRequestDistance"], 1024);
        assert_eq!(calls[0]["id"], "dsml-0");
    }

    #[test]
    fn ordinary_replies_are_left_alone() {
        assert!(calls_written_as_text("Logs drop when the tree falls :3").is_none());
        // an unfinished invoke is not a call
        assert!(calls_written_as_text("<｜DSML｜invoke name=\"list_servers\">").is_none());
    }

    #[test]
    fn markup_left_in_a_final_reply_is_cut_away() {
        assert_eq!(words_before_markup("\n\n<｜｜DSML｜｜ calls>\n<｜｜DSML｜｜ invoke name=\"list_servers\">\n</｜｜DSML｜｜ invoke>\n</｜｜DSML｜｜ calls>"), "");
        assert_eq!(words_before_markup("Import r22. <｜DSML｜ calls>"), "Import r22.");
        assert_eq!(words_before_markup("Plain words :3"), "Plain words :3");
    }
}
