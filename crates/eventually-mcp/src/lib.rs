//! Bounded, read-only MCP facade over EVENTUALLY local services.
//! Stdout is owned by the protocol; diagnostics use tracing/stderr.

use eventually_history::ObservationKind;
use eventually_mining::{
    CubicMetres, Isk, Ore, OreMix, Percent, PlanInput, ResourceCategory, Seconds,
};
use eventually_navigation::{
    Connection, Constraints, Graph, Observation as NavObservation, RiskWeights, Strategy, System,
};
use eventually_storage::Storage;
use eventually_universe::UniverseDb;
use rust_decimal::Decimal;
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
    PrivateHistory,
    PrivateFittings,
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
                "blueprint_search",
                "blueprint_inspect",
            ])
        }
        if self
            .config
            .capabilities
            .contains(&Capability::PrivateFittings)
        {
            x.extend(["fitting_list", "fitting_inspect"])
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
        if self
            .config
            .capabilities
            .contains(&Capability::LocalAnalytics)
        {
            x.extend([
                "route_calculate",
                "nearby_systems",
                "system_intelligence",
                "mining_plan",
                "mining_upgrades",
                "activity_candidates",
                "operation_plan",
                "operation_compare",
                "operation_explain",
                "manufacturing_requirements",
                "manufacturing_cost",
                "manufacturing_profit",
                "manufacturing_schedule",
                "market_coverage",
                "market_quote",
                "market_compare",
                "market_discover",
                "trade_scan",
                "trade_basket",
                "acquisition_quote",
                "mining_rank",
                "manufacturing_candidates",
            ])
        }
        if self
            .config
            .capabilities
            .contains(&Capability::PrivateWallet)
        {
            x.extend([
                "character_summary",
                "character_wallet_summary",
                "wallet_history",
            ])
        }
        if self
            .config
            .capabilities
            .contains(&Capability::PrivateSkills)
        {
            x.extend(["character_skills", "skill_history"])
        }
        if self
            .config
            .capabilities
            .contains(&Capability::PrivateMining)
        {
            x.push("mining_history")
        }
        if self
            .config
            .capabilities
            .contains(&Capability::PrivateHistory)
        {
            x.extend([
                "history_summary",
                "activity_sessions",
                "career_events",
                "operation_history",
            ])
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
        if matches!(
            name,
            "character_summary" | "character_wallet_summary" | "wallet_history"
        ) {
            self.require(Capability::PrivateWallet)?;
            return self.private_history(name, args).await;
        }
        if matches!(name, "fitting_list" | "fitting_inspect") {
            self.require(Capability::PrivateFittings)?;
            return self.fittings(name, args).await;
        }
        if matches!(name, "character_skills" | "skill_history") {
            self.require(Capability::PrivateSkills)?;
            return self.private_history(name, args).await;
        }
        if name == "mining_history" {
            self.require(Capability::PrivateMining)?;
            return self.private_history(name, args).await;
        }
        if matches!(
            name,
            "history_summary" | "activity_sessions" | "career_events" | "operation_history"
        ) {
            self.require(Capability::PrivateHistory)?;
            return self.private_history(name, args).await;
        }
        if matches!(
            name,
            "route_calculate" | "nearby_systems" | "system_intelligence"
        ) {
            self.require(Capability::LocalAnalytics)?;
            return self.navigation(name, args).await;
        }
        if matches!(name, "mining_plan" | "mining_upgrades") {
            self.require(Capability::LocalAnalytics)?;
            return self.mining(name, args);
        }
        if matches!(
            name,
            "market_coverage"
                | "market_quote"
                | "market_compare"
                | "market_discover"
                | "trade_scan"
                | "trade_basket"
                | "acquisition_quote"
                | "mining_rank"
                | "manufacturing_candidates"
        ) {
            self.require(Capability::LocalAnalytics)?;
            return self.market(name, args).await;
        }
        if matches!(
            name,
            "activity_candidates" | "operation_plan" | "operation_compare" | "operation_explain"
        ) {
            self.require(Capability::LocalAnalytics)?;
            return self.operations(name, args);
        }
        if matches!(
            name,
            "manufacturing_requirements"
                | "manufacturing_cost"
                | "manufacturing_profit"
                | "manufacturing_schedule"
        ) {
            self.require(Capability::LocalAnalytics)?;
            return self.industry(name, args);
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
            "blueprint_search" => {
                let q = string_arg(&args, "query")?;
                let limit = args
                    .get("limit")
                    .and_then(Value::as_u64)
                    .unwrap_or(10)
                    .min(self.config.limits.max_search_results as u64)
                    as u32;
                Ok(env(
                    json!(
                        db.search_blueprints(q, limit)
                            .await
                            .map_err(universe_error)?
                    ),
                    "official SDE",
                ))
            }
            "blueprint_inspect" => {
                let id = id_arg(&args)?;
                let rows = db.blueprint_materials(id).await.map_err(universe_error)?;
                if rows.is_empty() {
                    return Err(McpError::Invalid(format!("blueprint {id} not found")));
                }
                let mut e = env(json!(rows), "official SDE");
                e.unsupported.extend([
                    "research, invention, reactions".into(),
                    "facility-specific modifiers without explicit inputs".into(),
                ]);
                Ok(e)
            }
            _ => Err(McpError::Unknown(name.into())),
        }
    }
    fn industry(&self, name: &str, args: Value) -> Result<Envelope, McpError> {
        use eventually_industry::{Modifiers, ProposedJob, Recipe};
        let recipe: Recipe = serde_json::from_value(
            args.get("recipe")
                .cloned()
                .ok_or_else(|| McpError::Invalid("recipe is required".into()))?,
        )
        .map_err(|e| McpError::Invalid(e.to_string()))?;
        let runs = args
            .get("runs")
            .and_then(Value::as_u64)
            .unwrap_or(1)
            .clamp(1, 100_000) as u32;
        let mut e = match name {
            "manufacturing_requirements" => env(
                json!(
                    eventually_industry::requirements(&recipe, runs, Modifiers::default())
                        .map_err(|e| McpError::Invalid(e.to_string()))?
                ),
                "deterministic ordinary-manufacturing service",
            ),
            "manufacturing_cost" => {
                let eiv = decimal_arg(&args, "estimated_item_value")?;
                let index = decimal_arg(&args, "system_cost_index")?;
                env(
                    json!(
                        eventually_industry::installation_cost(
                            eiv,
                            index,
                            Decimal::ZERO,
                            Decimal::ZERO
                        )
                        .map_err(|e| McpError::Invalid(e.to_string()))?
                    ),
                    "deterministic installation-cost service",
                )
            }
            "manufacturing_profit" => {
                let get = |k| decimal_arg(&args, k);
                env(
                    json!(
                        eventually_industry::profitability(
                            get("material_opportunity_cost")?,
                            get("acquisition_cost")?,
                            get("installation_cost")?,
                            get("gross_proceeds")?,
                            get("sales_costs")?,
                            args.get("duration_seconds")
                                .and_then(Value::as_u64)
                                .unwrap_or(0)
                        )
                        .map_err(|e| McpError::Invalid(e.to_string()))?
                    ),
                    "deterministic industry finance service",
                )
            }
            "manufacturing_schedule" => {
                let jobs: Vec<ProposedJob> =
                    serde_json::from_value(args.get("jobs").cloned().unwrap_or_else(|| json!([])))
                        .map_err(|x| McpError::Invalid(x.to_string()))?;
                env(
                    json!(
                        eventually_industry::schedule(
                            &jobs,
                            args.get("slots")
                                .and_then(Value::as_u64)
                                .unwrap_or(1)
                                .clamp(1, 64) as u16,
                            args.get("deadline_seconds").and_then(Value::as_u64)
                        )
                        .map_err(|x| McpError::Invalid(x.to_string()))?
                    ),
                    "deterministic bounded earliest-finish scheduler",
                )
            }
            _ => return Err(McpError::Unknown(name.into())),
        };
        e.assumptions.push("ordinary manufacturing; modifiers default to neutral unless represented by the request".into());
        e.unsupported
            .push("job installation/delivery and market mutations".into());
        Ok(e)
    }
    async fn market(&self, name: &str, args: Value) -> Result<Envelope, McpError> {
        use eventually_market::DiscoveryConstraints;
        let storage = self
            .storage
            .as_ref()
            .ok_or_else(|| McpError::Unavailable("market snapshot storage unavailable".into()))?;
        let coverage = storage.market_coverage().await.map_err(storage_error)?;
        if name == "market_coverage" {
            let mut e = env(
                json!(coverage),
                "atomically activated cached ESI market snapshots",
            );
            e.freshness = "per_snapshot";
            e.completeness = "reported_per_region";
            return Ok(e);
        }
        let type_ids: Vec<i64> = args
            .get("type_ids")
            .and_then(Value::as_array)
            .map(|x| {
                x.iter()
                    .filter_map(Value::as_i64)
                    .take(self.config.limits.max_search_results)
                    .collect()
            })
            .unwrap_or_else(|| {
                args.get("type_id")
                    .and_then(Value::as_i64)
                    .into_iter()
                    .collect()
            });
        let regions: Vec<i64> = args
            .get("region_ids")
            .and_then(Value::as_array)
            .map(|x| x.iter().filter_map(Value::as_i64).take(16).collect())
            .unwrap_or_default();
        let order_limit = args
            .get("order_limit")
            .and_then(Value::as_u64)
            .unwrap_or(100_000)
            .clamp(1, 250_000) as usize;
        let orders = storage
            .market_orders(&regions, &type_ids, order_limit)
            .await
            .map_err(storage_error)?;
        if orders.is_empty() {
            return Err(McpError::Unavailable(
                "no matching active snapshot; refresh the region explicitly in EVENTUALLY".into(),
            ));
        }
        if matches!(name, "market_quote" | "acquisition_quote") {
            let requests: Vec<(i64, u64)> =
                if let Some(lines) = args.get("items").and_then(Value::as_array) {
                    lines
                        .iter()
                        .filter_map(|x| {
                            Some((x.get("type_id")?.as_i64()?, x.get("quantity")?.as_u64()?))
                        })
                        .take(self.config.limits.max_search_results)
                        .collect()
                } else {
                    vec![(
                        args.get("type_id")
                            .and_then(Value::as_i64)
                            .ok_or_else(|| McpError::Invalid("type_id is required".into()))?,
                        args.get("quantity")
                            .and_then(Value::as_u64)
                            .unwrap_or(1)
                            .clamp(1, 1_000_000_000),
                    )]
                };
            let quote = eventually_market::acquisition_quote(
                &requests,
                &orders,
                args.get("single_station")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
            );
            let mut e = env(
                json!(quote),
                "active cached ESI snapshot + deterministic acquisition service",
            );
            e.completeness = if quote.complete {
                "requested_quantities_filled"
            } else {
                "missing_quantities"
            };
            e.warnings
                .push("observed orders may change; inaccessible structures are excluded".into());
            return Ok(e);
        }
        if name == "market_compare" {
            let mut rows: std::collections::BTreeMap<i64, (Option<Decimal>, Option<Decimal>)> =
                std::collections::BTreeMap::new();
            for x in &orders {
                let pair = rows.entry(x.region_id).or_default();
                match x.order.side {
                    eventually_market::Side::Sell => {
                        pair.0 = Some(pair.0.map_or(x.order.price.0, |p| p.min(x.order.price.0)))
                    }
                    eventually_market::Side::Buy => {
                        pair.1 = Some(pair.1.map_or(x.order.price.0, |p| p.max(x.order.price.0)))
                    }
                }
            }
            return Ok(env(json!(rows), "active cached ESI snapshots"));
        }
        if name == "mining_rank" {
            let mut rows:Vec<_>=orders.iter().filter(|x|x.order.side==eventually_market::Side::Buy&&x.unit_volume.0>Decimal::ZERO).map(|x|json!({"type_id":x.type_id,"region_id":x.region_id,"location_id":x.order.location_id,"isk_per_m3":x.order.price.0/x.unit_volume.0,"available":x.order.remaining})).collect();
            rows.sort_by(|a, b| {
                b["isk_per_m3"]
                    .to_string()
                    .cmp(&a["isk_per_m3"].to_string())
            });
            rows.truncate(self.config.limits.max_search_results);
            let mut e = env(
                json!(rows),
                "active cached ESI snapshots + SDE volume supplied at import",
            );
            e.warnings
                .push("availability of asteroid resources is not inferred".into());
            return Ok(e);
        }
        let db = self.universe.as_ref().ok_or_else(|| {
            McpError::Unavailable(
                "market discovery requires the installed SDE for constrained routes".into(),
            )
        })?;
        let systems = db
            .navigation_systems()
            .await
            .map_err(universe_error)?
            .into_iter()
            .map(|(s, stations)| System {
                id: s.id,
                name: s.name,
                constellation_id: s.constellation_id,
                region_id: s.region_id,
                security: s.security_status,
                npc_stations: stations,
            });
        let connections = db
            .stargate_connections()
            .await
            .map_err(universe_error)?
            .into_iter()
            .map(|x| Connection {
                from: x.from_system_id,
                to: x.to_system_id,
            });
        let graph =
            Graph::new(systems, connections).map_err(|e| McpError::Unavailable(e.to_string()))?;
        let maximum_jumps = args
            .get("maximum_jumps")
            .and_then(Value::as_u64)
            .unwrap_or(100)
            .clamp(1, 1000) as u16;
        let highsec_only = args
            .get("highsec_only")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let seconds_per_jump = args
            .get("seconds_per_jump")
            .and_then(Value::as_u64)
            .unwrap_or(60)
            .clamp(1, 3600);
        let locations: Vec<_> = orders
            .iter()
            .filter_map(|x| {
                x.order
                    .system_id
                    .map(|system| (x.order.location_id, system))
            })
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let route_budget = self
            .config
            .limits
            .max_search_results
            .saturating_mul(self.config.limits.max_search_results)
            .clamp(1, 10_000);
        let routes = market_routes(
            &graph,
            &locations,
            maximum_jumps,
            highsec_only,
            seconds_per_jump,
            route_budget,
        );
        let opportunities = eventually_market::discover(
            &orders,
            &coverage,
            &DiscoveryConstraints {
                capital: eventually_mining::Isk(decimal_arg_default(
                    &args,
                    "capital_isk",
                    100_000_000,
                )?),
                reserve: eventually_mining::Isk(decimal_arg_default(&args, "reserve_isk", 0)?),
                cargo: eventually_mining::CubicMetres(decimal_arg_default(&args, "cargo_m3", 400)?),
                sales_tax: eventually_mining::Percent(decimal_arg_default(
                    &args,
                    "sales_tax_percent",
                    8,
                )?),
                hauling_per_jump: eventually_mining::Isk(decimal_arg_default(
                    &args,
                    "hauling_per_jump_isk",
                    0,
                )?),
                minimum_profit: eventually_mining::Isk(decimal_arg_default(
                    &args,
                    "minimum_profit_isk",
                    0,
                )?),
                max_candidates: self.config.limits.max_search_results,
                require_complete: true,
            },
            |a, b| routes.get(&(a, b)).copied(),
        );
        if name == "trade_basket" {
            let candidates: Vec<_> = opportunities
                .iter()
                .map(|x| eventually_market::Candidate {
                    type_id: x.type_id,
                    name: x.type_id.to_string(),
                    route_key: format!(
                        "{}:{}>{}:{}",
                        x.acquisition_region_id,
                        x.acquisition_location_id,
                        x.sale_region_id,
                        x.sale_location_id
                    ),
                    quantity: x.quantity,
                    unit_volume: eventually_mining::CubicMetres(if x.quantity > 0 {
                        x.cargo.0 / Decimal::from(x.quantity)
                    } else {
                        Decimal::ZERO
                    }),
                    buy_unit: x
                        .acquisition
                        .weighted_price
                        .unwrap_or(eventually_mining::Isk(Decimal::ZERO)),
                    sell_unit: x
                        .sale
                        .weighted_price
                        .unwrap_or(eventually_mining::Isk(Decimal::ZERO)),
                    net_profit: x.net_profit,
                    required_capital: x.acquisition.gross,
                    cargo: x.cargo,
                    jumps: x.route.jumps,
                    complete: x.complete,
                    consumed_orders: x
                        .acquisition
                        .consumed
                        .iter()
                        .chain(&x.sale.consumed)
                        .copied()
                        .collect(),
                })
                .collect();
            return Ok(env(
                json!(eventually_market::optimize_basket(
                    &candidates,
                    eventually_mining::Isk(decimal_arg_default(&args, "capital_isk", 100_000_000)?),
                    eventually_mining::CubicMetres(decimal_arg_default(&args, "cargo_m3", 400)?)
                )),
                "cached snapshot discovery + route-compatible basket heuristic",
            ));
        }
        let mut e = env(
            json!(opportunities),
            "active cached ESI snapshots + deterministic market execution + official SDE stargate graph",
        );
        e.assumptions.push(format!(
            "routes are static stargates; maximum {maximum_jumps} jumps; highsec_only={highsec_only}"
        ));
        e.unsupported
            .push("live refresh and market mutations".into());
        Ok(e)
    }
    fn require(&self, c: Capability) -> Result<(), McpError> {
        self.config
            .capabilities
            .contains(&c)
            .then_some(())
            .ok_or(McpError::Permission(c))
    }
    async fn fittings(&self, name: &str, args: Value) -> Result<Envelope, McpError> {
        let character = self
            .config
            .character_id
            .ok_or(McpError::Permission(Capability::PrivateFittings))?;
        let storage = self
            .storage
            .as_ref()
            .ok_or_else(|| McpError::Unavailable("local storage unavailable".into()))?;
        let mut rows = storage
            .fittings(Some(character), false)
            .await
            .map_err(storage_error)?;
        if name == "fitting_inspect" {
            let id = id_arg(&args)?;
            rows.retain(|x| x.id == id);
            if rows.is_empty() {
                return Err(McpError::Invalid(format!(
                    "fitting {id} not found for active character"
                )));
            }
        }
        let mut e = env(
            json!(rows.into_iter().take(50).collect::<Vec<_>>()),
            "local character-partitioned fitting profiles",
        );
        e.unsupported
            .push("MCP fitting mutation and in-game fitting changes".into());
        Ok(e)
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
    async fn private_history(&self, name: &str, args: Value) -> Result<Envelope, McpError> {
        let character = self
            .config
            .character_id
            .ok_or(McpError::Permission(Capability::PrivateHistory))?;
        let storage = self
            .storage
            .as_ref()
            .ok_or_else(|| McpError::Unavailable("local storage unavailable".into()))?;
        let days = args
            .get("days")
            .and_then(Value::as_i64)
            .unwrap_or(30)
            .clamp(1, 3650);
        let since = eventually_storage::unix_now().saturating_sub(days * 86_400);
        let data = match name {
            "activity_sessions" => json!(
                storage
                    .activity_sessions(character, 100)
                    .await
                    .map_err(storage_error)?
            ),
            "career_events" => json!(
                storage
                    .career_events(Some(character), since, 100)
                    .await
                    .map_err(storage_error)?
            ),
            "wallet_history" | "character_wallet_summary" => json!(
                storage
                    .observations(
                        Some(character),
                        Some(ObservationKind::WalletBalance),
                        since,
                        200
                    )
                    .await
                    .map_err(storage_error)?
            ),
            "character_skills" | "skill_history" => json!(
                storage
                    .observations(
                        Some(character),
                        Some(ObservationKind::TotalSkillPoints),
                        since,
                        200
                    )
                    .await
                    .map_err(storage_error)?
            ),
            "mining_history" => {
                json!({"observations":storage.observations(Some(character),Some(ObservationKind::MiningLedger),since,200).await.map_err(storage_error)?,"ledger":storage.mining_ledger(character).await.map_err(storage_error)?})
            }
            "operation_history" => json!(
                storage
                    .operation_plans(character, false)
                    .await
                    .map_err(storage_error)?
                    .into_iter()
                    .take(50)
                    .collect::<Vec<_>>()
            ),
            "character_summary" => {
                json!({"character_id":character,"wallet":storage.observations(Some(character),Some(ObservationKind::WalletBalance),since,1).await.map_err(storage_error)?,"location":storage.observations(Some(character),Some(ObservationKind::Location),since,1).await.map_err(storage_error)?,"ship":storage.observations(Some(character),Some(ObservationKind::Ship),since,1).await.map_err(storage_error)?})
            }
            _ => {
                json!({"events":storage.career_events(Some(character),since,50).await.map_err(storage_error)?,"sessions":storage.activity_sessions(character,20).await.map_err(storage_error)?})
            }
        };
        let mut envelope = env(data, "local character-partitioned history");
        envelope.completeness = "observed_samples_only";
        envelope.warnings.push(
            "sparse observations do not imply continuous activity or exact event time".into(),
        );
        Ok(envelope)
    }
    async fn navigation(&self, name: &str, args: Value) -> Result<Envelope, McpError> {
        let db = self
            .universe
            .as_ref()
            .ok_or_else(|| McpError::Unavailable("SDE not installed".into()))?;
        if name == "system_intelligence" {
            let id = id_arg(&args)?;
            let rows = self
                .storage
                .as_ref()
                .ok_or_else(|| McpError::Unavailable("storage unavailable".into()))?
                .activity_history(id, 0)
                .await
                .map_err(storage_error)?;
            let mut e = env(
                json!(rows.into_iter().take(100).collect::<Vec<_>>()),
                "cached public ESI observations",
            );
            e.warnings
                .push("aggregate reports do not identify players or prove safety".into());
            return Ok(e);
        }
        let origin = args
            .get("origin_id")
            .and_then(Value::as_i64)
            .ok_or_else(|| McpError::Invalid("origin_id must be an integer".into()))?;
        if name == "nearby_systems" {
            let jumps = args
                .get("jumps")
                .and_then(Value::as_u64)
                .unwrap_or(5)
                .clamp(1, 20) as usize;
            return Ok(env(
                json!(
                    db.within_jumps(origin, jumps)
                        .await
                        .map_err(universe_error)?
                ),
                "official SDE stargate graph",
            ));
        }
        let destination = args
            .get("destination_id")
            .and_then(Value::as_i64)
            .ok_or_else(|| McpError::Invalid("destination_id must be an integer".into()))?;
        let systems = db
            .navigation_systems()
            .await
            .map_err(universe_error)?
            .into_iter()
            .map(|(s, stations)| System {
                id: s.id,
                name: s.name,
                constellation_id: s.constellation_id,
                region_id: s.region_id,
                security: s.security_status,
                npc_stations: stations,
            });
        let connections = db
            .stargate_connections()
            .await
            .map_err(universe_error)?
            .into_iter()
            .map(|x| Connection {
                from: x.from_system_id,
                to: x.to_system_id,
            });
        let graph =
            Graph::new(systems, connections).map_err(|e| McpError::Unavailable(e.to_string()))?;
        let constraints = Constraints {
            maximum_jumps: args
                .get("maximum_jumps")
                .and_then(Value::as_u64)
                .unwrap_or(100)
                .clamp(1, 1000) as u16,
            highsec_only: args
                .get("highsec_only")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            ..Constraints::default()
        };
        let route = graph
            .route(
                origin,
                destination,
                &constraints,
                Strategy::Shortest,
                &std::collections::HashMap::<i64, NavObservation>::new(),
                RiskWeights::default(),
            )
            .map_err(|e| McpError::Unavailable(e.to_string()))?;
        let mut e = env(
            json!(route),
            "official SDE stargate graph + deterministic navigation engine",
        );
        e.warnings
            .push("static stargates only; route safety is not guaranteed".into());
        Ok(e)
    }
    fn mining(&self, name: &str, args: Value) -> Result<Envelope, McpError> {
        let decimal = |key: &str| {
            args.get(key)
                .and_then(Value::as_f64)
                .and_then(Decimal::from_f64_retain)
                .ok_or_else(|| McpError::Invalid(format!("{key} must be a number")))
        };
        if name == "mining_upgrades" {
            let comparison = eventually_mining::compare_upgrade(
                CubicMetres(decimal("current_hourly_m3")?),
                decimal("current_multiplier")?,
                decimal("proposed_multiplier")?,
                decimal("isk_per_m3")?,
                Isk(decimal("cost_isk")?),
                args.get("skills_met")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                None,
            )
            .map_err(|e| McpError::Invalid(e.to_string()))?;
            return Ok(env(
                json!({"yield_gain_percent":comparison.yield_gain.0,"acquisition_cost_isk":comparison.acquisition_cost.0,"additional_revenue_per_hour_isk":comparison.additional_revenue_per_hour.0,"payback_seconds":comparison.payback.map(|x|x.0),"skills_met":comparison.skills_met,"fitting_feasibility":comparison.fitting_feasibility}),
                "deterministic mining engine",
            ));
        }
        let duration = args
            .get("duration_seconds")
            .and_then(Value::as_u64)
            .ok_or_else(|| McpError::Invalid("duration_seconds must be an integer".into()))?;
        let ore = Ore {
            type_id: args
                .get("ore_type_id")
                .and_then(Value::as_i64)
                .ok_or_else(|| McpError::Invalid("ore_type_id must be an integer".into()))?,
            name: string_arg(&args, "ore_name")?.into(),
            category: ResourceCategory::AsteroidOre,
            unit_volume: CubicMetres(decimal("unit_volume_m3")?),
            portion_size: 1,
            compressed: None,
            reprocessing: vec![],
        };
        let plan = eventually_mining::plan_session(&PlanInput {
            duration: Seconds(duration),
            travel: Seconds(
                args.get("travel_seconds")
                    .and_then(Value::as_u64)
                    .unwrap_or(0),
            ),
            unload: Seconds(
                args.get("unload_seconds")
                    .and_then(Value::as_u64)
                    .unwrap_or(0),
            ),
            uptime: Percent(decimal("uptime_percent")?),
            hold: CubicMetres(decimal("hold_m3")?),
            yield_per_minute: CubicMetres(decimal("yield_m3_per_minute")?),
            ores: vec![OreMix {
                ore,
                fraction: Percent(Decimal::ONE_HUNDRED),
                unit_price: Isk(decimal("unit_price_isk")?),
            }],
            sales_tax: Percent(
                args.get("sales_tax_percent")
                    .and_then(Value::as_f64)
                    .and_then(Decimal::from_f64_retain)
                    .unwrap_or_default(),
            ),
            facility_fee: Percent(Decimal::ZERO),
        })
        .map_err(|e| McpError::Invalid(e.to_string()))?;
        let mut e = env(
            json!({"mined_volume_m3":plan.mined_volume.0,"ores":plan.ores.into_iter().map(|x|json!({"type_id":x.type_id,"name":x.name,"quantity":x.quantity,"volume_m3":x.volume.0,"gross_isk":x.gross.0})).collect::<Vec<_>>(),"mining_seconds":plan.mining_time.0,"unloading_trips":plan.unloading_trips,"gross_isk":plan.gross.0,"net_isk":plan.net.0,"isk_per_hour":plan.isk_per_hour.0,"assumptions":plan.assumptions}),
            "deterministic mining engine",
        );
        e.warnings.push("prices and fitting/yield inputs are caller-supplied; no live resource availability is inferred".into());
        Ok(e)
    }
    fn operations(&self, name: &str, args: Value) -> Result<Envelope, McpError> {
        let request: eventually_planner::PlanningRequest = serde_json::from_value(
            args.get("request")
                .cloned()
                .ok_or_else(|| McpError::Invalid("request is required".into()))?,
        )
        .map_err(|e| McpError::Invalid(format!("invalid request: {e}")))?;
        let candidates: Vec<eventually_planner::ActivityCandidate> = serde_json::from_value(
            args.get("candidates")
                .cloned()
                .ok_or_else(|| McpError::Invalid("candidates are required".into()))?,
        )
        .map_err(|e| McpError::Invalid(format!("invalid candidates: {e}")))?;
        if candidates.len() > self.config.limits.max_search_results {
            return Err(McpError::Invalid(format!(
                "candidate count exceeds {}",
                self.config.limits.max_search_results
            )));
        }
        let data = if name == "activity_candidates" {
            json!(
                eventually_planner::score(candidates, &request)
                    .map_err(|e| McpError::Invalid(e.to_string()))?
            )
        } else {
            json!(
                eventually_planner::plan(
                    request,
                    candidates,
                    self.config.limits.max_search_results
                )
                .map_err(|e| McpError::Invalid(e.to_string()))?
            )
        };
        let mut e = env(
            data,
            "deterministic cross-activity planner over supplied engine results",
        );
        e.assumptions.push("candidate inputs must originate from supported deterministic services or explicit user overrides".into());
        e.warnings.push("preference scores are not success probabilities; plans are proposals, not observed activity".into());
        e.unsupported
            .push("live resource discovery and guaranteed speculative order fills".into());
        Ok(e)
    }
}

fn market_routes(
    graph: &Graph,
    locations: &[(i64, i64)],
    maximum_jumps: u16,
    highsec_only: bool,
    seconds_per_jump: u64,
    budget: usize,
) -> std::collections::HashMap<(i64, i64), eventually_market::RouteMetric> {
    let constraints = Constraints {
        maximum_jumps,
        highsec_only,
        ..Constraints::default()
    };
    let mut routes = std::collections::HashMap::new();
    let mut evaluated = 0;
    for &(from_location, from_system) in locations {
        for &(to_location, to_system) in locations {
            if evaluated >= budget {
                return routes;
            }
            evaluated += 1;
            if let Ok(route) = graph.route(
                from_system,
                to_system,
                &constraints,
                Strategy::Shortest,
                &std::collections::HashMap::new(),
                RiskWeights::default(),
            ) {
                let jumps = u16::try_from(route.jumps).unwrap_or(u16::MAX);
                routes.insert(
                    (from_location, to_location),
                    eventually_market::RouteMetric {
                        jumps,
                        seconds: u64::from(jumps).saturating_mul(seconds_per_jump),
                        allowed: true,
                    },
                );
            }
        }
    }
    routes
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
fn decimal_arg(v: &Value, key: &str) -> Result<Decimal, McpError> {
    let value = v
        .get(key)
        .ok_or_else(|| McpError::Invalid(format!("{key} is required")))?;
    if let Some(n) = value.as_f64() {
        Decimal::from_f64_retain(n)
            .ok_or_else(|| McpError::Invalid(format!("{key} is not a finite decimal")))
    } else if let Some(s) = value.as_str() {
        s.parse()
            .map_err(|_| McpError::Invalid(format!("{key} is not a decimal")))
    } else {
        Err(McpError::Invalid(format!(
            "{key} must be a number or decimal string"
        )))
    }
}
fn decimal_arg_default(v: &Value, key: &str, default: i64) -> Result<Decimal, McpError> {
    if v.get(key).is_none() {
        Ok(Decimal::from(default))
    } else {
        decimal_arg(v, key)
    }
}
fn universe_error(e: eventually_universe::Error) -> McpError {
    McpError::Unavailable(e.to_string())
}
fn storage_error(e: eventually_storage::StorageError) -> McpError {
    McpError::Unavailable(e.to_string())
}
fn tool_schema(name: &str) -> Value {
    let props = match name {
        "search_universe" => {
            json!({"query":{"type":"string"},"limit":{"type":"integer","minimum":1}})
        }
        "inspect_item" | "inspect_ship" | "inspect_skill" | "inspect_system" | "inspect_agent"
        | "blueprint_inspect" | "skill_requirements" | "mission_summary" | "mission_objectives"
        | "fitting_inspect" => {
            json!({"id":{"type":"integer","minimum":1}})
        }
        "route_calculate" => {
            json!({"origin_id":{"type":"integer"},"destination_id":{"type":"integer"},"maximum_jumps":{"type":"integer","minimum":1},"highsec_only":{"type":"boolean"}})
        }
        "activity_candidates" | "operation_plan" | "operation_compare" | "operation_explain" => {
            json!({"request":{"type":"object"},"candidates":{"type":"array","items":{"type":"object"}}})
        }
        "blueprint_search" => {
            json!({"query":{"type":"string"},"limit":{"type":"integer","minimum":1}})
        }
        "manufacturing_requirements" => {
            json!({"recipe":{"type":"object"},"runs":{"type":"integer","minimum":1}})
        }
        "manufacturing_cost" => {
            json!({"recipe":{"type":"object"},"estimated_item_value":{"type":["number","string"]},"system_cost_index":{"type":["number","string"]}})
        }
        "manufacturing_profit" => {
            json!({"recipe":{"type":"object"},"material_opportunity_cost":{"type":["number","string"]},"acquisition_cost":{"type":["number","string"]},"installation_cost":{"type":["number","string"]},"gross_proceeds":{"type":["number","string"]},"sales_costs":{"type":["number","string"]},"duration_seconds":{"type":"integer"}})
        }
        "manufacturing_schedule" => {
            json!({"recipe":{"type":"object"},"jobs":{"type":"array"},"slots":{"type":"integer","minimum":1},"deadline_seconds":{"type":"integer"}})
        }
        "market_quote" => {
            json!({"type_id":{"type":"integer","minimum":1},"quantity":{"type":"integer","minimum":1},"region_ids":{"type":"array","items":{"type":"integer"}},"single_station":{"type":"boolean"}})
        }
        "acquisition_quote" => {
            json!({"items":{"type":"array","items":{"type":"object"}},"region_ids":{"type":"array","items":{"type":"integer"}},"single_station":{"type":"boolean"}})
        }
        "market_compare" => {
            json!({"type_id":{"type":"integer","minimum":1},"region_ids":{"type":"array","items":{"type":"integer"}}})
        }
        "market_discover"
        | "trade_scan"
        | "trade_basket"
        | "mining_rank"
        | "manufacturing_candidates" => {
            json!({"type_ids":{"type":"array","items":{"type":"integer"}},"region_ids":{"type":"array","items":{"type":"integer"}},"capital_isk":{"type":["number","string"]},"reserve_isk":{"type":["number","string"]},"cargo_m3":{"type":["number","string"]},"sales_tax_percent":{"type":["number","string"]},"minimum_profit_isk":{"type":["number","string"]},"order_limit":{"type":"integer","minimum":1}})
        }
        "nearby_systems" => {
            json!({"origin_id":{"type":"integer"},"jumps":{"type":"integer","minimum":1,"maximum":20}})
        }
        "system_intelligence" => json!({"id":{"type":"integer","minimum":1}}),
        "mining_plan" => {
            json!({"duration_seconds":{"type":"integer","minimum":1},"travel_seconds":{"type":"integer","minimum":0},"unload_seconds":{"type":"integer","minimum":0},"uptime_percent":{"type":"number"},"hold_m3":{"type":"number"},"yield_m3_per_minute":{"type":"number"},"ore_type_id":{"type":"integer"},"ore_name":{"type":"string"},"unit_volume_m3":{"type":"number"},"unit_price_isk":{"type":"number"},"sales_tax_percent":{"type":"number"}})
        }
        "mining_upgrades" => {
            json!({"current_hourly_m3":{"type":"number"},"current_multiplier":{"type":"number"},"proposed_multiplier":{"type":"number"},"isk_per_m3":{"type":"number"},"cost_isk":{"type":"number"},"skills_met":{"type":"boolean"}})
        }
        "history_summary"
        | "wallet_history"
        | "mining_history"
        | "skill_history"
        | "activity_sessions"
        | "career_events"
        | "character_summary"
        | "character_wallet_summary"
        | "character_skills" => json!({"days":{"type":"integer","minimum":1,"maximum":3650}}),
        _ => json!({}),
    };
    let required = if name == "search_universe" {
        json!(["query"])
    } else if name == "route_calculate" {
        json!(["origin_id", "destination_id"])
    } else if name == "nearby_systems" {
        json!(["origin_id"])
    } else if name == "system_intelligence" {
        json!(["id"])
    } else if name == "mining_plan" {
        json!([
            "duration_seconds",
            "uptime_percent",
            "hold_m3",
            "yield_m3_per_minute",
            "ore_type_id",
            "ore_name",
            "unit_volume_m3",
            "unit_price_isk"
        ])
    } else if name == "mining_upgrades" {
        json!([
            "current_hourly_m3",
            "current_multiplier",
            "proposed_multiplier",
            "isk_per_m3",
            "cost_isk"
        ])
    } else if name.starts_with("inspect_")
        || name == "skill_requirements"
        || name == "fitting_inspect"
    {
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
    #[tokio::test]
    async fn private_history_requires_capability_and_character() {
        let storage = Storage::memory().await.unwrap();
        let mut config = ServerConfig::default();
        config.capabilities.insert(Capability::PrivateHistory);
        let server = ToolServer::new(None, Some(storage.clone()), config.clone());
        assert!(matches!(
            server.call("history_summary", json!({})).await,
            Err(McpError::Permission(_))
        ));
        config.character_id = Some(7);
        let server = ToolServer::new(None, Some(storage), config);
        let result = server
            .call("history_summary", json!({"days":30}))
            .await
            .unwrap();
        assert_eq!(result.completeness, "observed_samples_only");
    }
    #[tokio::test]
    async fn fitting_tools_are_opt_in_and_character_isolated() {
        let storage = Storage::memory().await.unwrap();
        let fit = eventually_fitting::Fitting {
            id: None,
            character_id: Some(7),
            name: "Venture".into(),
            ship_type_id: Some(32880),
            ship_name: "Venture".into(),
            items: Vec::new(),
            notes: String::new(),
        };
        storage
            .save_fitting(Some(7), "manual", None, &fit, "{}")
            .await
            .unwrap();
        let mut config = ServerConfig::default();
        config.capabilities.insert(Capability::PrivateFittings);
        config.character_id = Some(8);
        let server = ToolServer::new(None, Some(storage.clone()), config);
        let result = server.call("fitting_list", json!({})).await.unwrap();
        assert_eq!(result.data, json!([]));
        let mut config = ServerConfig::default();
        config.capabilities.insert(Capability::PrivateFittings);
        config.character_id = Some(7);
        let server = ToolServer::new(None, Some(storage), config);
        assert_eq!(
            server
                .call("fitting_list", json!({}))
                .await
                .unwrap()
                .data
                .as_array()
                .unwrap()
                .len(),
            1
        );
    }
    #[test]
    fn analytical_registry_has_no_writes() {
        let mut config = ServerConfig::default();
        config.capabilities.insert(Capability::PrivateHistory);
        config.character_id = Some(7);
        let names = ToolServer::new(None, None, config).tool_names();
        assert!(names.contains(&"route_calculate"));
        assert!(names.contains(&"history_summary"));
        assert!(names.contains(&"operation_plan"));
        assert!(
            !names.iter().any(|name| name.contains("start")
                || name.contains("stop")
                || name.contains("write"))
        );
    }
    #[tokio::test]
    async fn operation_plan_is_real_bounded_and_read_only() {
        use eventually_planner::{ActivityCategory, PreferenceProfile, SecurityCategory, Weights};
        let request = eventually_planner::PlanningRequest {
            duration_seconds: 3600,
            capital_isk: Decimal::from(1000),
            capital_reserve_isk: Decimal::ZERO,
            maximum_expenditure_isk: Decimal::from(1000),
            cargo_m3: Decimal::from(10),
            mining_hold_m3: Decimal::from(100),
            character_location: None,
            planning_origin: None,
            maximum_jumps: 5,
            allowed_security: BTreeSet::from([SecurityCategory::High]),
            avoided_systems: BTreeSet::new(),
            avoided_regions: BTreeSet::new(),
            return_system: None,
            allowed_activities: BTreeSet::from([ActivityCategory::Exploration]),
            preference_profile: PreferenceProfile::Balanced,
            weights: Weights::profile(PreferenceProfile::Balanced),
        };
        let candidate = eventually_planner::candidate(
            "explore:1",
            ActivityCategory::Exploration,
            "Explore nearby",
            600,
            None,
        );
        let server = ToolServer::new(None, None, ServerConfig::default());
        let result = server
            .call(
                "operation_plan",
                json!({"request":request,"candidates":[candidate]}),
            )
            .await
            .unwrap();
        assert_eq!(
            result.source,
            "deterministic cross-activity planner over supplied engine results"
        );
        assert!(result.data["expected_net_isk"].is_null());
    }
    #[tokio::test]
    async fn cached_market_tools_are_executable_and_never_refresh_network() {
        use eventually_market::{Order, OrderRange, Side, SnapshotCoverage, SnapshotOrder};
        let storage = Storage::memory().await.unwrap();
        let coverage = SnapshotCoverage {
            generation: 0,
            region_id: 10,
            observed_at: 1,
            expires_at: Some(2),
            expected_pages: 1,
            received_pages: 1,
            failed_pages: vec![],
            order_count: 1,
            complete: true,
            consistent: true,
            warning: None,
        };
        let order = SnapshotOrder {
            region_id: 10,
            type_id: 34,
            unit_volume: CubicMetres(Decimal::ONE),
            order: Order {
                id: 1,
                side: Side::Sell,
                price: Isk(Decimal::TEN),
                remaining: 10,
                minimum: 1,
                location_id: 600,
                system_id: Some(300),
                range: OrderRange::Station,
                accessible: true,
            },
        };
        storage
            .activate_market_snapshot(&coverage, &[order])
            .await
            .unwrap();
        let server = ToolServer::new(None, Some(storage), ServerConfig::default());
        assert!(server.tool_names().contains(&"market_quote"));
        let quote = server
            .call("market_quote", json!({"type_id":34,"quantity":5}))
            .await
            .unwrap();
        assert_eq!(quote.data["total_cost"], json!("50"));
        assert_eq!(
            quote.source,
            "active cached ESI snapshot + deterministic acquisition service"
        );
    }
    #[test]
    fn market_route_adapter_matches_navigation_constraints() {
        let systems = [
            System {
                id: 1,
                name: "A".into(),
                constellation_id: 1,
                region_id: 1,
                security: 0.9,
                npc_stations: 1,
            },
            System {
                id: 2,
                name: "B".into(),
                constellation_id: 1,
                region_id: 1,
                security: 0.2,
                npc_stations: 1,
            },
            System {
                id: 3,
                name: "C".into(),
                constellation_id: 1,
                region_id: 1,
                security: 0.9,
                npc_stations: 1,
            },
        ];
        let graph = Graph::new(
            systems,
            [Connection { from: 1, to: 2 }, Connection { from: 2, to: 3 }],
        )
        .unwrap();
        let locations = [(100, 1), (300, 3)];
        assert!(market_routes(&graph, &locations, 2, false, 60, 10).contains_key(&(100, 300)));
        assert!(!market_routes(&graph, &locations, 2, true, 60, 10).contains_key(&(100, 300)));
        assert!(!market_routes(&graph, &locations, 1, false, 60, 10).contains_key(&(100, 300)));
    }
}
