//! the shared handles every handler receives.

use std::collections::HashSet;
use std::net::TcpListener;

use crate::config::Config;
use crate::db::Database;
use crate::error::{AppError, AppResult};
use crate::hosting::Hosting;
use crate::modrinth::Modrinth;

#[derive(Clone)]
pub struct AppState {
    pub config: Config,
    pub database: Database,
    pub modrinth: Modrinth,
    pub hosting: Hosting,
    /// for loader metadata services (fabric, quilt, forge, neoforge)
    pub http: reqwest::Client,
}

impl AppState {
    /// the first port at or above the configured start that no server
    /// claims and nothing on this host is listening on
    pub fn next_free_port(&self) -> AppResult<u16> {
        let taken: HashSet<u16> = self.database.used_ports()?.into_iter().collect();
        (self.config.first_server_port..self.config.first_server_port.saturating_add(200))
            .find(|port| !taken.contains(port) && TcpListener::bind(("0.0.0.0", *port)).is_ok())
            .ok_or_else(|| AppError::BadRequest("no free port in the 200 after FADEDCRAFT_FIRST_PORT".into()))
    }
}
