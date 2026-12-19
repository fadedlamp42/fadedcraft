//! fadedcraft: browse mods, assemble versioned minecraft packs, and host
//! servers that prove the packs boot.
//!
//! one binary serves the json api under /api and the built web app at /.

mod api_packs;
mod api_players;
mod api_insights;
mod api_server_config;
mod api_servers;
mod autofix;
mod backups;
mod bundles;
mod changes;
mod placement;
mod config_keys;
mod client_assets;
mod client_check;
mod client_stage;
mod config;
mod config_pending;
mod crash_reading;
mod db;
mod db_servers;
mod diagnose;
mod diagnose_crashes;
mod diagnosis_review;
mod diagnose_mods;
mod diagnose_rules;
mod docker;
mod error;
mod fade;
mod fade_apply;
mod fade_code;
mod fade_dsml;
mod fade_eval;
mod fade_failure;
mod fade_flow;
mod fade_history;
mod fade_skills;
mod fade_taste;
mod fade_images;
mod fade_jar;
mod fade_model;
mod fade_mods;
mod fade_performance;
mod fade_routes;
mod fade_players;
mod fade_preflight;
mod fade_reports;
mod fade_servers;
mod fade_threads;
mod fade_tools;
mod fade_web;
mod fade_world;
mod files;
mod hosting;
mod import;
mod insights_worker;
mod jar_evidence;
mod lifecycle;
mod mcp;
mod loaders;
mod model;
mod mod_fit;
mod mod_reports;
mod modrinth;
mod monitor;
mod mrpack;
mod overrides;
mod presets;
mod db_presets;
mod db_overrides;
mod dependencies;
mod fork;
mod api_presets;
mod performance;
mod ping;
mod players;
mod preflight_evidence;
mod properties;
mod resolve;
mod server_only;
mod sleep;
mod state;
mod summary;
mod targets;
mod taste;
mod trials;
mod upgrade;
mod used_together;
mod verify;
mod wake;
mod world_facts;
mod world_scan;

use std::time::Duration;

use axum::routing::get;
use axum::{Json, Router};
use serde_json::json;
use tower_http::cors::CorsLayer;
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::TraceLayer;
use tracing_subscriber::EnvFilter;

use crate::config::Config;
use crate::db::Database;
use crate::hosting::Hosting;
use crate::modrinth::Modrinth;
use crate::state::AppState;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("fadedcraft=info,tower_http=warn")))
        .init();
    let config = Config::from_environment();
    // `fadedcraft eval ...` replays Fade's hard moments against the real model and exits (fade_eval.rs);
    // it needs the deepseek key and nothing else, so it runs before the database and docker are touched
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if arguments.first().is_some_and(|argument| argument == "eval") {
        std::process::exit(fade_eval::run(&config, &arguments[1..]).await?);
    }
    let database = Database::open(&config.database_path())?;
    let docker = bollard::Docker::connect_with_local_defaults()?;
    let docker_version = docker.version().await.map_err(|error| {
        anyhow::anyhow!("docker is not reachable ({error}); fadedcraft hosts servers in docker, see CLAUDE.md")
    })?;
    tracing::info!(docker = docker_version.version.as_deref().unwrap_or("?"), "docker reachable");
    std::fs::create_dir_all(config.servers_directory())?;

    let hosting = Hosting::new(docker, database.clone(), config.servers_directory());
    // a verification interrupted by a restart can never finish; drop its throwaway server
    for server in database.list_servers()?.into_iter().filter(|server| server.ephemeral) {
        let _ = hosting.remove(&server.id).await;
        database.delete_server(&server.id)?;
    }
    // servers made before fadedcraft owned server.properties have no console password yet
    for mut server in database.list_servers()?.into_iter().filter(|server| server.rcon_password.is_empty()) {
        server.rcon_password = model::short_id() + &model::short_id();
        database.update_server(&server)?;
    }
    // verification folders kept warm for reuse do not outlive a restart
    for entry in std::fs::read_dir(config.servers_directory())?.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with("verify-") && database.get_server(&name)?.is_none() {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
    hosting.reattach_all().await;

    let state = AppState {
        modrinth: Modrinth::new(&config.modrinth_contact, Some(database.clone())),
        http: reqwest::Client::builder()
            .user_agent(format!("fadedcraft/{} ({})", env!("CARGO_PKG_VERSION"), config.modrinth_contact))
            .timeout(Duration::from_secs(30))
            .build()?,
        hosting,
        database,
        config: config.clone(),
        targets: targets::TargetCache::default(),
        backups: Default::default(),
    };
    for server in state.database.list_servers()?.into_iter().filter(|server| !server.ephemeral) {
        if state.hosting.is_running(&server.id).await {
            autofix::watch(state.clone(), server.id.clone());
        }
    }
    backups::spawn_scheduler(state.clone());
    sleep::resume_sleepers(&state).await;
    sleep::spawn_supervisor(state.clone());
    fade_threads::name_untitled(state.clone());
    insights_worker::spawn(state.clone());

    let web = ServeDir::new(&config.web_directory).fallback(ServeFile::new(config.web_directory.join("index.html")));
    let app = Router::new()
        .route("/api/health", get(|| async { Json(json!({ "ok": true, "version": env!("CARGO_PKG_VERSION") })) }))
        .merge(api_packs::routes())
        .merge(api_servers::routes())
        .merge(api_players::routes())
        .merge(api_server_config::routes())
        .merge(api_presets::routes())
        .merge(bundles::routes())
        .merge(summary::routes())
        .merge(fade_routes::routes())
        .merge(fade_threads::routes())
        .merge(server_only::routes())
        .merge(api_insights::routes())
        .nest_service("/mcp", mcp::service(state.clone())?)
        .fallback_service(web)
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(config.listen).await?;
    tracing::info!(listen = %config.listen, data = %config.data_directory.display(), "fadedcraft listening");
    axum::serve(listener, app).with_graceful_shutdown(shutdown_signal()).await?;
    Ok(())
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
}
