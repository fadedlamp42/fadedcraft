//! the client half of verification: after the server half boots a revision, a
//! real minecraft client with the same pack joins it and has to stay in.
//!
//! the client runs in a container (`deploy/client-test`): headlessmc starts it
//! offline under xvfb, in headless mode, so it loads every mod and applies
//! every patch but draws nothing. that catches what breaks packs for players
//! and that a server never loads: client-only mods missing their dependencies,
//! mods that refuse each other, and patches that no longer fit. it does not
//! catch shader or first-frame rendering crashes; those wait until one bites.
//!
//! the client shares the verification server's network, joins 127.0.0.1, and
//! passes once the server logs it joining and it is still in STAY later. one
//! check runs at a time: a client with a big pack needs about 8 GB.
//!
//! what the client wrote (its log, and its crash report when it crashed) is
//! kept whole per revision (`preflight_evidence`); the verdict itself carries
//! the part a person can act on (`crash_reading`).
//!
//! nothing is drawn, but every texture and model is still looked up, and a
//! lookup that fails is logged. those lines are collected as missing assets:
//! each one is a purple-and-black checkerboard (or an invisible model) for a
//! player, the commonest sign of a pack that left a resource folder behind.

use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use bollard::container::{Config, CreateContainerOptions, InspectContainerOptions, LogOutput, LogsOptions, RemoveContainerOptions, StartContainerOptions};
use bollard::models::HostConfig;
use futures_util::StreamExt;
use regex::Regex;
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

use crate::client_assets::{missing_assets, missing_menu_art};
use crate::client_stage::{install_loader, profile_url, stage};
use crate::diagnose::{diagnose, Context, Diagnosis};
use crate::model::{Pack, Revision, Server};
use crate::state::AppState;

/// from starting the client to it joining; a big pack's first client start takes minutes
const JOIN_TIMEOUT: Duration = Duration::from_secs(10 * 60);
/// how long a joined client must stay in: late world-load crashes happen in the first seconds
const STAY: Duration = Duration::from_secs(45);
/// the client's jvm heap; mesa's software renderer needs as much again outside it
const CLIENT_HEAP: &str = "4G";
/// the javas the image carries (headlessmc picks the one a version needs)
const IMAGE_JAVAS: &str = "/usr/lib/jvm/java-17-openjdk-amd64,/usr/lib/jvm/java-21-openjdk-amd64";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ClientStatus {
    /// a client joined the verification server and stayed in
    Joined,
    /// the client crashed, was refused, or never got in
    Failed,
    /// no client check ran, and `reason` says why
    Skipped,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ClientCheck {
    pub status: ClientStatus,
    /// why it failed or was skipped, in plain words
    pub reason: Option<String>,
    /// from starting the client to the server logging it joining
    pub join_seconds: Option<f64>,
    /// the loader version the client ran: the pack's own
    pub loader_version: Option<String>,
    #[serde(default)]
    pub log_excerpt: Vec<String>,
    /// what went wrong, read from the client's crash report and log (failed checks only)
    #[serde(default)]
    pub diagnoses: Vec<Diagnosis>,
    /// textures the client looked up and did not find ("aged:textures/main_menu_background.png"); each shows as a checkerboard
    #[serde(default)]
    pub missing_textures: Vec<String>,
    /// models the client could not load (an item or block variant); each shows as a checkerboard cube or nothing
    #[serde(default)]
    pub missing_models: Vec<String>,
}

impl ClientCheck {
    fn with(status: ClientStatus, reason: Option<String>) -> Self {
        ClientCheck { status, reason, join_seconds: None, loader_version: None, log_excerpt: vec![], diagnoses: vec![], missing_textures: vec![], missing_models: vec![] }
    }

    fn skipped(reason: impl Into<String>) -> Self {
        Self::with(ClientStatus::Skipped, Some(reason.into()))
    }
}

fn one_at_a_time() -> &'static Mutex<()> {
    static TURN: OnceLock<Mutex<()>> = OnceLock::new();
    TURN.get_or_init(|| Mutex::new(()))
}

fn container_name(server_id: &str) -> String {
    format!("fadedcraft-client-{server_id}")
}

/// what a server log line says about the client
#[derive(Debug, PartialEq)]
pub enum Sighting {
    Joined,
    Left(String),
}

/// read a server log line for the client joining or leaving
pub fn sighting(line: &str) -> Option<Sighting> {
    static JOINED: OnceLock<Regex> = OnceLock::new();
    static LEFT: OnceLock<Regex> = OnceLock::new();
    let joined = JOINED.get_or_init(|| Regex::new(r"\]: (\S+) joined the game").expect("static regex"));
    let left = LEFT.get_or_init(|| Regex::new(r"\]: (?:\S+ )?(?:\(\S+\) )?lost connection: (.+)$|\]: (\S+) left the game").expect("static regex"));
    if joined.is_match(line) {
        return Some(Sighting::Joined);
    }
    let captures = left.captures(line)?;
    Some(Sighting::Left(captures.get(1).map(|reason| reason.as_str().trim().to_string()).unwrap_or_else(|| "left the game".into())))
}

/// docker's memory notation ("12g", "8G", "5600m") in bytes
pub fn memory_bytes(value: &str) -> Option<i64> {
    let value = value.trim().to_ascii_lowercase();
    let (number, unit) = value.split_at(value.find(|character: char| !character.is_ascii_digit()).unwrap_or(value.len()));
    let number: i64 = number.parse().ok()?;
    let scale = match unit {
        "" | "b" => 1,
        "k" => 1 << 10,
        "m" => 1 << 20,
        "g" => 1 << 30,
        _ => return None,
    };
    Some(number * scale)
}

/// run the client check against a verification server that is up right now
pub async fn join(state: &AppState, pack: &Pack, revision: &Revision, server: &Server) -> ClientCheck {
    let Some(image) = state.config.client_test_image.clone() else {
        return ClientCheck::skipped("client checks are turned off on this machine");
    };
    let lockfile = &revision.lockfile;
    let Some(loader_version) = lockfile.loader_version.clone() else {
        return ClientCheck::skipped("the pack does not name its loader version");
    };
    if profile_url(lockfile.loader, &lockfile.game_version, &loader_version).is_none() {
        return ClientCheck::skipped(format!("client checks cover Fabric and Quilt packs so far, not {:?}", lockfile.loader));
    }
    if state.hosting.docker.inspect_image(&image).await.is_err() {
        return ClientCheck::skipped(format!("the client image {image} is not built on this machine (deploy/client-test)"));
    }
    let _turn = one_at_a_time().lock().await;
    let game = state.config.data_directory.join("client-tests").join(&server.id);
    let _ = std::fs::remove_dir_all(&game);
    let mut check = match run(state, &image, pack, revision, server, &loader_version, &game).await {
        Ok(check) => check,
        Err(error) => ClientCheck::with(ClientStatus::Failed, Some(format!("the client check could not run: {error}"))),
    };
    check.loader_version = Some(loader_version);
    // menu art the pack's own config points at and nothing in the pack provides; a headless
    // client joining straight in never draws the title screen, so its log cannot say this
    let mut textures = missing_menu_art(&game);
    textures.extend(check.missing_textures.drain(..).filter(|texture| !textures.contains(texture)).collect::<Vec<_>>());
    check.missing_textures = textures;
    let _ = state.hosting.docker.remove_container(&container_name(&server.id), Some(RemoveContainerOptions { force: true, ..Default::default() })).await;
    let _ = std::fs::remove_dir_all(&game);
    check
}

async fn run(state: &AppState, image: &str, pack: &Pack, revision: &Revision, server: &Server, loader_version: &str, game: &Path) -> anyhow::Result<ClientCheck> {
    let note = |line: String| async move { state.hosting.note(&server.id, format!("[fadedcraft] client check: {line}")).await };
    let cache = &state.config.client_test_cache;
    let (hmc, minecraft) = (cache.join("hmc"), cache.join("minecraft"));
    for directory in [game, hmc.as_path(), minecraft.as_path()] {
        std::fs::create_dir_all(directory)?;
    }
    note("laying out the client".into()).await;
    let overrides = state.database.overrides(&pack.id, revision.number)?;
    let staged = stage(&state.http, cache, pack, revision, overrides.as_deref(), game).await?;
    let profile = install_loader(&state.http, &minecraft, revision.lockfile.loader, &revision.lockfile.game_version, loader_version).await?;
    std::fs::write(
        hmc.join("config.properties"),
        format!("hmc.java.versions={IMAGE_JAVAS}\nhmc.files.game=/game\nhmc.files.game-for-each-version=false\nhmc.files.mc=/minecraft\nhmc.jline.enabled=false\nhmc.launcher.crash-report-watcher=true\n"),
    )?;
    note(format!("{} client files ({} server-only skipped); starting {profile}", staged.files, staged.server_only_skipped)).await;

    let mut lines = state.hosting.subscribe(&server.id).await;
    let owner = std::fs::metadata(&state.config.data_directory)?;
    let memory = memory_bytes(&state.config.client_test_memory);
    let command = format!(
        "xvfb-run -a -s '-screen 0 1280x720x24 +extension GLX +render -noreset' java -Dhmc.xvfb.check=true -jar headlessmc.jar launch --offline --jvm '-Xmx{CLIENT_HEAP}' --server 127.0.0.1:25565 {profile}"
    );
    let name = container_name(&server.id);
    let docker = &state.hosting.docker;
    let _ = docker.remove_container(&name, Some(RemoveContainerOptions { force: true, ..Default::default() })).await;
    let config = Config {
        image: Some(image.to_string()),
        user: Some(format!("{}:{}", owner.uid(), owner.gid())),
        env: Some(vec!["HOME=/tmp".into(), "HMC_FILES_LOCATION=/hmc".into()]),
        cmd: Some(vec!["sh".into(), "-c".into(), command]),
        host_config: Some(HostConfig {
            binds: Some(vec![format!("{}:/hmc", hmc.display()), format!("{}:/minecraft", minecraft.display()), format!("{}:/game", game.display())]),
            // the verification server's own network: the client joins 127.0.0.1
            network_mode: Some(format!("container:{}", crate::docker::container_name(&server.id))),
            // no swap: past the cap the client is killed, never the machine slowed
            memory,
            memory_swap: memory,
            ..Default::default()
        }),
        ..Default::default()
    };
    docker.create_container(Some(CreateContainerOptions { name: name.clone(), platform: None }), config).await?;
    docker.start_container(&name, None::<StartContainerOptions<String>>).await?;

    let started = Instant::now();
    let mut joined_at: Option<Instant> = None;
    loop {
        tokio::time::sleep(Duration::from_secs(2)).await;
        while let Ok(line) = lines.try_recv() {
            match sighting(&line) {
                Some(Sighting::Joined) if joined_at.is_none() => {
                    joined_at = Some(Instant::now());
                    note(format!("joined after {:.0} s; staying in for {} s", started.elapsed().as_secs_f64(), STAY.as_secs())).await;
                }
                Some(Sighting::Left(reason)) => return Ok(failed(state, server, revision, game, &name, format!("the client was disconnected: {reason}")).await),
                _ => {}
            }
        }
        let inspected = docker.inspect_container(&name, None::<InspectContainerOptions>).await?;
        let container = inspected.state.unwrap_or_default();
        if !container.running.unwrap_or(false) {
            let reason = if container.oom_killed.unwrap_or(false) {
                format!("the client ran out of memory (capped at {})", state.config.client_test_memory)
            } else {
                format!("the client exited (code {})", container.exit_code.unwrap_or(-1))
            };
            return Ok(failed(state, server, revision, game, &name, reason).await);
        }
        if let Some(joined) = joined_at {
            if joined.elapsed() >= STAY {
                let log = std::fs::read_to_string(game.join("logs/latest.log")).unwrap_or_default();
                crate::preflight_evidence::keep(&state.config, &revision.pack_id, revision.number, "client", &log);
                let (missing_textures, missing_models) = missing_assets(&log);
                note(format!("stayed in: the client side works ({} missing textures, {} missing models)", missing_textures.len(), missing_models.len())).await;
                let join_seconds = (joined - started).as_secs_f64();
                return Ok(ClientCheck { join_seconds: Some(join_seconds), missing_textures, missing_models, ..ClientCheck::with(ClientStatus::Joined, None) });
            }
        } else if started.elapsed() > JOIN_TIMEOUT {
            return Ok(failed(state, server, revision, game, &name, format!("the client did not join within {} minutes", JOIN_TIMEOUT.as_secs() / 60)).await);
        }
    }
}

/// a crash report's lines up to its walkthrough: the description and every exception with its frames
const REPORT_LINES_READ: usize = 400;

/// the client's own account of a failure: its crash report, else its log, else the container's output.
/// the report and the log are kept whole for this revision on the way (`preflight_evidence`)
async fn evidence(state: &AppState, revision: &Revision, game: &Path, name: &str) -> Vec<String> {
    let keep = |side: &str, text: &str| crate::preflight_evidence::keep(&state.config, &revision.pack_id, revision.number, side, text);
    let log = std::fs::read_to_string(game.join("logs/latest.log")).ok();
    if let Some(log) = &log {
        keep("client", log);
    }
    let crash_report = std::fs::read_dir(game.join("crash-reports"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .find(|path| path.extension().is_some_and(|extension| extension == "txt"))
        .and_then(|path| std::fs::read_to_string(path).ok());
    if let Some(report) = crash_report {
        keep("crash", &report);
        return report.lines().take_while(|line| !line.starts_with("A detailed walkthrough")).filter(|line| !line.trim().is_empty()).take(REPORT_LINES_READ).map(str::to_string).collect();
    }
    if let Some(log) = log {
        let lines: Vec<String> = log.lines().map(str::to_string).collect();
        return lines[lines.len().saturating_sub(200)..].to_vec();
    }
    let mut output = state.hosting.docker.logs(name, Some(LogsOptions::<String> { stdout: true, stderr: true, tail: "200".into(), ..Default::default() }));
    let mut lines = Vec::new();
    while let Some(Ok(chunk)) = output.next().await {
        if let LogOutput::StdOut { message } | LogOutput::StdErr { message } = chunk {
            lines.extend(String::from_utf8_lossy(&message).lines().map(str::to_string));
        }
    }
    keep("client", &lines.join("\n"));
    lines
}

async fn failed(state: &AppState, server: &Server, revision: &Revision, game: &Path, name: &str, reason: String) -> ClientCheck {
    // a moment for the crash report to be written
    tokio::time::sleep(Duration::from_secs(3)).await;
    let lines = evidence(state, revision, game, name).await;
    let tag = server.image_tag();
    let context = Context { lockfile: Some(&revision.lockfile), memory: CLIENT_HEAP, image_tag: &tag, default_image_tag: crate::docker::java_tag(&server.game_version), exit_code: None, stopping: false };
    let diagnoses = diagnose(&lines, &context).into_iter().map(|diagnosis| in_players_terms(diagnosis, revision, &lines)).collect();
    state.hosting.note(&server.id, format!("[fadedcraft] client check failed: {reason}")).await;
    ClientCheck { log_excerpt: crate::crash_reading::crash_excerpt(&lines), diagnoses, ..ClientCheck::with(ClientStatus::Failed, Some(reason)) }
}

/// the rules were written for servers, where "the Java is too old" is repaired by switching the server's
/// Java. on a player's computer the same line means something else: the launcher runs the Java that
/// Minecraft version ships with, so a mod built for a newer one crashes for every player. the server's
/// wording ("the server runs java21. Switching the server to a newer Java fixes it") read as nonsense
/// beside a client crash, and Fade told her "that diagnosis is on the test side, not your pack" (Aged r37)
fn in_players_terms(diagnosis: Diagnosis, revision: &Revision, lines: &[String]) -> Diagnosis {
    if diagnosis.id != "java_too_old" {
        return diagnosis;
    }
    let lockfile = &revision.lockfile;
    let usual = crate::diagnose::java_number(crate::docker::java_tag(&lockfile.game_version));
    let named = crate::crash_reading::mods_named(lines, Some(lockfile));
    let culprit = if named.is_empty() { "A mod".to_string() } else { named.join(", ") };
    let fixes = crate::diagnose::mods_named_in(lines, Some(lockfile))
        .into_iter()
        .map(|entry| crate::diagnose::fix(format!("Remove {}", entry.title), crate::diagnose::FixAction::RemoveMod { project_id: entry.project_id.clone(), title: entry.title.clone() }, false))
        .collect();
    Diagnosis {
        id: "java_too_new_for_players".into(),
        title: "A mod is built for a newer Java than players' games run".into(),
        explanation: format!(
            "{culprit} is built for a newer Java than Minecraft {} runs on: launchers start this version with Java {usual}, so it crashes for every player the same way it crashed here. \
             An older build of the mod, made for Java {usual}, fixes it for everyone (try the builds just before this one). Otherwise each player has to set their launcher to a newer Java, or the mod has to go.",
            lockfile.game_version
        ),
        fixes,
        ..diagnosis
    }
}

/// what Fade is told about a revision's client check: whether players can get
/// in, and the crash that stops them. "boots" alone is the server's half;
/// on Aged r21 it read "verified" while every client crashed, and Fade told
/// her "a real client joined it" and blamed her Java.
pub fn for_fade(verification: Option<&crate::model::Verification>, lockfile: Option<&crate::model::Lockfile>) -> serde_json::Value {
    let Some(check) = verification.and_then(|verdict| verdict.client.as_ref()) else {
        return serde_json::json!({ "status": "not run", "meaning": "nobody has checked that players can join this revision yet" });
    };
    let crash = crate::crash_reading::crash_excerpt(&check.log_excerpt);
    serde_json::json!({
        "status": check.status,
        "players_can_join": matches!(check.status, ClientStatus::Joined),
        "reason": check.reason,
        "mods_named": crate::crash_reading::mods_named(&crash, lockfile),
        "crash": crash,
        "diagnoses": check.diagnoses.iter().map(|diagnosis| diagnosis.title.clone()).collect::<Vec<_>>(),
        "missing_models": check.missing_models.len(),
        "missing_textures": check.missing_textures.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_lines_say_when_the_client_joins_and_why_it_left() {
        assert_eq!(sighting("[12:00:01] [Server thread/INFO]: Player123 joined the game"), Some(Sighting::Joined));
        assert_eq!(
            sighting("[12:00:01] [Server thread/INFO]: Player123 lost connection: Disconnected"),
            Some(Sighting::Left("Disconnected".into()))
        );
        assert_eq!(
            sighting("[12:00:01] [Server thread/INFO]: com.mojang.authlib.GameProfile@1 (/127.0.0.1:5) lost connection: Mod rejections"),
            Some(Sighting::Left("Mod rejections".into()))
        );
        assert_eq!(sighting("[12:00:01] [Server thread/INFO]: Player123 left the game"), Some(Sighting::Left("left the game".into())));
        assert_eq!(sighting("[12:00:01] [Server thread/INFO]: Done (41.2s)! For help, type \"help\""), None);
    }

    #[test]
    fn memory_settings_read_like_dockers() {
        assert_eq!(memory_bytes("12g"), Some(12 << 30));
        assert_eq!(memory_bytes("5600m"), Some(5600 << 20));
        assert_eq!(memory_bytes("8G"), Some(8 << 30));
        assert_eq!(memory_bytes("lots"), None);
    }
}
