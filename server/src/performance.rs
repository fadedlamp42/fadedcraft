//! why a server lags or rubberbands, measured without touching the game.
//!
//! born on Aged (12-05): players rubberbanded. memory was the obvious guess and
//! wrong (4 of 6 GB used, no full garbage collections). the game thread was
//! stalling 6 to 23 seconds while Distant Horizons generated far terrain and
//! chunks were written synchronously to a spinning-disk RAID. this gathers the
//! same evidence and turns it into findings with suggested changes:
//!
//! - stalls: "Can't keep up! ... Running Nms behind" from the log, with what
//!   ran just before each (Distant Horizons generation, players moving too quickly)
//! - the jvm's heap and garbage collection, read passively from its
//!   performance file (`/tmp/hsperfdata_*`, copied out; nothing attaches)
//! - cpu and memory of the container, the disk under the world (spinning or
//!   not) and the machine's io pressure
//! - the settings that matter: view and simulation distance, sync-chunk-writes,
//!   Distant Horizons' server-side generation

use std::collections::HashMap;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;

/// garbage collection and heap, from the jvm's performance counters
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Gc {
    pub uptime_minutes: f64,
    pub young_pauses: i64,
    pub young_seconds: f64,
    pub full_pauses: i64,
    pub full_seconds: f64,
    pub heap_used_gib: f64,
    pub heap_max_gib: f64,
}

/// decode a hotspot performance file (the format jstat reads) into the counters that matter
pub fn parse_hsperf(bytes: &[u8]) -> Option<Gc> {
    if bytes.len() < 32 {
        return None;
    }
    let big = bytes[4] == 0;
    let int = |at: usize| -> Option<i32> {
        let raw: [u8; 4] = bytes.get(at..at + 4)?.try_into().ok()?;
        Some(if big { i32::from_be_bytes(raw) } else { i32::from_le_bytes(raw) })
    };
    let long = |at: usize| -> Option<i64> {
        let raw: [u8; 8] = bytes.get(at..at + 8)?.try_into().ok()?;
        Some(if big { i64::from_be_bytes(raw) } else { i64::from_le_bytes(raw) })
    };
    let mut entry = int(24)? as usize;
    let count = int(28)?;
    let mut longs: HashMap<String, i64> = HashMap::new();
    let mut names: HashMap<String, String> = HashMap::new();
    for _ in 0..count {
        let length = int(entry)? as usize;
        let name_at = entry + int(entry + 4)? as usize;
        let vector = int(entry + 8)?;
        let kind = *bytes.get(entry + 12)?;
        let data_at = entry + int(entry + 16)? as usize;
        let name_end = bytes[name_at..].iter().position(|byte| *byte == 0)? + name_at;
        let name = String::from_utf8_lossy(&bytes[name_at..name_end]).into_owned();
        if vector == 0 && kind == b'J' {
            longs.insert(name, long(data_at)?);
        } else if kind == b'B' {
            let text = bytes.get(data_at..data_at + vector.max(0) as usize)?;
            let end = text.iter().position(|byte| *byte == 0).unwrap_or(text.len());
            names.insert(name, String::from_utf8_lossy(&text[..end]).into_owned());
        }
        if length == 0 {
            return None;
        }
        entry += length;
    }
    let hz = *longs.get("sun.os.hrt.frequency")? as f64;
    let mut gc = Gc { uptime_minutes: (*longs.get("sun.os.hrt.ticks")? as f64 / hz / 60.0).round(), ..Default::default() };
    for index in 0..4 {
        let key = format!("sun.gc.collector.{index}");
        let (Some(invocations), Some(time)) = (longs.get(&format!("{key}.invocations")), longs.get(&format!("{key}.time"))) else { continue };
        let name = names.get(&format!("{key}.name")).map(|name| name.to_lowercase()).unwrap_or_default();
        if name.contains("full") || name.contains("old") || name.contains("marksweep") {
            gc.full_pauses += invocations;
            gc.full_seconds += *time as f64 / hz;
        } else if name.contains("young") || name.contains("scavenge") || name.contains("copy") || index == 0 {
            gc.young_pauses += invocations;
            gc.young_seconds += *time as f64 / hz;
        }
    }
    let gib = |bytes: i64| (bytes as f64 / (1u64 << 30) as f64 * 100.0).round() / 100.0;
    gc.heap_used_gib = gib(longs.iter().filter(|(key, _)| key.starts_with("sun.gc.generation.") && key.contains(".space.") && key.ends_with(".used")).map(|(_, value)| value).sum());
    gc.heap_max_gib = gib((0..2).filter_map(|generation| longs.get(&format!("sun.gc.generation.{generation}.maxCapacity"))).copied().max().unwrap_or(0));
    Some(gc)
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Stall {
    pub at: String,
    pub milliseconds: u64,
    /// Distant Horizons generation logged in the few minutes before it
    pub distant_horizons_busy: bool,
    /// players the server saw "moving too quickly" at that moment: the rubberband
    pub rubberbanded: Vec<String>,
}

/// every "Can't keep up" in a log, with what happened around it
pub fn stalls(lines: &[String]) -> Vec<Stall> {
    static BEHIND: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\[(\d\d:\d\d:\d\d)\].*Can't keep up!.*Running (\d+)ms").expect("static regex"));
    static TOO_QUICKLY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\[(\d\d:\d\d:\d\d)\].*\]: (\S+) moved (?:too quickly|wrongly)").expect("static regex"));
    let seconds = |time: &str| time.split(':').filter_map(|part| part.parse::<i64>().ok()).fold(0, |total, part| total * 60 + part);
    let distant_horizons: Vec<i64> = lines.iter().filter(|line| line.contains("[DH-")).filter_map(|line| line.get(1..9).map(seconds)).collect();
    let quick: Vec<(i64, String)> = lines.iter().filter_map(|line| TOO_QUICKLY.captures(line).map(|captures| (seconds(&captures[1]), captures[2].to_string()))).collect();
    lines
        .iter()
        .filter_map(|line| {
            let captures = BEHIND.captures(line)?;
            let at = seconds(&captures[1]);
            Some(Stall {
                at: captures[1].to_string(),
                milliseconds: captures[2].parse().ok()?,
                distant_horizons_busy: distant_horizons.iter().any(|time| (0..=300).contains(&(at - time))),
                rubberbanded: quick.iter().filter(|(time, _)| (at - 5..=at + 5).contains(time)).map(|(_, name)| name.clone()).collect(),
            })
        })
        .collect()
}

/// the disk holding `path`: true when it spins (a hard drive or a RAID of them)
pub fn spinning_disk(path: &Path) -> Option<bool> {
    use std::os::unix::fs::MetadataExt;
    let device = std::fs::metadata(path).ok()?.dev();
    let (major, minor) = (((device >> 8) & 0xfff) as u32 | ((device >> 32) & !0xfff) as u32, ((device & 0xff) | ((device >> 12) & !0xff)) as u32);
    let base = format!("/sys/dev/block/{major}:{minor}");
    // a partition keeps its queue on the parent disk
    ["queue/rotational", "../queue/rotational"].iter().find_map(|relative| std::fs::read_to_string(format!("{base}/{relative}")).ok()).map(|text| text.trim() == "1")
}

/// the machine's io pressure: percent of the last minute every task was stalled on the disk
pub fn io_pressure() -> Option<f64> {
    let text = std::fs::read_to_string("/proc/pressure/io").ok()?;
    let full = text.lines().find(|line| line.starts_with("full"))?;
    full.split_whitespace().find_map(|field| field.strip_prefix("avg60=")).and_then(|value| value.parse().ok())
}

/// a change worth suggesting, with the file and key it lives in
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Suggestion {
    pub file: String,
    pub key: String,
    pub now: String,
    pub suggested: String,
    pub why: String,
}

/// what the evidence says, and what to change
#[derive(Clone, Debug, Default, Serialize)]
pub struct Findings {
    pub findings: Vec<String>,
    pub suggestions: Vec<Suggestion>,
}

/// a numeric setting's value, from "key = 4096" or "\"key\": 4096"
fn number_of(text: &str, key: &str) -> Option<f64> {
    text.lines().find_map(|line| {
        let trimmed = line.trim().trim_start_matches('"');
        let rest = trimmed.strip_prefix(key)?.trim_start_matches('"').trim_start();
        let value = rest.strip_prefix('=').or_else(|| rest.strip_prefix(':'))?.trim().trim_matches(|c| c == '"' || c == ',');
        value.parse().ok()
    })
}

pub struct Evidence<'a> {
    pub stalls: &'a [Stall],
    pub gc: Option<&'a Gc>,
    pub spinning_disk: Option<bool>,
    pub io_pressure: Option<f64>,
    pub properties: &'a HashMap<String, String>,
    /// config/DistantHorizons.toml, when the pack has Distant Horizons
    pub distant_horizons: Option<&'a str>,
}

/// turn the evidence into findings and suggestions, most likely cause first
pub fn judge(evidence: &Evidence) -> Findings {
    let mut out = Findings::default();
    let worst = evidence.stalls.iter().map(|stall| stall.milliseconds).max().unwrap_or(0);
    if evidence.stalls.is_empty() {
        out.findings.push("No stalls in the log: the server has kept up. Rubberbanding without stalls points at the network (or one player's connection), not the server.".into());
    } else {
        let rubber: Vec<&String> = evidence.stalls.iter().flat_map(|stall| &stall.rubberbanded).collect();
        out.findings.push(format!(
            "The game thread stalled {} times, the worst for {:.0} s{}. Every stall freezes the world for everyone, which players feel as rubberbanding.",
            evidence.stalls.len(),
            worst as f64 / 1000.0,
            if rubber.is_empty() { String::new() } else { format!(", and the server saw {} moving too quickly at those moments", rubber.iter().map(|name| name.as_str()).collect::<std::collections::BTreeSet<_>>().into_iter().collect::<Vec<_>>().join(" and ")) }
        ));
    }
    if let Some(gc) = evidence.gc {
        let average_ms = if gc.young_pauses > 0 { gc.young_seconds / gc.young_pauses as f64 * 1000.0 } else { 0.0 };
        if gc.full_pauses == 0 && gc.heap_max_gib > 0.0 && gc.heap_used_gib < gc.heap_max_gib * 0.85 {
            out.findings.push(format!(
                "Memory is not the problem: {:.1} of {:.1} GB heap in use, no full garbage collections, and routine ones average {average_ms:.0} ms. More memory would not help.",
                gc.heap_used_gib, gc.heap_max_gib
            ));
        } else {
            out.findings.push(format!(
                "Memory is tight: {:.1} of {:.1} GB heap in use, {} full garbage collections taking {:.1} s in all. Raising the server's memory (Settings) should help.",
                gc.heap_used_gib, gc.heap_max_gib, gc.full_pauses, gc.full_seconds
            ));
        }
    }
    let sync_writes = evidence.properties.get("sync-chunk-writes").map(String::as_str).unwrap_or("true") == "true";
    if !evidence.stalls.is_empty() && sync_writes {
        let disk = match evidence.spinning_disk {
            Some(true) => "the world is on a spinning disk",
            Some(false) => "the world is on a solid-state disk",
            None => "the disk type is unknown",
        };
        let pressure = evidence.io_pressure.map(|percent| format!(", and the machine spent {percent:.1}% of the last minute stalled on disk")).unwrap_or_default();
        out.findings.push(format!("sync-chunk-writes is on, so the game waits for every chunk save; {disk}{pressure}."));
        out.suggestions.push(Suggestion {
            file: "server.properties".into(),
            key: "sync-chunk-writes".into(),
            now: "true".into(),
            suggested: "false".into(),
            why: "chunk saves stop blocking the game; the cost is that a hard crash or power cut can lose the last few seconds of changes".into(),
        });
    }
    if let Some(toml) = evidence.distant_horizons {
        let busy = evidence.stalls.iter().filter(|stall| stall.distant_horizons_busy).count();
        if busy > 0 {
            out.findings.push(format!("{busy} of {} stalls came while Distant Horizons was generating far terrain on the server.", evidence.stalls.len()));
            let suggest = |key: &str, limit: f64, value: &str, why: &str, out: &mut Findings| {
                if let Some(now) = number_of(toml, key).filter(|now| *now > limit) {
                    out.suggestions.push(Suggestion { file: "config/DistantHorizons.toml".into(), key: key.into(), now: format!("{now}"), suggested: value.into(), why: why.into() });
                }
            };
            suggest("maxGenerationRequestDistance", 1024.0, "1024", "how far (in chunks) players may ask the server to generate scenery; far less generation competing with the game", &mut out);
            suggest("realTimeUpdateDistanceRadiusInChunks", 64.0, "64", "live scenery updates over a smaller radius", &mut out);
            if toml.contains("threadRunTimeRatio = \"1.0\"") || number_of(toml, "threadRunTimeRatio").is_some_and(|ratio| ratio >= 1.0) {
                out.suggestions.push(Suggestion {
                    file: "config/DistantHorizons.toml".into(),
                    key: "threadRunTimeRatio".into(),
                    now: "1.0".into(),
                    suggested: "\"0.5\"".into(),
                    why: "its generator threads work half the time, leaving the processor to the game".into(),
                });
            }
        }
    }
    let distance = |key: &str| evidence.properties.get(key).and_then(|value| value.parse::<u32>().ok());
    if worst > 5000 {
        if let Some(view) = distance("view-distance").filter(|view| *view > 8) {
            out.suggestions.push(Suggestion { file: "server.properties".into(), key: "view-distance".into(), now: view.to_string(), suggested: "8".into(), why: "fewer chunks per player to load and generate; Distant Horizons draws the far view anyway".into() });
        }
        out.findings.push("Exploring new land makes the server generate terrain live, the heaviest work it does. Pre-generating the area you play in (the Chunky mod, run while nobody is on) removes that.".into());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn aged_log() -> Vec<String> {
        // the 12-05 log, trimmed to the lines that matter
        [
            "[11:49:39] [DH-World Gen Thread[2]/WARN]: Non-existent template pool reference: ships:secondary",
            "[11:53:27] [Server thread/WARN]: Can't keep up! Is the server overloaded? Running 6092ms or 121 ticks behind",
            "[12:07:47] [DH-World Gen Thread[1]/WARN]: Non-existent template pool reference: create-the-server:generic",
            "[12:11:10] [Server thread/WARN]: Can't keep up! Is the server overloaded? Running 15881ms or 317 ticks behind",
            "[12:11:10] [Server thread/WARN]: fadedlamp42 moved too quickly! -3.90673043480615,-1.0013359791121417,-9.220719235341903",
            "[13:30:00] [Server thread/WARN]: Can't keep up! Is the server overloaded? Running 2100ms or 42 ticks behind",
        ]
        .iter()
        .map(|line| line.to_string())
        .collect()
    }

    #[test]
    fn stalls_are_read_with_what_ran_before_them_and_who_rubberbanded() {
        let found = stalls(&aged_log());
        assert_eq!(found.len(), 3);
        assert_eq!(found[1], Stall { at: "12:11:10".into(), milliseconds: 15881, distant_horizons_busy: true, rubberbanded: vec!["fadedlamp42".into()] });
        assert!(!found[2].distant_horizons_busy, "nothing from Distant Horizons in the five minutes before");
    }

    const DH_TOML: &str = "[server]\n\trealTimeUpdateDistanceRadiusInChunks = 256\n\tmaxGenerationRequestDistance = 4096\n[threading]\n\tthreadRunTimeRatio = \"1.0\"\n";

    #[test]
    fn agedss_evidence_says_not_memory_and_suggests_disk_and_distant_horizons_changes() {
        let found = stalls(&aged_log());
        let gc = Gc { uptime_minutes: 69.0, young_pauses: 2667, young_seconds: 26.4, full_pauses: 0, full_seconds: 0.0, heap_used_gib: 4.14, heap_max_gib: 6.0 };
        let properties: HashMap<String, String> = [("sync-chunk-writes", "true"), ("view-distance", "10")].into_iter().map(|(key, value)| (key.to_string(), value.to_string())).collect();
        let judged = judge(&Evidence { stalls: &found, gc: Some(&gc), spinning_disk: Some(true), io_pressure: Some(3.7), properties: &properties, distant_horizons: Some(DH_TOML) });
        let text = judged.findings.join("\n");
        assert!(text.contains("stalled 3 times, the worst for 16 s, and the server saw fadedlamp42 moving too quickly"), "{text}");
        assert!(text.contains("Memory is not the problem: 4.1 of 6.0 GB"), "{text}");
        assert!(text.contains("spinning disk, and the machine spent 3.7%"), "{text}");
        let keys: Vec<&str> = judged.suggestions.iter().map(|suggestion| suggestion.key.as_str()).collect();
        assert_eq!(keys, vec!["sync-chunk-writes", "maxGenerationRequestDistance", "realTimeUpdateDistanceRadiusInChunks", "threadRunTimeRatio", "view-distance"]);
        assert_eq!(judged.suggestions[1].now, "4096");
    }

    #[test]
    fn a_full_heap_says_to_raise_memory_and_a_calm_log_points_at_the_network() {
        let gc = Gc { full_pauses: 12, full_seconds: 30.0, heap_used_gib: 5.9, heap_max_gib: 6.0, ..Default::default() };
        let calm = judge(&Evidence { stalls: &[], gc: Some(&gc), spinning_disk: None, io_pressure: None, properties: &HashMap::new(), distant_horizons: None });
        assert!(calm.findings[0].contains("points at the network"));
        assert!(calm.findings[1].contains("Memory is tight"));
        assert!(calm.suggestions.is_empty());
    }

    #[test]
    fn settings_are_read_from_toml_and_json_lines() {
        assert_eq!(number_of(DH_TOML, "maxGenerationRequestDistance"), Some(4096.0));
        assert_eq!(number_of("{\n  \"healthBase\": 6.0,\n}", "healthBase"), Some(6.0));
        assert_eq!(number_of(DH_TOML, "missing"), None);
    }

    /// against a real jvm performance file: FADEDCRAFT_HSPERF=/path cargo test -- --ignored real_hsperf --nocapture
    #[test]
    #[ignore]
    fn real_hsperf() {
        let bytes = std::fs::read(std::env::var("FADEDCRAFT_HSPERF").expect("set FADEDCRAFT_HSPERF")).unwrap();
        let gc = parse_hsperf(&bytes).expect("parses");
        println!("{gc:?}");
        assert!(gc.young_pauses > 0 && gc.heap_max_gib > 0.0);
    }
}
