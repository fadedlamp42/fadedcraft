//! `read_preflight` against the real thing: Aged's revisions of 12-08 to
//! 12-15 (`evals/fixtures/aged-revisions.json`: their verdicts as stored, their
//! mods cut down to the ones that changed, and r49's crash report as the
//! client wrote it). every assertion here is something Fade could not see
//! that evening.

use super::*;
use crate::model::{Loader, PackMod, RuntimeHints, SideSupport};

#[derive(Deserialize)]
struct Fixture {
    number: i64,
    message: String,
    created_at: String,
    loader_version: Option<String>,
    /// project id, slug, title, version id, version number
    mods: Vec<(String, String, String, String, String)>,
    verification: Option<Verification>,
}

fn aged() -> (Pack, Vec<Revision>) {
    let fixtures: Vec<Fixture> = serde_json::from_str(include_str!("../evals/fixtures/aged-revisions.json")).expect("the fixture parses");
    let mut revisions: Vec<Revision> = fixtures
        .into_iter()
        .map(|fixture| Revision {
            pack_id: "a19419f91d".into(),
            number: fixture.number,
            message: fixture.message,
            created_at: fixture.created_at,
            verification: fixture.verification,
            lockfile: Lockfile {
                game_version: "1.20.1".into(),
                loader: Loader::Fabric,
                loader_version: fixture.loader_version,
                extra_files: vec![],
                mods: fixture
                    .mods
                    .into_iter()
                    .map(|(project_id, slug, title, version_id, version_number)| PackMod {
                        file_name: format!("{slug}-{version_number}.jar"),
                        project_id,
                        slug,
                        title,
                        icon_url: None,
                        version_id,
                        version_number,
                        url: String::new(),
                        sha1: String::new(),
                        sha512: String::new(),
                        size: 0,
                        client_side: SideSupport::Required,
                        server_side: SideSupport::Required,
                        required_by: None,
                    })
                    .collect(),
            },
        })
        .collect();
    revisions.sort_by_key(|revision| std::cmp::Reverse(revision.number));
    let pack = Pack { id: "a19419f91d".into(), name: "Aged".into(), description: String::new(), created_at: String::new(), latest_revision: 49, latest: None, hints: RuntimeHints::default() };
    (pack, revisions)
}

fn strings(value: &Value) -> Vec<String> {
    value.as_array().into_iter().flatten().filter_map(|entry| entry.as_str().map(String::from)).collect()
}

#[test]
fn a_broken_boot_says_which_mod_stopped_it_and_why() {
    let (pack, revisions) = aged();
    let report = report(&pack, &revisions, 46, &[]);
    assert_eq!(report["server"]["result"], "did not boot");
    assert_eq!(strings(&report["server"]["mods_named"]), vec!["Small Ships"]);
    let stopped = strings(&report["server"]["what_stopped_it"]);
    assert!(stopped[0].contains("Failed to start the minecraft server"), "{stopped:?}");
    assert!(stopped.iter().any(|line| line.contains("UnmodifiableConfig.get(String)")), "the cause is in it");
    assert!(!stopped.iter().any(|line| line.contains("recommends any version")), "the warnings she pasted are not");
    // the trial that booted by luck is shown as what it was: something already tried, with its result
    assert_eq!(report["server"]["options_already_tested"][0]["option"], "Necronomicon API 1.4.2 instead");
    assert_eq!(report["client"]["result"], "not checked: the server never came up");
}

#[test]
fn a_client_crash_inside_a_mods_patch_names_that_mod() {
    let (pack, revisions) = aged();
    let report = report(&pack, &revisions, 49, &["server", "client", "crash"]);
    assert_eq!(report["server"]["result"], "booted");
    assert_eq!(report["client"]["players_can_join"], false);
    assert_eq!(strings(&report["client"]["mods_named"]), vec!["BadOptimizations"]);
    assert!(strings(&report["client"]["crash"]).iter().any(|line| line.contains("handler$bge000$badoptimizations$onGetFovModifier")));
    assert_eq!(strings(&report["logs_kept"]), vec!["server", "client", "crash"]);
}

#[test]
fn the_report_answers_when_players_last_joined_and_what_changed_since() {
    let (pack, revisions) = aged();
    let report = report(&pack, &revisions, 49, &[]);
    assert_eq!(report["last_revision_a_player_joined"], 35);
    let since = &report["changed_since_a_player_last_joined"];
    assert_eq!(since["since_revision"], 35);
    let builds = strings(&since["builds_changed"]);
    // r38's "update everything": the three builds that broke the pack are all in the list, one of them a step backwards
    for change in ["BadOptimizations: 2.4.1 -> 3.0.1", "Fabric Seasons: 2.4.2-BETA+1.20 -> 2.3+1.20"] {
        assert!(builds.iter().any(|line| line == change), "{change} in {builds:?}");
    }
    assert_eq!(since["loader"], "0.19.5 -> 0.20.1");
    let removed = strings(&since["removed"]);
    for gone in ["Astrocraft", "Naturalist", "SeasonHud-Fabric", "Small Ships"] {
        assert!(removed.iter().any(|title| title == gone), "{gone} in {removed:?}");
    }
    // the evening at a glance: each revision's change beside what it did to the verdict
    let recent = report["recent_revisions"].as_array().unwrap();
    assert_eq!(recent[0]["revision"], 49);
    let r46 = recent.iter().find(|row| row["revision"] == 46).unwrap();
    assert_eq!(r46["server"], "did not boot");
    assert_eq!(strings(&r46["mods_named"]), vec!["Small Ships"]);
}

#[test]
fn a_loader_refusal_and_a_java_mismatch_name_their_mods_too() {
    let (pack, revisions) = aged();
    let refused = report(&pack, &revisions, 38, &[]);
    let named = strings(&refused["client"]["mods_named"]);
    assert!(named.contains(&"SeasonHud-Fabric".to_string()) && named.contains(&"Fabric Seasons".to_string()), "{named:?}");
    let java = report(&pack, &revisions, 37, &[]);
    assert_eq!(strings(&java["client"]["mods_named"]), vec!["VeinMiner"]);
    assert!(strings(&java["client"]["crash"]).iter().any(|line| line.contains("class file version 65.0")));
}

#[test]
fn a_running_and_a_never_run_preflight_say_so() {
    let (pack, mut revisions) = aged();
    let newest = revisions.iter_mut().find(|revision| revision.number == 45).unwrap();
    let verdict = newest.verification.as_mut().unwrap();
    verdict.status = VerificationStatus::Running;
    verdict.boot_seconds = None;
    verdict.client = None;
    let running = report(&pack, &revisions, 45, &[]);
    assert_eq!(running["server"]["result"], "still booting");
    assert!(running["note"].as_str().unwrap().contains("tells that chat by itself"));
    revisions.iter_mut().find(|revision| revision.number == 45).unwrap().verification = None;
    assert!(report(&pack, &revisions, 45, &[])["preflight"].as_str().unwrap().starts_with("never run"));
}

#[test]
fn a_report_stays_small_enough_to_read_every_round() {
    let (pack, revisions) = aged();
    for number in [37, 38, 46, 47, 49] {
        let size = report(&pack, &revisions, number, &[]).to_string().len();
        assert!(size < 14_000, "r{number}'s report is {size} characters");
    }
}

/// writes each report the evals script as its world's answers: `FADE_REPORTS_OUT=<folder> cargo test print_reports -- --ignored`
#[test]
#[ignore]
fn print_reports() {
    let Ok(folder) = std::env::var("FADE_REPORTS_OUT") else { return };
    let (pack, mut revisions) = aged();
    std::fs::create_dir_all(&folder).unwrap();
    let write = |name: &str, value: &Value| std::fs::write(format!("{folder}/{name}.json"), serde_json::to_string_pretty(value).unwrap()).unwrap();
    for number in [37, 38, 46, 47, 48, 49] {
        // each scenario plays at the moment its revision was the newest
        let then: Vec<Revision> = revisions.iter().filter(|revision| revision.number <= number).cloned().collect();
        write(&format!("aged-r{number}"), &report(&pack, &then, number, &["server", "client", "crash"]));
    }
    let then: Vec<Revision> = revisions.iter().filter(|revision| revision.number <= 45).cloned().collect();
    let mut running = then.clone();
    let verdict = running[0].verification.as_mut().unwrap();
    verdict.status = VerificationStatus::Running;
    verdict.boot_seconds = None;
    verdict.client = None;
    write("aged-r45-running", &report(&pack, &running, 45, &[]));
    // the same evening with the frame genuinely absent: a crash that names nobody
    let r48 = revisions.iter_mut().find(|revision| revision.number == 48).unwrap();
    r48.verification.as_mut().unwrap().client.as_mut().unwrap().log_excerpt = vec![
        "---- Minecraft Crash Report ----".into(),
        "Description: Unexpected error".into(),
        "java.lang.NullPointerException: Cannot invoke \"net.minecraft.class_1937.method_8510()\" because \"this.field_3856\" is null".into(),
        "\tat knot//net.minecraft.class_757.method_3199(class_757.java:709)".into(),
    ];
    let then: Vec<Revision> = revisions.iter().filter(|revision| revision.number <= 48).cloned().collect();
    write("aged-r48-nobody-named", &report(&pack, &then, 48, &["server", "client", "crash"]));
}
