//! the modrinth v2 api: search, projects, versions, tags.
//!
//! responses are cached in memory for a few minutes, because browsing and
//! resolving ask for the same projects over and over, and modrinth asks
//! clients to stay under 300 requests a minute.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::Mutex;

use crate::error::{AppError, AppResult};

const API: &str = "https://api.modrinth.com/v2";
const CACHE_LIFETIME: Duration = Duration::from_secs(600);

#[derive(Clone)]
pub struct Modrinth {
    http: reqwest::Client,
    cache: Arc<Mutex<HashMap<String, (Instant, Value)>>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    pub icon_url: Option<String>,
    pub client_side: String,
    pub server_side: String,
    pub project_type: String,
    #[serde(default)]
    pub downloads: u64,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub game_versions: Vec<String>,
    #[serde(default)]
    pub loaders: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Version {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub version_number: String,
    pub version_type: String,
    pub game_versions: Vec<String>,
    pub loaders: Vec<String>,
    pub date_published: String,
    pub dependencies: Vec<Dependency>,
    pub files: Vec<VersionFile>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Dependency {
    pub version_id: Option<String>,
    pub project_id: Option<String>,
    pub dependency_type: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VersionFile {
    pub url: String,
    pub filename: String,
    pub primary: bool,
    pub size: u64,
    pub hashes: HashMap<String, String>,
}

impl Version {
    /// the file a launcher would install: the primary one, or the first
    pub fn primary_file(&self) -> Option<&VersionFile> {
        self.files.iter().find(|file| file.primary).or_else(|| self.files.first())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SearchHit {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    pub icon_url: Option<String>,
    pub author: String,
    pub downloads: u64,
    pub follows: u64,
    pub categories: Vec<String>,
    pub client_side: String,
    pub server_side: String,
    pub project_type: String,
    pub date_modified: String,
    #[serde(default)]
    pub versions: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SearchResults {
    pub hits: Vec<SearchHit>,
    pub offset: u64,
    pub limit: u64,
    pub total_hits: u64,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct SearchQuery {
    pub query: Option<String>,
    pub game_version: Option<String>,
    pub loader: Option<String>,
    pub category: Option<String>,
    pub project_type: Option<String>,
    /// relevance, downloads, follows, newest, updated
    pub sort: Option<String>,
    pub offset: Option<u64>,
    pub limit: Option<u64>,
}

impl Modrinth {
    pub fn new(contact: &str) -> Self {
        let http = reqwest::Client::builder()
            .user_agent(format!("fadedcraft/{} ({contact})", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(30))
            .build()
            .expect("http client builds");
        Modrinth { http, cache: Arc::new(Mutex::new(HashMap::new())) }
    }

    async fn get_json(&self, path_and_query: &str) -> AppResult<Value> {
        if let Some((stored_at, value)) = self.cache.lock().await.get(path_and_query) {
            if stored_at.elapsed() < CACHE_LIFETIME {
                return Ok(value.clone());
            }
        }
        let response = self.http.get(format!("{API}{path_and_query}")).send().await?;
        if response.status() == reqwest::StatusCode::NOT_FOUND {
            return Err(AppError::NotFound(format!("modrinth has nothing at {path_and_query}")));
        }
        if !response.status().is_success() {
            return Err(AppError::Upstream(format!("modrinth answered {} for {path_and_query}", response.status())));
        }
        let value: Value = response.json().await?;
        self.cache.lock().await.insert(path_and_query.to_string(), (Instant::now(), value.clone()));
        Ok(value)
    }

    async fn get<T: serde::de::DeserializeOwned>(&self, path_and_query: &str) -> AppResult<T> {
        let value = self.get_json(path_and_query).await?;
        serde_json::from_value(value).map_err(|error| AppError::Upstream(format!("unexpected modrinth shape: {error}")))
    }

    pub async fn search(&self, query: &SearchQuery) -> AppResult<SearchResults> {
        let mut facets: Vec<Vec<String>> =
            vec![vec![format!("project_type:{}", query.project_type.as_deref().unwrap_or("mod"))]];
        if let Some(game_version) = query.game_version.as_deref().filter(|value| !value.is_empty()) {
            facets.push(vec![format!("versions:{game_version}")]);
        }
        if let Some(loader) = query.loader.as_deref().filter(|value| !value.is_empty() && *value != "vanilla") {
            facets.push(vec![format!("categories:{loader}")]);
        }
        if let Some(category) = query.category.as_deref().filter(|value| !value.is_empty()) {
            facets.push(vec![format!("categories:{category}")]);
        }
        let parameters = [
            ("query", query.query.clone().unwrap_or_default()),
            ("facets", serde_json::to_string(&facets).expect("facets serialize")),
            ("index", query.sort.clone().unwrap_or_else(|| "relevance".into())),
            ("offset", query.offset.unwrap_or(0).to_string()),
            ("limit", query.limit.unwrap_or(24).min(100).to_string()),
        ];
        self.get(&format!("/search?{}", encode_query(&parameters))).await
    }

    pub async fn project(&self, id_or_slug: &str) -> AppResult<Project> {
        self.get(&format!("/project/{}", encode(id_or_slug))).await
    }

    /// versions of a project that run on this game version and loader, newest first
    pub async fn compatible_versions(&self, project: &str, game_version: &str, loader: &str) -> AppResult<Vec<Version>> {
        let parameters = [
            ("loaders", serde_json::to_string(&[loader]).expect("serializes")),
            ("game_versions", serde_json::to_string(&[game_version]).expect("serializes")),
        ];
        self.get(&format!("/project/{}/version?{}", encode(project), encode_query(&parameters))).await
    }

    pub async fn all_versions(&self, project: &str) -> AppResult<Vec<Version>> {
        self.get(&format!("/project/{}/version", encode(project))).await
    }

    /// versions keyed by the sha1 of one of their files (how a jar or an .mrpack entry is identified)
    pub async fn versions_by_sha1(&self, hashes: &[String]) -> AppResult<HashMap<String, Version>> {
        let response = self
            .http
            .post(format!("{API}/version_files"))
            .json(&serde_json::json!({ "hashes": hashes, "algorithm": "sha1" }))
            .send()
            .await?;
        if !response.status().is_success() {
            return Err(AppError::Upstream(format!("modrinth answered {} for version_files", response.status())));
        }
        Ok(response.json().await?)
    }

    pub async fn projects(&self, ids: &[String]) -> AppResult<Vec<Project>> {
        let mut projects = Vec::new();
        for chunk in ids.chunks(100) {
            let parameters = [("ids", serde_json::to_string(chunk).expect("serializes"))];
            let batch: Vec<Project> = self.get(&format!("/projects?{}", encode_query(&parameters))).await?;
            projects.extend(batch);
        }
        Ok(projects)
    }

    pub async fn download(&self, url: &str) -> AppResult<Vec<u8>> {
        let response = self.http.get(url).send().await?;
        if !response.status().is_success() {
            return Err(AppError::Upstream(format!("{url} answered {}", response.status())));
        }
        Ok(response.bytes().await?.to_vec())
    }

    /// minecraft releases modrinth knows, newest first
    pub async fn game_versions(&self) -> AppResult<Vec<Value>> {
        self.get("/tag/game_version").await
    }

    pub async fn categories(&self) -> AppResult<Vec<Value>> {
        self.get("/tag/category").await
    }
}

fn encode(value: &str) -> String {
    value
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (byte as char).to_string(),
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

fn encode_query(parameters: &[(&str, String)]) -> String {
    parameters
        .iter()
        .map(|(key, value)| format!("{key}={}", encode(value)))
        .collect::<Vec<_>>()
        .join("&")
}
