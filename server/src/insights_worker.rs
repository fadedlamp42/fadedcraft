//! the background pass that keeps every pack's newest revision read: a report
//! for each mod build it pins (`mod_reports`), then, when the pack has a
//! theme, a fit score for each mod whose inputs changed (`mod_fit`).
//!
//! it spends from the same daily cap as the chat, on the small model, and
//! stops at `BACKGROUND_SHARE` of it so Fade always has room to answer. a
//! full first pass over Aged (268 mods) is about 30 cents; after that only
//! changed builds and changed scores cost anything.

use std::time::Duration;

use futures_util::{stream, StreamExt};

use crate::state::AppState;

/// how often the pass looks for work; a new revision is read within about this long
const EVERY: Duration = Duration::from_secs(60);
/// builds read per pack per pass, so one big pack does not hold up the rest
const REPORTS_PER_PASS: usize = 24;
const PARALLEL_REPORTS: usize = 4;
const FITS_PER_PASS: usize = 60;
/// the part of the daily cap background reading may use; the rest stays for the chat
pub const BACKGROUND_SHARE: f64 = 0.6;
/// a build whose reading failed (the model was not reached, a download failed) is tried again after this long
const RETRY_AFTER_HOURS: i64 = 6;

pub fn may_spend(state: &AppState) -> bool {
    crate::fade::ai_enabled(state) && crate::fade::spent_today(state) < state.config.ai_daily_cap_usd * BACKGROUND_SHARE
}

fn wants_reading(state: &AppState, version_id: &str) -> bool {
    match crate::mod_reports::get(&state.database, version_id) {
        None => true,
        Some(stored) if stored.report.is_some() => false,
        Some(stored) => chrono::DateTime::parse_from_rfc3339(&stored.created_at).map(|at| chrono::Utc::now().signed_duration_since(at).num_hours() >= RETRY_AFTER_HOURS).unwrap_or(true),
    }
}

/// read what one pack's newest revision is missing; returns (builds read, mods scored)
pub async fn catch_up(state: &AppState, pack_id: &str) -> (usize, usize) {
    let Some(revision) = state.database.latest_revision(pack_id).ok().flatten() else { return (0, 0) };
    let unread: Vec<_> = revision.lockfile.mods.iter().filter(|entry| wants_reading(state, &entry.version_id)).take(REPORTS_PER_PASS).cloned().collect();
    let read = stream::iter(unread).map(|entry| async move { crate::mod_reports::build(state, &entry).await }).buffer_unordered(PARALLEL_REPORTS).collect::<Vec<_>>().await.len();
    // scores wait until every build is read, so a report arriving later does not make every score twice
    let all_read = revision.lockfile.mods.iter().all(|entry| !wants_reading(state, &entry.version_id));
    let scored = if all_read && revision.theme.is_some() && may_spend(state) { crate::mod_fit::fill(state, pack_id, FITS_PER_PASS).await } else { 0 };
    (read, scored)
}

/// read every unread build of any lockfile (an older revision someone asked about), a few at a time
pub async fn read_all(state: &AppState, lockfile: &crate::model::Lockfile) {
    let unread: Vec<_> = lockfile.mods.iter().filter(|entry| wants_reading(state, &entry.version_id)).cloned().collect();
    stream::iter(unread).for_each_concurrent(PARALLEL_REPORTS, |entry| async move { crate::mod_reports::build(state, &entry).await; }).await;
}

/// the loop, started once at startup
pub fn spawn(state: AppState) {
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(EVERY).await;
            let packs = state.database.list_packs().unwrap_or_default();
            for pack in packs.iter().filter(|pack| pack.latest_revision > 0) {
                if may_spend(&state) {
                    let (read, scored) = catch_up(&state, &pack.id).await;
                    if read + scored > 0 {
                        tracing::info!(pack = pack.name, read, scored, "read mods in the background");
                    }
                }
            }
        }
    });
}
