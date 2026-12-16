//! the app telling a chat what became of something Fade started.
//!
//! a pre-flight of a big pack takes about ten minutes. Fade's turn ends long
//! before that, and nothing used to bring him back: on 12-15 he said "I'll
//! read the verdict when it lands" nine times in one evening, and each time
//! she had to come back, ask, and usually paste what the pack page showed.
//!
//! now a pre-flight started from one of his cards carries the conversation it
//! came from (`VerifyBody::conversation_id`), and when its last verdict is in,
//! the app writes one message into that conversation and runs his turn:
//!
//!   Finished: the pre-flight of Aged r47. The server booted. Players cannot
//!   join: the client exited (code 1).
//!
//! like "Applied: ...", it is the app's sentence in the person's seat (the
//! model only takes turns from a person), and it starts with a fixed word so
//! Fade, the web and the log can all tell it from something she typed. his
//! guide tells him to read the verdict and answer with what happened and the
//! one next step. the server owns this loop: the chat can be closed, the phone
//! asleep, and the reply is there when she opens the thread.

use crate::client_check::ClientStatus;
use crate::model::{Verification, VerificationStatus};
use crate::state::AppState;

/// what every app-written report starts with
pub const FINISHED: &str = "Finished:";

/// the verdict in one or two plain sentences
pub fn verdict_sentence(verdict: Option<&Verification>, revision: i64) -> String {
    let Some(verdict) = verdict else {
        return "It ended without a verdict.".into();
    };
    let reason = |reason: &Option<String>| reason.clone().unwrap_or_else(|| "no reason was recorded".into());
    match (verdict.status, &verdict.client) {
        (VerificationStatus::Broken, _) => format!("The server did not boot: {}.", reason(&verdict.reason)),
        (VerificationStatus::Running, _) => "It was interrupted before a verdict.".into(),
        (VerificationStatus::Verified, Some(check)) => match check.status {
            ClientStatus::Joined => format!("The server booted and a player joined: r{revision} passed."),
            ClientStatus::Failed => format!("The server booted. Players cannot join: {}.", reason(&check.reason)),
            ClientStatus::Skipped => format!("The server booted. The player check was skipped: {}.", reason(&check.reason)),
        },
        (VerificationStatus::Verified, None) => "The server booted. Nobody checked whether players can join.".into(),
    }
}

/// the whole report: which pre-flight, any revisions autofix made on the way, and the verdict
pub fn finished_message(pack_name: &str, asked_for: i64, ended_on: i64, verdict: Option<&Verification>) -> String {
    let repaired = if ended_on == asked_for { String::new() } else { format!(" Autofix repaired the pack on the way, so the verdict is r{ended_on}'s.") };
    format!("{FINISHED} the pre-flight of {pack_name} r{asked_for}.{repaired} {}", verdict_sentence(verdict, ended_on))
}

/// tell the conversation that started a pre-flight how it ended, and let Fade answer
pub async fn preflight_finished(state: AppState, conversation_id: String, pack_id: String, asked_for: i64, ended_on: i64) {
    let pack_name = state.database.get_pack(&pack_id).ok().flatten().map(|pack| pack.name).unwrap_or_else(|| pack_id.clone());
    let verdict = state.database.revision(&pack_id, ended_on).ok().flatten().and_then(|revision| revision.verification);
    let message = finished_message(&pack_name, asked_for, ended_on, verdict.as_ref());
    crate::fade_threads::touch(&state, &conversation_id);
    let turn = crate::fade::chat(&state, &conversation_id, &message, &[], Some(&format!("the page for pack {pack_id}"))).await;
    tracing::info!(conversation_id, pack = %pack_id, revision = ended_on, mood = %turn.mood, "told the chat its pre-flight finished");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::now;

    fn verdict(status: VerificationStatus, reason: Option<&str>) -> Verification {
        Verification { status, boot_seconds: None, reason: reason.map(String::from), log_excerpt: vec![], loaded_mods: vec![], ping: None, checked_at: now(), memory: None, java_tag: None, repairs: vec![], diagnoses: vec![], tested_options: vec![], client: None }
    }

    #[test]
    fn a_report_says_which_preflight_and_how_each_half_went() {
        let broken = verdict(VerificationStatus::Broken, Some("minecraft refused to start"));
        assert_eq!(finished_message("Aged", 46, 46, Some(&broken)), "Finished: the pre-flight of Aged r46. The server did not boot: minecraft refused to start.");
        let mut crashed = verdict(VerificationStatus::Verified, None);
        crashed.client = serde_json::from_value(serde_json::json!({ "status": "failed", "reason": "the client exited (code 1)", "join_seconds": null, "loader_version": null })).unwrap();
        assert_eq!(finished_message("Aged", 47, 47, Some(&crashed)), "Finished: the pre-flight of Aged r47. The server booted. Players cannot join: the client exited (code 1).");
        let mut passed = verdict(VerificationStatus::Verified, None);
        passed.client = serde_json::from_value(serde_json::json!({ "status": "joined", "reason": null, "join_seconds": 110.2, "loader_version": "0.19.5" })).unwrap();
        // autofix added what was missing on the way: the report says whose verdict this is
        assert_eq!(finished_message("Aged", 42, 44, Some(&passed)), "Finished: the pre-flight of Aged r42. Autofix repaired the pack on the way, so the verdict is r44's. The server booted and a player joined: r44 passed.");
        assert!(finished_message("Aged", 42, 42, None).ends_with("It ended without a verdict."));
    }
}
