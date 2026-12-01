//! the newest stable mod-loader build for a minecraft version, from each
//! loader's own metadata service. a pack pins it in its lockfile so a
//! revision rebuilds on the same loader forever.

use serde_json::Value;

use crate::error::{AppError, AppResult};
use crate::model::Loader;

/// neoforge versions encode the minecraft version: 1.21.1 -> 21.1.x, 26.3 -> 26.3.x
pub fn neoforge_prefix(game_version: &str) -> String {
    let trimmed = game_version.strip_prefix("1.").unwrap_or(game_version);
    let parts: Vec<&str> = trimmed.split('.').collect();
    let minor = parts.get(1).copied().unwrap_or("0");
    format!("{}.{}.", parts[0], minor)
}

pub async fn latest_loader_version(http: &reqwest::Client, loader: Loader, game_version: &str) -> AppResult<Option<String>> {
    let fetch = |url: String| async move {
        let response = http.get(&url).send().await?;
        if !response.status().is_success() {
            return Err(AppError::Upstream(format!("{url} answered {}", response.status())));
        }
        Ok::<Value, AppError>(response.json().await?)
    };
    match loader {
        Loader::Vanilla | Loader::Paper => Ok(None),
        Loader::Fabric => {
            let builds = fetch(format!("https://meta.fabricmc.net/v2/versions/loader/{game_version}")).await?;
            Ok(first_stable(&builds))
        }
        Loader::Quilt => {
            let builds = fetch(format!("https://meta.quiltmc.org/v3/versions/loader/{game_version}")).await?;
            Ok(first_stable(&builds).or_else(|| builds.pointer("/0/loader/version").and_then(Value::as_str).map(String::from)))
        }
        Loader::Forge => {
            let promotions =
                fetch("https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json".into()).await?;
            let promos = &promotions["promos"];
            Ok(promos[format!("{game_version}-recommended")]
                .as_str()
                .or_else(|| promos[format!("{game_version}-latest")].as_str())
                .map(String::from))
        }
        Loader::Neoforge => {
            let listing =
                fetch("https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/neoforge".into()).await?;
            let prefix = neoforge_prefix(game_version);
            Ok(listing["versions"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .rev()
                .find(|version| version.starts_with(&prefix) && !version.contains("beta"))
                .map(String::from))
        }
    }
}

fn first_stable(builds: &Value) -> Option<String> {
    builds
        .as_array()?
        .iter()
        .find(|build| build.pointer("/loader/stable").and_then(Value::as_bool).unwrap_or(false))
        .and_then(|build| build.pointer("/loader/version").and_then(Value::as_str))
        .map(String::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neoforge_prefixes() {
        assert_eq!(neoforge_prefix("1.21.1"), "21.1.");
        assert_eq!(neoforge_prefix("1.20.4"), "20.4.");
        assert_eq!(neoforge_prefix("1.21"), "21.0.");
        assert_eq!(neoforge_prefix("26.3"), "26.3.");
    }
}
