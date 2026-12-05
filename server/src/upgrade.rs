//! moving a live world to another revision of its pack, safely.
//!
//! three steps, each its own route, so a person sees every one:
//!
//! 1. the plan: what the move adds, removes and updates, and a scan of the
//!    real world for everything the removed mods own (`world_scan`).
//! 2. the preview: a second server with a copy of the world and the server's
//!    settings, running the new revision. it stays up so people can join it,
//!    walk around, open their chests and see how it feels; autofix works on it
//!    like on any server.
//! 3. the move: only after a preview reached "Done". the real world is backed
//!    up, moved to whatever revision the preview ended on (autofix may have
//!    repaired it further) and started; the preview is then removed.
//!
//! nothing here edits the pack: a server only ever moves between revisions
//! that already exist, so old worlds stay on old revisions until a person moves them.

use std::path::Path;

use serde::Serialize;

use crate::changes::{diff, Diff};
use crate::error::{AppError, AppResult};
use crate::model::{Revision, Server};
use crate::monitor::Phase;
use crate::state::AppState;
use crate::world_scan::{self, ModFootprint, WorldScan};

/// a mod leaving the world, with the ids the game knows it by
#[derive(Clone, Debug, Serialize)]
pub struct Leaving {
    pub project_id: String,
    pub title: String,
    pub mod_ids: Vec<String>,
    /// where the world holds things from it; empty when nothing was found
    pub footprints: Vec<ModFootprint>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Plan {
    pub from_revision: i64,
    pub to_revision: i64,
    pub diff: Diff,
    pub leaving: Vec<Leaving>,
    pub scan: WorldScan,
    /// the preview running this move, if any
    pub preview: Option<Server>,
    /// a preview of exactly this target reached "Done", so the move may go ahead
    pub preview_booted: bool,
    /// players whose vanilla stats a mod changed (max health and the like); a removed
    /// mod leaves them changed, and the move can put them back
    pub players: Vec<crate::players::PlayerStats>,
}

pub fn revision_of(state: &AppState, server: &Server, number: Option<i64>) -> AppResult<Revision> {
    let pack_id = server.pack_id.as_deref().ok_or_else(|| AppError::BadRequest("this server does not run a pack".into()))?;
    let found = match number {
        Some(number) => state.database.revision(pack_id, number)?,
        None => state.database.latest_revision(pack_id)?,
    };
    found.ok_or_else(|| AppError::NotFound("no such revision".into()))
}

/// the namespaces of a mod as installed on this server, read from its jar;
/// the slug is the fallback for a server that never installed it
fn installed_mod_ids(data_directory: &Path, file_name: &str, slug: &str) -> Vec<String> {
    let ids = world_scan::mod_ids_in_jar(&data_directory.join("mods").join(file_name));
    if ids.is_empty() {
        vec![slug.replace('-', "_")]
    } else {
        ids
    }
}

pub fn preview_for(state: &AppState, server_id: &str) -> AppResult<Option<Server>> {
    Ok(state.database.list_servers()?.into_iter().find(|candidate| candidate.preview_of.as_deref() == Some(server_id)))
}

/// what moving `server` to `target` would do, with the world scanned for what leaves
pub async fn plan(state: &AppState, server: &Server, target: Option<i64>) -> AppResult<Plan> {
    let current = revision_of(state, server, server.revision)?;
    let target = revision_of(state, server, target)?;
    let changes = diff(&current.lockfile, &target.lockfile);
    let data_directory = state.hosting.data_directory(&server.id);
    let mut leaving: Vec<Leaving> = changes
        .removed
        .iter()
        .map(|gone| Leaving {
            project_id: gone.project_id.clone(),
            title: gone.title.clone(),
            mod_ids: installed_mod_ids(&data_directory, &gone.file_name, &gone.slug),
            footprints: vec![],
        })
        .collect();
    let all_ids: Vec<String> = leaving.iter().flat_map(|gone| gone.mod_ids.clone()).collect();
    // a running server holds chunks in memory; write them out so the scan sees the world as it is
    if !all_ids.is_empty() && state.hosting.status(&server.id).await.phase == Phase::Ready {
        let _ = crate::lifecycle::command(state, server, "save-all flush").await;
    }
    let directory = data_directory.clone();
    let scan = tokio::task::spawn_blocking(move || world_scan::scan(&directory, &all_ids)).await.map_err(|error| AppError::Internal(error.into()))?;
    for gone in &mut leaving {
        gone.footprints = scan.footprints.iter().filter(|footprint| gone.mod_ids.contains(&footprint.mod_id) && !footprint.is_empty()).cloned().collect();
    }
    let preview = preview_for(state, &server.id)?;
    let preview_booted = match &preview {
        Some(preview) => preview.revision.unwrap_or(0) >= target.number && state.hosting.status(&preview.id).await.boot_seconds.is_some(),
        None => false,
    };
    let players = crate::players::inspect(&state.hosting.data_directory(&server.id), &crate::api_players::world_folder(state, server)).into_iter().filter(|player| !player.changed.is_empty()).collect();
    Ok(Plan { from_revision: current.number, to_revision: target.number, diff: changes, leaving, scan, preview, preview_booted, players })
}

/// copy a server's worlds and settings into another server's directory,
/// leaving out its mods (the new revision installs its own)
pub(crate) fn copy_world_and_settings(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    let folders = crate::backups::world_folders(from);
    for folder in folders.iter().map(String::as_str).chain(crate::backups::SETTINGS_DIRECTORIES.iter().copied()) {
        if from.join(folder).is_dir() {
            copy_tree(&from.join(folder), &to.join(folder))?;
        }
    }
    for file in crate::backups::SETTINGS_FILES.iter().chain(["usercache.json"].iter()) {
        if from.join(file).is_file() {
            std::fs::copy(from.join(file), to.join(file))?;
        }
    }
    // a world's session.lock belongs to the server holding it open
    for folder in folders {
        let _ = std::fs::remove_file(to.join(folder).join("session.lock"));
    }
    Ok(())
}

fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

/// start a preview of `server` on `target`: a copy of its world and settings on
/// a new port, booted with autofix on. replaces an older preview of the same server.
pub async fn start_preview(state: &AppState, server: &Server, target: Option<i64>) -> AppResult<Server> {
    if server.preview_of.is_some() {
        return Err(AppError::BadRequest("this is already a preview".into()));
    }
    let target = revision_of(state, server, target)?;
    let pack_id = server.pack_id.clone().expect("revision_of checked the pack");
    let pack = state.database.get_pack(&pack_id)?.ok_or_else(|| AppError::NotFound(format!("no pack {pack_id}")))?;
    if let Some(old) = preview_for(state, &server.id)? {
        end_preview(state, &old).await?;
    }
    let source_directory = state.hosting.data_directory(&server.id);
    if crate::backups::world_folders(&source_directory).is_empty() {
        return Err(AppError::BadRequest("there is no world yet: start the server once to generate it".into()));
    }
    let mut preview = Server::hosted(
        format!("{} (preview of r{})", server.name, target.number),
        target.lockfile.game_version.clone(),
        target.lockfile.loader,
        state.next_free_port()?,
        server.memory.clone(),
    );
    preview.pack_id = Some(pack_id);
    preview.revision = Some(target.number);
    preview.java_tag = server.java_tag.clone();
    preview.preview_of = Some(server.id.clone());
    // a preview is thrown away; its world is a copy and needs no backups of its own, and it is for looking at, so it never sleeps
    preview.backup_interval_hours = 0;
    preview.sleep_after_minutes = 0;
    let live = state.hosting.status(&server.id).await.phase == Phase::Ready;
    if live {
        let _ = crate::lifecycle::command(state, server, "save-off").await;
        let _ = crate::lifecycle::command(state, server, "save-all flush").await;
    }
    let preview_directory = state.hosting.data_directory(&preview.id);
    let (from, to) = (source_directory.clone(), preview_directory.clone());
    let copied = tokio::task::spawn_blocking(move || copy_world_and_settings(&from, &to)).await;
    if live {
        let _ = crate::lifecycle::command(state, server, "save-on").await;
    }
    copied.map_err(|error| AppError::Internal(error.into()))?.map_err(|error| AppError::Internal(error.into()))?;
    state.database.insert_server(&preview)?;
    crate::verify::stage_pack(&state.hosting, &preview, &pack, &target)?;
    state.hosting.note(&server.id, format!("[fadedcraft] preview of r{} started as {} on port {}", target.number, preview.id, preview.port)).await;
    let background = state.clone();
    let launched = preview.clone();
    tokio::spawn(async move {
        if let Err(error) = crate::lifecycle::start(&background, &launched).await {
            background.hosting.note(&launched.id, format!("[fadedcraft] ERROR launching: {error}")).await;
        }
    });
    Ok(preview)
}

pub async fn end_preview(state: &AppState, preview: &Server) -> AppResult<()> {
    if preview.preview_of.is_none() {
        return Err(AppError::BadRequest("only a preview can be ended; this is a real server".into()));
    }
    state.hosting.set_scheduled(&preview.id, None).await;
    state.hosting.remove(&preview.id).await?;
    state.database.delete_server(&preview.id)?;
    Ok(())
}

/// move the real world to what its preview runs. refuses without a preview that
/// reached "Done", and while the real server is running (stop it first, with a
/// countdown, so nobody is cut off mid-fight).
/// `reset_player_stats`: after the backup, put players' changed vanilla stats back (a removed
/// mod's three-heart max health otherwise stays on them)
pub async fn move_to_preview(state: &AppState, server: &Server, reset_player_stats: bool) -> AppResult<String> {
    let preview = preview_for(state, &server.id)?.ok_or_else(|| AppError::BadRequest("preview the move first; it boots a copy of the world on the new revision".into()))?;
    if state.hosting.status(&preview.id).await.boot_seconds.is_none() {
        return Err(AppError::BadRequest("the preview has not finished booting; wait for it to say Done".into()));
    }
    if state.hosting.is_running(&server.id).await {
        return Err(AppError::BadRequest("stop the server first, so nobody is playing while it moves".into()));
    }
    let target = revision_of(state, server, preview.revision)?;
    let pack_id = server.pack_id.clone().expect("revision_of checked the pack");
    let pack = state.database.get_pack(&pack_id)?.ok_or_else(|| AppError::NotFound(format!("no pack {pack_id}")))?;
    let from = server.revision.unwrap_or(0);
    let backup = crate::backups::create(state, server, &format!("before-move-to-r{}", target.number)).await?;
    // the server is stopped, so every player file can be edited safely
    let reset = if reset_player_stats {
        crate::players::reset_offline(&state.hosting.data_directory(&server.id), &crate::api_players::world_folder(state, server), None).map_err(AppError::Internal)?
    } else {
        vec![]
    };
    let mut moved = server.clone();
    moved.revision = Some(target.number);
    moved.game_version = target.lockfile.game_version.clone();
    moved.loader = target.lockfile.loader;
    // whatever the preview needed to boot (autofix may have raised memory or changed java) carries over
    moved.memory = crate::verify::larger_memory(&server.memory, &preview.memory);
    moved.java_tag = preview.java_tag.clone().or(moved.java_tag);
    state.database.update_server(&moved)?;
    crate::verify::stage_pack(&state.hosting, &moved, &pack, &target)?;
    end_preview(state, &preview).await?;
    let mut description = format!("moved from r{from} to r{} (backup {} first)", target.number, backup.name);
    if !reset.is_empty() {
        description.push_str(&format!("; {}", reset.join("; ")));
    }
    state.hosting.note(&server.id, format!("[fadedcraft] {description}")).await;
    state.hosting.forget_repairs(&server.id).await;
    crate::lifecycle::start(state, &moved).await?;
    Ok(description)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_preview_copies_the_world_and_settings_but_not_the_mods_or_the_lock() {
        let source = tempfile::tempdir().unwrap();
        let target = tempfile::tempdir().unwrap();
        let world = source.path().join("world");
        std::fs::create_dir_all(world.join("region")).unwrap();
        std::fs::write(world.join("level.dat"), b"x").unwrap();
        std::fs::write(world.join("session.lock"), b"x").unwrap();
        std::fs::write(world.join("region/r.0.0.mca"), b"x").unwrap();
        std::fs::create_dir_all(source.path().join("mods")).unwrap();
        std::fs::write(source.path().join("mods/create.jar"), b"x").unwrap();
        std::fs::create_dir_all(source.path().join("config")).unwrap();
        std::fs::write(source.path().join("config/create.toml"), b"x").unwrap();
        std::fs::write(source.path().join("server.properties"), b"pvp=false\n").unwrap();
        std::fs::write(source.path().join("ops.json"), b"[]").unwrap();
        let destination = target.path().join("preview");
        copy_world_and_settings(source.path(), &destination).unwrap();
        assert!(destination.join("world/region/r.0.0.mca").exists());
        assert!(destination.join("config/create.toml").exists());
        assert!(destination.join("ops.json").exists());
        assert_eq!(std::fs::read_to_string(destination.join("server.properties")).unwrap(), "pvp=false\n");
        assert!(!destination.join("mods").exists(), "the new revision installs its own mods");
        assert!(!destination.join("world/session.lock").exists());
    }
}
