//! every rule against log lines in the shape each loader really prints them.

use crate::diagnose::*;
use crate::model::{Loader, Lockfile, PackMod, SideSupport};

fn entry(slug: &str, title: &str, file: &str) -> PackMod {
    PackMod {
        project_id: format!("id-{slug}"),
        slug: slug.into(),
        title: title.into(),
        icon_url: None,
        version_id: format!("v-{slug}"),
        version_number: "1.0".into(),
        file_name: file.into(),
        url: String::new(),
        sha1: String::new(),
        sha512: String::new(),
        size: 0,
        client_side: SideSupport::Required,
        server_side: SideSupport::Required,
        required_by: None,
    }
}

fn pack() -> Lockfile {
    Lockfile {
        game_version: "1.21.1".into(),
        loader: Loader::Fabric,
        loader_version: Some("0.15.11".into()),
        mods: vec![
            entry("waystones", "Waystones", "waystones-fabric-1.21.1-21.1.5.jar"),
            entry("balm", "Balm", "balm-fabric-1.21.1-21.0.20.jar"),
            entry("create", "Create", "create-1.21.1-6.0.4.jar"),
            entry("createaddition", "Create Crafts & Additions", "createaddition-1.21.1-1.3.1.jar"),
            entry("better-ping-display", "Better Ping Display", "BetterPingDisplay-Fabric-1.21-1.1.1.jar"),
            entry("iris", "Iris Shaders", "iris-fabric-1.8.1+mc1.21.1.jar"),
        ],
        extra_files: vec![],
    }
}

fn run(lines: &[&str], memory: &str, image_tag: &str, exit_code: Option<i64>) -> Vec<Diagnosis> {
    let lockfile = pack();
    let lines: Vec<String> = lines.iter().map(|line| line.to_string()).collect();
    diagnose(&lines, &Context { lockfile: Some(&lockfile), memory, image_tag, default_image_tag: "java21", exit_code, stopping: false })
}

fn only(lines: &[&str]) -> Diagnosis {
    let found = run(lines, "3G", "java21", None);
    assert!(!found.is_empty(), "nothing matched {lines:?}");
    found[0].clone()
}

fn first_automatic(diagnosis: &Diagnosis) -> FixAction {
    diagnosis.fixes.iter().find(|fix| fix.automatic).map(|fix| fix.action.clone()).expect("an automatic fix")
}

#[test]
fn out_of_memory_raises_memory_one_step() {
    let found = only(&["[Server thread/ERROR]: Encountered an unexpected exception", "java.lang.OutOfMemoryError: Java heap space"]);
    assert_eq!(found.id, "out_of_memory");
    assert_eq!(first_automatic(&found), FixAction::RaiseMemory { to: "4G".into() });
    let at_the_ceiling = run(&["java.lang.OutOfMemoryError: Java heap space"], "8G", "java21", None);
    assert!(at_the_ceiling[0].fixes.is_empty(), "nothing above 8G is offered");
}

#[test]
fn exit_137_without_an_oom_line_is_the_system_killing_it() {
    let found = run(&["[Server thread/INFO]: Preparing spawn area: 40%"], "6G", "java21", Some(137));
    assert_eq!(found[0].id, "killed_by_the_system");
    assert!(!found[0].fixes[0].automatic);
    assert_eq!(found[0].fixes[0].action, FixAction::LowerMemory { to: "4G".into() });
}

#[test]
fn java_too_old_reads_the_class_file_version() {
    let found = only(&[
        "Exception in thread \"main\" java.lang.UnsupportedClassVersionError: net/minecraft/server/Main has been compiled by a more recent version of the Java Runtime (class file version 65.0), this version of the Java Runtime only recognizes class file versions up to 61.0",
    ]);
    assert_eq!(found.id, "java_too_old");
    let lockfile = pack();
    let lines = vec!["java.lang.UnsupportedClassVersionError: x (class file version 65.0)".to_string()];
    let on_17 = diagnose(&lines, &Context { lockfile: Some(&lockfile), memory: "3G", image_tag: "java17", default_image_tag: "java17", exit_code: None, stopping: false });
    assert_eq!(first_automatic(&on_17[0]), FixAction::UseJava { tag: "java21".into() });
}

#[test]
fn java_too_new_steps_down() {
    let lockfile = pack();
    let lines = vec!["java.lang.IllegalArgumentException: Unsupported class file major version 61".to_string()];
    let found = diagnose(&lines, &Context { lockfile: Some(&lockfile), memory: "3G", image_tag: "java17", default_image_tag: "java17", exit_code: None, stopping: false });
    assert_eq!(found[0].id, "java_too_new");
    assert_eq!(first_automatic(&found[0]), FixAction::UseJava { tag: "java11".into() });
    // a 1.12.2 server forced onto java17 goes straight back to java8, its usual java
    let forced = diagnose(&lines, &Context { lockfile: Some(&lockfile), memory: "3G", image_tag: "java17", default_image_tag: "java8", exit_code: None, stopping: false });
    assert_eq!(first_automatic(&forced[0]), FixAction::UseJava { tag: "java8".into() });
}

#[test]
fn port_eula_and_downloads_relaunch_or_move() {
    assert_eq!(first_automatic(&only(&["[Server thread/WARN]: **** FAILED TO BIND TO PORT!"])), FixAction::ChangePort);
    assert_eq!(first_automatic(&only(&["[Server thread/INFO]: You need to agree to the EULA in order to run the server."])), FixAction::Relaunch);
    let download = only(&["[mc-image-helper] 12:00:01.123 ERROR : Failed to download https://cdn.modrinth.com/data/x.jar: Connection reset"]);
    assert_eq!(download.id, "download_failed");
    assert_eq!(first_automatic(&download), FixAction::Relaunch);
}

#[test]
fn a_client_only_mod_named_by_its_mixin_is_made_client_only() {
    let found = only(&[
        "[main/ERROR]: Mixin [betterpingdisplay.mixins.json:PlayerListHudMixin] from mod better-ping-display failed",
        "java.lang.RuntimeException: Cannot load class net.minecraft.client.gui.hud.PlayerListHud in environment type SERVER",
    ]);
    assert_eq!(found.id, "client_only_mod");
    assert_eq!(first_automatic(&found), FixAction::MakeClientOnly { project_id: "id-better-ping-display".into(), title: "Better Ping Display".into() });
}

#[test]
fn a_forge_invalid_dist_crash_names_the_jar() {
    let found = only(&[
        "java.lang.RuntimeException: Attempted to load class net/minecraft/client/renderer/RenderType for invalid dist DEDICATED_SERVER",
        "\tMod File: /data/mods/iris-fabric-1.8.1+mc1.21.1.jar",
    ]);
    assert_eq!(found.id, "client_only_mod");
    assert!(matches!(first_automatic(&found), FixAction::MakeClientOnly { project_id, .. } if project_id == "id-iris"));
}

#[test]
fn fabric_missing_dependencies_are_added() {
    let found = only(&[
        "[main/ERROR]: Incompatible mods found!",
        "\t - Mod 'Waystones' (waystones) 21.1.5 requires any version of fabric-api, which is missing!",
        "\t - Install fabric-api, any version.",
    ]);
    assert_eq!(found.id, "missing_dependency");
    assert_eq!(found.fixes.len(), 1, "the requirement and its install hint name one mod");
    assert_eq!(first_automatic(&found), FixAction::AddMod { mod_id: "fabric-api".into() });
}

#[test]
fn an_old_fabric_loader_is_updated() {
    let found = only(&[
        "\t - Mod 'Sodium' (sodium) 0.6.0 requires version 0.16.0 or later of fabricloader, but only the wrong version is present: 0.15.11!",
        "\t - Replace mod 'Fabric Loader' (fabricloader) 0.15.11 with version 0.16.0 or later.",
    ]);
    assert_eq!(found.id, "wrong_dependency_version");
    assert_eq!(first_automatic(&found), FixAction::UpdateLoader);
}

#[test]
fn a_fabric_mod_needing_a_newer_library_updates_the_library() {
    let found = only(&["\t - Mod 'Waystones' (waystones) 21.1.5 requires version 21.0.25 or later of balm, but only the wrong version is present: 21.0.20!"]);
    assert_eq!(first_automatic(&found), FixAction::UpdateMod { project_id: "id-balm".into(), title: "Balm".into() });
}

#[test]
fn forge_dependency_lines_add_or_update() {
    let found = only(&[
        "[main/ERROR] [ne.mi.fm.lo.ModSorter/LOADING]: Missing or unsupported mandatory dependencies:",
        "\tMod ID: 'create', Requested by: 'createaddition', Expected range: '[6.0.8,6.1)', Actual version: '6.0.4'",
        "\tMod ID: 'kotlinforforge', Requested by: 'createaddition', Expected range: '[5.0,)', Actual version: '[MISSING]'",
    ]);
    assert_eq!(found.id, "forge_dependency");
    let actions: Vec<FixAction> = found.fixes.iter().map(|fix| fix.action.clone()).collect();
    assert!(actions.contains(&FixAction::UpdateMod { project_id: "id-create".into(), title: "Create".into() }));
    assert!(actions.contains(&FixAction::AddMod { mod_id: "kotlinforforge".into() }));
}

#[test]
fn incompatible_mods_are_never_removed_automatically() {
    let found = only(&[
        "\t - Mod 'Iris Shaders' (iris) 1.8.1 is incompatible with any version of mod 'waystones'",
        "\t - Remove mod 'Waystones' (waystones).",
    ]);
    let incompatible = run(&["\t - Remove mod 'Waystones' (waystones)."], "3G", "java21", None);
    assert_eq!(incompatible[0].id, "incompatible_mods");
    assert!(found.fixes.iter().all(|fix| !fix.automatic), "choosing which mod goes is the person's call");
}

#[test]
fn duplicate_jars_outside_the_pack_are_deleted() {
    let found = only(&[
        "[main/ERROR]: Found duplicate mods:",
        "\tMod ID: 'balm' from mod files: balm-fabric-1.21.1-21.0.20.jar, balm-fabric-1.21.1-21.0.19.jar",
    ]);
    assert_eq!(found.id, "duplicate_mods");
    assert_eq!(first_automatic(&found), FixAction::RemoveStrayFile { file: "balm-fabric-1.21.1-21.0.19.jar".into() });
}

#[test]
fn mixin_failures_update_first_and_offer_removal() {
    let found = only(&["org.spongepowered.asm.mixin.transformer.throwables.MixinTransformerError: Mixin [create.mixins.json:SomeMixin] from mod create failed"]);
    assert_eq!(found.id, "mixin_failure");
    assert_eq!(first_automatic(&found), FixAction::UpdateMod { project_id: "id-create".into(), title: "Create".into() });
    assert!(found.fixes.iter().any(|fix| matches!(fix.action, FixAction::RemoveMod { .. }) && !fix.automatic));
}

#[test]
fn the_watchdog_is_turned_off_on_a_hang() {
    let found = only(&["[Server Watchdog/ERROR]: A single server tick took 60.00 seconds (should be max 0.05)"]);
    assert_eq!(first_automatic(&found), FixAction::SetProperty { key: "max-tick-time".into(), value: "-1".into() });
}

#[test]
fn an_unreadable_world_is_only_ever_restored_by_hand() {
    let found = only(&["[Server thread/ERROR]: Failed to load level"]);
    assert!(found.fixes.iter().all(|fix| !fix.automatic));
}

#[test]
fn a_crash_report_suspect_is_updated() {
    let found = only(&["Suspected Mods: ", "\tWaystones (waystones), Version: 21.1.5", "\t\tIssue tracker URL: https://github.com/TwelveIterationMods/Waystones/issues"]);
    assert_eq!(found.id, "crash_suspect");
    assert_eq!(first_automatic(&found), FixAction::UpdateMod { project_id: "id-waystones".into(), title: "Waystones".into() });
}

#[test]
fn lag_is_a_warning_with_manual_tips() {
    let line = "[Server thread/WARN]: Can't keep up! Is the server overloaded? Running 2500ms or 50 ticks behind";
    let found = run(&[line, line, line], "3G", "java21", None);
    assert_eq!(found[0].severity, Severity::Warning);
    assert!(found[0].fixes.iter().all(|fix| !fix.automatic));
    assert!(run(&[line], "3G", "java21", None).is_empty(), "one hiccup is not lag");
}

#[test]
fn a_tried_fix_is_skipped_for_the_next_one() {
    let found = run(&["java.lang.OutOfMemoryError: Java heap space", "[Server Watchdog/ERROR]: A single server tick took 60.00 seconds"], "3G", "java21", None);
    let first = next_automatic_fix(&found, &[]).unwrap().1.action.clone();
    let second = next_automatic_fix(&found, &[first.key()]).unwrap().1.action.clone();
    assert_ne!(first, second);
}

#[test]
fn mods_are_found_by_id_slug_title_or_jar() {
    let lockfile = pack();
    assert_eq!(find_mod(Some(&lockfile), "balm-fabric").unwrap().slug, "balm");
    assert_eq!(find_mod(Some(&lockfile), "betterpingdisplay").unwrap().slug, "better-ping-display");
    assert_eq!(find_mod(Some(&lockfile), "Iris Shaders").unwrap().slug, "iris");
    assert!(find_mod(Some(&lockfile), "xy").is_none());
}

#[test]
fn a_skipped_optional_mixin_is_a_warning_and_a_crashing_one_stays_fatal() {
    // the Aged r3 server ran fine with this line in its log
    let skipped = "[10:36:48] [main/WARN]: Mixin apply for mod necronomicon failed necronomicon-common.mixins.json:item.AnimatedItemNameMixin from mod necronomicon -> net.minecraft.class_1799: org.spongepowered.asm.mixin.injection.throwables.InvalidInjectionException Critical injection failure";
    let found = run(&[skipped], "3G", "java17", None);
    assert_eq!(found[0].id, "mixin_skipped");
    assert_eq!(found[0].severity, Severity::Warning);
    assert!(found[0].fixes.iter().all(|fix| !fix.automatic));
    // the Aged client crash: mixin aborted while loading a class
    let crashed = ["Caused by: java.lang.RuntimeException: Mixin transformation of xaero.map.gui.GuiMap failed", "Caused by: org.spongepowered.asm.mixin.transformer.throwables.MixinTransformerError: An unexpected critical error was encountered"];
    let found = run(&crashed, "3G", "java17", None);
    assert_eq!(found[0].id, "mixin_failure");
    assert_eq!(found[0].severity, Severity::Fatal);
}
