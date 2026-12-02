//! Deterministic ordinary-manufacturing calculations.
//! Network, persistence, rendering, and AI orchestration belong elsewhere.

use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use thiserror::Error;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum IndustryError {
    #[error("invalid industry input: {0}")]
    Invalid(String),
    #[error("dependency cycle includes type {0}")]
    Cycle(i64),
    #[error("dependency expansion limit exceeded")]
    Limit,
}
pub type Result<T> = std::result::Result<T, IndustryError>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Material {
    pub type_id: i64,
    pub quantity: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recipe {
    pub blueprint_type_id: i64,
    pub product_type_id: i64,
    pub product_quantity: u64,
    pub base_time_seconds: u64,
    pub materials: Vec<Material>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BlueprintKind {
    Original,
    Copy,
    Hypothetical,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnedBlueprint {
    pub item_id: i64,
    pub type_id: i64,
    pub location_id: i64,
    pub kind: BlueprintKind,
    pub material_efficiency: u8,
    pub time_efficiency: u8,
    pub remaining_runs: Option<u32>,
}
impl OwnedBlueprint {
    /// ESI uses quantity -1 for originals and -2 for copies.
    pub fn from_esi(
        item_id: i64,
        type_id: i64,
        location_id: i64,
        quantity: i32,
        runs: i32,
        me: u8,
        te: u8,
    ) -> Result<Self> {
        let (kind, remaining_runs) = match quantity {
            -1 => (BlueprintKind::Original, None),
            -2 => (BlueprintKind::Copy, Some(runs.max(0) as u32)),
            _ => {
                return Err(IndustryError::Invalid(
                    "blueprint quantity must use the ESI -1/-2 sentinel".into(),
                ));
            }
        };
        if me > 10 || te > 20 {
            return Err(IndustryError::Invalid(
                "blueprint ME/TE is outside ordinary limits".into(),
            ));
        }
        Ok(Self {
            item_id,
            type_id,
            location_id,
            kind,
            material_efficiency: me,
            time_efficiency: te,
            remaining_runs,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Modifiers {
    pub material_efficiency: u8,
    pub time_efficiency: u8,
    /// Multipliers such as 0.99; callers must supply verified facility/rig values.
    pub facility_material: Decimal,
    pub rig_material: Decimal,
    pub skill_time: Decimal,
    pub facility_time: Decimal,
    pub rig_time: Decimal,
}
impl Default for Modifiers {
    fn default() -> Self {
        Self {
            material_efficiency: 0,
            time_efficiency: 0,
            facility_material: Decimal::ONE,
            rig_material: Decimal::ONE,
            skill_time: Decimal::ONE,
            facility_time: Decimal::ONE,
            rig_time: Decimal::ONE,
        }
    }
}
fn validate_multiplier(value: Decimal, name: &str) -> Result<()> {
    if value <= Decimal::ZERO || value > Decimal::from(2) {
        Err(IndustryError::Invalid(format!(
            "{name} multiplier must be in (0, 2]"
        )))
    } else {
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequiredMaterial {
    pub type_id: i64,
    pub base_quantity: u64,
    pub required_quantity: u64,
}

pub fn requirements(recipe: &Recipe, runs: u32, m: Modifiers) -> Result<Vec<RequiredMaterial>> {
    if runs == 0 || recipe.product_quantity == 0 {
        return Err(IndustryError::Invalid(
            "runs and product quantity must be positive".into(),
        ));
    }
    if m.material_efficiency > 10 {
        return Err(IndustryError::Invalid(
            "material efficiency exceeds 10".into(),
        ));
    }
    validate_multiplier(m.facility_material, "facility material")?;
    validate_multiplier(m.rig_material, "rig material")?;
    let reduction = Decimal::ONE - Decimal::from(m.material_efficiency) / Decimal::from(100);
    recipe
        .materials
        .iter()
        .map(|x| {
            if x.quantity == 0 {
                return Err(IndustryError::Invalid(
                    "base material quantity must be positive".into(),
                ));
            }
            let base = x
                .quantity
                .checked_mul(u64::from(runs))
                .ok_or_else(|| IndustryError::Invalid("material quantity overflow".into()))?;
            let calculated = Decimal::from(base) * reduction * m.facility_material * m.rig_material;
            let rounded = calculated
                .round_dp_with_strategy(0, RoundingStrategy::ToPositiveInfinity)
                .to_string()
                .parse::<u64>()
                .map_err(|_| IndustryError::Invalid("material quantity overflow".into()))?;
            // Whole one-per-run components cannot be reduced below one for each run.
            let floor = if x.quantity == 1 { u64::from(runs) } else { 1 };
            Ok(RequiredMaterial {
                type_id: x.type_id,
                base_quantity: base,
                required_quantity: rounded.max(floor),
            })
        })
        .collect()
}

pub fn production_time_seconds(recipe: &Recipe, runs: u32, m: Modifiers) -> Result<u64> {
    if runs == 0 || recipe.base_time_seconds == 0 {
        return Err(IndustryError::Invalid(
            "runs and base time must be positive".into(),
        ));
    }
    if m.time_efficiency > 20 {
        return Err(IndustryError::Invalid("time efficiency exceeds 20".into()));
    }
    validate_multiplier(m.skill_time, "skill time")?;
    validate_multiplier(m.facility_time, "facility time")?;
    validate_multiplier(m.rig_time, "rig time")?;
    let reduction = Decimal::ONE - Decimal::from(m.time_efficiency) / Decimal::from(100);
    let seconds = Decimal::from(recipe.base_time_seconds)
        * Decimal::from(runs)
        * reduction
        * m.skill_time
        * m.facility_time
        * m.rig_time;
    seconds
        .round_dp_with_strategy(0, RoundingStrategy::ToPositiveInfinity)
        .to_string()
        .parse()
        .map_err(|_| IndustryError::Invalid("production time overflow".into()))
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InstallationCost {
    pub estimated_item_value: Decimal,
    pub system_cost_index: Decimal,
    pub facility_tax_rate: Decimal,
    pub surcharge_rate: Decimal,
    pub total: Decimal,
}
pub fn installation_cost(
    eiv: Decimal,
    index: Decimal,
    facility_tax: Decimal,
    surcharge: Decimal,
) -> Result<InstallationCost> {
    if [eiv, index, facility_tax, surcharge]
        .iter()
        .any(|x| *x < Decimal::ZERO)
    {
        return Err(IndustryError::Invalid(
            "cost terms cannot be negative".into(),
        ));
    }
    let total = (eiv * index + eiv * facility_tax + eiv * surcharge).round_dp(2);
    Ok(InstallationCost {
        estimated_item_value: eiv,
        system_cost_index: index,
        facility_tax_rate: facility_tax,
        surcharge_rate: surcharge,
        total,
    })
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Profitability {
    pub material_opportunity_cost: Decimal,
    pub acquisition_cost: Decimal,
    pub installation_cost: Decimal,
    pub gross_proceeds: Decimal,
    pub sales_costs: Decimal,
    pub net_profit: Decimal,
    pub return_on_investment: Option<Decimal>,
    pub profit_per_slot_hour: Option<Decimal>,
}
pub fn profitability(
    material_opportunity_cost: Decimal,
    acquisition_cost: Decimal,
    installation: Decimal,
    gross: Decimal,
    sales_costs: Decimal,
    duration_seconds: u64,
) -> Result<Profitability> {
    if [
        material_opportunity_cost,
        acquisition_cost,
        installation,
        gross,
        sales_costs,
    ]
    .iter()
    .any(|x| *x < Decimal::ZERO)
    {
        return Err(IndustryError::Invalid(
            "financial inputs cannot be negative".into(),
        ));
    }
    let invested = material_opportunity_cost + acquisition_cost + installation;
    let net = gross - sales_costs - invested;
    Ok(Profitability {
        material_opportunity_cost,
        acquisition_cost,
        installation_cost: installation,
        gross_proceeds: gross,
        sales_costs,
        net_profit: net,
        return_on_investment: if invested.is_zero() {
            None
        } else {
            Some(net / invested)
        },
        profit_per_slot_hour: if duration_seconds == 0 {
            None
        } else {
            Some(net * Decimal::from(3600) / Decimal::from(duration_seconds))
        },
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InventoryAllocation {
    pub type_id: i64,
    pub required: u64,
    pub available: u64,
    pub reserved: u64,
    pub allocated: u64,
    pub missing: u64,
}
pub fn allocate_inventory(
    required: &[RequiredMaterial],
    available: &BTreeMap<i64, u64>,
    reserved: &mut BTreeMap<i64, u64>,
) -> Vec<InventoryAllocation> {
    required
        .iter()
        .map(|x| {
            let have = *available.get(&x.type_id).unwrap_or(&0);
            let used = *reserved.get(&x.type_id).unwrap_or(&0);
            let free = have.saturating_sub(used);
            let allocated = free.min(x.required_quantity);
            *reserved.entry(x.type_id).or_default() += allocated;
            InventoryAllocation {
                type_id: x.type_id,
                required: x.required_quantity,
                available: have,
                reserved: used,
                allocated,
                missing: x.required_quantity - allocated,
            }
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DependencyPlan {
    pub target_type_id: i64,
    pub requested_quantity: u64,
    pub produced_quantity: u64,
    pub aggregated_materials: BTreeMap<i64, u64>,
    pub excess: BTreeMap<i64, u64>,
}
pub fn expand_dependencies(
    target: i64,
    quantity: u64,
    recipes: &BTreeMap<i64, Recipe>,
    max_nodes: usize,
) -> Result<DependencyPlan> {
    if quantity == 0 || max_nodes == 0 {
        return Err(IndustryError::Invalid(
            "quantity and dependency limit must be positive".into(),
        ));
    }
    fn walk(
        id: i64,
        q: u64,
        recipes: &BTreeMap<i64, Recipe>,
        out: &mut BTreeMap<i64, u64>,
        excess: &mut BTreeMap<i64, u64>,
        visiting: &mut BTreeSet<i64>,
        budget: &mut (usize, usize),
    ) -> Result<u64> {
        budget.0 += 1;
        if budget.0 > budget.1 {
            return Err(IndustryError::Limit);
        };
        let Some(r) = recipes.get(&id) else {
            *out.entry(id).or_default() += q;
            return Ok(q);
        };
        if !visiting.insert(id) {
            return Err(IndustryError::Cycle(id));
        };
        let runs = q.div_ceil(r.product_quantity);
        let produced = runs * r.product_quantity;
        if produced > q {
            *excess.entry(id).or_default() += produced - q
        };
        for m in &r.materials {
            walk(
                m.type_id,
                m.quantity * runs,
                recipes,
                out,
                excess,
                visiting,
                budget,
            )?;
        }
        visiting.remove(&id);
        Ok(produced)
    }
    let mut aggregated = BTreeMap::new();
    let mut excess = BTreeMap::new();
    let produced = walk(
        target,
        quantity,
        recipes,
        &mut aggregated,
        &mut excess,
        &mut BTreeSet::new(),
        &mut (0, max_nodes),
    )?;
    Ok(DependencyPlan {
        target_type_id: target,
        requested_quantity: quantity,
        produced_quantity: produced,
        aggregated_materials: aggregated,
        excess,
    })
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum SourceDecision {
    Inventory {
        opportunity_cost: Decimal,
    },
    Buy {
        cost: Decimal,
    },
    Make {
        cost: Decimal,
        duration_seconds: u64,
    },
    Unavailable,
}
pub fn make_or_buy(
    inventory_quantity: u64,
    required: u64,
    inventory_unit_value: Option<Decimal>,
    buy_unit_price: Option<Decimal>,
    make_total_cost: Option<Decimal>,
    make_duration: u64,
) -> SourceDecision {
    if inventory_quantity >= required {
        return inventory_unit_value.map_or(SourceDecision::Unavailable, |p| {
            SourceDecision::Inventory {
                opportunity_cost: p * Decimal::from(required),
            }
        });
    }
    match (
        buy_unit_price.map(|p| p * Decimal::from(required)),
        make_total_cost,
    ) {
        (Some(b), Some(m)) if m < b => SourceDecision::Make {
            cost: m,
            duration_seconds: make_duration,
        },
        (Some(b), _) => SourceDecision::Buy { cost: b },
        (None, Some(m)) => SourceDecision::Make {
            cost: m,
            duration_seconds: make_duration,
        },
        _ => SourceDecision::Unavailable,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProposedJob {
    pub id: String,
    pub duration_seconds: u64,
    pub dependencies: Vec<String>,
    pub blueprint_runs: u32,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduledJob {
    pub id: String,
    pub slot: u16,
    pub starts_at: u64,
    pub ends_at: u64,
}
pub fn schedule(
    jobs: &[ProposedJob],
    slots: u16,
    deadline: Option<u64>,
) -> Result<Vec<ScheduledJob>> {
    if slots == 0 {
        return Err(IndustryError::Invalid(
            "manufacturing slots must be positive".into(),
        ));
    }
    let mut remaining: BTreeMap<_, _> = jobs.iter().map(|j| (j.id.clone(), j)).collect();
    let mut ends = BTreeMap::<String, u64>::new();
    let mut available = vec![0u64; usize::from(slots)];
    let mut out = Vec::new();
    while !remaining.is_empty() {
        let id = remaining
            .keys()
            .find(|id| {
                remaining[*id]
                    .dependencies
                    .iter()
                    .all(|d| ends.contains_key(d))
            })
            .cloned()
            .ok_or_else(|| {
                IndustryError::Invalid("job dependencies are cyclic or missing".into())
            })?;
        let job = remaining.remove(&id).unwrap();
        if job.blueprint_runs == 0 {
            return Err(IndustryError::Invalid(
                "blueprint run limit exhausted".into(),
            ));
        };
        let dep_end = job
            .dependencies
            .iter()
            .filter_map(|d| ends.get(d))
            .copied()
            .max()
            .unwrap_or(0);
        let (slot, start) = available
            .iter()
            .enumerate()
            .map(|(i, a)| (i, (*a).max(dep_end)))
            .min_by_key(|x| (x.1, x.0))
            .unwrap();
        let end = start.saturating_add(job.duration_seconds);
        if deadline.is_some_and(|d| end > d) {
            return Err(IndustryError::Invalid(format!(
                "job {} misses deadline",
                job.id
            )));
        }
        available[slot] = end;
        ends.insert(job.id.clone(), end);
        out.push(ScheduledJob {
            id: job.id.clone(),
            slot: slot as u16,
            starts_at: start,
            ends_at: end,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal::Decimal;
    fn recipe() -> Recipe {
        Recipe {
            blueprint_type_id: 1,
            product_type_id: 2,
            product_quantity: 1,
            base_time_seconds: 100,
            materials: vec![
                Material {
                    type_id: 34,
                    quantity: 10,
                },
                Material {
                    type_id: 99,
                    quantity: 1,
                },
            ],
        }
    }
    #[test]
    fn whole_job_rounding_and_one_per_run_floor() {
        let m = Modifiers {
            material_efficiency: 10,
            ..Modifiers::default()
        };
        let x = requirements(&recipe(), 3, m).unwrap();
        assert_eq!(x[0].required_quantity, 27);
        assert_eq!(x[1].required_quantity, 3)
    }
    #[test]
    fn time_modifiers_apply_once() {
        let m = Modifiers {
            time_efficiency: 20,
            skill_time: Decimal::new(9, 1),
            ..Modifiers::default()
        };
        assert_eq!(production_time_seconds(&recipe(), 2, m).unwrap(), 144)
    }
    #[test]
    fn original_and_copy_sentinels() {
        assert_eq!(
            OwnedBlueprint::from_esi(1, 2, 3, -1, -1, 10, 20)
                .unwrap()
                .kind,
            BlueprintKind::Original
        );
        assert_eq!(
            OwnedBlueprint::from_esi(1, 2, 3, -2, 5, 0, 0)
                .unwrap()
                .remaining_runs,
            Some(5)
        );
        assert!(OwnedBlueprint::from_esi(1, 2, 3, 1, 1, 0, 0).is_err())
    }
    #[test]
    fn owned_materials_keep_opportunity_cost() {
        let p = profitability(100.into(), 0.into(), 10.into(), 150.into(), 5.into(), 3600).unwrap();
        assert_eq!(p.net_profit, Decimal::from(35));
    }
    #[test]
    fn inventory_is_not_reused() {
        let r = vec![RequiredMaterial {
            type_id: 1,
            base_quantity: 7,
            required_quantity: 7,
        }];
        let mut used = BTreeMap::new();
        let a = BTreeMap::from([(1, 10)]);
        assert_eq!(allocate_inventory(&r, &a, &mut used)[0].missing, 0);
        assert_eq!(allocate_inventory(&r, &a, &mut used)[0].missing, 4)
    }
    #[test]
    fn batch_sizes_and_excess_are_preserved() {
        let rs = BTreeMap::from([(
            2,
            Recipe {
                blueprint_type_id: 1,
                product_type_id: 2,
                product_quantity: 3,
                base_time_seconds: 1,
                materials: vec![Material {
                    type_id: 34,
                    quantity: 2,
                }],
            },
        )]);
        let p = expand_dependencies(2, 4, &rs, 10).unwrap();
        assert_eq!(p.produced_quantity, 6);
        assert_eq!(p.aggregated_materials[&34], 4);
        assert_eq!(p.excess[&2], 2)
    }
    #[test]
    fn cycles_are_rejected() {
        let rs = BTreeMap::from([(
            1,
            Recipe {
                blueprint_type_id: 1,
                product_type_id: 1,
                product_quantity: 1,
                base_time_seconds: 1,
                materials: vec![Material {
                    type_id: 1,
                    quantity: 1,
                }],
            },
        )]);
        assert!(matches!(
            expand_dependencies(1, 1, &rs, 10),
            Err(IndustryError::Cycle(1))
        ))
    }
    #[test]
    fn make_buy_is_explicit() {
        assert!(
            matches!(make_or_buy(0,2,None,Some(10.into()),Some(15.into()),60),SourceDecision::Make{cost,duration_seconds:60} if cost==15.into())
        )
    }
    #[test]
    fn scheduler_honors_dependencies() {
        let x = schedule(
            &[
                ProposedJob {
                    id: "part".into(),
                    duration_seconds: 10,
                    dependencies: vec![],
                    blueprint_runs: 1,
                },
                ProposedJob {
                    id: "final".into(),
                    duration_seconds: 5,
                    dependencies: vec!["part".into()],
                    blueprint_runs: 1,
                },
            ],
            2,
            None,
        )
        .unwrap();
        assert_eq!(x[1].starts_at, 10)
    }
    #[test]
    fn installation_terms_are_visible() {
        let x = installation_cost(
            1000.into(),
            Decimal::new(5, 2),
            Decimal::new(1, 2),
            Decimal::ZERO,
        )
        .unwrap();
        assert_eq!(x.total, Decimal::from(60))
    }
}
