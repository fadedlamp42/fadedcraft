//! starting, stopping and restarting hosted servers the way a person running
//! one would: typing into the console, announcing a restart in game and
//! counting down, then bringing it back with whatever settings changed.

use std::time::Duration;

use chrono::Utc;
use serde::Deserialize;

use crate::docker;
use crate::error::{AppError, AppResult};
use crate::hosting::Scheduled;
use crate::model::Server;
use crate::properties::RCON_PORT;
use crate::state::AppState;

/// seconds left at which a countdown is announced again
const ANNOUNCE_AT: &[u64] = &[300, 120, 60, 30, 10, 5, 4, 3, 2, 1];

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Countdown {
    #[serde(default)]
    pub delay_seconds: u64,
    /// say it in game first, so nobody is cut off mid-fight
    #[serde(default)]
    pub announce: bool,
    /// shown before the countdown, e.g. "installing the new mods"
    pub message: Option<String>,
}

/// start (or start again) with the server's current settings, and let autofix watch it
pub async fn start(state: &AppState, server: &Server) -> AppResult<()> {
    // a sleeping server's stand-in holds the port; it lets go first
    crate::sleep::wake_for_start(state, &server.id).await;
    state.hosting.launch(server).await?;
    crate::autofix::watch(state.clone(), server.id.clone());
    Ok(())
}

/// type one command into the server console (through rcon) and return its answer
pub async fn command(state: &AppState, server: &Server, command: &str) -> AppResult<String> {
    let command = command.trim().trim_start_matches('/');
    if command.is_empty() {
        return Err(AppError::BadRequest("type a command".into()));
    }
    if !state.hosting.is_running(&server.id).await {
        return Err(AppError::BadRequest("the server is not running".into()));
    }
    let mut arguments = vec![
        "rcon-cli".to_string(),
        "--port".into(),
        RCON_PORT.to_string(),
        "--password".into(),
        server.rcon_password.clone(),
    ];
    // "--" ends rcon-cli's own flags, so a coordinate like -300 reaches minecraft instead of being read as a flag
    arguments.push("--".into());
    arguments.extend(command.split_whitespace().map(String::from));
    let answer = docker::exec(&state.hosting.docker, &server.id, arguments).await.map_err(AppError::Internal)?;
    state.hosting.note(&server.id, format!("[console] > {command}")).await;
    for line in answer.lines().filter(|line| !line.trim().is_empty()) {
        state.hosting.note(&server.id, format!("[console] {line}")).await;
    }
    Ok(answer)
}

fn announcement(action: &str, seconds: u64, message: Option<&str>) -> String {
    let when = match seconds {
        0 => "now".to_string(),
        1 => "in 1 second".to_string(),
        seconds if seconds % 60 == 0 && seconds >= 60 => format!("in {} minute{}", seconds / 60, if seconds == 60 { "" } else { "s" }),
        seconds => format!("in {seconds} seconds"),
    };
    let verb = if action == "stop" { "stopping" } else { "restarting" };
    match message.filter(|message| !message.trim().is_empty()) {
        Some(message) => format!("{message}: server {verb} {when}"),
        None => format!("Server {verb} {when}"),
    }
}

/// restart or stop after a countdown; replaces any countdown already running
pub async fn schedule(state: &AppState, server: &Server, action: &'static str, countdown: Countdown) -> AppResult<()> {
    let running = state.hosting.is_running(&server.id).await;
    if !running && action == "stop" {
        return Err(AppError::BadRequest("the server is already stopped".into()));
    }
    let delay = if running { countdown.delay_seconds.min(3600) } else { 0 };
    let at = Utc::now() + chrono::Duration::seconds(delay as i64);
    let ticket = at.to_rfc3339();
    let scheduled = Scheduled { action: action.into(), at: ticket.clone(), announce: countdown.announce && running };
    state.hosting.set_scheduled(&server.id, Some(scheduled)).await;
    let state = state.clone();
    let server_id = server.id.clone();
    tokio::spawn(async move {
        for remaining in (1..=delay).rev() {
            let current = state.hosting.status(&server_id).await.scheduled.map(|entry| entry.at);
            if current.as_deref() != Some(ticket.as_str()) {
                return; // cancelled or replaced
            }
            let first = remaining == delay;
            if countdown.announce && (first || ANNOUNCE_AT.contains(&remaining)) {
                if let Ok(Some(server)) = state.database.get_server(&server_id) {
                    let text = announcement(action, remaining, countdown.message.as_deref());
                    let _ = command(&state, &server, &format!("say {text}")).await;
                }
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        let still_ours = state.hosting.status(&server_id).await.scheduled.map(|entry| entry.at).as_deref() == Some(ticket.as_str());
        if !still_ours {
            return;
        }
        state.hosting.set_scheduled(&server_id, None).await;
        if let Err(error) = carry_out(&state, &server_id, action).await {
            state.hosting.note(&server_id, format!("[fadedcraft] ERROR during {action}: {error}")).await;
        }
    });
    Ok(())
}

async fn carry_out(state: &AppState, server_id: &str, action: &str) -> AppResult<()> {
    let server = state.database.get_server(server_id)?.ok_or_else(|| AppError::NotFound(format!("no server {server_id}")))?;
    if state.hosting.is_running(server_id).await {
        state.hosting.note(server_id, format!("[fadedcraft] {action}: stopping the server")).await;
        state.hosting.stop(server_id).await?;
    }
    if action == "restart" {
        state.hosting.forget_repairs(server_id).await;
        start(state, &server).await?;
    }
    Ok(())
}

pub async fn cancel(state: &AppState, server: &Server) -> AppResult<()> {
    let scheduled = state.hosting.status(&server.id).await.scheduled;
    state.hosting.set_scheduled(&server.id, None).await;
    if let Some(scheduled) = scheduled.filter(|entry| entry.announce) {
        let verb = if scheduled.action == "stop" { "Stop" } else { "Restart" };
        let _ = command(state, server, &format!("say {verb} cancelled")).await;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn announcements_read_naturally() {
        assert_eq!(announcement("restart", 30, None), "Server restarting in 30 seconds");
        assert_eq!(announcement("restart", 120, Some("Installing new mods")), "Installing new mods: server restarting in 2 minutes");
        assert_eq!(announcement("stop", 1, None), "Server stopping in 1 second");
        assert_eq!(announcement("restart", 60, Some("  ")), "Server restarting in 1 minute");
    }
}
