//! where each mod in a pack runs: on both sides, only on the server, or only
//! on clients. the lockfile's `client_side` / `server_side` are the pack's own
//! choice (they export as the .mrpack's `env`, decide what the client check
//! installs, and what the server installs), so placing a mod is setting them.
//!
//! born on Aged (12-05): C2ME is labeled "optional" on clients, so launchers
//! and our client check installed it, and on a client it made Distant Horizons
//! break the join. "Optional" is not "never": only an explicit server-only
//! placement keeps a server mod off players' machines.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::model::{Lockfile, PackMod, SideSupport};
use crate::resolve::Resolution;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Placement {
    Both,
    ServerOnly,
    ClientOnly,
}

impl Placement {
    /// how a lockfile entry's sides read as a placement
    pub fn of(entry: &PackMod) -> Placement {
        if entry.client_side == SideSupport::Unsupported {
            return Placement::ServerOnly;
        }
        if entry.server_side == SideSupport::Unsupported {
            return Placement::ClientOnly;
        }
        Placement::Both
    }

    pub fn words(self) -> &'static str {
        match self {
            Placement::Both => "both sides",
            Placement::ServerOnly => "server only",
            Placement::ClientOnly => "clients only",
        }
    }

    /// the sides an entry gets; "both" keeps an existing optional label, since that already installs everywhere
    fn sides(self, entry: &PackMod) -> (SideSupport, SideSupport) {
        let needed_or_kept = |side: SideSupport| if side == SideSupport::Unsupported { SideSupport::Required } else { side };
        match self {
            Placement::Both => (needed_or_kept(entry.client_side), needed_or_kept(entry.server_side)),
            Placement::ServerOnly => (SideSupport::Unsupported, needed_or_kept(entry.server_side)),
            Placement::ClientOnly => (needed_or_kept(entry.client_side), SideSupport::Unsupported),
        }
    }
}

/// a mod whose placement differs between two revisions
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct PlacementChange {
    pub project_id: String,
    pub title: String,
    pub from: Placement,
    pub to: Placement,
}

pub fn changes(before: &Lockfile, after: &Lockfile) -> Vec<PlacementChange> {
    after
        .mods
        .iter()
        .filter_map(|entry| {
            let previous = before.mods.iter().find(|old| old.project_id == entry.project_id)?;
            let (from, to) = (Placement::of(previous), Placement::of(entry));
            (from != to).then(|| PlacementChange { project_id: entry.project_id.clone(), title: entry.title.clone(), from, to })
        })
        .collect()
}

/// a mod whose version changed keeps the sides the pack gave it: resolving
/// rebuilds entries from modrinth's labels, which would quietly put a
/// server-only mod back on clients at its next update
pub fn keep_sides_across_updates(before: &Lockfile, resolution: &mut Resolution) {
    for entry in resolution.mods.iter_mut() {
        if let Some(previous) = before.mods.iter().find(|old| old.project_id == entry.project_id) {
            entry.client_side = previous.client_side;
            entry.server_side = previous.server_side;
        }
    }
}

/// apply the edit's placements, keyed by project id or slug; a mod the pack does not have is refused
pub fn apply(mods: &mut [PackMod], placements: &HashMap<String, Placement>) -> AppResult<()> {
    for (key, placement) in placements {
        let entry = mods
            .iter_mut()
            .find(|entry| &entry.project_id == key || &entry.slug == key)
            .ok_or_else(|| AppError::BadRequest(format!("{key} is not in this pack, so it cannot be placed")))?;
        (entry.client_side, entry.server_side) = placement.sides(entry);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Loader;

    fn entry(slug: &str, client: SideSupport, server: SideSupport) -> PackMod {
        PackMod {
            project_id: format!("id-{slug}"), slug: slug.into(), title: slug.into(), icon_url: None, version_id: format!("v-{slug}"), version_number: "1".into(),
            file_name: format!("{slug}.jar"), url: String::new(), sha1: String::new(), sha512: String::new(), size: 0,
            client_side: client, server_side: server, required_by: None,
        }
    }

    fn lockfile(mods: Vec<PackMod>) -> Lockfile {
        Lockfile { game_version: "1.20.1".into(), loader: Loader::Fabric, loader_version: None, mods, extra_files: vec![] }
    }

    #[test]
    fn optional_on_clients_is_not_server_only() {
        // C2ME's own label: launchers and the client check still install it
        let c2me = entry("c2me", SideSupport::Optional, SideSupport::Required);
        assert_eq!(Placement::of(&c2me), Placement::Both);
        let mut mods = vec![c2me];
        apply(&mut mods, &HashMap::from([("c2me".to_string(), Placement::ServerOnly)])).unwrap();
        assert_eq!((mods[0].client_side, mods[0].server_side), (SideSupport::Unsupported, SideSupport::Required));
        assert_eq!(Placement::of(&mods[0]), Placement::ServerOnly);
    }

    #[test]
    fn placing_back_on_both_sides_needs_it_where_it_was_off() {
        let mut mods = vec![entry("particular", SideSupport::Required, SideSupport::Unsupported)];
        apply(&mut mods, &HashMap::from([("id-particular".to_string(), Placement::Both)])).unwrap();
        assert_eq!((mods[0].client_side, mods[0].server_side), (SideSupport::Required, SideSupport::Required));
        assert!(apply(&mut mods, &HashMap::from([("stranger".to_string(), Placement::Both)])).is_err());
    }

    #[test]
    fn an_update_keeps_the_placement_and_a_change_is_reported() {
        let before = lockfile(vec![entry("c2me", SideSupport::Unsupported, SideSupport::Required)]);
        // modrinth's label comes back with the newer build
        let mut newer = entry("c2me", SideSupport::Optional, SideSupport::Required);
        newer.version_id = "v-c2me-2".into();
        let mut resolution = Resolution { mods: vec![newer], unavailable: vec![], conflicts: vec![] };
        keep_sides_across_updates(&before, &mut resolution);
        assert_eq!(Placement::of(&resolution.mods[0]), Placement::ServerOnly);
        let after = lockfile(vec![entry("c2me", SideSupport::Optional, SideSupport::Required)]);
        assert_eq!(changes(&before, &after), vec![PlacementChange { project_id: "id-c2me".into(), title: "c2me".into(), from: Placement::ServerOnly, to: Placement::Both }]);
    }
}
