//! Deterministic fitting representation, EFT interchange, validation, and a
//! deliberately bounded native simulation baseline.

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use thiserror::Error;

pub type TypeId = i32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Slot {
    Low,
    Mid,
    High,
    Rig,
    Subsystem,
    Drone,
    Cargo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModuleState {
    Offline,
    Online,
    Active,
    Overheated,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FitItem {
    pub type_id: Option<TypeId>,
    pub name: String,
    pub slot: Slot,
    pub quantity: u32,
    pub charge_type_id: Option<TypeId>,
    pub charge_name: Option<String>,
    pub state: ModuleState,
    pub unresolved: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fitting {
    pub id: Option<i64>,
    pub character_id: Option<i64>,
    pub name: String,
    pub ship_type_id: Option<TypeId>,
    pub ship_name: String,
    pub items: Vec<FitItem>,
    pub notes: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedType {
    pub type_id: TypeId,
    pub slot: Slot,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum EftError {
    #[error("missing EFT header [ship, fitting name]")]
    MissingHeader,
    #[error("invalid EFT header")]
    InvalidHeader,
    #[error("unknown ship: {0}")]
    UnknownShip(String),
    #[error("unknown item on line {line}: {name}")]
    UnknownItem { line: usize, name: String },
}

fn split_quantity(value: &str) -> (&str, u32) {
    let value = value.trim();
    if let Some((name, qty)) = value.rsplit_once(" x")
        && let Ok(qty) = qty.parse::<u32>()
    {
        return (name.trim(), qty.max(1));
    }
    (value, 1)
}

/// Parses EFT text using an exact, case-insensitive resolver. Unknown entries
/// are rejected rather than fuzzily substituted.
pub fn parse_eft(
    text: &str,
    mut resolve: impl FnMut(&str) -> Option<ResolvedType>,
) -> Result<Fitting, EftError> {
    let mut lines = text.lines();
    let header = lines.next().ok_or(EftError::MissingHeader)?.trim();
    if !header.starts_with('[') || !header.ends_with(']') {
        return Err(EftError::InvalidHeader);
    }
    let (ship_name, name) = header[1..header.len() - 1]
        .split_once(',')
        .ok_or(EftError::InvalidHeader)?;
    let ship_name = ship_name.trim();
    let ship = resolve(ship_name).ok_or_else(|| EftError::UnknownShip(ship_name.into()))?;
    let mut items = Vec::new();
    for (offset, raw) in lines.enumerate() {
        let line = raw.trim();
        if line.is_empty() || (line.starts_with('[') && line.ends_with("slot]")) {
            continue;
        }
        let (module, charge) = line
            .split_once(',')
            .map_or((line, None), |(m, c)| (m.trim(), Some(c.trim())));
        let (module, quantity) = split_quantity(module);
        let found = resolve(module).ok_or_else(|| EftError::UnknownItem {
            line: offset + 2,
            name: module.into(),
        })?;
        let (charge_type_id, charge_name) = if let Some(charge) = charge {
            let (charge, _) = split_quantity(charge);
            let resolved = resolve(charge).ok_or_else(|| EftError::UnknownItem {
                line: offset + 2,
                name: charge.into(),
            })?;
            (Some(resolved.type_id), Some(charge.into()))
        } else {
            (None, None)
        };
        items.push(FitItem {
            type_id: Some(found.type_id),
            name: module.into(),
            slot: found.slot,
            quantity,
            charge_type_id,
            charge_name,
            state: ModuleState::Online,
            unresolved: false,
        });
    }
    Ok(Fitting {
        id: None,
        character_id: None,
        name: name.trim().into(),
        ship_type_id: Some(ship.type_id),
        ship_name: ship_name.into(),
        items,
        notes: String::new(),
    })
}

#[must_use]
pub fn export_eft(fit: &Fitting) -> String {
    let mut out = format!("[{}, {}]\n", fit.ship_name, fit.name);
    for slot in [
        Slot::Low,
        Slot::Mid,
        Slot::High,
        Slot::Rig,
        Slot::Subsystem,
        Slot::Drone,
        Slot::Cargo,
    ] {
        let rows: Vec<_> = fit.items.iter().filter(|x| x.slot == slot).collect();
        if rows.is_empty() {
            continue;
        }
        out.push('\n');
        for item in rows {
            out.push_str(&item.name);
            if item.quantity > 1 {
                out.push_str(&format!(" x{}", item.quantity));
            }
            if let Some(charge) = &item.charge_name {
                out.push_str(", ");
                out.push_str(charge);
            }
            out.push('\n');
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HullSpec {
    pub type_id: TypeId,
    pub high_slots: u8,
    pub mid_slots: u8,
    pub low_slots: u8,
    pub rig_slots: u8,
    pub turret_hardpoints: u8,
    pub launcher_hardpoints: u8,
    pub cpu: Decimal,
    pub powergrid: Decimal,
    pub calibration: u16,
    pub rig_size: Option<u8>,
    pub cargo_m3: Decimal,
    pub mining_hold_m3: Option<Decimal>,
    pub drone_bay_m3: Decimal,
    pub drone_bandwidth_mbit: Decimal,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModuleSpec {
    pub type_id: TypeId,
    pub slot: Slot,
    pub cpu: Decimal,
    pub powergrid: Decimal,
    pub calibration: u16,
    pub rig_size: Option<u8>,
    pub turret: bool,
    pub launcher: bool,
    pub drone_volume_m3: Decimal,
    pub drone_bandwidth_mbit: Decimal,
    pub required_skills: BTreeMap<TypeId, u8>,
    pub max_per_ship: Option<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ValidationStatus {
    Valid,
    Invalid,
    PartiallyValidated,
    InsufficientInformation,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ValidationIssue {
    pub code: String,
    pub message: String,
    pub blocking: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ValidationResult {
    pub status: ValidationStatus,
    pub issues: Vec<ValidationIssue>,
    pub cpu_used: Decimal,
    pub powergrid_used: Decimal,
    pub calibration_used: u16,
}

#[must_use]
pub fn validate(
    fit: &Fitting,
    hull: &HullSpec,
    modules: &BTreeMap<TypeId, ModuleSpec>,
    skills: &BTreeMap<TypeId, u8>,
) -> ValidationResult {
    let mut issues = Vec::new();
    let mut cpu = Decimal::ZERO;
    let mut pg = Decimal::ZERO;
    let mut cal = 0u16;
    let mut slots: BTreeMap<Slot, u32> = BTreeMap::new();
    let mut turrets = 0;
    let mut launchers = 0;
    let mut drones = Decimal::ZERO;
    let mut bandwidth = Decimal::ZERO;
    let mut counts = BTreeMap::<TypeId, u32>::new();
    for item in &fit.items {
        let Some(id) = item.type_id else {
            issues.push(issue(
                "unresolved",
                format!("{} is unresolved", item.name),
                false,
            ));
            continue;
        };
        let Some(spec) = modules.get(&id) else {
            issues.push(issue(
                "unsupported",
                format!("{} has no validation metadata", item.name),
                false,
            ));
            continue;
        };
        let q = Decimal::from(item.quantity);
        *slots.entry(spec.slot).or_default() += item.quantity;
        cpu += spec.cpu * q;
        pg += spec.powergrid * q;
        cal = cal.saturating_add(spec.calibration.saturating_mul(item.quantity as u16));
        turrets += u32::from(spec.turret) * item.quantity;
        launchers += u32::from(spec.launcher) * item.quantity;
        drones += spec.drone_volume_m3 * q;
        bandwidth += spec.drone_bandwidth_mbit * q;
        *counts.entry(id).or_default() += item.quantity;
        if spec.slot == Slot::Rig && spec.rig_size.is_some() && spec.rig_size != hull.rig_size {
            issues.push(issue(
                "rig_size",
                format!("{} has incompatible rig size", item.name),
                true,
            ));
        }
        for (skill, level) in &spec.required_skills {
            if skills.get(skill).copied().unwrap_or(0) < *level {
                issues.push(issue(
                    "missing_skill",
                    format!("{} requires skill {} level {}", item.name, skill, level),
                    true,
                ));
            }
        }
    }
    for (slot, used, cap) in [
        (
            Slot::High,
            *slots.get(&Slot::High).unwrap_or(&0),
            hull.high_slots as u32,
        ),
        (
            Slot::Mid,
            *slots.get(&Slot::Mid).unwrap_or(&0),
            hull.mid_slots as u32,
        ),
        (
            Slot::Low,
            *slots.get(&Slot::Low).unwrap_or(&0),
            hull.low_slots as u32,
        ),
        (
            Slot::Rig,
            *slots.get(&Slot::Rig).unwrap_or(&0),
            hull.rig_slots as u32,
        ),
    ] {
        if used > cap {
            issues.push(issue(
                "slots",
                format!("{slot:?}: {used}/{cap} slots"),
                true,
            ));
        }
    }
    if turrets > hull.turret_hardpoints as u32 {
        issues.push(issue(
            "turrets",
            format!("turret hardpoints: {turrets}/{}", hull.turret_hardpoints),
            true,
        ));
    }
    if launchers > hull.launcher_hardpoints as u32 {
        issues.push(issue(
            "launchers",
            format!(
                "launcher hardpoints: {launchers}/{}",
                hull.launcher_hardpoints
            ),
            true,
        ));
    }
    if cpu > hull.cpu {
        issues.push(issue("cpu", format!("CPU: {cpu}/{}", hull.cpu), true));
    }
    if pg > hull.powergrid {
        issues.push(issue(
            "powergrid",
            format!("powergrid: {pg}/{}", hull.powergrid),
            true,
        ));
    }
    if cal > hull.calibration {
        issues.push(issue(
            "calibration",
            format!("calibration: {cal}/{}", hull.calibration),
            true,
        ));
    }
    if drones > hull.drone_bay_m3 {
        issues.push(issue(
            "drone_bay",
            format!("drone bay: {drones}/{} m3", hull.drone_bay_m3),
            true,
        ));
    }
    if bandwidth > hull.drone_bandwidth_mbit {
        issues.push(issue(
            "drone_bandwidth",
            format!(
                "drone bandwidth: {bandwidth}/{} Mbit/s",
                hull.drone_bandwidth_mbit
            ),
            true,
        ));
    }
    for (id, count) in counts {
        if let Some(max) = modules[&id].max_per_ship
            && count > u32::from(max)
        {
            issues.push(issue(
                "module_limit",
                format!("type {id}: {count}/{max} per ship"),
                true,
            ));
        }
    }
    let status = if issues.iter().any(|x| x.blocking) {
        ValidationStatus::Invalid
    } else if issues.is_empty() {
        ValidationStatus::Valid
    } else {
        ValidationStatus::PartiallyValidated
    };
    ValidationResult {
        status,
        issues,
        cpu_used: cpu,
        powergrid_used: pg,
        calibration_used: cal,
    }
}
fn issue(code: &str, message: String, blocking: bool) -> ValidationIssue {
    ValidationIssue {
        code: code.into(),
        message,
        blocking,
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SimulationResult {
    pub backend: String,
    pub backend_version: String,
    pub validation: ValidationResult,
    pub attributes: BTreeMap<String, Decimal>,
    pub coverage: BTreeSet<String>,
    pub warnings: Vec<String>,
    pub unsupported: Vec<String>,
}

pub trait SimulationBackend {
    fn identity(&self) -> (&str, &str);
    fn simulate(&self, request: &SimulationRequest) -> SimulationResult;
}
pub struct SimulationRequest<'a> {
    pub fitting: &'a Fitting,
    pub hull: &'a HullSpec,
    pub modules: &'a BTreeMap<TypeId, ModuleSpec>,
    pub skills: &'a BTreeMap<TypeId, u8>,
}
#[derive(Debug, Default)]
pub struct NativeBackend;
impl SimulationBackend for NativeBackend {
    fn identity(&self) -> (&str, &str) {
        ("EVENTUALLY native baseline", env!("CARGO_PKG_VERSION"))
    }
    fn simulate(&self, r: &SimulationRequest) -> SimulationResult {
        let v = validate(r.fitting, r.hull, r.modules, r.skills);
        let mut a = BTreeMap::new();
        a.insert("cpu_capacity_tf".into(), r.hull.cpu);
        a.insert("cpu_used_tf".into(), v.cpu_used);
        a.insert("powergrid_capacity_mw".into(), r.hull.powergrid);
        a.insert("powergrid_used_mw".into(), v.powergrid_used);
        a.insert("cargo_capacity_m3".into(), r.hull.cargo_m3);
        if let Some(x) = r.hull.mining_hold_m3 {
            a.insert("mining_hold_capacity_m3".into(), x);
        }
        let (n, ver) = self.identity();
        SimulationResult {
            backend: n.into(),
            backend_version: ver.into(),
            validation: v,
            attributes: a,
            coverage: BTreeSet::from([
                "cpu".into(),
                "powergrid".into(),
                "cargo".into(),
                "mining_hold".into(),
            ]),
            warnings: vec!["base capacities do not include unsupported Dogma modifiers".into()],
            unsupported: vec![
                "capacitor, weapon application, active tank, heat, unrestricted Dogma effects"
                    .into(),
            ],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PriceQuote {
    pub type_id: TypeId,
    pub unit_price: Decimal,
    pub executable: bool,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CostEstimate {
    pub total: Decimal,
    pub priced_items: u32,
    pub missing_type_ids: Vec<TypeId>,
    pub complete: bool,
    pub executable: bool,
}
#[must_use]
pub fn estimate_cost(
    fit: &Fitting,
    hull: Option<&PriceQuote>,
    quotes: &BTreeMap<TypeId, PriceQuote>,
) -> CostEstimate {
    let mut total = Decimal::ZERO;
    let mut priced = 0;
    let mut missing = Vec::new();
    let mut executable = true;
    if let Some(q) = hull {
        total += q.unit_price;
        priced += 1;
        executable &= q.executable
    } else if let Some(id) = fit.ship_type_id {
        missing.push(id)
    }
    for x in &fit.items {
        if let Some(id) = x.type_id {
            if let Some(q) = quotes.get(&id) {
                total += q.unit_price * Decimal::from(x.quantity);
                priced += x.quantity;
                executable &= q.executable
            } else {
                missing.push(id)
            }
        }
    }
    missing.sort_unstable();
    missing.dedup();
    CostEstimate {
        total,
        priced_items: priced,
        complete: missing.is_empty(),
        missing_type_ids: missing,
        executable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn resolve(n: &str) -> Option<ResolvedType> {
        Some(match n.to_ascii_lowercase().as_str() {
            "venture" => ResolvedType {
                type_id: 32880,
                slot: Slot::Cargo,
            },
            "mining laser upgrade i" => ResolvedType {
                type_id: 22542,
                slot: Slot::Low,
            },
            "medium shield extender i" => ResolvedType {
                type_id: 3829,
                slot: Slot::Mid,
            },
            "1mn afterburner i" => ResolvedType {
                type_id: 434,
                slot: Slot::Mid,
            },
            "survey scanner i" => ResolvedType {
                type_id: 444,
                slot: Slot::Mid,
            },
            "miner ii" => ResolvedType {
                type_id: 482,
                slot: Slot::High,
            },
            "hobgoblin i" => ResolvedType {
                type_id: 2454,
                slot: Slot::Drone,
            },
            _ => return None,
        })
    }
    #[test]
    fn eft_round_trip() {
        let text = "[Venture, Highsec Mining]\n\nMining Laser Upgrade I\n\nMedium Shield Extender I\n1MN Afterburner I\nSurvey Scanner I\n\nMiner II\nMiner II\n\nHobgoblin I x2\n";
        let fit = parse_eft(text, resolve).unwrap();
        assert_eq!(fit.items.len(), 7);
        let out = export_eft(&fit);
        let again = parse_eft(&out, resolve).unwrap();
        assert_eq!(fit, again);
    }
    #[test]
    fn unknown_is_actionable() {
        assert!(matches!(
            parse_eft("[Venture, x]\nMystery Thing", resolve),
            Err(EftError::UnknownItem { line: 2, .. })
        ));
    }
    #[test]
    fn validation_catches_resources_and_skills() {
        let fit = Fitting {
            id: None,
            character_id: None,
            name: "x".into(),
            ship_type_id: Some(1),
            ship_name: "x".into(),
            items: vec![FitItem {
                type_id: Some(2),
                name: "m".into(),
                slot: Slot::High,
                quantity: 2,
                charge_type_id: None,
                charge_name: None,
                state: ModuleState::Online,
                unresolved: false,
            }],
            notes: String::new(),
        };
        let hull = HullSpec {
            type_id: 1,
            high_slots: 1,
            mid_slots: 0,
            low_slots: 0,
            rig_slots: 0,
            turret_hardpoints: 1,
            launcher_hardpoints: 0,
            cpu: Decimal::new(10, 0),
            powergrid: Decimal::new(10, 0),
            calibration: 0,
            rig_size: None,
            cargo_m3: Decimal::ZERO,
            mining_hold_m3: None,
            drone_bay_m3: Decimal::ZERO,
            drone_bandwidth_mbit: Decimal::ZERO,
        };
        let module = ModuleSpec {
            type_id: 2,
            slot: Slot::High,
            cpu: Decimal::new(6, 0),
            powergrid: Decimal::ZERO,
            calibration: 0,
            rig_size: None,
            turret: true,
            launcher: false,
            drone_volume_m3: Decimal::ZERO,
            drone_bandwidth_mbit: Decimal::ZERO,
            required_skills: BTreeMap::from([(9, 3)]),
            max_per_ship: None,
        };
        let r = validate(
            &fit,
            &hull,
            &BTreeMap::from([(2, module)]),
            &BTreeMap::new(),
        );
        assert_eq!(r.status, ValidationStatus::Invalid);
        assert!(r.issues.iter().any(|x| x.code == "cpu"));
        assert!(r.issues.iter().any(|x| x.code == "missing_skill"));
    }
    #[test]
    fn cost_keeps_missing_unknown() {
        let fit = parse_eft("[Venture, x]\nMiner II x2", resolve).unwrap();
        let hull = PriceQuote {
            type_id: 32880,
            unit_price: Decimal::new(1_000_000, 0),
            executable: true,
        };
        let r = estimate_cost(&fit, Some(&hull), &BTreeMap::new());
        assert_eq!(r.total, Decimal::new(1_000_000, 0));
        assert!(!r.complete);
        assert_eq!(r.missing_type_ids, vec![482]);
    }
}
