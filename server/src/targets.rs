//! which minecraft versions each loader can actually run, so the ui only
//! ever offers a combination that exists.
//!
//! every list comes from the loader's own metadata service (the same ones
//! loaders.rs installs from), intersected with mojang's full releases. a
//! loader whose service did not answer is reported as unknown rather than
//! empty: "we could not check" and "there is nothing" are different facts.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::Value;
use tokio::sync::Mutex;

use crate::error::{AppError, AppResult};
use crate::loaders::neoforge_prefix;
use crate::model::Loader;
use crate::modrinth::Modrinth;

const LIFETIME: Duration = Duration::from_secs(6 * 3600);
const ALL_LOADERS: [Loader; 6] = [Loader::Vanilla, Loader::Paper, Loader::Fabric, Loader::Quilt, Loader::Forge, Loader::Neoforge];

#[derive(Clone, Debug, Serialize)]
pub struct Targets {
    /// every full minecraft release, newest first
    pub releases: Vec<String>,
    /// loader -> the releases it has a build for, newest first; None when its service did not answer
    pub loaders: BTreeMap<String, Option<Vec<String>>>,
    /// loader -> why its list is unknown
    pub unknown_because: BTreeMap<String, String>,
}

impl Targets {
    /// Ok when the pair exists, or when the loader's list is unknown (the install step will say)
    pub fn check(&self, loader: Loader, game_version: &str) -> AppResult<()> {
        let key = loader_key(loader);
        match self.loaders.get(&key) {
            Some(Some(versions)) if !versions.iter().any(|version| version == game_version) => Err(AppError::BadRequest(format!(
                "{} has no build for minecraft {game_version}; pick one of the versions it offers",
                crate::model::loader_label(loader)
            ))),
            _ => Ok(()),
        }
    }
}

#[derive(Clone, Default)]
pub struct TargetCache {
    cached: Arc<Mutex<Option<(Instant, Targets)>>>,
}

impl TargetCache {
    pub async fn get(&self, modrinth: &Modrinth, http: &reqwest::Client) -> AppResult<Targets> {
        if let Some((stored_at, targets)) = self.cached.lock().await.as_ref() {
            if stored_at.elapsed() < LIFETIME {
                return Ok(targets.clone());
            }
        }
        let targets = build(modrinth, http).await?;
        *self.cached.lock().await = Some((Instant::now(), targets.clone()));
        Ok(targets)
    }
}

pub fn loader_key(loader: Loader) -> String {
    serde_json::to_value(loader).expect("loader serializes").as_str().unwrap_or("vanilla").to_string()
}

async fn build(modrinth: &Modrinth, http: &reqwest::Client) -> AppResult<Targets> {
    let releases: Vec<String> = modrinth
        .game_versions()
        .await?
        .into_iter()
        .filter(|version| version["version_type"] == "release")
        .filter_map(|version| version["version"].as_str().map(String::from))
        .collect();
    let mut loaders = BTreeMap::new();
    let mut unknown_because = BTreeMap::new();
    for loader in ALL_LOADERS {
        match supported(http, loader, &releases).await {
            Ok(versions) => {
                loaders.insert(loader_key(loader), Some(versions));
            }
            Err(error) => {
                tracing::warn!(loader = ?loader, %error, "loader metadata unavailable");
                loaders.insert(loader_key(loader), None);
                unknown_because.insert(loader_key(loader), error.to_string());
            }
        }
    }
    Ok(Targets { releases, loaders, unknown_because })
}

async fn fetch(http: &reqwest::Client, url: &str) -> AppResult<Value> {
    let response = http.get(url).send().await?;
    if !response.status().is_success() {
        return Err(AppError::Upstream(format!("{url} answered {}", response.status())));
    }
    Ok(response.json().await?)
}

/// releases (newest first) that `loader` can run
async fn supported(http: &reqwest::Client, loader: Loader, releases: &[String]) -> AppResult<Vec<String>> {
    let keep = |available: &dyn Fn(&str) -> bool| releases.iter().filter(|release| available(release)).cloned().collect();
    match loader {
        Loader::Vanilla => Ok(releases.to_vec()),
        Loader::Fabric | Loader::Quilt => {
            let url = if loader == Loader::Fabric {
                "https://meta.fabricmc.net/v2/versions/game"
            } else {
                "https://meta.quiltmc.org/v3/versions/game"
            };
            let listed = names(&fetch(http, url).await?, "version");
            Ok(keep(&|release| listed.iter().any(|name| name == release)))
        }
        Loader::Forge => {
            let promotions = fetch(http, "https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json").await?;
            let promoted: Vec<String> = promotions["promos"]
                .as_object()
                .map(|promos| promos.keys().filter_map(|key| key.rsplit_once('-').map(|(version, _)| version.to_string())).collect())
                .unwrap_or_default();
            Ok(keep(&|release| promoted.iter().any(|version| version == release)))
        }
        Loader::Neoforge => {
            let listing = fetch(http, "https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/neoforge").await?;
            let builds: Vec<String> = listing["versions"].as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect();
            Ok(neoforge_releases(releases, &builds))
        }
        Loader::Paper => {
            let projects = fetch(http, "https://fill.papermc.io/v3/projects/paper").await;
            let listed: Vec<String> = match projects {
                // v3: {"versions": {"1.21": ["1.21.4", "1.21.3"], ...}}
                Ok(value) => value["versions"]
                    .as_object()
                    .map(|groups| groups.values().flat_map(|group| names(group, "")).collect())
                    .unwrap_or_default(),
                Err(_) => names(&fetch(http, "https://api.papermc.io/v2/projects/paper").await?["versions"], ""),
            };
            Ok(keep(&|release| listed.iter().any(|name| name == release)))
        }
    }
}

/// releases with at least one non-beta neoforge build, by neoforge's version scheme
pub fn neoforge_releases(releases: &[String], builds: &[String]) -> Vec<String> {
    releases
        .iter()
        .filter(|release| {
            let prefix = neoforge_prefix(release);
            builds.iter().any(|build| build.starts_with(&prefix) && !build.contains("beta"))
        })
        .cloned()
        .collect()
}

/// strings from an array of strings, or from one field of an array of objects
fn names(value: &Value, field: &str) -> Vec<String> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| if field.is_empty() { entry.as_str() } else { entry[field].as_str() })
        .map(String::from)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn neoforge_offers_only_releases_with_a_stable_build() {
        let releases = strings(&["1.21.4", "1.21.1", "1.20.4", "1.20.1"]);
        let builds = strings(&["20.4.237", "21.1.77", "21.4.0-beta"]);
        assert_eq!(neoforge_releases(&releases, &builds), strings(&["1.21.1", "1.20.4"]));
    }

    #[test]
    fn an_unknown_loader_list_does_not_block_and_a_known_one_does() {
        let mut loaders = BTreeMap::new();
        loaders.insert("fabric".to_string(), Some(strings(&["1.21.1"])));
        loaders.insert("forge".to_string(), None);
        let targets = Targets { releases: strings(&["1.21.1", "1.8.9"]), loaders, unknown_because: BTreeMap::new() };
        assert!(targets.check(Loader::Fabric, "1.21.1").is_ok());
        assert!(targets.check(Loader::Fabric, "1.8.9").is_err());
        assert!(targets.check(Loader::Forge, "1.8.9").is_ok());
    }
}
