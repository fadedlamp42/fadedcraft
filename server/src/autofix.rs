//! carrying out the fixes diagnose.rs proposes, and watching hosted servers
//! so a crash fadedcraft recognizes is repaired and booted again without
//! anyone touching it.
//!
//! server fixes (memory, java, port, a property, a stray jar) change the
//! server. pack fixes (a missing library, an update, a client-only mod)
//! write a NEW revision built from the one the server runs, so every repair
//! is visible in the pack's history and can be undone like any edit. the
//! world is backed up before a server moves to a repaired revision, since
//! removing a mod can remove its blocks from the world.

use std::time::Duration;

use crate::changes::{propose, Edit};
use crate::diagnose::{diagnose, next_automatic_fix, Context, Diagnosis, FixAction};
use crate::error::{AppError, AppResult};
use crate::loaders::latest_loader_version;
use crate::model::{Revision, Server, SideSupport};
use crate::monitor::Phase;
use crate::properties::{apply_edits, PropertiesFile};
use crate::state::AppState;

/// repairs autofix makes in a row before it stops and leaves the rest to a person
pub const MAX_REPAIRS: usize = 5;

/// the log a diagnosis reads: the error lines kept around a crash, then the
/// recent tail, both from the current launch only (an earlier boot's crash
/// is history once autofix repaired it)
pub async fn evidence_lines(state: &AppState, server_id: &str) -> Vec<String> {
    let status = state.hosting.status(server_id).await;
    let tail = state.hosting.log_tail(server_id, 800).await;
    let launch_start = tail.iter().rposition(|line| line.starts_with(crate::hosting::LAUNCH_MARKER)).unwrap_or(0);
    let mut lines = status.error_lines.clone();
    lines.extend(tail.into_iter().skip(launch_start));
    lines
}

pub async fn diagnose_server(state: &AppState, server: &Server) -> Vec<Diagnosis> {
    let lines = evidence_lines(state, &server.id).await;
    let status = state.hosting.status(&server.id).await;
    let revision = server_revision(state, server).ok().flatten();
    let context = Context {
        lockfile: revision.as_ref().map(|revision| &revision.lockfile),
        memory: &server.memory,
        image_tag: &server.image_tag(),
        default_image_tag: crate::docker::java_tag(&server.game_version),
        exit_code: status.exit_code,
        stopping: state.hosting.is_stopping(&server.id).await,
    };
    diagnose(&lines, &context)
}

fn server_revision(state: &AppState, server: &Server) -> AppResult<Option<Revision>> {
    match (&server.pack_id, server.revision) {
        (Some(pack_id), Some(number)) => Ok(state.database.revision(pack_id, number)?),
        _ => Ok(None),
    }
}

/// a modrinth project for the id a loader printed ("balm-fabric", "kotlinforforge"),
/// that has a build for the pack's target. a mod id is not a slug: fabric's
/// `athena` is the project slugged `athena-ctm`, while the slug `athena`
/// belongs to an unrelated project with no 1.20.1 fabric build. so a slug
/// match only counts when it can actually be installed here; otherwise a
/// target-filtered search is matched on slug or title.
pub async fn project_for_mod_id(state: &AppState, mod_id: &str, game_version: &str, loader: crate::model::Loader) -> AppResult<String> {
    let normalized = |text: &str| text.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_lowercase();
    let mut candidates = vec![if mod_id == "fabric" { "fabric-api".to_string() } else { mod_id.to_string() }];
    for suffix in ["-fabric", "_fabric", "-forge", "_forge", "-neoforge", "-quilt"] {
        if let Some(stripped) = mod_id.strip_suffix(suffix) {
            candidates.push(stripped.to_string());
        }
    }
    candidates.push(mod_id.replace('_', "-"));
    let installable = |project_id: String| async move {
        let versions = state.modrinth.compatible_versions(&project_id, game_version, loader.modrinth_name()).await.unwrap_or_default();
        (!versions.is_empty()).then_some(project_id)
    };
    for candidate in &candidates {
        if let Ok(project) = state.modrinth.project(candidate).await {
            if let Some(id) = installable(project.id).await {
                return Ok(id);
            }
        }
    }
    let wanted: Vec<String> = candidates.iter().map(|candidate| normalized(candidate)).collect();
    let query = crate::modrinth::SearchQuery {
        query: Some(mod_id.to_string()),
        game_version: Some(game_version.to_string()),
        loader: Some(loader.modrinth_name().to_string()),
        limit: Some(20),
        ..Default::default()
    };
    let hits = state.modrinth.search(&query).await?.hits;
    // exact slug or title first, then a slug that starts with the id ("athena" -> "athena-ctm")
    let exact = hits.iter().find(|hit| wanted.contains(&normalized(&hit.slug)) || wanted.contains(&normalized(&hit.title)));
    let prefixed = hits.iter().find(|hit| hit.slug.starts_with(&format!("{}-", candidates[0])));
    exact
        .or(prefixed)
        .map(|hit| hit.project_id.clone())
        .ok_or_else(|| AppError::NotFound(format!("no modrinth project for {mod_id} has a build for {game_version} {}", loader.modrinth_name())))
}

/// write the revision a pack fix produces, from `base`; returns its number and message
pub async fn fix_pack(state: &AppState, pack_id: &str, base: &Revision, action: &FixAction, actor: &str) -> AppResult<(i64, String)> {
    let label = |text: String| format!("{actor}: {text} (from r{})", base.number);
    let lockfile = &base.lockfile;
    let (next, message) = match action {
        FixAction::MakeClientOnly { project_id, title } => {
            let mut next = lockfile.clone();
            let entry = next.mods.iter_mut().find(|entry| &entry.project_id == project_id).ok_or_else(|| AppError::NotFound(format!("{title} is not in r{}", base.number)))?;
            if entry.server_side == SideSupport::Unsupported {
                return Err(AppError::BadRequest(format!("{title} is already skipped on servers")));
            }
            entry.server_side = SideSupport::Unsupported;
            (next, label(format!("skip {title} on servers (client-only)")))
        }
        FixAction::UpdateLoader => {
            let mut next = lockfile.clone();
            next.loader_version = latest_loader_version(&state.http, lockfile.loader, &lockfile.game_version).await?;
            if next.loader_version == lockfile.loader_version {
                return Err(AppError::BadRequest("the loader is already on its newest stable build".into()));
            }
            let message = label(format!("loader {} -> {}", lockfile.loader_version.clone().unwrap_or_default(), next.loader_version.clone().unwrap_or_default()));
            (next, message)
        }
        FixAction::AddMod { mod_id } => {
            let project = project_for_mod_id(state, mod_id, &lockfile.game_version, lockfile.loader).await?;
            // in the pack but skipped on servers (marked client-only earlier): install it there again
            let skipped = lockfile.mods.iter().position(|entry| entry.project_id == project && entry.server_side == SideSupport::Unsupported);
            match skipped {
                Some(position) => {
                    let mut next = lockfile.clone();
                    next.mods[position].server_side = SideSupport::Required;
                    let title = next.mods[position].title.clone();
                    (next, label(format!("install {title} on servers again (the server needs it)")))
                }
                None => proposed(state, base, Edit { add: vec![project], ..Default::default() }, &label(format!("add {mod_id}"))).await?,
            }
        }
        FixAction::UpdateMod { project_id, title } => {
            proposed(state, base, Edit { unpin: vec![project_id.clone()], ..Default::default() }, &label(format!("update {title}"))).await?
        }
        FixAction::PinMod { project_id, title, version_id, version_number } => {
            let edit = Edit { pin: [(project_id.clone(), version_id.clone())].into(), ..Default::default() };
            proposed(state, base, edit, &label(format!("set {title} to {version_number}"))).await?
        }
        FixAction::RemoveMod { project_id, title } => {
            if let Some(needer) = lockfile.mods.iter().find(|entry| &entry.project_id == project_id).and_then(|entry| entry.required_by.clone()) {
                let needer = lockfile.mods.iter().find(|entry| entry.project_id == needer).map(|entry| entry.title.clone()).unwrap_or(needer);
                return Err(AppError::BadRequest(format!("{title} is there because {needer} needs it; remove {needer} instead")));
            }
            proposed(state, base, Edit { remove: vec![project_id.clone()], ..Default::default() }, &label(format!("remove {title}"))).await?
        }
        other => return Err(AppError::BadRequest(format!("{other:?} does not change the pack"))),
    };
    let number = state.database.append_revision(pack_id, &message, &next)?;
    Ok((number, message))
}

async fn proposed(state: &AppState, base: &Revision, edit: Edit, message: &str) -> AppResult<(crate::model::Lockfile, String)> {
    let proposal = propose(&state.modrinth, &state.http, Some(&base.lockfile), &edit, None).await?;
    if !proposal.resolution.is_clean() {
        let why: Vec<String> = proposal.resolution.unavailable.iter().map(|entry| format!("{}: {}", entry.title, entry.reason)).collect();
        return Err(AppError::BadRequest(format!("that would not resolve ({})", why.join("; "))));
    }
    if proposal.diff.is_empty() {
        return Err(AppError::BadRequest("nothing to change: it is already on its newest compatible build".into()));
    }
    Ok((proposal.lockfile, message.to_string()))
}

/// apply one fix to a hosted server (pack fixes move it to the repaired revision); returns what changed
pub async fn fix_server(state: &AppState, server_id: &str, action: &FixAction, actor: &str) -> AppResult<String> {
    let mut server = state.database.get_server(server_id)?.ok_or_else(|| AppError::NotFound(format!("no server {server_id}")))?;
    let data_directory = state.hosting.data_directory(&server.id);
    let description = match action {
        FixAction::RaiseMemory { to } | FixAction::LowerMemory { to } => {
            let description = format!("memory {} -> {to}", server.memory);
            server.memory = to.clone();
            description
        }
        FixAction::UseJava { tag } => {
            let description = format!("java {} -> {tag}", server.image_tag());
            server.java_tag = Some(tag.clone());
            description
        }
        FixAction::ChangePort => {
            let port = state.next_free_port_except(Some(server.port))?;
            let description = format!("port {} -> {port}", server.port);
            server.port = port;
            description
        }
        FixAction::Relaunch => "booted again".into(),
        FixAction::SetProperty { key, value } => {
            let path = data_directory.join("server.properties");
            let mut file = PropertiesFile::parse(&std::fs::read_to_string(&path).unwrap_or_default());
            apply_edits(&mut file, &[(key.clone(), value.clone())])?;
            std::fs::write(&path, file.render()).map_err(|error| AppError::Internal(error.into()))?;
            format!("{key}={value}")
        }
        FixAction::RemoveStrayFile { file } => {
            if file.contains('/') || file.contains("..") || !file.ends_with(".jar") {
                return Err(AppError::BadRequest(format!("{file} is not a jar in mods/")));
            }
            let path = data_directory.join("mods").join(file);
            if path.exists() {
                std::fs::remove_file(&path).map_err(|error| AppError::Internal(error.into()))?;
            }
            format!("deleted the extra mods/{file}")
        }
        FixAction::RestoreBackup => {
            let restored = crate::backups::restore_latest(state, &server).await?;
            format!("restored backup {restored}")
        }
        pack_fix => {
            let base = server_revision(state, &server)?.ok_or_else(|| AppError::BadRequest("this server does not run a pack".into()))?;
            let pack_id = server.pack_id.clone().expect("a server with a revision has a pack");
            let (number, message) = fix_pack(state, &pack_id, &base, pack_fix, actor).await?;
            if data_directory.join("world").exists() {
                crate::backups::create(state, &server, "before-repair").await?;
            }
            let pack = state.database.get_pack(&pack_id)?.ok_or_else(|| AppError::NotFound(format!("no pack {pack_id}")))?;
            let revision = state.database.revision(&pack_id, number)?.expect("just written");
            server.revision = Some(number);
            crate::verify::stage_pack(&state.hosting, &server, &pack, &revision)?;
            format!("{message} -> r{number}")
        }
    };
    state.database.update_server(&server)?;
    Ok(description)
}

/// follow one launch of a server; when it fails in a way autofix knows, repair and boot again
pub fn watch(state: AppState, server_id: String) {
    tokio::spawn(async move {
        let generation = state.hosting.status(&server_id).await.generation;
        loop {
            tokio::time::sleep(Duration::from_secs(3)).await;
            let status = state.hosting.status(&server_id).await;
            if status.generation != generation {
                return;
            }
            let stopping = state.hosting.is_stopping(&server_id).await;
            let exited_badly = status.phase == Phase::Stopped && !stopping && status.exit_code.unwrap_or(0) != 0;
            if status.phase == Phase::Stopped && !exited_badly {
                return;
            }
            if status.phase != Phase::Crashed && !exited_badly {
                continue;
            }
            // loaders print the specifics just after the fatal line
            tokio::time::sleep(Duration::from_secs(6)).await;
            repair_and_relaunch(&state, &server_id).await;
            return;
        }
    });
}

async fn repair_and_relaunch(state: &AppState, server_id: &str) {
    let note = |line: String| async move { state.hosting.note(server_id, format!("[fadedcraft] autofix: {line}")).await };
    let Ok(Some(server)) = state.database.get_server(server_id) else { return };
    if !server.autofix {
        note("off for this server; the diagnosis is on the server page".into()).await;
        return;
    }
    let diagnoses = diagnose_server(state, &server).await;
    loop {
        let tried = state.hosting.tried_fixes(server_id).await;
        if tried.len() >= MAX_REPAIRS {
            note(format!("stopped after {MAX_REPAIRS} repairs; the rest needs a person")).await;
            return;
        }
        let Some((diagnosis, fix)) = next_automatic_fix(&diagnoses, &tried) else {
            let what = diagnoses.first().map(|diagnosis| diagnosis.title.clone()).unwrap_or_else(|| "this crash is not one fadedcraft recognizes yet".into());
            note(format!("nothing it can do on its own ({what})")).await;
            return;
        };
        note(format!("{}: {}", diagnosis.title, fix.label)).await;
        match fix_server(state, server_id, &fix.action, "autofix").await {
            Ok(description) => {
                state.hosting.record_repair(server_id, fix.action.key(), description.clone()).await;
                note(format!("done ({description}); booting again")).await;
                let Ok(Some(server)) = state.database.get_server(server_id) else { return };
                if let Err(error) = crate::lifecycle::start(state, &server).await {
                    note(format!("could not boot again: {error}")).await;
                }
                return;
            }
            Err(error) => {
                state.hosting.record_repair(server_id, fix.action.key(), format!("tried {}: {error}", fix.label)).await;
                note(format!("{} did not work: {error}", fix.label)).await;
            }
        }
    }
}
