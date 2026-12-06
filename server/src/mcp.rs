//! fadedcraft as one MCP connection: Fade's tools and Fade's skills, for any
//! agent (Claude Code, OpenCode, VS Code), at `/mcp` over streamable http.
//!
//! - tools: the same definitions and the same `fade_tools::run` Fade uses, so
//!   an agent and Fade read the same answers and propose through the same
//!   checks. drive_ui (it moves a browser) and web_search (it spends Exa
//!   credit; agents search on their own) are left out.
//! - proposals: a `propose_*` tool's card is stored with an id
//!   (`fade_apply`); `apply_proposal` applies it once through the app's own
//!   routes, after the agent asked the person in its own conversation.
//! - skills: `server/skills` through MCP's skills extension (SEP-2640), plus
//!   `list_skills` / `read_skill` tools for clients that only speak tools.
//! - threads: `list_fade_threads` / `read_fade_thread`, so an agent can pick
//!   up where someone left off with Fade.
//!
//! nothing here is behind a login: fadedcraft is reached over the tailnet
//! and the home network only, the same as its http api.

use std::sync::Arc;

use rmcp::handler::server::skill_catalog::SkillCatalog;
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, GetSkillRequestParams, GetSkillResult, Implementation, ListResourcesResult, ListSkillsResult,
    ListToolsResult, PaginatedRequestParams, ReadResourceDirectoryRequestParams, ReadResourceDirectoryResult, ReadResourceRequestParams, ReadResourceResponse,
    ServerCapabilities, ServerConfig, Tool, ToolAnnotations,
};
use rmcp::service::RequestContext;
use rmcp::transport::streamable_http_server::session::never::NeverSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use rmcp::{ErrorData, RoleServer, ServerHandler};
use serde_json::{json, Map, Value};

use crate::state::AppState;

/// fade tools an agent does not get
const LEFT_OUT: &[&str] = &["drive_ui", "web_search"];

const INSTRUCTIONS: &str = "fadedcraft builds Minecraft modpacks that are proven to boot and hosts them as servers for friends. \
These are the same tools and knowledge Fade, the app's own assistant, uses. \
Read tools (get_*, list_*, inspect_*, read_*, search_*, measure_performance, query_console, server_upgrade_plan) never change anything; use them freely and gather evidence before answering. \
propose_* tools change nothing either: they validate a change and return a proposal with an id and what it would do. \
To make the change, tell the person plainly what it does, ask them, and only if they say yes call apply_proposal with that id. \
Never apply anything that restarts or stops a server, moves a world, or removes mods while players are online without saying so first. \
The skills (list_skills, read_skill, or the skills extension) explain how the app works and how to diagnose lag, crashes and odd behaviour; read the relevant one before diagnosing.";

#[derive(Clone)]
pub struct FadedcraftMcp {
    state: AppState,
    skills: Arc<SkillCatalog>,
}

fn object(value: Value) -> Arc<Map<String, Value>> {
    Arc::new(value.as_object().cloned().unwrap_or_default())
}

fn tool(name: &str, description: &str, schema: Value) -> Tool {
    Tool::new(name.to_string(), description.to_string(), object(schema))
}

/// the tools only agents have: skills, threads, and applying a proposal
fn agent_tools() -> Vec<Tool> {
    let mut apply = tool(
        "apply_proposal",
        "Apply a proposal a propose_* tool returned, through fadedcraft's own checks. Only after the person said yes to it in this conversation. Each proposal applies once.",
        json!({ "type": "object", "properties": { "proposal_id": { "type": "string", "description": "the id the propose_* tool returned" } }, "required": ["proposal_id"] }),
    );
    let mut writes = ToolAnnotations::default();
    writes.destructive_hint = Some(true);
    apply.annotations = Some(writes);
    vec![
        tool("list_skills", "What fadedcraft knowledge is available: each skill's name and when to read it.", json!({ "type": "object", "properties": {} })),
        tool(
            "read_skill",
            "Read one skill (how fadedcraft works, diagnosing lag, crashes, odd behaviour...).",
            json!({ "type": "object", "properties": { "name": { "type": "string" } }, "required": ["name"] }),
        ),
        tool("list_fade_threads", "Conversations people had with Fade, most recent first: id, name, when, how many messages.", json!({ "type": "object", "properties": {} })),
        tool(
            "read_fade_thread",
            "Read one conversation with Fade: what the person said (and which screenshots they attached), Fade's replies, and the proposals he made.",
            json!({ "type": "object", "properties": { "thread_id": { "type": "string" }, "last": { "type": "integer", "description": "only the newest this-many messages (default 60)" } }, "required": ["thread_id"] }),
        ),
        apply,
    ]
}

/// Fade's own tool definitions (openai function shape) as MCP tools
fn fade_tools(state: &AppState) -> Vec<Tool> {
    crate::fade_tools::definitions(state)
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|definition| {
            let function = &definition["function"];
            let name = function["name"].as_str()?;
            (!LEFT_OUT.contains(&name)).then(|| tool(name, function["description"].as_str().unwrap_or(""), function["parameters"].clone()))
        })
        .collect()
}

fn answer(text: impl Into<String>) -> CallToolResponse {
    CallToolResult::success(vec![ContentBlock::text(text.into())]).into()
}

fn refusal(text: impl Into<String>) -> CallToolResponse {
    CallToolResult::error(vec![ContentBlock::text(text.into())]).into()
}

/// a conversation as plain lines for an agent
fn thread_transcript(state: &AppState, id: &str, last: usize) -> Option<String> {
    let thread = crate::fade_threads::get(state, id)?;
    let rows: Vec<(String, String, Option<String>, String)> = state
        .database
        .with(|c| {
            let mut statement = c.prepare(
                "SELECT role, content, images, created_at FROM fade_messages WHERE conversation_id = ?1 AND error IS NULL
                 AND (role IN ('user', 'card') OR (role = 'assistant' AND content != '')) ORDER BY id",
            )?;
            let rows = statement.query_map(rusqlite::params![id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)))?;
            rows.collect()
        })
        .ok()?;
    let skipped = rows.len().saturating_sub(last);
    let mut lines = vec![format!(
        "Thread {id}: {} (started {}, last used {}, {} messages{})",
        crate::fade_threads::clean_title(thread.title.as_deref().unwrap_or("")).unwrap_or_else(|| "untitled".into()),
        thread.created_at,
        thread.last_active_at,
        rows.len(),
        if skipped > 0 { format!(", the oldest {skipped} not shown") } else { String::new() }
    )];
    for (role, content, images, at) in rows.into_iter().skip(skipped) {
        let when = at.get(0..16).unwrap_or(&at).replace('T', " ");
        let pictures = images.and_then(|text| serde_json::from_str::<Vec<String>>(&text).ok()).filter(|ids| !ids.is_empty());
        let attached = pictures.map(|ids| format!(" [screenshots: {}]", ids.iter().map(|image| format!("/api/fade/images/{image}")).collect::<Vec<_>>().join(", "))).unwrap_or_default();
        let speaker = match role.as_str() {
            "user" => "Person",
            "card" => "Fade proposed",
            _ => "Fade",
        };
        lines.push(format!("[{when}] {speaker}: {content}{attached}"));
    }
    Some(lines.join("\n"))
}

impl FadedcraftMcp {
    async fn run(&self, name: &str, arguments: Value) -> CallToolResponse {
        let text = |key: &str| arguments[key].as_str().unwrap_or_default().to_string();
        if name == "list_skills" {
            let skills: Vec<Value> = crate::fade_skills::all().iter().map(|skill| json!({ "name": skill.name, "description": skill.description })).collect();
            return answer(json!({ "skills": skills }).to_string());
        }
        if name == "read_skill" {
            return match crate::fade_skills::find(&text("name")) {
                Some(skill) => answer(skill.body),
                None => refusal(format!("no skill named {:?}; list_skills names them", text("name"))),
            };
        }
        if name == "list_fade_threads" {
            return answer(json!({ "threads": crate::fade_threads::list(&self.state, 100) }).to_string());
        }
        if name == "read_fade_thread" {
            let last = arguments["last"].as_u64().unwrap_or(60).clamp(1, 400) as usize;
            return match thread_transcript(&self.state, &text("thread_id"), last) {
                Some(transcript) => answer(transcript),
                None => refusal(format!("no thread {:?}; list_fade_threads names them", text("thread_id"))),
            };
        }
        if name == "apply_proposal" {
            tracing::info!(proposal = %text("proposal_id"), "an mcp agent applies a proposal");
            return match crate::fade_apply::apply(&self.state, &text("proposal_id")).await {
                Ok(outcome) => answer(format!("Applied: {outcome}")),
                Err(reason) => refusal(reason),
            };
        }
        if LEFT_OUT.contains(&name) {
            return refusal(format!("{name} is only for Fade in the app"));
        }
        let outcome = crate::fade_tools::run(&self.state, name, &arguments.to_string()).await;
        let Some(card) = outcome.card else { return answer(outcome.for_model) };
        if card["kind"] == "drive" {
            return answer(outcome.for_model);
        }
        let proposal_id = crate::fade_apply::store(&self.state, &card, "mcp");
        answer(
            json!({
                "result": serde_json::from_str::<Value>(&outcome.for_model).unwrap_or(Value::String(outcome.for_model)),
                "proposal": { "id": proposal_id, "card": card },
                "next": "tell the person what this does and ask; call apply_proposal with this id only if they say yes",
            })
            .to_string(),
        )
    }
}

impl ServerHandler for FadedcraftMcp {
    fn get_info(&self) -> ServerConfig {
        let capabilities = ServerCapabilities::builder().enable_tools().enable_resources().enable_skills_with_directory_read().build();
        ServerConfig::new(capabilities).with_server_info(Implementation::new("fadedcraft", env!("CARGO_PKG_VERSION"))).with_instructions(INSTRUCTIONS)
    }

    async fn list_tools(&self, _request: Option<PaginatedRequestParams>, _context: RequestContext<RoleServer>) -> Result<ListToolsResult, ErrorData> {
        let mut tools = fade_tools(&self.state);
        tools.extend(agent_tools());
        Ok(ListToolsResult::with_all_items(tools))
    }

    async fn call_tool(&self, request: CallToolRequestParams, _context: RequestContext<RoleServer>) -> Result<CallToolResponse, ErrorData> {
        let arguments = Value::Object(request.arguments.unwrap_or_default());
        Ok(self.run(&request.name, arguments).await)
    }

    async fn list_skills(&self, _request: Option<PaginatedRequestParams>, _context: RequestContext<RoleServer>) -> Result<ListSkillsResult, ErrorData> {
        Ok(self.skills.list_skills())
    }

    async fn get_skill(&self, request: GetSkillRequestParams, _context: RequestContext<RoleServer>) -> Result<GetSkillResult, ErrorData> {
        self.skills.get_skill(&request.uri)
    }

    async fn read_resource_directory(&self, request: ReadResourceDirectoryRequestParams, _context: RequestContext<RoleServer>) -> Result<ReadResourceDirectoryResult, ErrorData> {
        self.skills.read_resource_directory(&request.uri)
    }

    async fn list_resources(&self, _request: Option<PaginatedRequestParams>, _context: RequestContext<RoleServer>) -> Result<ListResourcesResult, ErrorData> {
        Ok(ListResourcesResult::with_all_items(self.skills.resources()))
    }

    async fn read_resource(&self, request: ReadResourceRequestParams, _context: RequestContext<RoleServer>) -> Result<ReadResourceResponse, ErrorData> {
        self.skills.read_resource(&request.uri).map(Into::into).ok_or_else(|| ErrorData::resource_not_found(request.uri, None))
    }
}

/// the `/mcp` service: skills written out for the catalog, and no sessions at all.
/// every request stands alone, so nothing can expire: with rmcp's in-memory sessions, a client that sat
/// idle for a few minutes (or outlived a fadedcraft restart) got "Session not found" on every call and
/// never reconnected (12-06). the handler keeps no per-session state, so nothing is lost.
pub fn service(state: AppState) -> anyhow::Result<StreamableHttpService<FadedcraftMcp, NeverSessionManager>> {
    let root = crate::fade_skills::write_to(&state.config.data_directory.join("skills"))?;
    let skills = Arc::new(SkillCatalog::from_dir(&root).map_err(|error| anyhow::anyhow!("skills: {error}"))?);
    // reached by tailnet and home-network addresses, so the loopback-only host check is off (the http api has no host check either)
    let config = StreamableHttpServerConfig::default().disable_allowed_hosts().with_legacy_session_mode(false).with_json_response(true);
    Ok(StreamableHttpService::new(move || Ok(FadedcraftMcp { state: state.clone(), skills: skills.clone() }), Arc::new(NeverSessionManager::default()), config))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agents_get_every_skill_and_the_apply_step() {
        let names: Vec<String> = agent_tools().iter().map(|tool| tool.name.to_string()).collect();
        assert_eq!(names, ["list_skills", "read_skill", "list_fade_threads", "read_fade_thread", "apply_proposal"]);
        assert!(INSTRUCTIONS.contains("ask them, and only if they say yes call apply_proposal"));
    }
}
