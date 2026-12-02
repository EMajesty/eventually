//! Deterministic mining economics. Calculations contain no I/O and use fixed
//! point decimal arithmetic; data acquisition belongs to composition crates.

use rust_decimal::{
    Decimal, RoundingStrategy,
    prelude::{FromPrimitive, ToPrimitive},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, thiserror::Error, Clone, PartialEq, Eq)]
pub enum MiningError {
    #[error("{0}")]
    Invalid(String),
    #[error("unsupported mining configuration: {0}")]
    Unsupported(String),
}
pub type Result<T> = std::result::Result<T, MiningError>;

macro_rules! unit {
    ($name:ident) => {
        #[derive(
            Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize,
        )]
        pub struct $name(pub Decimal);
        impl $name {
            pub const ZERO: Self = Self(Decimal::ZERO);
            pub fn new(value: Decimal) -> Result<Self> {
                if value < Decimal::ZERO {
                    Err(MiningError::Invalid(
                        concat!(stringify!($name), " cannot be negative").into(),
                    ))
                } else {
                    Ok(Self(value))
                }
            }
        }
    };
}
unit!(Isk);
unit!(CubicMetres);
unit!(Percent);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Seconds(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ResourceCategory {
    AsteroidOre,
    Ice,
    Gas,
    MoonOre,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Ore {
    pub type_id: i64,
    pub name: String,
    pub category: ResourceCategory,
    pub unit_volume: CubicMetres,
    pub portion_size: u64,
    pub compressed: Option<CompressedOre>,
    pub reprocessing: Vec<MaterialYield>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompressedOre {
    pub type_id: i64,
    pub unit_volume: CubicMetres,
    pub units_per_raw: u64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaterialYield {
    pub type_id: i64,
    pub quantity: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Freshness {
    Fresh,
    Cached,
    Stale,
    Offline,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Completeness {
    Complete,
    Partial,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PriceQuote {
    pub type_id: i64,
    pub unit_price: Isk,
    pub location_id: Option<i64>,
    pub freshness: Freshness,
    pub completeness: Completeness,
    pub kind: ValuationKind,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ValuationKind {
    Reference,
    RegionalIndicative,
    StationExecutable,
    SystemExecutable,
    RangeExecutable,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BuyOrder {
    pub price: Isk,
    pub remaining: u64,
    pub minimum: u64,
    pub location_id: i64,
    pub range: OrderRange,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OrderRange {
    Station,
    System,
    Jumps(u16),
    Region,
}
#[derive(Debug, Clone, Copy)]
pub struct SaleContext {
    pub station_id: i64,
    pub system_id: i64,
    pub order_system_id: i64,
    pub jumps_to_order: u16,
}
#[derive(Debug, Clone, PartialEq)]
pub struct ExecutableValue {
    pub units_requested: u64,
    pub units_executed: u64,
    pub gross: Isk,
    pub average_unit_price: Option<Isk>,
    pub complete: bool,
}

pub fn executable_buy_value(
    quantity: u64,
    orders: &[BuyOrder],
    context: SaleContext,
) -> ExecutableValue {
    let mut eligible: Vec<_> = orders
        .iter()
        .filter(|o| match o.range {
            OrderRange::Station => o.location_id == context.station_id,
            OrderRange::System => context.system_id == context.order_system_id,
            OrderRange::Jumps(n) => context.jumps_to_order <= n,
            OrderRange::Region => true,
        })
        .collect();
    eligible.sort_by_key(|order| std::cmp::Reverse(order.price.0));
    let mut left = quantity;
    let mut gross = Decimal::ZERO;
    for order in eligible {
        if left == 0 {
            break;
        }
        let take = left.min(order.remaining);
        if take < order.minimum {
            continue;
        }
        gross += order.price.0 * Decimal::from(take);
        left -= take;
    }
    let executed = quantity - left;
    ExecutableValue {
        units_requested: quantity,
        units_executed: executed,
        gross: Isk(gross),
        average_unit_price: (executed > 0).then(|| Isk(gross / Decimal::from(executed))),
        complete: left == 0,
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OreValuation {
    pub ore: Ore,
    pub quote: PriceQuote,
    pub available_units: Option<u64>,
    pub confirmed_available: bool,
}
impl OreValuation {
    pub fn isk_per_m3(&self) -> Option<Decimal> {
        (self.ore.unit_volume.0 > Decimal::ZERO)
            .then(|| self.quote.unit_price.0 / self.ore.unit_volume.0)
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RankBy {
    Gross,
    Net,
}
pub fn rank_ores(
    mut values: Vec<OreValuation>,
    by: RankBy,
    sales_tax: Percent,
) -> Vec<OreValuation> {
    let factor = match by {
        RankBy::Gross => Decimal::ONE,
        RankBy::Net => Decimal::ONE - sales_tax.0 / Decimal::ONE_HUNDRED,
    };
    values.sort_by(|a, b| {
        (b.isk_per_m3().unwrap_or_default() * factor)
            .cmp(&(a.isk_per_m3().unwrap_or_default() * factor))
    });
    values
}

pub const VENTURE_TYPE_ID: i64 = 32880;
pub const MINER_I_TYPE_ID: i64 = 483;
pub const MINER_II_TYPE_ID: i64 = 482;
pub const MINING_LASER_UPGRADE_I: i64 = 22542;
pub const MINING_LASER_UPGRADE_II: i64 = 28576;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ValueSource {
    Observed,
    Static,
    Manual,
    Estimated,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MiningModule {
    pub type_id: i64,
    pub quantity: u8,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VesselProfile {
    pub name: String,
    pub ship_type_id: i64,
    pub modules: Vec<MiningModule>,
    pub mining_hold: CubicMetres,
    pub mining_skill: u8,
    pub mining_frigate_skill: u8,
    pub upgrade_type_id: Option<i64>,
    pub fleet_yield_bonus: Percent,
    pub manual_yield_m3_per_minute: Option<CubicMetres>,
    pub source: ValueSource,
}
#[derive(Debug, Clone, PartialEq)]
pub struct YieldEstimate {
    pub per_cycle: CubicMetres,
    pub cycle: Seconds,
    pub per_minute: CubicMetres,
    pub per_hour: CubicMetres,
    pub fill_time: Seconds,
    pub limitations: Vec<String>,
}

pub fn venture_yield(profile: &VesselProfile) -> Result<YieldEstimate> {
    if profile.ship_type_id != VENTURE_TYPE_ID {
        return Err(MiningError::Unsupported(
            "only the Venture hull is verified".into(),
        ));
    }
    if profile.mining_skill > 5 || profile.mining_frigate_skill > 5 {
        return Err(MiningError::Invalid("skill levels must be 0..=5".into()));
    }
    if let Some(measured) = profile.manual_yield_m3_per_minute {
        if measured.0 <= Decimal::ZERO {
            return Err(MiningError::Invalid("manual yield must be positive".into()));
        }
        return Ok(from_per_minute(
            measured,
            profile.mining_hold,
            vec!["manual measured yield override; fitting effects were not simulated".into()],
        ));
    }
    let mut base = Decimal::ZERO;
    let mut modules = 0u32;
    for module in &profile.modules {
        let amount = match module.type_id {
            MINER_I_TYPE_ID => Decimal::from(10),
            MINER_II_TYPE_ID => Decimal::from(15),
            other => return Err(MiningError::Unsupported(format!("module type {other}"))),
        };
        base += amount * Decimal::from(module.quantity);
        modules += u32::from(module.quantity);
    }
    if modules == 0 {
        return Err(MiningError::Invalid(
            "at least one mining laser is required".into(),
        ));
    }
    if modules > 2 {
        return Err(MiningError::Invalid(
            "Venture has two turret hardpoints".into(),
        ));
    }
    let mining = Decimal::ONE + Decimal::from(profile.mining_skill) * Decimal::new(5, 2);
    let hull_role = Decimal::from(2);
    let frigate = Decimal::ONE + Decimal::from(profile.mining_frigate_skill) * Decimal::new(5, 2);
    let upgrade = match profile.upgrade_type_id {
        None => Decimal::ONE,
        Some(MINING_LASER_UPGRADE_I) => Decimal::new(110, 2),
        Some(MINING_LASER_UPGRADE_II) => Decimal::new(1125, 3),
        Some(x) => return Err(MiningError::Unsupported(format!("upgrade type {x}"))),
    };
    let fleet = Decimal::ONE + profile.fleet_yield_bonus.0 / Decimal::ONE_HUNDRED;
    let per_cycle = CubicMetres(base * mining * hull_role * frigate * upgrade * fleet);
    let per_minute = CubicMetres(per_cycle.0 * Decimal::from(4));
    Ok(from_per_minute(per_minute,profile.mining_hold,vec!["expected critical-success yield, drones, implants, residue, and multiple-upgrade stacking are excluded".into()]))
}
fn from_per_minute(
    rate: CubicMetres,
    hold: CubicMetres,
    limitations: Vec<String>,
) -> YieldEstimate {
    let per_second = rate.0 / Decimal::from(60);
    let fill = if per_second > Decimal::ZERO {
        (hold.0 / per_second).ceil().to_u64().unwrap_or(u64::MAX)
    } else {
        u64::MAX
    };
    YieldEstimate {
        per_cycle: CubicMetres(rate.0 / Decimal::from(4)),
        cycle: Seconds(15),
        per_minute: rate,
        per_hour: CubicMetres(rate.0 * Decimal::from(60)),
        fill_time: Seconds(fill),
        limitations,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct OreMix {
    pub ore: Ore,
    pub fraction: Percent,
    pub unit_price: Isk,
}
#[derive(Debug, Clone, PartialEq)]
pub struct PlanInput {
    pub duration: Seconds,
    pub travel: Seconds,
    pub unload: Seconds,
    pub uptime: Percent,
    pub hold: CubicMetres,
    pub yield_per_minute: CubicMetres,
    pub ores: Vec<OreMix>,
    pub sales_tax: Percent,
    pub facility_fee: Percent,
}
#[derive(Debug, Clone, PartialEq)]
pub struct PlannedOre {
    pub type_id: i64,
    pub name: String,
    pub quantity: u64,
    pub volume: CubicMetres,
    pub gross: Isk,
}
#[derive(Debug, Clone, PartialEq)]
pub struct SessionPlan {
    pub mined_volume: CubicMetres,
    pub ores: Vec<PlannedOre>,
    pub mining_time: Seconds,
    pub unloading_trips: u64,
    pub gross: Isk,
    pub net: Isk,
    pub isk_per_hour: Isk,
    pub assumptions: Vec<String>,
}

pub fn plan_session(input: &PlanInput) -> Result<SessionPlan> {
    if input.uptime.0 < Decimal::ZERO || input.uptime.0 > Decimal::ONE_HUNDRED {
        return Err(MiningError::Invalid("uptime must be 0..=100%".into()));
    }
    let fraction_sum: Decimal = input.ores.iter().map(|x| x.fraction.0).sum();
    if fraction_sum != Decimal::ONE_HUNDRED {
        return Err(MiningError::Invalid("ore mixture must total 100%".into()));
    }
    let available = input.duration.0.saturating_sub(input.travel.0);
    let effective_rate =
        input.yield_per_minute.0 / Decimal::from(60) * input.uptime.0 / Decimal::ONE_HUNDRED;
    if effective_rate <= Decimal::ZERO || input.hold.0 <= Decimal::ZERO {
        return Err(MiningError::Invalid(
            "yield and hold must be positive".into(),
        ));
    }
    let fill_seconds = (input.hold.0 / effective_rate)
        .ceil()
        .to_u64()
        .unwrap_or(u64::MAX)
        .max(1);
    let mut remaining = available;
    let mut mined = Decimal::ZERO;
    let mut mining_seconds = 0;
    let mut trips = 0;
    while remaining >= fill_seconds {
        mined += input.hold.0;
        mining_seconds += fill_seconds;
        remaining -= fill_seconds;
        if remaining > input.unload.0 {
            remaining -= input.unload.0;
            trips += 1
        } else {
            break;
        }
    }
    if remaining > 0 {
        mined += (effective_rate * Decimal::from(remaining)).min(input.hold.0);
        mining_seconds += remaining;
    }
    let mut ores = Vec::new();
    let mut gross = Decimal::ZERO;
    for mix in &input.ores {
        let volume = mined * mix.fraction.0 / Decimal::ONE_HUNDRED;
        let quantity = (volume / mix.ore.unit_volume.0)
            .floor()
            .to_u64()
            .unwrap_or_default();
        let actual_volume = mix.ore.unit_volume.0 * Decimal::from(quantity);
        let value = mix.unit_price.0 * Decimal::from(quantity);
        gross += value;
        ores.push(PlannedOre {
            type_id: mix.ore.type_id,
            name: mix.ore.name.clone(),
            quantity,
            volume: CubicMetres(actual_volume),
            gross: Isk(value),
        });
    }
    let fee = (input.sales_tax.0 + input.facility_fee.0) / Decimal::ONE_HUNDRED;
    let net = gross * (Decimal::ONE - fee);
    let hours = Decimal::from(input.duration.0) / Decimal::from(3600);
    let hourly = if hours > Decimal::ZERO {
        net / hours
    } else {
        Decimal::ZERO
    };
    Ok(SessionPlan {
        mined_volume: CubicMetres(mined),
        ores,
        mining_time: Seconds(mining_seconds),
        unloading_trips: trips,
        gross: Isk(gross),
        net: Isk(net),
        isk_per_hour: Isk(hourly),
        assumptions: vec![
            "travel is deducted once; unloading is deducted only between completed holds".into(),
            "ore units are rounded down; a partial final hold is retained".into(),
        ],
    })
}

#[derive(Debug, Clone, PartialEq)]
pub enum ProcessingValue {
    Available {
        gross: Isk,
        net: Isk,
        haul_volume: CubicMetres,
    },
    Unavailable(String),
    Incomplete(String),
}
#[derive(Debug, Clone, PartialEq)]
pub struct ProcessingComparison {
    pub raw: ProcessingValue,
    pub compressed: ProcessingValue,
    pub refined: ProcessingValue,
}
pub struct ProcessingInput<'a> {
    pub ore: &'a Ore,
    pub quantity: u64,
    pub raw_price: Option<Isk>,
    pub compressed_price: Option<Isk>,
    pub material_prices: &'a HashMap<i64, Isk>,
    pub reprocessing_efficiency: Percent,
    pub has_compression: bool,
    pub has_reprocessing: bool,
    pub fee: Percent,
}
pub fn compare_processing(input: ProcessingInput<'_>) -> ProcessingComparison {
    let ProcessingInput {
        ore,
        quantity,
        raw_price,
        compressed_price,
        material_prices,
        reprocessing_efficiency,
        has_compression,
        has_reprocessing,
        fee,
    } = input;
    let net = |gross: Decimal| Isk(gross * (Decimal::ONE - fee.0 / Decimal::ONE_HUNDRED));
    let raw = raw_price.map_or_else(
        || ProcessingValue::Incomplete("raw executable price unavailable".into()),
        |p| {
            let g = p.0 * Decimal::from(quantity);
            ProcessingValue::Available {
                gross: Isk(g),
                net: net(g),
                haul_volume: CubicMetres(ore.unit_volume.0 * Decimal::from(quantity)),
            }
        },
    );
    let compressed = if !has_compression {
        ProcessingValue::Unavailable("compression facility access not confirmed".into())
    } else {
        match (&ore.compressed, compressed_price) {
            (Some(c), Some(p)) => {
                let units = quantity / c.units_per_raw.max(1);
                let g = p.0 * Decimal::from(units);
                ProcessingValue::Available {
                    gross: Isk(g),
                    net: net(g),
                    haul_volume: CubicMetres(c.unit_volume.0 * Decimal::from(units)),
                }
            }
            (None, _) => {
                ProcessingValue::Unavailable("official compression relationship unavailable".into())
            }
            (_, None) => {
                ProcessingValue::Incomplete("compressed executable price unavailable".into())
            }
        }
    };
    let refined = if !has_reprocessing {
        ProcessingValue::Unavailable("reprocessing facility access not confirmed".into())
    } else if quantity < ore.portion_size {
        ProcessingValue::Unavailable("quantity is below one official reprocessing portion".into())
    } else {
        let batches = quantity / ore.portion_size;
        let mut gross = Decimal::ZERO;
        let mut missing = false;
        for m in &ore.reprocessing {
            if let Some(price) = material_prices.get(&m.type_id) {
                let output = (Decimal::from(m.quantity * batches) * reprocessing_efficiency.0
                    / Decimal::ONE_HUNDRED)
                    .floor();
                gross += output * price.0
            } else {
                missing = true
            }
        }
        if missing {
            ProcessingValue::Incomplete("one or more material prices unavailable".into())
        } else {
            ProcessingValue::Available {
                gross: Isk(gross),
                net: net(gross),
                haul_volume: CubicMetres::ZERO,
            }
        }
    };
    ProcessingComparison {
        raw,
        compressed,
        refined,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct UpgradeComparison {
    pub current_type_id: Option<i64>,
    pub proposed_type_id: i64,
    pub yield_gain: Percent,
    pub acquisition_cost: Isk,
    pub additional_revenue_per_hour: Isk,
    pub payback: Option<Seconds>,
    pub skills_met: bool,
    pub fitting_feasibility: Option<bool>,
}
pub fn compare_upgrade(
    current_hourly_m3: CubicMetres,
    current_multiplier: Decimal,
    proposed_multiplier: Decimal,
    isk_per_m3: Decimal,
    cost: Isk,
    skills_met: bool,
    fitting_feasibility: Option<bool>,
) -> Result<UpgradeComparison> {
    if current_multiplier <= Decimal::ZERO || proposed_multiplier <= current_multiplier {
        return Err(MiningError::Invalid(
            "proposed multiplier must exceed current".into(),
        ));
    }
    let gain_ratio = proposed_multiplier / current_multiplier - Decimal::ONE;
    let revenue = current_hourly_m3.0 * gain_ratio * isk_per_m3;
    let payback = (revenue > Decimal::ZERO).then(|| {
        Seconds(
            (cost.0 / revenue * Decimal::from(3600))
                .ceil()
                .to_u64()
                .unwrap_or(u64::MAX),
        )
    });
    Ok(UpgradeComparison {
        current_type_id: None,
        proposed_type_id: 0,
        yield_gain: Percent(gain_ratio * Decimal::ONE_HUNDRED),
        acquisition_cost: cost,
        additional_revenue_per_hour: Isk(revenue),
        payback,
        skills_met,
        fitting_feasibility,
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LedgerKey {
    pub character_id: i64,
    pub date: String,
    pub system_id: i64,
    pub type_id: i64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LedgerEntry {
    pub key: LedgerKey,
    pub quantity: u64,
}
#[derive(Debug, Clone, Default)]
pub struct LedgerBook {
    entries: HashMap<LedgerKey, u64>,
}
impl LedgerBook {
    pub fn synchronize(&mut self, values: impl IntoIterator<Item = LedgerEntry>) {
        for value in values {
            self.entries.insert(value.key, value.quantity);
        }
    }
    pub fn aggregate(
        &self,
        volumes: &HashMap<i64, CubicMetres>,
        prices: &HashMap<i64, Isk>,
    ) -> LedgerSummary {
        let mut days = BTreeMap::new();
        let mut ores = HashMap::new();
        let mut systems = HashMap::new();
        let mut value = Decimal::ZERO;
        for (key, quantity) in &self.entries {
            *days.entry(key.date.clone()).or_insert(0) += *quantity;
            *ores.entry(key.type_id).or_insert(0) += *quantity;
            *systems.entry(key.system_id).or_insert(0) += *quantity;
            if let Some(p) = prices.get(&key.type_id) {
                value += p.0 * Decimal::from(*quantity)
            }
        }
        let volume = self
            .entries
            .iter()
            .map(|(k, q)| {
                volumes
                    .get(&k.type_id)
                    .map_or(Decimal::ZERO, |v| v.0 * Decimal::from(*q))
            })
            .sum();
        LedgerSummary {
            days,
            ores,
            systems,
            total_volume: CubicMetres(volume),
            current_reference_value: Isk(value),
        }
    }
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct LedgerSummary {
    pub days: BTreeMap<String, u64>,
    pub ores: HashMap<i64, u64>,
    pub systems: HashMap<i64, u64>,
    pub total_volume: CubicMetres,
    pub current_reference_value: Isk,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MiningSession {
    pub id: u64,
    pub started_at: i64,
    pub stopped_at: Option<i64>,
}
#[derive(Debug, Clone, Default)]
pub struct SessionTracker {
    next_id: u64,
    active: Option<MiningSession>,
    completed: Vec<MiningSession>,
}
impl SessionTracker {
    pub fn start(&mut self, now: i64) -> Result<&MiningSession> {
        if self.active.is_some() {
            return Err(MiningError::Invalid("session already active".into()));
        }
        self.next_id += 1;
        self.active = Some(MiningSession {
            id: self.next_id,
            started_at: now,
            stopped_at: None,
        });
        Ok(self.active.as_ref().expect("inserted"))
    }
    pub fn stop(&mut self, now: i64) -> Result<MiningSession> {
        let mut session = self
            .active
            .take()
            .ok_or_else(|| MiningError::Invalid("no active session".into()))?;
        if now < session.started_at {
            return Err(MiningError::Invalid("stop precedes start".into()));
        }
        session.stopped_at = Some(now);
        self.completed.push(session.clone());
        Ok(session)
    }
    pub fn active(&self) -> Option<&MiningSession> {
        self.active.as_ref()
    }
    pub fn completed(&self) -> &[MiningSession] {
        &self.completed
    }
}

pub fn decimal(value: impl Into<f64>) -> Decimal {
    Decimal::from_f64(value.into())
        .unwrap_or_default()
        .round_dp_with_strategy(6, RoundingStrategy::MidpointAwayFromZero)
}

#[cfg(test)]
mod tests;
