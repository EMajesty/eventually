//! Deterministic cross-activity planning. Providers adapt already-calculated
//! domain results into candidates; this crate never performs I/O or recreates
//! mining, market, navigation, or progression calculations.

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use thiserror::Error;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum PlannerError {
    #[error("invalid planning request: {0}")]
    Invalid(String),
    #[error("no candidates were supplied")]
    Empty,
}
pub type Result<T> = std::result::Result<T, PlannerError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivityCategory {
    Mining,
    Trading,
    Mission,
    Exploration,
    Progression,
    Industry,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SecurityCategory {
    High,
    Low,
    Null,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Feasibility {
    Feasible,
    Conditional,
    Infeasible,
    InsufficientInformation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PreferenceProfile {
    Balanced,
    Profit,
    Progression,
    Conservative,
    Casual,
    Custom,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Weights {
    pub financial_return: Decimal,
    pub progression: Decimal,
    pub risk_avoidance: Decimal,
    pub convenience: Decimal,
    pub data_confidence: Decimal,
    pub activity_preference: Decimal,
}
impl Weights {
    #[must_use]
    pub fn profile(profile: PreferenceProfile) -> Self {
        let values = match profile {
            PreferenceProfile::Balanced => [3, 3, 2, 2, 2, 2],
            PreferenceProfile::Profit => [6, 1, 1, 1, 2, 1],
            PreferenceProfile::Progression => [1, 6, 2, 2, 2, 2],
            PreferenceProfile::Conservative => [2, 2, 6, 3, 4, 1],
            PreferenceProfile::Casual => [2, 2, 3, 6, 2, 4],
            PreferenceProfile::Custom => [1; 6],
        };
        Self {
            financial_return: values[0].into(),
            progression: values[1].into(),
            risk_avoidance: values[2].into(),
            convenience: values[3].into(),
            data_confidence: values[4].into(),
            activity_preference: values[5].into(),
        }
    }
    fn validate(&self) -> bool {
        let xs = [
            self.financial_return,
            self.progression,
            self.risk_avoidance,
            self.convenience,
            self.data_confidence,
            self.activity_preference,
        ];
        xs.iter().all(|x| *x >= Decimal::ZERO) && xs.iter().any(|x| *x > Decimal::ZERO)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanningRequest {
    pub duration_seconds: u64,
    pub capital_isk: Decimal,
    pub capital_reserve_isk: Decimal,
    pub maximum_expenditure_isk: Decimal,
    pub cargo_m3: Decimal,
    pub mining_hold_m3: Decimal,
    pub character_location: Option<i64>,
    pub planning_origin: Option<i64>,
    pub maximum_jumps: u16,
    pub allowed_security: BTreeSet<SecurityCategory>,
    pub avoided_systems: BTreeSet<i64>,
    pub avoided_regions: BTreeSet<i64>,
    pub return_system: Option<i64>,
    pub allowed_activities: BTreeSet<ActivityCategory>,
    pub preference_profile: PreferenceProfile,
    pub weights: Weights,
}
impl PlanningRequest {
    pub fn validate(&self) -> Result<()> {
        if self.duration_seconds == 0 {
            return Err(PlannerError::Invalid("duration must be positive".into()));
        }
        if [
            self.capital_isk,
            self.capital_reserve_isk,
            self.maximum_expenditure_isk,
            self.cargo_m3,
            self.mining_hold_m3,
        ]
        .iter()
        .any(|x| *x < Decimal::ZERO)
        {
            return Err(PlannerError::Invalid(
                "money and capacities cannot be negative".into(),
            ));
        }
        if self.capital_reserve_isk > self.capital_isk {
            return Err(PlannerError::Invalid(
                "capital reserve exceeds available capital".into(),
            ));
        }
        if self.allowed_activities.is_empty() || self.allowed_security.is_empty() {
            return Err(PlannerError::Invalid(
                "at least one activity and security category must be allowed".into(),
            ));
        }
        if !self.weights.validate() {
            return Err(PlannerError::Invalid(
                "objective weights must be non-negative with at least one positive value".into(),
            ));
        }
        Ok(())
    }
    #[must_use]
    pub fn spendable_isk(&self) -> Decimal {
        (self.capital_isk - self.capital_reserve_isk)
            .min(self.maximum_expenditure_isk)
            .max(Decimal::ZERO)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RequiredResources {
    pub capital_isk: Decimal,
    pub cargo_m3: Decimal,
    pub mining_hold_m3: Decimal,
    pub required_skills_met: Option<bool>,
    pub required_facility_available: Option<bool>,
    pub resource_availability_confirmed: Option<bool>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Travel {
    pub jumps: Option<u16>,
    pub systems: Vec<i64>,
    #[serde(default)]
    pub regions: Vec<i64>,
    pub security: BTreeSet<SecurityCategory>,
    pub travel_seconds: u64,
    pub return_seconds: u64,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DataQuality {
    pub freshness: String,
    pub completeness_percent: u8,
    pub observed_at: Option<i64>,
    pub sample_count: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HistoricalSample {
    pub duration_seconds: u64,
    pub attributed_net_isk: Option<Decimal>,
    pub productivity_units: Option<Decimal>,
    pub confirmed: bool,
    pub observed_at: i64,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HistoricalCalibration {
    pub sample_count: usize,
    pub period_start: i64,
    pub period_end: i64,
    pub median_net_isk_per_hour: Option<Decimal>,
    pub median_productivity_per_hour: Option<Decimal>,
    pub sufficient: bool,
    pub limitations: Vec<String>,
}

#[must_use]
pub fn calibrate(samples: &[HistoricalSample], minimum_samples: usize) -> HistoricalCalibration {
    let usable: Vec<_> = samples
        .iter()
        .filter(|x| x.confirmed && x.duration_seconds > 0)
        .collect();
    let median = |mut xs: Vec<Decimal>| {
        if xs.is_empty() {
            return None;
        }
        xs.sort();
        let n = xs.len();
        Some(if n % 2 == 1 {
            xs[n / 2]
        } else {
            (xs[n / 2 - 1] + xs[n / 2]) / Decimal::TWO
        })
    };
    let net = median(
        usable
            .iter()
            .filter_map(|x| {
                x.attributed_net_isk
                    .map(|v| v * Decimal::from(3600) / Decimal::from(x.duration_seconds))
            })
            .collect(),
    );
    let productivity = median(
        usable
            .iter()
            .filter_map(|x| {
                x.productivity_units
                    .map(|v| v * Decimal::from(3600) / Decimal::from(x.duration_seconds))
            })
            .collect(),
    );
    HistoricalCalibration{sample_count:usable.len(),period_start:usable.iter().map(|x|x.observed_at).min().unwrap_or(0),period_end:usable.iter().map(|x|x.observed_at).max().unwrap_or(0),median_net_isk_per_hour:net,median_productivity_per_hour:productivity,sufficient:usable.len()>=minimum_samples,limitations:vec!["only explicit confirmed session attribution is included; sparse wallet observations are excluded".into()]}
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActivityCandidate {
    pub id: String,
    pub category: ActivityCategory,
    pub title: String,
    pub required: RequiredResources,
    pub duration_seconds: u64,
    #[serde(default)]
    pub duration_known: bool,
    pub gross_revenue_isk: Option<Decimal>,
    pub costs_isk: Option<Decimal>,
    pub net_revenue_isk: Option<Decimal>,
    pub progression: Option<Decimal>,
    /// Relative deterministic indicator, not a probability.
    pub risk: Option<Decimal>,
    pub convenience: Option<Decimal>,
    pub user_preference: Option<Decimal>,
    pub travel: Travel,
    pub quality: DataQuality,
    pub assumptions: Vec<String>,
    pub unsupported: Vec<String>,
    pub dependencies: Vec<String>,
}

/// Engine-neutral adapter input. Monetary and duration values must already be
/// calculated by their owning domain service; the planner does no recalculation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProviderResult {
    pub stable_id: String,
    pub category: ActivityCategory,
    pub title: String,
    pub duration_seconds: Option<u64>,
    pub gross_revenue_isk: Option<Decimal>,
    pub costs_isk: Option<Decimal>,
    pub net_revenue_isk: Option<Decimal>,
    pub progression: Option<Decimal>,
    pub risk: Option<Decimal>,
    pub convenience: Option<Decimal>,
    pub required: RequiredResources,
    pub travel: Travel,
    pub quality: DataQuality,
    pub assumptions: Vec<String>,
    pub unsupported: Vec<String>,
    pub dependencies: Vec<String>,
}

#[must_use]
pub fn from_provider(result: ProviderResult) -> ActivityCandidate {
    let mut unsupported = result.unsupported;
    let duration_known = result.duration_seconds.is_some();
    let duration_seconds = result.duration_seconds.unwrap_or_else(|| {
        unsupported
            .push("activity duration is unknown; explicit override required for scheduling".into());
        0
    });
    ActivityCandidate {
        id: result.stable_id,
        category: result.category,
        title: result.title,
        required: result.required,
        duration_seconds,
        duration_known,
        gross_revenue_isk: result.gross_revenue_isk,
        costs_isk: result.costs_isk,
        net_revenue_isk: result.net_revenue_isk,
        progression: result.progression,
        risk: result.risk,
        convenience: result.convenience,
        user_preference: None,
        travel: result.travel,
        quality: result.quality,
        assumptions: result.assumptions,
        unsupported,
        dependencies: result.dependencies,
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FeasibilityResult {
    pub status: Feasibility,
    pub reasons: Vec<String>,
}

#[must_use]
pub fn evaluate(candidate: &ActivityCandidate, request: &PlanningRequest) -> FeasibilityResult {
    let mut hard = vec![];
    let mut unknown = vec![];
    let mut conditional = vec![];
    if !request.allowed_activities.contains(&candidate.category) {
        hard.push("activity category is disabled".into());
    }
    if candidate.duration_seconds > request.duration_seconds {
        hard.push("estimated duration exceeds available time".into());
    }
    if !candidate.duration_known {
        unknown.push("activity duration is unknown".into());
    }
    if candidate.required.capital_isk > request.spendable_isk() {
        hard.push("capital requirement exceeds spendable capital".into());
    }
    if candidate.required.cargo_m3 > request.cargo_m3 {
        hard.push("general cargo requirement exceeds explicit capacity".into());
    }
    if candidate.required.mining_hold_m3 > request.mining_hold_m3 {
        hard.push("mining hold requirement exceeds explicit capacity".into());
    }
    if candidate
        .travel
        .jumps
        .is_some_and(|x| x > request.maximum_jumps)
    {
        hard.push("route exceeds maximum jump distance".into());
    }
    if !candidate
        .travel
        .security
        .is_subset(&request.allowed_security)
    {
        hard.push("route violates security constraints".into());
    }
    if candidate
        .travel
        .systems
        .iter()
        .any(|x| request.avoided_systems.contains(x))
    {
        hard.push("route contains an avoided system".into());
    }
    if candidate
        .travel
        .regions
        .iter()
        .any(|x| request.avoided_regions.contains(x))
    {
        hard.push("route contains an avoided region".into());
    }
    match candidate.required.required_skills_met {
        Some(false) => hard.push("required skills are missing".into()),
        None => unknown.push("skill readiness is unknown".into()),
        _ => {}
    }
    match candidate.required.required_facility_available {
        Some(false) => hard.push("required facility is unavailable".into()),
        None => unknown.push("required facility access is unknown".into()),
        _ => {}
    }
    match candidate.required.resource_availability_confirmed {
        Some(false) => hard.push("required resource is unavailable".into()),
        None => conditional.push("resource availability is unconfirmed".into()),
        _ => {}
    }
    if !hard.is_empty() {
        return FeasibilityResult {
            status: Feasibility::Infeasible,
            reasons: hard,
        };
    }
    if !unknown.is_empty() {
        return FeasibilityResult {
            status: Feasibility::InsufficientInformation,
            reasons: unknown,
        };
    }
    if !conditional.is_empty() || candidate.quality.completeness_percent < 100 {
        conditional.push("result data is incomplete".into());
        return FeasibilityResult {
            status: Feasibility::Conditional,
            reasons: conditional,
        };
    }
    FeasibilityResult {
        status: Feasibility::Feasible,
        reasons: vec![],
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ScoreComponents {
    pub financial: Option<Decimal>,
    pub progression: Option<Decimal>,
    pub risk_avoidance: Option<Decimal>,
    pub convenience: Option<Decimal>,
    pub confidence: Decimal,
    pub preference: Option<Decimal>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScoredCandidate {
    pub candidate: ActivityCandidate,
    pub feasibility: FeasibilityResult,
    pub components: ScoreComponents,
    pub score: Decimal,
    pub comparable_weight: Decimal,
    pub pareto_dominated: bool,
}

fn normalize(value: Decimal, values: &[Decimal], inverse: bool) -> Decimal {
    let Some(min) = values.iter().min() else {
        return Decimal::ZERO;
    };
    let Some(max) = values.iter().max() else {
        return Decimal::ZERO;
    };
    if min == max {
        return Decimal::ONE;
    }
    let x = (value - *min) / (*max - *min);
    if inverse { Decimal::ONE - x } else { x }
}

/// Missing dimensions contribute neither zero nor weight. Scores are the
/// weighted mean of known dimensions and expose their comparable weight.
pub fn score(
    candidates: Vec<ActivityCandidate>,
    request: &PlanningRequest,
) -> Result<Vec<ScoredCandidate>> {
    request.validate()?;
    if candidates.is_empty() {
        return Err(PlannerError::Empty);
    }
    if candidates
        .iter()
        .any(|x| x.id.trim().is_empty() || x.quality.completeness_percent > 100)
    {
        return Err(PlannerError::Invalid(
            "candidate identifiers must be non-empty and completeness must be 0..=100".into(),
        ));
    }
    let finances: Vec<_> = candidates
        .iter()
        .filter_map(|x| x.net_revenue_isk)
        .collect();
    let progress: Vec<_> = candidates.iter().filter_map(|x| x.progression).collect();
    let risks: Vec<_> = candidates.iter().filter_map(|x| x.risk).collect();
    let conveniences: Vec<_> = candidates.iter().filter_map(|x| x.convenience).collect();
    let prefs: Vec<_> = candidates
        .iter()
        .filter_map(|x| x.user_preference)
        .collect();
    let mut out: Vec<_> = candidates
        .into_iter()
        .map(|candidate| {
            let feasibility = evaluate(&candidate, request);
            let components = ScoreComponents {
                financial: candidate
                    .net_revenue_isk
                    .map(|x| normalize(x, &finances, false)),
                progression: candidate
                    .progression
                    .map(|x| normalize(x, &progress, false)),
                risk_avoidance: candidate.risk.map(|x| normalize(x, &risks, true)),
                convenience: candidate
                    .convenience
                    .map(|x| normalize(x, &conveniences, false)),
                confidence: Decimal::from(candidate.quality.completeness_percent)
                    / Decimal::ONE_HUNDRED,
                preference: candidate
                    .user_preference
                    .map(|x| normalize(x, &prefs, false)),
            };
            let pairs = [
                (components.financial, request.weights.financial_return),
                (components.progression, request.weights.progression),
                (components.risk_avoidance, request.weights.risk_avoidance),
                (components.convenience, request.weights.convenience),
                (Some(components.confidence), request.weights.data_confidence),
                (components.preference, request.weights.activity_preference),
            ];
            let (weighted, weight) = pairs
                .into_iter()
                .filter_map(|(v, w)| v.map(|v| (v * w, w)))
                .fold((Decimal::ZERO, Decimal::ZERO), |(av, aw), (v, w)| {
                    (av + v, aw + w)
                });
            let score = if matches!(feasibility.status, Feasibility::Infeasible) {
                Decimal::ZERO
            } else if weight > Decimal::ZERO {
                weighted / weight
            } else {
                Decimal::ZERO
            };
            ScoredCandidate {
                candidate,
                feasibility,
                components,
                score,
                comparable_weight: weight,
                pareto_dominated: false,
            }
        })
        .collect();
    mark_pareto(&mut out);
    out.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| a.candidate.id.cmp(&b.candidate.id))
    });
    Ok(out)
}

fn dominates(a: &ScoredCandidate, b: &ScoredCandidate) -> bool {
    if matches!(a.feasibility.status, Feasibility::Infeasible)
        | matches!(b.feasibility.status, Feasibility::Infeasible)
    {
        return false;
    }
    let pairs = [
        (
            a.candidate.net_revenue_isk,
            b.candidate.net_revenue_isk,
            false,
        ),
        (a.candidate.progression, b.candidate.progression, false),
        (a.candidate.risk, b.candidate.risk, true),
        (
            Some(Decimal::from(a.candidate.duration_seconds)),
            Some(Decimal::from(b.candidate.duration_seconds)),
            true,
        ),
    ];
    let mut better = false;
    let mut compared = false;
    for (x, y, inverse) in pairs {
        if let (Some(x), Some(y)) = (x, y) {
            compared = true;
            if (!inverse && x < y) || (inverse && x > y) {
                return false;
            }
            if x != y {
                better = true
            }
        }
    }
    compared && better
}
fn mark_pareto(xs: &mut [ScoredCandidate]) {
    for i in 0..xs.len() {
        xs[i].pareto_dominated = (0..xs.len()).any(|j| i != j && dominates(&xs[j], &xs[i]));
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OperationStep {
    pub candidate_id: String,
    pub category: ActivityCategory,
    pub title: String,
    pub preparation_seconds: u64,
    pub travel_seconds: u64,
    pub active_seconds: u64,
    pub completion_seconds: u64,
    pub total_seconds: u64,
    pub capital_committed_isk: Decimal,
    pub expected_net_isk: Option<Decimal>,
    pub assumptions: Vec<String>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OperationPlan {
    pub request: PlanningRequest,
    pub ranked: Vec<ScoredCandidate>,
    pub sequence: Vec<OperationStep>,
    pub used_seconds: u64,
    pub committed_capital_isk: Decimal,
    pub expected_net_isk: Option<Decimal>,
    pub heuristic: String,
    pub warnings: Vec<String>,
}

/// Bounded deterministic greedy scheduler. Capital is not recycled between
/// steps and uncertain proceeds never fund later steps.
pub fn plan(
    request: PlanningRequest,
    candidates: Vec<ActivityCandidate>,
    limit: usize,
) -> Result<OperationPlan> {
    let ranked = score(candidates, &request)?;
    let mut used: u64 = 0;
    let mut capital = Decimal::ZERO;
    let mut sequence = vec![];
    let mut net = Some(Decimal::ZERO);
    let mut completed = BTreeSet::new();
    for row in &ranked {
        if sequence.len() >= limit.max(1)
            || !matches!(
                row.feasibility.status,
                Feasibility::Feasible | Feasibility::Conditional
            )
        {
            continue;
        }
        if row
            .candidate
            .dependencies
            .iter()
            .any(|x| !completed.contains(x))
        {
            continue;
        }
        if used.saturating_add(row.candidate.duration_seconds) > request.duration_seconds {
            continue;
        }
        if capital + row.candidate.required.capital_isk > request.spendable_isk() {
            continue;
        }
        used += row.candidate.duration_seconds;
        capital += row.candidate.required.capital_isk;
        net = match (net, row.candidate.net_revenue_isk) {
            (Some(a), Some(b)) => Some(a + b),
            _ => None,
        };
        completed.insert(row.candidate.id.clone());
        let travel = row.candidate.travel.travel_seconds + row.candidate.travel.return_seconds;
        sequence.push(OperationStep {
            candidate_id: row.candidate.id.clone(),
            category: row.candidate.category,
            title: row.candidate.title.clone(),
            preparation_seconds: 0,
            travel_seconds: travel,
            active_seconds: row.candidate.duration_seconds.saturating_sub(travel),
            completion_seconds: 0,
            total_seconds: row.candidate.duration_seconds,
            capital_committed_isk: row.candidate.required.capital_isk,
            expected_net_isk: row.candidate.net_revenue_isk,
            assumptions: row.candidate.assumptions.clone(),
        });
    }
    Ok(OperationPlan{request,ranked,sequence,used_seconds:used,committed_capital_isk:capital,expected_net_isk:net,heuristic:"greedy normalized preference score with stable identifier tie-break; capital is not recycled; not globally optimal".into(),warnings:vec!["unknown financial outcomes remain unknown".into(),"plans are proposals, not evidence that activities occurred".into()]})
}

/// Convenience constructor used by service adapters. Financial fields stay
/// optional, so exploration/progression candidates are never coerced to zero.
#[must_use]
pub fn candidate(
    id: &str,
    category: ActivityCategory,
    title: &str,
    duration_seconds: u64,
    net: Option<Decimal>,
) -> ActivityCandidate {
    ActivityCandidate {
        id: id.into(),
        category,
        title: title.into(),
        required: RequiredResources {
            capital_isk: Decimal::ZERO,
            cargo_m3: Decimal::ZERO,
            mining_hold_m3: Decimal::ZERO,
            required_skills_met: Some(true),
            required_facility_available: Some(true),
            resource_availability_confirmed: Some(true),
        },
        duration_seconds,
        duration_known: true,
        gross_revenue_isk: net,
        costs_isk: Some(Decimal::ZERO),
        net_revenue_isk: net,
        progression: None,
        risk: None,
        convenience: None,
        user_preference: None,
        travel: Travel {
            jumps: Some(0),
            systems: vec![],
            regions: vec![],
            security: BTreeSet::new(),
            travel_seconds: 0,
            return_seconds: 0,
        },
        quality: DataQuality {
            freshness: "local".into(),
            completeness_percent: 100,
            observed_at: None,
            sample_count: 0,
        },
        assumptions: vec![],
        unsupported: vec![],
        dependencies: vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn request() -> PlanningRequest {
        PlanningRequest {
            duration_seconds: 5400,
            capital_isk: 10_000.into(),
            capital_reserve_isk: 1_000.into(),
            maximum_expenditure_isk: 9_000.into(),
            cargo_m3: 400.into(),
            mining_hold_m3: 5000.into(),
            character_location: Some(1),
            planning_origin: None,
            maximum_jumps: 5,
            allowed_security: BTreeSet::from([SecurityCategory::High]),
            avoided_systems: BTreeSet::new(),
            avoided_regions: BTreeSet::new(),
            return_system: None,
            allowed_activities: BTreeSet::from([
                ActivityCategory::Mining,
                ActivityCategory::Trading,
                ActivityCategory::Mission,
                ActivityCategory::Exploration,
                ActivityCategory::Progression,
            ]),
            preference_profile: PreferenceProfile::Balanced,
            weights: Weights::profile(PreferenceProfile::Balanced),
        }
    }
    #[test]
    fn validates_hard_constraints() {
        let mut c = candidate(
            "trade",
            ActivityCategory::Trading,
            "Trade",
            100,
            Some(100.into()),
        );
        c.required.capital_isk = 10_000.into();
        assert_eq!(evaluate(&c, &request()).status, Feasibility::Infeasible);
    }
    #[test]
    fn unknown_income_is_not_zero() {
        let a = candidate(
            "explore",
            ActivityCategory::Exploration,
            "Explore",
            100,
            None,
        );
        let b = candidate(
            "mine",
            ActivityCategory::Mining,
            "Mine",
            100,
            Some(10.into()),
        );
        let rows = score(vec![a, b], &request()).unwrap();
        let e = rows.iter().find(|x| x.candidate.id == "explore").unwrap();
        assert_eq!(e.components.financial, None);
        assert!(
            e.comparable_weight
                < rows
                    .iter()
                    .find(|x| x.candidate.id == "mine")
                    .unwrap()
                    .comparable_weight
        );
    }
    #[test]
    fn equal_values_normalize_stably() {
        let rows = score(
            vec![
                candidate("b", ActivityCategory::Mining, "B", 10, Some(5.into())),
                candidate("a", ActivityCategory::Mining, "A", 10, Some(5.into())),
            ],
            &request(),
        )
        .unwrap();
        assert_eq!(rows[0].components.financial, Some(Decimal::ONE));
        assert_eq!(rows[0].candidate.id, "a");
    }
    #[test]
    fn pareto_preserves_tradeoffs() {
        let mut profit = candidate(
            "profit",
            ActivityCategory::Trading,
            "P",
            100,
            Some(100.into()),
        );
        profit.risk = Some(10.into());
        let mut safe = candidate("safe", ActivityCategory::Mission, "S", 100, Some(10.into()));
        safe.risk = Some(1.into());
        let rows = score(vec![profit, safe], &request()).unwrap();
        assert!(rows.iter().all(|x| !x.pareto_dominated));
    }
    #[test]
    fn scheduler_does_not_recycle_capital_or_uncertain_sales() {
        let mut a = candidate("a", ActivityCategory::Trading, "A", 100, Some(100.into()));
        a.required.capital_isk = 6000.into();
        let mut b = candidate("b", ActivityCategory::Trading, "B", 100, None);
        b.required.capital_isk = 6000.into();
        let p = plan(request(), vec![a, b], 5).unwrap();
        assert_eq!(p.sequence.len(), 1);
    }
    #[test]
    fn route_security_is_hard() {
        let mut c = candidate("x", ActivityCategory::Exploration, "X", 100, None);
        c.travel.security.insert(SecurityCategory::Low);
        assert_eq!(evaluate(&c, &request()).status, Feasibility::Infeasible);
    }
    #[test]
    fn calibration_requires_confirmed_coverage() {
        let rows = vec![
            HistoricalSample {
                duration_seconds: 1800,
                attributed_net_isk: Some(Decimal::from(10)),
                productivity_units: None,
                confirmed: true,
                observed_at: 1,
            },
            HistoricalSample {
                duration_seconds: 1800,
                attributed_net_isk: Some(Decimal::from(999)),
                productivity_units: None,
                confirmed: false,
                observed_at: 2,
            },
        ];
        let c = calibrate(&rows, 2);
        assert_eq!(c.sample_count, 1);
        assert!(!c.sufficient);
        assert_eq!(c.median_net_isk_per_hour, Some(Decimal::from(20)));
    }
}
