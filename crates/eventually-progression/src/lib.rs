//! Deterministic mission, readiness, skill-plan, and personal-goal domain logic.
//! This crate deliberately has no network, database, terminal, or AI dependency.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Provenance {
    Manual,
    OfficialStatic,
    ObservedCharacter,
    AiInterpretation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MissionStatus {
    Draft,
    Active,
    Completed,
    Archived,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceRef {
    pub url: String,
    pub title: String,
    pub retrieved_at: i64,
    pub verified: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MissionObjective {
    pub id: i64,
    pub description: String,
    pub completed: bool,
    pub provenance: Provenance,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MissionRecord {
    pub id: i64,
    pub character_id: i64,
    pub name: String,
    pub category: Option<String>,
    pub level: Option<u8>,
    pub briefing: String,
    pub agent_id: Option<i64>,
    pub origin_system_id: Option<i64>,
    pub destination_system_id: Option<i64>,
    pub rewards: Option<String>,
    pub notes: String,
    pub status: MissionStatus,
    pub provenance: Provenance,
    pub created_at: i64,
    pub completed_at: Option<i64>,
    pub objectives: Vec<MissionObjective>,
    pub sources: Vec<SourceRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MissionDraft {
    pub name: String,
    pub briefing: String,
    pub objectives: Vec<String>,
    pub required_items: Vec<(i64, u64)>,
    pub destination_system_id: Option<i64>,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ValidationError {
    #[error("mission name is required")]
    MissingName,
    #[error("mission input exceeds the {0}-byte limit")]
    TooLarge(usize),
    #[error("an objective is empty")]
    EmptyObjective,
    #[error("mission level must be between 1 and 5")]
    InvalidLevel,
}

pub const MAX_BRIEFING_BYTES: usize = 1_048_576;

pub fn validate_draft(draft: &MissionDraft) -> Result<(), ValidationError> {
    if draft.name.trim().is_empty() {
        return Err(ValidationError::MissingName);
    }
    if draft.briefing.len() > MAX_BRIEFING_BYTES {
        return Err(ValidationError::TooLarge(MAX_BRIEFING_BYTES));
    }
    if draft.objectives.iter().any(|x| x.trim().is_empty()) {
        return Err(ValidationError::EmptyObjective);
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillRequirement {
    pub skill_id: i64,
    pub name: String,
    pub level: u8,
    pub rank: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedSkill {
    pub skill_id: i64,
    pub name: String,
    pub current_level: u8,
    pub target_level: u8,
    pub rank: u32,
    pub missing_skill_points: u64,
    pub already_queued: bool,
}

/// Official EVE formula: 250 * rank * 2^(2.5 * (level - 1)), rounded up.
#[must_use]
pub fn skill_points_for_level(rank: u32, level: u8) -> Option<u64> {
    if level == 0 {
        return Some(0);
    }
    if level > 5 || rank == 0 {
        return None;
    }
    Some((250.0 * f64::from(rank) * 2f64.powf(2.5 * f64::from(level - 1))).ceil() as u64)
}

/// Deduplicates shared prerequisites while retaining first-seen deterministic order.
#[must_use]
pub fn plan_skills(
    requirements: &[SkillRequirement],
    trained: &BTreeMap<i64, u8>,
    queued: &BTreeSet<i64>,
) -> Vec<PlannedSkill> {
    let mut order = Vec::new();
    let mut merged: BTreeMap<i64, SkillRequirement> = BTreeMap::new();
    for requirement in requirements {
        if !merged.contains_key(&requirement.skill_id) {
            order.push(requirement.skill_id);
        }
        merged
            .entry(requirement.skill_id)
            .and_modify(|x| x.level = x.level.max(requirement.level))
            .or_insert_with(|| requirement.clone());
    }
    order
        .into_iter()
        .filter_map(|id| {
            let requirement = merged.remove(&id)?;
            let current = trained.get(&id).copied().unwrap_or(0);
            (current < requirement.level).then(|| {
                let have = skill_points_for_level(requirement.rank, current).unwrap_or(0);
                let need = skill_points_for_level(requirement.rank, requirement.level).unwrap_or(0);
                PlannedSkill {
                    skill_id: id,
                    name: requirement.name,
                    current_level: current,
                    target_level: requirement.level,
                    rank: requirement.rank,
                    missing_skill_points: need.saturating_sub(have),
                    already_queued: queued.contains(&id),
                }
            })
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RequirementState {
    Satisfied,
    Missing,
    Unknown,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadinessLine {
    pub label: String,
    pub state: RequirementState,
    pub detail: String,
}

#[must_use]
pub fn evaluate_skill_readiness(
    requirements: &[SkillRequirement],
    trained: &BTreeMap<i64, u8>,
) -> Vec<ReadinessLine> {
    requirements
        .iter()
        .map(|r| match trained.get(&r.skill_id) {
            Some(level) if *level >= r.level => ReadinessLine {
                label: r.name.clone(),
                state: RequirementState::Satisfied,
                detail: format!("level {level} / {}", r.level),
            },
            Some(level) => ReadinessLine {
                label: r.name.clone(),
                state: RequirementState::Missing,
                detail: format!("level {level} / {}", r.level),
            },
            None => ReadinessLine {
                label: r.name.clone(),
                state: RequirementState::Unknown,
                detail: format!("requires level {}", r.level),
            },
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum GoalTarget {
    Manual,
    WalletIsk(f64),
    SkillLevel { skill_id: i64, level: u8 },
    VisitSystem(i64),
    OreQuantity { type_id: i64, quantity: u64 },
    Mission(i64),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GoalStatus {
    Active,
    Completed,
    Archived,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Goal {
    pub id: i64,
    pub character_id: i64,
    pub title: String,
    pub description: String,
    pub priority: u8,
    pub target: GoalTarget,
    pub progress: f64,
    pub status: GoalStatus,
    pub notes: String,
}

#[must_use]
pub fn wallet_goal_progress(target: f64, observed: Option<f64>) -> Option<f64> {
    if target <= 0.0 {
        return None;
    }
    observed.map(|value| (value / target).clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn official_sp_boundaries() {
        assert_eq!(skill_points_for_level(1, 1), Some(250));
        assert_eq!(skill_points_for_level(1, 5), Some(256_000));
        assert_eq!(skill_points_for_level(3, 5), Some(768_000));
        assert_eq!(skill_points_for_level(1, 6), None);
    }
    #[test]
    fn plan_deduplicates_and_uses_highest_level() {
        let req = vec![
            SkillRequirement {
                skill_id: 1,
                name: "Mining".into(),
                level: 2,
                rank: 1,
            },
            SkillRequirement {
                skill_id: 1,
                name: "Mining".into(),
                level: 4,
                rank: 1,
            },
        ];
        let p = plan_skills(&req, &BTreeMap::new(), &BTreeSet::new());
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].target_level, 4);
        assert_eq!(p[0].missing_skill_points, 45_255);
    }
    #[test]
    fn readiness_does_not_infer_missing_character_data() {
        let r = SkillRequirement {
            skill_id: 1,
            name: "Mining".into(),
            level: 3,
            rank: 1,
        };
        assert_eq!(
            evaluate_skill_readiness(&[r], &BTreeMap::new())[0].state,
            RequirementState::Unknown
        );
    }
    #[test]
    fn briefing_is_bounded_and_unicode_safe() {
        let d = MissionDraft {
            name: "任務".into(),
            briefing: "å\nβ".into(),
            objectives: vec!["Dock".into()],
            required_items: vec![],
            destination_system_id: None,
        };
        assert_eq!(validate_draft(&d), Ok(()));
    }
    #[test]
    fn wallet_progress_is_bounded() {
        assert_eq!(wallet_goal_progress(10.0, Some(12.0)), Some(1.0));
        assert_eq!(wallet_goal_progress(0.0, Some(1.0)), None);
    }
}
