//! world backups: a .tar.gz of the world folders and the settings saved with
//! them, taken on a schedule and before anything risky, kept on this machine
//! and copied to a second one with rsync.
//!
//! a running server is told to finish writing (save-all flush) and to hold
//! further writes (save-off) while the archive is made, so the copy is
//! consistent. restoring never deletes the world it replaces: the old
//! folders are renamed aside.

use std::collections::HashMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use flate2::write::GzEncoder;
use flate2::Compression;
use serde::Serialize;
use tokio::sync::Mutex;

use crate::error::{AppError, AppResult};
use crate::model::Server;
use crate::monitor::Phase;
use crate::properties::PropertiesFile;
use crate::state::AppState;

/// files saved beside the world so a restore brings back the same rules and people
pub const SETTINGS_FILES: &[&str] = &["server.properties", "ops.json", "whitelist.json", "banned-players.json", "banned-ips.json"];
pub const SETTINGS_DIRECTORIES: &[&str] = &["config", "defaultconfigs"];

#[derive(Clone, Debug, Serialize)]
pub struct Backup {
    pub name: String,
    pub size: u64,
    pub created_at: String,
    /// why it was taken: scheduled, manual, before-restore, before-repair
    pub reason: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct SyncStatus {
    pub remote: String,
    pub ok: bool,
    pub message: String,
    pub at: String,
}

/// the last copy-to-remote result per server, for the ui
pub type SyncLog = Arc<Mutex<HashMap<String, SyncStatus>>>;

/// this server's backup folder: `<backups>/<server-name>-<id>`, readable by a
/// person browsing the folder and still unique. an existing folder is found by
/// its id suffix, so renaming a server never orphans its backups.
pub fn directory(state: &AppState, server_id: &str) -> PathBuf {
    let root = state.config.backups_directory();
    let suffix = format!("-{server_id}");
    let existing = std::fs::read_dir(&root)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().to_string())
        .find(|name| name == server_id || name.ends_with(&suffix));
    if let Some(name) = existing {
        return root.join(name);
    }
    let name = state.database.get_server(server_id).ok().flatten().map(|server| server.name).unwrap_or_default();
    root.join(folder_name(&name, server_id))
}

/// "Cozy Survival r6" + "8f513602e1" -> "cozy-survival-r6-8f513602e1"
pub fn folder_name(server_name: &str, server_id: &str) -> String {
    let slug: String = server_name
        .chars()
        .map(|character| if character.is_ascii_alphanumeric() { character.to_ascii_lowercase() } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    if slug.is_empty() { server_id.to_string() } else { format!("{slug}-{server_id}") }
}

/// the world folders a server has: the level-name folder and its nether and end (paper splits them)
pub fn world_folders(data_directory: &Path) -> Vec<String> {
    let properties = PropertiesFile::parse(&std::fs::read_to_string(data_directory.join("server.properties")).unwrap_or_default());
    let level = properties.get("level-name").unwrap_or_else(|| "world".into());
    [level.clone(), format!("{level}_nether"), format!("{level}_the_end")]
        .into_iter()
        .filter(|folder| data_directory.join(folder).is_dir())
        .collect()
}

pub fn list(state: &AppState, server_id: &str) -> Vec<Backup> {
    let mut backups: Vec<Backup> = std::fs::read_dir(directory(state, server_id))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().to_string();
            let stem = name.strip_suffix(".tar.gz")?.to_string();
            let (stamp, reason) = stem.split_once('_').and_then(|(day, rest)| {
                let (time, reason) = rest.split_once('_')?;
                Some((format!("{day}_{time}"), reason.to_string()))
            })?;
            let created_at = chrono::NaiveDateTime::parse_from_str(&stamp, "%Y-%m-%d_%H%M%S").ok()?.and_utc().to_rfc3339();
            Some(Backup { size: entry.metadata().map(|meta| meta.len()).unwrap_or(0), name, created_at, reason })
        })
        .collect();
    backups.sort_by(|a, b| b.name.cmp(&a.name));
    backups
}

/// take a backup now; `reason` becomes part of its name
pub async fn create(state: &AppState, server: &Server, reason: &str) -> AppResult<Backup> {
    let data_directory = state.hosting.data_directory(&server.id);
    let folders = world_folders(&data_directory);
    if folders.is_empty() {
        return Err(AppError::BadRequest("there is no world yet: start the server once to generate it".into()));
    }
    let live = state.hosting.status(&server.id).await.phase == Phase::Ready;
    if live {
        let _ = crate::lifecycle::command(state, server, "save-off").await;
        let _ = crate::lifecycle::command(state, server, "save-all flush").await;
    }
    let target_directory = directory(state, &server.id);
    std::fs::create_dir_all(&target_directory).map_err(|error| AppError::Internal(error.into()))?;
    let name = format!("{}_{reason}.tar.gz", chrono::Utc::now().format("%Y-%m-%d_%H%M%S"));
    let path = target_directory.join(&name);
    let source = data_directory.clone();
    let written = tokio::task::spawn_blocking(move || write_archive(&source, &folders, &path)).await;
    if live {
        let _ = crate::lifecycle::command(state, server, "save-on").await;
    }
    written.map_err(|error| AppError::Internal(error.into()))?.map_err(AppError::Internal)?;
    state.hosting.note(&server.id, format!("[fadedcraft] backed up the world as {name}")).await;
    prune_local(state, &server.id);
    sync_in_background(state.clone(), server.id.clone());
    list(state, &server.id).into_iter().find(|backup| backup.name == name).ok_or_else(|| AppError::Internal(anyhow::anyhow!("backup vanished")))
}

fn write_archive(source: &Path, folders: &[String], path: &Path) -> anyhow::Result<()> {
    let partial = path.with_extension("partial");
    let mut archive = tar::Builder::new(GzEncoder::new(File::create(&partial)?, Compression::default()));
    for folder in folders {
        archive.append_dir_all(folder, source.join(folder))?;
    }
    for directory in SETTINGS_DIRECTORIES.iter().filter(|directory| source.join(directory).is_dir()) {
        archive.append_dir_all(directory, source.join(directory))?;
    }
    for file in SETTINGS_FILES.iter().filter(|file| source.join(file).is_file()) {
        archive.append_path_with_name(source.join(file), file)?;
    }
    archive.into_inner()?.finish()?;
    std::fs::rename(&partial, path)?;
    Ok(())
}

fn prune_local(state: &AppState, server_id: &str) {
    for old in list(state, server_id).into_iter().skip(state.config.backups_kept) {
        let _ = std::fs::remove_file(directory(state, server_id).join(old.name));
    }
}

/// copy this server's backups to the remote and trim the remote to the same count
pub fn sync_in_background(state: AppState, server_id: String) {
    let Some(remote) = state.config.backup_remote.clone() else { return };
    tokio::spawn(async move {
        let source = format!("{}/", directory(&state, &server_id).display());
        let folder = directory(&state, &server_id).file_name().map(|name| name.to_string_lossy().to_string()).unwrap_or(server_id.clone());
        let destination = format!("{remote}/{folder}/");
        let copied = tokio::process::Command::new("rsync").args(["-a", "--partial", "--mkpath", &source, &destination]).output().await;
        let (ok, message) = match copied {
            Ok(output) if output.status.success() => {
                let (host, path) = remote.split_once(':').unwrap_or(("", &remote));
                let trim = format!("cd {path}/{folder} && ls -1t *.tar.gz | tail -n +{} | xargs -r rm --", state.config.backups_kept + 1);
                if !host.is_empty() {
                    let _ = tokio::process::Command::new("ssh").args(["-o", "BatchMode=yes", host, &trim]).output().await;
                }
                (true, format!("copied to {destination}"))
            }
            Ok(output) => (false, String::from_utf8_lossy(&output.stderr).trim().to_string()),
            Err(error) => (false, format!("rsync could not run: {error}")),
        };
        if !ok {
            tracing::warn!(server = %server_id, %message, "backup copy to the remote failed");
        }
        state.backups.lock().await.insert(server_id, SyncStatus { remote, ok, message, at: crate::model::now() });
    });
}

fn require_stopped(running: bool) -> AppResult<()> {
    if running {
        return Err(AppError::BadRequest("stop the server first: a world cannot be swapped while it is being played".into()));
    }
    Ok(())
}

/// rename the current world folders aside with `suffix`; nothing is deleted
fn set_aside(data_directory: &Path, suffix: &str) -> AppResult<Vec<String>> {
    let stamp = chrono::Utc::now().format("%Y-%m-%d_%H%M%S");
    world_folders(data_directory)
        .into_iter()
        .map(|folder| {
            let aside = format!("{folder}.{suffix}-{stamp}");
            std::fs::rename(data_directory.join(&folder), data_directory.join(&aside)).map_err(|error| AppError::Internal(error.into()))?;
            Ok(aside)
        })
        .collect()
}

pub async fn restore(state: &AppState, server: &Server, name: &str) -> AppResult<String> {
    require_stopped(state.hosting.is_running(&server.id).await)?;
    let path = directory(state, &server.id).join(name.replace(['/', '\\'], ""));
    if !path.is_file() {
        return Err(AppError::NotFound(format!("no backup {name}")));
    }
    let data_directory = state.hosting.data_directory(&server.id);
    if !world_folders(&data_directory).is_empty() {
        create(state, server, "before-restore").await?;
    }
    let kept = set_aside(&data_directory, "replaced")?;
    let target = data_directory.clone();
    tokio::task::spawn_blocking(move || -> anyhow::Result<()> {
        let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(File::open(path)?));
        archive.unpack(target)?;
        Ok(())
    })
    .await
    .map_err(|error| AppError::Internal(error.into()))?
    .map_err(AppError::Internal)?;
    let note = format!("restored {name}; the world it replaced is kept as {}", kept.join(", "));
    state.hosting.note(&server.id, format!("[fadedcraft] {note}")).await;
    Ok(note)
}

pub async fn restore_latest(state: &AppState, server: &Server) -> AppResult<String> {
    let latest = list(state, &server.id).into_iter().find(|backup| backup.reason != "before-restore").ok_or_else(|| AppError::NotFound("there are no backups of this world".into()))?;
    restore(state, server, &latest.name).await?;
    Ok(latest.name)
}

/// back up and set the world aside, so the next start generates a fresh one
pub async fn new_world(state: &AppState, server: &Server) -> AppResult<String> {
    require_stopped(state.hosting.is_running(&server.id).await)?;
    let data_directory = state.hosting.data_directory(&server.id);
    if world_folders(&data_directory).is_empty() {
        return Ok("there was no world yet; the next start generates one".into());
    }
    create(state, server, "before-new-world").await?;
    let kept = set_aside(&data_directory, "retired")?;
    Ok(format!("the old world is backed up and kept as {}; the next start generates a new one", kept.join(", ")))
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|meta| meta.modified()).ok()
}

/// every ten minutes: back up each server whose interval has passed, if it ran or its world changed since
pub fn spawn_scheduler(state: AppState) {
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(600)).await;
            for server in state.database.list_servers().unwrap_or_default().into_iter().filter(|server| !server.ephemeral && server.backup_interval_hours > 0) {
                let newest = list(&state, &server.id).into_iter().next();
                let last = newest.as_ref().and_then(|backup| chrono::DateTime::parse_from_rfc3339(&backup.created_at).ok()).map(|time| time.with_timezone(&chrono::Utc));
                let due = last.map(|time| chrono::Utc::now() - time >= chrono::Duration::hours(server.backup_interval_hours as i64)).unwrap_or(true);
                if !due {
                    continue;
                }
                let running = state.hosting.status(&server.id).await.phase == Phase::Ready;
                let data_directory = state.hosting.data_directory(&server.id);
                let changed = world_folders(&data_directory).iter().filter_map(|folder| modified(&data_directory.join(folder).join("level.dat"))).any(|time| {
                    last.map(|last| chrono::DateTime::<chrono::Utc>::from(time) > last).unwrap_or(true)
                });
                if running || changed {
                    if let Err(error) = create(&state, &server, "scheduled").await {
                        tracing::warn!(server = %server.id, %error, "scheduled backup failed");
                    }
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_folders_are_named_for_people_and_unique() {
        assert_eq!(folder_name("Cozy Survival r6", "8f513602e1"), "cozy-survival-r6-8f513602e1");
        assert_eq!(folder_name("  ", "8f513602e1"), "8f513602e1");
        assert_eq!(folder_name("Création!! (test)", "ab"), "cr-ation-test-ab");
    }
}
