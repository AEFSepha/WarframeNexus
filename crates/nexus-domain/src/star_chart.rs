//! Public-catalogue star chart. Positions in the UI are deliberately schematic.
//! No adjacency, unlock requirements, or node drop probability is inferred from coordinates.
use crate::{
    acquisition::{self, Index, ResourceGuidance, Source, SourceScope},
    catalog::CatalogItem,
};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub const NODE_LABEL_SOURCE: &str = "WFCD worldstate-data · 2026-12-21";
pub const NODE_LABEL_REVISION: &str = "80675d208f81e33e1c8360c0d6825ea6ed91dedd";

/// The official Steel Path launch rules define +100 for standard missions,
/// +50 for Archwing. Unknown/special variants are intentionally not inferred.
/// Source: https://www.warframe.com/en/patch-notes/pc/28-1-0
pub fn steel_path_levels(node: &ChartNode) -> Option<(u32, u32)> {
    // Update 45 explicitly confirms these Tau nodes' normal and Steel Path range.
    // https://www.warframe.com/en/patch-notes/pc/45-0-0
    if node.id.starts_with("TauNode")
        && matches!(node.region_en.as_str(), "Fornax" | "Perita")
        && node.min_level == Some(70)
        && node.max_level == Some(75)
    {
        return Some((170, 175));
    }
    if !(node.id.starts_with("SolNode") || node.id.starts_with("ClanNode")) {
        return None;
    }
    let mode = node.mission_en.as_deref()?;
    let delta = match mode {
        "Sabotage (Archwing)"
        | "Extermination (Archwing)"
        | "Mobile Defense (Archwing)"
        | "Pursuit (Archwing)"
        | "Interception (Archwing)"
        | "Rush (Archwing)" => 50,
        "Extermination"
        | "Defense"
        | "Survival"
        | "Mobile Defense"
        | "Spy"
        | "Assassination"
        | "Sabotage"
        | "Capture"
        | "Rescue"
        | "Interception"
        | "Disruption"
        | "Dark Sector Survival"
        | "Dark Sector Defense"
        | "Excavation"
        | "Hijack"
        | "Dark Sector Excavation"
        | "Dark Sector Defection"
        | "Hive Sabotage"
        | "Infested Salvage"
        | "Hive"
        | "Orokin Sabotage"
        | "Assault" => 100,
        _ => return None,
    };
    if matches!(
        node.region_en.as_str(),
        "Duviri" | "Höllvania" | "Zariman" | "Dark Refractory, Deimos"
    ) {
        return None;
    }
    let (min, max) = node.min_level.zip(node.max_level)?;
    if min == 0 || max < min {
        return None;
    }
    Some((min.checked_add(delta)?, max.checked_add(delta)?))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum RegionGroup {
    #[default]
    Origin,
    Special,
    Tau,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChartRegion {
    pub id: u32,
    pub name_en: String,
    pub name_ru: String,
    pub group: RegionGroup,
    pub node_count: usize,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChartNode {
    pub id: String,
    pub region: u32,
    pub region_en: String,
    pub region_ru: String,
    /// Original game node spelling, for Star Chart lookup.
    pub name: String,
    pub name_ru: String,
    pub mission_en: Option<String>,
    pub mission_ru: Option<String>,
    pub faction_en: Option<String>,
    pub faction_ru: Option<String>,
    pub mission_index: Option<u32>,
    pub faction_index: Option<u32>,
    pub node_type: Option<u32>,
    pub min_level: Option<u32>,
    pub max_level: Option<u32>,
    pub mastery_req: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegionEvidence {
    CatalogueLocation,
    Conditional,
    PublishedNodeReward,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResourceRegion {
    pub region: u32,
    pub evidence: RegionEvidence,
}
#[derive(Clone, Debug)]
pub struct ChartDrop {
    pub node_id: String,
    pub location: String,
    pub reward: String,
    pub detail: String,
    pub chance: Option<f64>,
    pub scope: SourceScope,
    pub from_cached_table: bool,
}
#[derive(Clone, Debug)]
pub struct ChartResource {
    pub id: String,
    pub name: String,
    pub name_ru: String,
    pub guidance: Option<ResourceGuidance>,
    /// Explicit catalogue flag; hidden bundles remain independently addressable.
    pub hidden_from_codex: bool,
    pub regions: Vec<ResourceRegion>,
    pub drops: Vec<ChartDrop>,
}
impl ChartResource {
    pub fn listed_in_region(&self, region: u32) -> bool {
        !self.hidden_from_codex
            && self
                .regions
                .iter()
                .any(|e| e.region == region && e.evidence == RegionEvidence::CatalogueLocation)
    }
}
#[derive(Clone, Debug, Default)]
pub struct ChartData {
    pub nodes: Vec<ChartNode>,
    pub regions: Vec<ChartRegion>,
    pub resources: Vec<ChartResource>,
    pub catalog_at: Option<i64>,
    pub drop_table_at: Option<i64>,
    /// Original mission roll rows grouped by exact chart node, not a per-run probability.
    pub mission_rewards: BTreeMap<String, Vec<ChartMissionReward>>,
    pub mission_table_at: Option<i64>,
}

#[derive(Clone, Debug)]
pub struct ChartMissionReward {
    pub row: crate::farm::RewardRow,
    pub catalog_id: Option<String>,
    pub localized_name: Option<String>,
    pub is_relic: bool,
}

/// Resolve only exact region/node combinations and optional exact unique reward names.
/// Source rows retain all qualifiers and ordinals even if a catalogue item cannot be linked.
pub fn chart_mission_rewards(
    nodes: &[ChartNode],
    index: &crate::farm::Index,
    labels: &BTreeMap<String, Option<(String, String)>>,
) -> BTreeMap<String, Vec<ChartMissionReward>> {
    let mut result = BTreeMap::<String, Vec<ChartMissionReward>>::new();
    for (name, rows) in index {
        let label = labels.get(name).and_then(Option::as_ref);
        for row in rows {
            let raw_node = if row.node.mode == "Caches" {
                row.node
                    .node
                    .strip_suffix(" (Caches)")
                    .unwrap_or(&row.node.node)
            } else {
                &row.node.node
            };
            let Some(node) = resolve_node(nodes, &row.node.area, raw_node) else {
                continue;
            };
            if row.node.mode == "Conclave" {
                continue;
            }
            result
                .entry(node.id.clone())
                .or_default()
                .push(ChartMissionReward {
                    row: row.clone(),
                    catalog_id: label.map(|(id, _)| id.clone()),
                    localized_name: label.map(|(_, ru)| ru.clone()).filter(|ru| !ru.is_empty()),
                    is_relic: false,
                });
        }
    }
    for rows in result.values_mut() {
        rows.sort_by(|a, b| {
            (
                &a.row.node.mode,
                a.row.node.event,
                &a.row.rotation,
                a.row.ordinal,
                &a.row.raw_reward,
            )
                .cmp(&(
                    &b.row.node.mode,
                    b.row.node.event,
                    &b.row.rotation,
                    b.row.ordinal,
                    &b.row.raw_reward,
                ))
        });
    }
    result
}

fn dictionary() -> &'static Value {
    static LABELS: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    LABELS.get_or_init(|| {
        serde_json::from_str(include_str!("star_chart_nodes.json")).unwrap_or(Value::Null)
    })
}
fn text(v: &Value) -> Option<String> {
    v.as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}
fn u32_field(v: &Value) -> Option<u32> {
    v.as_u64().and_then(|n| u32::try_from(n).ok())
}
fn exact(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}
fn original_node_label(s: &str) -> &str {
    s.rsplit_once(" (").map_or(s, |(name, _)| name)
}
fn canonical_area(s: &str) -> String {
    // The pinned WFCD dictionary still uses Eris for the exact IDs whose official
    // PublicExport system is Eris Mortem (e.g. SolNode153, ClanNode18).
    let normalized = exact(s);
    if normalized == "eris" {
        "eris mortem".into()
    } else {
        normalized
    }
}

pub fn chart_nodes(items: &[CatalogItem]) -> Vec<ChartNode> {
    let mut result = Vec::new();
    for item in items.iter().filter(|i| i.category == "Node") {
        let Some(region) = u32_field(&item.data["systemIndex"]) else {
            continue;
        };
        let Some(region_en) = text(&item.data["systemName"]) else {
            continue;
        };
        if item.id.trim().is_empty() || item.name.trim().is_empty() {
            continue;
        }
        // Dictionaries are labels, not the current node list. Join exact stable ID and
        // check the source name before accepting its modes/factions. A renamed or recycled
        // ID (SolNode251 in current snapshot) retains the official numeric metadata only.
        let dictionary_entry = &dictionary()["nodes"][&item.id];
        let verified = dictionary_entry["name"].as_str().is_some_and(|s| {
            exact(original_node_label(s)) == exact(&item.name)
                && s.rsplit_once(" (")
                    .and_then(|(_, area)| area.strip_suffix(')'))
                    .is_some_and(|area| canonical_area(area) == canonical_area(&region_en))
        });
        let labelled = |key: &str| verified.then(|| text(&dictionary_entry[key])).flatten();
        // Update 45 mission descriptions verify these exact current Tau names/IDs.
        let tau_mission = match (item.id.as_str(), region_en.as_str(), item.name.as_str()) {
            ("TauNode102", "Fornax", "Assassination") | ("TauNode153", "Perita", "Garnet") => {
                Some("Assassination")
            }
            ("TauNode104", "Fornax", "Void Cascade") => Some("Void Cascade"),
            ("TauNode112", "Fornax", "Mayhem") => Some("Mayhem"),
            ("TauNode120", "Fornax", "Racket") => Some("Racket"),
            ("TauNode122", "Fornax", "Spy") => Some("Spy"),
            ("TauNode124", "Fornax", "Survival") => Some("Survival"),
            ("TauNode151", "Perita", "Olivine") => Some("Extermination"),
            ("TauNode152", "Perita", "Ooid") => Some("Sandstorm Survival"),
            ("TauNode154", "Perita", "Silica") => Some("Engineer Defense"),
            ("TauNode155", "Perita", "Coral") => Some("Harvest"),
            ("TauNode156", "Perita", "Basalt") => Some("Convoy"),
            _ => None,
        };
        let min_level = u32_field(&item.data["minEnemyLevel"]);
        let max_level = u32_field(&item.data["maxEnemyLevel"]);
        let (min_level, max_level) = match (min_level, max_level) {
            (Some(min), Some(max)) if min <= max => (Some(min), Some(max)),
            _ => (None, None),
        };
        result.push(ChartNode {
            id: item.id.clone(),
            region,
            region_ru: text(&item.data["_ru"]["systemName"]).unwrap_or_else(|| region_en.clone()),
            region_en,
            name: item.name.clone(),
            name_ru: item.name_ru.clone(),
            mission_en: labelled("mission_en").or_else(|| tau_mission.map(str::to_owned)),
            mission_ru: labelled("mission_ru"),
            faction_en: labelled("faction_en"),
            faction_ru: labelled("faction_ru"),
            mission_index: u32_field(&item.data["missionIndex"]),
            faction_index: u32_field(&item.data["factionIndex"]),
            node_type: u32_field(&item.data["nodeType"]),
            min_level,
            max_level,
            mastery_req: u32_field(&item.data["masteryReq"]),
        });
    }
    result
        .sort_by(|a, b| (a.region, exact(&a.name), &a.id).cmp(&(b.region, exact(&b.name), &b.id)));
    result.dedup_by(|a, b| a.id == b.id);
    result
}

/// Resolve a node only if the explicitly identified region and original/name locale match uniquely.
/// No fuzzy substring match, no geographic proximity, no guesses for unmapped special activities.
pub fn resolve_node<'a>(nodes: &'a [ChartNode], area: &str, node: &str) -> Option<&'a ChartNode> {
    let area = canonical_area(area);
    let node = exact(node);
    if area.is_empty() || node.is_empty() {
        return None;
    }
    let mut matches = nodes.iter().filter(|n| {
        (canonical_area(&n.region_en) == area || exact(&n.region_ru) == area)
            && (exact(&n.name) == node || (!n.name_ru.is_empty() && exact(&n.name_ru) == node))
    });
    let first = matches.next()?;
    matches.next().is_none().then_some(first)
}

pub fn chart_regions(nodes: &[ChartNode]) -> Vec<ChartRegion> {
    let mut groups = BTreeMap::<u32, ChartRegion>::new();
    for node in nodes {
        let group = if node.id.starts_with("TauNode") {
            RegionGroup::Tau
        } else if matches!(
            node.region_en.as_str(),
            "Duviri" | "Höllvania" | "Zariman" | "Dark Refractory, Deimos"
        ) {
            RegionGroup::Special
        } else {
            RegionGroup::Origin
        };
        let row = groups.entry(node.region).or_insert_with(|| ChartRegion {
            id: node.region,
            name_en: node.region_en.clone(),
            name_ru: node.region_ru.clone(),
            group,
            node_count: 0,
        });
        row.node_count += 1;
    }
    groups.into_values().collect()
}

/// A plain region list must consist entirely of exact labels. Contextual condition
/// phrases are not token-searched, because e.g. "when the Fomorian threatens a relay"
/// is not a permanent resource source on every planet.
fn region_list(regions: &[ChartRegion], value: &str) -> Option<Vec<u32>> {
    let whole = value.trim().trim_end_matches('.');
    let whole = whole.strip_prefix("the ").unwrap_or(whole);
    let mut exact_regions = regions
        .iter()
        .filter(|r| canonical_area(&r.name_en) == canonical_area(whole));
    if let Some(first) = exact_regions.next() {
        return exact_regions.next().is_none().then_some(vec![first.id]);
    }
    let list = value
        .trim()
        .trim_end_matches('.')
        .replace(", and ", ",")
        .replace(" and ", ",");
    let mut ids = BTreeSet::new();
    for raw in list.split(',') {
        let name = raw.trim();
        let name = name.strip_prefix("the ").unwrap_or(name);
        if name.is_empty() {
            return None;
        }
        let mut candidates = regions
            .iter()
            .filter(|region| canonical_area(&region.name_en) == canonical_area(name));
        let region = candidates.next()?;
        if candidates.next().is_some() {
            return None;
        }
        ids.insert(region.id);
    }
    (!ids.is_empty()).then(|| ids.into_iter().collect())
}

fn guidance_regions(regions: &[ChartRegion], guidance: &ResourceGuidance) -> Vec<ResourceRegion> {
    if guidance.blueprint_vendor {
        return Vec::new();
    }
    let location = guidance.english.trim().trim_end_matches('.');
    if let Some(ids) = region_list(regions, location) {
        return ids
            .into_iter()
            .map(|region| ResourceRegion {
                region,
                evidence: RegionEvidence::CatalogueLocation,
            })
            .collect();
    }
    // Only the following explicit official catalogue location forms have validated meaning.
    // Keep the entire original condition for display. Other prose remains unprojected.
    let named = match location {
        "Missions in the Void" => Some("Void"),
        "Plains of Eidolon on Earth" | "Plains of Eidolon Bounties on Earth" => Some("Earth"),
        "Orb Vallis on Venus" => Some("Venus"),
        "Cambion Drift on Deimos" | "Albrecht's Laboratories (Deimos)" => Some("Deimos"),
        "Albrecht's Laboratories (Deimos) and Zariman" => Some("Deimos, Zariman"),
        "1999 (Höllvania)" | "Stage Defense missions in Höllvania" => Some("Höllvania"),
        "Tau (Fornax)" => Some("Fornax"),
        "Perita Missions (Tau)" => Some("Perita"),
        "Obtained from crates and enemies in Perita Rebellion missions (Dark Refractory)" => {
            return regions
                .iter()
                .filter(|r| r.name_en == "Dark Refractory, Deimos")
                .map(|r| ResourceRegion {
                    region: r.id,
                    evidence: RegionEvidence::Conditional,
                })
                .collect();
        }
        _ => location
            .strip_prefix("Archwing Missions on ")
            .or_else(|| location.strip_prefix("Excavation Missions on ")),
    };
    named
        .and_then(|s| region_list(regions, s))
        .unwrap_or_default()
        .into_iter()
        .map(|region| ResourceRegion {
            region,
            evidence: RegionEvidence::Conditional,
        })
        .collect()
}

fn reward_node<'a>(nodes: &'a [ChartNode], source: &Source) -> Option<&'a ChartNode> {
    // Only published mission reward rows are mappable. Enemy/region/shop sources
    // cannot be converted into a node based on names or typical spawn locations.
    if !matches!(
        source.scope,
        SourceScope::RewardRoll | SourceScope::CatalogueReward
    ) {
        return None;
    }
    let (area, rest) = source.location.split_once('/')?;
    let (node, mode) = rest.split_once(" (")?;
    if !mode.contains(')') {
        return None;
    }
    resolve_node(nodes, area, node.trim())
}

pub fn chart_resources(
    items: &[CatalogItem],
    nodes: &[ChartNode],
    regions: &[ChartRegion],
    cached: Option<&Index>,
) -> Vec<ChartResource> {
    let mut occurrences = BTreeMap::<String, usize>::new();
    for item in items {
        if let Some(key) = acquisition::resource_lookup_key(item) {
            *occurrences.entry(key).or_default() += 1;
        }
    }
    let mut result = Vec::new();
    for item in items {
        let Some(key) = acquisition::resource_lookup_key(item) else {
            continue;
        };
        let guidance = acquisition::resource_guidance(item);
        let mut evidence = guidance
            .as_ref()
            .map(|g| guidance_regions(regions, g))
            .unwrap_or_default();
        // The global table is keyed by exact reward name, not by uniqueName. When
        // multiple current catalogue IDs share that name, do not claim a unique join.
        let cached_rows = cached
            .filter(|_| occurrences.get(&key) == Some(&1))
            .and_then(|i| i.get(&key));
        let embedded = if cached_rows.is_none() {
            acquisition::sources(&item.data)
        } else {
            Vec::new()
        };
        let rows = cached_rows.map(Vec::as_slice).unwrap_or(&embedded);
        let mut drops = Vec::new();
        let mut seen = BTreeSet::<(String, String, String, String)>::new();
        for row in rows {
            let Some(node) = reward_node(nodes, row) else {
                continue;
            };
            if !seen.insert((
                node.id.clone(),
                row.location.clone(),
                row.reward.clone(),
                row.detail.clone(),
            )) {
                continue;
            }
            // A linked reward may be conditional or rotational. A region-only source
            // never becomes a node-level chance, and no total chance is synthesized.
            drops.push(ChartDrop {
                node_id: node.id.clone(),
                location: row.location.clone(),
                reward: row.reward.clone(),
                detail: row.detail.clone(),
                chance: row
                    .chance
                    .filter(|v| v.is_finite() && (0.0..=100.0).contains(v)),
                scope: row.scope,
                from_cached_table: cached_rows.is_some(),
            });
            if !evidence.iter().any(|e| {
                e.region == node.region && e.evidence == RegionEvidence::PublishedNodeReward
            }) {
                evidence.push(ResourceRegion {
                    region: node.region,
                    evidence: RegionEvidence::PublishedNodeReward,
                });
            }
        }
        evidence.sort_by_key(|r| r.region);
        // Resource lookup remains usable when there is no location information. Explicitly
        // unknown resources show no highlighted regions, not fabricated availability.
        result.push(ChartResource {
            id: item.id.clone(),
            name: item.name.clone(),
            name_ru: item.name_ru.clone(),
            guidance,
            hidden_from_codex: item.data["excludeFromCodex"].as_bool() == Some(true),
            regions: evidence,
            drops,
        });
    }
    result.sort_by(|a, b| (exact(&a.name), &a.id).cmp(&(exact(&b.name), &b.id)));
    result
}

impl ChartData {
    pub fn from_items(
        items: &[CatalogItem],
        catalog_at: Option<i64>,
        cache: Option<(&Index, i64)>,
    ) -> Self {
        let nodes = chart_nodes(items);
        let regions = chart_regions(&nodes);
        let resources = chart_resources(items, &nodes, &regions, cache.map(|(index, _)| index));
        Self {
            nodes,
            regions,
            resources,
            catalog_at,
            drop_table_at: cache.map(|(_, at)| at),
            mission_rewards: BTreeMap::new(),
            mission_table_at: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn node(id: &str, name: &str, area: &str, region: u32) -> CatalogItem {
        CatalogItem {
            id: id.into(),
            name: name.into(),
            name_ru: name.into(),
            category: "Node".into(),
            description: String::new(),
            description_ru: String::new(),
            data: json!({"systemName":area,"systemIndex":region,"nodeType":0,"missionIndex":8,"factionIndex":0,"minEnemyLevel":3,"maxEnemyLevel":6}),
        }
    }
    fn resource(id: &str, name: &str, loc: &str) -> CatalogItem {
        CatalogItem {
            id: id.into(),
            name: name.into(),
            name_ru: name.into(),
            category: "Resources".into(),
            description: format!("Location: {loc}"),
            description_ru: String::new(),
            data: json!({"name":name,"category":"Resources","uniqueName":id}),
        }
    }
    #[test]
    fn exact_id_name_join_and_unknown_numeric_indices() {
        let items = [
            node("SolNode15", "Pacific", "Earth", 2),
            node(
                "SolNode251",
                "Recall: Dactolyst",
                "Dark Refractory, Deimos",
                24,
            ),
            node("NewNode", "New", "Earth", 2),
        ];
        let nodes = chart_nodes(&items);
        assert_eq!(nodes.len(), 3);
        assert_eq!(
            resolve_node(&nodes, "Earth", "Pacific")
                .unwrap()
                .mission_en
                .as_deref(),
            Some("Rescue")
        );
        assert!(resolve_node(&nodes, "Earth", "Paci").is_none());
        assert!(
            nodes
                .iter()
                .find(|n| n.id == "SolNode251")
                .unwrap()
                .mission_en
                .is_none()
        );
        assert!(
            nodes
                .iter()
                .find(|n| n.id == "NewNode")
                .unwrap()
                .faction_en
                .is_none()
        );
    }
    #[test]
    fn steel_levels_distinguish_regular_archwing_and_unknown() {
        let mut n = chart_nodes(&[node("SolNode15", "Pacific", "Earth", 2)]).remove(0);
        assert_eq!(steel_path_levels(&n), Some((103, 106)));
        n.mission_en = Some("Rush (Archwing)".into());
        assert_eq!(steel_path_levels(&n), Some((53, 56)));
        n.mission_en = Some("Free Roam".into());
        assert_eq!(steel_path_levels(&n), None);
        n.mission_en = None;
        assert_eq!(steel_path_levels(&n), None);
        n.mission_en = Some("Rescue".into());
        n.region_en = "Duviri".into();
        assert_eq!(steel_path_levels(&n), None);
        n.id = "TauNode151".into();
        n.region_en = "Perita".into();
        n.min_level = Some(70);
        n.max_level = Some(75);
        assert_eq!(steel_path_levels(&n), Some((170, 175)));
    }
    #[test]
    fn mission_rewards_preserve_rolls_and_exact_node_identity() {
        let nodes = chart_nodes(&[node("SolNode15", "Pacific", "Earth", 2)]);
        let index = crate::farm::parse(&json!({"missionRewards":{"Earth":{"Pacific":{"gameMode":"Rescue","isEvent":false,"rewards":{"A":[{"itemName":"2X Neurodes","chance":10.}],"B":[{"itemName":"2X Neurodes","chance":20.}]}},"Pacific (Caches)":{"gameMode":"Caches","isEvent":false,"rewards":{"C":[{"itemName":"Neurodes","chance":15.}]}}},"Mars":{"Pacific":{"gameMode":"Rescue","isEvent":false,"rewards":[{"itemName":"Neurodes","chance":80.}]}}}})).unwrap();
        let labels = BTreeMap::from([(
            "neurodes".into(),
            Some(("neurode-id".into(), "Нейроды".into())),
        )]);
        let rewards = chart_mission_rewards(&nodes, &index, &labels);
        let rows = &rewards["SolNode15"];
        assert_eq!(rows.len(), 3);
        assert!(
            rows.iter()
                .all(|r| r.catalog_id.as_deref() == Some("neurode-id"))
        );
        assert_eq!(rows.iter().filter(|r| r.row.quantity == Some(2)).count(), 2);
        assert!(
            rows.iter()
                .any(|r| r.row.rotation.as_deref() == Some("C") && r.row.chance == Some(15.))
        );
    }
    #[test]
    fn exact_region_and_collision_rules() {
        let mut nodes = chart_nodes(&[
            node("SolNode153", "Brugia", "Eris Mortem", 10),
            node("x", "Same", "Earth", 2),
            node("y", "Same", "Mars", 3),
        ]);
        assert_eq!(
            resolve_node(&nodes, "Eris", "Brugia").unwrap().id,
            "SolNode153"
        );
        assert_eq!(resolve_node(&nodes, "Mars", "Same").unwrap().id, "y");
        assert!(resolve_node(&nodes, "", "Same").is_none());
        nodes.push(nodes.iter().find(|n| n.id == "y").unwrap().clone());
        assert!(resolve_node(&nodes, "Mars", "Same").is_none());
    }
    #[test]
    fn explicit_plain_and_conditional_resource_regions_are_distinct() {
        let items = [
            node("a", "A", "Earth", 2),
            node("b", "B", "Uranus", 7),
            node("c", "C", "Void", 8),
            resource("r", "Test", "Earth and Uranus"),
            resource("t", "Tellurium", "Archwing Missions on Uranus"),
            resource("q", "Unknown", "When a Fomorian threatens Earth"),
        ];
        let data = ChartData::from_items(&items, Some(12), None);
        let r = data.resources.iter().find(|r| r.id == "r").unwrap();
        assert_eq!(r.regions.len(), 2);
        assert!(
            r.regions
                .iter()
                .all(|r| r.evidence == RegionEvidence::CatalogueLocation)
        );
        assert!(r.drops.is_empty());
        let t = data.resources.iter().find(|r| r.id == "t").unwrap();
        assert_eq!(
            t.regions,
            vec![ResourceRegion {
                region: 7,
                evidence: RegionEvidence::Conditional
            }]
        );
        assert!(
            data.resources
                .iter()
                .find(|r| r.id == "q")
                .unwrap()
                .regions
                .is_empty()
        );
    }
    #[test]
    fn node_highlights_require_exact_reward_source_and_unique_resource_name() {
        let items = [
            node("a", "A", "Earth", 2),
            resource("r", "Test", "Earth"),
            resource("d1", "Duplicate", "Earth"),
            resource("d2", "Duplicate", "Earth"),
        ];
        let row = |location: &str, scope| Source {
            location: location.into(),
            reward: "Test".into(),
            chance: Some(12.5),
            detail: String::new(),
            scope,
        };
        let cache = Index::from([
            (
                "test".into(),
                vec![
                    row("Earth/A (Defense), Rotation A", SourceScope::RewardRoll),
                    row("Earth/A (Enemy)", SourceScope::SourceRoll),
                    row("Mars/A (Defense)", SourceScope::RewardRoll),
                ],
            ),
            (
                "duplicate".into(),
                vec![row("Earth/A (Defense)", SourceScope::RewardRoll)],
            ),
        ]);
        let data = ChartData::from_items(&items, None, Some((&cache, 1)));
        assert_eq!(
            data.resources
                .iter()
                .find(|r| r.id == "r")
                .unwrap()
                .drops
                .len(),
            1
        );
        assert!(
            data.resources
                .iter()
                .filter(|r| r.id.starts_with('d'))
                .all(|r| r.drops.is_empty())
        );
        assert_eq!(data.drop_table_at, Some(1));
    }
    #[test]
    fn regional_resource_chips_hide_explicit_codex_bundles_without_merging_ids() {
        let nodes = chart_nodes(&[node("SolNode15", "Pacific", "Earth", 2)]);
        let regions = chart_regions(&nodes);
        let base = resource("base", "Salvage", "Earth");
        let mut hidden = resource("bundle", "Salvage", "Earth");
        hidden.data["excludeFromCodex"] = json!(true);
        let result = chart_resources(&[base, hidden], &nodes, &regions, None);
        let region = nodes[0].region;
        assert_eq!(result.len(), 2);
        assert!(
            result
                .iter()
                .find(|r| r.id == "base")
                .unwrap()
                .listed_in_region(region)
        );
        let hidden = result.iter().find(|r| r.id == "bundle").unwrap();
        assert!(!hidden.listed_in_region(region));
        assert!(hidden.guidance.is_some());
    }
}
