//! laying out a minecraft client for a pack revision, the way a launcher does,
//! so the client check (`client_check.rs`) can start it.
//!
//! the game directory gets every file of the .mrpack index a client installs
//! (env.client is not "unsupported"), sha1-checked, then the pack's
//! `overrides/` and `client-overrides/` on top. downloaded files are kept in a
//! cache by sha1, so verifying the next revision of a pack downloads only what
//! changed.
//!
//! the loader is pinned to the pack's own version: its launcher profile comes
//! from the loader's metadata service and its libraries are fetched here,
//! since headlessmc only looks for them on mojang's library server.

use std::io::{Cursor, Read};
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use futures_util::{stream, StreamExt};
use serde_json::Value;
use sha1::{Digest, Sha1};

use crate::model::{Loader, Pack, Revision};
use crate::mrpack;

const PARALLEL_DOWNLOADS: usize = 8;
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(300);

/// what staging laid out
#[derive(Debug, PartialEq)]
pub struct Staged {
    pub files: usize,
    pub server_only_skipped: usize,
}

fn sha1_hex(bytes: &[u8]) -> String {
    Sha1::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// a relative path that stays inside the game directory, or None
pub fn safe_relative_path(path: &str) -> Option<PathBuf> {
    let candidate = PathBuf::from(path);
    let inside = !path.is_empty() && candidate.components().all(|component| matches!(component, Component::Normal(_)));
    inside.then_some(candidate)
}

/// whether a client installs this .mrpack index entry
pub fn client_installs(entry: &Value) -> bool {
    entry.pointer("/env/client").and_then(Value::as_str) != Some("unsupported")
}

/// fetch a url into the sha1 cache (once), verified, and return the cached path
pub(crate) async fn cached_download(http: &reqwest::Client, cache: &Path, url: &str, sha1: Option<&str>) -> anyhow::Result<PathBuf> {
    let name = match sha1 {
        Some(hash) => hash.to_string(),
        None => sha1_hex(url.as_bytes()),
    };
    let cached = cache.join(&name);
    if cached.exists() {
        return Ok(cached);
    }
    let bytes = http.get(url).timeout(DOWNLOAD_TIMEOUT).send().await?.error_for_status()?.bytes().await?;
    if let Some(expected) = sha1 {
        anyhow::ensure!(sha1_hex(&bytes) == expected, "{url} does not match its sha1");
    }
    let partial = cache.join(format!("{name}.partial"));
    std::fs::write(&partial, &bytes)?;
    std::fs::rename(&partial, &cached)?;
    Ok(cached)
}

fn place(cached: &Path, target: &Path) -> anyhow::Result<()> {
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    // a hard link costs nothing when the cache is on the same disk; a copy otherwise
    if std::fs::hard_link(cached, target).is_err() {
        std::fs::copy(cached, target)?;
    }
    Ok(())
}

/// write `overrides/`, then `client-overrides/` over it, from the pack's overrides zip into the game directory
pub fn extract_client_overrides(zip_bytes: &[u8], game: &Path) -> anyhow::Result<usize> {
    let mut archive = zip::ZipArchive::new(Cursor::new(zip_bytes))?;
    let mut written = 0;
    for prefix in ["overrides/", "client-overrides/"] {
        for position in 0..archive.len() {
            let mut entry = archive.by_index(position)?;
            let name = entry.name().to_string();
            let Some(relative) = name.strip_prefix(prefix).and_then(safe_relative_path) else { continue };
            if entry.is_dir() {
                continue;
            }
            let target = game.join(relative);
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes)?;
            std::fs::write(target, bytes)?;
            written += 1;
        }
    }
    Ok(written)
}

/// one index entry: downloaded into the cache (once) and placed in the game directory
async fn fetch_into(http: reqwest::Client, files_cache: PathBuf, game: PathBuf, entry: Value) -> anyhow::Result<()> {
    let path = entry["path"].as_str().and_then(safe_relative_path).ok_or_else(|| anyhow::anyhow!("unsafe path {}", entry["path"]))?;
    let url = entry.pointer("/downloads/0").and_then(Value::as_str).ok_or_else(|| anyhow::anyhow!("{} has no download", path.display()))?;
    let cached = cached_download(&http, &files_cache, url, entry.pointer("/hashes/sha1").and_then(Value::as_str)).await?;
    place(&cached, &game.join(path))
}

/// lay out the client game directory for one revision
pub async fn stage(http: &reqwest::Client, cache: &Path, pack: &Pack, revision: &Revision, overrides: Option<&[u8]>, game: &Path) -> anyhow::Result<Staged> {
    let files_cache = cache.join("files");
    std::fs::create_dir_all(&files_cache)?;
    let index = mrpack::index(pack, revision.number, &revision.lockfile);
    let entries: Vec<Value> = index["files"].as_array().cloned().unwrap_or_default();
    let wanted: Vec<Value> = entries.iter().filter(|entry| client_installs(entry)).cloned().collect();
    let count = wanted.len();
    let fetches = wanted.into_iter().map(|entry| fetch_into(http.clone(), files_cache.clone(), game.to_path_buf(), entry));
    let results: Vec<anyhow::Result<()>> = stream::iter(fetches).buffer_unordered(PARALLEL_DOWNLOADS).collect().await;
    if let Some(error) = results.into_iter().find_map(Result::err) {
        return Err(error);
    }
    if let Some(bytes) = overrides {
        extract_client_overrides(bytes, game)?;
    }
    // no first-launch screens, and keep playing when the (absent) window loses focus
    let options = game.join("options.txt");
    let existing = std::fs::read_to_string(&options).unwrap_or_default();
    std::fs::write(&options, format!("{existing}{}onboardAccessibility:false\npauseOnLostFocus:false\n", if existing.is_empty() || existing.ends_with('\n') { "" } else { "\n" }))?;
    Ok(Staged { files: count, server_only_skipped: entries.len() - count })
}

/// where a loader's launcher profile is published, for the loaders the client check covers
pub fn profile_url(loader: Loader, game_version: &str, loader_version: &str) -> Option<String> {
    match loader {
        Loader::Fabric => Some(format!("https://meta.fabricmc.net/v2/versions/loader/{game_version}/{loader_version}/profile/json")),
        Loader::Quilt => Some(format!("https://meta.quiltmc.org/v3/versions/loader/{game_version}/{loader_version}/profile/json")),
        _ => None,
    }
}

/// "group:artifact:version[:classifier]" as a maven repository path
pub fn maven_path(name: &str) -> Option<String> {
    let parts: Vec<&str> = name.split(':').collect();
    let (group, artifact, version) = (parts.first()?, parts.get(1)?, parts.get(2)?);
    let classifier = parts.get(3).map(|classifier| format!("-{classifier}")).unwrap_or_default();
    Some(format!("{}/{artifact}/{version}/{artifact}-{version}{classifier}.jar", group.replace('.', "/")))
}

/// install the pinned loader's launcher profile and libraries into the shared minecraft directory; returns the profile id
pub async fn install_loader(http: &reqwest::Client, minecraft: &Path, loader: Loader, game_version: &str, loader_version: &str) -> anyhow::Result<String> {
    let url = profile_url(loader, game_version, loader_version).ok_or_else(|| anyhow::anyhow!("no client profile for {loader:?}"))?;
    let profile: Value = http.get(&url).send().await?.error_for_status()?.json().await?;
    let id = profile["id"].as_str().ok_or_else(|| anyhow::anyhow!("{url} has no id"))?.to_string();
    let versions = minecraft.join("versions").join(&id);
    std::fs::create_dir_all(&versions)?;
    std::fs::write(versions.join(format!("{id}.json")), serde_json::to_vec_pretty(&profile)?)?;
    for library in profile["libraries"].as_array().into_iter().flatten() {
        let (Some(name), Some(base)) = (library["name"].as_str(), library["url"].as_str()) else { continue };
        let Some(path) = maven_path(name) else { continue };
        let target = minecraft.join("libraries").join(&path);
        if target.exists() {
            continue;
        }
        let bytes = http.get(format!("{}/{path}", base.trim_end_matches('/'))).timeout(DOWNLOAD_TIMEOUT).send().await?.error_for_status()?.bytes().await?;
        if let Some(expected) = library["sha1"].as_str() {
            anyhow::ensure!(sha1_hex(&bytes) == expected, "{name} does not match its sha1");
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&target, bytes)?;
    }
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Write;

    #[test]
    fn paths_must_stay_inside_the_game_directory() {
        assert_eq!(safe_relative_path("mods/sodium.jar"), Some(PathBuf::from("mods/sodium.jar")));
        assert_eq!(safe_relative_path("../escape.jar"), None);
        assert_eq!(safe_relative_path("/etc/passwd"), None);
        assert_eq!(safe_relative_path(""), None);
    }

    #[test]
    fn a_client_skips_only_what_says_it_is_unsupported_there() {
        assert!(client_installs(&json!({ "env": { "client": "required", "server": "unsupported" } })));
        assert!(client_installs(&json!({ "env": { "client": "optional" } })));
        assert!(client_installs(&json!({ "path": "resourcepacks/x.zip" })), "no env means everywhere");
        assert!(!client_installs(&json!({ "env": { "client": "unsupported", "server": "required" } })));
    }

    #[test]
    fn maven_names_become_repository_paths() {
        assert_eq!(maven_path("net.fabricmc:fabric-loader:0.19.5").unwrap(), "net/fabricmc/fabric-loader/0.19.5/fabric-loader-0.19.5.jar");
        assert_eq!(maven_path("net.fabricmc:sponge-mixin:0.17.4+mixin.0.8.7").unwrap(), "net/fabricmc/sponge-mixin/0.17.4+mixin.0.8.7/sponge-mixin-0.17.4+mixin.0.8.7.jar");
        assert_eq!(maven_path("org.lwjgl:lwjgl:3.3.1:natives-linux").unwrap(), "org/lwjgl/lwjgl/3.3.1/lwjgl-3.3.1-natives-linux.jar");
        assert_eq!(maven_path("broken"), None);
    }

    #[test]
    fn only_fabric_and_quilt_have_a_client_profile_so_far() {
        assert!(profile_url(Loader::Fabric, "1.20.1", "0.19.5").unwrap().ends_with("/loader/1.20.1/0.19.5/profile/json"));
        assert!(profile_url(Loader::Quilt, "1.20.1", "0.26.0").is_some());
        assert!(profile_url(Loader::Forge, "1.20.1", "47.2.0").is_none());
        assert!(profile_url(Loader::Neoforge, "1.21.1", "21.1.1").is_none());
    }

    #[test]
    fn client_overrides_land_on_top_and_server_overrides_stay_out() {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default();
        for (name, body) in [("client-overrides/config/a.toml", "client"), ("overrides/config/a.toml", "shared"), ("server-overrides/config/b.toml", "server"), ("overrides/../evil", "no")] {
            zip.start_file(name, options).unwrap();
            zip.write_all(body.as_bytes()).unwrap();
        }
        let bytes = zip.finish().unwrap().into_inner();
        let game = tempfile::tempdir().unwrap();
        extract_client_overrides(&bytes, game.path()).unwrap();
        assert_eq!(std::fs::read_to_string(game.path().join("config/a.toml")).unwrap(), "client", "client-overrides win, as in a launcher");
        assert!(!game.path().join("config/b.toml").exists());
        assert!(!game.path().parent().unwrap().join("evil").exists());
    }
}
