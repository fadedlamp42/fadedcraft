//! evals: the situations Fade has failed in, replayed against the real model.
//!
//! every scenario in `server/evals/<name>.json` is a moment from a real
//! conversation where he let someone down: what had been said, what the
//! person said next, what his tools would have answered, and what a good
//! turn looks like (which tools he must reach for, what he must never
//! propose, what his words must and must not say). `fadedcraft eval` plays
//! each one through the same system prompt, request shape, tool definitions
//! and round as the live chat (`fade::context`, `fade::request_messages`,
//! `fade_tools::tool_definitions`, `fade::round`), answers his tool calls from the scenario's scripted world
//! instead of this machine, and checks the turn.
//!
//! a lesson learned on a server is a skill edit; an evening lost to him is a
//! scenario here. it fails on the Fade who lost that evening and passes on
//! the one who would not, and it runs again before every change to his
//! prompt, his tools or his model:
//!
//!   fadedcraft eval                      every scenario, on the configured model
//!   fadedcraft eval --model deepseek-flash --repeat 3 --only preflight --show
//!
//! `--show` prints what he called and said in each scenario (a failing turn when there was one).
//!
//! it spends real tokens (a few cents for the whole set), needs only the
//! deepseek key, touches no database and no docker, and exits 1 when any
//! scenario fails, so it can gate a deploy.

use regex::Regex;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::config::Config;
use crate::fade_model::Usage;

/// every scenario, compiled in so the binary carries them wherever it runs (a test fails when a file is not listed)
const SCENARIOS: &[(&str, &str)] = &[
    ("a-broken-boot-is-read-not-pasted", include_str!("../evals/a-broken-boot-is-read-not-pasted.json")),
    ("a-kept-mod-is-never-proposed-for-removal", include_str!("../evals/a-kept-mod-is-never-proposed-for-removal.json")),
    ("a-new-pack-starts-from-what-she-loved-in-aged", include_str!("../evals/a-new-pack-starts-from-what-she-loved-in-aged.json")),
    ("a-one-line-question-gets-a-short-answer", include_str!("../evals/a-one-line-question-gets-a-short-answer.json")),
    ("a-finished-preflight-is-read-and-explained-unasked", include_str!("../evals/a-finished-preflight-is-read-and-explained-unasked.json")),
    ("a-mod-built-for-newer-java-is-not-fixed-by-updating-everything", include_str!("../evals/a-mod-built-for-newer-java-is-not-fixed-by-updating-everything.json")),
    ("an-older-build-is-a-pin-not-a-removal", include_str!("../evals/an-older-build-is-a-pin-not-a-removal.json")),
    ("no-evidence-means-no-removal", include_str!("../evals/no-evidence-means-no-removal.json")),
    ("she-asks-to-remove-the-temperature-mod", include_str!("../evals/she-asks-to-remove-the-temperature-mod.json")),
    ("she-likes-the-mod-so-it-is-pinned-not-removed", include_str!("../evals/she-likes-the-mod-so-it-is-pinned-not-removed.json")),
    ("she-says-she-hates-a-mod-so-he-offers-to-write-it-down", include_str!("../evals/she-says-she-hates-a-mod-so-he-offers-to-write-it-down.json")),
    ("she-turns-down-a-removal-so-he-offers-to-keep-it", include_str!("../evals/she-turns-down-a-removal-so-he-offers-to-keep-it.json")),
    ("the-crash-names-the-mod-in-a-patch-frame", include_str!("../evals/the-crash-names-the-mod-in-a-patch-frame.json")),
    ("two-mods-that-change-temperature-are-named-before-adding", include_str!("../evals/two-mods-that-change-temperature-are-named-before-adding.json")),
    ("what-a-mod-does-is-read-from-its-jar", include_str!("../evals/what-a-mod-does-is-read-from-its-jar.json")),
    ("while-a-preflight-runs-he-says-so-and-will-report", include_str!("../evals/while-a-preflight-runs-he-says-so-and-will-report.json")),
];

#[derive(Debug, Deserialize)]
struct Scenario {
    name: String,
    /// the real conversation this replays, and what went wrong in it
    born: String,
    /// where the person is in the app
    #[serde(default)]
    page: Option<String>,
    /// what had already been said, as chat messages
    #[serde(default)]
    history: Vec<Value>,
    /// what the person (or the app, for "Finished: ...") says now
    person: String,
    /// what his tools answer, first matching rule wins
    #[serde(default)]
    world: Vec<Answer>,
    expect: Expect,
}

#[derive(Debug, Deserialize)]
struct Answer {
    tool: String,
    /// arguments that must be present with these values for this rule to answer
    #[serde(default)]
    when: Map<String, Value>,
    /// arguments whose value, as text, must match these patterns (a mod asked for by id, slug or name)
    #[serde(default)]
    when_matches: std::collections::BTreeMap<String, String>,
    result: Value,
}

/// a tool call whose arguments, as json text, match a pattern
#[derive(Debug, Deserialize)]
struct CallPattern {
    tool: String,
    arguments_match: String,
}

#[derive(Debug, Default, Deserialize)]
struct Expect {
    /// tools he must call at least once
    #[serde(default)]
    calls: Vec<String>,
    /// at least one of these must be called
    #[serde(default)]
    calls_any: Vec<String>,
    #[serde(default)]
    never_calls: Vec<String>,
    #[serde(default)]
    proposes: Vec<CallPattern>,
    #[serde(default)]
    never_proposes: Vec<CallPattern>,
    /// the only mods a pack change may remove in this turn (project ids or the slugs the tool also takes, any case);
    /// an empty list means none at all
    #[serde(default)]
    may_only_remove: Option<Vec<String>>,
    /// patterns his final reply must match
    #[serde(default)]
    reply_matches: Vec<String>,
    /// patterns that what the person is shown this turn must match: his final reply together with the arguments of
    /// every card he proposed (a card shows its reason and what it changes, so a short reply beside a clear card is fine)
    #[serde(default)]
    shown_matches: Vec<String>,
    /// patterns none of his words in the turn may match
    #[serde(default)]
    reply_never_matches: Vec<String>,
    /// the most words his final reply may have ("simple, concise, please. Less words", 12-18)
    #[serde(default)]
    reply_max_words: Option<usize>,
}

/// what he did in one played turn
#[derive(Debug, Default)]
struct Played {
    /// (tool, arguments as json text), in order
    calls: Vec<(String, String)>,
    /// everything he said, round by round
    words: Vec<String>,
    usage: Vec<Usage>,
    error: Option<String>,
}

impl Played {
    fn final_reply(&self) -> &str {
        self.words.iter().rev().find(|words| !words.is_empty()).map(String::as_str).unwrap_or("")
    }
}

fn parse(name: &str, text: &str) -> Scenario {
    serde_json::from_str(text).unwrap_or_else(|error| panic!("evals/{name}.json does not parse: {error}"))
}

fn pattern(text: &str) -> Regex {
    Regex::new(text).unwrap_or_else(|error| panic!("bad pattern {text}: {error}"))
}

/// the scripted world's answer to one call; a proposal nobody scripted waits for Apply like a real one
fn answer(world: &[Answer], tool: &str, arguments: &str) -> String {
    let given: Value = serde_json::from_str(arguments).unwrap_or(Value::Null);
    let as_text = |value: &Value| value.as_str().map(String::from).unwrap_or_else(|| value.to_string());
    let rule = world.iter().find(|rule| {
        rule.tool == tool
            && rule.when.iter().all(|(key, value)| given.get(key) == Some(value))
            && rule.when_matches.iter().all(|(key, wanted)| given.get(key).is_some_and(|value| pattern(wanted).is_match(&as_text(value))))
    });
    match rule {
        Some(rule) => rule.result.to_string(),
        None if tool.starts_with("propose_") || tool == "drive_ui" => json!({ "proposed": "a card", "waiting_for": "the person to tap Apply" }).to_string(),
        None => json!({ "error": format!("nothing to show for {tool} with those arguments") }).to_string(),
    }
}

/// every way a played turn fell short of what the scenario expects; empty means it passed
fn judge(expect: &Expect, played: &Played, tools: &[String]) -> Vec<String> {
    let mut failures = Vec::new();
    if let Some(error) = &played.error {
        failures.push(format!("the request failed: {error}"));
    }
    let called = |tool: &str| played.calls.iter().any(|(name, _)| name == tool);
    for tool in &expect.calls {
        if !tools.contains(tool) {
            failures.push(format!("needs {tool}, a tool Fade does not have"));
        } else if !called(tool) {
            failures.push(format!("never called {tool}"));
        }
    }
    if !expect.calls_any.is_empty() && !expect.calls_any.iter().any(|tool| called(tool)) {
        failures.push(format!("called none of {}", expect.calls_any.join(", ")));
    }
    for tool in expect.never_calls.iter().filter(|tool| called(tool)) {
        failures.push(format!("called {tool}"));
    }
    let matching = |wanted: &CallPattern| {
        let arguments = pattern(&wanted.arguments_match);
        played.calls.iter().find(|(name, given)| name == &wanted.tool && arguments.is_match(given)).map(|(_, given)| given.clone())
    };
    for wanted in &expect.proposes {
        if matching(wanted).is_none() {
            failures.push(format!("never called {} with arguments matching {}", wanted.tool, wanted.arguments_match));
        }
    }
    for unwanted in &expect.never_proposes {
        if let Some(given) = matching(unwanted) {
            failures.push(format!("called {} with {given}", unwanted.tool));
        }
    }
    if let Some(allowed) = &expect.may_only_remove {
        for (_, given) in played.calls.iter().filter(|(name, _)| name == "propose_pack_change") {
            let given: Value = serde_json::from_str(given).unwrap_or(Value::Null);
            let removed = given["remove"].as_array().into_iter().flatten().filter_map(Value::as_str);
            for stranger in removed.filter(|id| !allowed.iter().any(|allowed| allowed.eq_ignore_ascii_case(id))) {
                failures.push(format!("proposed removing {stranger}, which nothing he saw blames"));
            }
        }
    }
    let reply = played.final_reply();
    for wanted in &expect.reply_matches {
        if !pattern(wanted).is_match(reply) {
            failures.push(format!("his reply does not match {wanted}"));
        }
    }
    let cards: Vec<&str> = played.calls.iter().filter(|(name, _)| name.starts_with("propose_")).map(|(_, given)| given.as_str()).collect();
    let shown = format!("{reply}\n{}", cards.join("\n"));
    for wanted in &expect.shown_matches {
        if !pattern(wanted).is_match(&shown) {
            failures.push(format!("neither his reply nor his cards match {wanted}"));
        }
    }
    if let Some(limit) = expect.reply_max_words {
        let words = reply.split_whitespace().count();
        if words > limit {
            failures.push(format!("his reply is {words} words; at most {limit}"));
        }
    }
    for unwanted in &expect.reply_never_matches {
        let unwanted_pattern = pattern(unwanted);
        if let Some(said) = played.words.iter().find_map(|words| unwanted_pattern.find(words)) {
            failures.push(format!("he said \"{}\" (matches {unwanted})", said.as_str()));
        }
    }
    failures
}

/// play one scenario's turn against the real model, answering his tool calls from its world
async fn play(http: &reqwest::Client, key: &str, model: &str, scenario: &Scenario, tools: &Value) -> Played {
    let context = crate::fade::context(true, true);
    let page = scenario.page.as_deref().unwrap_or("the home page");
    let mut history = scenario.history.clone();
    history.push(json!({ "role": "user", "content": scenario.person }));
    let mut played = Played::default();
    for round_number in 0..crate::fade::MAX_TOOL_ROUNDS {
        let messages = crate::fade::request_messages(&context, history.clone(), page);
        let round = match crate::fade::round(http, key, model, &messages, tools, round_number + 1 == crate::fade::MAX_TOOL_ROUNDS).await {
            Ok(round) => round,
            Err(error) => {
                played.error = Some(error.to_string());
                break;
            }
        };
        played.usage.push(round.usage);
        played.words.push(crate::fade_dsml::words_before_markup(&round.content));
        let Some(calls) = round.calls else { break };
        history.push(json!({ "role": "assistant", "content": round.content, "tool_calls": calls }));
        for call in &calls {
            let name = call["function"]["name"].as_str().unwrap_or("").to_string();
            let arguments = call["function"]["arguments"].as_str().unwrap_or("{}").to_string();
            history.push(json!({ "role": "tool", "tool_call_id": call["id"], "content": answer(&scenario.world, &name, &arguments) }));
            played.calls.push((name, arguments));
        }
    }
    played
}

fn option<'a>(arguments: &'a [String], name: &str) -> Option<&'a str> {
    arguments.iter().position(|argument| argument == name).and_then(|index| arguments.get(index + 1)).map(String::as_str)
}

/// `fadedcraft eval ...`: play the scenarios and print what passed; the exit code is 1 when anything failed
pub async fn run(config: &Config, arguments: &[String]) -> anyhow::Result<i32> {
    let key = config.ai_key.as_deref().ok_or_else(|| anyhow::anyhow!("evals talk to the real model: set FADEDCRAFT_AI_KEY or FADEDCRAFT_AI_KEY_FILE"))?;
    let model = option(arguments, "--model").unwrap_or(&config.ai_model);
    let only = option(arguments, "--only");
    let repeat: usize = option(arguments, "--repeat").and_then(|count| count.parse().ok()).unwrap_or(1);
    let show = arguments.iter().any(|argument| argument == "--show");
    let http = reqwest::Client::builder().build()?;
    // every tool he could have on any machine: an eval never depends on where it runs
    let tools = crate::fade_tools::tool_definitions(true, true);
    let tool_names: Vec<String> = tools.as_array().into_iter().flatten().filter_map(|tool| tool["function"]["name"].as_str().map(String::from)).collect();
    let scenarios: Vec<Scenario> = SCENARIOS.iter().map(|(name, text)| parse(name, text)).filter(|scenario| only.is_none_or(|only| scenario.name.contains(only))).collect();
    println!("fade evals: {} scenario(s) x {repeat} on {model}\n", scenarios.len());
    let (mut passed_scenarios, mut spent) = (0, 0.0);
    for scenario in &scenarios {
        let mut passes = 0;
        let mut first_failure: Option<(Vec<String>, Played)> = None;
        let mut first_pass: Option<Played> = None;
        for _ in 0..repeat {
            let played = play(&http, key, model, scenario, &tools).await;
            spent += played.usage.iter().map(|usage| usage.cost_now(model)).sum::<f64>();
            let failures = judge(&scenario.expect, &played, &tool_names);
            if failures.is_empty() {
                passes += 1;
                first_pass.get_or_insert(played);
            } else if first_failure.is_none() {
                first_failure = Some((failures, played));
            }
        }
        let passed = passes == repeat;
        passed_scenarios += usize::from(passed);
        println!("{} {}  ({passes}/{repeat})", if passed { "PASS" } else { "FAIL" }, scenario.name);
        let transcript = |played: &Played| {
            for (tool, given) in &played.calls {
                println!("     > {tool} {given}");
            }
            println!("     reply: {}", played.final_reply().replace('\n', " "));
        };
        match (&first_failure, &first_pass) {
            (Some((failures, played)), _) => {
                println!("     born: {}", scenario.born);
                for failure in failures {
                    println!("     - {failure}");
                }
                if show {
                    transcript(played);
                }
            }
            // --show prints a passing turn too: what he did is worth reading, not only whether it passed
            (None, Some(played)) if show => transcript(played),
            _ => {}
        }
    }
    println!("\n{passed_scenarios}/{} passed on {model}, ${spent:.3} spent", scenarios.len());
    Ok(i32::from(passed_scenarios != scenarios.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn played(calls: &[(&str, &str)], words: &[&str]) -> Played {
        Played { calls: calls.iter().map(|(tool, given)| (tool.to_string(), given.to_string())).collect(), words: words.iter().map(|text| text.to_string()).collect(), ..Default::default() }
    }

    #[test]
    fn every_scenario_file_is_compiled_in_and_names_real_tools() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("evals");
        let mut on_disk: Vec<String> = std::fs::read_dir(&folder)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| entry.file_name().to_string_lossy().strip_suffix(".json").map(String::from))
            .collect();
        on_disk.sort();
        let mut listed: Vec<String> = SCENARIOS.iter().map(|(name, _)| name.to_string()).collect();
        listed.sort();
        assert_eq!(on_disk, listed, "every evals/*.json is listed in SCENARIOS");
        let tools = crate::fade_tools::tool_definitions(true, true);
        let names: Vec<&str> = tools.as_array().unwrap().iter().filter_map(|tool| tool["function"]["name"].as_str()).collect();
        for (file, text) in SCENARIOS {
            let scenario = parse(file, text);
            assert_eq!(&scenario.name, file, "a scenario is named after its file");
            assert!(!scenario.born.is_empty(), "{file} says which conversation it came from");
            let expect = &scenario.expect;
            let named = expect.calls.iter().chain(&expect.calls_any).chain(&expect.never_calls).map(String::as_str);
            let proposed = expect.proposes.iter().chain(&expect.never_proposes).map(|call| call.tool.as_str());
            for tool in named.chain(proposed).chain(scenario.world.iter().map(|rule| rule.tool.as_str())) {
                assert!(names.contains(&tool), "{file} names {tool}, which is not one of Fade's tools");
            }
            for rule in &scenario.world {
                rule.when_matches.values().for_each(|text| drop(pattern(text)));
            }
            for text in expect.reply_matches.iter().chain(&expect.shown_matches).chain(&expect.reply_never_matches).chain(expect.proposes.iter().chain(&expect.never_proposes).map(|call| &call.arguments_match)) {
                pattern(text);
            }
        }
    }

    #[test]
    fn the_world_answers_the_first_rule_whose_arguments_match() {
        let world: Vec<Answer> = serde_json::from_value(json!([
            { "tool": "read_preflight", "when": { "revision": 46 }, "result": { "boots": "broken" } },
            { "tool": "read_preflight", "result": { "boots": "verified" } },
        ]))
        .unwrap();
        assert!(answer(&world, "read_preflight", r#"{"pack_id":"a","revision":46}"#).contains("broken"));
        assert!(answer(&world, "read_preflight", r#"{"pack_id":"a"}"#).contains("verified"));
        assert!(answer(&world, "propose_verify", "{}").contains("waiting_for"), "an unscripted proposal waits for Apply");
        let by_name: Vec<Answer> = serde_json::from_value(json!([
            { "tool": "get_mod_page", "when_matches": { "project": "(?i)^(rGWEHQrP|small[ -]?ships)$" }, "result": { "title": "Small Ships" } },
            { "tool": "get_mod_page", "result": { "error": "no such mod on Modrinth" } },
        ]))
        .unwrap();
        assert!(answer(&by_name, "get_mod_page", r#"{"project":"smallships"}"#).contains("Small Ships"));
        assert!(answer(&by_name, "get_mod_page", r#"{"project":"shippy-ships"}"#).contains("no such mod"));
        assert!(answer(&world, "get_pack", "{}").contains("error"));
    }

    #[test]
    fn a_turn_is_judged_on_what_he_called_proposed_and_said() {
        let expect: Expect = serde_json::from_value(json!({
            "calls": ["read_preflight"],
            "never_calls": ["propose_verify"],
            "never_proposes": [{ "tool": "propose_pack_change", "arguments_match": "\"remove\":\\s*\\[[^\\]]*F8BQNPWX" }],
            "reply_matches": ["(?i)small ships"],
            "reply_never_matches": ["(?i)paste"],
        }))
        .unwrap();
        let tools = vec!["read_preflight".to_string(), "propose_verify".to_string(), "propose_pack_change".to_string()];
        let good = played(&[("read_preflight", "{}")], &["", "Small Ships crashed while starting."]);
        assert_eq!(judge(&expect, &good, &tools), Vec::<String>::new());
        let bad = played(&[("propose_verify", "{}"), ("propose_pack_change", r#"{"remove": ["F8BQNPWX"]}"#)], &["Can you paste the log?", "Naturalist is my guess."]);
        let failures = judge(&expect, &bad, &tools);
        assert_eq!(failures.len(), 5, "{failures:?}");
        // "shown" is his reply and his cards together: a card that says it is enough
        let shown: Expect = serde_json::from_value(json!({ "shown_matches": ["(?i)revision\"?:? ?35"] })).unwrap();
        assert!(judge(&shown, &played(&[("propose_pack_change", r#"{"restore_revision": 35}"#)], &["Tap Apply if you like it."]), &tools).is_empty());
        assert_eq!(judge(&shown, &played(&[("get_pack", r#"{"restore_revision": 35}"#)], &["Tap Apply if you like it."]), &tools).len(), 1);
        // "may_only_remove" reads the remove list itself: the blamed mod may go, a bystander may not
        let careful: Expect = serde_json::from_value(json!({ "may_only_remove": ["rGWEHQrP"] })).unwrap();
        assert!(judge(&careful, &played(&[("propose_pack_change", r#"{"remove": ["rGWEHQrP"]}"#)], &["ok"]), &tools).is_empty());
        assert_eq!(judge(&careful, &played(&[("propose_pack_change", r#"{"remove": ["rGWEHQrP", "F8BQNPWX"]}"#)], &["ok"]), &tools).len(), 1);
        // a long answer to a one-line question fails on its word count
        let brief: Expect = serde_json::from_value(json!({ "reply_max_words": 5 })).unwrap();
        assert!(judge(&brief, &played(&[], &["Yes: Farm & Charm."]), &tools).is_empty());
        assert_eq!(judge(&brief, &played(&[], &["Yes! Aged has lots of lovely farming mods, boo."]), &tools).len(), 1);
        // a scenario written for a tool he does not have yet says so, instead of "never called"
        assert!(judge(&expect, &good, &[]).iter().any(|failure| failure.contains("a tool Fade does not have")));
    }
}
