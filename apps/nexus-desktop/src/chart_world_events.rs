//! Read-only projection of the existing Worldstate snapshot onto exact catalogue nodes.
//! No request, refresh, account progress or inferred coordinates are involved.
use crate::{Nexus, i18n::choose, live_ui::world_word};
use gpui::{Div, div, prelude::*, px, rgb, rgba};
use nexus_domain::{
    live::{Snapshot, is_active, timestamp},
    star_chart::{ChartData, ChartNode, resolve_node},
};
use nexus_glass::Theme;
use serde_json::Value;
use std::collections::BTreeMap;

// Keep the same freshness boundary as the existing World view (10 min + 60 s).
const WORLD_TTL: i64 = 660;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Freshness {
    #[default]
    Unavailable,
    Fetched,
    Cached,
    RefreshFailed,
    Stale,
}
impl Freshness {
    fn current(self) -> bool {
        matches!(self, Self::Fetched | Self::Cached)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Kind {
    Fissure,
    VoidStorm,
    Invasion,
    Alert,
    Sortie,
    ArchonHunt,
    Arbitration,
    Kuva,
    Syndicate,
    Trader,
    SentientOutpost,
    Activity,
}
impl Kind {
    fn label(self) -> &'static str {
        match self {
            Self::Fissure => choose("Разлом", "Fissure"),
            Self::VoidStorm => choose("Шторм Бездны", "Void Storm"),
            Self::Invasion => choose("Вторжение", "Invasion"),
            Self::Alert => choose("Тревога", "Alert"),
            Self::Sortie => choose("Вылазка", "Sortie"),
            Self::ArchonHunt => choose("Архонтская охота", "Archon Hunt"),
            Self::Arbitration => choose("Арбитраж", "Arbitration"),
            Self::Kuva => choose("Кува", "Kuva"),
            Self::Syndicate => choose("Синдикат", "Syndicate"),
            Self::Trader => choose("Баро Ки’Тиир", "Baro Ki'Teer"),
            Self::SentientOutpost => choose("Аванпост Владеющих Разумом", "Sentient outpost"),
            Self::Activity => choose("Событие", "Event"),
        }
    }
    fn color(self, t: Theme) -> u32 {
        match self {
            Self::Fissure | Self::VoidStorm => t.accent,
            Self::Invasion => 0xd8a879,
            _ => 0x85beb3,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Marker {
    pub(crate) kind: Kind,
    pub(crate) node_id: String,
    pub(crate) region: u32,
    pub(crate) event_id: Option<String>,
    pub(crate) tier: Option<String>,
    pub(crate) detail: Option<String>,
    pub(crate) mission: Option<String>,
    pub(crate) modifier: Option<String>,
    pub(crate) step: Option<(usize, usize)>,
    pub(crate) expiry: Option<i64>,
    pub(crate) progress: Option<f64>,
    pub(crate) hard: bool,
}

#[derive(Default)]
pub(crate) struct Projection {
    pub(crate) freshness: Freshness,
    pub(crate) fetched_at: Option<i64>,
    pub(crate) server_at: Option<i64>,
    pub(crate) unmatched: usize,
    pub(crate) now: i64,
    nodes: BTreeMap<String, Vec<Marker>>,
    regions: BTreeMap<u32, usize>,
}
impl Projection {
    pub(crate) fn node(&self, id: &str) -> &[Marker] {
        self.nodes.get(id).map_or(&[], Vec::as_slice)
    }
    pub(crate) fn region_count(&self, region: u32) -> usize {
        self.regions.get(&region).copied().unwrap_or(0)
    }
    pub(crate) fn marker_count(&self) -> usize {
        self.nodes.values().map(Vec::len).sum()
    }
    /// Exact projected nodes in this region, earliest known expiry first.
    /// This does not resolve or infer any additional locations.
    pub(crate) fn region_nodes(&self, region: u32) -> Vec<(&str, &[Marker])> {
        let mut nodes: Vec<_> = self
            .nodes
            .iter()
            .filter(|(_, markers)| markers.first().is_some_and(|m| m.region == region))
            .map(|(id, markers)| (id.as_str(), markers.as_slice()))
            .collect();
        nodes.sort_by_key(|(id, markers)| {
            (
                markers
                    .iter()
                    .filter_map(|m| m.expiry)
                    .min()
                    .unwrap_or(i64::MAX),
                *id,
            )
        });
        nodes
    }

    pub(crate) fn current(&self) -> bool {
        self.freshness.current()
    }
    fn push(&mut self, marker: Marker) {
        let list = self.nodes.entry(marker.node_id.clone()).or_default();
        if list.contains(&marker) {
            return;
        }
        *self.regions.entry(marker.region).or_default() += 1;
        list.push(marker);
    }
}

fn text(value: &Value, key: &str) -> Option<String> {
    value[key]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}
fn read_active(entry: &Value, now: i64) -> bool {
    let activation_ok = entry
        .get("activation")
        .is_none_or(|a| a.is_null() || a.as_str().and_then(timestamp).is_some_and(|at| at <= now));
    is_active(entry, now) && activation_ok
}
fn invasion_active(entry: &Value, now: i64) -> bool {
    entry["completed"] == false
        && entry["expired"] != true
        && entry.get("activation").is_none_or(|a| {
            a.is_null() || a.as_str().and_then(timestamp).is_some_and(|at| at <= now)
        })
        && entry.get("expiry").is_none_or(|e| {
            e.is_null() || e.as_str().and_then(timestamp).is_some_and(|end| end > now)
        })
}

// Raw stable IDs (e.g. TauNode124) are allowed only if exactly one catalogue ID
// matches. Otherwise require an explicit region and exact localized/original node
// name; never use partial substring/name-only, proximity, or numeric inference.
fn resolve_reference<'a>(
    nodes: &'a [ChartNode],
    value: &str,
    area: Option<&str>,
) -> Option<&'a ChartNode> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    let mut ids = nodes.iter().filter(|n| n.id == value);
    if let Some(node) = ids.next() {
        if ids.next().is_some() {
            return None;
        }
        if let Some(area) = area {
            // Single-node resolver checks the explicit area's canonical identity.
            resolve_node(std::slice::from_ref(node), area, &node.name)?;
        }
        return Some(node);
    }
    if let Some((name, region)) = value.strip_suffix(')').and_then(|s| s.rsplit_once(" (")) {
        let node = resolve_node(nodes, region, name)?;
        if let Some(area) = area {
            resolve_node(std::slice::from_ref(node), area, &node.name)?;
        }
        Some(node)
    } else {
        resolve_node(nodes, area?, value)
    }
}

fn node_reference<'a>(
    nodes: &'a [ChartNode],
    key: Option<&str>,
    label: Option<&str>,
    area: Option<&str>,
) -> Option<&'a ChartNode> {
    if let Some(key) = key.filter(|s| !s.trim().is_empty()) {
        let node = resolve_reference(nodes, key, area)?;
        // nodeKey is the source's exact lookup identity. A conflicting independently
        // resolved display name indicates inconsistent data; do not mark either node.
        if label
            .and_then(|s| {
                resolve_reference(nodes, s, None).or_else(|| resolve_reference(nodes, s, area))
            })
            .is_some_and(|other| other.id != node.id)
        {
            return None;
        }
        Some(node)
    } else {
        resolve_reference(nodes, label?, area)
    }
}
fn node_fields(entry: &Value) -> (Option<&str>, Option<&str>, Option<&str>) {
    (
        entry["nodeKey"].as_str(),
        entry["node"].as_str(),
        entry["region"]
            .as_str()
            .or_else(|| entry["planet"].as_str()),
    )
}
fn has_reference(entry: &Value) -> bool {
    let (key, label, _) = node_fields(entry);
    key.is_some_and(|s| !s.trim().is_empty()) || label.is_some_and(|s| !s.trim().is_empty())
}

// Most timed world activities are their standard variants. Only a source's explicit
// hard=true can appear on Steel Path; missing fissure hard mode is ambiguous.
fn hard_mode(event: &Value, mission: &Value, require_explicit: bool) -> Option<bool> {
    fn field(value: &Value) -> Option<Option<bool>> {
        match value.get("isHard") {
            None | Some(Value::Null) => Some(None),
            Some(Value::Bool(v)) => Some(Some(*v)),
            Some(_) => None,
        }
    }
    match (field(event)?, field(mission)?) {
        (Some(a), Some(b)) if a != b => None,
        (Some(v), _) | (_, Some(v)) => Some(v),
        _ if require_explicit => None,
        _ => Some(false),
    }
}

struct Collector<'a> {
    data: &'a ChartData,
    steel: bool,
    result: Projection,
}
impl Collector<'_> {
    fn add(&mut self, kind: Kind, event: &Value, mission: &Value, step: Option<(usize, usize)>) {
        let Some(hard) = hard_mode(
            event,
            mission,
            matches!(kind, Kind::Fissure | Kind::VoidStorm),
        ) else {
            return;
        };
        if hard != self.steel || !has_reference(mission) {
            return;
        }
        let (key, label, area) = node_fields(mission);
        self.add_reference(kind, event, mission, step, hard, key, label, area);
    }
    #[allow(clippy::too_many_arguments)] // shared exact reference path for mission nodes, relay locations and node arrays
    fn add_reference(
        &mut self,
        kind: Kind,
        event: &Value,
        mission: &Value,
        step: Option<(usize, usize)>,
        hard: bool,
        key: Option<&str>,
        label: Option<&str>,
        area: Option<&str>,
    ) {
        let Some(node) = node_reference(&self.data.nodes, key, label, area) else {
            self.result.unmatched += 1;
            return;
        };
        let detail = match kind {
            Kind::Invasion => text(event, "desc"),
            Kind::Alert => text(mission, "description"),
            Kind::Sortie | Kind::ArchonHunt => text(event, "boss"),
            Kind::Syndicate => text(event, "syndicate"),
            Kind::Activity => text(event, "description").or_else(|| text(event, "tooltip")),
            _ => None,
        };
        self.result.push(Marker {
            kind,
            node_id: node.id.clone(),
            region: node.region,
            event_id: text(event, "id"),
            tier: text(event, "tier"),
            detail,
            mission: text(mission, "missionType").or_else(|| text(mission, "type")),
            modifier: text(mission, "modifier"),
            step,
            expiry: event["expiry"].as_str().and_then(timestamp),
            progress: if kind == Kind::Invasion {
                event["completion"]
                    .as_f64()
                    .filter(|n| n.is_finite() && (0.0..=100.0).contains(n))
            } else {
                None
            },
            hard,
        });
    }
    fn timed(&mut self, kind: Kind, event: &Value) {
        if !read_active(event, self.result.now) {
            return;
        }
        // Sortie/Hunt have a shared expiry with explicitly ordered mission nodes.
        if let Some(missions) = event["variants"]
            .as_array()
            .or_else(|| event["missions"].as_array())
            .filter(|v| !v.is_empty())
        {
            for (index, mission) in missions.iter().enumerate() {
                self.add(kind, event, mission, Some((index + 1, missions.len())));
            }
        } else if event["mission"].is_object() {
            self.add(kind, event, &event["mission"], None);
        } else {
            self.add(kind, event, event, None);
        }
    }
}

pub(crate) fn project(
    data: &ChartData,
    snapshot: Option<&Snapshot<Value>>,
    world_cached: bool,
    refresh_failed: bool,
    now: i64,
    steel: bool,
) -> Projection {
    let Some(snapshot) = snapshot else {
        return Projection {
            now,
            ..Default::default()
        };
    };
    let world = &snapshot.data;
    let server = world["timestamp"].as_str().and_then(timestamp);
    let stale = snapshot.stale(now, WORLD_TTL)
        || server.is_none_or(|s| {
            snapshot.fetched_at.saturating_sub(s) > 180
                || s > now.saturating_add(60)
                || s > snapshot.fetched_at.saturating_add(60)
                || snapshot.fetched_at > now.saturating_add(60)
                || now.saturating_sub(s) > WORLD_TTL
        });
    let mut c = Collector {
        data,
        steel,
        result: Projection {
            freshness: if stale {
                Freshness::Stale
            } else if refresh_failed {
                Freshness::RefreshFailed
            } else if world_cached {
                Freshness::Cached
            } else {
                Freshness::Fetched
            },
            fetched_at: Some(snapshot.fetched_at),
            server_at: server,
            now,
            ..Default::default()
        },
    };
    for event in world["fissures"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|e| read_active(e, now))
    {
        let kind = if event["isStorm"] == true {
            Kind::VoidStorm
        } else {
            Kind::Fissure
        };
        c.add(kind, event, event, None);
    }
    for event in world["invasions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|e| invasion_active(e, now))
    {
        c.add(Kind::Invasion, event, event, None);
    }
    for (key, kind) in [
        ("sortie", Kind::Sortie),
        ("archonHunt", Kind::ArchonHunt),
        ("arbitration", Kind::Arbitration),
        ("sentientOutposts", Kind::SentientOutpost),
    ] {
        if let Some(events) = world[key].as_array() {
            for event in events {
                c.timed(kind, event);
            }
        } else {
            c.timed(kind, &world[key]);
        }
    }
    for (key, kind) in [
        ("alerts", Kind::Alert),
        ("kuva", Kind::Kuva),
        ("events", Kind::Activity),
    ] {
        for event in world[key].as_array().into_iter().flatten() {
            c.timed(kind, event);
        }
    }
    for event in world["syndicateMissions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|e| read_active(e, now))
    {
        // Bounties without a named node aren't mission-node markers.
        if let Some(hard) = hard_mode(event, event, false).filter(|hard| *hard == steel) {
            for name in event["nodes"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .filter(|s| !s.trim().is_empty())
            {
                c.add_reference(
                    Kind::Syndicate,
                    event,
                    event,
                    None,
                    hard,
                    None,
                    Some(name),
                    None,
                );
            }
        }
    }
    let traders = world["voidTraders"]
        .as_array()
        .filter(|v| !v.is_empty())
        .map(Vec::as_slice)
        .unwrap_or_else(|| std::slice::from_ref(&world["voidTrader"]));
    for event in traders.iter().filter(|e| read_active(e, now)) {
        if let Some(hard) = hard_mode(event, event, false).filter(|hard| *hard == steel)
            && let Some(location) = event["location"].as_str().filter(|s| !s.trim().is_empty())
        {
            c.add_reference(
                Kind::Trader,
                event,
                event,
                None,
                hard,
                None,
                Some(location),
                None,
            );
        }
    }
    for markers in c.result.nodes.values_mut() {
        markers.sort_by(|a, b| {
            (a.kind, a.expiry, a.step, &a.event_id).cmp(&(b.kind, b.expiry, b.step, &b.event_id))
        });
    }
    c.result
}

pub(crate) fn projection(nexus: &Nexus, data: &ChartData) -> Projection {
    project(
        data,
        nexus.live.world.as_ref(),
        nexus.live.world_cached,
        nexus.live.world_error.is_some(),
        nexus_data_sync::live::now(),
        nexus.farm.steel_path,
    )
}

fn remaining(now: i64, end: i64) -> String {
    let secs = end.saturating_sub(now).max(0);
    format!("{:02}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
}
fn marker_label(marker: &Marker) -> String {
    marker.tier.as_deref().map_or_else(
        || marker.kind.label().to_owned(),
        |tier| format!("{} · {}", marker.kind.label(), world_word(tier)),
    )
}
fn freshness_label(state: Freshness) -> &'static str {
    match state {
        Freshness::Unavailable => choose("Снимок Мира недоступен", "World snapshot unavailable"),
        Freshness::Fetched => choose("Полученный снимок Мира", "Fetched World snapshot"),
        Freshness::Cached => choose("Сохранённый снимок Мира", "Cached World snapshot"),
        Freshness::RefreshFailed => choose(
            "Последний снимок Мира · обновление не удалось",
            "Last World snapshot · refresh failed",
        ),
        Freshness::Stale => choose(
            "Устаревший снимок Мира · доступность не подтверждена",
            "Stale World snapshot · availability unconfirmed",
        ),
    }
}

pub(crate) fn status(t: Theme, p: &Projection) -> Div {
    let mut line = format!(
        "{} · {} {}",
        freshness_label(p.freshness),
        choose("меток:", "markers:"),
        p.marker_count()
    );
    if let Some(at) = p.fetched_at {
        line.push_str(&format!(
            " · {} {} {}",
            choose("получен", "fetched"),
            p.now.saturating_sub(at).max(0) / 60,
            choose("мин назад", "min ago")
        ));
    }
    if let Some(at) = p.server_at {
        line.push_str(&format!(
            " · {} {} {}",
            choose("данные:", "source age:"),
            p.now.saturating_sub(at).max(0) / 60,
            choose("мин", "min")
        ));
    }
    if p.unmatched > 0 {
        line.push_str(&format!(
            " · {} {}",
            choose("Без узла:", "Unmatched:"),
            p.unmatched
        ));
    }
    div()
        .text_xs()
        .text_color(rgb(if p.freshness.current() {
            t.muted
        } else {
            t.accent
        }))
        .child(line)
}

pub(crate) fn node_badges(t: Theme, p: &Projection, id: &str) -> Div {
    let markers = p.node(id);
    let mut row = div().flex().flex_wrap().gap_1().items_center();
    for marker in markers.iter().take(3) {
        let color = if p.freshness.current() {
            marker.kind.color(t)
        } else {
            t.muted
        };
        row = row.child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .rounded(px(4.))
                .px_1()
                .py_1()
                .border_1()
                .border_color(rgba((color << 8) | 0x45))
                .bg(rgba((color << 8) | 0x0c))
                .text_xs()
                .text_color(rgb(color))
                .child(marker_label(marker)),
        );
    }
    if markers.len() > 3 {
        row = row.child(
            div()
                .text_xs()
                .text_color(rgb(t.muted))
                .child(format!("+{}", markers.len() - 3)),
        );
    }
    row
}

pub(crate) fn legend(t: Theme) -> Div {
    let mut row = div().flex().flex_wrap().gap_2();
    for (kind, label) in [
        (
            Kind::Fissure,
            choose("Разломы / штормы", "Fissures / storms"),
        ),
        (Kind::Invasion, choose("Вторжения", "Invasions")),
        (Kind::Alert, choose("Другие события", "Other activities")),
    ] {
        row = row.child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(div().size(px(8.)).rounded_full().bg(rgb(kind.color(t))))
                .child(div().text_xs().text_color(rgb(t.foreground)).child(label)),
        );
    }
    row.child(div().text_xs().text_color(rgb(t.muted)).child(choose(
        "Серые метки — старый снимок; доступность не подтверждена.",
        "Grey markers: old snapshot; availability unconfirmed.",
    )))
}

pub(crate) fn node_details(t: Theme, p: &Projection, id: &str) -> Div {
    let markers = p.node(id);
    if markers.is_empty() {
        return div();
    }
    let mut root = div()
        .flex()
        .flex_col()
        .gap_2()
        .pt_2()
        .border_t_1()
        .border_color(rgba(t.border))
        .child(
            div()
                .text_sm()
                .child(choose("События на узле", "Events at this node")),
        )
        .child(
            div()
                .text_xs()
                .text_color(rgb(t.muted))
                .child(freshness_label(p.freshness)),
        );
    for marker in markers {
        let color = if p.freshness.current() {
            marker.kind.color(t)
        } else {
            t.muted
        };
        let mut line = marker_label(marker);
        if let Some((index, total)) = marker.step {
            line.push_str(&format!(" · {index}/{total}"));
        }
        if marker.hard {
            line.push_str(&format!(" · {}", choose("Стальной путь", "Steel Path")));
        }
        let mut card = div()
            .flex()
            .flex_col()
            .gap_1()
            .rounded(px(8.))
            .border_1()
            .border_color(rgba(t.border))
            .p_2()
            .child(div().text_color(rgb(color)).text_sm().child(line));
        let detail = [
            marker.detail.as_deref(),
            marker.mission.as_deref(),
            marker.modifier.as_deref(),
        ]
        .into_iter()
        .flatten()
        .map(world_word)
        .collect::<Vec<_>>()
        .join(" · ");
        if !detail.is_empty() {
            card = card.child(div().text_xs().text_color(rgb(t.muted)).child(detail));
        }
        if let Some(end) = marker.expiry {
            card = card.child(div().text_xs().text_color(rgb(t.muted)).child(format!(
                "{} {}",
                choose("До окончания (по снимку):", "Until expiry (snapshot):"),
                remaining(p.now, end)
            )));
        } else {
            card = card.child(div().text_xs().text_color(rgb(t.muted)).child(choose(
                "Время окончания не указано источником",
                "Source does not provide an end time",
            )));
        }
        if let Some(progress) = marker.progress {
            card = card.child(div().text_xs().text_color(rgb(color)).child(format!(
                "{} {progress:.1}%",
                choose("Ход вторжения:", "Invasion progress:")
            )));
        }
        root = root.child(card);
    }
    root
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    const NOW: i64 = 1_798_104_000;
    fn node(id: &str, region: u32, area: &str, ru: &str, name: &str) -> ChartNode {
        ChartNode {
            id: id.into(),
            region,
            region_en: area.into(),
            region_ru: ru.into(),
            name: name.into(),
            name_ru: name.into(),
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
    fn chart() -> ChartData {
        ChartData {
            nodes: vec![
                node("SolNode1", 1, "Mars", "Марс", "Olympus"),
                node("SolNode2", 2, "Venus", "Венера", "Olympus"),
                node("TauNode124", 3, "Tau", "Тау", "Test Tau"),
                node("SolNode5", 1, "Mars", "Марс", "Twin"),
                node("SolNode6", 1, "Mars", "Марс", "Twin"),
            ],
            ..Default::default()
        }
    }
    fn stamp(unix: i64) -> String {
        nexus_domain::foundry::utc(unix)
    }
    fn snapshot(data: Value) -> Snapshot<Value> {
        let mut data = data;
        data["timestamp"] = stamp(NOW - 30).into();
        Snapshot {
            fetched_at: NOW - 10,
            data,
        }
    }
    #[test]
    fn exact_region_or_stable_id_only_and_conflicting_labels_rejected() {
        let data = chart();
        assert_eq!(
            resolve_reference(&data.nodes, "Olympus (Mars)", None)
                .unwrap()
                .id,
            "SolNode1"
        );
        assert_eq!(
            resolve_reference(&data.nodes, "Olympus (Венера)", None)
                .unwrap()
                .id,
            "SolNode2"
        );
        assert_eq!(
            resolve_reference(&data.nodes, "TauNode124", None)
                .unwrap()
                .region,
            3
        );
        assert!(resolve_reference(&data.nodes, "Olympus", None).is_none());
        assert!(resolve_reference(&data.nodes, "Olympus (Earth)", None).is_none());
        assert!(resolve_reference(&data.nodes, "Oly (Mars)", None).is_none());
        assert!(resolve_reference(&data.nodes, "Twin (Mars)", None).is_none());
        assert!(resolve_reference(&data.nodes, "TauNode124", Some("Mars")).is_none());
        assert!(
            node_reference(&data.nodes, Some("SolNode1"), Some("Olympus (Venus)"), None).is_none()
        );
        assert!(
            node_reference(
                &data.nodes,
                Some("SolNode1"),
                Some("Olympus (Venus)"),
                Some("Mars")
            )
            .is_none()
        );
    }
    #[test]
    fn projects_only_active_path_and_exact_nodes() {
        let expiry = stamp(NOW + 300);
        let old = stamp(NOW - 1);
        let activation = stamp(NOW - 60);
        let s = snapshot(json!({"fissures":[
            {"id":"a","nodeKey":"Olympus (Mars)","activation":activation,"expiry":expiry,"isHard":false,"tier":"Lith"},
            {"id":"b","node":"TauNode124","expiry":expiry,"isHard":true,"tier":"Omnia"},
            {"id":"c","node":"Olympus (Venus)","expiry":old,"isHard":false},
            {"id":"d","node":"Twin (Mars)","expiry":expiry,"isHard":false},
            {"id":"e","node":"Olympus (Mars)","expiry":expiry},
            {"id":"f","node":"Olympus (Mars)","expiry":expiry,"activation":stamp(NOW+1),"isHard":false}
        ],"invasions":[
            {"id":"i","node":"Olympus (Venus)","completed":false,"completion":18.3,"activation":activation},
            {"id":"j","node":"Olympus (Mars)","completed":true,"completion":100}
        ]}));
        let normal = project(&chart(), Some(&s), false, false, NOW, false);
        assert_eq!(normal.freshness, Freshness::Fetched);
        assert_eq!(normal.marker_count(), 2);
        assert_eq!(normal.unmatched, 1);
        assert_eq!(normal.node("SolNode1")[0].tier.as_deref(), Some("Lith"));
        assert_eq!(normal.node("SolNode2")[0].progress, Some(18.3));
        assert_eq!(normal.node("SolNode2")[0].expiry, None);
        assert_eq!(normal.region_count(2), 1);
        assert_eq!(
            normal
                .region_nodes(1)
                .iter()
                .map(|(id, _)| *id)
                .collect::<Vec<_>>(),
            vec!["SolNode1"]
        );
        assert_eq!(
            normal
                .region_nodes(2)
                .iter()
                .map(|(id, _)| *id)
                .collect::<Vec<_>>(),
            vec!["SolNode2"]
        );
        assert!(normal.region_nodes(3).is_empty());
        let steel = project(&chart(), Some(&s), false, false, NOW, true);
        assert_eq!(steel.marker_count(), 1);
        assert_eq!(steel.node("TauNode124")[0].tier.as_deref(), Some("Omnia"));
        assert!(steel.region_nodes(1).is_empty());
        assert_eq!(steel.region_nodes(3)[0].0, "TauNode124");
    }
    #[test]
    fn multi_mission_events_inherit_expiry_and_stale_remains_qualified() {
        let expiry = stamp(NOW + 3600);
        let mut s = snapshot(
            json!({"sortie":{"id":"s","expiry":expiry,"boss":"Tyl Regor","variants":[{"node":"Olympus (Mars)","missionType":"Defense"},{"node":"Olympus (Venus)","missionType":"Rescue"}]},"alerts":[{"id":"a","expiry":expiry,"mission":{"node":"TauNode124","type":"Survival","description":"Gift From The Lotus"}}]}),
        );
        let p = project(&chart(), Some(&s), true, false, NOW, false);
        assert_eq!(p.freshness, Freshness::Cached);
        assert_eq!(p.marker_count(), 3);
        assert_eq!(p.node("SolNode2")[0].step, Some((2, 2)));
        assert_eq!(p.node("SolNode2")[0].expiry, Some(NOW + 3600));
        assert_eq!(p.node("TauNode124")[0].kind, Kind::Alert);
        assert_eq!(
            project(&chart(), Some(&s), false, true, NOW, false).freshness,
            Freshness::RefreshFailed
        );
        assert_eq!(
            project(&chart(), None, false, false, NOW, false).freshness,
            Freshness::Unavailable
        );
        // The transfer is under TTL, but the upstream event clock is already expired.
        s.fetched_at = NOW - 550;
        s.data["timestamp"] = stamp(NOW - 661).into();
        assert_eq!(
            project(&chart(), Some(&s), false, false, NOW, false).freshness,
            Freshness::Stale
        );
        s.fetched_at = NOW - 661;
        s.data["timestamp"] = stamp(NOW - 700).into();
        let old = project(&chart(), Some(&s), true, true, NOW, false);
        assert_eq!(old.freshness, Freshness::Stale);
        assert_eq!(old.marker_count(), 3);
        assert_eq!(
            project(&chart(), Some(&s), true, true, NOW + 3601, false).marker_count(),
            0
        );
        assert_eq!(
            project(&chart(), Some(&s), true, true, NOW, true).marker_count(),
            0
        );
    }
}
