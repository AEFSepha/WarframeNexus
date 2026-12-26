//! Deterministic, read-only companion recommendations from a local profile.
//! No external model, guesses about ownership or automated game actions.
use crate::{
    farm::{Access, Constraints, Data, NodeRef},
    foundry::Job,
    profile::{GoalPlan, Plan},
};
use std::collections::{BTreeMap, BTreeSet};

pub const MAX_MISSING: usize = 3;
pub const MARKET_TTL: i64 = 60;
pub const TABLE_TTL: i64 = 24 * 60 * 60;
pub fn fresh(at: i64, now: i64, ttl: i64) -> bool {
    at > 0 && at <= now.saturating_add(60) && now.saturating_sub(at) < ttl
}

/// Aggregate duplicate leaf requirements only within this valid goal. For
/// reusable items mirror the planner's max rule; do not sum overlapping global
/// rows or incorporate a broken/paused/completed goal's requirements.
pub fn goal_missing(goal: &GoalPlan) -> Vec<(&str, u64)> {
    if !goal.goal.active || goal.goal.completed || !goal.issues.is_empty() {
        return vec![];
    }
    let mut quantities = BTreeMap::<&str, u64>::new();
    let mut order = Vec::new();
    for n in goal.needs.iter().filter(|n| n.leaf && n.missing > 0) {
        let id = n.id.as_str();
        if !quantities.contains_key(id) {
            order.push(id);
        }
        let q = quantities.entry(id).or_default();
        *q = if n.reused {
            (*q).max(n.missing)
        } else {
            q.saturating_add(n.missing)
        };
    }
    order.into_iter().map(|id| (id, quantities[id])).collect()
}

/// Priority is the first active, complete goal that actually needs a non-credit
/// item. Invalid or fully covered recipes never influence relic recommendations.
pub fn goal_needs(plan: &Plan) -> (BTreeSet<&str>, BTreeSet<&str>, Option<i64>) {
    let mut all = BTreeSet::new();
    let mut first = BTreeSet::new();
    let mut first_id = None;
    for g in active_goals(plan) {
        let ids = goal_missing(g)
            .into_iter()
            .filter(|(id, _)| *id != "nexus:credits")
            .map(|(id, _)| id)
            .collect::<BTreeSet<_>>();
        if first_id.is_none() && !ids.is_empty() {
            first_id = Some(g.goal.id);
            first = ids.clone();
        }
        all.extend(ids);
    }
    (first, all, first_id)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Evidence<'a> {
    /// A published mission row with exact catalogue node identity.
    Node { node: &'a NodeRef, access: Access },
    /// A catalogue region hint, not a node drop rate.
    Region { area: &'a str, access: Access },
    /// The item's own acquisition card may contain conditional sources.
    Details,
    /// No normal-mode chances are repurposed for this mode.
    SteelPath,
}

fn allowed(access: &Access, constraints: &Constraints) -> bool {
    *access == Access::Open || (*access == Access::Unknown && constraints.include_unknown)
}

/// Distinct, verified candidates in access order, not an estimated farming-speed ranking.
pub fn evidence_options<'a>(
    id: &str,
    farm: &'a Data,
    constraints: &Constraints,
    steel: bool,
) -> Vec<Evidence<'a>> {
    if steel {
        return vec![Evidence::SteelPath];
    }
    let mut nodes = Vec::new();
    for row in farm.exact.get(id).into_iter().flatten() {
        let node = &row.node;
        let Some(node_id) = &node.node_id else {
            continue;
        };
        if node.event || node.mode == "Conclave" || row.chance == Some(0.) {
            continue;
        }
        let region = node.access_region.as_ref().unwrap_or(&node.area);
        if constraints.regions.get(region) == Some(&Access::Locked) {
            continue;
        }
        let access = constraints.nodes.get(node_id).cloned().unwrap_or_default();
        if allowed(&access, constraints) {
            nodes.push((
                access != Access::Open,
                constraints
                    .preferred_mode
                    .as_ref()
                    .is_some_and(|mode| mode != &node.mode),
                node_id.as_str(),
                node,
                access,
            ));
        }
    }
    nodes.sort_by_key(|row| (row.0, row.1, row.2));
    let mut ids = BTreeSet::new();
    nodes.retain(|row| ids.insert(row.2));
    let mut options = nodes
        .into_iter()
        .take(3)
        .map(|(_, _, _, node, access)| Evidence::Node { node, access })
        .collect::<Vec<_>>();
    if options.is_empty() {
        let mut regions = farm
            .regional
            .get(id)
            .into_iter()
            .flatten()
            .filter_map(|area| {
                let access = constraints.regions.get(area).cloned().unwrap_or_default();
                allowed(&access, constraints).then_some((
                    access != Access::Open,
                    area.as_str(),
                    access,
                ))
            })
            .collect::<Vec<_>>();
        regions.sort_by_key(|row| (row.0, row.1));
        regions.dedup_by_key(|row| row.1);
        options.extend(
            regions
                .into_iter()
                .take(3)
                .map(|(_, area, access)| Evidence::Region { area, access }),
        );
    }
    if options.is_empty() {
        options.push(Evidence::Details);
    }
    options
}

pub fn evidence<'a>(
    id: &str,
    farm: &'a Data,
    constraints: &Constraints,
    steel: bool,
) -> Evidence<'a> {
    evidence_options(id, farm, constraints, steel)
        .into_iter()
        .next()
        .unwrap_or(Evidence::Details)
}

/// Route candidates scoped to one complete goal's missing leaf types.
/// No quantity, yield, farming-time or chance ranking is inferred here.
pub fn goal_routes(
    goal: &GoalPlan,
    data: &Data,
    constraints: &Constraints,
    steel: bool,
) -> Option<crate::farm::Suggestions> {
    if steel || !goal.issues.is_empty() || !goal.goal.active || goal.goal.completed {
        return None;
    }
    // The farm engine scores coverage by distinct IDs. The value 1 is a type
    // marker, not a projected quantity or a total for a reusable ingredient.
    let types = goal
        .needs
        .iter()
        .filter(|n| n.leaf && n.missing > 0 && n.id != "nexus:credits")
        .map(|n| (n.id.clone(), 1))
        .collect();
    Some(crate::farm::suggest(data, &types, constraints))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Missing<'a> {
    pub id: &'a str,
    /// Exact requirement for the displayed highest-priority valid goal.
    pub quantity: u64,
    pub goal_id: i64,
    pub evidence: Evidence<'a>,
}

pub fn active_goals(plan: &Plan) -> Vec<&GoalPlan> {
    let mut goals = plan
        .goals
        .iter()
        .filter(|g| g.goal.active && !g.goal.completed)
        .collect::<Vec<_>>();
    goals.sort_by_key(|g| (g.goal.priority, g.goal.id));
    goals
}

pub fn ready_jobs(jobs: &[Job], now: i64) -> Vec<&Job> {
    let mut ready = jobs.iter().filter(|j| j.ready(now)).collect::<Vec<_>>();
    ready.sort_by(|a, b| (a.ends_at, &a.id).cmp(&(b.ends_at, &b.id)));
    ready
}

pub fn missing<'a>(
    plan: &'a Plan,
    farm: &'a Data,
    constraints: &Constraints,
    steel: bool,
) -> Vec<Missing<'a>> {
    let mut seen = BTreeSet::new();
    let mut result = Vec::new();
    'goals: for goal in active_goals(plan) {
        // A failed recipe expansion has no trustworthy partial dependency chain.
        if !goal.issues.is_empty() {
            continue;
        }
        for (id, quantity) in goal_missing(goal) {
            if id == "nexus:credits" || quantity == 0 || !seen.insert(id) {
                continue;
            }
            result.push(Missing {
                id,
                quantity,
                goal_id: goal.goal.id,
                evidence: evidence(id, farm, constraints, steel),
            });
            if result.len() >= MAX_MISSING {
                break 'goals;
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        farm::RewardRow,
        profile::{Goal, Need},
    };
    use std::collections::BTreeMap;

    fn row(id: Option<&str>, event: bool, chance: f64) -> RewardRow {
        RewardRow {
            node: NodeRef {
                area: "Mars".into(),
                node: id.unwrap_or("old").into(),
                mode: "Defense".into(),
                event,
                node_id: id.map(str::to_owned),
                access_region: None,
            },
            rotation: Some("A".into()),
            raw_reward: "item".into(),
            ordinal: 0,
            quantity: None,
            chance: Some(chance),
            complete_table: true,
        }
    }
    fn goal(id: i64, priority: i64, issues: bool, needs: &[&str]) -> GoalPlan {
        GoalPlan {
            goal: Goal {
                id,
                item_id: format!("goal-{id}"),
                quantity: 1,
                priority,
                active: true,
                completed: false,
            },
            needs: needs
                .iter()
                .map(|id| Need {
                    id: (*id).into(),
                    requested: 2,
                    reserved: 0,
                    projected: 0,
                    missing: 2,
                    depth: 1,
                    leaf: true,
                    reused: false,
                })
                .collect(),
            issues: if issues { vec!["cycle".into()] } else { vec![] },
            craft_seconds: 0,
        }
    }
    #[test]
    fn exact_sources_respect_access_and_skip_unmapped_events_and_zero_chance() {
        let farm = Data {
            exact: BTreeMap::from([(
                "item".into(),
                vec![
                    row(None, false, 40.),
                    row(Some("event"), true, 30.),
                    row(Some("zero"), false, 0.),
                    row(Some("unknown"), false, 10.),
                    row(Some("open"), false, 1.),
                    row(Some("open"), false, 2.),
                    row(Some("locked"), false, 99.),
                ],
            )]),
            regional: BTreeMap::from([("item".into(), vec!["Venus".into()])]),
            ..Default::default()
        };
        let mut constraints = Constraints {
            include_unknown: true,
            nodes: BTreeMap::from([
                ("open".into(), Access::Open),
                ("locked".into(), Access::Locked),
            ]),
            ..Default::default()
        };
        assert!(
            matches!(evidence("item", &farm, &constraints, false), Evidence::Node { node, access: Access::Open } if node.node_id.as_deref() == Some("open"))
        );
        let options = evidence_options("item", &farm, &constraints, false);
        assert_eq!(options.len(), 2);
        assert!(
            matches!(&options[1], Evidence::Node { node, access: Access::Unknown } if node.node_id.as_deref() == Some("unknown"))
        );
        constraints.regions.insert("Mars".into(), Access::Locked);
        assert!(matches!(
            evidence("item", &farm, &constraints, false),
            Evidence::Region {
                area: "Venus",
                access: Access::Unknown
            }
        ));
        constraints.include_unknown = false;
        assert_eq!(
            evidence("item", &farm, &constraints, false),
            Evidence::Details
        );
        assert_eq!(
            evidence("item", &farm, &constraints, true),
            Evidence::SteelPath
        );
    }
    #[test]
    fn goal_routes_excludes_other_goal_types_and_incomplete_or_steel() {
        let goal = goal(1, 0, false, &["ore", "ore", "part", "nexus:credits"]);
        let data = Data {
            exact: BTreeMap::from([
                (
                    "ore".into(),
                    vec![row(Some("one"), false, 1.), row(Some("two"), false, 90.)],
                ),
                ("part".into(), vec![row(Some("one"), false, 1.)]),
                ("unrelated".into(), vec![row(Some("two"), false, 10.)]),
            ]),
            ..Default::default()
        };
        let constraints = Constraints {
            include_unknown: true,
            ..Default::default()
        };
        let suggestions = goal_routes(&goal, &data, &constraints, false).unwrap();
        assert_eq!(
            suggestions.routes[0].covered,
            BTreeSet::from(["ore".into(), "part".into()])
        );
        assert!(suggestions.routes.len() <= 3);
        assert!(
            suggestions
                .routes
                .iter()
                .all(|route| !route.covered.contains("unrelated")
                    && !route.covered.contains("nexus:credits"))
        );
        assert!(goal_routes(&goal, &data, &constraints, true).is_none());
        let mut incomplete = goal;
        incomplete.issues.push("unverified".into());
        assert!(goal_routes(&incomplete, &data, &constraints, false).is_none());
    }
    #[test]
    fn missing_are_priority_ordered_unique_and_use_goal_total() {
        let mut completed = goal(4, -10, false, &["ignored"]);
        completed.goal.completed = true;
        let plan = Plan {
            goals: vec![
                goal(2, 1, false, &["ore", "part", "other", "fourth"]),
                goal(1, 0, false, &["ore", "nexus:credits"]),
                goal(3, -1, true, &["broken"]),
                completed,
            ],
            missing: BTreeMap::from([
                ("ore".into(), 5),
                ("part".into(), 2),
                ("other".into(), 2),
                ("fourth".into(), 2),
                ("broken".into(), 2),
                ("ignored".into(), 2),
                ("nexus:credits".into(), 2),
            ]),
            ..Default::default()
        };
        let farm = Data::default();
        let hints = missing(&plan, &farm, &Constraints::default(), false);
        assert_eq!(
            hints
                .iter()
                .map(|h| (h.id, h.quantity, h.goal_id))
                .collect::<Vec<_>>(),
            vec![("ore", 2, 1), ("part", 2, 2), ("other", 2, 2)]
        );
    }
    #[test]
    fn useful_goal_ids_and_each_quantity_exclude_broken_goals() {
        let mut valid = goal(
            2,
            1,
            false,
            &["part", "part", "reuse", "reuse", "nexus:credits"],
        );
        valid.needs[2].reused = true;
        valid.needs[3].reused = true;
        assert_eq!(
            goal_missing(&valid),
            vec![("part", 4), ("reuse", 2), ("nexus:credits", 2)]
        );
        let plan = Plan {
            goals: vec![goal(1, -1, true, &["broken"]), valid],
            ..Default::default()
        };
        let (first, all, id) = goal_needs(&plan);
        assert_eq!(id, Some(2));
        assert_eq!(first, BTreeSet::from(["part", "reuse"]));
        assert_eq!(all, first);
        assert!(!fresh(100, 160, MARKET_TTL));
        assert!(fresh(101, 160, MARKET_TTL));
        assert!(!fresh(400, 160, MARKET_TTL));
    }
    #[test]
    fn foundry_ready_only_running_and_sorted_by_expiry() {
        let job = |id: &str, state: &str, end: i64| Job {
            id: id.into(),
            item_id: id.into(),
            name: id.into(),
            output: 1,
            seconds: 1,
            manual_duration: false,
            materials: vec![],
            state: state.into(),
            started_at: Some(end - 1),
            ends_at: Some(end),
            finished_at: None,
        };
        let jobs = [
            job("later", "running", 15),
            job("ready", "running", 10),
            job("completed", "completed", 5),
            job("earlier", "running", 8),
        ];
        assert_eq!(
            ready_jobs(&jobs, 10)
                .iter()
                .map(|j| j.id.as_str())
                .collect::<Vec<_>>(),
            vec!["earlier", "ready"]
        );
    }
}
