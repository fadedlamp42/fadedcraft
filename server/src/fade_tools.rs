//! the tools Fade may call, and the fence around them.
//!
//! read tools return trimmed json the model can quote. `propose_*` tools never
//! write anything: they check the change the same way the app's own routes do
//! (the pack resolver, the server.properties schema) and return a card the
//! person applies with a button, through those same routes. a bad argument, an
//! unknown id or a change that does not resolve comes back as an error the
//! model has to explain, not as something that happened.

use serde::Deserialize;
use serde_json::{json, Value};

use crate::changes::Edit;
use crate::modrinth::SearchQuery;
use crate::properties::{apply_edits, PropertiesFile, MANAGED_KEYS, SCHEMA};
use crate::state::AppState;

/// the most mods one proposal may add or remove; a bigger change is several proposals a person can read
pub const MAX_MODS_PER_PROPOSAL: usize = 8;

pub struct Outcome {
    /// what the model reads back
    pub for_model: String,
    /// a proposal for the person to apply, if the tool made one
    pub card: Option<Value>,
}

fn said(value: Value) -> Outcome {
    Outcome { for_model: value.to_string(), card: None }
}

fn refused(reason: impl Into<String>) -> Outcome {
    said(json!({ "error": reason.into() }))
}

fn tool(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    json!({ "type": "function", "function": { "name": name, "description": description,
        "parameters": { "type": "object", "properties": properties, "required": required } } })
}

/// every tool Fade has on this machine: web search and code reading only where they are set up
pub fn definitions(state: &AppState) -> Value {
    tool_definitions(crate::fade_code::available(state), crate::fade_web::available(state))
}

/// the definitions for a machine with or without the optional groups (the evals ask for every tool)
pub(crate) fn tool_definitions(code_reading: bool, web_search: bool) -> Value {
    let mut all = base_definitions();
    if let Value::Array(tools) = &mut all {
        tools.extend(crate::fade_flow::definitions());
        tools.extend(crate::fade_preflight::definitions());
        tools.extend(crate::fade_servers::definitions());
        tools.extend(crate::fade_players::definitions());
        tools.extend(crate::fade_world::definitions());
        tools.extend(crate::fade_mods::definitions());
        tools.extend(crate::fade_performance::definitions());
        tools.extend(crate::server_only::definitions());
        tools.extend(crate::fade_taste::definitions());
        tools.extend(crate::fade_jar::definitions());
        if code_reading {
            tools.extend(crate::fade_code::definitions());
        }
        if web_search {
            tools.extend(crate::fade_web::definitions());
        }
    }
    all
}

fn base_definitions() -> Value {
    let id = |what: &str| json!({ "type": "string", "description": what });
    let ids = |what: &str| json!({ "type": "array", "items": { "type": "string" }, "description": what });
    json!([
        tool("list_packs", "Every pack: id, name, Minecraft version, loader, mod count, whether its newest revision boots.", json!({}), &[]),
        tool("get_pack", "One pack's mods (titles and modrinth ids) and its newest revision's boot verdict.", json!({ "pack_id": id("pack id from list_packs") }), &["pack_id"]),
        tool("pack_summary", "What a pack changes, grouped by topic (survival, creatures, world, tech, magic...), and which mods change the rules for players (health, hunger, thirst).", json!({ "pack_id": id("pack id") }), &["pack_id"]),
        tool("search_mods", "Search Modrinth for mods. With pack_id, only mods that fit that pack's version and loader.", json!({ "query": id("what to look for"), "pack_id": id("optional pack id to filter by") }), &["query"]),
        tool("propose_pack_change", "Propose a new revision of a pack: add and/or remove mods, set one mod to another build (pin), go back to an earlier revision's exact builds (restore_revision), or change the pack's Minecraft version or loader (mods with no file for it are listed as left out). To find out whether a pack can move to another version, propose it: the dry run checks every mod at once, so never search mods one by one for that. Servers stay on their revision until moved. Nothing changes until the person taps Apply.",
            json!({ "pack_id": id("pack id"), "add": ids("projects to add"), "remove": ids("project ids to remove"),
                "pin": { "type": "object", "description": "set single mods to a chosen build: project id -> version (from get_mod_page's builds_for_pack, like \"2.0.1-fabric-1.20.1\"). Every other mod stays exactly as it is. This is how one mod moves to an older or newer build", "additionalProperties": { "type": "string" } },
                "restore_revision": { "type": "integer", "description": "make the pack's mods exactly what this earlier revision had, every build as it was then (a new revision; nothing is lost). Give it alone, then add or pin on top in a second proposal. This is how a pack goes back to the last revision players could join" },
                "game_version": id("optional: change the pack to this Minecraft version"), "loader": id("optional: change the loader (fabric, neoforge, forge, quilt)"),
                "update_all": { "type": "boolean", "description": "move EVERY mod to its newest build at once. On a big pack that changes about 50 builds in one step, and any of them can break a pack that worked, so it is only for when the person asks to update everything; never use it to fix one mod (pin that mod instead)" },
                "remove_dependents": { "type": "boolean", "description": "also remove every mod that needs a removed one (a mod another mod requires cannot leave alone)" },
                "remove_exclusive_dependencies": { "type": "boolean", "description": "also remove the libraries only the removed mods needed" },
                "placements": { "type": "object", "description": "where mods run, project id -> both | server_only | client_only. server_only keeps a mod off players' machines (the .mrpack and the client check leave it out); use it for server-side mods like C2ME, world generation and structure mods, never for anything players see or hold", "additionalProperties": { "type": "string", "enum": ["both", "server_only", "client_only"] } },
                "reason": id("one short sentence the person will read") }), &["pack_id", "reason"]),
        tool("get_dependencies", "What one mod in a pack needs and what needs it (read from each build on Modrinth, which the pack list does not show). Call it before removing a mod, and whenever a removal did not take.",
            json!({ "pack_id": id("pack id"), "project_id": id("the mod's modrinth project id from get_pack") }), &["pack_id", "project_id"]),
        tool("list_bundles", "Every bundle (reusable set of mods): name, its mods, and which packs use it.", json!({}), &[]),
        tool("propose_bundle_change", "Propose a new bundle (leave bundle_id empty and give a name) or changes to an existing one (add/remove mods, rename). Nothing changes until the person taps Apply.",
            json!({ "bundle_id": id("existing bundle id from list_bundles, or empty for a new bundle"), "name": id("name for a new bundle, or a new name"), "description": id("optional one line"),
                "add": ids("modrinth project ids or slugs to add"), "remove": ids("project ids to take out"), "reason": id("one short sentence the person will read") }), &["reason"]),
        tool("drive_ui", "Move around the app for the person: go to a page, click tabs, links and close buttons, type into search boxes. You float to each thing before using it. \
Only navigation: it can open and close things but never save, delete, start or stop (those stay with the person). Targets come from the on-screen list or the guide.",
            json!({ "steps": { "type": "array", "description": "in order, at most 8", "items": { "type": "object", "properties": {
                "go_to": id("a path like /packs, /packs/<id>, /bundles/<id>, /servers/<id>, /discover?mod=<slug>, /settings"),
                "click": id("a target, e.g. tab-summary, server-tab-console, drawer-close, open-<slug>"),
                "type_into": id("a search box target: search or bundle-search"), "text": id("what to type"),
                "say": id("a few words shown in his speech bubble") } } } }), &["steps"]),
        tool("explain_server", "Why a server is not running: fadedcraft's diagnoses in plain words, with the fixes it knows.", json!({ "server_id": id("server id") }), &["server_id"]),
        tool("propose_server_settings", "Propose server.properties changes (difficulty, pvp, gamemode, max-players, view-distance, spawn-protection, motd, hardcore...). Nothing changes until the person taps Apply.",
            json!({ "server_id": id("server id"), "settings": { "type": "object", "additionalProperties": { "type": "string" }, "description": "property name to new value" }, "reason": id("one short sentence the person will read") }), &["server_id", "settings", "reason"]),
    ])
}

#[derive(Deserialize)]
struct PackArgs {
    pack_id: String,
}

#[derive(Deserialize)]
struct SearchArgs {
    query: String,
    pack_id: Option<String>,
}

#[derive(Deserialize)]
struct PackChangeArgs {
    pack_id: String,
    #[serde(default)]
    add: Vec<String>,
    #[serde(default)]
    remove: Vec<String>,
    game_version: Option<String>,
    loader: Option<crate::model::Loader>,
    #[serde(default)]
    update_all: bool,
    #[serde(default)]
    remove_dependents: bool,
    #[serde(default)]
    remove_exclusive_dependencies: bool,
    #[serde(default)]
    placements: std::collections::HashMap<String, crate::placement::Placement>,
    /// project id -> the version (number or id) to set that one mod to
    #[serde(default)]
    pin: std::collections::HashMap<String, String>,
    restore_revision: Option<i64>,
    reason: String,
}

/// the build of a mod a person would call `wanted` ("2.0.1-fabric-1.20.1", or a modrinth version id), among the ones that fit the pack
fn build_called<'a>(builds: &'a [crate::modrinth::Version], wanted: &str) -> Option<&'a crate::modrinth::Version> {
    let wanted = wanted.trim();
    // two builds can share a number (a release and an alpha of it): the release is the one meant
    builds.iter().find(|build| build.id == wanted).or_else(|| builds.iter().filter(|build| build.version_number == wanted).min_by_key(|build| build.version_type != "release"))
}

/// turn "set this mod to that build" into the version ids an edit pins, refusing a build that does not exist for the pack
async fn pins_for(state: &AppState, lockfile: &crate::model::Lockfile, wanted: &std::collections::HashMap<String, String>) -> Result<std::collections::HashMap<String, String>, Outcome> {
    let mut pins = std::collections::HashMap::new();
    for (project_id, version) in wanted {
        // he sometimes names the mod by its title or slug instead of its id ("BadOptimizations"); a name the pack knows is taken
        let entry = lockfile
            .mods
            .iter()
            .find(|entry| &entry.project_id == project_id)
            .or_else(|| crate::diagnose::find_mod(Some(lockfile), project_id))
            .ok_or_else(|| refused(format!("{project_id} is not in this pack; use the ids from get_pack")))?;
        let project_id = &entry.project_id;
        let builds = state.modrinth.compatible_versions(project_id, &lockfile.game_version, lockfile.loader.modrinth_name()).await.map_err(|error| refused(error.to_string()))?;
        let build = build_called(&builds, version).ok_or_else(|| {
            let known: Vec<&str> = builds.iter().take(12).map(|build| build.version_number.as_str()).collect();
            refused(format!("{} has no build called {version} for this pack; its builds: {}", entry.title, known.join(", ")))
        })?;
        pins.insert(project_id.clone(), build.id.clone());
    }
    Ok(pins)
}

#[derive(Deserialize)]
struct DependencyArgs {
    pack_id: String,
    project_id: String,
}

#[derive(Deserialize)]
struct ServerArgs {
    server_id: String,
}

#[derive(Deserialize)]
struct ServerSettingsArgs {
    server_id: String,
    settings: serde_json::Map<String, Value>,
    reason: String,
}

#[derive(Deserialize)]
struct BundleChangeArgs {
    bundle_id: Option<String>,
    name: Option<String>,
    description: Option<String>,
    #[serde(default)]
    add: Vec<String>,
    #[serde(default)]
    remove: Vec<String>,
    reason: String,
}

#[derive(Deserialize, serde::Serialize, Default, Debug, PartialEq)]
pub struct DriveStep {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub go_to: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub click: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub type_into: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub say: Option<String>,
}

#[derive(Deserialize)]
struct DriveArgs {
    steps: Vec<DriveStep>,
}

/// pages Fade may go to (the app's routes), optionally opening a mod's page with ?mod=
pub fn is_allowed_path(path: &str) -> bool {
    regex::Regex::new(r"^/((packs|bundles|servers)(/[A-Za-z0-9_-]{1,40})?|discover|settings)?(\?mod=[A-Za-z0-9_-]{1,64})?$")
        .expect("pattern")
        .is_match(path)
}

/// what Fade may click: things that move around, open or close, never save, delete, start or stop.
/// the web enforces the same list (src/fadeDrive.ts) before every click
pub fn is_allowed_click(target: &str) -> bool {
    regex::Regex::new(r"^(tab-[a-z]+|server-tab-[a-z]+|drawer-tab-[a-z]+|drawer-close|open-[A-Za-z0-9_-]+|term-[a-z_]+|new-pack|new-bundle|new-server|make-bundle|topbar-settings|fade-close)$")
        .expect("pattern")
        .is_match(target)
}

pub const TYPEABLE: &[&str] = &["search", "bundle-search"];

fn parse<T: for<'a> Deserialize<'a>>(arguments: &str) -> Result<T, Outcome> {
    serde_json::from_str(arguments).map_err(|error| refused(format!("bad arguments: {error}")))
}

pub async fn run(state: &AppState, name: &str, arguments: &str) -> Outcome {
    run_for(state, name, arguments, None).await
}

/// a mod named in what the person said: its title without bracketed tags ("[Let's Do] Vinery" is "Vinery"),
/// or its slug, letters and digits only. "get rid of temprature mod" names no mod; "remove vinery" names Vinery
pub fn named_in(said: &str, title: &str, slug: &str) -> bool {
    let plain = |text: &str| text.chars().filter(|character| character.is_alphanumeric()).collect::<String>().to_lowercase();
    let untagged = regex::Regex::new(r"\[[^\]]*\]").expect("pattern").replace_all(title, "").to_string();
    let said = plain(said);
    [plain(&untagged), plain(slug)].iter().any(|name| name.chars().count() >= 4 && said.contains(name.as_str()))
}

/// a tool call in a chat turn: `person_said` is the person's message, so a protected mod they named themselves
/// may leave (12-18: "refuses to remove a protected mod unless she named it in that same message")
pub async fn run_for(state: &AppState, name: &str, arguments: &str, person_said: Option<&str>) -> Outcome {
    if crate::fade_servers::handles(name) {
        return crate::fade_servers::run(state, name, arguments).await;
    }
    if crate::fade_flow::handles(name) {
        return crate::fade_flow::run(state, name, arguments).await;
    }
    if crate::fade_preflight::handles(name) {
        return crate::fade_preflight::run(state, name, arguments).await;
    }
    if crate::fade_world::handles(name) {
        return crate::fade_world::run(state, name, arguments).await;
    }
    if crate::fade_performance::handles(name) {
        return crate::fade_performance::run(state, name, arguments).await;
    }
    if crate::fade_mods::handles(name) {
        return crate::fade_mods::run(state, name, arguments).await;
    }
    if crate::fade_players::handles(name) {
        return crate::fade_players::run(state, name, arguments).await;
    }
    if crate::fade_code::handles(name) {
        return crate::fade_code::run(state, name, arguments).await;
    }
    if crate::fade_taste::handles(name) {
        return crate::fade_taste::run(state, name, arguments).await;
    }
    if crate::fade_jar::handles(name) {
        return crate::fade_jar::run(state, name, arguments).await;
    }
    if crate::server_only::handles(name) {
        return crate::server_only::run(state, arguments).await;
    }
    let result = match name {
        "list_packs" => list_packs(state),
        "get_dependencies" => match parse::<DependencyArgs>(arguments) {
            Ok(args) => get_dependencies(state, &args).await,
            Err(outcome) => Err(outcome),
        },
        "get_pack" => match parse::<PackArgs>(arguments) {
            Ok(args) => get_pack(state, &args.pack_id).await,
            Err(outcome) => Err(outcome),
        },
        "pack_summary" => match parse::<PackArgs>(arguments) {
            Ok(args) => pack_summary(state, &args.pack_id).await,
            Err(outcome) => Err(outcome),
        },
        "search_mods" => match parse::<SearchArgs>(arguments) {
            Ok(args) => search_mods(state, args).await,
            Err(outcome) => Err(outcome),
        },
        "propose_pack_change" => match parse::<PackChangeArgs>(arguments) {
            Ok(args) => propose_pack_change(state, args, person_said).await,
            Err(outcome) => Err(outcome),
        },
        "list_bundles" => list_bundles(state),
        "propose_bundle_change" => match parse::<BundleChangeArgs>(arguments) {
            Ok(args) => propose_bundle_change(state, args).await,
            Err(outcome) => Err(outcome),
        },
        "drive_ui" => match parse::<DriveArgs>(arguments) {
            Ok(args) => drive_ui(args),
            Err(outcome) => Err(outcome),
        },
        "explain_server" => match parse::<ServerArgs>(arguments) {
            Ok(args) => explain_server(state, &args.server_id).await,
            Err(outcome) => Err(outcome),
        },
        "propose_server_settings" => match parse::<ServerSettingsArgs>(arguments) {
            Ok(args) => propose_server_settings(state, args),
            Err(outcome) => Err(outcome),
        },
        other => Err(refused(format!("there is no tool called {other}"))),
    };
    result.unwrap_or_else(|outcome| outcome)
}

fn list_packs(state: &AppState) -> Result<Outcome, Outcome> {
    let packs = state.database.list_packs().map_err(|error| refused(error.to_string()))?;
    Ok(said(json!(packs
        .iter()
        .map(|pack| json!({
            "pack_id": pack.id, "name": pack.name,
            "minecraft": pack.latest.as_ref().map(|latest| latest.game_version.clone()),
            "loader": pack.latest.as_ref().map(|latest| latest.loader),
            "mods": pack.latest.as_ref().map(|latest| latest.mod_count),
            "boots": pack.latest.as_ref().and_then(|latest| latest.verification.as_ref()).map(|verdict| verdict.status),
        }))
        .collect::<Vec<_>>())))
}

async fn get_pack(state: &AppState, pack_id: &str) -> Result<Outcome, Outcome> {
    let pack = state.database.get_pack(pack_id).ok().flatten().ok_or_else(|| refused(format!("no pack {pack_id}; call list_packs")))?;
    let revision = state.database.latest_revision(pack_id).ok().flatten().ok_or_else(|| refused("that pack has no revisions"))?;
    // every mod that may not leave (a keep mark, a non-negotiable category), so he never proposes it to begin with
    let everyone: Vec<(String, String)> = revision.lockfile.mods.iter().map(|entry| (entry.project_id.clone(), entry.title.clone())).collect();
    let protected = crate::taste::protections_for(state, pack_id, &everyone).await.unwrap_or_default();
    Ok(said(json!({
        "pack_id": pack.id, "name": pack.name, "revision": revision.number, "theme": revision.theme,
        "minecraft": revision.lockfile.game_version, "loader": revision.lockfile.loader,
        "boots": revision.verification.as_ref().map(|verdict| verdict.status),
        "client_check": crate::client_check::for_fade(revision.verification.as_ref(), Some(&revision.lockfile)),
        "mods": revision.lockfile.mods.iter().map(|chosen| {
            let placement = crate::placement::Placement::of(chosen);
            let mut row = json!({ "id": chosen.project_id, "title": chosen.title, "needed_by": chosen.required_by });
            if placement != crate::placement::Placement::Both {
                row["runs"] = json!(placement.words());
            }
            if let Some(protection) = protected.iter().find(|protection| protection.project_id == chosen.project_id) {
                row["protected"] = json!(protection.reason);
            }
            row
        }).collect::<Vec<_>>(),
    })))
}

async fn pack_summary(state: &AppState, pack_id: &str) -> Result<Outcome, Outcome> {
    let revision = state.database.latest_revision(pack_id).ok().flatten().ok_or_else(|| refused(format!("no pack {pack_id}; call list_packs")))?;
    let ids: Vec<String> = revision.lockfile.mods.iter().map(|chosen| chosen.project_id.clone()).collect();
    let projects = if ids.is_empty() { vec![] } else { state.modrinth.projects(&ids).await.map_err(|error| refused(error.to_string()))? };
    let summary = crate::summary::summarize(&revision.lockfile, &projects);
    Ok(said(json!({
        "rule_changers": summary.rule_changers.iter().map(|m| json!({ "title": m.title, "summary": m.summary })).collect::<Vec<_>>(),
        "topics": summary.topics.iter().map(|topic| json!({ "topic": topic.title, "mods": topic.mods.iter().map(|m| json!({ "title": m.title, "summary": m.summary })).collect::<Vec<_>>() })).collect::<Vec<_>>(),
    })))
}

async fn search_mods(state: &AppState, args: SearchArgs) -> Result<Outcome, Outcome> {
    let mut query = SearchQuery { query: Some(args.query.chars().take(100).collect()), project_type: Some("mod".into()), limit: Some(8), ..Default::default() };
    if let Some(pack_id) = args.pack_id.filter(|id| !id.is_empty()) {
        let revision = state.database.latest_revision(&pack_id).ok().flatten().ok_or_else(|| refused(format!("no pack {pack_id}")))?;
        query.game_version = Some(revision.lockfile.game_version.clone());
        query.loader = serde_json::to_value(revision.lockfile.loader).ok().and_then(|loader| loader.as_str().map(String::from));
    }
    let results = state.modrinth.search(&query).await.map_err(|error| refused(error.to_string()))?;
    // a mod a player rated low on liking ("don't ever show me this again") is not suggested again; he is told which
    let ratings = crate::taste::current_ratings(&state.database, None, None).unwrap_or_default();
    let disliked = |id: &str| crate::taste::liking_of(&ratings, id).iter().any(|(_, strength)| *strength <= crate::taste::DISLIKED_AT_MOST);
    let left_out: Vec<String> = results.hits.iter().filter(|hit| disliked(&hit.project_id)).map(|hit| hit.title.clone()).collect();
    let hits: Vec<Value> = results
        .hits
        .iter()
        .filter(|hit| !disliked(&hit.project_id))
        .map(|hit| json!({ "id": hit.project_id, "slug": hit.slug, "title": hit.title, "description": hit.description, "downloads": hit.downloads }))
        .collect();
    if left_out.is_empty() {
        return Ok(said(json!(hits)));
    }
    Ok(said(json!({ "results": hits, "left_out_because_rated_low": left_out })))
}

/// one mod's place in the dependency graph, with titles, for deciding a removal
async fn get_dependencies(state: &AppState, args: &DependencyArgs) -> Result<Outcome, Outcome> {
    let revision = state.database.latest_revision(&args.pack_id).ok().flatten().ok_or_else(|| refused(format!("no pack {}", args.pack_id)))?;
    let lockfile = &revision.lockfile;
    if !lockfile.mods.iter().any(|entry| entry.project_id == args.project_id) {
        return Err(refused(format!("{} is not in this pack; use the ids from get_pack", args.project_id)));
    }
    let graph = crate::dependencies::graph(state, lockfile).await.map_err(|error| refused(error.to_string()))?;
    let title = |id: &String| lockfile.mods.iter().find(|entry| &entry.project_id == id).map(|entry| format!("{} ({id})", entry.title)).unwrap_or_else(|| id.clone());
    let titles = |ids: Vec<String>| ids.iter().map(title).collect::<Vec<_>>();
    let one: std::collections::BTreeSet<String> = [args.project_id.clone()].into();
    Ok(said(json!({
        "mod": title(&args.project_id),
        "switched_off": graph.off.contains(&args.project_id),
        "needs": titles(graph.needs.get(&args.project_id).map(|set| set.iter().cloned().collect()).unwrap_or_default()),
        "needed_by": titles(graph.needed_by(&args.project_id)),
        "removing_with_remove_dependents_also_removes": titles(graph.dependents(&args.project_id).into_iter().collect()),
        "removing_with_remove_exclusive_dependencies_also_removes": titles(graph.exclusive_dependencies(&one).into_iter().collect()),
        "note": "a switched-off mod (.jar.disabled) is never loaded, so what it needs does not count",
    })))
}

async fn propose_pack_change(state: &AppState, args: PackChangeArgs, person_said: Option<&str>) -> Result<Outcome, Outcome> {
    let retarget = args.game_version.is_some() || args.loader.is_some();
    let other_changes = !args.add.is_empty() || !args.remove.is_empty() || retarget || args.update_all || !args.placements.is_empty() || !args.pin.is_empty();
    if !other_changes && args.restore_revision.is_none() {
        return Err(refused("a proposal needs a mod to add, remove or pin, a placement, a version change, restore_revision, or update_all"));
    }
    if other_changes && args.restore_revision.is_some() {
        return Err(refused("restore_revision goes alone: it makes the pack exactly what that revision was. Propose it first, then add or pin on top once it is applied"));
    }
    if args.add.len() + args.remove.len() > MAX_MODS_PER_PROPOSAL {
        return Err(refused(format!("at most {MAX_MODS_PER_PROPOSAL} mods per proposal; split it up")));
    }
    let revision = state.database.latest_revision(&args.pack_id).ok().flatten().ok_or_else(|| refused(format!("no pack {}; call list_packs", args.pack_id)))?;
    // a mod in the pack may be named by its title or slug as well as its id ("environmentz"), like pin and get_mod_page
    let in_pack = |named: &String| -> Result<String, Outcome> {
        revision
            .lockfile
            .mods
            .iter()
            .find(|entry| &entry.project_id == named)
            .or_else(|| crate::diagnose::find_mod(Some(&revision.lockfile), named))
            .map(|entry| entry.project_id.clone())
            .ok_or_else(|| refused(format!("{named} is not in this pack; use the ids from get_pack")))
    };
    let mut args = args;
    args.remove = args.remove.iter().map(in_pack).collect::<Result<Vec<_>, _>>()?;
    args.placements = args.placements.iter().map(|(named, placement)| in_pack(named).map(|id| (id, *placement))).collect::<Result<_, _>>()?;
    if let Some(number) = args.restore_revision.filter(|number| state.database.revision(&args.pack_id, *number).ok().flatten().is_none()) {
        return Err(refused(format!("there is no r{number}; pack_history lists the revisions")));
    }
    let mut edit = Edit {
        add: args.add.clone(),
        remove: args.remove.clone(),
        game_version: args.game_version.clone(),
        loader: args.loader,
        update_all: args.update_all,
        remove_dependents: args.remove_dependents,
        remove_exclusive_dependencies: args.remove_exclusive_dependencies,
        placements: args.placements.clone(),
        pin: pins_for(state, &revision.lockfile, &args.pin).await?,
        restore_from: args.restore_revision,
        message: Some(format!("Fade: {}", args.reason.chars().take(120).collect::<String>())),
        ..Default::default()
    };
    crate::api_packs::check_target(state, &args.pack_id, &edit).await.map_err(|error| refused(error.to_string()))?;
    let proposal = crate::api_packs::proposal_for(state, &args.pack_id, &edit).await.map_err(|error| refused(error.to_string()))?;
    // changing the version or updating everything may strand a few mods; they are named, never hidden
    let left_out: Vec<String> = if retarget || args.update_all {
        proposal.resolution.unavailable.iter().map(|missing| format!("{} ({})", missing.title, missing.reason)).collect()
    } else {
        vec![]
    };
    edit.allow_partial = !left_out.is_empty();
    let problems: Vec<String> = proposal
        .resolution
        .unavailable
        .iter()
        .filter(|_| left_out.is_empty())
        .map(|missing| format!("{} cannot be added: {}", missing.title, missing.reason))
        .chain(proposal.resolution.conflicts.iter().map(|conflict| format!("{} refuses to run with {}", conflict.title, conflict.incompatible_with_title)))
        .collect();
    if !problems.is_empty() {
        return Err(refused(problems.join("; ")));
    }
    // a mod she kept, or one in a category she calls non-negotiable, never leaves through Fade, whichever way the
    // removal came about (remove, remove_dependents, a restore, a version change): only she takes the mark off
    let leaving: Vec<(String, String)> = proposal.diff.removed.iter().map(|gone| (gone.project_id.clone(), gone.title.clone())).collect();
    let protected = crate::taste::protections_for(state, &args.pack_id, &leaving).await.map_err(|error| refused(error.to_string()))?;
    let slug_of = |id: &str| proposal.diff.removed.iter().find(|gone| gone.project_id == id).map(|gone| gone.slug.clone()).unwrap_or_default();
    let (named, refused_ones): (Vec<_>, Vec<_>) = protected.into_iter().partition(|protection| person_said.is_some_and(|said| named_in(said, &protection.title, &slug_of(&protection.project_id))));
    let named_anyway: Vec<String> = named.iter().map(|protection| protection.reason.clone()).collect();
    if !refused_ones.is_empty() {
        let reasons: Vec<String> = refused_ones.iter().map(|protection| protection.reason.clone()).collect();
        return Err(refused(format!(
            "protected, so this change is refused: {}. Tell the person plainly. Only they can take a keep mark off (the lock on the pack's mod list) or a category off (Settings); never work around it",
            reasons.join("; ")
        )));
    }
    let ratings = crate::taste::current_ratings(&state.database, None, Some(&args.pack_id)).unwrap_or_default();
    let loved: Vec<String> = leaving
        .iter()
        .filter_map(|(id, title)| {
            let high: Vec<String> = ratings.iter().filter(|rating| &rating.project_id == id && rating.strength >= crate::taste::LOVED_AT_LEAST && rating.word != "a pain").map(|rating| format!("{} {} ({})", rating.word, rating.strength, rating.who)).collect();
            (!high.is_empty()).then(|| format!("{title}: {}", high.join(", ")))
        })
        .collect();
    let kept: Vec<String> = proposal.kept.iter().map(|kept| kept.sentence()).collect();
    if proposal.diff.is_empty() {
        if !kept.is_empty() {
            return Err(refused(format!("nothing would change: {}. Propose it again with remove_dependents to take the mods that need it out too, after telling the person which ones.", kept.join("; "))));
        }
        return Err(refused("that changes nothing; the pack already looks like that"));
    }
    // every build that moves, by name: "51 mods updated" hid that Fabric Seasons went backwards (Aged r38)
    let builds_changed: Vec<String> = proposal.diff.changed.iter().map(|change| format!("{}: {} -> {}", change.title, change.from, change.to)).collect();
    let titles = |mods: &[crate::model::PackMod]| mods.iter().map(|m| m.title.clone()).collect::<Vec<_>>();
    let card = json!({
        "kind": "pack_change", "pack_id": args.pack_id, "reason": args.reason,
        "edit": { "add": edit.add, "remove": edit.remove, "message": edit.message, "game_version": edit.game_version, "loader": edit.loader, "update_all": edit.update_all, "allow_partial": edit.allow_partial,
                  "remove_dependents": edit.remove_dependents, "remove_exclusive_dependencies": edit.remove_exclusive_dependencies, "placements": edit.placements, "pin": edit.pin, "restore_from": edit.restore_from },
        "placed": proposal.diff.placements.iter().map(|placed| format!("{}: {}", placed.title, placed.to.words())).collect::<Vec<_>>(),
        "retarget": proposal.diff.target_changed, "updated": proposal.diff.changed.len(), "builds_changed": builds_changed, "restores": edit.restore_from, "left_out": left_out,
        "added": titles(&proposal.diff.added), "removed": titles(&proposal.diff.removed),
        "kept": kept,
    });
    // a mod coming in that changes a rule another mod in the pack also changes (two temperature systems) is said
    // before Apply. builds not read yet are read now in the background, so check_overlaps knows them shortly
    let added_ids: Vec<String> = proposal.diff.added.iter().map(|added| added.project_id.clone()).collect();
    let (overlaps, _) = crate::mod_reports::overlaps_in(&state.database, &proposal.lockfile);
    let new_overlaps: Vec<String> = overlaps.iter().filter(|overlap| overlap.project_ids.iter().any(|id| added_ids.contains(id))).map(|overlap| format!("{}: {}", overlap.mechanic, overlap.mods.join(" / "))).collect();
    let unread: Vec<crate::model::PackMod> = proposal.lockfile.mods.iter().filter(|entry| added_ids.contains(&entry.project_id) && crate::mod_reports::get(&state.database, &entry.version_id).is_none()).cloned().collect();
    let added_not_read = unread.len();
    if !unread.is_empty() {
        let state = state.clone();
        tokio::spawn(async move {
            for entry in unread {
                crate::mod_reports::build(&state, &entry).await;
            }
        });
    }
    // kept removals are told to Fade too, so he never quietly drops a mod and guesses
    let for_model = json!({
        "proposed": proposal.diff.summary(), "added": card["added"], "removed": card["removed"],
        "builds_changed": builds_changed.iter().take(70).collect::<Vec<_>>(), "builds_changed_count": builds_changed.len(),
        "not_removed": kept, "waiting_for": "the person to tap Apply",
        "changes_the_same_rule_as": (!new_overlaps.is_empty()).then_some(&new_overlaps),
        "added_mods_not_read_yet": (added_not_read > 0).then_some(added_not_read),
        "protected_but_named": (!named_anyway.is_empty()).then(|| format!("{}. They named it, so the card removes it; say in one line that it was protected", named_anyway.join("; "))),
        "ask_first": (!loved.is_empty()).then(|| format!("they rated these high: {}. Ask whether they are sure before they tap Apply", loved.join("; "))),
        "next": "a changed pack is proven by its pre-flight (propose_verify); say so, and never call the change a fix before a player has joined",
    });
    Ok(Outcome { for_model: for_model.to_string(), card: Some(card) })
}

fn list_bundles(state: &AppState) -> Result<Outcome, Outcome> {
    let bundles = state.database.bundles().map_err(|error| refused(error.to_string()))?;
    Ok(said(json!(bundles
        .iter()
        .map(|bundle| json!({
            "bundle_id": bundle.id, "name": bundle.name, "description": bundle.description,
            "mods": bundle.mods.iter().map(|m| m.title.clone()).collect::<Vec<_>>(),
            "used_by": bundle.used_by.iter().map(|pack| pack.name.clone()).collect::<Vec<_>>(),
        }))
        .collect::<Vec<_>>())))
}

async fn propose_bundle_change(state: &AppState, args: BundleChangeArgs) -> Result<Outcome, Outcome> {
    let existing = match args.bundle_id.as_deref().filter(|id| !id.is_empty()) {
        Some(id) => Some(state.database.bundle(id).ok().flatten().ok_or_else(|| refused(format!("no bundle {id}; call list_bundles")))?),
        None => None,
    };
    let name = args.name.clone().filter(|name| !name.trim().is_empty()).or_else(|| existing.as_ref().map(|bundle| bundle.name.clone()));
    let Some(name) = name.map(|name| name.trim().chars().take(60).collect::<String>()) else {
        return Err(refused("a new bundle needs a name"));
    };
    if args.add.len() + args.remove.len() > MAX_MODS_PER_PROPOSAL * 2 {
        return Err(refused(format!("at most {} mods per proposal; split it up", MAX_MODS_PER_PROPOSAL * 2)));
    }
    let current: Vec<String> = existing.as_ref().map(|bundle| bundle.mods.iter().map(|m| m.project_id.clone()).collect()).unwrap_or_default();
    if let Some(stranger) = args.remove.iter().find(|id| !current.contains(id)) {
        return Err(refused(format!("{stranger} is not in this bundle; use the ids from list_bundles")));
    }
    let added = crate::bundles::mods_for(state, &args.add).await.map_err(|error| refused(error.to_string()))?;
    let added: Vec<_> = added.into_iter().filter(|entry| !current.contains(&entry.project_id)).collect();
    let mut project_ids: Vec<String> = current.iter().filter(|id| !args.remove.contains(id)).cloned().collect();
    project_ids.extend(added.iter().map(|entry| entry.project_id.clone()));
    let renamed = existing.as_ref().is_some_and(|bundle| bundle.name != name);
    if existing.is_some() && added.is_empty() && args.remove.is_empty() && !renamed {
        return Err(refused("that changes nothing; the bundle already looks like that"));
    }
    let removed: Vec<String> = existing
        .as_ref()
        .map(|bundle| bundle.mods.iter().filter(|m| args.remove.contains(&m.project_id)).map(|m| m.title.clone()).collect())
        .unwrap_or_default();
    let description = args.description.clone().or_else(|| existing.as_ref().map(|bundle| bundle.description.clone())).unwrap_or_default();
    let card = json!({
        "kind": "bundle_change", "bundle_id": existing.as_ref().map(|bundle| bundle.id.clone()), "name": name, "description": description,
        "project_ids": project_ids, "added": added.iter().map(|m| m.title.clone()).collect::<Vec<_>>(), "removed": removed, "reason": args.reason,
    });
    Ok(Outcome { for_model: json!({ "proposed": card["added"], "waiting_for": "the person to tap Apply" }).to_string(), card: Some(card) })
}

fn drive_ui(args: DriveArgs) -> Result<Outcome, Outcome> {
    if args.steps.is_empty() || args.steps.len() > 8 {
        return Err(refused("give between 1 and 8 steps"));
    }
    for step in &args.steps {
        if let Some(path) = &step.go_to {
            if !is_allowed_path(path) {
                return Err(refused(format!("{path} is not a page in the app")));
            }
        }
        if let Some(target) = &step.click {
            if !is_allowed_click(target) {
                return Err(refused(format!("you may not click {target}: only tabs, links, opening and closing; saving and deleting stay with the person")));
            }
        }
        if let Some(target) = &step.type_into {
            if !TYPEABLE.contains(&target.as_str()) {
                return Err(refused(format!("you can only type into {}", TYPEABLE.join(" or "))));
            }
        }
    }
    let card = json!({ "kind": "drive", "steps": args.steps });
    Ok(Outcome { for_model: json!({ "driving": "the app is doing these steps now, with you floating to each" }).to_string(), card: Some(card) })
}

async fn explain_server(state: &AppState, server_id: &str) -> Result<Outcome, Outcome> {
    let server = state.database.get_server(server_id).ok().flatten().ok_or_else(|| refused(format!("no server {server_id}; call list_servers")))?;
    let status = state.hosting.status(&server.id).await;
    let diagnoses = crate::autofix::diagnose_server(state, &server).await;
    Ok(said(json!({
        "state": status.phase, "reason": status.reason, "repairs_autofix_made": status.repairs,
        "diagnoses": diagnoses.iter().map(|diagnosis| json!({
            "title": diagnosis.title, "explanation": diagnosis.explanation,
            "fixes": diagnosis.fixes.iter().map(|fix| fix.label.clone()).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
    })))
}

fn propose_server_settings(state: &AppState, args: ServerSettingsArgs) -> Result<Outcome, Outcome> {
    let server = state.database.get_server(&args.server_id).ok().flatten().ok_or_else(|| refused(format!("no server {}; call list_servers", args.server_id)))?;
    if args.settings.is_empty() || args.settings.len() > 12 {
        return Err(refused("propose between 1 and 12 settings"));
    }
    let mut edits = Vec::new();
    let mut notes: Vec<String> = Vec::new();
    for (key, value) in &args.settings {
        if MANAGED_KEYS.contains(&key.as_str()) {
            return Err(refused(format!("{key} is managed by fadedcraft itself")));
        }
        // any server.properties key may be proposed; the person sees it on the card and the
        // same validation as the settings page runs below. keys only read at world creation say so
        if let Some(setting) = SCHEMA.iter().find(|setting| setting.key == key).filter(|setting| setting.new_world_only) {
            notes.push(format!("{} ({key}) is only read when a world is first created: {}", setting.label, setting.help));
        }
        let value = match value {
            Value::String(text) => text.clone(),
            other => other.to_string(),
        };
        edits.push((key.clone(), value));
    }
    // the same validation the settings page runs, on a scratch copy
    apply_edits(&mut PropertiesFile::parse(""), &edits).map_err(|error| refused(error.to_string()))?;
    let card = json!({ "kind": "server_settings", "server_id": server.id, "server_name": server.name, "reason": args.reason, "properties": edits, "notes": notes });
    Ok(Outcome { for_model: json!({ "proposed": edits, "notes": notes, "waiting_for": "the person to tap Apply" }).to_string(), card: Some(card) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tool_is_named_once_and_the_flow_is_there() {
        let names_of = |tools: Value| -> Vec<String> { tools.as_array().unwrap().iter().map(|tool| tool["function"]["name"].as_str().unwrap().to_string()).collect() };
        // web search and code reading are described only where they are set up
        let bare = names_of(tool_definitions(false, false));
        assert!(!bare.iter().any(|name| ["web_search", "read_code", "search_code", "list_code"].contains(&name.as_str())));
        let names = names_of(tool_definitions(true, true));
        let mut unique = names.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), names.len(), "{names:?}");
        for flow in ["propose_bundle_change", "propose_new_pack", "propose_verify", "propose_server", "drive_ui", "list_servers", "server_upgrade_plan", "propose_server_action", "propose_preview", "propose_move", "propose_end_preview", "get_dependencies", "inspect_players", "propose_reset_player_stats", "propose_command", "read_server_log", "inspect_world", "search_server_files", "read_server_file", "query_console", "test_block_drop", "get_mod_page", "search_pack_mods", "pack_history", "measure_performance", "propose_config_change", "web_search", "read_code", "search_code", "list_code"] {
            assert!(names.iter().any(|name| name == flow), "{flow}");
        }
    }

    #[test]
    fn a_mod_is_named_by_its_title_or_slug_never_by_a_vague_word() {
        assert!(named_in("remove vinery pls", "[Let's Do] Vinery", "lets-do-vinery"));
        assert!(named_in("get rid of Farmer's Delight", "[Deprecated] Farmer's Delight [Fabric]", "farmers-delight-fabric"));
        assert!(named_in("kill environmentz", "EnvironmentZ", "environmentz"));
        assert!(!named_in("get rid of temprature mod", "EnvironmentZ", "environmentz"));
        assert!(!named_in("remove the furniture stuff", "Handcrafted", "handcrafted"));
    }

    #[test]
    fn fade_may_move_around_but_never_save_delete_start_or_stop() {
        for allowed in ["tab-summary", "server-tab-console", "drawer-close", "open-waystones", "new-bundle", "fade-close", "term-loader"] {
            assert!(is_allowed_click(allowed), "{allowed}");
        }
        for refused in ["fade-apply", "save-settings", "move-server", "start", "stop", "approve-option", "use-bundle", "save-bundle", "commit", "tab-x; drop"] {
            assert!(!is_allowed_click(refused), "{refused}");
        }
        for path in ["/", "/packs", "/packs/949d22b187", "/servers/18b08284a3", "/discover?mod=waystones", "/settings", "/bundles/ba0e26bc2c"] {
            assert!(is_allowed_path(path), "{path}");
        }
        for path in ["https://evil.example", "/api/servers/1/stop", "//evil", "/packs/a/b", "/settings/x"] {
            assert!(!is_allowed_path(path), "{path}");
        }
    }
}
