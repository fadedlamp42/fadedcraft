//! crashes that name the mod whose code was running, in the two places a
//! fabric or quilt log says so outright. neither had a rule until 12-15, so
//! Aged r46 (Small Ships threw while starting) was diagnosed only as an
//! unrelated optional patch that had been skipped, its trial boot tested
//! another build of the wrong mod, and r45 to r49 (a crash inside a
//! BadOptimizations patch) had no diagnosis at all.
//!
//! both offer the gentle fix first and never apply anything by themselves:
//! whether a mod someone chose stays is their call, and on a broken boot
//! `trials` proves the options (other builds, then the pack without it).

use std::sync::LazyLock;

use regex::Regex;

use crate::crash_reading::patch_frame_mod;
use crate::diagnose::*;
use crate::diagnose_rules::diagnosis;

static ENTRYPOINT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"Could not execute entrypoint stage '[^']+' due to errors, provided by '([a-z0-9_\-]+)'").expect("entrypoint pattern"));

fn gentle_fixes(entry: &crate::model::PackMod) -> Vec<Fix> {
    vec![
        fix(format!("Update {}", entry.title), FixAction::UpdateMod { project_id: entry.project_id.clone(), title: entry.title.clone() }, false),
        fix(format!("Remove {}", entry.title), FixAction::RemoveMod { project_id: entry.project_id.clone(), title: entry.title.clone() }, false),
    ]
}

/// "Could not execute entrypoint stage 'main' due to errors, provided by 'smallships'": a mod threw while the game was starting it
pub fn mod_crashed_starting(lines: &[String], context: &Context) -> Option<Diagnosis> {
    let at = lines.iter().position(|line| ENTRYPOINT.is_match(line))?;
    let id = ENTRYPOINT.captures(&lines[at])?.get(1)?.as_str().to_string();
    let entry = find_mod(context.lockfile, &id);
    let name = entry.map(|entry| entry.title.clone()).unwrap_or_else(|| id.clone());
    // the reason is the first "Caused by" under it
    let mut evidence = vec![lines[at].clone()];
    evidence.extend(lines[at..].iter().find(|line| line.trim_start().starts_with("Caused by:")).cloned());
    diagnosis(
        "mod_crashed_starting",
        "A mod crashed while starting up",
        format!(
            "{name} threw an error while the game was starting it, and the game stops when that happens. The line under it says why. \
             Another build of {name} is the gentle fix: the one the pack ran before, when it worked then. \
             When the same revision fails one boot and passes the next, the mod's startup depends on timing, and another build is still the fix."
        ),
        evidence,
        entry.map(gentle_fixes).unwrap_or_default(),
    )
}

/// a crash whose first frames run a mod's patch to Minecraft: `class_742.handler$bge000$badoptimizations$onGetFovModifier`
pub fn crashed_in_a_mods_patch(lines: &[String], context: &Context) -> Option<Diagnosis> {
    let frames: Vec<&String> = lines.iter().filter(|line| line.trim_start().starts_with("at ")).take(3).collect();
    let frame = frames.into_iter().find(|line| patch_frame_mod(line).is_some())?;
    let id = patch_frame_mod(frame)?.to_string();
    let entry = find_mod(context.lockfile, &id);
    let name = entry.map(|entry| entry.title.clone()).unwrap_or_else(|| id.clone());
    let mut evidence: Vec<String> = lines.iter().find(|line| line.contains("Exception") || line.contains("Error:")).cloned().into_iter().collect();
    evidence.push(frame.clone());
    diagnosis(
        "crashed_in_a_mods_patch",
        "The game crashed inside a change a mod makes to Minecraft",
        format!(
            "Mods work by patching Minecraft's own code. The game crashed while running one of {name}'s patches, so the crash looks like Minecraft's own but the code is {name}'s. \
             Another build of {name} is the gentle fix: the one the pack ran when players could last join."
        ),
        evidence,
        entry.map(gentle_fixes).unwrap_or_default(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Loader, Lockfile, PackMod, SideSupport};

    fn pack(mods: &[(&str, &str)]) -> Lockfile {
        let entry = |(slug, title): &(&str, &str)| PackMod {
            project_id: format!("id-{slug}"),
            slug: slug.to_string(),
            title: title.to_string(),
            icon_url: None,
            version_id: "v".into(),
            version_number: "1".into(),
            file_name: format!("{slug}.jar"),
            url: String::new(),
            sha1: String::new(),
            sha512: String::new(),
            size: 0,
            client_side: SideSupport::Required,
            server_side: SideSupport::Required,
            required_by: None,
        };
        Lockfile { game_version: "1.20.1".into(), loader: Loader::Fabric, loader_version: None, mods: mods.iter().map(entry).collect(), extra_files: vec![] }
    }

    fn context(lockfile: &Lockfile) -> Context<'_> {
        Context { lockfile: Some(lockfile), memory: "6G", image_tag: "java21", default_image_tag: "java17", exit_code: None, stopping: false }
    }

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    #[test]
    fn a_mod_that_throws_while_starting_is_named_with_its_cause() {
        // Aged r46, 12-15, as the server printed it
        let log = lines("[18:01:55] [main/WARN]: Mixin apply for mod necronomicon failed necronomicon-common.mixins.json:item.AnimatedItemNameMixin from mod necronomicon -> net.minecraft.class_1799\n[18:02:10] [main/ERROR]: Failed to start the minecraft server\njava.lang.RuntimeException: Could not execute entrypoint stage 'main' due to errors, provided by 'smallships' at 'com.talhanation.smallships.fabric.SmallshipsModFabric'!\n\tat net.fabricmc.loader.impl.FabricLoaderImpl.lambda$invokeEntrypoints$0(FabricLoaderImpl.java:418) ~[fabric-loader-0.20.1.jar:?]\nCaused by: java.lang.NullPointerException: Cannot invoke \"java.lang.Number.intValue()\" because the return value of \"com.electronwill.nightconfig.core.UnmodifiableConfig.get(String)\" is null");
        let lockfile = pack(&[("small-ships", "Small Ships"), ("necronomicon", "Necronomicon API")]);
        let found = mod_crashed_starting(&log, &context(&lockfile)).unwrap();
        assert!(found.explanation.starts_with("Small Ships threw an error"));
        assert!(found.evidence[1].contains("UnmodifiableConfig.get(String)"));
        assert_eq!(found.fixes.iter().map(|fix| fix.label.as_str()).collect::<Vec<_>>(), vec!["Update Small Ships", "Remove Small Ships"]);
        assert!(found.fixes.iter().all(|fix| !fix.automatic), "a mod someone chose is never changed without them");
        // in the whole rule set it comes before the skipped optional patch, so trials test Small Ships first
        let all = diagnose(&log, &context(&lockfile));
        let position = |id: &str| all.iter().position(|diagnosis| diagnosis.id == id).unwrap();
        assert!(position("mod_crashed_starting") < position("mixin_skipped"));
        assert_eq!(crate::trials::removal_suspects(&all)[0].1, "Small Ships");
    }

    #[test]
    fn a_crash_in_a_mods_patch_is_named_and_minecrafts_own_crashes_are_not() {
        // Aged r49, 12-15, as the client wrote it
        let report = lines("---- Minecraft Crash Report ----\nDescription: Unexpected error\njava.lang.NullPointerException: Cannot invoke \"net.minecraft.class_315.method_42454()\" because \"net.minecraft.class_742.bo$options\" is null\n\tat knot//net.minecraft.class_742.handler$bge000$badoptimizations$onGetFovModifier(class_742.java:5521)\n\tat knot//net.minecraft.class_742.method_3118(class_742.java)\n\tat knot//net.minecraft.class_757.method_3199(class_757.java:709)");
        let lockfile = pack(&[("badoptimizations", "BadOptimizations"), ("naturalist", "Naturalist")]);
        let found = crashed_in_a_mods_patch(&report, &context(&lockfile)).unwrap();
        assert!(found.explanation.contains("one of BadOptimizations's patches"));
        assert!(found.evidence[1].contains("handler$bge000$badoptimizations$onGetFovModifier"));
        assert_eq!(found.fixes[1].label, "Remove BadOptimizations");
        let vanilla = lines("java.lang.NullPointerException: something\n\tat knot//net.minecraft.class_757.method_3199(class_757.java:709)\n\tat knot//net.minecraft.class_310.method_1523(class_310.java:1181)");
        assert!(crashed_in_a_mods_patch(&vanilla, &context(&lockfile)).is_none());
    }
}
