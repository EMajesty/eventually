//! Deterministic historical models, event derivation and irregular-sample aggregation.
//! This crate owns no storage, network, UI or AI behavior. Timestamps are UTC Unix seconds.

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObservationKind {
    WalletBalance,
    Location,
    Ship,
    Online,
    TotalSkillPoints,
    SkillLevel,
    SkillQueue,
    MiningLedger,
    WalletJournal,
    WalletTransaction,
    MarketOrder,
    MarketPrice,
    SystemActivity,
    AssetValuation,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Observation {
    pub character_id: Option<i64>,
    pub kind: ObservationKind,
    pub entity_id: Option<i64>,
    pub source_key: String,
    pub source_timestamp: i64,
    pub retrieved_at: i64,
    pub completeness: String,
    pub value: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventCategory {
    Financial,
    Skill,
    Ship,
    Location,
    Mining,
    Trading,
    Mission,
    Goal,
    Session,
    Note,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CareerEvent {
    pub category: EventCategory,
    pub occurred_at: i64,
    pub title: String,
    pub detail: String,
    pub entity_id: Option<i64>,
    pub observed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivityKind {
    Mining,
    Trading,
    Exploration,
    Missions,
    Industry,
    Hauling,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionState {
    Running,
    Paused,
    Completed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivitySession {
    pub id: i64,
    pub character_id: i64,
    pub kind: ActivityKind,
    pub label: String,
    pub started_at: i64,
    pub ended_at: Option<i64>,
    pub paused_at: Option<i64>,
    pub paused_seconds: i64,
    pub state: SessionState,
    pub start_system_id: Option<i64>,
    pub end_system_id: Option<i64>,
    pub start_wallet: Option<Decimal>,
    pub end_wallet: Option<Decimal>,
    pub attributed_revenue: Option<Decimal>,
    pub attributed_cost: Option<Decimal>,
    pub notes: String,
}

impl ActivitySession {
    #[must_use]
    pub fn recorded_seconds(&self, now: i64) -> i64 {
        let end = self.ended_at.unwrap_or(now).max(self.started_at);
        let active_pause = self
            .paused_at
            .map_or(0, |paused| end.saturating_sub(paused));
        end.saturating_sub(self.started_at)
            .saturating_sub(self.paused_seconds)
            .saturating_sub(active_pause)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sample {
    pub timestamp: i64,
    pub value: Decimal,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Summary {
    pub count: usize,
    pub minimum: Option<Decimal>,
    pub maximum: Option<Decimal>,
    pub median: Option<Decimal>,
    pub first: Option<Decimal>,
    pub last: Option<Decimal>,
    pub change: Option<Decimal>,
    pub coverage_start: Option<i64>,
    pub coverage_end: Option<i64>,
}

#[must_use]
pub fn summarize(samples: &[Sample]) -> Summary {
    let mut ordered = samples.to_vec();
    ordered.sort_by_key(|sample| sample.timestamp);
    let mut values: Vec<_> = ordered.iter().map(|sample| sample.value).collect();
    values.sort_unstable();
    let median = match values.len() {
        0 => None,
        n if n % 2 == 1 => Some(values[n / 2]),
        n => Some((values[n / 2 - 1] + values[n / 2]) / Decimal::TWO),
    };
    let first = ordered.first().map(|sample| sample.value);
    let last = ordered.last().map(|sample| sample.value);
    Summary {
        count: samples.len(),
        minimum: values.first().copied(),
        maximum: values.last().copied(),
        median,
        first,
        last,
        change: first.zip(last).map(|(a, b)| b - a),
        coverage_start: ordered.first().map(|sample| sample.timestamp),
        coverage_end: ordered.last().map(|sample| sample.timestamp),
    }
}

#[must_use]
pub fn daily_buckets(samples: &[Sample], utc_offset_seconds: i32) -> BTreeMap<i64, Vec<Sample>> {
    let offset = i64::from(utc_offset_seconds);
    let mut buckets = BTreeMap::new();
    for sample in samples {
        let local = sample.timestamp.saturating_add(offset);
        let day = local.div_euclid(86_400);
        let utc_bucket = day.saturating_mul(86_400).saturating_sub(offset);
        buckets
            .entry(utc_bucket)
            .or_insert_with(Vec::new)
            .push(sample.clone());
    }
    buckets
}

#[must_use]
pub fn derive_change(previous: &Observation, current: &Observation) -> Option<CareerEvent> {
    if previous.character_id != current.character_id
        || previous.kind != current.kind
        || previous.value == current.value
    {
        return None;
    }
    let (category, title, detail) = match current.kind {
        ObservationKind::WalletBalance => (
            EventCategory::Financial,
            "Wallet balance changed",
            format!("Observed {} → {}", previous.value, current.value),
        ),
        ObservationKind::Location => (
            EventCategory::Location,
            "Character location changed",
            format!("Observed system {} → {}", previous.value, current.value),
        ),
        ObservationKind::Ship => (
            EventCategory::Ship,
            "Current ship changed",
            format!(
                "Observed ship {} → {}; acquisition is not implied",
                previous.value, current.value
            ),
        ),
        ObservationKind::TotalSkillPoints | ObservationKind::SkillLevel => (
            EventCategory::Skill,
            "Skill progression observed",
            format!(
                "Observed {} → {}; exact completion time is unknown",
                previous.value, current.value
            ),
        ),
        ObservationKind::SkillQueue => (
            EventCategory::Skill,
            "Skill queue changed",
            "A different queue state was observed".into(),
        ),
        ObservationKind::MiningLedger => (
            EventCategory::Mining,
            "Mining ledger increased",
            format!(
                "Observed {} → {}; no session attribution inferred",
                previous.value, current.value
            ),
        ),
        ObservationKind::WalletTransaction => (
            EventCategory::Trading,
            "Market transaction observed",
            current.value.clone(),
        ),
        _ => return None,
    };
    Some(CareerEvent {
        category,
        occurred_at: current.source_timestamp,
        title: title.into(),
        detail,
        entity_id: current.entity_id,
        observed: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn irregular_samples_are_not_interpolated() {
        let samples = vec![
            Sample {
                timestamp: 10,
                value: Decimal::from(10),
            },
            Sample {
                timestamp: 11,
                value: Decimal::from(30),
            },
            Sample {
                timestamp: 10_000,
                value: Decimal::from(20),
            },
        ];
        let summary = summarize(&samples);
        assert_eq!(summary.count, 3);
        assert_eq!(summary.median, Some(Decimal::from(20)));
        assert_eq!(summary.change, Some(Decimal::from(10)));
    }

    #[test]
    fn local_day_boundary_is_explicit() {
        let samples = vec![
            Sample {
                timestamp: 82_799,
                value: Decimal::ONE,
            },
            Sample {
                timestamp: 82_800,
                value: Decimal::TWO,
            },
        ];
        assert_eq!(daily_buckets(&samples, 3_600).len(), 2);
        assert_eq!(daily_buckets(&samples, 0).len(), 1);
    }

    #[test]
    fn derivation_is_deterministic_and_conservative() {
        let before = Observation {
            character_id: Some(7),
            kind: ObservationKind::Ship,
            entity_id: Some(1),
            source_key: "ship".into(),
            source_timestamp: 1,
            retrieved_at: 1,
            completeness: "complete".into(),
            value: "Venture".into(),
        };
        let mut after = before.clone();
        after.value = "Retriever".into();
        after.source_timestamp = 2;
        let event = derive_change(&before, &after).unwrap();
        assert!(event.detail.contains("not implied"));
        assert!(derive_change(&after, &after).is_none());
    }

    #[test]
    fn paused_time_is_not_counted() {
        let session = ActivitySession {
            id: 1,
            character_id: 7,
            kind: ActivityKind::Mining,
            label: "ore".into(),
            started_at: 100,
            ended_at: Some(200),
            paused_at: None,
            paused_seconds: 30,
            state: SessionState::Completed,
            start_system_id: None,
            end_system_id: None,
            start_wallet: None,
            end_wallet: None,
            attributed_revenue: None,
            attributed_cost: None,
            notes: String::new(),
        };
        assert_eq!(session.recorded_seconds(999), 70);
    }

    #[test]
    fn active_pause_is_not_counted_for_open_session() {
        let session = ActivitySession {
            id: 1,
            character_id: 7,
            kind: ActivityKind::Mining,
            label: "ore".into(),
            started_at: 100,
            ended_at: None,
            paused_at: Some(180),
            paused_seconds: 30,
            state: SessionState::Paused,
            start_system_id: None,
            end_system_id: None,
            start_wallet: None,
            end_wallet: None,
            attributed_revenue: None,
            attributed_cost: None,
            notes: String::new(),
        };
        assert_eq!(session.recorded_seconds(250), 50);
    }
}
