//! the path from an idea to playing, as Fade's proposals: bundles become a
//! pack, the pack gets its pre-flight (verify: a real throwaway boot), and a
//! verified pack becomes a hosted server. each step is checked here the way the
//! app's own routes would check it, and comes back as a card the person applies.
//!
//! a new pack is dry-run through the resolver first, so the card already says
//! which bundle mods have no file for that version; a server card says whether
//! the revision passed its pre-flight, so Fade can suggest verifying first.

use serde::Deserialize;
use serde_json::json;

use crate::changes::{propose, Edit};
use crate::diagnose::MEMORY_STEPS;
use crate::fade_tools::Outcome;
use crate::model::{Loader, VerificationStatus};
use crate::state::AppState;

fn refused(reason: impl Into<String>) -> Outcome {
    Outcome { for_model: json!({ "error": reason.into() }).to_string(), card: None }
}

fn parse<T: for<'a> Deserialize<'a>>(arguments: &str) -> Result<T, Outcome> {
    serde_json::from_str(arguments).map_err(|error| refused(format!("bad arguments: {error}")))
}

pub fn definitions() -> Vec<serde_json::Value> {
    let text = |what: &str| json!({ "type": "string", "description": what });
    let ids = |what: &str| json!({ "type": "array", "items": { "type": "string" }, "description": what });
    let tool = |name: &str, description: &str, properties: serde_json::Value, required: &[&str]| {
        json!({ "type": "function", "function": { "name": name, "description": description,
            "parameters": { "type": "object", "properties": properties, "required": required } } })
    };
    vec![
        tool("propose_new_pack", "Propose a new pack: a name, a Minecraft version and loader, made from bundles and/or mods. It is dry-run first, so the card says which mods have no file for that version. Nothing is made until Apply.",
            json!({ "name": text("pack name"), "game_version": text("e.g. 1.21.1"), "loader": text("fabric, neoforge, forge or quilt"),
                "bundle_ids": ids("bundles to build it from, from list_bundles"), "add": ids("extra modrinth project ids or slugs"), "reason": text("one short sentence") }),
            &["name", "game_version", "loader", "reason"]),
        tool("propose_verify", "Propose the pre-flight for a pack: boot its revision on a throwaway server to prove it starts (autofix repairs what it can). Do this before hosting.",
            json!({ "pack_id": text("pack id"), "revision": { "type": "integer", "description": "revision number; the newest when left out" }, "reason": text("one short sentence") }), &["pack_id", "reason"]),
        tool("propose_server", "Propose hosting a server from a pack revision. Best after the revision passed its pre-flight; the card says whether it did.",
            json!({ "pack_id": text("pack id"), "revision": { "type": "integer", "description": "revision number; the newest when left out" },
                "name": text("server name"), "memory": text("2G, 3G, 4G, 6G or 8G; leave out for the default"), "reason": text("one short sentence") }), &["pack_id", "reason"]),
    ]
}

pub fn handles(name: &str) -> bool {
    matches!(name, "propose_new_pack" | "propose_verify" | "propose_server")
}

pub async fn run(state: &AppState, name: &str, arguments: &str) -> Outcome {
    let result = match name {
        "propose_new_pack" => match parse::<NewPackArgs>(arguments) {
            Ok(args) => propose_new_pack(state, args).await,
            Err(outcome) => Err(outcome),
        },
        "propose_verify" => match parse::<RevisionArgs>(arguments) {
            Ok(args) => propose_verify(state, args),
            Err(outcome) => Err(outcome),
        },
        "propose_server" => match parse::<ServerArgs>(arguments) {
            Ok(args) => propose_server(state, args),
            Err(outcome) => Err(outcome),
        },
        other => Err(refused(format!("there is no tool called {other}"))),
    };
    result.unwrap_or_else(|outcome| outcome)
}

#[derive(Deserialize)]
struct NewPackArgs {
    name: String,
    game_version: String,
    loader: Loader,
    #[serde(default)]
    bundle_ids: Vec<String>,
    #[serde(default)]
    add: Vec<String>,
    reason: String,
}

#[derive(Deserialize)]
struct RevisionArgs {
    pack_id: String,
    revision: Option<i64>,
    reason: String,
}

#[derive(Deserialize)]
struct ServerArgs {
    pack_id: String,
    revision: Option<i64>,
    name: Option<String>,
    memory: Option<String>,
    reason: String,
}

async fn propose_new_pack(state: &AppState, args: NewPackArgs) -> Result<Outcome, Outcome> {
    let name = args.name.trim().chars().take(60).collect::<String>();
    if name.is_empty() {
        return Err(refused("a pack needs a name"));
    }
    if matches!(args.loader, Loader::Vanilla | Loader::Paper) {
        return Err(refused("a pack needs a mod loader: fabric, neoforge, forge or quilt"));
    }
    let targets = state.targets.get(&state.modrinth, &state.http).await.map_err(|error| refused(error.to_string()))?;
    targets.check(args.loader, &args.game_version).map_err(|error| refused(error.to_string()))?;
    let mut mods: Vec<String> = Vec::new();
    for bundle_id in &args.bundle_ids {
        let bundle = state.database.bundle(bundle_id).ok().flatten().ok_or_else(|| refused(format!("no bundle {bundle_id}; call list_bundles")))?;
        mods.extend(bundle.mods.into_iter().map(|entry| entry.project_id));
    }
    mods.extend(args.add.iter().cloned());
    mods.dedup();
    if mods.is_empty() {
        return Err(refused("give at least one bundle or mod"));
    }
    if mods.len() > 80 {
        return Err(refused("that is more than 80 mods; make it from fewer bundles"));
    }
    let edit = Edit { add: mods.clone(), game_version: Some(args.game_version.clone()), loader: Some(args.loader), allow_partial: true, ..Default::default() };
    let proposal = propose(&state.modrinth, &state.http, None, &edit, None).await.map_err(|error| refused(error.to_string()))?;
    let left_out: Vec<String> = proposal.resolution.unavailable.iter().map(|missing| format!("{} ({})", missing.title, missing.reason)).collect();
    let conflicts: Vec<String> = proposal.resolution.conflicts.iter().map(|conflict| format!("{} refuses {}", conflict.title, conflict.incompatible_with_title)).collect();
    if !conflicts.is_empty() {
        return Err(refused(format!("these refuse each other, so take one out first: {}", conflicts.join("; "))));
    }
    let fitting = proposal.lockfile.mods.len();
    if fitting == 0 {
        return Err(refused(format!("none of those mods have a file for {:?} {}; try another version", args.loader, args.game_version)));
    }
    let card = json!({
        "kind": "new_pack", "name": name, "game_version": args.game_version, "loader": args.loader, "mods": mods,
        "bundle_ids": args.bundle_ids, "mod_count": fitting, "left_out": left_out, "reason": args.reason,
    });
    Ok(Outcome {
        for_model: json!({ "proposed": format!("{name}: {fitting} mods including dependencies"), "left_out": left_out, "waiting_for": "the person to tap Apply; next comes the pre-flight (propose_verify)" }).to_string(),
        card: Some(card),
    })
}

fn revision_of(state: &AppState, pack_id: &str, number: Option<i64>) -> Result<(crate::model::Pack, crate::model::Revision), Outcome> {
    let pack = state.database.get_pack(pack_id).ok().flatten().ok_or_else(|| refused(format!("no pack {pack_id}; call list_packs")))?;
    let revision = match number {
        Some(number) => state.database.revision(pack_id, number).ok().flatten(),
        None => state.database.latest_revision(pack_id).ok().flatten(),
    }
    .ok_or_else(|| refused("no such revision"))?;
    Ok((pack, revision))
}

fn propose_verify(state: &AppState, args: RevisionArgs) -> Result<Outcome, Outcome> {
    let (pack, revision) = revision_of(state, &args.pack_id, args.revision)?;
    let players_joined = |verdict: &crate::model::Verification| verdict.client.as_ref().is_none_or(|check| check.status != crate::client_check::ClientStatus::Failed);
    match revision.verification.as_ref() {
        Some(verdict) if verdict.status == VerificationStatus::Running => {
            return Err(refused(format!("r{} is being verified right now: there is nothing to start. read_preflight shows how far it is, and the app tells this chat by itself when it finishes", revision.number)))
        }
        // "verified" is the server's half: a revision whose client crashed has not passed, and running it again is how a crash that comes and goes is told from one that stays
        Some(verdict) if verdict.status == VerificationStatus::Verified && players_joined(verdict) => {
            return Err(refused(format!("r{} already passed its pre-flight; it is ready to host (propose_server)", revision.number)))
        }
        _ => {}
    }
    let card = json!({ "kind": "verify", "pack_id": pack.id, "pack_name": pack.name, "revision": revision.number, "reason": args.reason });
    let for_model = json!({
        "proposed": format!("verify {} r{}", pack.name, revision.number), "takes": "about ten minutes for a big pack (the server boots, then a player joins)",
        "waiting_for": "the person to tap Apply",
        "after_apply": "the app tells this chat by itself when it finishes (a message starting \"Finished:\"); say you will report then, and do not ask them to check back",
    });
    Ok(Outcome { for_model: for_model.to_string(), card: Some(card) })
}

fn propose_server(state: &AppState, args: ServerArgs) -> Result<Outcome, Outcome> {
    let (pack, revision) = revision_of(state, &args.pack_id, args.revision)?;
    if let Some(memory) = &args.memory {
        if !MEMORY_STEPS.contains(&memory.as_str()) {
            return Err(refused(format!("memory must be one of {}", MEMORY_STEPS.join(", "))));
        }
    }
    let preflight = match revision.verification.as_ref().map(|verdict| verdict.status) {
        Some(VerificationStatus::Verified) => "passed",
        Some(VerificationStatus::Running) => "running",
        Some(VerificationStatus::Broken) => "failed",
        None => "not run",
    };
    let name = args.name.filter(|name| !name.trim().is_empty()).unwrap_or_else(|| format!("{} r{}", pack.name, revision.number));
    let card = json!({
        "kind": "new_server", "pack_id": pack.id, "pack_name": pack.name, "revision": revision.number,
        "name": name.trim().chars().take(60).collect::<String>(), "memory": args.memory, "preflight": preflight, "reason": args.reason,
    });
    let advice = match preflight {
        "passed" => "ready: after Apply, share the join address from the server page",
        "failed" => "the pre-flight failed: suggest fixing the pack first (the pack page shows why)",
        _ => "not verified yet: suggest the pre-flight (propose_verify) first, hosting may crash",
    };
    Ok(Outcome { for_model: json!({ "proposed": format!("host {name}"), "preflight": preflight, "advice": advice }).to_string(), card: Some(card) })
}
