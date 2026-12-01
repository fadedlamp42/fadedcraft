//! the shapes everything else passes around: packs, their immutable
//! revisions, and hosted servers. all of them serialize straight to the api.

use serde::{Deserialize, Serialize};

/// which mod loader a pack (or a server) runs
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Loader {
    Vanilla,
    Fabric,
    Quilt,
    Forge,
    Neoforge,
    Paper,
}

impl Loader {
    /// the name modrinth uses in version `loaders` and search facets
    pub fn modrinth_name(self) -> &'static str {
        match self {
            Loader::Vanilla => "minecraft",
            Loader::Fabric => "fabric",
            Loader::Quilt => "quilt",
            Loader::Forge => "forge",
            Loader::Neoforge => "neoforge",
            Loader::Paper => "paper",
        }
    }

    /// the itzg/minecraft-server TYPE for a server without a pack
    pub fn server_type(self) -> &'static str {
        match self {
            Loader::Vanilla => "VANILLA",
            Loader::Fabric => "FABRIC",
            Loader::Quilt => "QUILT",
            Loader::Forge => "FORGE",
            Loader::Neoforge => "NEOFORGE",
            Loader::Paper => "PAPER",
        }
    }

    /// the dependency key an .mrpack index uses for this loader
    pub fn mrpack_dependency(self) -> Option<&'static str> {
        match self {
            Loader::Fabric => Some("fabric-loader"),
            Loader::Quilt => Some("quilt-loader"),
            Loader::Forge => Some("forge"),
            Loader::Neoforge => Some("neoforge"),
            Loader::Vanilla | Loader::Paper => None,
        }
    }

    pub fn takes_mods(self) -> bool {
        !matches!(self, Loader::Vanilla | Loader::Paper)
    }
}

/// whether one side (client or server) needs a mod, in modrinth's vocabulary
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SideSupport {
    Required,
    Optional,
    Unsupported,
    Unknown,
}

impl SideSupport {
    pub fn from_modrinth(value: &str) -> Self {
        match value {
            "required" => SideSupport::Required,
            "optional" => SideSupport::Optional,
            "unsupported" => SideSupport::Unsupported,
            _ => SideSupport::Unknown,
        }
    }

    /// the `env` value an .mrpack file entry carries
    pub fn mrpack_env(self) -> &'static str {
        match self {
            SideSupport::Required | SideSupport::Unknown => "required",
            SideSupport::Optional => "optional",
            SideSupport::Unsupported => "unsupported",
        }
    }
}

/// one mod, pinned to one exact file
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PackMod {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    pub icon_url: Option<String>,
    pub version_id: String,
    pub version_number: String,
    pub file_name: String,
    pub url: String,
    pub sha1: String,
    pub sha512: String,
    pub size: u64,
    pub client_side: SideSupport,
    pub server_side: SideSupport,
    /// the project that pulled this one in as a required dependency; None when chosen by hand
    pub required_by: Option<String>,
}

/// everything needed to rebuild a pack byte for byte
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lockfile {
    pub game_version: String,
    pub loader: Loader,
    pub loader_version: Option<String>,
    pub mods: Vec<PackMod>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Pack {
    pub id: String,
    pub name: String,
    pub description: String,
    pub created_at: String,
    pub latest_revision: i64,
    pub latest: Option<RevisionSummary>,
}

/// a pack's revision without its full lockfile, for lists
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RevisionSummary {
    pub number: i64,
    pub message: String,
    pub created_at: String,
    pub game_version: String,
    pub loader: Loader,
    pub mod_count: usize,
    pub verification: Option<Verification>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Revision {
    pub pack_id: String,
    pub number: i64,
    pub message: String,
    pub created_at: String,
    pub lockfile: Lockfile,
    pub verification: Option<Verification>,
}

impl Revision {
    pub fn summary(&self) -> RevisionSummary {
        RevisionSummary {
            number: self.number,
            message: self.message.clone(),
            created_at: self.created_at.clone(),
            game_version: self.lockfile.game_version.clone(),
            loader: self.lockfile.loader,
            mod_count: self.lockfile.mods.len(),
            verification: self.verification.clone(),
        }
    }
}

/// the outcome of booting a revision in a throwaway server
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Verification {
    pub status: VerificationStatus,
    pub boot_seconds: Option<f64>,
    pub reason: Option<String>,
    pub log_excerpt: Vec<String>,
    #[serde(default)]
    pub loaded_mods: Vec<String>,
    pub ping: Option<crate::ping::PingResult>,
    pub checked_at: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VerificationStatus {
    Running,
    Verified,
    Broken,
}

/// a hosted minecraft server: one docker container, one data directory, one port
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Server {
    pub id: String,
    pub name: String,
    pub pack_id: Option<String>,
    pub revision: Option<i64>,
    pub game_version: String,
    pub loader: Loader,
    pub port: u16,
    pub memory: String,
    pub created_at: String,
    /// throwaway servers boot a revision to verify it and remove themselves
    pub ephemeral: bool,
}

pub fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}
