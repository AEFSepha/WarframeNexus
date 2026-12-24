//! Read-only farm suggestions. A source covers a missing *type*, never promises its yield.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub const CACHE_KEY: &str = "farm-index-v1";
pub const MAX_STOPS: usize = 5;
pub const MAX_CANDIDATES: usize = 100;

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct NodeRef {
    pub area: String,
    pub node: String,
    pub mode: String,
    pub event: bool,
    #[serde(default)]
    pub node_id: Option<String>,
    #[serde(default)]
    pub access_region: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RewardRow {
    pub node: NodeRef,
    pub rotation: Option<String>,
    pub raw_reward: String,
    pub ordinal: usize,
    pub quantity: Option<u64>,
    pub chance: Option<f64>,
    /// A completeness check is necessary, but not proof of single-roll semantics.
    pub complete_table: bool,
}
pub type Index = BTreeMap<String, Vec<RewardRow>>;

/// Exact case/space normalization only; do not strip other qualifiers or variants.
pub fn key(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}
/// Numeric reward prefix is part of the published reward amount. Malformed or
/// overflowing prefixes stay unresolved. Absence of a numeric prefix leaves
/// quantity unknown rather than assuming an enemy/container yields one unit.
pub fn reward_name(s: &str) -> Option<(String, Option<u64>)> {
    let s = s.trim();
    if s.is_empty() || s.len() > 1024 {
        return None;
    }
    if let Some((head, tail)) = s.split_once(' ')
        && head.as_bytes().first().is_some_and(u8::is_ascii_digit)
    {
        let digits = head.trim_end_matches(['x', 'X']);
        let normalized = digits.replace(',', "");
        let qty = normalized.parse::<u64>().ok()?;
        if digits.is_empty() || qty == 0 || qty > 1_000_000_000 || tail.trim().is_empty() {
            return None;
        }
        return Some((key(tail), Some(qty)));
    }
    Some((key(s), None))
}
fn chance(v: &Value) -> Option<f64> {
    v.as_f64()
        .filter(|n| n.is_finite() && (0.0..=100.0).contains(n))
}

/// Preserve row ordinals and raw names. Do not combine probabilities across
/// rotations, sources, or even reward rows: table sum alone does not establish
/// the number of rolls. Known multi-roll/incomplete tables are visibly marked.
pub fn parse(raw: &Value) -> Option<Index> {
    let missions = raw.get("missionRewards")?.as_object()?;
    let mut index = Index::new();
    for (area, nodes) in missions {
        for (name, data) in nodes.as_object()? {
            let node = NodeRef {
                area: area.clone(),
                node: name.clone(),
                mode: data["gameMode"].as_str().unwrap_or("").into(),
                event: data["isEvent"].as_bool().unwrap_or(true),
                node_id: None,
                access_region: None,
            };
            if node.mode.is_empty() {
                continue;
            }
            let groups: Vec<(Option<String>, &Vec<Value>)> = match &data["rewards"] {
                Value::Array(rows) => vec![(None, rows)],
                Value::Object(rotations) => rotations
                    .iter()
                    .filter_map(|(r, v)| Some((Some(r.clone()), v.as_array()?)))
                    .collect(),
                _ => continue,
            };
            for (rotation, rows) in groups {
                let complete = !rows.is_empty()
                    && rows.iter().all(|r| chance(&r["chance"]).is_some())
                    && (rows
                        .iter()
                        .filter_map(|r| chance(&r["chance"]))
                        .sum::<f64>()
                        - 100.)
                        .abs()
                        <= 0.005 * rows.len() as f64 + 1e-6;
                for (ordinal, r) in rows.iter().enumerate() {
                    let Some(raw_reward) = r["itemName"].as_str() else {
                        continue;
                    };
                    let Some((reward, quantity)) = reward_name(raw_reward) else {
                        continue;
                    };
                    if reward == "region resource" {
                        continue;
                    }
                    index.entry(reward).or_default().push(RewardRow {
                        node: node.clone(),
                        rotation: rotation.clone(),
                        raw_reward: raw_reward.into(),
                        ordinal,
                        quantity,
                        chance: chance(&r["chance"]),
                        complete_table: complete,
                    });
                }
            }
        }
    }
    (!index.is_empty()).then_some(index)
}

/// Only an exact region-only list is suitable for grouping. All conditional or
/// historic guidance remains an individual acquisition hint instead.
pub fn regions(guidance: &str, regions: &BTreeSet<String>) -> Vec<String> {
    let text = guidance.trim().trim_end_matches('.');
    let normalized = text.replace(", and ", ", ").replace(" and ", ", ");
    let mut result = BTreeSet::new();
    for part in normalized.split(',') {
        let Some(region) = regions.iter().find(|r| key(r) == key(part)) else {
            return Vec::new();
        };
        result.insert(region.clone());
    }
    result.into_iter().collect()
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Access {
    #[default]
    Unknown,
    Open,
    Locked,
}
impl Access {
    pub fn next(&self) -> Self {
        match self {
            Self::Unknown => Self::Open,
            Self::Open => Self::Locked,
            Self::Locked => Self::Unknown,
        }
    }
}
#[derive(Clone, Debug, Default)]
pub struct Constraints {
    pub regions: BTreeMap<String, Access>,
    pub nodes: BTreeMap<String, Access>,
    pub preferred_mode: Option<String>,
    /// Unknown access remains a separate explicit exploration option, never Open.
    pub include_unknown: bool,
}
#[derive(Clone, Debug, Default)]
pub struct Data {
    pub fetched_at: Option<i64>,
    /// Only requested missing catalogue IDs, never name-only identity in the UI.
    pub exact: BTreeMap<String, Vec<RewardRow>>,
    pub regional: BTreeMap<String, Vec<String>>,
    pub guidance: BTreeMap<String, String>,
}
#[derive(Clone, Debug, Default)]
pub struct Stop {
    pub node: Option<NodeRef>,
    pub area: String,
    pub rewards: BTreeMap<String, Vec<RewardRow>>,
    pub regions: BTreeSet<String>,
}
impl Stop {
    pub fn ids(&self) -> BTreeSet<String> {
        self.rewards
            .keys()
            .cloned()
            .chain(self.regions.iter().cloned())
            .collect()
    }
    pub fn access(&self, constraints: &Constraints) -> Access {
        let region = constraints
            .regions
            .get(&self.area)
            .cloned()
            .unwrap_or_default();
        if region == Access::Locked {
            return Access::Locked;
        }
        if let Some(node) = &self.node {
            return node
                .node_id
                .as_ref()
                .and_then(|id| constraints.nodes.get(id))
                .cloned()
                .unwrap_or_default();
        }
        region
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    Overlap,
    ExactRewards,
    PreferredMode,
    Alternative,
}
#[derive(Clone, Debug)]
pub struct Route {
    pub reason: Reason,
    pub stops: Vec<Stop>,
    pub covered: BTreeSet<String>,
    pub uncovered: BTreeMap<String, u64>,
}
#[derive(Clone, Debug, Default)]
pub struct Suggestions {
    pub routes: Vec<Route>,
    pub available_regions: BTreeSet<String>,
    pub available_nodes: BTreeMap<String, NodeRef>,
    pub available_modes: BTreeSet<String>,
    pub blocked: usize,
    pub bounded: bool,
}
fn fingerprint(stop: &Stop) -> String {
    match &stop.node {
        Some(n) => format!("{}\n{}\n{}", n.area, n.node, n.mode),
        None => format!("{}\n", stop.area),
    }
}
fn stop_score(
    stop: &Stop,
    remaining: &BTreeSet<String>,
    reason: Reason,
    constraints: &Constraints,
) -> (usize, usize, usize, usize) {
    let ids = stop.ids();
    let covered = ids.intersection(remaining).count();
    let exact = stop
        .rewards
        .keys()
        .filter(|id| remaining.contains(*id))
        .count();
    let preferred = usize::from(
        stop.node
            .as_ref()
            .is_some_and(|n| Some(&n.mode) == constraints.preferred_mode.as_ref()),
    );
    let open = usize::from(stop.access(constraints) == Access::Open);
    // These are coverage counts, not incomparable probabilities or rate/time estimates.
    match reason {
        Reason::Overlap | Reason::Alternative => (covered, exact, open, preferred),
        Reason::ExactRewards => (exact, covered, open, preferred),
        Reason::PreferredMode => (preferred * usize::from(covered > 0), covered, exact, open),
    }
}
pub fn suggest(
    data: &Data,
    missing: &BTreeMap<String, u64>,
    constraints: &Constraints,
) -> Suggestions {
    let mut result = Suggestions::default();
    let mut stops = BTreeMap::<String, Stop>::new();
    let wanted: BTreeSet<_> = missing
        .iter()
        .filter(|(_, q)| **q > 0)
        .map(|(id, _)| id.clone())
        .collect();
    for (id, rows) in &data.exact {
        if !wanted.contains(id) {
            continue;
        }
        for row in rows {
            // A raw source may not match the chart, or be time-limited/PvP. Show its
            // acquisition card but do not claim it is an available route stop.
            if row.node.event || row.node.mode == "Conclave" || row.node.node_id.is_none() {
                continue;
            }
            if row.chance == Some(0.) {
                continue;
            }
            let stop = Stop {
                node: Some(row.node.clone()),
                area: row
                    .node
                    .access_region
                    .clone()
                    .unwrap_or_else(|| row.node.area.clone()),
                ..Default::default()
            };
            stops
                .entry(fingerprint(&stop))
                .or_insert(stop)
                .rewards
                .entry(id.clone())
                .or_default()
                .push(row.clone());
        }
    }
    for (id, areas) in &data.regional {
        if !wanted.contains(id) {
            continue;
        }
        for area in areas {
            let stop = Stop {
                area: area.clone(),
                ..Default::default()
            };
            stops
                .entry(fingerprint(&stop))
                .or_insert(stop)
                .regions
                .insert(id.clone());
        }
    }
    let mut candidates = Vec::new();
    for (_, stop) in stops {
        result.available_regions.insert(stop.area.clone());
        if let Some(n) = &stop.node {
            result.available_modes.insert(n.mode.clone());
            if let Some(id) = &n.node_id {
                result.available_nodes.insert(id.clone(), n.clone());
            }
        }
        match stop.access(constraints) {
            Access::Open => candidates.push(stop),
            Access::Unknown if constraints.include_unknown => candidates.push(stop),
            _ => result.blocked += 1,
        }
    }
    // Deterministic bounded greedy seed: most types, most exact evidence, then lexical.
    candidates.sort_by(|a, b| {
        stop_score(b, &wanted, Reason::Overlap, constraints)
            .cmp(&stop_score(a, &wanted, Reason::Overlap, constraints))
            .then_with(|| fingerprint(a).cmp(&fingerprint(b)))
    });
    result.bounded = candidates.len() > MAX_CANDIDATES;
    candidates.truncate(MAX_CANDIDATES);
    let mut emitted = BTreeSet::<Vec<String>>::new();
    for reason in [Reason::Overlap, Reason::ExactRewards, Reason::PreferredMode] {
        if reason == Reason::PreferredMode && constraints.preferred_mode.is_none() {
            continue;
        }
        let mut remaining = wanted.clone();
        let mut selected = Vec::<Stop>::new();
        while !remaining.is_empty() && selected.len() < MAX_STOPS {
            let best = candidates
                .iter()
                .filter(|s| !s.ids().is_disjoint(&remaining))
                .max_by(|a, b| {
                    stop_score(a, &remaining, reason, constraints)
                        .cmp(&stop_score(b, &remaining, reason, constraints))
                        .then_with(|| fingerprint(b).cmp(&fingerprint(a)))
                });
            let Some(best) = best else { break };
            remaining.retain(|id| !best.ids().contains(id));
            selected.push(best.clone());
        }
        // If strategies coincide, return only distinct evidence, not fake options.
        let mut ids = selected.iter().map(fingerprint).collect::<Vec<_>>();
        ids.sort();
        if !selected.is_empty() && emitted.insert(ids) {
            result.routes.push(Route {
                reason,
                stops: selected,
                covered: wanted.difference(&remaining).cloned().collect(),
                uncovered: remaining
                    .into_iter()
                    .map(|id| {
                        let q = missing[&id];
                        (id, q)
                    })
                    .collect(),
            });
        }
    }
    // The rankings may coincide for a single missing resource. Offer another
    // real source set when one exists, not simply a repeated strategy label.
    if result.routes.len() < 3 {
        let first = result
            .routes
            .first()
            .and_then(|route| route.stops.first())
            .map(fingerprint);
        if let Some(first) = first {
            let mut remaining = wanted.clone();
            let mut selected = Vec::new();
            while !remaining.is_empty() && selected.len() < MAX_STOPS {
                let best = candidates
                    .iter()
                    .filter(|s| fingerprint(s) != first && !s.ids().is_disjoint(&remaining))
                    .max_by(|a, b| {
                        stop_score(a, &remaining, Reason::Alternative, constraints)
                            .cmp(&stop_score(b, &remaining, Reason::Alternative, constraints))
                            .then_with(|| fingerprint(b).cmp(&fingerprint(a)))
                    });
                let Some(best) = best else { break };
                let ids = best.ids();
                remaining.retain(|id| !ids.contains(id));
                selected.push(best.clone());
            }
            let mut ids = selected.iter().map(fingerprint).collect::<Vec<_>>();
            ids.sort();
            if !selected.is_empty() && emitted.insert(ids) {
                result.routes.push(Route {
                    reason: Reason::Alternative,
                    stops: selected,
                    covered: wanted.difference(&remaining).cloned().collect(),
                    uncovered: remaining
                        .into_iter()
                        .map(|id| {
                            let q = missing[&id];
                            (id, q)
                        })
                        .collect(),
                });
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn preserves_quantities_ordinal_rotation_and_table_scope() {
        let data=parse(&json!({"missionRewards":{"Mercury":{"Terminus (Caches)":{"gameMode":"Caches","isEvent":false,"rewards":{"C":[{"itemName":"Neurodes","chance":15.1},{"itemName":"2X Neurodes","chance":5.5},{"itemName":"2X Neurodes","chance":5.5},{"itemName":"Other","chance":73.9}],"B":[{"itemName":"750X Circuits","chance":60.},{"itemName":"Other","chance":90.}]}}}}})).unwrap();
        let rows = &data["neurodes"];
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[1].quantity, Some(2));
        assert_eq!(rows[2].ordinal, 2);
        assert_eq!(rows[1].rotation.as_deref(), Some("C"));
        assert!(rows[0].complete_table);
        assert_eq!(data["circuits"][0].quantity, Some(750));
        assert!(!data["circuits"][0].complete_table);
        assert!(reward_name("999999999999999999999X Gallium").is_none());
    }
    #[test]
    fn exact_region_list_only() {
        let known = BTreeSet::from(["Earth".into(), "Lua".into(), "Deimos".into()]);
        assert_eq!(
            regions("Earth, Lua, and Deimos", &known),
            ["Deimos", "Earth", "Lua"]
        );
        assert!(regions("Earth at night and Lua", &known).is_empty());
    }
    #[test]
    fn coverage_respects_access_unknown_and_identity() {
        let missing = BTreeMap::from([("a".into(), 5), ("b".into(), 9), ("missing".into(), 3)]);
        let mut data = Data {
            regional: BTreeMap::from([
                ("a".into(), vec!["Earth".into()]),
                ("b".into(), vec!["Earth".into(), "Lua".into()]),
            ]),
            ..Default::default()
        };
        data.exact.insert(
            "a".into(),
            vec![RewardRow {
                node: NodeRef {
                    area: "Earth".into(),
                    node: "A".into(),
                    mode: "Defense".into(),
                    event: false,
                    node_id: Some("SolNode1".into()),
                    access_region: None,
                },
                rotation: Some("A".into()),
                raw_reward: "a".into(),
                ordinal: 0,
                quantity: Some(1),
                chance: Some(20.),
                complete_table: true,
            }],
        );
        let mut c = Constraints::default();
        assert!(suggest(&data, &missing, &c).routes.is_empty());
        c.regions.insert("Earth".into(), Access::Open);
        let first = suggest(&data, &missing, &c);
        assert_eq!(first.routes[0].covered.len(), 2);
        assert_eq!(first.routes[0].uncovered["missing"], 3);
        assert_eq!(first.routes[0].stops.len(), 1);
        c.nodes.insert("SolNode1".into(), Access::Open);
        c.preferred_mode = Some("Defense".into());
        let found = suggest(&data, &missing, &c);
        assert!(found.routes.len() >= 2);
        assert!(
            found
                .routes
                .iter()
                .any(|r| r.stops.iter().any(|s| s.node.is_some()))
        );
        c.regions.insert("Earth".into(), Access::Locked);
        assert!(suggest(&data, &missing, &c).routes.is_empty());
    }
}
