use crate::Page;
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    time::Duration,
};
use thiserror::Error;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum AiBackendKind {
    #[default]
    Codex,
    Mock,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AiConfig {
    pub backend: AiBackendKind,
    pub codex_executable: PathBuf,
    pub model: Option<String>,
    pub reasoning_effort: Option<String>,
    pub timeout_seconds: u64,
    pub max_line_bytes: usize,
    pub max_output_bytes: usize,
    pub web_search: Option<bool>,
    pub resume_sessions: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct McpSettings {
    pub enabled: bool,
    pub executable: Option<PathBuf>,
    pub private_capabilities: Vec<String>,
    pub max_tool_calls: usize,
    pub max_concurrent_tools: usize,
    pub max_result_bytes: usize,
    pub max_search_results: usize,
    pub tool_timeout_seconds: u64,
    pub conversation_retention_days: u16,
}
impl Default for McpSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            executable: None,
            private_capabilities: vec![],
            max_tool_calls: 12,
            max_concurrent_tools: 2,
            max_result_bytes: 32 * 1024,
            max_search_results: 20,
            tool_timeout_seconds: 15,
            conversation_retention_days: 90,
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct HistorySettings {
    pub observation_retention_days: u16,
    pub market_observation_limit: usize,
    pub system_activity_retention_days: u16,
    pub retain_detailed_financial_records: bool,
    pub local_utc_offset_seconds: i32,
}
impl Default for HistorySettings {
    fn default() -> Self {
        Self {
            observation_retention_days: 365,
            market_observation_limit: 10_000,
            system_activity_retention_days: 30,
            retain_detailed_financial_records: true,
            local_utc_offset_seconds: 0,
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PlanningSettings {
    pub default_duration_minutes: u16,
    pub preference_profile: String,
    pub capital_reserve_isk: f64,
    pub maximum_jumps: u16,
    pub allowed_activities: Vec<String>,
    pub candidate_limit: usize,
    pub timeout_seconds: u64,
    pub historical_minimum_samples: usize,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct IndustrySettings {
    /// Opt in to requesting private blueprint and character-job scopes.
    pub private_esi_enabled: bool,
    pub manufacturing_slots: u16,
    pub dependency_limit: usize,
    pub maximum_scan_items: usize,
    pub facility_material_multiplier: f64,
    pub facility_time_multiplier: f64,
    pub facility_tax_percent: f64,
}
impl Default for IndustrySettings {
    fn default() -> Self {
        Self {
            private_esi_enabled: false,
            manufacturing_slots: 1,
            dependency_limit: 500,
            maximum_scan_items: 100,
            facility_material_multiplier: 1.0,
            facility_time_multiplier: 1.0,
            facility_tax_percent: 0.0,
        }
    }
}
impl Default for PlanningSettings {
    fn default() -> Self {
        Self {
            default_duration_minutes: 90,
            preference_profile: "balanced".into(),
            capital_reserve_isk: 0.0,
            maximum_jumps: 10,
            allowed_activities: vec![
                "mining".into(),
                "trading".into(),
                "mission".into(),
                "exploration".into(),
                "progression".into(),
            ],
            candidate_limit: 50,
            timeout_seconds: 10,
            historical_minimum_samples: 3,
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct EsiSettings {
    pub base_url: String,
    pub sde_base_url: String,
    pub compatibility_date: String,
    pub user_agent: String,
    pub connect_timeout_seconds: u64,
    pub request_timeout_seconds: u64,
    pub max_concurrency: usize,
    pub max_retries: u8,
    pub context_enabled: bool,
    pub context_max_bytes: usize,
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum CredentialStorageKind {
    Keyring,
    #[default]
    SecureFile,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AuthSettings {
    pub client_id: Option<String>,
    pub redirect_uri: String,
    pub discovery_url: String,
    pub credential_storage: CredentialStorageKind,
    pub timeout_seconds: u64,
    pub private_context_enabled: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SdeSettings {
    pub base_url: String,
    pub max_line_bytes: usize,
    pub context_enabled: bool,
    pub context_max_bytes: usize,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct MiningSettings {
    pub ship_type_id: i64,
    pub module_type_id: i64,
    pub module_count: u8,
    pub hold_m3: f64,
    pub upgrade_type_id: Option<i64>,
    pub fleet_yield_bonus_percent: f64,
    pub manual_yield_m3_per_minute: Option<f64>,
    pub uptime_percent: f64,
    pub travel_seconds: u64,
    pub unload_seconds: u64,
    pub sales_tax_percent: f64,
    pub available_ore_names: Vec<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TradingSettings {
    pub budget_isk: f64,
    pub capital_reserve_isk: f64,
    pub cargo_m3: f64,
    pub maximum_jumps: u16,
    pub highsec_only: bool,
    pub minimum_profit_isk: f64,
    pub minimum_return_percent: f64,
    pub maximum_scan_items: usize,
    pub trade_hubs: Vec<i64>,
    pub sales_tax_percent: f64,
    pub broker_fee_percent: f64,
    pub hauling_cost_per_jump: f64,
    pub seconds_per_jump: u64,
    pub configured_regions: Vec<i64>,
    pub maximum_snapshot_pages: u32,
    pub maximum_retained_snapshots: usize,
    pub maximum_snapshot_orders: usize,
    pub maximum_route_evaluations: usize,
    pub maximum_scan_seconds: u64,
    pub snapshot_freshness_seconds: u64,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct NavigationSettings {
    pub default_strategy: String,
    pub maximum_jumps: u16,
    pub nearby_jumps: u16,
    pub highsec_only: bool,
    pub avoided_systems: Vec<i64>,
    pub avoided_regions: Vec<i64>,
    pub security_weight: f64,
    pub ship_kill_weight: f64,
    pub pod_kill_weight: f64,
    pub low_traffic_weight: f64,
    pub stale_penalty: f64,
    pub missing_data_penalty: f64,
    pub intelligence_retention_days: u16,
    pub seconds_per_jump: u64,
    pub waypoint_enabled: bool,
}
impl Default for NavigationSettings {
    fn default() -> Self {
        Self {
            default_strategy: "shortest".into(),
            maximum_jumps: 100,
            nearby_jumps: 5,
            highsec_only: false,
            avoided_systems: vec![],
            avoided_regions: vec![],
            security_weight: 2.,
            ship_kill_weight: 0.35,
            pod_kill_weight: 0.8,
            low_traffic_weight: 0.2,
            stale_penalty: 0.5,
            missing_data_penalty: 1.,
            intelligence_retention_days: 30,
            seconds_per_jump: 60,
            waypoint_enabled: false,
        }
    }
}
impl Default for TradingSettings {
    fn default() -> Self {
        Self {
            budget_isk: 5_000_000.,
            capital_reserve_isk: 500_000.,
            cargo_m3: 400.,
            maximum_jumps: 5,
            highsec_only: true,
            minimum_profit_isk: 10_000.,
            minimum_return_percent: 5.,
            maximum_scan_items: 50,
            trade_hubs: vec![60003760],
            sales_tax_percent: 7.5,
            broker_fee_percent: 3.,
            hauling_cost_per_jump: 0.,
            seconds_per_jump: 60,
            configured_regions: vec![],
            maximum_snapshot_pages: 32,
            maximum_retained_snapshots: 3,
            maximum_snapshot_orders: 500_000,
            maximum_route_evaluations: 2_000,
            maximum_scan_seconds: 30,
            snapshot_freshness_seconds: 900,
        }
    }
}
impl Default for MiningSettings {
    fn default() -> Self {
        Self {
            ship_type_id: 32880,
            module_type_id: 483,
            module_count: 2,
            hold_m3: 4000.0,
            upgrade_type_id: None,
            fleet_yield_bonus_percent: 0.0,
            manual_yield_m3_per_minute: None,
            uptime_percent: 85.0,
            travel_seconds: 600,
            unload_seconds: 60,
            sales_tax_percent: 3.6,
            available_ore_names: vec![],
        }
    }
}
impl Default for SdeSettings {
    fn default() -> Self {
        Self {
            base_url: "https://sde.evetech.net/tranquility/latest/".into(),
            max_line_bytes: 16 * 1024 * 1024,
            context_enabled: true,
            context_max_bytes: 4096,
        }
    }
}
impl Default for AuthSettings {
    fn default() -> Self {
        Self {
            client_id: None,
            redirect_uri: "http://localhost:8765/callback".into(),
            discovery_url: "https://login.eveonline.com/.well-known/oauth-authorization-server"
                .into(),
            credential_storage: CredentialStorageKind::SecureFile,
            timeout_seconds: 180,
            private_context_enabled: false,
        }
    }
}
impl Default for EsiSettings {
    fn default() -> Self {
        Self {
            base_url: "https://esi.evetech.net".into(),
            sde_base_url: "https://sde.evetech.net/tranquility/latest".into(),
            compatibility_date: "2026-11-19".into(),
            user_agent: format!(
                "EVENTUALLY/{} (public ESI client)",
                env!("CARGO_PKG_VERSION")
            ),
            connect_timeout_seconds: 5,
            request_timeout_seconds: 20,
            max_concurrency: 4,
            max_retries: 3,
            context_enabled: true,
            context_max_bytes: 4096,
        }
    }
}
impl Default for AiConfig {
    fn default() -> Self {
        Self {
            backend: AiBackendKind::Codex,
            codex_executable: "codex".into(),
            model: None,
            reasoning_effort: None,
            timeout_seconds: 120,
            max_line_bytes: 1024 * 1024,
            max_output_bytes: 2 * 1024 * 1024,
            web_search: None,
            resume_sessions: true,
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ThemeConfig {
    pub name: String,
    pub primary: String,
    pub muted: String,
    pub warning: String,
    pub error: String,
}
impl Default for ThemeConfig {
    fn default() -> Self {
        Self {
            name: "phosphor".into(),
            primary: "green".into(),
            muted: "dark-gray".into(),
            warning: "yellow".into(),
            error: "red".into(),
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub default_page: Page,
    pub leader: String,
    pub theme: ThemeConfig,
    pub keybindings: BTreeMap<String, String>,
    pub ai: AiConfig,
    pub esi: EsiSettings,
    pub auth: AuthSettings,
    pub sde: SdeSettings,
    pub mining: MiningSettings,
    pub trading: TradingSettings,
    pub navigation: NavigationSettings,
    pub mcp: McpSettings,
    pub history: HistorySettings,
    pub planning: PlanningSettings,
    pub industry: IndustrySettings,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            default_page: Page::Dashboard,
            leader: "space".into(),
            theme: ThemeConfig::default(),
            keybindings: BTreeMap::new(),
            ai: AiConfig::default(),
            esi: EsiSettings::default(),
            auth: AuthSettings::default(),
            sde: SdeSettings::default(),
            mining: MiningSettings::default(),
            trading: TradingSettings::default(),
            navigation: NavigationSettings::default(),
            mcp: McpSettings::default(),
            history: HistorySettings::default(),
            planning: PlanningSettings::default(),
            industry: IndustrySettings::default(),
        }
    }
}
#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("unable to read configuration: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid TOML: {0}")]
    Toml(#[from] toml::de::Error),
    #[error("invalid configuration: {0}")]
    Validation(String),
    #[error("XDG directories are unavailable")]
    NoProjectDirs,
}
impl Config {
    pub fn load(path: Option<&Path>) -> Result<Self, ConfigError> {
        let path = match path {
            Some(p) => p.to_owned(),
            None => Self::config_path()?,
        };
        if !path.exists() {
            return Ok(Self::default());
        }
        let text = std::fs::read_to_string(path)?;
        let c: Self = toml::from_str(&text)?;
        c.validate()?;
        Ok(c)
    }
    pub fn validate(&self) -> Result<(), ConfigError> {
        if self.leader.chars().count() != 1 && self.leader != "space" {
            return Err(ConfigError::Validation(
                "leader must be one character or 'space'".into(),
            ));
        }
        if self.ai.timeout_seconds == 0 {
            return Err(ConfigError::Validation(
                "AI timeout must be positive".into(),
            ));
        }
        if self.mcp.max_tool_calls == 0
            || self.mcp.max_concurrent_tools == 0
            || self.mcp.max_result_bytes < 1024
            || self.mcp.max_search_results == 0
            || self.mcp.tool_timeout_seconds == 0
        {
            return Err(ConfigError::Validation(
                "MCP budgets must be positive and result size at least 1024 bytes".into(),
            ));
        }
        if self.history.observation_retention_days == 0
            || self.history.market_observation_limit == 0
            || self.history.system_activity_retention_days == 0
        {
            return Err(ConfigError::Validation(
                "history retention values must be positive".into(),
            ));
        }
        if self.planning.default_duration_minutes == 0
            || self.planning.maximum_jumps == 0
            || self.planning.candidate_limit == 0
            || self.planning.timeout_seconds == 0
            || self.planning.allowed_activities.is_empty()
        {
            return Err(ConfigError::Validation("planning duration, jumps, candidate limit, timeout, and activities must be positive/non-empty".into()));
        }
        if self.planning.capital_reserve_isk < 0.0
            || !matches!(
                self.planning.preference_profile.as_str(),
                "balanced" | "profit" | "progression" | "conservative" | "casual"
            )
        {
            return Err(ConfigError::Validation("planning reserve must be non-negative and profile must be balanced, profit, progression, conservative, or casual".into()));
        }
        if self.ai.max_line_bytes < 1024 || self.ai.max_output_bytes < self.ai.max_line_bytes {
            return Err(ConfigError::Validation(
                "output limits are inconsistent".into(),
            ));
        }
        if self.esi.max_concurrency == 0 || self.esi.request_timeout_seconds == 0 {
            return Err(ConfigError::Validation(
                "ESI concurrency and request timeout must be positive".into(),
            ));
        }
        if self.esi.context_max_bytes < 256 {
            return Err(ConfigError::Validation(
                "ESI AI context limit must be at least 256 bytes".into(),
            ));
        }
        let redirect = url::Url::parse(&self.auth.redirect_uri)
            .map_err(|e| ConfigError::Validation(format!("invalid auth redirect URI: {e}")))?;
        if redirect.scheme() != "http"
            || !matches!(redirect.host_str(), Some("localhost" | "127.0.0.1" | "::1"))
            || redirect.port().is_none()
        {
            return Err(ConfigError::Validation(
                "auth redirect URI must be an HTTP loopback URI with an explicit port".into(),
            ));
        }
        if self.auth.timeout_seconds == 0 {
            return Err(ConfigError::Validation(
                "auth timeout must be positive".into(),
            ));
        }
        if self.sde.max_line_bytes < 1024 || self.sde.context_max_bytes < 256 {
            return Err(ConfigError::Validation(
                "SDE limits are inconsistent".into(),
            ));
        }
        if self.mining.hold_m3 <= 0.0
            || self.mining.module_count == 0
            || !(0.0..=100.0).contains(&self.mining.uptime_percent)
        {
            return Err(ConfigError::Validation(
                "mining hold, module count, or uptime is invalid".into(),
            ));
        }
        if self.trading.budget_isk <= 0.0
            || self.trading.cargo_m3 <= 0.0
            || self.trading.maximum_scan_items == 0
            || self.trading.maximum_snapshot_pages == 0
            || self.trading.maximum_retained_snapshots == 0
            || self.trading.maximum_snapshot_orders == 0
            || self.trading.maximum_route_evaluations == 0
            || self.trading.maximum_scan_seconds == 0
            || !(0.0..=100.0).contains(&self.trading.sales_tax_percent)
            || !(0.0..=100.0).contains(&self.trading.broker_fee_percent)
        {
            return Err(ConfigError::Validation(
                "trading budget, cargo, scan size, or fees are invalid".into(),
            ));
        }
        if self.navigation.maximum_jumps == 0
            || self.navigation.nearby_jumps == 0
            || self.navigation.intelligence_retention_days == 0
            || self.navigation.seconds_per_jump == 0
            || ![
                self.navigation.security_weight,
                self.navigation.ship_kill_weight,
                self.navigation.pod_kill_weight,
                self.navigation.low_traffic_weight,
                self.navigation.stale_penalty,
                self.navigation.missing_data_penalty,
            ]
            .into_iter()
            .all(|x| x.is_finite() && x >= 0.0)
            || !matches!(
                self.navigation.default_strategy.as_str(),
                "shortest" | "security-preferred" | "activity-aware"
            )
        {
            return Err(ConfigError::Validation(
                "navigation limits, strategy, or risk weights are invalid".into(),
            ));
        }
        if self.industry.manufacturing_slots == 0
            || self.industry.dependency_limit == 0
            || self.industry.maximum_scan_items == 0
            || self.industry.facility_material_multiplier <= 0.0
            || self.industry.facility_time_multiplier <= 0.0
            || !(0.0..=100.0).contains(&self.industry.facility_tax_percent)
        {
            return Err(ConfigError::Validation(
                "industry slots, limits, multipliers, or tax are invalid".into(),
            ));
        }
        Ok(())
    }
    pub fn leader_char(&self) -> char {
        if self.leader == "space" {
            ' '
        } else {
            self.leader.chars().next().unwrap_or(' ')
        }
    }
    pub const fn timeout(&self) -> Duration {
        Duration::from_secs(self.ai.timeout_seconds)
    }
    pub fn config_path() -> Result<PathBuf, ConfigError> {
        ProjectDirs::from("net", "eventually", "eventually")
            .map(|d| d.config_dir().join("config.toml"))
            .ok_or(ConfigError::NoProjectDirs)
    }
    pub fn cache_dir() -> Result<PathBuf, ConfigError> {
        ProjectDirs::from("net", "eventually", "eventually")
            .map(|d| d.cache_dir().to_owned())
            .ok_or(ConfigError::NoProjectDirs)
    }
    pub fn state_dir() -> Result<PathBuf, ConfigError> {
        ProjectDirs::from("net", "eventually", "eventually")
            .map(|d| d.state_dir().unwrap_or(d.data_local_dir()).to_owned())
            .ok_or(ConfigError::NoProjectDirs)
    }
    pub fn database_path() -> Result<PathBuf, ConfigError> {
        Ok(Self::cache_dir()?.join("esi-cache.sqlite3"))
    }
    pub fn credentials_dir() -> Result<PathBuf, ConfigError> {
        Ok(Self::state_dir()?.join("credentials"))
    }
    pub fn universe_database_path() -> Result<PathBuf, ConfigError> {
        Ok(Self::state_dir()?.join("universe.sqlite3"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn defaults_valid() {
        Config::default().validate().unwrap()
    }
    #[test]
    fn bad_timeout() {
        let mut c = Config::default();
        c.ai.timeout_seconds = 0;
        assert!(c.validate().is_err())
    }
    #[test]
    fn parse_toml() {
        let c: Config = toml::from_str("leader = 'x'\n[ai]\nbackend='mock'").unwrap();
        assert_eq!(c.leader_char(), 'x')
    }
    #[test]
    fn codex_is_default() {
        assert_eq!(Config::default().ai.backend, AiBackendKind::Codex);
    }
}
