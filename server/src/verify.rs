//! proving a revision boots: install it on a throwaway server, watch the
//! log until "Done" or a fatal line, ping the port, record the verdict on
//! the revision, and tear the server down.
//!
//! "verified" means a real minecraft server loaded every mod in the lockfile
//! and answered a server list ping. it does not mean the client side works;
//! client-only mods are skipped by the server, exactly as in the real pack.

use std::time::{Duration, Instant};

use crate::db::Database;
use crate::docker;
use crate::error::AppResult;
use crate::hosting::Hosting;
use crate::model::{now, Pack, Revision, Server, Verification, VerificationStatus};
use crate::monitor::Phase;
use crate::mrpack;
use crate::ping::ping;

pub const BOOT_TIMEOUT: Duration = Duration::from_secs(20 * 60);
/// an install that dies on the network (modrinth or a cdn resetting the
/// connection) says nothing about the pack, so it is retried; a crash once
/// minecraft itself is loading is never retried
const INSTALL_ATTEMPTS: usize = 3;

/// write the revision's .mrpack into a server's data directory
pub fn stage_pack(hosting: &Hosting, server: &Server, pack: &Pack, revision: &Revision) -> AppResult<()> {
    let directory = hosting.data_directory(&server.id);
    std::fs::create_dir_all(&directory).map_err(|error| anyhow::anyhow!(error))?;
    let overrides = hosting.database.overrides(&pack.id)?;
    let bytes = mrpack::build(pack, revision.number, &revision.lockfile, overrides.as_deref())?;
    std::fs::write(directory.join("pack.mrpack"), bytes).map_err(|error| anyhow::anyhow!(error))?;
    Ok(())
}

pub fn server_environment(server: &Server, revision: Option<&Revision>, motd: &str) -> Vec<String> {
    let has_pack = revision.map(|r| r.lockfile.loader.takes_mods()).unwrap_or(false);
    docker::environment(server, has_pack, motd)
}

/// run in the background; the verdict lands on the revision row
pub async fn verify(hosting: Hosting, database: Database, pack: Pack, revision: Revision, server: Server) {
    let running = Verification {
        status: VerificationStatus::Running,
        boot_seconds: None,
        reason: None,
        log_excerpt: vec![],
        loaded_mods: vec![],
        ping: None,
        checked_at: now(),
    };
    let _ = database.set_verification(&pack.id, revision.number, &running);
    let verdict = boot_and_judge(&hosting, &pack, &revision, &server).await;
    let _ = database.set_verification(&pack.id, revision.number, &verdict);
    let _ = hosting.remove(&server.id).await;
    let _ = database.delete_server(&server.id);
    tracing::info!(pack = %pack.id, revision = revision.number, status = ?verdict.status, "verification finished");
}

async fn boot_and_judge(hosting: &Hosting, pack: &Pack, revision: &Revision, server: &Server) -> Verification {
    let mut attempt = 1;
    loop {
        let (verdict, failed_while_installing) = attempt_boot(hosting, pack, revision, server).await;
        if !failed_while_installing || attempt >= INSTALL_ATTEMPTS {
            return verdict;
        }
        hosting
            .note(&server.id, format!("[fadedcraft] install failed ({}); retrying, attempt {}", verdict.reason.clone().unwrap_or_default(), attempt + 1))
            .await;
        attempt += 1;
        tokio::time::sleep(Duration::from_secs(10)).await;
    }
}

/// one boot: the verdict, and whether a failure happened before minecraft started loading
async fn attempt_boot(hosting: &Hosting, pack: &Pack, revision: &Revision, server: &Server) -> (Verification, bool) {
    let broken = |reason: String, log_excerpt: Vec<String>| Verification {
        status: VerificationStatus::Broken,
        boot_seconds: None,
        reason: Some(reason),
        log_excerpt,
        loaded_mods: vec![],
        ping: None,
        checked_at: now(),
    };
    if let Err(error) = stage_pack(hosting, server, pack, revision) {
        return (broken(format!("could not write the pack: {error}"), vec![]), false);
    }
    let environment = server_environment(server, Some(revision), &format!("fadedcraft verifying {} r{}", pack.name, revision.number));
    if let Err(error) = hosting.launch(server, environment).await {
        return (broken(format!("could not start the server: {error}"), vec![]), true);
    }
    let started = Instant::now();
    let mut reached_minecraft = false;
    loop {
        tokio::time::sleep(Duration::from_secs(3)).await;
        let status = hosting.status(&server.id).await;
        reached_minecraft |= status.phase == Phase::Starting;
        if status.phase == Phase::Ready {
            break;
        }
        if status.phase == Phase::Crashed || status.phase == Phase::Stopped {
            let mut excerpt = status.error_lines.clone();
            if excerpt.is_empty() {
                excerpt = hosting.log_tail(&server.id, 30).await;
            }
            return (broken(status.reason.unwrap_or_else(|| "the server exited".into()), excerpt), !reached_minecraft);
        }
        if started.elapsed() > BOOT_TIMEOUT {
            return (
                broken(format!("not ready after {} minutes", BOOT_TIMEOUT.as_secs() / 60), hosting.log_tail(&server.id, 30).await),
                false,
            );
        }
    }
    let status = hosting.status(&server.id).await;
    // "Done" is logged a moment before the listener answers; give it a few tries
    let mut answer = None;
    for _ in 0..10 {
        if let Ok(result) = ping("127.0.0.1", server.port).await {
            answer = Some(result);
            break;
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    let Some(answer) = answer else {
        return (broken("logged Done but never answered a server list ping".into(), hosting.log_tail(&server.id, 30).await), false);
    };
    let verified = Verification {
        status: VerificationStatus::Verified,
        boot_seconds: status.boot_seconds,
        reason: None,
        log_excerpt: status.error_lines.iter().rev().take(10).rev().cloned().collect(),
        loaded_mods: status.loaded_mods.clone(),
        ping: Some(answer),
        checked_at: now(),
    };
    (verified, false)
}
