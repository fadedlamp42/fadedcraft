//! the docker half of hosting: one itzg/minecraft-server container per
//! server, with its data directory bind-mounted and its port published.
//!
//! itzg's image does all the minecraft-specific installing (server jar,
//! loader, .mrpack contents); this module only decides the image tag, the
//! environment and the mounts.

use std::collections::HashMap;
use std::path::Path;

use bollard::container::{
    Config, CreateContainerOptions, InspectContainerOptions, LogOutput, LogsOptions, RemoveContainerOptions,
    StartContainerOptions, StopContainerOptions,
};
use bollard::image::CreateImageOptions;
use bollard::models::{HostConfig, PortBinding};
use bollard::Docker;
use futures_util::{Stream, StreamExt};

use crate::model::{Loader, Server};

pub const IMAGE: &str = "itzg/minecraft-server";
/// heap every server starts with; MAX_MEMORY (the server's memory setting) is only a ceiling
pub const INITIAL_MEMORY: &str = "512M";

/// the java a minecraft version needs, as itzg image tags: 1.16 and older
/// run on 8, 1.17 to 1.20.4 on 17, 1.20.5 and newer (and year-numbered
/// releases like 26.1) on 21
pub fn java_tag(game_version: &str) -> &'static str {
    let numbers: Vec<u32> = game_version
        .split(|character: char| !character.is_ascii_digit())
        .filter(|part| !part.is_empty())
        .filter_map(|part| part.parse().ok())
        .collect();
    match numbers.as_slice() {
        [1, minor, ..] if *minor <= 16 => "java8",
        [1, minor, ..] if *minor <= 19 => "java17",
        [1, 20, patch, ..] if *patch <= 4 => "java17",
        [1, 20] => "java17",
        _ => "java21",
    }
}

pub fn container_name(server_id: &str) -> String {
    format!("fadedcraft-{server_id}")
}

/// environment for itzg; `has_pack` switches to installing /data/pack.mrpack.
/// fadedcraft writes server.properties itself (properties.rs), so itzg is
/// told to leave it alone; RCON_PASSWORD matches the file so `rcon-cli`
/// inside the container can type into the console.
///
/// `kept_files` are config files someone changed on this server through
/// fadedcraft: the pack's copies of them (its .mrpack overrides) are not laid
/// over them again. itzg re-applies overrides at every start, which put
/// Aged's Distant Horizons settings back to the pack's 4096-chunk generation
/// distance on the next boot after they were changed (12-05).
pub fn environment(server: &Server, has_pack: bool, kept_files: &[String]) -> Vec<String> {
    let mut variables = vec![
        "EULA=TRUE".to_string(),
        format!("VERSION={}", server.game_version),
        // the jvm starts small and grows to the cap only as the pack needs it
        format!("INIT_MEMORY={INITIAL_MEMORY}"),
        format!("MAX_MEMORY={}", server.memory),
        "SKIP_SERVER_PROPERTIES=true".to_string(),
        "ENABLE_RCON=true".to_string(),
        format!("RCON_PORT={}", crate::properties::RCON_PORT),
        format!("RCON_PASSWORD={}", server.rcon_password),
        "STOP_SERVER_ANNOUNCE_DELAY=0".to_string(),
    ];
    if has_pack {
        variables.push("TYPE=MODRINTH".into());
        variables.push("MODRINTH_MODPACK=/data/pack.mrpack".into());
        // never ask modrinth to swap our pinned files for newer ones
        variables.push("MODRINTH_DEFAULT_VERSION_TYPE=release".into());
        if !kept_files.is_empty() {
            variables.push(format!("MODRINTH_OVERRIDES_EXCLUSIONS={}", kept_files.join(",")));
        }
    } else {
        variables.push(format!("TYPE={}", server.loader.server_type()));
    }
    // java 12+ hands unused heap back to the machine after a minute idle
    // (java 8 and 11 do not know the flag and would refuse to start)
    if crate::diagnose::java_number(&server.image_tag()) >= 17 {
        variables.push("JVM_XX_OPTS=-XX:G1PeriodicGCInterval=60000".into());
    }
    if server.loader == Loader::Paper {
        variables.push("PAPER_CHANNEL=default".into());
    }
    variables
}

/// take the kept files out of itzg's record of what the pack installed
/// (`.modrinth-modpack-manifest.json`). itzg deletes files it installed
/// earlier that the pack no longer provides, and an excluded override counts
/// as no longer provided: the first boot with Distant Horizons' config kept
/// deleted it, and the mod wrote its defaults back (Aged, 12-05).
pub fn disown_kept_files(data_directory: &std::path::Path, kept_files: &[String]) -> std::io::Result<()> {
    let path = data_directory.join(".modrinth-modpack-manifest.json");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Ok(());
    };
    let Ok(mut manifest) = serde_json::from_str::<serde_json::Value>(&text) else {
        return Ok(());
    };
    let Some(files) = manifest.get_mut("files").and_then(serde_json::Value::as_array_mut) else {
        return Ok(());
    };
    let before = files.len();
    files.retain(|file| !file.as_str().is_some_and(|name| kept_files.iter().any(|kept| kept == name)));
    if files.len() == before {
        return Ok(());
    }
    std::fs::write(&path, serde_json::to_string(&manifest).unwrap_or(text))
}

/// pull the image unless this machine already has it (a pull still asks the
/// registry, which fails offline and costs seconds on every boot)
pub async fn pull_image(docker: &Docker, tag: &str, mut on_progress: impl FnMut(String)) -> anyhow::Result<()> {
    if docker.inspect_image(&format!("{IMAGE}:{tag}")).await.is_ok() {
        return Ok(());
    }
    let mut stream = docker.create_image(
        Some(CreateImageOptions { from_image: IMAGE, tag, ..Default::default() }),
        None,
        None,
    );
    while let Some(event) = stream.next().await {
        let event = event?;
        if let Some(status) = event.status {
            on_progress(format!("[pull] {status} {}", event.progress.unwrap_or_default()).trim_end().to_string());
        }
    }
    Ok(())
}

pub async fn create(docker: &Docker, server: &Server, data_directory: &Path, environment: Vec<String>) -> anyhow::Result<()> {
    let port_key = "25565/tcp".to_string();
    let mut labels = HashMap::new();
    labels.insert("fadedcraft".to_string(), "server".to_string());
    labels.insert("fadedcraft.server".to_string(), server.id.clone());
    let config = Config {
        image: Some(format!("{IMAGE}:{}", server.image_tag())),
        env: Some(environment),
        labels: Some(labels),
        exposed_ports: Some(HashMap::from([(port_key.clone(), HashMap::new())])),
        host_config: Some(HostConfig {
            binds: Some(vec![format!("{}:/data", data_directory.display())]),
            port_bindings: Some(HashMap::from([(
                port_key,
                Some(vec![PortBinding { host_ip: Some("0.0.0.0".into()), host_port: Some(server.port.to_string()) }]),
            )])),
            ..Default::default()
        }),
        tty: Some(false),
        ..Default::default()
    };
    docker
        .create_container(Some(CreateContainerOptions { name: container_name(&server.id), platform: None }), config)
        .await?;
    Ok(())
}

pub async fn start(docker: &Docker, server_id: &str) -> anyhow::Result<()> {
    docker.start_container(&container_name(server_id), None::<StartContainerOptions<String>>).await?;
    Ok(())
}

pub async fn stop(docker: &Docker, server_id: &str) -> anyhow::Result<()> {
    docker.stop_container(&container_name(server_id), Some(StopContainerOptions { t: 60 })).await?;
    Ok(())
}

pub async fn remove(docker: &Docker, server_id: &str) -> anyhow::Result<()> {
    let options = RemoveContainerOptions { force: true, v: true, ..Default::default() };
    match docker.remove_container(&container_name(server_id), Some(options)).await {
        Ok(()) => Ok(()),
        Err(bollard::errors::Error::DockerResponseServerError { status_code: 404, .. }) => Ok(()),
        Err(error) => Err(error.into()),
    }
}

/// run a command inside the container and return what it printed
pub async fn exec(docker: &Docker, server_id: &str, command: Vec<String>) -> anyhow::Result<String> {
    use bollard::exec::{CreateExecOptions, StartExecResults};
    let created = docker
        .create_exec(
            &container_name(server_id),
            CreateExecOptions { cmd: Some(command), attach_stdout: Some(true), attach_stderr: Some(true), ..Default::default() },
        )
        .await?;
    let mut printed = String::new();
    if let StartExecResults::Attached { mut output, .. } = docker.start_exec(&created.id, None).await? {
        while let Some(chunk) = output.next().await {
            if let Ok(LogOutput::StdOut { message } | LogOutput::StdErr { message } | LogOutput::Console { message }) = chunk {
                printed.push_str(&String::from_utf8_lossy(&message));
            }
        }
    }
    Ok(strip_ansi(printed.trim_end()))
}

/// (running, exit code) of the container, or None when it does not exist
pub async fn state(docker: &Docker, server_id: &str) -> Option<(bool, i64)> {
    let inspected = docker
        .inspect_container(&container_name(server_id), None::<InspectContainerOptions>)
        .await
        .ok()?;
    let state = inspected.state?;
    Some((state.running.unwrap_or(false), state.exit_code.unwrap_or(0)))
}

/// the container's output as text lines, following until it exits
pub fn follow_logs(docker: &Docker, server_id: &str, tail: &str) -> impl Stream<Item = String> {
    let options = LogsOptions::<String> {
        follow: true,
        stdout: true,
        stderr: true,
        tail: tail.to_string(),
        ..Default::default()
    };
    docker
        .logs(&container_name(server_id), Some(options))
        .filter_map(|chunk| async move {
            match chunk {
                Ok(LogOutput::StdOut { message } | LogOutput::StdErr { message } | LogOutput::Console { message }) => {
                    Some(String::from_utf8_lossy(&message).to_string())
                }
                _ => None,
            }
        })
        .flat_map(|text| {
            futures_util::stream::iter(
                text.lines()
                    .map(|line| strip_ansi(line).trim_end().to_string())
                    .filter(|line| !line.is_empty())
                    .collect::<Vec<_>>(),
            )
        })
}

/// itzg's helper colors its output; the console and the classifier want plain text
pub fn strip_ansi(line: &str) -> String {
    let mut plain = String::with_capacity(line.len());
    let mut characters = line.chars().peekable();
    while let Some(character) = characters.next() {
        if character == '\u{1b}' && characters.peek() == Some(&'[') {
            characters.next();
            for code in characters.by_ref() {
                if code.is_ascii_alphabetic() {
                    break;
                }
            }
            continue;
        }
        plain.push(character);
    }
    plain
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kept_files_leave_itzgs_manifest_so_it_never_deletes_them() {
        let directory = std::env::temp_dir().join(format!("fadedcraft-manifest-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let manifest = serde_json::json!({ "@type": "me.itzg.helpers.modrinth.ModrinthModpackManifest", "files": ["mods/c2me.jar", "config/DistantHorizons.toml"] });
        std::fs::write(directory.join(".modrinth-modpack-manifest.json"), manifest.to_string()).unwrap();
        disown_kept_files(&directory, &["config/DistantHorizons.toml".to_string()]).unwrap();
        let written: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(directory.join(".modrinth-modpack-manifest.json")).unwrap()).unwrap();
        assert_eq!(written["files"], serde_json::json!(["mods/c2me.jar"]));
        assert_eq!(written["@type"], "me.itzg.helpers.modrinth.ModrinthModpackManifest");
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn ansi_colors_are_stripped() {
        assert_eq!(strip_ansi("\u{1b}[1;31m[mc-image-helper] ERROR\u{1b}[0;39m done"), "[mc-image-helper] ERROR done");
    }

    #[test]
    fn java_follows_mojangs_requirements() {
        assert_eq!(java_tag("1.12.2"), "java8");
        assert_eq!(java_tag("1.16.5"), "java8");
        assert_eq!(java_tag("1.17.1"), "java17");
        assert_eq!(java_tag("1.20.1"), "java17");
        assert_eq!(java_tag("1.20.4"), "java17");
        assert_eq!(java_tag("1.20.5"), "java21");
        assert_eq!(java_tag("1.21.1"), "java21");
        assert_eq!(java_tag("26.1"), "java21");
    }
}

/// what a running container is using right now
#[derive(Clone, Debug, serde::Serialize, PartialEq)]
pub struct Usage {
    /// working memory, without the reclaimable file cache (what `docker stats` shows)
    pub memory_mb: u64,
    /// share of the whole machine's cpu, where 100 is one full core
    pub cpu_percent: f64,
}

/// read docker's stats answer (two samples, so cpu can be measured) into a Usage
pub fn usage_from_stats(stats: &serde_json::Value) -> Option<Usage> {
    let number = |pointer: &str| stats.pointer(pointer).and_then(serde_json::Value::as_u64);
    let usage = number("/memory_stats/usage")?;
    // cgroup v2 calls the cache inactive_file; v1 calls it cache
    let cache = number("/memory_stats/stats/inactive_file").or_else(|| number("/memory_stats/stats/cache")).unwrap_or(0);
    let cpu_delta = number("/cpu_stats/cpu_usage/total_usage").unwrap_or(0).saturating_sub(number("/precpu_stats/cpu_usage/total_usage").unwrap_or(0));
    let system_delta = number("/cpu_stats/system_cpu_usage").unwrap_or(0).saturating_sub(number("/precpu_stats/system_cpu_usage").unwrap_or(0));
    let cpus = number("/cpu_stats/online_cpus").unwrap_or(1).max(1);
    let cpu_percent = if system_delta == 0 { 0.0 } else { cpu_delta as f64 / system_delta as f64 * cpus as f64 * 100.0 };
    Some(Usage { memory_mb: usage.saturating_sub(cache) / (1024 * 1024), cpu_percent: (cpu_percent * 10.0).round() / 10.0 })
}

/// a running server's memory and cpu, or None when it is not running
pub async fn usage(docker: &Docker, server_id: &str) -> Option<Usage> {
    let options = bollard::container::StatsOptions { stream: false, one_shot: false };
    let stats = docker.stats(&container_name(server_id), Some(options)).next().await?.ok()?;
    usage_from_stats(&serde_json::to_value(stats).ok()?)
}

#[cfg(test)]
mod usage_tests {
    #[test]
    fn memory_leaves_out_the_cache_and_cpu_is_measured_between_two_samples() {
        let stats = serde_json::json!({
            "memory_stats": { "usage": 1_300u64 * 1024 * 1024, "stats": { "inactive_file": 300u64 * 1024 * 1024 } },
            "cpu_stats": { "cpu_usage": { "total_usage": 3_000_000u64 }, "system_cpu_usage": 20_000_000u64, "online_cpus": 8 },
            "precpu_stats": { "cpu_usage": { "total_usage": 1_000_000u64 }, "system_cpu_usage": 10_000_000u64 },
        });
        let usage = super::usage_from_stats(&stats).unwrap();
        assert_eq!(usage.memory_mb, 1000);
        assert_eq!(usage.cpu_percent, 160.0, "2 of 10 units across 8 cores is 1.6 cores");
    }
}

/// one file out of a running container (docker's archive api, a tar of it); reads only
pub async fn read_file(docker: &Docker, server_id: &str, path: &str) -> anyhow::Result<Vec<u8>> {
    use std::io::Read;
    let mut stream = docker.download_from_container(&container_name(server_id), Some(bollard::container::DownloadFromContainerOptions { path: path.to_string() }));
    let mut tar_bytes = Vec::new();
    while let Some(chunk) = stream.next().await {
        tar_bytes.extend_from_slice(&chunk?);
    }
    let mut archive = tar::Archive::new(std::io::Cursor::new(tar_bytes));
    for entry in archive.entries()? {
        let mut entry = entry?;
        if entry.header().entry_type().is_file() {
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes)?;
            return Ok(bytes);
        }
    }
    anyhow::bail!("{path} holds no file")
}

/// a container's newest `lines` log lines from docker itself (everything since the container
/// started, whatever fadedcraft followed); None when the container does not exist
pub async fn recent_logs(docker: &Docker, server_id: &str, lines: usize) -> Option<Vec<String>> {
    let options = LogsOptions::<String> { follow: false, stdout: true, stderr: true, tail: lines.to_string(), ..Default::default() };
    let mut stream = docker.logs(&container_name(server_id), Some(options));
    let mut out = Vec::new();
    while let Some(chunk) = stream.next().await {
        match chunk {
            Ok(LogOutput::StdOut { message } | LogOutput::StdErr { message } | LogOutput::Console { message }) => {
                out.extend(String::from_utf8_lossy(&message).lines().map(str::to_string));
            }
            Ok(_) => {}
            Err(_) if out.is_empty() => return None,
            Err(_) => break,
        }
    }
    Some(out)
}
