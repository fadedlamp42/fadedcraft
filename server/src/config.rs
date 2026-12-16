//! runtime configuration, read once from the environment.
//!
//! every value has a default that works on a single machine with docker, so
//! `fadedcraft` with no environment at all is a working install.

use std::net::SocketAddr;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct Config {
    /// where the http api and the built web app are served
    pub listen: SocketAddr,
    /// sqlite database, server data directories and exported packs live here
    pub data_directory: PathBuf,
    /// the built web app (web/dist); served at / when it exists
    pub web_directory: PathBuf,
    /// first host port handed to a minecraft server; later servers count up
    pub first_server_port: u16,
    /// the address players should type, shown in the ui (defaults to this host's name)
    pub public_host: String,
    /// memory given to each hosted server's jvm, in docker's notation ("3G")
    pub default_server_memory: String,
    /// contact string modrinth asks every client to send in its user agent
    pub modrinth_contact: String,
    /// what to call the public host in the ui ("Tailscale", "Internet")
    pub public_label: String,
    /// a file holding this machine's address on the local network, kept
    /// current by whatever forwards the game ports (see deploy/windows-lan.ps1)
    pub lan_address_file: Option<PathBuf>,
    /// rsync destination for world backups ("rack:backups/fadedcraft"); None keeps them local only
    pub backup_remote: Option<String>,
    /// backups kept per server on this machine (and on the remote)
    pub backups_kept: usize,
    /// deepseek api key for Fade; None means no ai anywhere, whatever the switch says
    pub ai_key: Option<String>,
    /// the deepseek model Fade chats through (`fade_model` holds each model's prices and whether it reads images)
    pub ai_model: String,
    /// the deepseek model for the small jobs around the chat: running summaries, thread names, reading screenshots
    pub ai_small_model: String,
    /// dollars Fade may spend per day before he is "too tired" to answer
    pub ai_daily_cap_usd: f64,
    /// the image verification starts a headless client from; None turns client checks off
    pub client_test_image: Option<String>,
    /// the client container's hard memory cap, docker notation ("12g"); no swap past it
    pub client_test_memory: String,
    /// headlessmc's state, the shared minecraft directory and downloaded files, kept between checks
    pub client_test_cache: PathBuf,
    /// Exa api key for Fade's web search; None means the tool does not exist
    pub exa_key: Option<String>,
    /// the git checkout this binary was built from, which Fade may read (tracked files only)
    pub source_directory: PathBuf,
}

impl Config {
    pub fn from_environment() -> Self {
        let variable = |name: &str| std::env::var(name).ok().filter(|value| !value.is_empty());
        let data_directory = variable("FADEDCRAFT_DATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| home_directory().join(".local/share/fadedcraft"));
        Config {
            listen: variable("FADEDCRAFT_LISTEN")
                .and_then(|value| value.parse().ok())
                .unwrap_or_else(|| "0.0.0.0:8425".parse().expect("static address parses")),
            web_directory: variable("FADEDCRAFT_WEB")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("web/dist")),
            first_server_port: variable("FADEDCRAFT_FIRST_PORT")
                .and_then(|value| value.parse().ok())
                .unwrap_or(25565),
            public_host: variable("FADEDCRAFT_PUBLIC_HOST").unwrap_or_else(local_hostname),
            default_server_memory: variable("FADEDCRAFT_SERVER_MEMORY").unwrap_or_else(|| "3G".into()),
            modrinth_contact: variable("FADEDCRAFT_CONTACT")
                .unwrap_or_else(|| "github.com/fadedlamp42/fadedcraft".into()),
            public_label: variable("FADEDCRAFT_PUBLIC_LABEL").unwrap_or_else(|| "Join address".into()),
            lan_address_file: variable("FADEDCRAFT_LAN_ADDRESS_FILE").map(PathBuf::from),
            backup_remote: variable("FADEDCRAFT_BACKUP_REMOTE"),
            backups_kept: variable("FADEDCRAFT_BACKUPS_KEPT").and_then(|value| value.parse().ok()).unwrap_or(12),
            // the key itself, or a file holding it (so it never sits in a unit file or a shell history)
            ai_key: variable("FADEDCRAFT_AI_KEY").or_else(|| {
                variable("FADEDCRAFT_AI_KEY_FILE").and_then(|path| std::fs::read_to_string(path).ok()).map(|key| key.trim().to_string()).filter(|key| !key.is_empty())
            }),
            ai_model: variable("FADEDCRAFT_AI_MODEL").unwrap_or_else(|| "deepseek-v4-pro".into()),
            ai_small_model: variable("FADEDCRAFT_AI_SMALL_MODEL").unwrap_or_else(|| "deepseek-flash".into()),
            // the heaviest day so far (12-15: 193 rounds, 4.3M cached and 2.7M uncached tokens in) is about $2.50 at the big model's prices
            ai_daily_cap_usd: variable("FADEDCRAFT_AI_DAILY_CAP_USD").and_then(|value| value.parse().ok()).unwrap_or(5.0),
            client_test_image: match variable("FADEDCRAFT_CLIENT_TEST_IMAGE") {
                Some(off) if off == "off" => None,
                Some(image) => Some(image),
                None => Some("fadedcraft-client-test:latest".into()),
            },
            client_test_memory: variable("FADEDCRAFT_CLIENT_TEST_MEMORY").unwrap_or_else(|| "12g".into()),
            client_test_cache: variable("FADEDCRAFT_CLIENT_TEST_CACHE").map(PathBuf::from).unwrap_or_else(|| home_directory().join(".fadedcraft/client-test")),
            exa_key: variable("FADEDCRAFT_EXA_KEY").map(|key| key.trim().to_string()).filter(|key| !key.is_empty()),
            // the service runs from the checkout (WorkingDirectory), so the current directory is the source by default
            source_directory: variable("FADEDCRAFT_SOURCE").map(PathBuf::from).unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))),
            data_directory,
        }
    }

    pub fn database_path(&self) -> PathBuf {
        self.data_directory.join("fadedcraft.sqlite3")
    }

    pub fn servers_directory(&self) -> PathBuf {
        self.data_directory.join("servers")
    }

    /// world backups live outside the data directory, in a plain place that is
    /// easy to find and carry to another machine (FADEDCRAFT_BACKUPS overrides)
    pub fn backups_directory(&self) -> PathBuf {
        std::env::var_os("FADEDCRAFT_BACKUPS")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| home_directory().join(".fadedcraft/backups"))
    }

    /// the local-network address, when something keeps one current
    pub fn lan_address(&self) -> Option<String> {
        let text = std::fs::read_to_string(self.lan_address_file.as_ref()?).ok()?;
        Some(text.trim().to_string()).filter(|address| !address.is_empty())
    }
}

fn home_directory() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."))
}

fn local_hostname() -> String {
    std::fs::read_to_string("/etc/hostname")
        .ok()
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "localhost".into())
}
