//! Deterministic, read-only companion recommendations from a local profile.
//! No external model, guesses about ownership or automated game actions.
use crate::{
    farm::{Access, Constraints, Data, NodeRef},
    foundry::Job,
    profile::{GoalPlan, Plan},
};
use std::collections::BTreeSet;

pub const MAX_MISSING: usize = 3;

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

pub fn evidence<'a>(
    id: &str,
    farm: &'a Data,
    constraints: &Constraints,
    steel: bool,
) -> Evidence<'a> {
    if steel {
        return Evidence::SteelPath;
    }
    let mut best = None;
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
        if allowed(&access, constraints)
            && best.as_ref().is_none_or(|(old, _): &(&NodeRef, Access)| {
                let previous = constraints.nodes.get(old.node_id.as_deref().unwrap_or(""));
                (access != Access::Open, node_id)
                    < (
                        previous != Some(&Access::Open),
                        old.node_id.as_ref().expect("verified node id"),
                    )
            })
        {
            best = Some((node, access));
        }
    }
    if let Some((node, access)) = best {
        return Evidence::Node { node, access };
    }
    let mut region = None;
    for area in farm.regional.get(id).into_iter().flatten() {
        let access = constraints.regions.get(area).cloned().unwrap_or_default();
        if allowed(&access, constraints)
            && region
                .as_ref()
                .is_none_or(|(old, previous): &(&str, Access)| {
                    (access != Access::Open, area.as_str()) < (*previous != Access::Open, *old)
                })
        {
            region = Some((area.as_str(), access));
        }
    }
    if let Some((area, access)) = region {
        return Evidence::Region { area, access };
    }
    Evidence::Details
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Missing<'a> {
    pub id: &'a str,
    /// Total across the computed active plan; do not sum overlapping goal rows.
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
        for need in &goal.needs {
            if !need.leaf || need.missing == 0 || need.id == "nexus:credits" {
                continue;
            }
            let quantity = plan.missing.get(&need.id).copied().unwrap_or(0);
            if quantity == 0 || !seen.insert(need.id.as_str()) {
                continue;
            }
            result.push(Missing {
                id: &need.id,
                quantity,
                goal_id: goal.goal.id,
                evidence: evidence(&need.id, farm, constraints, steel),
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
                ],
            )]),
            regional: BTreeMap::from([("item".into(), vec!["Venus".into()])]),
            ..Default::default()
        };
        let mut constraints = Constraints {
            include_unknown: true,
            nodes: BTreeMap::from([("open".into(), Access::Open)]),
            ..Default::default()
        };
        assert!(
            matches!(evidence("item", &farm, &constraints, false), Evidence::Node { node, access: Access::Open } if node.node_id.as_deref() == Some("open"))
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
    fn missing_are_priority_ordered_unique_and_use_plan_total() {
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
            vec![("ore", 5, 1), ("part", 2, 2), ("other", 2, 2)]
        );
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
