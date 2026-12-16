//! reading a crash for the part a person (or Fade) can act on: where it
//! died, why, and which mod's code was running.
//!
//! a crash report is mostly frames that name no culprit: the JDK's, the
//! loader's, Minecraft's own. dropping them is right, with one exception that
//! cost an evening (Aged r44 to r49, 12-15): a mod that patches Minecraft
//! (a mixin) runs INSIDE a Minecraft class, in a method the loader names
//! after the mod, so the frame that names the culprit looks like a Minecraft
//! frame:
//!
//!   at knot//net.minecraft.class_742.handler$bge000$badoptimizations$onGetFovModifier(class_742.java:5521)
//!
//! those patch frames are kept, and the mod id inside them is read out.

use std::sync::LazyLock;

use regex::Regex;

use crate::model::Lockfile;

/// a method the loader wrote into a Minecraft class for a mod's patch: `handler$bge000$<mod id>$<name>`
/// (also redirect$, modify$, wrapOperation$ ...), or a patch's lambda: `md6a1f3c$<mod id>$lambda$...`
static PATCH_FRAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[.$](?:[A-Za-z]+\$[a-z0-9]{3}\d{3}|md[0-9a-f]{6})\$([a-z0-9_\-]+)\$").expect("patch frame pattern"));

/// "Mod 'SeasonHud' (seasonhud)" and "mod 'Fabric Seasons' (seasons)": the title and the id, either of which the pack may know
static QUOTED_MOD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[Mm]od '([^']+)' \(([a-z0-9_\-]+)\)").expect("quoted mod pattern"));
/// the loader's "provided by 'smallships'" on a mod that threw while starting
static PROVIDED_BY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"provided by '([a-z0-9_\-]+)'").expect("provided-by pattern"));

/// the mod id in a stack frame that runs a mod's patch to a Minecraft class
pub fn patch_frame_mod(line: &str) -> Option<&str> {
    let frame = line.trim_start().strip_prefix("at ")?;
    PATCH_FRAME.captures(frame).and_then(|captures| captures.get(1)).map(|id| id.as_str())
}

/// a frame from the JDK, the loader or Minecraft itself that names no mod
fn names_nobody(line: &str) -> bool {
    let frame = line.trim_start();
    let internal = ["at java.", "at jdk.", "at net.fabricmc.loader", "at knot//net.minecraft", "at net.minecraft", "at org.quiltmc.loader", "at org.spongepowered.asm"].iter().any(|prefix| frame.starts_with(prefix));
    (internal && patch_frame_mod(line).is_none()) || frame.starts_with("...")
}

/// the part of a client failure worth showing. for a crash report: its
/// description and every exception with its "Caused by" chain, keeping frames
/// from mods and from mods' patches. anything else: its last lines.
pub fn crash_excerpt(lines: &[String]) -> Vec<String> {
    let is_report = lines.first().is_some_and(|line| line.contains("Minecraft Crash Report"));
    if !is_report {
        return lines.iter().rev().take(30).rev().cloned().collect();
    }
    lines.iter().take_while(|line| !line.starts_with("A detailed walkthrough")).filter(|line| !line.trim().is_empty() && !names_nobody(line)).take(40).cloned().collect()
}

/// from a server's error lines, the part that stopped the boot: from the first line that is fatal by
/// itself (`monitor::FATAL_PATTERNS`) on, without frames that name nobody. the warnings a loader prints
/// before it ("recommends any version of...", "Error loading class...") are what a person pastes and
/// what names innocent mods; they are left out.
pub fn what_stopped_it(lines: &[String]) -> Vec<String> {
    let start = lines
        .iter()
        .position(|line| crate::monitor::is_fatal_line(line))
        .or_else(|| lines.iter().position(|line| line.contains("Caused by:") || line.contains("Exception")))
        .unwrap_or_else(|| lines.len().saturating_sub(30));
    lines[start..].iter().filter(|line| !line.trim().is_empty() && !names_nobody(line)).take(40).cloned().collect()
}

/// the mods a failure names, as the pack calls them ("Small Ships"). a line whose names the pack knows
/// none of keeps the ids the log used ("somelib (the id in the log)"), so a culprit is never dropped
/// for being a library the pack does not list
pub fn mods_named(lines: &[String], lockfile: Option<&Lockfile>) -> Vec<String> {
    let mut named: Vec<String> = Vec::new();
    let mut add = |name: String| {
        if !named.contains(&name) {
            named.push(name);
        }
    };
    for line in lines {
        let mut tokens = crate::diagnose_rules::mod_tokens(line);
        tokens.extend(patch_frame_mod(line).map(String::from));
        tokens.extend(PROVIDED_BY.captures_iter(line).map(|captures| captures[1].to_string()));
        tokens.extend(QUOTED_MOD.captures_iter(line).flat_map(|captures| [captures[1].to_string(), captures[2].to_string()]));
        let known: Vec<String> = tokens.iter().filter_map(|token| crate::diagnose::find_mod(lockfile, token)).map(|entry| entry.title.clone()).collect();
        if known.is_empty() {
            tokens.iter().filter(|token| token.chars().all(|character| character.is_ascii_lowercase() || character.is_ascii_digit() || "_-".contains(character))).for_each(|token| add(format!("{token} (the id in the log)")));
        }
        known.into_iter().for_each(&mut add);
    }
    named
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Loader, PackMod, SideSupport};

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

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

    /// Aged r49's client crash, as the client wrote it (12-15)
    const AGED_R49: &str = "---- Minecraft Crash Report ----\n// Would you like a cupcake?\n\nTime: 2026-12-16 01:08:55\nDescription: Unexpected error\n\njava.lang.NullPointerException: Cannot invoke \"net.minecraft.class_315.method_42454()\" because \"net.minecraft.class_742.bo$options\" is null\n\tat knot//net.minecraft.class_742.handler$bge000$badoptimizations$onGetFovModifier(class_742.java:5521)\n\tat knot//net.minecraft.class_742.method_3118(class_742.java)\n\tat knot//net.minecraft.class_757.method_3199(class_757.java:709)\n\tat knot//net.minecraft.client.main.Main.main(Main.java:250)\n\tat net.fabricmc.loader.impl.game.minecraft.MinecraftGameProvider.launch(MinecraftGameProvider.java:517)\n\n\nA detailed walkthrough of the error, its code path and all known details is as follows:\n-- Head --\nThread: Render thread";

    #[test]
    fn a_crash_inside_a_mods_patch_keeps_the_frame_that_names_the_mod() {
        let kept = crash_excerpt(&lines(AGED_R49));
        assert!(kept.iter().any(|line| line.contains("handler$bge000$badoptimizations$onGetFovModifier")), "{kept:?}");
        assert!(!kept.iter().any(|line| line.contains("method_3118") || line.contains("MinecraftGameProvider") || line.contains("-- Head --")));
        let pack = pack(&[("badoptimizations", "BadOptimizations"), ("naturalist", "Naturalist")]);
        assert_eq!(mods_named(&kept, Some(&pack)), vec!["BadOptimizations"]);
    }

    #[test]
    fn patch_frames_are_told_from_minecrafts_own() {
        assert_eq!(patch_frame_mod("\tat knot//net.minecraft.class_742.handler$bge000$badoptimizations$onGetFovModifier(class_742.java:5521)"), Some("badoptimizations"));
        assert_eq!(patch_frame_mod("\tat net.minecraft.class_1799.redirect$zcm000$owo-lib$hookTooltip(class_1799.java)"), Some("owo-lib"));
        assert_eq!(patch_frame_mod("\tat knot//net.minecraft.class_310.md6a1f3c$lithium$lambda$tick$0(class_310.java)"), Some("lithium"));
        assert_eq!(patch_frame_mod("\tat knot//net.minecraft.class_742.method_3118(class_742.java)"), None);
        assert_eq!(patch_frame_mod("\tat knot//net.minecraft.class_310.lambda$new$5(class_310.java)"), None);
        assert_eq!(patch_frame_mod("[18:01:55] [main/WARN]: Mixin apply for mod necronomicon failed [handler$ebp000$necronomicon$getName(...)]"), None, "only stack frames count");
    }

    #[test]
    fn a_crash_excerpt_keeps_the_cause_and_the_mods_not_the_jdk() {
        let report = "---- Minecraft Crash Report ----\nDescription: Initializing game\njava.lang.RuntimeException: Could not execute entrypoint stage 'client' due to errors, provided by 'particular'\n\tat net.fabricmc.loader.impl.FabricLoaderImpl.lambda$invokeEntrypoints$0(FabricLoaderImpl.java:413)\nCaused by: java.lang.UnsatisfiedLinkError: Can't load library: /usr/lib/jvm/java-17-openjdk-amd64/lib/libawt_xawt.so\n\tat java.base/java.lang.ClassLoader.loadLibrary(ClassLoader.java:2398)\n\tat knot//com.chailotl.particular.Main.<clinit>(Main.java:50)\n\t... 6 more\nA detailed walkthrough of the error, its code path and all known details is as follows:\n-- Head --";
        let kept = crash_excerpt(&lines(report));
        assert!(kept.iter().any(|line| line.contains("provided by 'particular'")));
        assert!(kept.iter().any(|line| line.contains("Can't load library")));
        assert!(kept.iter().any(|line| line.contains("com.chailotl.particular.Main")));
        assert!(!kept.iter().any(|line| line.contains("java.base/") || line.contains("FabricLoaderImpl") || line.contains("-- Head --")));
    }

    /// Aged r46's server error lines (12-15): what she pasted was the top of this, cut at 2,000 characters before the fatal line
    const AGED_R46: &str = " - Mod 'Extended Drawers' (extended_drawers) 2.1.1+mc.1.20.1 recommends any version of patchouli, which is missing!\n - Mod 'Forgotten Graves' (forgottengraves) 3.2.25+1.20.1 recommends any version of modmenu, which is missing!\n[18:01:51] [main/WARN]: Error loading class: net/minecraft/class_881 (java.lang.ClassNotFoundException: net/minecraft/class_881)\n[18:01:55] [main/WARN]: Mixin apply for mod necronomicon failed necronomicon-common.mixins.json:item.AnimatedItemNameMixin from mod necronomicon -> net.minecraft.class_1799: org.spongepowered.asm.mixin.injection.throwables.InvalidInjectionException Critical injection failure\n[18:02:06] [main/ERROR]: No data fixer registered for mca:tombstone\n[18:02:10] [main/ERROR]: Failed to start the minecraft server\njava.lang.RuntimeException: Could not execute entrypoint stage 'main' due to errors, provided by 'smallships' at 'com.talhanation.smallships.fabric.SmallshipsModFabric'!\n\tat net.fabricmc.loader.impl.FabricLoaderImpl.lambda$invokeEntrypoints$0(FabricLoaderImpl.java:418) ~[fabric-loader-0.20.1.jar:?]\n\tat net.minecraft.server.Main.main(Main.java:112) ~[server-intermediary.jar:?]\nCaused by: java.lang.NullPointerException: Cannot invoke \"java.lang.Number.intValue()\" because the return value of \"com.electronwill.nightconfig.core.UnmodifiableConfig.get(String)\" is null";

    #[test]
    fn a_broken_boot_is_read_from_its_fatal_line_not_from_the_warnings_above_it() {
        let stopped = what_stopped_it(&lines(AGED_R46));
        assert!(stopped[0].contains("Failed to start the minecraft server"), "{stopped:?}");
        assert!(stopped.iter().any(|line| line.contains("provided by 'smallships'")));
        assert!(stopped.iter().any(|line| line.contains("UnmodifiableConfig.get(String)")));
        assert!(!stopped.iter().any(|line| line.contains("recommends") || line.contains("necronomicon") || line.contains("FabricLoaderImpl")));
        let pack = pack(&[("small-ships", "Small Ships"), ("necronomicon", "Necronomicon API"), ("extended-drawers", "Extended Drawers")]);
        assert_eq!(mods_named(&stopped, Some(&pack)), vec!["Small Ships"], "the mod that crashed, not the ones the warnings mention");
    }

    #[test]
    fn a_mod_the_pack_does_not_list_by_that_name_keeps_the_logs_id() {
        let refused = lines("[22:36:15] [main/ERROR]: Incompatible mods found!\n\t - Mod 'SeasonHud' (seasonhud) 2.0.12 is incompatible with any version before 2.4.2-BETA of mod 'Fabric Seasons' (seasons), yet a conflicting version is present: 2.3+1.20!");
        let pack = pack(&[("seasonhud", "SeasonHud-Fabric"), ("fabric-seasons", "Fabric Seasons")]);
        let named = mods_named(&what_stopped_it(&refused), Some(&pack));
        assert_eq!(named, vec!["SeasonHud-Fabric", "Fabric Seasons"], "{named:?}");
    }
}
