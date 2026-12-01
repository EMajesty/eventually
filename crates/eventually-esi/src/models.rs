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
