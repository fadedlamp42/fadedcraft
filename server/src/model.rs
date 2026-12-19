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

/// the loader's name as people write it
pub fn loader_label(loader: Loader) -> &'static str {
    match loader {
        Loader::Vanilla => "Vanilla",
        Loader::Fabric => "Fabric",
        Loader::Quilt => "Quilt",
        Loader::Forge => "Forge",
        Loader::Neoforge => "NeoForge",
        Loader::Paper => "Paper",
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
    /// .mrpack index entries fadedcraft does not manage, kept verbatim so a
    /// round trip loses nothing: resource packs, shaders, datapacks, and mod
    /// jars modrinth cannot identify by hash (hosted elsewhere, e.g. curseforge).
    /// raw json on purpose, so fields this code does not know survive too.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_files: Vec<serde_json::Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Pack {
    pub id: String,
    pub name: String,
    pub description: String,
    pub created_at: String,
    pub latest_revision: i64,
    pub latest: Option<RevisionSummary>,
    /// what this pack has been proven to need at runtime (autofix learns these);
    /// not part of a revision because they do not change which files are installed
    #[serde(default)]
    pub hints: RuntimeHints,
}

/// how much memory and which java a pack's servers get, when the defaults were not enough
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RuntimeHints {
    pub memory: Option<String>,
    pub java_tag: Option<String>,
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
    pub theme: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Revision {
    pub pack_id: String,
    pub number: i64,
    pub message: String,
    pub created_at: String,
    pub lockfile: Lockfile,
    pub verification: Option<Verification>,
    /// what the pack is for, in the player's words; part of the revision, so changing it makes one
    #[serde(default)]
    pub theme: Option<String>,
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
            theme: self.theme.clone(),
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
    /// what the boot ran with, so a verdict can be reproduced
    #[serde(default)]
    pub memory: Option<String>,
    #[serde(default)]
    pub java_tag: Option<String>,
    /// every repair autofix made on the way to this verdict, oldest first
    #[serde(default)]
    pub repairs: Vec<String>,
    /// what went wrong, in plain words, with the fixes on offer (broken verdicts only)
    #[serde(default)]
    pub diagnoses: Vec<crate::diagnose::Diagnosis>,
    /// gentler options and removals, each proven by a trial boot, waiting for approval
    #[serde(default)]
    pub tested_options: Vec<crate::trials::TestedOption>,
    /// the client half: a real client joined the booted server and stayed in (None before client checks existed, or while the server half failed)
    #[serde(default)]
    pub client: Option<crate::client_check::ClientCheck>,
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
    /// itzg image tag ("java17") when the game version's default java is wrong for this server
    #[serde(default)]
    pub java_tag: Option<String>,
    /// let fadedcraft repair a crash it recognizes and boot again
    #[serde(default = "always")]
    pub autofix: bool,
    /// hours between automatic world backups; 0 turns them off
    #[serde(default = "six_hours")]
    pub backup_interval_hours: u32,
    /// fadedcraft writes this into server.properties so it can type into the console
    #[serde(skip_serializing, default)]
    pub rcon_password: String,
    /// set on a preview: the server whose world (and settings) this one copied
    /// to try a newer pack revision without touching the real thing
    #[serde(default)]
    pub preview_of: Option<String>,
    /// minutes with nobody on before it goes to sleep (stops, freeing its memory, and wakes when someone joins); 0 never
    #[serde(default = "thirty_minutes")]
    pub sleep_after_minutes: u32,
    /// sleeping right now: no container, fadedcraft answers on its port
    #[serde(default)]
    pub asleep: bool,
    /// how long its last start took from container to "Done", which decides whether a join can be held while it wakes
    #[serde(default)]
    pub wake_seconds: Option<f64>,
}

fn thirty_minutes() -> u32 {
    30
}

fn always() -> bool {
    true
}

fn six_hours() -> u32 {
    6
}

impl Server {
    /// a server row with fadedcraft's defaults for everything the caller does not decide
    pub fn hosted(name: String, game_version: String, loader: Loader, port: u16, memory: String) -> Self {
        Server {
            id: short_id(),
            name,
            pack_id: None,
            revision: None,
            game_version,
            loader,
            port,
            memory,
            created_at: now(),
            ephemeral: false,
            java_tag: None,
            autofix: true,
            backup_interval_hours: 6,
            rcon_password: short_id() + &short_id(),
            preview_of: None,
            sleep_after_minutes: 30,
            asleep: false,
            wake_seconds: None,
        }
    }

    /// the itzg image tag this server runs on
    pub fn image_tag(&self) -> String {
        self.java_tag.clone().unwrap_or_else(|| crate::docker::java_tag(&self.game_version).to_string())
    }
}

/// ten hex characters, the id shape every row uses
pub fn short_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()[..10].to_string()
}

pub fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}
