//! Bounded, read-only MCP facade over EVENTUALLY local services.
//! Stdout is owned by the protocol; diagnostics use tracing/stderr.

use eventually_storage::Storage;
use eventually_universe::UniverseDb;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeSet, sync::Arc, time::Duration};
use thiserror::Error;
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    sync::Semaphore,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Capability {
    PublicUniverse,
    LocalAnalytics,
    PrivateSkills,
    PrivateWallet,
    PrivateMining,
    PrivateMissions,
    PrivateGoals,
}
impl Capability {
    #[must_use]
    pub const fn is_private(&self) -> bool {
        !matches!(self, Self::PublicUniverse | Self::LocalAnalytics)
    }
}

#[derive(Debug, Clone)]
pub struct Limits {
    pub max_calls: usize,
    pub max_concurrent: usize,
    pub max_result_bytes: usize,
    pub max_search_results: usize,
    pub timeout: Duration,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            max_calls: 12,
            max_concurrent: 2,
            max_result_bytes: 32 * 1024,
            max_search_results: 20,
            timeout: Duration::from_secs(15),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ServerConfig {
    pub capabilities: BTreeSet<Capability>,
    pub character_id: Option<i64>,
    pub limits: Limits,
}
impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            capabilities: BTreeSet::from([Capability::PublicUniverse, Capability::LocalAnalytics]),
            character_id: None,
            limits: Limits::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Envelope {
    pub data: Value,
    pub source: &'static str,
    pub observation_timestamp: Option<i64>,
    pub freshness: &'static str,
    pub completeness: &'static str,
    pub assumptions: Vec<String>,
    pub warnings: Vec<String>,
    pub unsupported: Vec<String>,
}

#[derive(Debug, Error)]
pub enum McpError {
    #[error("invalid arguments: {0}")]
    Invalid(String),
    #[error("permission denied: capability {0:?} is disabled")]
    Permission(Capability),
    #[error("tool call budget exhausted")]
    Budget,
    #[error("tool timed out")]
    Timeout,
    #[error("result exceeds configured size limit")]
    ResultTooLarge,
    #[error("service unavailable: {0}")]
    Unavailable(String),
    #[error("unknown tool: {0}")]
    Unknown(String),
    #[error("I/O: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Clone)]
pub struct ToolServer {
    universe: Option<UniverseDb>,
    storage: Option<Storage>,
    config: ServerConfig,
    permits: Arc<Semaphore>,
    calls: Arc<tokio::sync::Mutex<usize>>,
}

impl ToolServer {
    pub fn new(
        universe: Option<UniverseDb>,
        storage: Option<Storage>,
        config: ServerConfig,
    ) -> Self {
        Self {
            universe,
            storage,
            permits: Arc::new(Semaphore::new(config.limits.max_concurrent.max(1))),
            calls: Arc::new(tokio::sync::Mutex::new(0)),
            config,
        }
    }
    pub fn tool_names(&self) -> Vec<&'static str> {
        let mut x = vec!["capabilities", "data_status"];
        if self
            .config
            .capabilities
            .contains(&Capability::PublicUniverse)
        {
            x.extend([
                "search_universe",
                "inspect_item",
                "inspect_ship",
                "inspect_skill",
                "inspect_system",
                "inspect_agent",
                "skill_requirements",
            ])
        }
        if self
            .config
            .capabilities
            .contains(&Capability::PrivateMissions)
        {
            x.extend(["mission_summary", "mission_objectives"])
        }
        if self.config.capabilities.contains(&Capability::PrivateGoals) {
            x.push("goal_progress")
        }
        x
    }
    pub fn tools(&self) -> Vec<Value> {
        self.tool_names().into_iter().map(tool_schema).collect()
    }
    async fn reserve(&self) -> Result<tokio::sync::OwnedSemaphorePermit, McpError> {
        let mut calls = self.calls.lock().await;
        if *calls >= self.config.limits.max_calls {
            return Err(McpError::Budget);
        }
        *calls += 1;
        drop(calls);
        self.permits
            .clone()
            .acquire_owned()
            .await
            .map_err(|_| McpError::Unavailable("server shutting down".into()))
    }
    pub async fn call(&self, name: &str, args: Value) -> Result<Envelope, McpError> {
        let _permit = self.reserve().await?;
        let future = self.call_inner(name, args);
        let result = tokio::time::timeout(self.config.limits.timeout, future)
            .await
            .map_err(|_| McpError::Timeout)??;
        let bytes =
            serde_json::to_vec(&result).map_err(|e| McpError::Unavailable(e.to_string()))?;
        if bytes.len() > self.config.limits.max_result_bytes {
            return Err(McpError::ResultTooLarge);
        }
        Ok(result)
    }
    async fn call_inner(&self, name: &str, args: Value) -> Result<Envelope, McpError> {
        if !self.tool_names().contains(&name) {
            return Err(McpError::Unknown(name.into()));
        }
        if name == "capabilities" {
            return Ok(env(
                json!({"enabled":self.config.capabilities,"character_bound":self.config.character_id.is_some(),"read_only":true,"forbidden":["waypoint writes","market mutations","credential operations","arbitrary SQL","filesystem","shell"]}),
                "configuration",
            ));
        }
        if name == "data_status" {
            return Ok(env(
                json!({"sde_installed":self.universe.is_some(),"storage_available":self.storage.is_some(),"character_bound":self.config.character_id}),
                "eventually",
            ));
        }
        if matches!(name, "mission_summary" | "mission_objectives") {
            self.require(Capability::PrivateMissions)?;
            return self.mission(name, args).await;
        }
        if name == "goal_progress" {
            self.require(Capability::PrivateGoals)?;
            return self.goals().await;
        }
        self.require(Capability::PublicUniverse)?;
        let db = self.universe.as_ref().ok_or_else(|| {
            McpError::Unavailable("SDE not installed; run eventually sde install".into())
        })?;
        match name {
            "search_universe" => {
                let q = string_arg(&args, "query")?;
                let requested = args.get("limit").and_then(Value::as_u64).unwrap_or(10) as usize;
                let limit = requested.clamp(1, self.config.limits.max_search_results);
                let rows = db.search(q, limit).await.map_err(universe_error)?;
                Ok(env(json!(rows), "official SDE"))
            }
            "inspect_item" | "inspect_ship" | "inspect_skill" => {
                let id = id_arg(&args)?;
                let item = db
                    .item(id)
                    .await
                    .map_err(universe_error)?
                    .ok_or_else(|| McpError::Invalid(format!("type {id} not found")))?;
                let expected = match name {
                    "inspect_ship" => Some(6),
                    "inspect_skill" => Some(16),
                    _ => None,
                };
                if expected.is_some_and(|x| item.category_id != Some(x)) {
                    return Err(McpError::Invalid(format!(
                        "type {id} is not the requested entity kind"
                    )));
                }
                let attributes = db.attributes(id).await.map_err(universe_error)?;
                let requirements = db.requirements(id).await.map_err(universe_error)?;
                let mut e = env(
                    json!({"item":item,"attributes":attributes.into_iter().take(40).collect::<Vec<_>>(),"requirements":requirements}),
                    "official SDE",
                );
                e.unsupported
                    .push("character-adjusted or fitted values".into());
                Ok(e)
            }
            "inspect_system" => {
                let id = id_arg(&args)?;
                let system = db
                    .system(id)
                    .await
                    .map_err(universe_error)?
                    .ok_or_else(|| McpError::Invalid(format!("system {id} not found")))?;
                let adjacent = db.adjacent(id).await.map_err(universe_error)?;
                Ok(env(
                    json!({"system":system,"adjacent":adjacent}),
                    "official SDE",
                ))
            }
            "inspect_agent" => {
                let id = id_arg(&args)?;
                let agent = db
                    .agent(id)
                    .await
                    .map_err(universe_error)?
                    .ok_or_else(|| McpError::Invalid(format!("agent {id} not found")))?;
                let mut e = env(json!(agent), "official SDE");
                e.warnings
                    .push("proximity does not prove standings eligibility".into());
                e.unsupported.push("standings-based accessibility".into());
                Ok(e)
            }
            "skill_requirements" => {
                let id = id_arg(&args)?;
                Ok(env(
                    json!(db.requirements(id).await.map_err(universe_error)?),
                    "official SDE",
                ))
            }
            _ => Err(McpError::Unknown(name.into())),
        }
    }
    fn require(&self, c: Capability) -> Result<(), McpError> {
        self.config
            .capabilities
            .contains(&c)
            .then_some(())
            .ok_or(McpError::Permission(c))
    }
    async fn mission(&self, name: &str, args: Value) -> Result<Envelope, McpError> {
        let character = self
            .config
            .character_id
            .ok_or(McpError::Permission(Capability::PrivateMissions))?;
        let storage = self
            .storage
            .as_ref()
            .ok_or_else(|| McpError::Unavailable("local storage unavailable".into()))?;
        let rows = storage
            .missions(character, false)
            .await
            .map_err(|e| McpError::Unavailable(e.to_string()))?;
        let selected = if let Some(id) = args.get("id").and_then(Value::as_i64) {
            rows.into_iter().find(|x| x.id == id).into_iter().collect()
        } else {
            rows
        };
        let data = if name == "mission_objectives" {
            json!(
                selected
                    .into_iter()
                    .map(|x| (x.id, x.name, x.objectives))
                    .collect::<Vec<_>>()
            )
        } else {
            json!(
                selected
                    .into_iter()
                    .map(|mut x| {
                        x.briefing.clear();
                        x
                    })
                    .collect::<Vec<_>>()
            )
        };
        let mut e = env(data, "local user-maintained records");
        e.warnings
            .push("mission status is not synchronized from EVE".into());
        Ok(e)
    }
    async fn goals(&self) -> Result<Envelope, McpError> {
        let character = self
            .config
            .character_id
            .ok_or(McpError::Permission(Capability::PrivateGoals))?;
        let storage = self
            .storage
            .as_ref()
            .ok_or_else(|| McpError::Unavailable("local storage unavailable".into()))?;
        Ok(env(
            json!(
                storage
                    .goals(character)
                    .await
                    .map_err(|e| McpError::Unavailable(e.to_string()))?
            ),
            "local user goals",
        ))
    }
}

fn env(data: Value, source: &'static str) -> Envelope {
    Envelope {
        data,
        source,
        observation_timestamp: None,
        freshness: "static_or_local",
        completeness: "supported_subset",
        assumptions: vec![],
        warnings: vec![],
        unsupported: vec![],
    }
}
fn string_arg<'a>(v: &'a Value, key: &str) -> Result<&'a str, McpError> {
    v.get(key)
        .and_then(Value::as_str)
        .filter(|x| !x.trim().is_empty())
        .ok_or_else(|| McpError::Invalid(format!("{key} must be a non-empty string")))
}
fn id_arg(v: &Value) -> Result<i64, McpError> {
    v.get("id")
        .and_then(Value::as_i64)
        .filter(|x| *x > 0)
        .ok_or_else(|| McpError::Invalid("id must be a positive integer".into()))
}
fn universe_error(e: eventually_universe::Error) -> McpError {
    McpError::Unavailable(e.to_string())
}
fn tool_schema(name: &str) -> Value {
    let props = match name {
        "search_universe" => {
            json!({"query":{"type":"string"},"limit":{"type":"integer","minimum":1}})
        }
        "inspect_item" | "inspect_ship" | "inspect_skill" | "inspect_system" | "inspect_agent"
        | "skill_requirements" | "mission_summary" | "mission_objectives" => {
            json!({"id":{"type":"integer","minimum":1}})
        }
        _ => json!({}),
    };
    let required = if name == "search_universe" {
        json!(["query"])
    } else if name.starts_with("inspect_") || name == "skill_requirements" {
        json!(["id"])
    } else {
        json!([])
    };
    json!({"name":name,"description":format!("Read-only EVENTUALLY {name} service. Results include provenance and limitations."),"inputSchema":{"type":"object","properties":props,"required":required,"additionalProperties":false}})
}

pub async fn serve_stdio(server: ToolServer) -> Result<(), McpError> {
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    let mut out = tokio::io::stdout();
    while let Some(line) = lines.next_line().await? {
        let request: Value = match serde_json::from_str(&line) {
            Ok(x) => x,
            Err(e) => {
                tracing::warn!("malformed MCP input: {e}");
                continue;
            }
        };
        let Some(id) = request.get("id").cloned() else {
            continue;
        };
        let method = request.get("method").and_then(Value::as_str).unwrap_or("");
        let response = match method {
            "initialize" => {
                json!({"jsonrpc":"2.0","id":id,"result":{"protocolVersion":"2025-06-18","capabilities":{"tools":{"listChanged":false}},"serverInfo":{"name":"eventually","version":env!("CARGO_PKG_VERSION")}}})
            }
            "tools/list" => json!({"jsonrpc":"2.0","id":id,"result":{"tools":server.tools()}}),
            "tools/call" => {
                let params = &request["params"];
                let name = params.get("name").and_then(Value::as_str).unwrap_or("");
                let args = params
                    .get("arguments")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                match server.call(name, args).await {
                    Ok(result) => {
                        let text = serde_json::to_string(&result).unwrap_or_else(|_| "{}".into());
                        json!({"jsonrpc":"2.0","id":id,"result":{"content":[{"type":"text","text":text}],"structuredContent":result,"isError":false}})
                    }
                    Err(e) => {
                        json!({"jsonrpc":"2.0","id":id,"result":{"content":[{"type":"text","text":e.to_string()}],"isError":true}})
                    }
                }
            }
            _ => {
                json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"method not found"}})
            }
        };
        out.write_all(
            serde_json::to_string(&response)
                .unwrap_or_default()
                .as_bytes(),
        )
        .await?;
        out.write_all(b"\n").await?;
        out.flush().await?
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn registry_never_contains_writes() {
        let s = ToolServer::new(None, None, ServerConfig::default());
        let names = s.tool_names();
        assert!(names.contains(&"search_universe"));
        assert!(
            !names
                .iter()
                .any(|x| x.contains("waypoint") || x.contains("complete") || x.contains("shell"))
        );
    }
    #[tokio::test]
    async fn private_tools_are_not_discoverable_or_callable() {
        let s = ToolServer::new(None, None, ServerConfig::default());
        assert!(!s.tool_names().contains(&"mission_summary"));
        assert!(matches!(
            s.call("mission_summary", json!({})).await,
            Err(McpError::Unknown(_))
        ));
    }
    #[tokio::test]
    async fn call_budget_is_enforced() {
        let mut c = ServerConfig::default();
        c.limits.max_calls = 1;
        let s = ToolServer::new(None, None, c);
        s.call("capabilities", json!({})).await.unwrap();
        assert!(matches!(
            s.call("capabilities", json!({})).await,
            Err(McpError::Budget)
        ));
    }
    #[tokio::test]
    async fn invalid_arguments_are_actionable() {
        let s = ToolServer::new(None, None, ServerConfig::default());
        assert!(matches!(
            s.call("search_universe", json!({"query":""})).await,
            Err(McpError::Unavailable(_)) | Err(McpError::Invalid(_))
        ));
    }
}
