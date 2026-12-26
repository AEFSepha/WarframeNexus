//! Manually transcribed line relationships from live game screens (2026-12-25).
//! The graph is incomplete, undirected, and approximate; lines are not unlock rules.
use nexus_domain::star_chart::{ChartData, ChartNode};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

#[derive(Clone, Debug, Deserialize)]
struct ExternalIdentity {
    name: String,
    kind: String,
}
#[derive(Debug, Default, Deserialize)]
struct ObservedRegion {
    nodes: BTreeMap<String, String>,
    reference_nodes: BTreeMap<String, ExternalIdentity>,
    edges: Vec<[String; 2]>,
}
#[derive(Debug, Default, Deserialize)]
struct Snapshot {
    regions: BTreeMap<String, ObservedRegion>,
}
static TOPOLOGY: OnceLock<Snapshot> = OnceLock::new();
fn snapshot() -> &'static Snapshot {
    TOPOLOGY.get_or_init(|| {
        serde_json::from_str(include_str!("star_chart_observed_links.json")).unwrap_or_default()
    })
}

#[derive(Clone, Debug)]
pub(super) struct ReferenceNode {
    pub id: String,
    pub name: String,
    pub region: String,
    pub kind: String,
    /// Only an independently validated actual catalogue ID could enable navigation.
    /// Observed off-catalogue markers never invent a destination.
    pub target_id: Option<String>,
}
#[derive(Default, Debug)]
pub(super) struct RegionGraph {
    pub edges: Vec<(String, String)>,
    pub references: Vec<ReferenceNode>,
    pub verified_nodes: usize,
}
impl Snapshot {
    fn build_region(&self, data: &ChartData, region: u32) -> RegionGraph {
        let local = data
            .nodes
            .iter()
            .filter(|n| n.region == region)
            .collect::<Vec<_>>();
        let name = data
            .regions
            .iter()
            .find(|r| r.id == region)
            .map(|r| r.name_en.as_str())
            .or_else(|| local.first().map(|n| n.region_en.as_str()));
        let Some((name, spec)) =
            name.and_then(|name| self.regions.get(name).map(|spec| (name, spec)))
        else {
            return RegionGraph::default();
        };
        let valid = local
            .iter()
            .filter_map(|n| {
                (n.region_en == name && spec.nodes.get(&n.id) == Some(&n.name))
                    .then_some(n.id.as_str())
            })
            .collect::<BTreeSet<_>>();
        if valid.is_empty() {
            return RegionGraph::default();
        }
        let refs = spec
            .reference_nodes
            .iter()
            .filter_map(|(id, identity)| {
                // Synthetic IDs are local screen landmarks, not game IDs. If a
                // newer catalogue identifies the same label, do not bind it by name.
                if id == &format!("observed:{name}:{}", identity.name)
                    && !data.nodes.iter().any(|n| n.id == *id)
                    && !local.iter().any(|n| n.name == identity.name)
                {
                    Some((
                        id.clone(),
                        ReferenceNode {
                            id: id.clone(),
                            name: identity.name.clone(),
                            region: name.to_owned(),
                            kind: identity.kind.clone(),
                            target_id: None,
                        },
                    ))
                } else {
                    None
                }
            })
            .collect::<BTreeMap<_, _>>();
        let endpoint = |id: &str| valid.contains(id) || refs.contains_key(id);
        let edges = spec
            .edges
            .iter()
            .filter(|[a, b]| a < b && endpoint(a) && endpoint(b))
            .map(|[a, b]| (a.clone(), b.clone()))
            .collect::<BTreeSet<_>>();
        RegionGraph {
            edges: edges.into_iter().collect(),
            references: refs.into_values().collect(),
            verified_nodes: valid.len(),
        }
    }
}
pub(super) fn region_graph(data: &ChartData, region: u32) -> RegionGraph {
    snapshot().build_region(data, region)
}
/// Stable graph traversal for readable schematic placement, NOT game coordinates.
/// Reference and catalogue IDs each appear exactly once, including isolated nodes.
pub(super) fn ordered_ids(nodes: &[&ChartNode], graph: &RegionGraph) -> Vec<String> {
    let ids: BTreeSet<String> = nodes
        .iter()
        .map(|n| n.id.clone())
        .chain(graph.references.iter().map(|r| r.id.clone()))
        .collect();
    if graph.edges.is_empty() {
        return nodes.iter().map(|n| n.id.clone()).collect();
    }
    let mut adjacency: BTreeMap<String, BTreeSet<String>> =
        ids.iter().map(|id| (id.clone(), BTreeSet::new())).collect();
    for (a, b) in &graph.edges {
        if ids.contains(a) && ids.contains(b) {
            adjacency
                .get_mut(a)
                .expect("known endpoint")
                .insert(b.clone());
            adjacency
                .get_mut(b)
                .expect("known endpoint")
                .insert(a.clone());
        }
    }
    let mut visited = BTreeSet::new();
    let mut order = Vec::with_capacity(ids.len());
    fn walk(
        id: &str,
        adj: &BTreeMap<String, BTreeSet<String>>,
        visited: &mut BTreeSet<String>,
        order: &mut Vec<String>,
    ) {
        if !visited.insert(id.to_owned()) {
            return;
        }
        order.push(id.to_owned());
        let mut next = adj[id].iter().collect::<Vec<_>>();
        next.sort_by_key(|n| (adj[*n].len(), *n));
        for n in next {
            walk(n, adj, visited, order);
        }
    }
    // Begin connected components with a low-degree node, then isolated nodes.
    let mut roots = ids.iter().collect::<Vec<_>>();
    roots.sort_by_key(|id| (adjacency[*id].is_empty(), adjacency[*id].len(), *id));
    for id in roots {
        walk(id, &adjacency, &mut visited, &mut order);
    }
    order
}
/// Reduce crossing chords on the schematic orbit without inventing any edges.
/// Deterministic bounded adjacent improvements; no expensive force simulation.
pub(super) fn optimize_ring_order(order: &mut [String], graph: &RegionGraph) {
    fn score(order: &[String], graph: &RegionGraph) -> usize {
        let index: BTreeMap<_, _> = order
            .iter()
            .enumerate()
            .map(|(i, id)| (id.as_str(), i))
            .collect();
        let pairs = graph
            .edges
            .iter()
            .filter_map(|(a, b)| {
                let i = *index.get(a.as_str())?;
                let j = *index.get(b.as_str())?;
                Some((i.min(j), i.max(j)))
            })
            .collect::<Vec<_>>();
        let mut total = 0;
        for (i, &(a, b)) in pairs.iter().enumerate() {
            let d = b - a;
            total += d.min(order.len() - d);
            for &(c, d) in &pairs[i + 1..] {
                if a < c && c < b && b < d || c < a && a < d && d < b {
                    total += 100;
                }
            }
        }
        total
    }
    if order.len() < 3 || graph.edges.is_empty() {
        return;
    }
    let mut current = score(order, graph);
    for _ in 0..2 {
        let mut changed = false;
        for i in 0..order.len() - 1 {
            order.swap(i, i + 1);
            let next = score(order, graph);
            if next < current {
                current = next;
                changed = true;
            } else {
                order.swap(i, i + 1);
            }
        }
        if !changed {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn node(id: &str, name: &str, region: u32, area: &str) -> ChartNode {
        ChartNode {
            id: id.into(),
            name: name.into(),
            name_ru: name.into(),
            region,
            region_en: area.into(),
            region_ru: area.into(),
            mission_en: None,
            mission_ru: None,
            faction_en: None,
            faction_ru: None,
            mission_index: None,
            faction_index: None,
            node_type: None,
            min_level: None,
            max_level: None,
            mastery_req: None,
        }
    }
    #[test]
    fn embedded_observations_have_local_exact_endpoints_and_unique_lines() {
        let s = snapshot();
        assert_eq!(s.regions.len(), 21);
        assert_eq!(
            s.regions.values().map(|r| r.nodes.len()).sum::<usize>(),
            258
        );
        assert_eq!(
            s.regions.values().map(|r| r.edges.len()).sum::<usize>(),
            293
        );
        assert_eq!(
            s.regions
                .values()
                .map(|r| r.reference_nodes.len())
                .sum::<usize>(),
            48
        );
        for (region, r) in &s.regions {
            let mut pairs = BTreeSet::new();
            for (id, reference) in &r.reference_nodes {
                assert_eq!(id, &format!("observed:{region}:{}", reference.name));
                assert!(!r.nodes.contains_key(id));
            }
            for [a, b] in &r.edges {
                let known =
                    |id: &str| r.nodes.contains_key(id) || r.reference_nodes.contains_key(id);
                assert!(a < b && known(a) && known(b));
                assert!(pairs.insert((a, b)));
            }
        }
        assert!(s.regions["Duviri"].edges.is_empty() && s.regions["Perita"].edges.is_empty());
        assert!(!s.regions.contains_key("Fornax"));
    }
    #[test]
    fn exact_id_name_and_region_only_and_observed_gate_not_navigation() {
        let data = ChartData {
            nodes: vec![
                node("SolNode75", "Cervantes", 1, "Earth"),
                node("SolNode39", "Everest", 1, "Earth"),
                node("SolNode300", "Plato", 2, "Lua"),
                node("SolNode903", "Wrong reused identity", 1, "Earth"),
                node("SolNode24", "Oro", 1, "Mars"),
                node("SolNode236", "The Duviri Experience", 3, "Duviri"),
            ],
            ..Default::default()
        };
        let g = region_graph(&data, 1);
        assert!(
            g.edges
                .iter()
                .any(|(a, b)| [a.as_str(), b.as_str()].contains(&"SolNode75")
                    && [a.as_str(), b.as_str()].contains(&"SolNode39"))
        );
        assert!(
            g.references
                .iter()
                .any(|r| r.id == "observed:Earth:Lua" && r.target_id.is_none())
        );
        assert!(g.edges.iter().all(|(a, b)| {
            [a, b]
                .iter()
                .all(|id| !["SolNode903", "SolNode24", "SolNode300"].contains(&id.as_str()))
        }));
        assert!(region_graph(&data, 3).edges.is_empty());
        let local: Vec<_> = data.nodes.iter().filter(|n| n.region == 1).collect();
        let mut order = ordered_ids(&local, &g);
        let before = order.iter().cloned().collect::<BTreeSet<_>>();
        optimize_ring_order(&mut order, &g);
        assert_eq!(before, order.iter().cloned().collect::<BTreeSet<_>>());
        assert_eq!(order.len(), local.len() + g.references.len());
        assert_eq!(order.iter().collect::<BTreeSet<_>>().len(), order.len());
    }
}
