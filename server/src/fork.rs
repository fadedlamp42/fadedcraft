//! forking a server: a new, permanent server set up like an existing one, on
//! any pack revision (a newer one, or another pack entirely).
//!
//! this is the way around a breaking change. moving a server to a revision
//! that drops mods can cost the world those mods' blocks; a fork leaves the
//! original exactly as it is, still playable, and tries the new revision on
//! a copy of the world (or on a fresh one, when the change is too big for
//! the old world). its settings come along as an unsaved preset: memory,
//! java, autofix, backups, sleep, the server.properties values someone
//! chose, and every config file someone edited.

use serde::Deserialize;

use crate::error::{AppError, AppResult};
use crate::model::Server;
use crate::monitor::Phase;
use crate::presets;
use crate::state::AppState;

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum WorldChoice {
    /// a copy of the original's world; the original keeps its own
    #[default]
    Copy,
    /// minecraft generates a new world (with the original's seed setting, if one was chosen)
    Fresh,
}

#[derive(Debug, Deserialize)]
pub struct ForkRequest {
    pub name: String,
    /// defaults to the original's pack
    pub pack_id: Option<String>,
    /// defaults to that pack's latest revision
    pub revision: Option<i64>,
    #[serde(default)]
    pub world: WorldChoice,
    /// boot it right away (default); false leaves it stopped, to adjust before its first start
    #[serde(default = "start_right_away")]
    pub start: bool,
}

fn start_right_away() -> bool {
    true
}

/// minecraft upgrades a world forward but refuses to open one saved by a newer version
pub fn is_older_version(candidate: &str, than: &str) -> bool {
    let parts = |version: &str| version.split('.').map(|part| part.parse::<u32>().unwrap_or(0)).collect::<Vec<_>>();
    parts(candidate) < parts(than)
}

pub async fn fork(state: &AppState, original: &Server, request: ForkRequest) -> AppResult<Server> {
    if original.preview_of.is_some() {
        return Err(AppError::BadRequest("fork the real server, not its preview".into()));
    }
    let name = request.name.trim();
    if name.is_empty() {
        return Err(AppError::BadRequest("give the new server a name".into()));
    }
    let pack_id = request.pack_id.or_else(|| original.pack_id.clone()).ok_or_else(|| AppError::BadRequest("pick a pack for the new server".into()))?;
    let pack = state.database.get_pack(&pack_id)?.ok_or_else(|| AppError::NotFound(format!("no pack {pack_id}")))?;
    let revision = match request.revision {
        Some(number) => state.database.revision(&pack_id, number)?,
        None => state.database.latest_revision(&pack_id)?,
    }
    .ok_or_else(|| AppError::NotFound("no such revision".into()))?;
    let game_version = revision.lockfile.game_version.clone();
    let source_directory = state.hosting.data_directory(&original.id);
    if request.world == WorldChoice::Copy {
        if crate::backups::world_folders(&source_directory).is_empty() {
            return Err(AppError::BadRequest("the original has no world yet; fork with a fresh world instead".into()));
        }
        if is_older_version(&game_version, &original.game_version) {
            return Err(AppError::BadRequest(format!(
                "minecraft cannot open a {} world in {game_version}; fork with a fresh world, or pick a revision on {} or newer",
                original.game_version, original.game_version
            )));
        }
    }

    let edited = state.database.edited_config_paths(&original.id)?;
    let preset = presets::capture(original, &source_directory, &edited);
    let mut forked = Server::hosted(name.to_string(), game_version, revision.lockfile.loader, state.next_free_port()?, preset.settings.memory.clone());
    forked.pack_id = Some(pack.id.clone());
    forked.revision = Some(revision.number);
    let forked_directory = state.hosting.data_directory(&forked.id);

    if request.world == WorldChoice::Copy {
        let live = state.hosting.status(&original.id).await.phase == Phase::Ready;
        if live {
            let _ = crate::lifecycle::command(state, original, "save-off").await;
            let _ = crate::lifecycle::command(state, original, "save-all flush").await;
        }
        let (from, to) = (source_directory.clone(), forked_directory.clone());
        let copied = tokio::task::spawn_blocking(move || crate::upgrade::copy_world_and_settings(&from, &to)).await;
        if live {
            let _ = crate::lifecycle::command(state, original, "save-on").await;
        }
        copied.map_err(|error| AppError::Internal(error.into()))?.map_err(|error| AppError::Internal(error.into()))?;
    }
    let written = presets::apply(&preset, &mut forked, &forked_directory)?;
    rename_generated_motd(&forked_directory, &original.name, &forked.name)?;
    state.database.insert_server(&forked)?;
    for (path, before, after) in &written {
        state.database.record_config_edit(&forked.id, path, before.as_deref(), after)?;
    }
    crate::verify::stage_pack(&state.hosting, &forked, &pack, &revision)?;
    let world = if request.world == WorldChoice::Copy { "a copy of its world" } else { "a fresh world" };
    state
        .hosting
        .note(&original.id, format!("[fadedcraft] forked as {} ({}) on {} r{} with {world}; this server is unchanged", forked.name, forked.id, pack.name, revision.number))
        .await;
    if !request.start {
        state.hosting.set_phase(&forked.id, Phase::Stopped).await;
        return Ok(forked);
    }
    let background = state.clone();
    let launched = forked.clone();
    tokio::spawn(async move {
        if let Err(error) = crate::lifecycle::start(&background, &launched).await {
            background.hosting.note(&launched.id, format!("[fadedcraft] ERROR launching: {error}")).await;
        }
    });
    Ok(forked)
}

/// a copied server.properties carries the original's generated motd
/// ("Aged r3 (fadedcraft)"), which would list the fork under the old name.
/// a motd someone wrote is theirs and stays.
fn rename_generated_motd(directory: &std::path::Path, original_name: &str, forked_name: &str) -> AppResult<()> {
    let path = directory.join("server.properties");
    let Ok(text) = std::fs::read_to_string(&path) else { return Ok(()) };
    let mut file = crate::properties::PropertiesFile::parse(&text);
    if file.get("motd").as_deref() == Some(presets::generated_motd(original_name).as_str()) {
        file.set("motd", &presets::generated_motd(forked_name));
        std::fs::write(&path, file.render()).map_err(|error| AppError::Internal(error.into()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_world_may_go_forward_but_never_back() {
        assert!(is_older_version("1.20.1", "1.21.1"));
        assert!(!is_older_version("1.21.1", "1.20.1"));
        assert!(!is_older_version("1.20.1", "1.20.1"));
        assert!(is_older_version("1.20", "1.20.1"));
    }

    #[test]
    fn a_generated_motd_follows_the_fork_and_a_written_one_stays() {
        let directory = std::env::temp_dir().join(format!("fadedcraft-fork-motd-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(directory.join("server.properties"), "motd=Aged r3 (fadedcraft)\nmax-players=2\n").unwrap();
        rename_generated_motd(&directory, "Aged r3", "Aged r4").unwrap();
        assert!(std::fs::read_to_string(directory.join("server.properties")).unwrap().contains("motd=Aged r4 (fadedcraft)"));
        std::fs::write(directory.join("server.properties"), "motd=Our world\n").unwrap();
        rename_generated_motd(&directory, "Aged r3", "Aged r4").unwrap();
        assert!(std::fs::read_to_string(directory.join("server.properties")).unwrap().contains("motd=Our world"));
        let _ = std::fs::remove_dir_all(&directory);
    }
}
