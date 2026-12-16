//! the resolver against an in-memory catalog, no network.

use std::collections::{HashMap, HashSet};

use super::*;
use crate::error::AppError;
use crate::modrinth::{Dependency, VersionFile};

#[derive(Default)]
struct Catalog {
    projects: HashMap<String, Project>,
    versions: Vec<Version>,
}

impl Catalog {
    fn project(mut self, id: &str) -> Self {
        self.projects.insert(
            id.into(),
            Project {
                id: id.into(),
                slug: id.into(),
                title: id.to_uppercase(),
                description: String::new(),
                icon_url: None,
                client_side: "required".into(),
                server_side: "required".into(),
                project_type: "mod".into(),
                downloads: 0,
                categories: vec![],
                game_versions: vec![],
                loaders: vec![],
            },
        );
        self
    }

    fn version(mut self, project: &str, id: &str, game: &str, channel: &str, date: &str, deps: &[(&str, &str)]) -> Self {
        self.versions.push(Version {
            id: id.into(),
            project_id: project.into(),
            name: id.into(),
            version_number: id.into(),
            version_type: channel.into(),
            game_versions: vec![game.into()],
            loaders: vec!["fabric".into()],
            date_published: date.into(),
            dependencies: deps
                .iter()
                .map(|(kind, other)| Dependency {
                    version_id: None,
                    project_id: Some((*other).into()),
                    dependency_type: (*kind).into(),
                })
                .collect(),
            files: vec![VersionFile {
                url: format!("https://cdn.example/{id}.jar"),
                filename: format!("{id}.jar"),
                primary: true,
                size: 1,
                hashes: HashMap::from([("sha1".into(), "aa".into()), ("sha512".into(), "bb".into())]),
            }],
        });
        self
    }
}

impl Source for Catalog {
    async fn project(&self, id: &str) -> AppResult<Project> {
        self.projects.get(id).cloned().ok_or_else(|| AppError::NotFound(id.into()))
    }
    async fn compatible_versions(&self, project: &str, game_version: &str, _loader: &str) -> AppResult<Vec<Version>> {
        Ok(self
            .versions
            .iter()
            .filter(|v| v.project_id == project && v.game_versions.iter().any(|g| g == game_version))
            .cloned()
            .collect())
    }
}

fn chosen(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|id| id.to_string()).collect()
}

#[tokio::test]
async fn newest_release_beats_newer_beta() {
    let catalog = Catalog::default()
        .project("sodium")
        .version("sodium", "s-1.0", "1.21.1", "release", "2026-01-01", &[])
        .version("sodium", "s-2.0-beta", "1.21.1", "beta", "2026-06-01", &[]);
    let result = resolve(&catalog, "1.21.1", Loader::Fabric, &chosen(&["sodium"]), &HashMap::new(), &HashMap::new(), &HashSet::new()).await.unwrap();
    assert_eq!(result.mods[0].version_id, "s-1.0");
}

#[tokio::test]
async fn required_dependencies_are_pulled_in_and_attributed() {
    let catalog = Catalog::default()
        .project("lithium")
        .project("fabric-api")
        .version("lithium", "l-1", "1.21.1", "release", "2026-01-01", &[("required", "fabric-api"), ("optional", "nope")])
        .version("fabric-api", "f-1", "1.21.1", "release", "2026-01-01", &[]);
    let result = resolve(&catalog, "1.21.1", Loader::Fabric, &chosen(&["lithium"]), &HashMap::new(), &HashMap::new(), &HashSet::new()).await.unwrap();
    assert_eq!(result.mods.len(), 2, "optional dependency must not be installed");
    let api = result.mods.iter().find(|m| m.project_id == "fabric-api").unwrap();
    assert_eq!(api.required_by.as_deref(), Some("lithium"));
    assert!(result.is_clean());
}

#[tokio::test]
async fn a_pin_survives_when_it_still_fits() {
    let catalog = Catalog::default()
        .project("sodium")
        .version("sodium", "s-old", "1.21.1", "release", "2026-01-01", &[])
        .version("sodium", "s-new", "1.21.1", "release", "2026-06-01", &[]);
    let pins = HashMap::from([("sodium".to_string(), "s-old".to_string())]);
    let result = resolve(&catalog, "1.21.1", Loader::Fabric, &chosen(&["sodium"]), &pins, &HashMap::new(), &HashSet::new()).await.unwrap();
    assert_eq!(result.mods[0].version_id, "s-old");
}

#[tokio::test]
async fn retargeting_reports_what_has_no_build() {
    let catalog = Catalog::default()
        .project("sodium")
        .project("ancient")
        .version("sodium", "s-120", "1.20.1", "release", "2025-01-01", &[])
        .version("sodium", "s-121", "1.21.1", "release", "2026-01-01", &[])
        .version("ancient", "a-120", "1.20.1", "release", "2025-01-01", &[]);
    let pins = HashMap::from([("sodium".to_string(), "s-120".to_string())]);
    let result = resolve(&catalog, "1.21.1", Loader::Fabric, &chosen(&["sodium", "ancient"]), &pins, &HashMap::new(), &HashSet::new()).await.unwrap();
    assert_eq!(result.mods.len(), 1);
    assert_eq!(result.mods[0].version_id, "s-121", "a pin that no longer fits is replaced");
    assert_eq!(result.unavailable[0].project_id, "ancient");
    assert!(!result.is_clean());
}

#[tokio::test]
async fn declared_incompatibility_is_a_conflict() {
    let catalog = Catalog::default()
        .project("optifabric")
        .project("sodium")
        .version("optifabric", "o-1", "1.21.1", "release", "2026-01-01", &[("incompatible", "sodium")])
        .version("sodium", "s-1", "1.21.1", "release", "2026-01-01", &[]);
    let result =
        resolve(&catalog, "1.21.1", Loader::Fabric, &chosen(&["optifabric", "sodium"]), &HashMap::new(), &HashMap::new(), &HashSet::new()).await.unwrap();
    assert_eq!(result.conflicts.len(), 1);
    assert_eq!(result.conflicts[0].incompatible_with, "sodium");
}

#[tokio::test]
async fn dependency_cycles_terminate() {
    let catalog = Catalog::default()
        .project("a")
        .project("b")
        .version("a", "a-1", "1.21.1", "release", "2026-01-01", &[("required", "b")])
        .version("b", "b-1", "1.21.1", "release", "2026-01-01", &[("required", "a")]);
    let result = resolve(&catalog, "1.21.1", Loader::Fabric, &chosen(&["a"]), &HashMap::new(), &HashMap::new(), &HashSet::new()).await.unwrap();
    assert_eq!(result.mods.len(), 2);
}

#[tokio::test]
async fn a_switched_off_mod_pulls_in_none_of_its_dependencies() {
    // aged: jobsaddon ships as .jar.disabled and requires levelz; removing levelz must take
    let catalog = Catalog::default()
        .project("jobsaddon")
        .project("levelz")
        .version("jobsaddon", "j-1", "1.20.1", "release", "2026-01-01", &[("required", "levelz")])
        .version("levelz", "z-1", "1.20.1", "release", "2026-01-01", &[]);
    let off: HashSet<String> = ["jobsaddon".to_string()].into();
    let result = resolve(&catalog, "1.20.1", Loader::Fabric, &chosen(&["jobsaddon"]), &HashMap::new(), &HashMap::new(), &off).await.unwrap();
    assert_eq!(result.mods.iter().map(|m| m.project_id.as_str()).collect::<Vec<_>>(), vec!["jobsaddon"]);
    let on = resolve(&catalog, "1.20.1", Loader::Fabric, &chosen(&["jobsaddon"]), &HashMap::new(), &HashMap::new(), &HashSet::new()).await.unwrap();
    assert_eq!(on.mods.len(), 2, "switched on, it still needs levelz");
}

/// Aged r38 (12-14): "update everything" took Fabric Seasons from the beta it ran back to an older release
#[tokio::test]
async fn an_update_never_moves_a_mod_back_to_an_older_build() {
    let catalog = Catalog::default()
        .project("seasons")
        .version("seasons", "2.3", "1.20.1", "release", "2023-07-07", &[])
        .version("seasons", "2.4.2-BETA", "1.20.1", "beta", "2024-06-18", &[])
        .project("sodium")
        .version("sodium", "s-old", "1.20.1", "release", "2024-01-01", &[])
        .version("sodium", "s-new", "1.20.1", "release", "2024-08-01", &[]);
    let running = HashMap::from([("seasons".to_string(), "2.4.2-BETA".to_string()), ("sodium".to_string(), "s-old".to_string())]);
    // no pins at all: this is what update_all asks for
    let result = resolve(&catalog, "1.20.1", Loader::Fabric, &chosen(&["seasons", "sodium"]), &HashMap::new(), &running, &HashSet::new()).await.unwrap();
    let version = |id: &str| result.mods.iter().find(|entry| entry.project_id == id).unwrap().version_id.clone();
    assert_eq!(version("seasons"), "2.4.2-BETA", "the newer beta it already runs stays");
    assert_eq!(version("sodium"), "s-new", "a real update still happens");
    // a pack that never had it still gets the newest release
    let fresh = resolve(&catalog, "1.20.1", Loader::Fabric, &chosen(&["seasons"]), &HashMap::new(), &HashMap::new(), &HashSet::new()).await.unwrap();
    assert_eq!(fresh.mods[0].version_id, "2.3");
}
