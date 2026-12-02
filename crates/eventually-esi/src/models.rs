use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(untagged)]
enum Localized {
    Plain(String),
    Map(BTreeMap<String, String>),
}
fn localized<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(match Localized::deserialize(d)? {
        Localized::Plain(s) => s,
        Localized::Map(mut m) => m
            .remove("en")
            .or_else(|| m.into_values().next())
            .unwrap_or_default(),
    })
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct ServerStatus {
    pub players: u64,
    pub server_version: String,
    #[serde(default)]
    pub start_time: Option<String>,
    #[serde(default)]
    pub vip: Option<bool>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct SystemJump {
    pub system_id: i64,
    pub ship_jumps: u64,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct SystemKill {
    pub system_id: i64,
    pub npc_kills: u64,
    pub pod_kills: u64,
    pub ship_kills: u64,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct MarketPrice {
    pub type_id: i64,
    #[serde(default)]
    pub adjusted_price: Option<f64>,
    #[serde(default)]
    pub average_price: Option<f64>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct MarketOrder {
    pub order_id: i64,
    pub type_id: i64,
    pub location_id: i64,
    pub is_buy_order: bool,
    pub price: f64,
    pub volume_remain: i64,
    pub volume_total: i64,
    #[serde(default)]
    pub min_volume: i64,
    #[serde(default)]
    pub range: String,
    #[serde(default)]
    pub issued: String,
    #[serde(default)]
    pub duration: i64,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct MarketHistory {
    pub date: String,
    pub average: f64,
    pub highest: f64,
    pub lowest: f64,
    pub order_count: i64,
    pub volume: i64,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct ResolvedName {
    pub id: i64,
    pub name: String,
    pub category: String,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct IdCandidate {
    pub id: i64,
    pub name: String,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Default)]
pub struct ResolvedIds {
    #[serde(default)]
    pub systems: Vec<IdCandidate>,
    #[serde(default)]
    pub regions: Vec<IdCandidate>,
    #[serde(default)]
    pub constellations: Vec<IdCandidate>,
    #[serde(default)]
    pub inventory_types: Vec<IdCandidate>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "PascalCase")]
pub enum RoutePreference {
    Shorter,
    Safer,
    LessSecure,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct RouteRequest {
    pub origin: i64,
    pub destination: i64,
    pub preference: RoutePreference,
    #[serde(default = "default_penalty")]
    pub security_penalty: u8,
}
const fn default_penalty() -> u8 {
    50
}

// Current static universe records are served by the official SDE HTTP service.
// Aliases accept the SDE's camelCase while retaining conventional Rust names.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct SolarSystem {
    #[serde(alias = "solarSystemID", alias = "systemID")]
    pub system_id: i64,
    #[serde(alias = "solarSystemName", deserialize_with = "localized")]
    pub name: String,
    #[serde(alias = "securityStatus")]
    pub security_status: f64,
    #[serde(alias = "constellationID")]
    pub constellation_id: i64,
    #[serde(default, alias = "regionID")]
    pub region_id: Option<i64>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct Region {
    #[serde(alias = "regionID")]
    pub region_id: i64,
    #[serde(alias = "regionName", deserialize_with = "localized")]
    pub name: String,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct Constellation {
    #[serde(alias = "constellationID")]
    pub constellation_id: i64,
    #[serde(alias = "constellationName", deserialize_with = "localized")]
    pub name: String,
    #[serde(alias = "regionID")]
    pub region_id: i64,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct ItemType {
    #[serde(alias = "typeID")]
    pub type_id: i64,
    #[serde(alias = "typeName", deserialize_with = "localized")]
    pub name: String,
    #[serde(default, alias = "groupID")]
    pub group_id: Option<i64>,
    #[serde(default, alias = "published")]
    pub published: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct CharacterLocation {
    pub solar_system_id: i64,
    #[serde(default)]
    pub station_id: Option<i64>,
    #[serde(default)]
    pub structure_id: Option<i64>,
}
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct CharacterShip {
    pub ship_item_id: i64,
    pub ship_name: String,
    pub ship_type_id: i64,
}
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct CharacterOnline {
    pub online: bool,
    #[serde(default)]
    pub last_login: Option<String>,
    #[serde(default)]
    pub last_logout: Option<String>,
    #[serde(default)]
    pub logins: Option<i64>,
}
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct TrainedSkill {
    pub skill_id: i64,
    pub active_skill_level: i32,
    pub trained_skill_level: i32,
    pub skillpoints_in_skill: i64,
}
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct CharacterSkills {
    pub skills: Vec<TrainedSkill>,
    pub total_sp: i64,
    #[serde(default)]
    pub unallocated_sp: Option<i64>,
}
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct SkillQueueEntry {
    pub skill_id: i64,
    pub finished_level: i32,
    pub queue_position: i32,
    #[serde(default)]
    pub start_date: Option<String>,
    #[serde(default)]
    pub finish_date: Option<String>,
    #[serde(default)]
    pub training_start_sp: Option<i64>,
    #[serde(default)]
    pub level_end_sp: Option<i64>,
    #[serde(default)]
    pub level_start_sp: Option<i64>,
}
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct MiningEntry {
    pub date: String,
    pub quantity: i64,
    pub solar_system_id: i64,
    pub type_id: i64,
}
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct Asset {
    pub item_id: i64,
    pub location_id: i64,
    pub location_flag: String,
    pub location_type: String,
    pub quantity: i64,
    pub type_id: i64,
    pub is_singleton: bool,
}
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct CharacterOrder {
    pub order_id: i64,
    pub location_id: i64,
    pub type_id: i64,
    pub price: f64,
    pub volume_remain: i64,
    pub volume_total: i64,
    pub is_buy_order: bool,
    pub issued: String,
    #[serde(default)]
    pub escrow: Option<f64>,
}
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct SavedFittingItem {
    pub type_id: i64,
    pub quantity: i64,
    pub flag: String,
}
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct SavedFitting {
    pub fitting_id: i64,
    pub name: String,
    pub ship_type_id: i64,
    pub items: Vec<SavedFittingItem>,
    #[serde(default)]
    pub description: String,
}
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct WalletJournalEntry {
    pub id: i64,
    pub date: String,
    pub ref_type: String,
    pub amount: Option<f64>,
    pub balance: Option<f64>,
    pub description: String,
}
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct WalletTransaction {
    pub transaction_id: i64,
    pub date: String,
    pub type_id: i64,
    pub quantity: i64,
    pub unit_price: f64,
    pub is_buy: bool,
    pub location_id: i64,
}
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct CharacterBlueprint {
    pub item_id: i64,
    pub location_flag: String,
    pub location_id: i64,
    pub material_efficiency: i32,
    pub quantity: i32,
    pub runs: i32,
    pub time_efficiency: i32,
    pub type_id: i64,
}
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct IndustryJob {
    pub job_id: i64,
    pub activity_id: i32,
    pub blueprint_id: i64,
    pub blueprint_location_id: i64,
    pub blueprint_type_id: i64,
    pub duration: i64,
    pub end_date: String,
    pub facility_id: i64,
    pub installer_id: i64,
    pub output_location_id: i64,
    pub runs: i32,
    pub start_date: String,
    pub station_id: i64,
    pub status: String,
    #[serde(default)]
    pub cost: Option<f64>,
    #[serde(default)]
    pub product_type_id: Option<i64>,
    #[serde(default)]
    pub successful_runs: Option<i32>,
    #[serde(default)]
    pub completed_date: Option<String>,
}
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct IndustryCostIndex {
    pub activity: String,
    pub cost_index: f64,
}
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct IndustrySystem {
    pub solar_system_id: i64,
    pub cost_indices: Vec<IndustryCostIndex>,
}
