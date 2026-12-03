//! Deterministic, offline navigation and relative-risk analysis.
//! Scores are comparative indicators, never probabilities of loss.

use serde::{Deserialize, Serialize};
use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet, BinaryHeap, HashMap, VecDeque},
};

pub type SystemId = i64;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct System {
    pub id: SystemId,
    pub name: String,
    pub constellation_id: i64,
    pub region_id: i64,
    pub security: f64,
    pub npc_stations: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SecurityClass {
    High,
    Low,
    Null,
}

impl SecurityClass {
    #[must_use]
    pub fn classify(raw: f64) -> Self {
        if raw >= 0.45 {
            Self::High
        } else if raw > 0.0 {
            Self::Low
        } else {
            Self::Null
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Connection {
    pub from: SystemId,
    pub to: SystemId,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Error {
    #[error("connection references unknown system {0}")]
    UnknownSystem(SystemId),
    #[error("origin or destination is not in the installed universe database")]
    MissingEndpoint,
    #[error("no route satisfies the selected constraints")]
    Unreachable,
    #[error("maximum jump count must be greater than zero")]
    InvalidMaximum,
}

#[derive(Debug, Clone)]
pub struct Graph {
    systems: BTreeMap<SystemId, System>,
    edges: BTreeMap<SystemId, Vec<SystemId>>,
}

impl Graph {
    pub fn new(
        systems: impl IntoIterator<Item = System>,
        connections: impl IntoIterator<Item = Connection>,
    ) -> Result<Self, Error> {
        let systems: BTreeMap<_, _> = systems.into_iter().map(|s| (s.id, s)).collect();
        let mut edges: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for edge in connections {
            if !systems.contains_key(&edge.from) {
                return Err(Error::UnknownSystem(edge.from));
            }
            if !systems.contains_key(&edge.to) {
                return Err(Error::UnknownSystem(edge.to));
            }
            if edge.from != edge.to {
                edges.entry(edge.from).or_default().push(edge.to);
                edges.entry(edge.to).or_default().push(edge.from);
            }
        }
        for adjacent in edges.values_mut() {
            adjacent.sort_unstable();
            adjacent.dedup();
        }
        Ok(Self { systems, edges })
    }
    #[must_use]
    pub fn system(&self, id: SystemId) -> Option<&System> {
        self.systems.get(&id)
    }
    #[must_use]
    pub fn len(&self) -> usize {
        self.systems.len()
    }
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.systems.is_empty()
    }
    pub fn route(
        &self,
        origin: SystemId,
        destination: SystemId,
        constraints: &Constraints,
        strategy: Strategy,
        intel: &HashMap<SystemId, Observation>,
        weights: RiskWeights,
    ) -> Result<Route, Error> {
        if constraints.maximum_jumps == 0 {
            return Err(Error::InvalidMaximum);
        }
        if !self.systems.contains_key(&origin) || !self.systems.contains_key(&destination) {
            return Err(Error::MissingEndpoint);
        }
        let mut stops = vec![origin];
        stops.extend(constraints.required_stops.iter().copied());
        stops.push(destination);
        let mut ids = Vec::new();
        for pair in stops.windows(2) {
            let used = ids.len().saturating_sub(1);
            let remaining = usize::from(constraints.maximum_jumps).saturating_sub(used);
            if remaining == 0 && pair[0] != pair[1] {
                return Err(Error::Unreachable);
            }
            let mut segment_constraints = constraints.clone();
            segment_constraints.maximum_jumps = u16::try_from(remaining).unwrap_or(u16::MAX);
            let segment = self.segment(
                pair[0],
                pair[1],
                &segment_constraints,
                strategy,
                intel,
                weights,
            )?;
            if ids.is_empty() {
                ids.extend(segment);
            } else {
                ids.extend(segment.into_iter().skip(1));
            }
        }
        if ids.len().saturating_sub(1) > usize::from(constraints.maximum_jumps) {
            return Err(Error::Unreachable);
        }
        Ok(self.summarize(ids, intel, weights))
    }
    fn segment(
        &self,
        origin: SystemId,
        destination: SystemId,
        c: &Constraints,
        strategy: Strategy,
        intel: &HashMap<SystemId, Observation>,
        weights: RiskWeights,
    ) -> Result<Vec<SystemId>, Error> {
        #[derive(Copy, Clone)]
        struct State {
            cost: f64,
            id: SystemId,
            jumps: u16,
        }
        impl Eq for State {}
        impl PartialEq for State {
            fn eq(&self, o: &Self) -> bool {
                self.id == o.id
                    && self.jumps == o.jumps
                    && self.cost.total_cmp(&o.cost) == Ordering::Equal
            }
        }
        impl Ord for State {
            fn cmp(&self, o: &Self) -> Ordering {
                o.cost
                    .total_cmp(&self.cost)
                    .then_with(|| o.jumps.cmp(&self.jumps))
                    .then_with(|| o.id.cmp(&self.id))
            }
        }
        impl PartialOrd for State {
            fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
                Some(self.cmp(o))
            }
        }
        let mut heap = BinaryHeap::from([State {
            cost: 0.,
            id: origin,
            jumps: 0,
        }]);
        let mut distance = HashMap::from([((origin, 0_u16), 0.)]);
        let mut previous = HashMap::new();
        let mut destination_state = None;
        while let Some(State { cost, id, jumps }) = heap.pop() {
            if id == destination {
                destination_state = Some((id, jumps));
                break;
            }
            if cost > *distance.get(&(id, jumps)).unwrap_or(&f64::INFINITY) {
                continue;
            }
            if jumps >= c.maximum_jumps {
                continue;
            }
            for &next in self.edges.get(&id).map(Vec::as_slice).unwrap_or_default() {
                let Some(system) = self.system(next) else {
                    continue;
                };
                if !c.allows(system, origin, destination) {
                    continue;
                }
                let step = match strategy {
                    Strategy::Shortest => 1.,
                    Strategy::SecurityPreferred => {
                        1. + security_penalty(system.security) * weights.security
                    }
                    Strategy::ActivityAware => 1. + risk(system, intel.get(&next), weights).total,
                };
                let candidate = cost + step;
                let next_state = (next, jumps + 1);
                let old = *distance.get(&next_state).unwrap_or(&f64::INFINITY);
                if candidate < old
                    || (candidate.total_cmp(&old) == Ordering::Equal
                        && (id, jumps)
                            < *previous.get(&next_state).unwrap_or(&(i64::MAX, u16::MAX)))
                {
                    distance.insert(next_state, candidate);
                    previous.insert(next_state, (id, jumps));
                    heap.push(State {
                        cost: candidate,
                        id: next,
                        jumps: jumps + 1,
                    });
                }
            }
        }
        let mut state = destination_state.ok_or(Error::Unreachable)?;
        let mut path = vec![state.0];
        while state != (origin, 0) {
            state = *previous.get(&state).ok_or(Error::Unreachable)?;
            path.push(state.0);
        }
        path.reverse();
        Ok(path)
    }
    fn summarize(
        &self,
        ids: Vec<SystemId>,
        intel: &HashMap<SystemId, Observation>,
        weights: RiskWeights,
    ) -> Route {
        let mut distribution = SecurityDistribution::default();
        let mut score = 0.;
        let mut missing = 0;
        let mut lowest = 1.;
        for id in &ids {
            let s = &self.systems[id];
            lowest = f64::min(lowest, s.security);
            match SecurityClass::classify(s.security) {
                SecurityClass::High => distribution.high += 1,
                SecurityClass::Low => distribution.low += 1,
                SecurityClass::Null => distribution.null += 1,
            };
            let r = risk(s, intel.get(id), weights);
            score += r.total;
            missing += u32::from(r.missing);
        }
        Route {
            jumps: ids.len().saturating_sub(1),
            systems: ids,
            lowest_security: lowest,
            security: distribution,
            relative_risk: score,
            missing_intelligence: missing,
        }
    }
    #[must_use]
    pub fn nearby(
        &self,
        origin: SystemId,
        maximum: u16,
        constraints: &Constraints,
    ) -> Vec<NearbySystem> {
        let mut result = Vec::new();
        let mut seen = BTreeSet::from([origin]);
        let mut q = VecDeque::from([(origin, 0u16)]);
        while let Some((id, d)) = q.pop_front() {
            if d >= maximum {
                continue;
            }
            for &next in self.edges.get(&id).map(Vec::as_slice).unwrap_or_default() {
                if seen.insert(next) {
                    if let Some(s) = self.system(next) {
                        if constraints.allows(s, origin, next) {
                            result.push(NearbySystem {
                                system: s.clone(),
                                jumps: d + 1,
                            });
                            q.push_back((next, d + 1));
                        }
                    }
                }
            }
        }
        result.sort_by(|a, b| {
            a.jumps
                .cmp(&b.jumps)
                .then_with(|| a.system.name.cmp(&b.system.name))
        });
        result
    }
    pub fn plan_stops(
        &self,
        origin: SystemId,
        stops: &[SystemId],
        return_to: Option<SystemId>,
        constraints: &Constraints,
        intel: &HashMap<SystemId, Observation>,
        weights: RiskWeights,
    ) -> LogisticsPlan {
        if stops.len() <= 8 {
            self.exact_stops(origin, stops, return_to, constraints, intel, weights)
        } else {
            self.greedy_stops(origin, stops, return_to, constraints, intel, weights)
        }
    }
    fn exact_stops(
        &self,
        origin: SystemId,
        stops: &[SystemId],
        ret: Option<SystemId>,
        c: &Constraints,
        intel: &HashMap<SystemId, Observation>,
        w: RiskWeights,
    ) -> LogisticsPlan {
        fn permutations(values: &mut [SystemId], start: usize, out: &mut Vec<Vec<SystemId>>) {
            if start == values.len() {
                out.push(values.to_vec());
            } else {
                for i in start..values.len() {
                    values.swap(start, i);
                    permutations(values, start + 1, out);
                    values.swap(start, i);
                }
            }
        }
        let mut p = Vec::new();
        let mut values = stops.to_vec();
        permutations(&mut values, 0, &mut p);
        let mut best: Option<LogisticsPlan> = None;
        for order in p {
            let plan = self.fixed_stops(origin, &order, ret, c, intel, w);
            if plan.unreachable.is_empty()
                && best.as_ref().is_none_or(|b| {
                    plan.jumps < b.jumps || (plan.jumps == b.jumps && plan.order < b.order)
                })
            {
                best = Some(plan)
            }
        }
        best.unwrap_or_else(|| self.fixed_stops(origin, stops, ret, c, intel, w))
    }
    fn greedy_stops(
        &self,
        origin: SystemId,
        stops: &[SystemId],
        ret: Option<SystemId>,
        c: &Constraints,
        intel: &HashMap<SystemId, Observation>,
        w: RiskWeights,
    ) -> LogisticsPlan {
        let mut remaining: BTreeSet<_> = stops.iter().copied().collect();
        let mut order = Vec::new();
        let mut at = origin;
        while !remaining.is_empty() {
            let next = remaining
                .iter()
                .filter_map(|id| {
                    self.route(at, *id, c, Strategy::Shortest, intel, w)
                        .ok()
                        .map(|r| (r.jumps, *id))
                })
                .min();
            let Some((_, id)) = next else { break };
            remaining.remove(&id);
            order.push(id);
            at = id;
        }
        let mut p = self.fixed_stops(origin, &order, ret, c, intel, w);
        p.optimal = false;
        p.unreachable.extend(remaining);
        p
    }
    fn fixed_stops(
        &self,
        origin: SystemId,
        order: &[SystemId],
        ret: Option<SystemId>,
        c: &Constraints,
        intel: &HashMap<SystemId, Observation>,
        w: RiskWeights,
    ) -> LogisticsPlan {
        let mut at = origin;
        let mut jumps = 0;
        let mut unreachable = Vec::new();
        for id in order.iter().copied().chain(ret) {
            match self.route(at, id, c, Strategy::Shortest, intel, w) {
                Ok(r) => {
                    jumps += r.jumps;
                    at = id
                }
                Err(_) => unreachable.push(id),
            }
        }
        LogisticsPlan {
            order: order.to_vec(),
            jumps,
            unreachable,
            optimal: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Strategy {
    Shortest,
    SecurityPreferred,
    ActivityAware,
}
#[derive(Debug, Clone)]
pub struct Constraints {
    pub highsec_only: bool,
    pub avoided_systems: BTreeSet<SystemId>,
    pub avoided_regions: BTreeSet<i64>,
    pub required_stops: Vec<SystemId>,
    pub maximum_jumps: u16,
}
impl Default for Constraints {
    fn default() -> Self {
        Self {
            highsec_only: false,
            avoided_systems: BTreeSet::new(),
            avoided_regions: BTreeSet::new(),
            required_stops: vec![],
            maximum_jumps: 255,
        }
    }
}
impl Constraints {
    fn allows(&self, s: &System, origin: SystemId, destination: SystemId) -> bool {
        (s.id == origin
            || s.id == destination
            || (!self.avoided_systems.contains(&s.id)
                && !self.avoided_regions.contains(&s.region_id)))
            && (!self.highsec_only || SecurityClass::classify(s.security) == SecurityClass::High)
    }
}
#[derive(Debug, Clone, Copy, Default)]
pub struct Observation {
    pub ship_kills: u32,
    pub pod_kills: u32,
    pub npc_kills: u32,
    pub jumps: u32,
    pub age_seconds: u64,
}
#[derive(Debug, Clone, Copy)]
pub struct RiskWeights {
    pub security: f64,
    pub ship_kills: f64,
    pub pod_kills: f64,
    pub low_traffic: f64,
    pub stale: f64,
    pub missing: f64,
}
impl Default for RiskWeights {
    fn default() -> Self {
        Self {
            security: 2.,
            ship_kills: 0.35,
            pod_kills: 0.8,
            low_traffic: 0.2,
            stale: 0.5,
            missing: 1.,
        }
    }
}
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct RiskComponents {
    pub security: f64,
    pub ship_kills: f64,
    pub pod_kills: f64,
    pub low_traffic: f64,
    pub stale: f64,
    pub missing: bool,
    pub total: f64,
}
#[must_use]
pub fn risk(system: &System, observation: Option<&Observation>, w: RiskWeights) -> RiskComponents {
    let security = security_penalty(system.security) * w.security;
    let Some(o) = observation else {
        return RiskComponents {
            security,
            missing: true,
            total: security + w.missing,
            ..Default::default()
        };
    };
    let ships = (1. + f64::from(o.ship_kills)).ln() * w.ship_kills;
    let pods = (1. + f64::from(o.pod_kills)).ln() * w.pod_kills;
    let traffic = (50. / f64::from(o.jumps.max(50))) * w.low_traffic;
    let stale = if o.age_seconds > 7200 { w.stale } else { 0. };
    RiskComponents {
        security,
        ship_kills: ships,
        pod_kills: pods,
        low_traffic: traffic,
        stale,
        missing: false,
        total: security + ships + pods + traffic + stale,
    }
}
fn security_penalty(security: f64) -> f64 {
    (0.45 - security).max(0.)
}
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecurityDistribution {
    pub high: u32,
    pub low: u32,
    pub null: u32,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Route {
    pub systems: Vec<SystemId>,
    pub jumps: usize,
    pub security: SecurityDistribution,
    pub lowest_security: f64,
    pub relative_risk: f64,
    pub missing_intelligence: u32,
}
#[derive(Debug, Clone, PartialEq)]
pub struct NearbySystem {
    pub system: System,
    pub jumps: u16,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogisticsPlan {
    pub order: Vec<SystemId>,
    pub jumps: usize,
    pub unreachable: Vec<SystemId>,
    pub optimal: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    fn graph() -> Graph {
        Graph::new(
            (1..=6).map(|id| System {
                id,
                name: format!("S{id}"),
                constellation_id: 1,
                region_id: if id == 6 { 2 } else { 1 },
                security: if id == 3 { 0.2 } else { 0.9 },
                npc_stations: 0,
            }),
            [
                Connection { from: 1, to: 2 },
                Connection { from: 2, to: 4 },
                Connection { from: 1, to: 3 },
                Connection { from: 3, to: 4 },
                Connection { from: 4, to: 5 },
                Connection { from: 2, to: 6 },
            ],
        )
        .unwrap()
    }
    #[test]
    fn rejects_invalid_connection() {
        assert_eq!(
            Graph::new(
                [System {
                    id: 1,
                    name: "a".into(),
                    constellation_id: 1,
                    region_id: 1,
                    security: 1.,
                    npc_stations: 0
                }],
                [Connection { from: 1, to: 2 }]
            )
            .unwrap_err(),
            Error::UnknownSystem(2)
        );
    }
    #[test]
    fn shortest_is_deterministic() {
        let r = graph()
            .route(
                1,
                4,
                &Constraints::default(),
                Strategy::Shortest,
                &HashMap::new(),
                RiskWeights::default(),
            )
            .unwrap();
        assert_eq!(r.systems, vec![1, 2, 4]);
    }
    #[test]
    fn highsec_avoids_lowsec() {
        let c = Constraints {
            highsec_only: true,
            ..Default::default()
        };
        assert_eq!(
            graph()
                .route(
                    1,
                    4,
                    &c,
                    Strategy::Shortest,
                    &HashMap::new(),
                    RiskWeights::default()
                )
                .unwrap()
                .systems,
            vec![1, 2, 4]
        );
    }
    #[test]
    fn security_class_uses_gameplay_rounding_boundary() {
        assert_eq!(SecurityClass::classify(0.449_999), SecurityClass::Low);
        assert_eq!(SecurityClass::classify(0.45), SecurityClass::High);
        assert_eq!(
            SecurityClass::classify(f64::from_bits(1)),
            SecurityClass::Low
        );
        assert_eq!(SecurityClass::classify(0.0), SecurityClass::Null);
    }
    #[test]
    fn avoidance_and_jump_limit_are_hard() {
        let mut c = Constraints {
            maximum_jumps: 1,
            ..Default::default()
        };
        assert_eq!(
            graph()
                .route(
                    1,
                    4,
                    &c,
                    Strategy::Shortest,
                    &HashMap::new(),
                    RiskWeights::default()
                )
                .unwrap_err(),
            Error::Unreachable
        );
        c.maximum_jumps = 5;
        c.avoided_systems.insert(2);
        assert_eq!(
            graph()
                .route(
                    1,
                    4,
                    &c,
                    Strategy::Shortest,
                    &HashMap::new(),
                    RiskWeights::default()
                )
                .unwrap()
                .systems,
            vec![1, 3, 4]
        );
    }
    #[test]
    fn nearby_uses_jump_distance() {
        let n = graph().nearby(1, 2, &Constraints::default());
        assert!(n.iter().any(|x| x.system.id == 4 && x.jumps == 2));
    }
    #[test]
    fn missing_and_stale_are_explicit() {
        let graph = graph();
        let s = graph.system(1).unwrap();
        assert!(risk(s, None, RiskWeights::default()).missing);
        assert!(
            risk(
                s,
                Some(&Observation {
                    age_seconds: 9000,
                    ..Default::default()
                }),
                RiskWeights::default()
            )
            .stale
                > 0.
        );
    }
    #[test]
    fn weights_change_route() {
        let mut intel = HashMap::new();
        intel.insert(
            2,
            Observation {
                ship_kills: 100,
                ..Default::default()
            },
        );
        intel.insert(3, Observation::default());
        intel.insert(4, Observation::default());
        intel.insert(1, Observation::default());
        let r = graph()
            .route(
                1,
                4,
                &Constraints::default(),
                Strategy::ActivityAware,
                &intel,
                RiskWeights::default(),
            )
            .unwrap();
        assert_eq!(r.systems, vec![1, 3, 4]);
    }
    #[test]
    fn weighted_route_finds_best_path_within_hard_jump_limit() {
        let systems = (1..=5).map(|id| System {
            id,
            name: id.to_string(),
            constellation_id: 1,
            region_id: 1,
            security: 0.9,
            npc_stations: 0,
        });
        let graph = Graph::new(
            systems,
            [
                Connection { from: 1, to: 2 },
                Connection { from: 2, to: 5 },
                Connection { from: 1, to: 3 },
                Connection { from: 3, to: 4 },
                Connection { from: 4, to: 5 },
            ],
        )
        .unwrap();
        let mut intel = HashMap::new();
        intel.insert(
            2,
            Observation {
                ship_kills: 100,
                ..Default::default()
            },
        );
        for id in [1, 3, 4, 5] {
            intel.insert(id, Observation::default());
        }
        let route = graph
            .route(
                1,
                5,
                &Constraints {
                    maximum_jumps: 2,
                    ..Default::default()
                },
                Strategy::ActivityAware,
                &intel,
                RiskWeights::default(),
            )
            .unwrap();
        assert_eq!(route.systems, vec![1, 2, 5]);
    }
    #[test]
    fn exact_multistop_finds_short_order() {
        let p = graph().plan_stops(
            1,
            &[5, 2],
            None,
            &Constraints::default(),
            &HashMap::new(),
            RiskWeights::default(),
        );
        assert!(p.optimal);
        assert_eq!(p.order, vec![2, 5]);
        assert_eq!(p.jumps, 3);
    }
}
