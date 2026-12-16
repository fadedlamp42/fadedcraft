//! hosted servers at runtime: what phase each is in, its recent log, who is
//! online, and whether it answers a server list ping.
//!
//! the database holds what a server IS (version, pack revision, port); this
//! holds what it is DOING, rebuilt from docker's log stream after a restart.

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use bollard::Docker;
use futures_util::StreamExt;
use serde::Serialize;
use tokio::sync::{broadcast, Mutex, RwLock};

use crate::db::Database;
use crate::docker;
use crate::error::{AppError, AppResult};
use crate::model::Server;
use crate::properties::{prepare_for_launch, PropertiesFile};
use crate::monitor::{classify, is_error_line, loaded_mod, Observation, Phase};
use crate::ping::{ping, PingResult};

/// how much of a server's log is held in memory (and kept as a pre-flight's evidence)
pub const LOG_LINES_KEPT: usize = 3000;
/// every launch logs a line starting with this, so a reader can tell boots apart
pub const LAUNCH_MARKER: &str = "[fadedcraft] starting on";
const ERROR_LINES_KEPT: usize = 40;

#[derive(Clone, Debug, Serialize)]
pub struct Status {
    pub phase: Phase,
    pub boot_seconds: Option<f64>,
    pub reason: Option<String>,
    pub players: Vec<String>,
    pub ping: Option<PingResult>,
    pub error_lines: Vec<String>,
    /// mods the loader reported loading (fabric and quilt list them at startup)
    pub loaded_mods: Vec<String>,
    pub exit_code: Option<i64>,
    /// a restart or stop counting down, announced in game
    pub scheduled: Option<Scheduled>,
    /// settings were saved while it ran; they apply at the next start
    pub restart_needed: bool,
    /// what autofix changed to get this server booting, oldest first
    pub repairs: Vec<String>,
    /// bumps on every launch; a log follower from an older launch never writes into a newer one
    pub generation: u64,
    /// rfc3339 moment the last player left (or it became ready with nobody on); None while someone plays
    pub empty_since: Option<String>,
    /// seconds from this launch to "Done", measured by fadedcraft (includes the container and install)
    pub ready_after_seconds: Option<f64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Scheduled {
    /// "restart" or "stop"
    pub action: String,
    /// rfc3339 moment it happens
    pub at: String,
    pub announce: bool,
}

pub struct Runtime {
    status: Status,
    log: VecDeque<String>,
    lines: broadcast::Sender<String>,
    pub stopping: bool,
    /// keys of every fix autofix has applied since the person last started it by hand
    pub tried_fixes: Vec<String>,
    /// when this launch began, for measuring how long a wake takes
    launched_at: Option<std::time::Instant>,
    /// lines still to keep after a fatal one: loaders print the specifics
    /// (which mod, which version range) on the lines that follow
    context_after_fatal: usize,
}

impl Runtime {
    fn new() -> Self {
        Runtime {
            status: Status {
                phase: Phase::Preparing,
                boot_seconds: None,
                reason: None,
                players: vec![],
                ping: None,
                error_lines: vec![],
                loaded_mods: vec![],
                exit_code: None,
                scheduled: None,
                restart_needed: false,
                repairs: vec![],
                generation: 0,
                empty_since: None,
                ready_after_seconds: None,
            },
            log: VecDeque::new(),
            lines: broadcast::channel(1024).0,
            stopping: false,
            tried_fixes: vec![],
            launched_at: None,
            context_after_fatal: 0,
        }
    }

    /// a fresh runtime for the next launch that keeps the console, the
    /// subscribers and autofix's memory of what it already tried
    fn relaunched(&mut self) {
        let mut next = Runtime::new();
        next.log = std::mem::take(&mut self.log);
        next.lines = self.lines.clone();
        next.tried_fixes = std::mem::take(&mut self.tried_fixes);
        next.status.repairs = std::mem::take(&mut self.status.repairs);
        next.status.generation = self.status.generation + 1;
        next.launched_at = Some(std::time::Instant::now());
        *self = next;
    }

    /// record one log line and fold what it says into the status
    pub fn observe(&mut self, line: String) {
        if let Some(entry) = loaded_mod(&line).filter(|_| self.status.phase != Phase::Ready) {
            self.status.loaded_mods.push(entry);
        }
        let fatal = matches!(classify(&line), Observation::Fatal { .. });
        if fatal {
            self.context_after_fatal = 12;
        }
        if fatal || is_error_line(&line) || self.context_after_fatal > 0 {
            self.context_after_fatal = self.context_after_fatal.saturating_sub(1);
            self.status.error_lines.push(line.clone());
            if self.status.error_lines.len() > ERROR_LINES_KEPT {
                self.status.error_lines.remove(0);
            }
        }
        match classify(&line) {
            Observation::Ready { boot_seconds } => {
                self.status.phase = Phase::Ready;
                self.status.boot_seconds = Some(boot_seconds);
                self.status.ready_after_seconds = self.launched_at.map(|launched| launched.elapsed().as_secs_f64());
                if self.status.players.is_empty() {
                    self.status.empty_since = Some(chrono::Utc::now().to_rfc3339());
                }
            }
            Observation::Fatal { reason } if self.status.phase != Phase::Ready || line.contains("crash report") => {
                self.status.phase = Phase::Crashed;
                self.status.reason.get_or_insert(reason);
            }
            Observation::Phase(phase) if self.status.phase != Phase::Crashed && self.status.phase != Phase::Ready => {
                self.status.phase = phase;
            }
            Observation::Player { name, joined } => {
                let mut players: BTreeSet<String> = self.status.players.drain(..).collect();
                if joined {
                    players.insert(name);
                } else {
                    players.remove(&name);
                }
                self.status.players = players.into_iter().collect();
                self.status.empty_since = if self.status.players.is_empty() { Some(chrono::Utc::now().to_rfc3339()) } else { None };
            }
            _ => {}
        }
        self.log.push_back(line.clone());
        if self.log.len() > LOG_LINES_KEPT {
            self.log.pop_front();
        }
        let _ = self.lines.send(line);
    }
}

#[derive(Clone)]
pub struct Hosting {
    pub docker: Docker,
    pub database: Database,
    pub servers_directory: PathBuf,
    runtimes: Arc<RwLock<HashMap<String, Arc<Mutex<Runtime>>>>>,
}

impl Hosting {
    pub fn new(docker: Docker, database: Database, servers_directory: PathBuf) -> Self {
        Hosting { docker, database, servers_directory, runtimes: Arc::new(RwLock::new(HashMap::new())) }
    }

    pub fn data_directory(&self, server_id: &str) -> PathBuf {
        self.servers_directory.join(server_id)
    }

    pub async fn runtime(&self, server_id: &str) -> Arc<Mutex<Runtime>> {
        if let Some(runtime) = self.runtimes.read().await.get(server_id) {
            return runtime.clone();
        }
        self.runtimes
            .write()
            .await
            .entry(server_id.to_string())
            .or_insert_with(|| Arc::new(Mutex::new(Runtime::new())))
            .clone()
    }

    pub async fn status(&self, server_id: &str) -> Status {
        self.runtime(server_id).await.lock().await.status.clone()
    }

    pub async fn log_tail(&self, server_id: &str, lines: usize) -> Vec<String> {
        let runtime = self.runtime(server_id).await;
        let runtime = runtime.lock().await;
        runtime.log.iter().rev().take(lines).rev().cloned().collect()
    }

    pub async fn subscribe(&self, server_id: &str) -> broadcast::Receiver<String> {
        self.runtime(server_id).await.lock().await.lines.subscribe()
    }

    pub async fn note(&self, server_id: &str, line: String) {
        self.runtime(server_id).await.lock().await.observe(line);
    }

    /// write server.properties, pull the image, (re)create the container
    /// from the server's current settings, start it, and follow its log.
    /// every start goes through here, so a changed memory, java or port
    /// always takes effect.
    pub async fn launch(&self, server: &Server) -> AppResult<()> {
        let runtime = self.runtime(&server.id).await;
        runtime.lock().await.relaunched();
        let tag = server.image_tag();
        self.note(&server.id, format!("{LAUNCH_MARKER} {}:{tag} with {} memory", docker::IMAGE, server.memory)).await;
        docker::pull_image(&self.docker, &tag, |_| {}).await.map_err(AppError::Internal)?;
        let data_directory = self.data_directory(&server.id);
        std::fs::create_dir_all(&data_directory).map_err(|error| AppError::Internal(error.into()))?;
        let properties_path = data_directory.join("server.properties");
        let mut properties = PropertiesFile::parse(&std::fs::read_to_string(&properties_path).unwrap_or_default());
        prepare_for_launch(&mut properties, &server.rcon_password, &format!("{} (fadedcraft)", server.name));
        std::fs::write(&properties_path, properties.render()).map_err(|error| AppError::Internal(error.into()))?;
        std::fs::write(data_directory.join("eula.txt"), "eula=true\n").map_err(|error| AppError::Internal(error.into()))?;
        let has_pack = server.pack_id.is_some() && server.loader.takes_mods() && data_directory.join("pack.mrpack").exists();
        // config key changes asked for while it ran, written now that its mods saved their own settings
        for line in crate::config_pending::write_queued(&self.database, &server.id, &data_directory) {
            self.note(&server.id, line).await;
        }
        let kept_files = self.database.edited_config_paths(&server.id).unwrap_or_default();
        docker::disown_kept_files(&data_directory, &kept_files).map_err(|error| AppError::Internal(error.into()))?;
        let environment = docker::environment(server, has_pack, &kept_files);
        docker::remove(&self.docker, &server.id).await.map_err(AppError::Internal)?;
        docker::create(&self.docker, server, &data_directory, environment).await.map_err(AppError::Internal)?;
        docker::start(&self.docker, &server.id).await.map_err(AppError::Internal)?;
        self.note(&server.id, "[fadedcraft] container started".into()).await;
        self.follow(server, "all");
        Ok(())
    }

    /// stream a container's log into its runtime until the container exits
    pub fn follow(&self, server: &Server, tail: &str) {
        let hosting = self.clone();
        let server = server.clone();
        let tail = tail.to_string();
        tokio::spawn(async move {
            let runtime = hosting.runtime(&server.id).await;
            let generation = runtime.lock().await.status.generation;
            let mut pinged = false;
            // re-attaching after a fadedcraft restart reads back only the newest lines, and a chatty server (Chunky
            // on Aged, 12-06) pushes its "Done" line out of them, which left it "preparing" for good: backups then
            // skipped save-off and save-all. a server that answers a status ping is ready, whatever its log says
            if tail != "all" {
                if let Ok(answer) = ping("127.0.0.1", server.port).await {
                    let mut runtime = runtime.lock().await;
                    if runtime.status.generation == generation && runtime.status.phase != Phase::Crashed {
                        runtime.status.phase = Phase::Ready;
                        // the sleep clock starts now: when it emptied is in no line we read back
                        if answer.players_online == 0 && runtime.status.empty_since.is_none() {
                            runtime.status.empty_since = Some(chrono::Utc::now().to_rfc3339());
                        }
                        runtime.status.ping = Some(answer);
                        pinged = true;
                    }
                }
                if pinged {
                    hosting.spawn_ping_loop(server.clone());
                }
            }
            let mut lines = Box::pin(docker::follow_logs(&hosting.docker, &server.id, &tail));
            while let Some(line) = lines.next().await {
                let became_ready = {
                    let mut runtime = runtime.lock().await;
                    if runtime.status.generation != generation {
                        return;
                    }
                    runtime.observe(line);
                    runtime.status.phase == Phase::Ready && !pinged
                };
                if became_ready {
                    pinged = true;
                    hosting.spawn_ping_loop(server.clone());
                }
            }
            let final_state = docker::state(&hosting.docker, &server.id).await;
            let mut runtime = runtime.lock().await;
            if runtime.status.generation != generation {
                return;
            }
            runtime.status.exit_code = final_state.map(|(_, code)| code);
            let still_running = final_state.map(|(running, _)| running).unwrap_or(false);
            if !still_running {
                let expected = runtime.stopping;
                runtime.status.ping = None;
                runtime.status.players.clear();
                if expected || runtime.status.phase == Phase::Crashed {
                    if expected {
                        runtime.status.phase = Phase::Stopped;
                    }
                } else {
                    runtime.status.phase = Phase::Crashed;
                    runtime.status.reason.get_or_insert_with(|| "the server process exited".into());
                }
            }
        });
    }

    /// ping the server every 15 s while it is ready, so the ui shows live player counts
    fn spawn_ping_loop(&self, server: Server) {
        let hosting = self.clone();
        tokio::spawn(async move {
            loop {
                let runtime = hosting.runtime(&server.id).await;
                if runtime.lock().await.status.phase != Phase::Ready {
                    return;
                }
                let result = ping("127.0.0.1", server.port).await.ok();
                runtime.lock().await.status.ping = result;
                tokio::time::sleep(Duration::from_secs(15)).await;
            }
        });
    }

    pub async fn stop(&self, server_id: &str) -> AppResult<()> {
        self.runtime(server_id).await.lock().await.stopping = true;
        docker::stop(&self.docker, server_id).await.map_err(AppError::Internal)
    }

    /// whether the container is up (installing, starting or ready)
    pub async fn is_running(&self, server_id: &str) -> bool {
        matches!(docker::state(&self.docker, server_id).await, Some((true, _)))
    }

    pub async fn set_scheduled(&self, server_id: &str, scheduled: Option<Scheduled>) {
        self.runtime(server_id).await.lock().await.status.scheduled = scheduled;
    }

    pub async fn set_phase(&self, server_id: &str, phase: Phase) {
        self.runtime(server_id).await.lock().await.status.phase = phase;
    }

    pub async fn mark_restart_needed(&self, server_id: &str) {
        self.runtime(server_id).await.lock().await.status.restart_needed = true;
    }

    /// remember a repair autofix made, and that it was tried
    pub async fn record_repair(&self, server_id: &str, fix_key: String, description: String) {
        let runtime = self.runtime(server_id).await;
        let mut runtime = runtime.lock().await;
        runtime.tried_fixes.push(fix_key);
        runtime.status.repairs.push(description);
    }

    pub async fn tried_fixes(&self, server_id: &str) -> Vec<String> {
        self.runtime(server_id).await.lock().await.tried_fixes.clone()
    }

    /// a start by hand is a fresh attempt: autofix may try everything again
    pub async fn forget_repairs(&self, server_id: &str) {
        let runtime = self.runtime(server_id).await;
        let mut runtime = runtime.lock().await;
        runtime.tried_fixes.clear();
        runtime.status.repairs.clear();
    }

    pub async fn is_stopping(&self, server_id: &str) -> bool {
        self.runtime(server_id).await.lock().await.stopping
    }

    pub async fn remove(&self, server_id: &str) -> AppResult<()> {
        self.runtime(server_id).await.lock().await.stopping = true;
        docker::remove(&self.docker, server_id).await.map_err(AppError::Internal)?;
        let data_directory = self.data_directory(server_id);
        if data_directory.exists() {
            std::fs::remove_dir_all(&data_directory).map_err(|error| AppError::Internal(error.into()))?;
        }
        self.runtimes.write().await.remove(server_id);
        Ok(())
    }

    /// drop the container (and its memory) but keep the installed files, so the
    /// next boot of the same pack skips the downloads
    pub async fn remove_container(&self, server_id: &str) -> AppResult<()> {
        self.runtime(server_id).await.lock().await.stopping = true;
        docker::remove(&self.docker, server_id).await.map_err(AppError::Internal)?;
        self.runtimes.write().await.remove(server_id);
        Ok(())
    }

    /// after a fadedcraft restart: re-attach to every container that still exists
    pub async fn reattach_all(&self) {
        for server in self.database.list_servers().unwrap_or_default() {
            match docker::state(&self.docker, &server.id).await {
                Some((true, _)) => {
                    self.note(&server.id, "[fadedcraft] re-attached after restart".into()).await;
                    self.follow(&server, "400");
                }
                // no container (never started, or removed): nothing is running
                Some((false, _)) | None => self.runtime(&server.id).await.lock().await.status.phase = Phase::Stopped,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lines_after_a_forge_dependency_failure_are_kept() {
        let mut runtime = Runtime::new();
        runtime.observe("[main/ERROR] [ne.mi.fm.lo.ModSorter/LOADING]: Missing or unsupported mandatory dependencies:".into());
        runtime.observe("\tMod ID: 'create', Requested by: 'createaddition', Expected range: '[6.0.8,6.1)', Actual version: '0.5.1.j'".into());
        assert_eq!(runtime.status.error_lines.len(), 2);
        assert!(runtime.status.error_lines[1].contains("Expected range"));
    }

    #[test]
    fn a_runtime_walks_install_start_ready_and_tracks_players() {
        let mut runtime = Runtime::new();
        runtime.observe("[init] Resolving type given MODRINTH".into());
        assert_eq!(runtime.status.phase, Phase::Installing);
        runtime.observe("[Server thread/INFO]: Starting minecraft server version 1.21.1".into());
        assert_eq!(runtime.status.phase, Phase::Starting);
        runtime.observe(r#"[Server thread/INFO]: Done (4.2s)! For help, type "help""#.into());
        assert_eq!(runtime.status.phase, Phase::Ready);
        assert_eq!(runtime.status.boot_seconds, Some(4.2));
        runtime.observe("[Server thread/INFO]: Steve joined the game".into());
        runtime.observe("[Server thread/INFO]: Alex joined the game".into());
        runtime.observe("[Server thread/INFO]: Steve left the game".into());
        assert_eq!(runtime.status.players, vec!["Alex".to_string()]);
        assert!(runtime.status.empty_since.is_none(), "Alex is still on");
        runtime.observe("[Server thread/INFO]: Alex left the game".into());
        assert!(runtime.status.empty_since.is_some(), "the empty clock starts when the last player leaves");
    }

    #[test]
    fn a_fatal_line_before_ready_is_a_crash_with_its_reason_and_context() {
        let mut runtime = Runtime::new();
        runtime.observe("[main/ERROR]: Incompatible mods found!".into());
        runtime.observe("\t - Mod 'Sodium' (sodium) requires version 0.16 of fabricloader".into());
        assert_eq!(runtime.status.phase, Phase::Crashed);
        assert_eq!(runtime.status.reason.as_deref(), Some("fabric found incompatible mods"));
        assert!(runtime.status.error_lines[1].contains("requires version 0.16"));
        runtime.observe("[Server thread/INFO]: Starting minecraft server version 1.21.1".into());
        assert_eq!(runtime.status.phase, Phase::Crashed, "a later phase line must not hide a crash");
    }
}
