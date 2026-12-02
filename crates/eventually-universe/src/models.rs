use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub group_id: i64,
    pub group_name: Option<String>,
    pub category_id: Option<i64>,
    pub category_name: Option<String>,
    pub market_group_id: Option<i64>,
    pub volume: Option<f64>,
    pub packaged_volume: Option<f64>,
    pub mass: Option<f64>,
    pub portion_size: i64,
    pub published: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SearchResult {
    pub id: i64,
    pub name: String,
    pub kind: EntityKind,
    pub score: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EntityKind {
    Item,
    Ship,
    Skill,
    System,
    Region,
    Station,
    Agent,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Attribute {
    pub id: i64,
    pub name: String,
    pub display_name: String,
    pub unit_id: Option<i64>,
    pub value: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkillRequirement {
    pub skill_id: i64,
    pub skill_name: String,
    pub level: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RequirementStatus {
    pub skill_id: i64,
    pub skill_name: String,
    pub required_level: i32,
    pub trained_level: i32,
    pub satisfied: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SolarSystem {
    pub id: i64,
    pub name: String,
    pub constellation_id: i64,
    pub region_id: i64,
    pub security_status: f64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Agent {
    pub id: i64,
    pub name: String,
    pub corporation_id: Option<i64>,
    pub corporation_name: Option<String>,
    pub faction_name: Option<String>,
    pub station_id: Option<i64>,
    pub station_name: Option<String>,
    pub system_id: Option<i64>,
    pub system_name: Option<String>,
    pub level: Option<u8>,
    pub agent_type_id: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StargateConnection {
    pub from_system_id: i64,
    pub to_system_id: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlueprintMaterial {
    pub blueprint_type_id: i64,
    pub product_type_id: i64,
    pub product_quantity: i64,
    pub material_type_id: i64,
    pub material_quantity: i64,
    pub time_seconds: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MaterialOutput {
    pub source_type_id: i64,
    pub material_type_id: i64,
    pub quantity: i64,
    pub portion_size: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OreRecord {
    pub item: Item,
    pub compressed_type_id: Option<i64>,
    pub compressed_volume: Option<f64>,
    pub materials: Vec<MaterialOutput>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatasetInfo {
    pub release: String,
    pub build_number: i64,
    pub release_date: String,
    pub installed_at: i64,
    pub table_count: i64,
    pub database_size_bytes: u64,
}
