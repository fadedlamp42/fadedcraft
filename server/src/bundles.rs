//! bundles: named, reusable sets of mods ("micro packs") that packs are built
//! from. "Always" (performance, inventory, ui), "Home" (building and farming),
//! "Creatures"... a pack can use several, and can leave single mods of a
//! bundle out (Aged minus the three-hearts mod).
//!
//! a bundle holds modrinth projects, never files: which file of each mod a pack
//! uses is still decided per pack and locked in its revision, so verification,
//! worlds and versions work exactly as before. using a bundle is an ordinary
//! pack edit (add these mods), shown and committed through the usual proposal;
//! fadedcraft remembers which bundles a pack uses so it can offer what a bundle
//! gained since, and say which bundle a mod came from.

use axum::extract::{Path, State};
use axum::routing::{delete, get};
use axum::{Json, Router};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::db::Database;
use crate::error::{AppError, AppResult};
use crate::model::{now, short_id};
use crate::state::AppState;

pub const TABLES: &str = "
CREATE TABLE IF NOT EXISTS bundles (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS bundle_mods (
    bundle_id TEXT NOT NULL REFERENCES bundles(id) ON DELETE CASCADE,
    project_id TEXT NOT NULL,
    title TEXT NOT NULL,
    icon_url TEXT,
    PRIMARY KEY (bundle_id, project_id)
);
CREATE TABLE IF NOT EXISTS pack_bundles (
    pack_id TEXT NOT NULL REFERENCES packs(id) ON DELETE CASCADE,
    bundle_id TEXT NOT NULL REFERENCES bundles(id) ON DELETE CASCADE,
    excluded TEXT NOT NULL DEFAULT '[]',
    PRIMARY KEY (pack_id, bundle_id)
);
";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct BundleMod {
    pub project_id: String,
    pub title: String,
    pub icon_url: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Bundle {
    pub id: String,
    pub name: String,
    pub description: String,
    pub created_at: String,
    pub mods: Vec<BundleMod>,
    /// packs built with this bundle
    pub used_by: Vec<PackRef>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct PackRef {
    pub pack_id: String,
    pub name: String,
}

/// how one pack uses one bundle
#[derive(Clone, Debug, Serialize)]
pub struct PackBundle {
    pub bundle: Bundle,
    /// mods of the bundle this pack leaves out on purpose
    pub excluded: Vec<String>,
    /// mods of the bundle (not excluded) the pack's newest revision lacks: what the bundle gained since
    pub missing: Vec<BundleMod>,
}

impl Database {
    pub fn bundles(&self) -> rusqlite::Result<Vec<Bundle>> {
        self.with(|c| {
            let mut statement = c.prepare("SELECT id, name, description, created_at FROM bundles ORDER BY name")?;
            let rows = statement.query_map([], |row| Ok(Bundle { id: row.get(0)?, name: row.get(1)?, description: row.get(2)?, created_at: row.get(3)?, mods: vec![], used_by: vec![] }))?;
            let mut bundles = rows.collect::<rusqlite::Result<Vec<_>>>()?;
            let mut mods = c.prepare("SELECT project_id, title, icon_url FROM bundle_mods WHERE bundle_id = ?1 ORDER BY title")?;
            let mut packs = c.prepare(
                "SELECT packs.id, packs.name FROM pack_bundles JOIN packs ON packs.id = pack_bundles.pack_id WHERE pack_bundles.bundle_id = ?1 ORDER BY packs.name",
            )?;
            for bundle in &mut bundles {
                bundle.mods = mods
                    .query_map(params![bundle.id], |row| Ok(BundleMod { project_id: row.get(0)?, title: row.get(1)?, icon_url: row.get(2)? }))?
                    .collect::<rusqlite::Result<_>>()?;
                bundle.used_by = packs
                    .query_map(params![bundle.id], |row| Ok(PackRef { pack_id: row.get(0)?, name: row.get(1)? }))?
                    .collect::<rusqlite::Result<_>>()?;
            }
            Ok(bundles)
        })
    }

    pub fn bundle(&self, id: &str) -> rusqlite::Result<Option<Bundle>> {
        Ok(self.bundles()?.into_iter().find(|bundle| bundle.id == id))
    }

    /// write a bundle whole: its name, description and exactly these mods
    pub fn save_bundle(&self, id: &str, name: &str, description: &str, mods: &[BundleMod]) -> rusqlite::Result<()> {
        self.with(|c| {
            c.execute(
                "INSERT INTO bundles (id, name, description, created_at) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(id) DO UPDATE SET name = excluded.name, description = excluded.description",
                params![id, name, description, now()],
            )?;
            c.execute("DELETE FROM bundle_mods WHERE bundle_id = ?1", params![id])?;
            for entry in mods {
                c.execute(
                    "INSERT OR IGNORE INTO bundle_mods (bundle_id, project_id, title, icon_url) VALUES (?1, ?2, ?3, ?4)",
                    params![id, entry.project_id, entry.title, entry.icon_url],
                )?;
            }
            Ok(())
        })
    }

    pub fn delete_bundle(&self, id: &str) -> rusqlite::Result<usize> {
        self.with(|c| {
            c.execute("DELETE FROM bundle_mods WHERE bundle_id = ?1", params![id])?;
            c.execute("DELETE FROM pack_bundles WHERE bundle_id = ?1", params![id])?;
            c.execute("DELETE FROM bundles WHERE id = ?1", params![id])
        })
    }

    pub fn use_bundle(&self, pack_id: &str, bundle_id: &str, excluded: &[String]) -> rusqlite::Result<()> {
        let excluded = serde_json::to_string(excluded).expect("strings serialize");
        self.with(|c| {
            c.execute(
                "INSERT INTO pack_bundles (pack_id, bundle_id, excluded) VALUES (?1, ?2, ?3)
                 ON CONFLICT(pack_id, bundle_id) DO UPDATE SET excluded = excluded.excluded",
                params![pack_id, bundle_id, excluded],
            )
            .map(|_| ())
        })
    }

    pub fn stop_using_bundle(&self, pack_id: &str, bundle_id: &str) -> rusqlite::Result<usize> {
        self.with(|c| c.execute("DELETE FROM pack_bundles WHERE pack_id = ?1 AND bundle_id = ?2", params![pack_id, bundle_id]))
    }

    /// (bundle id, excluded project ids) for every bundle a pack uses
    pub fn bundles_of_pack(&self, pack_id: &str) -> rusqlite::Result<Vec<(String, Vec<String>)>> {
        self.with(|c| {
            let mut statement = c.prepare("SELECT bundle_id, excluded FROM pack_bundles WHERE pack_id = ?1")?;
            let rows = statement.query_map(params![pack_id], |row| {
                let excluded: String = row.get(1)?;
                Ok((row.get::<_, String>(0)?, serde_json::from_str(&excluded).unwrap_or_default()))
            })?;
            rows.collect()
        })
    }
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/bundles", get(list).post(create))
        .route("/api/bundles/{id}", get(one).put(update).delete(remove))
        .route("/api/packs/{id}/bundles", get(of_pack).post(record_use))
        .route("/api/packs/{id}/bundles/{bundle_id}", delete(stop_using))
}

async fn list(State(state): State<AppState>) -> AppResult<Json<Vec<Bundle>>> {
    Ok(Json(state.database.bundles()?))
}

fn find(state: &AppState, id: &str) -> AppResult<Bundle> {
    state.database.bundle(id)?.ok_or_else(|| AppError::NotFound(format!("no bundle {id}")))
}

async fn one(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Json<Bundle>> {
    Ok(Json(find(&state, &id)?))
}

#[derive(Deserialize)]
struct BundleBody {
    name: String,
    #[serde(default)]
    description: String,
    /// modrinth project ids or slugs; titles and icons are looked up
    project_ids: Vec<String>,
}

pub(crate) async fn mods_for(state: &AppState, project_ids: &[String]) -> AppResult<Vec<BundleMod>> {
    if project_ids.is_empty() {
        return Ok(vec![]);
    }
    let projects = state.modrinth.projects(project_ids).await?;
    if projects.len() != project_ids.len() {
        let found: Vec<&str> = projects.iter().flat_map(|project| [project.id.as_str(), project.slug.as_str()]).collect();
        let unknown: Vec<&String> = project_ids.iter().filter(|id| !found.contains(&id.as_str())).collect();
        return Err(AppError::BadRequest(format!("modrinth has no project {}", unknown.iter().map(|id| id.as_str()).collect::<Vec<_>>().join(", "))));
    }
    Ok(projects.into_iter().map(|project| BundleMod { project_id: project.id, title: project.title, icon_url: project.icon_url }).collect())
}

fn check_name(name: &str) -> AppResult<String> {
    let name = name.trim();
    if name.is_empty() || name.len() > 60 {
        return Err(AppError::BadRequest("a bundle needs a name of at most 60 characters".into()));
    }
    Ok(name.to_string())
}

async fn create(State(state): State<AppState>, Json(body): Json<BundleBody>) -> AppResult<Json<Bundle>> {
    let name = check_name(&body.name)?;
    let mods = mods_for(&state, &body.project_ids).await?;
    let id = short_id();
    state.database.save_bundle(&id, &name, body.description.trim(), &mods)?;
    Ok(Json(find(&state, &id)?))
}

async fn update(State(state): State<AppState>, Path(id): Path<String>, Json(body): Json<BundleBody>) -> AppResult<Json<Bundle>> {
    find(&state, &id)?;
    let name = check_name(&body.name)?;
    let mods = mods_for(&state, &body.project_ids).await?;
    state.database.save_bundle(&id, &name, body.description.trim(), &mods)?;
    Ok(Json(find(&state, &id)?))
}

async fn remove(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Json<Value>> {
    find(&state, &id)?;
    state.database.delete_bundle(&id)?;
    Ok(Json(json!({ "deleted": true })))
}

/// the bundles a pack uses, with what each gained since the pack last took it
pub fn pack_bundles(state: &AppState, pack_id: &str) -> AppResult<Vec<PackBundle>> {
    let latest = state.database.latest_revision(pack_id)?;
    let in_pack: Vec<String> = latest.map(|revision| revision.lockfile.mods.into_iter().map(|chosen| chosen.project_id).collect()).unwrap_or_default();
    let mut used = Vec::new();
    for (bundle_id, excluded) in state.database.bundles_of_pack(pack_id)? {
        let Some(bundle) = state.database.bundle(&bundle_id)? else { continue };
        let missing = bundle.mods.iter().filter(|entry| !excluded.contains(&entry.project_id) && !in_pack.contains(&entry.project_id)).cloned().collect();
        used.push(PackBundle { bundle, excluded, missing });
    }
    Ok(used)
}

async fn of_pack(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Json<Vec<PackBundle>>> {
    Ok(Json(pack_bundles(&state, &id)?))
}

#[derive(Deserialize)]
struct UseBody {
    bundle_id: String,
    #[serde(default)]
    excluded: Vec<String>,
}

/// remember that a pack uses a bundle (after its mods were committed through the
/// usual proposal), and which of its mods the pack leaves out
async fn record_use(State(state): State<AppState>, Path(id): Path<String>, Json(body): Json<UseBody>) -> AppResult<Json<Vec<PackBundle>>> {
    state.database.get_pack(&id)?.ok_or_else(|| AppError::NotFound(format!("no pack {id}")))?;
    find(&state, &body.bundle_id)?;
    state.database.use_bundle(&id, &body.bundle_id, &body.excluded)?;
    Ok(Json(pack_bundles(&state, &id)?))
}

async fn stop_using(State(state): State<AppState>, Path((id, bundle_id)): Path<(String, String)>) -> AppResult<Json<Vec<PackBundle>>> {
    state.database.stop_using_bundle(&id, &bundle_id)?;
    Ok(Json(pack_bundles(&state, &id)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str) -> BundleMod {
        BundleMod { project_id: id.into(), title: id.to_uppercase(), icon_url: None }
    }

    #[test]
    fn a_bundle_saves_whole_and_a_pack_remembers_what_it_leaves_out() {
        let database = Database::in_memory();
        database.save_bundle("b1", "Always", "in every pack", &[entry("sodium"), entry("mousetweaks")]).unwrap();
        database.save_bundle("b1", "Always", "in every pack", &[entry("sodium"), entry("ipn")]).unwrap();
        let bundle = database.bundle("b1").unwrap().unwrap();
        let ids: Vec<&str> = bundle.mods.iter().map(|m| m.project_id.as_str()).collect();
        assert_eq!(ids, vec!["ipn", "sodium"], "saving replaces the mod list");
        database.with(|c| c.execute("INSERT INTO packs (id, name, created_at) VALUES ('p1', 'Aged', 'now')", [])).unwrap();
        database.use_bundle("p1", "b1", &["ipn".into()]).unwrap();
        assert_eq!(database.bundles_of_pack("p1").unwrap(), vec![("b1".to_string(), vec!["ipn".to_string()])]);
        assert_eq!(database.bundle("b1").unwrap().unwrap().used_by, vec![PackRef { pack_id: "p1".into(), name: "Aged".into() }]);
        database.delete_bundle("b1").unwrap();
        assert!(database.bundles_of_pack("p1").unwrap().is_empty());
    }
}
