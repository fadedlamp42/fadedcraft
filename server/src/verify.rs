//! proving a revision boots: install it on a throwaway server, watch the
//! log until "Done" or a fatal line, ping the port, record the verdict on
//! the revision, and tear the server down.
//!
//! with autofix on, a broken boot is diagnosed and its automatic fix is
//! applied before booting again: server fixes (memory, java) become the
//! pack's runtime hints, pack fixes become a new revision, which is then
//! verified in turn. every revision on the way keeps its own verdict, so the
//! history shows what broke and what repaired it.
//!
//! "verified" means a real minecraft server loaded every mod in the lockfile
//! and answered a server list ping. the client half (`client_check.rs`) then
//! has a real client with the same pack join that server and stay in; its
//! result is a second verdict beside the first, `Verification::client`.
//!
//! each revision's server log is kept whole beside its verdict
//! (`preflight_evidence`), and a pre-flight started from one of Fade's cards
//! tells that chat when it is over (`fade_reports`): nobody has to come back
//! and ask.

use std::time::{Duration, Instant};

use crate::autofix::{evidence_lines, fix_pack, MAX_REPAIRS};
use crate::diagnose::{diagnose, next_automatic_fix, Context, FixAction};
use crate::error::AppResult;
use crate::hosting::Hosting;
use crate::model::{now, Pack, Revision, RuntimeHints, Server, Verification, VerificationStatus};
use crate::monitor::Phase;
use crate::mrpack;
use crate::ping::ping;
use crate::properties::{apply_edits, PropertiesFile};
use crate::state::AppState;

pub const BOOT_TIMEOUT: Duration = Duration::from_secs(20 * 60);
/// an install that dies on the network (modrinth or a cdn resetting the
/// connection) says nothing about the pack, so it is retried; a crash once
/// minecraft itself is loading is never retried
const INSTALL_ATTEMPTS: usize = 3;

/// write the revision's .mrpack into a server's data directory
pub fn stage_pack(hosting: &Hosting, server: &Server, pack: &Pack, revision: &Revision) -> AppResult<()> {
    let directory = hosting.data_directory(&server.id);
    std::fs::create_dir_all(&directory).map_err(|error| anyhow::anyhow!(error))?;
    let overrides = hosting.database.overrides(&pack.id, revision.number)?;
    let bytes = mrpack::build(pack, revision.number, &revision.lockfile, overrides.as_deref())?;
    std::fs::write(directory.join("pack.mrpack"), bytes).map_err(|error| anyhow::anyhow!(error))?;
    Ok(())
}

fn verdict(status: VerificationStatus, reason: Option<String>, log_excerpt: Vec<String>, server: &Server) -> Verification {
    Verification {
        status,
        boot_seconds: None,
        reason,
        log_excerpt,
        loaded_mods: vec![],
        ping: None,
        checked_at: now(),
        memory: Some(server.memory.clone()),
        java_tag: Some(server.image_tag()),
        repairs: vec![],
        diagnoses: vec![],
        tested_options: vec![],
        client: None,
    }
}

/// the larger of two docker memory sizes ("3G" vs "6G")
pub fn larger_memory(a: &str, b: &str) -> String {
    let gigabytes = |value: &str| value.trim_end_matches(['G', 'g']).parse::<u32>().unwrap_or(0);
    if gigabytes(b) > gigabytes(a) { b.to_string() } else { a.to_string() }
}

/// the verification server's whole log so far, kept beside the revision's verdict
async fn keep_server_log(state: &AppState, revision: &Revision, server: &Server) {
    let log = state.hosting.log_tail(&server.id, crate::hosting::LOG_LINES_KEPT).await.join("\n");
    crate::preflight_evidence::keep(&state.config, &revision.pack_id, revision.number, "server", &log);
}

/// run in the background; each verdict lands on its revision row.
/// `report_to`: the Fade conversation whose card started this, told when the last verdict is in
pub async fn verify(state: AppState, mut pack: Pack, mut revision: Revision, mut server: Server, autofix: bool, report_to: Option<String>) {
    let mut repairs: Vec<String> = Vec::new();
    let mut tried: Vec<String> = Vec::new();
    let asked_for = revision.number;
    let _ = state.database.set_verification(&pack.id, revision.number, &verdict(VerificationStatus::Running, None, vec![], &server));
    loop {
        crate::preflight_evidence::start(&state.config, &pack.id, revision.number);
        server.memory = larger_memory(&server.memory, pack.hints.memory.as_deref().unwrap_or(""));
        server.java_tag = pack.hints.java_tag.clone().or(server.java_tag.clone());
        let mut result = boot_once(&state.hosting, &pack, &revision, &server).await;
        if result.status == VerificationStatus::Verified {
            result.repairs = repairs.clone();
            // the server half is proven: say so while the client half runs against the same server
            let _ = state.database.set_verification(&pack.id, revision.number, &Verification { status: VerificationStatus::Running, ..result.clone() });
            result.client = Some(crate::client_check::join(&state, &pack, &revision, &server).await);
            // after the client half, so the log holds the join (or the disconnect) too
            keep_server_log(&state, &revision, &server).await;
            let _ = state.database.set_verification(&pack.id, revision.number, &result);
            break;
        }
        keep_server_log(&state, &revision, &server).await;
        let lines = evidence_lines(&state, &server.id).await;
        let status = state.hosting.status(&server.id).await;
        let tag = server.image_tag();
        let context = Context { lockfile: Some(&revision.lockfile), memory: &server.memory, image_tag: &tag, default_image_tag: crate::docker::java_tag(&server.game_version), exit_code: status.exit_code, stopping: false };
        result.diagnoses = diagnose(&lines, &context);
        result.repairs = repairs.clone();
        let mut moved_on = false;
        while autofix && repairs.len() < MAX_REPAIRS && !moved_on {
            let Some((_, fix)) = next_automatic_fix(&result.diagnoses, &tried) else { break };
            tried.push(fix.action.key());
            match apply(&state, &mut pack, &revision, &mut server, &fix.action).await {
                Ok((description, next_revision)) => {
                    repairs.push(description.clone());
                    state.hosting.note(&server.id, format!("[fadedcraft] autofix: {}: {description}", fix.label)).await;
                    if let Some(next_revision) = next_revision {
                        result.repairs.push(format!("{description}; verifying r{} next", next_revision.number));
                        let _ = state.database.set_verification(&pack.id, revision.number, &result);
                        revision = next_revision;
                        let _ = state.database.set_verification(&pack.id, revision.number, &verdict(VerificationStatus::Running, None, vec![], &server));
                    }
                    moved_on = true;
                }
                Err(error) => repairs.push(format!("tried {}: {error}", fix.label)),
            }
        }
        if !moved_on {
            result.repairs = repairs.clone();
            if autofix && !crate::trials::removal_suspects(&result.diagnoses).is_empty() {
                // what is left would remove a mod you chose: prove the options first, apply none
                let _ = state.database.set_verification(&pack.id, revision.number, &verdict(VerificationStatus::Running, None, vec![], &server));
                result.tested_options = crate::trials::run(&state, &pack, &revision, &server, &result.diagnoses).await;
            }
            let _ = state.database.set_verification(&pack.id, revision.number, &result);
            break;
        }
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
    let _ = state.hosting.remove_container(&server.id).await;
    let _ = state.database.delete_server(&server.id);
    keep_warm_then_delete(state.clone(), server.id.clone());
    tracing::info!(pack = %pack.id, revision = revision.number, repairs = repairs.len(), "verification finished");
    if let Some(conversation_id) = report_to {
        tokio::spawn(crate::fade_reports::preflight_finished(state.clone(), conversation_id, pack.id.clone(), asked_for, revision.number));
    }
}

/// how long a finished verification's installed files stay on disk, so a repair
/// and re-verify of the same pack reuses them instead of downloading again
pub const KEEP_WARM: Duration = Duration::from_secs(15 * 60);

/// delete the verification folder after KEEP_WARM, unless a new verification of the pack is using it
fn keep_warm_then_delete(state: AppState, server_id: String) {
    tokio::spawn(async move {
        tokio::time::sleep(KEEP_WARM).await;
        if state.database.get_server(&server_id).ok().flatten().is_none() {
            let _ = std::fs::remove_dir_all(state.hosting.data_directory(&server_id));
        }
    });
}

/// apply one fix inside a verification; returns what changed and, for pack fixes, the new revision
async fn apply(state: &AppState, pack: &mut Pack, revision: &Revision, server: &mut Server, action: &FixAction) -> AppResult<(String, Option<Revision>)> {
    let data_directory = state.hosting.data_directory(&server.id);
    let remember = |pack: &mut Pack, hints: RuntimeHints| -> AppResult<()> {
        state.database.set_hints(&pack.id, &hints)?;
        pack.hints = hints;
        Ok(())
    };
    match action {
        FixAction::RaiseMemory { to } => {
            let description = format!("memory {} -> {to} (servers of this pack now get {to})", server.memory);
            server.memory = to.clone();
            let hints = RuntimeHints { memory: Some(to.clone()), ..pack.hints.clone() };
            remember(pack, hints)?;
            Ok((description, None))
        }
        FixAction::UseJava { tag } => {
            let description = format!("java {} -> {tag} (servers of this pack now run {tag})", server.image_tag());
            server.java_tag = Some(tag.clone());
            let hints = RuntimeHints { java_tag: Some(tag.clone()), ..pack.hints.clone() };
            remember(pack, hints)?;
            Ok((description, None))
        }
        FixAction::ChangePort => {
            server.port = state.next_free_port_except(Some(server.port))?;
            state.database.update_server(server)?;
            Ok((format!("moved to port {}", server.port), None))
        }
        FixAction::Relaunch => Ok(("booted again".into(), None)),
        FixAction::SetProperty { key, value } => {
            let path = data_directory.join("server.properties");
            let mut file = PropertiesFile::parse(&std::fs::read_to_string(&path).unwrap_or_default());
            apply_edits(&mut file, &[(key.clone(), value.clone())])?;
            std::fs::write(&path, file.render()).map_err(|error| anyhow::anyhow!(error))?;
            Ok((format!("{key}={value}"), None))
        }
        FixAction::RemoveStrayFile { file } => {
            let _ = std::fs::remove_file(data_directory.join("mods").join(file.replace(['/', '\\'], "")));
            Ok((format!("deleted the extra mods/{file}"), None))
        }
        pack_fix if pack_fix.changes_pack() => {
            let (number, message) = fix_pack(state, &pack.id, revision, pack_fix, "autofix").await?;
            let next = state.database.revision(&pack.id, number)?.expect("just written");
            server.revision = Some(number);
            Ok((format!("{message} -> r{number}"), Some(next)))
        }
        other => Err(crate::error::AppError::BadRequest(format!("{other:?} is not something a verification can do"))),
    }
}

/// boot a revision once (retrying install-time network failures) and judge it
pub async fn boot_once(hosting: &Hosting, pack: &Pack, revision: &Revision, server: &Server) -> Verification {
    let mut attempt = 1;
    loop {
        let (result, failed_while_installing) = attempt_boot(hosting, pack, revision, server).await;
        if !failed_while_installing || attempt >= INSTALL_ATTEMPTS {
            return result;
        }
        hosting
            .note(&server.id, format!("[fadedcraft] install failed ({}); retrying, attempt {}", result.reason.clone().unwrap_or_default(), attempt + 1))
            .await;
        attempt += 1;
        tokio::time::sleep(Duration::from_secs(10)).await;
    }
}

/// one boot: the verdict, and whether a failure happened before minecraft started loading
async fn attempt_boot(hosting: &Hosting, pack: &Pack, revision: &Revision, server: &Server) -> (Verification, bool) {
    let broken = |reason: String, log_excerpt: Vec<String>| verdict(VerificationStatus::Broken, Some(reason), log_excerpt, server);
    if let Err(error) = stage_pack(hosting, server, pack, revision) {
        return (broken(format!("could not write the pack: {error}"), vec![]), false);
    }
    if server.ephemeral {
        // the client check joins with an offline account; a throwaway server has nobody to protect
        let path = hosting.data_directory(&server.id).join("server.properties");
        let mut file = PropertiesFile::parse(&std::fs::read_to_string(&path).unwrap_or_default());
        file.set("online-mode", "false");
        if let Err(error) = std::fs::write(&path, file.render()) {
            return (broken(format!("could not write server.properties: {error}"), vec![]), false);
        }
    }
    if let Err(error) = hosting.launch(server).await {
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
            // the loader prints which mod and which version on the lines after the fatal one
            tokio::time::sleep(Duration::from_secs(5)).await;
            let status = hosting.status(&server.id).await;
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
    let mut verified = verdict(VerificationStatus::Verified, None, status.error_lines.iter().rev().take(10).rev().cloned().collect(), server);
    verified.boot_seconds = status.boot_seconds;
    verified.loaded_mods = status.loaded_mods.clone();
    verified.ping = Some(answer);
    // left running: the caller removes the server once the client half has joined it
    (verified, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hints_only_ever_raise_memory() {
        assert_eq!(larger_memory("3G", "6G"), "6G");
        assert_eq!(larger_memory("8G", "4G"), "8G");
        assert_eq!(larger_memory("3G", ""), "3G");
    }
}
