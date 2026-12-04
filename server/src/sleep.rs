//! sleeping servers: after a while with nobody on, a server is saved, backed
//! up and stopped, so its memory goes back to the pc, and a stand-in
//! (`wake.rs`) answers on its port. someone joining wakes it: a pack that wakes
//! within the hold limit keeps the player on "Logging in..." (asking them a
//! keep-alive question every few seconds) and passes them through; a slower
//! one tells them to rejoin in a moment.
//!
//! the real minecraft pause (1.21.2+) and the docker image's auto-pause both
//! keep the server's memory, which is what this pc is short of; that is why a
//! nap here is a real stop.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use tokio::io::AsyncWriteExt;
use tokio::task::JoinHandle;

use crate::error::AppResult;
use crate::model::Server;
use crate::monitor::Phase;
use crate::state::AppState;
use crate::wake::{self, Joiner, Sleeper};

/// the running stand-in of each sleeping server
fn stand_ins() -> &'static Mutex<HashMap<String, JoinHandle<()>>> {
    static STAND_INS: OnceLock<Mutex<HashMap<String, JoinHandle<()>>>> = OnceLock::new();
    STAND_INS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// whether a server has been empty long enough to sleep
pub fn is_due(server: &Server, phase: Phase, players: usize, empty_since: Option<&str>, scheduled: bool, now: chrono::DateTime<chrono::Utc>) -> bool {
    if server.sleep_after_minutes == 0 || server.ephemeral || server.preview_of.is_some() || server.asleep {
        return false;
    }
    if phase != Phase::Ready || players > 0 || scheduled {
        return false;
    }
    let Some(since) = empty_since.and_then(|since| chrono::DateTime::parse_from_rfc3339(since).ok()) else { return false };
    now - since.with_timezone(&chrono::Utc) >= chrono::Duration::minutes(server.sleep_after_minutes as i64)
}

/// stop a server's stand-in and wait until it has let go of the port; true when one was running
pub async fn release_port(server_id: &str) -> bool {
    let handle = stand_ins().lock().expect("stand-in map").remove(server_id);
    match handle {
        Some(handle) => {
            handle.abort();
            let _ = handle.await;
            true
        }
        None => false,
    }
}

/// before any start: a sleeping server's stand-in goes and it is marked awake
pub async fn wake_for_start(state: &AppState, server_id: &str) {
    release_port(server_id).await;
    if let Ok(Some(mut server)) = state.database.get_server(server_id) {
        if server.asleep {
            server.asleep = false;
            let _ = state.database.update_server(&server);
        }
    }
}

fn sleeper_for(state: &AppState, server: &Server) -> Sleeper {
    let properties = crate::properties::PropertiesFile::parse(&std::fs::read_to_string(state.hosting.data_directory(&server.id).join("server.properties")).unwrap_or_default());
    Sleeper {
        server_id: server.id.clone(),
        name: server.name.clone(),
        port: server.port,
        max_players: properties.get("max-players").and_then(|value| value.parse().ok()).unwrap_or(20),
        wake_seconds: server.wake_seconds,
    }
}

/// save, back up and stop a server, free its memory, and leave a stand-in on its port
pub async fn put_to_sleep(state: &AppState, server: &Server) -> AppResult<()> {
    let note = |line: String| async move { state.hosting.note(&server.id, format!("[fadedcraft] {line}")).await };
    // the log can miss a join from before a fadedcraft restart; the server's own count is the last word
    if let Ok(answer) = crate::ping::ping("127.0.0.1", server.port).await {
        if answer.players_online > 0 {
            return Ok(());
        }
    }
    let measured = state.hosting.status(&server.id).await.ready_after_seconds;
    if let Err(error) = crate::backups::create(state, server, "before-sleep").await {
        note(format!("sleep: no backup ({error}); sleeping anyway")).await;
    }
    note(format!("nobody on for {} minutes: going to sleep to free its memory; joining wakes it", server.sleep_after_minutes)).await;
    state.hosting.stop(&server.id).await?;
    for _ in 0..90 {
        if !state.hosting.is_running(&server.id).await {
            break;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    state.hosting.remove_container(&server.id).await?;
    let mut sleeping = state.database.get_server(&server.id)?.unwrap_or_else(|| server.clone());
    sleeping.asleep = true;
    sleeping.wake_seconds = measured.or(sleeping.wake_seconds);
    state.database.update_server(&sleeping)?;
    state.hosting.set_phase(&server.id, Phase::Sleeping).await;
    stand_in(state, &sleeping);
    Ok(())
}

/// answer on the port until someone joins, then wake the server for them
pub fn stand_in(state: &AppState, server: &Server) {
    let state = state.clone();
    let server = server.clone();
    let id = server.id.clone();
    let task = tokio::spawn(async move {
        let sleeper = sleeper_for(&state, &server);
        loop {
            match wake::wait_for_a_join(&sleeper).await {
                Ok(joiner) => {
                    // this task is the one waking it: take it off the map so the start does not abort it
                    stand_ins().lock().expect("stand-in map").remove(&server.id);
                    wake_for_visitor(&state, &server, joiner).await;
                    return;
                }
                Err(error) => {
                    tracing::warn!(server = %server.id, "stand-in could not listen: {error}; retrying");
                    tokio::time::sleep(Duration::from_secs(5)).await;
                }
            }
        }
    });
    if let Some(old) = stand_ins().lock().expect("stand-in map").insert(id, task) {
        old.abort();
    }
}

/// a player arrived at a sleeping server: start it, and hold them or tell them to rejoin
async fn wake_for_visitor(state: &AppState, server: &Server, joiner: Joiner) {
    let Joiner { stream: mut client, sent, protocol } = joiner;
    let note = |line: String| async move { state.hosting.note(&server.id, format!("[fadedcraft] {line}")).await };
    let hold = wake::can_hold(server.wake_seconds, protocol);
    if !hold {
        let about = server.wake_seconds.map(|seconds| format!("about {} seconds", (seconds / 10.0).ceil() as u64 * 10)).unwrap_or_else(|| "a minute or so".into());
        let _ = client.write_all(&wake::disconnect(&format!("Waking {} up, it takes {about}. Rejoin then!", server.name))).await;
        let _ = client.shutdown().await;
    }
    note(format!("someone is joining: waking up{}", if hold { " and holding the door" } else { "" })).await;
    let Ok(Some(fresh)) = state.database.get_server(&server.id) else { return };
    state.hosting.forget_repairs(&server.id).await;
    if let Err(error) = crate::lifecycle::start(state, &fresh).await {
        note(format!("could not wake up: {error}")).await;
        return;
    }
    if !hold {
        return;
    }
    let started = tokio::time::Instant::now();
    let deadline = started + wake::hold_limit(protocol);
    let mut last_question = started;
    let mut message_id = 0;
    while tokio::time::Instant::now() < deadline {
        if state.hosting.status(&server.id).await.phase == Phase::Ready {
            if let Err(error) = wake::pass_through(client, sent, server.port).await {
                tracing::debug!(server = %server.id, "held player: {error}");
            }
            return;
        }
        if wake::answers_keep_alive(protocol) && last_question.elapsed() >= wake::KEEP_ALIVE_EVERY {
            message_id += 1;
            last_question = tokio::time::Instant::now();
            if let Err(error) = wake::keep_alive(&mut client, message_id).await {
                // they gave up or their client does not answer; the server keeps waking for their next try
                note(format!("the held player left while it woke ({error})")).await;
                return;
            }
        }
        tokio::time::sleep(Duration::from_millis(400)).await;
    }
    let _ = client.write_all(&wake::disconnect(&format!("{} is still waking up. Rejoin in a moment!", server.name))).await;
}

/// after fadedcraft starts: sleeping servers get their stand-ins back
pub async fn resume_sleepers(state: &AppState) {
    for server in state.database.list_servers().unwrap_or_default().into_iter().filter(|server| server.asleep) {
        if state.hosting.is_running(&server.id).await {
            // started outside fadedcraft while it was down: it is awake
            let mut awake = server.clone();
            awake.asleep = false;
            let _ = state.database.update_server(&awake);
            continue;
        }
        state.hosting.set_phase(&server.id, Phase::Sleeping).await;
        stand_in(state, &server);
    }
}

/// every minute, put servers that have been empty long enough to sleep
pub fn spawn_supervisor(state: AppState) {
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(60)).await;
            for server in state.database.list_servers().unwrap_or_default() {
                let status = state.hosting.status(&server.id).await;
                if is_due(&server, status.phase, status.players.len(), status.empty_since.as_deref(), status.scheduled.is_some(), chrono::Utc::now()) {
                    if let Err(error) = put_to_sleep(&state, &server).await {
                        state.hosting.note(&server.id, format!("[fadedcraft] could not go to sleep: {error}")).await;
                    }
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Loader;

    #[test]
    fn a_server_sleeps_only_when_ready_empty_long_enough_and_allowed() {
        let now = chrono::Utc::now();
        let forty_ago = (now - chrono::Duration::minutes(40)).to_rfc3339();
        let ten_ago = (now - chrono::Duration::minutes(10)).to_rfc3339();
        let server = Server::hosted("s".into(), "1.21.1".into(), Loader::Fabric, 25565, "3G".into());
        assert!(is_due(&server, Phase::Ready, 0, Some(&forty_ago), false, now));
        assert!(!is_due(&server, Phase::Ready, 0, Some(&ten_ago), false, now), "30 minutes not up");
        assert!(!is_due(&server, Phase::Ready, 1, Some(&forty_ago), false, now), "someone is on");
        assert!(!is_due(&server, Phase::Starting, 0, Some(&forty_ago), false, now));
        assert!(!is_due(&server, Phase::Ready, 0, Some(&forty_ago), true, now), "a restart is counting down");
        assert!(!is_due(&server, Phase::Ready, 0, None, false, now));
        let never = Server { sleep_after_minutes: 0, ..server.clone() };
        assert!(!is_due(&never, Phase::Ready, 0, Some(&forty_ago), false, now));
        let preview = Server { preview_of: Some("real".into()), ..server.clone() };
        assert!(!is_due(&preview, Phase::Ready, 0, Some(&forty_ago), false, now), "previews are for looking at");
    }
}
