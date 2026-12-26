//! Approximate, independently measured live-game screen positions (2026-12-25).
//! These values are not exported coordinates, progression rules or new edges.
//! Region and exact catalogue identity must agree before a point is used.
use super::topology::ReferenceNode;
use nexus_domain::star_chart::ChartNode;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

pub(super) type Point = (f32, f32);
pub(super) type Rect = (f32, f32, f32, f32);

#[derive(Debug, Deserialize)]
struct Marker {
    name: String,
    point: [f32; 2],
    label: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Region {
    center: [f32; 2],
    radius: f32,
    nodes: BTreeMap<String, Marker>,
    refs: BTreeMap<String, Marker>,
    landmarks: BTreeMap<String, Marker>,
}

#[derive(Default, Debug, Deserialize)]
struct Snapshot {
    regions: BTreeMap<String, Region>,
}

fn snapshot() -> &'static Snapshot {
    static SNAPSHOT: OnceLock<Snapshot> = OnceLock::new();
    SNAPSHOT.get_or_init(|| {
        serde_json::from_str(include_str!("star_chart_positions.json")).unwrap_or_default()
    })
}

/// Visible non-catalogue landmarks are informational only; none create an edge.
pub(super) fn landmarks(region: &str) -> Vec<ReferenceNode> {
    snapshot()
        .regions
        .get(region)
        .into_iter()
        .flat_map(|spec| &spec.landmarks)
        .map(|(id, m)| ReferenceNode {
            id: id.clone(),
            name: m.name.clone(),
            region: region.to_owned(),
            kind: "landmark".into(),
            target_id: None,
        })
        .collect()
}

pub(super) fn reference_label(region: &str, reference: &ReferenceNode) -> String {
    snapshot()
        .regions
        .get(region)
        .and_then(|spec| spec.refs.get(&reference.id))
        .filter(|m| m.name == reference.name)
        .and_then(|m| m.label.clone())
        .unwrap_or_else(|| reference.name.clone())
}

#[derive(Debug)]
pub(super) struct ObservedLayout {
    pub world: Point,
    pub planet: Point,
    pub radius: f32,
    /// Centers in the same order as the requested IDs.
    pub centers: Vec<Point>,
    pub matched: BTreeSet<String>,
    /// Unmeasured catalogue identities are placed in a separate labelled strip.
    pub fallback_top: Option<f32>,
}

pub(super) fn layout(
    region: &str,
    ids: &[String],
    nodes: &[&ChartNode],
    references: &[ReferenceNode],
) -> Option<ObservedLayout> {
    let spec = snapshot().regions.get(region)?;
    let mut measured: BTreeMap<&str, [f32; 2]> = BTreeMap::new();
    for node in nodes {
        if node.region_en == region
            && let Some(m) = spec.nodes.get(&node.id)
            && m.name == node.name
        {
            measured.insert(&node.id, m.point);
        }
    }
    if measured.is_empty() {
        return None;
    }
    for reference in references {
        let marker = spec
            .refs
            .get(&reference.id)
            .or_else(|| spec.landmarks.get(&reference.id));
        if let Some(marker) = marker
            && marker.name == reference.name
        {
            measured.insert(&reference.id, marker.point);
        }
    }
    let [cx, cy] = spec.center;
    let r = spec.radius;
    let padding = 110.;
    let mut min_x = cx - r * 1.12;
    let mut min_y = cy - r * 1.12;
    let mut max_x = cx + r * 1.12;
    let mut max_y = cy + r * 1.12;
    for id in ids {
        if let Some([x, y]) = measured.get(id.as_str()) {
            min_x = min_x.min(*x);
            min_y = min_y.min(*y);
            max_x = max_x.max(*x);
            max_y = max_y.max(*y);
        }
    }
    min_x -= padding;
    min_y -= padding;
    max_x += padding;
    max_y += padding;
    let scale = (1000. / (max_x - min_x)).min(620. / (max_y - min_y));
    let transform = |[x, y]: [f32; 2]| ((x - min_x) * scale, (y - min_y) * scale);
    let width = ((max_x - min_x) * scale).max(480.);
    let height = (max_y - min_y) * scale;
    let needed = ids
        .iter()
        .filter(|id| !measured.contains_key(id.as_str()))
        .count();
    let columns = ((width / 150.) as usize).max(2);
    let fallback_top = (needed > 0).then_some(height + 10.);
    let mut next = 0;
    let centers = ids
        .iter()
        .map(|id| {
            if let Some(&p) = measured.get(id.as_str()) {
                transform(p)
            } else {
                let col = next % columns;
                let row = next / columns;
                next += 1;
                (
                    (col as f32 + 0.5) * width / columns as f32,
                    height + 48. + row as f32 * 52.,
                )
            }
        })
        .collect();
    Some(ObservedLayout {
        world: (
            width,
            height
                + if needed > 0 {
                    44. + needed.div_ceil(columns) as f32 * 52.
                } else {
                    0.
                },
        ),
        planet: transform(spec.center),
        radius: spec.radius * scale,
        centers,
        matched: measured.keys().map(|&id| id.to_owned()).collect(),
        fallback_top,
    })
}

pub(super) fn glyph_size(z: f32) -> f32 {
    (16. * z).clamp(10., 22.)
}
pub(super) fn label_font(z: f32) -> f32 {
    (13. * z).clamp(10., 15.)
}

fn overlap(a: Rect, b: Rect) -> bool {
    a.0 < b.0 + b.2 && a.0 + a.2 > b.0 && a.1 < b.1 + b.3 && a.1 + a.3 > b.1
}

/// Layout text independently from mission anchors so no label can move a node
/// or cover another node. At extreme zoom some labels may be omitted; glyphs
/// remain accessible, with the full name available via hover and inspector.
pub(super) fn labels(
    world: Point,
    z: f32,
    items: &[(String, Point, String)],
    selected: Option<&str>,
) -> BTreeMap<String, Rect> {
    let font = label_font(z);
    let side = glyph_size(z);
    let d = side / 2. + 3.;
    let h = font + 5.;
    let mut occupied = items
        .iter()
        .map(|(_, (x, y), _)| (x * z - side / 2., y * z - side / 2., side, side))
        .collect::<Vec<_>>();
    let mut result = BTreeMap::new();
    let mut order = items.iter().collect::<Vec<_>>();
    order.sort_by_key(|(id, _, label)| {
        (
            selected != Some(id.as_str()),
            std::cmp::Reverse(label.chars().count()),
        )
    });
    for (id, (x, y), label) in order {
        let x = x * z;
        let y = y * z;
        let w = (label.chars().count() as f32 * font * 0.64 + 9.).clamp(24., 195.);
        let candidates = [
            (x + d, y - h / 2.),
            (x - d - w, y - h / 2.),
            (x - w / 2., y + d),
            (x - w / 2., y - d - h),
            (x + d, y - d - h),
            (x + d, y + d),
            (x - d - w, y - d - h),
            (x - d - w, y + d),
        ];
        for (u, v) in candidates {
            let rect = (u, v, w, h);
            let padded = (u - 1., v - 1., w + 2., h + 2.);
            if u >= 0.
                && v >= 0.
                && u + w <= world.0 * z
                && v + h <= world.1 * z
                && occupied.iter().all(|other| !overlap(*other, padded))
            {
                occupied.push(rect);
                result.insert(id.clone(), rect);
                break;
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn observed_map_covers_21_regions_and_258_exact_catalogue_ids() {
        let regions = &snapshot().regions;
        assert_eq!(regions.len(), 21);
        assert_eq!(regions.values().map(|r| r.nodes.len()).sum::<usize>(), 258);
        assert_eq!(regions.values().map(|r| r.refs.len()).sum::<usize>(), 48);
        assert_eq!(
            regions.values().map(|r| r.landmarks.len()).sum::<usize>(),
            12
        );
        for (region, spec) in regions {
            for (id, marker) in spec.refs.iter().chain(&spec.landmarks) {
                assert_eq!(id, &format!("observed:{region}:{}", marker.name));
                assert!(!spec.nodes.contains_key(id));
            }
            assert!(spec.refs.keys().all(|id| !spec.landmarks.contains_key(id)));
        }
        let perita = &regions["Perita"];
        assert!(perita.nodes["TauNode151"].point[0] < perita.center[0]);
        assert!(perita.nodes["TauNode153"].point[0] > perita.center[0]);
        assert!(perita.nodes["TauNode151"].point[1] > perita.nodes["TauNode155"].point[1]);
        assert!(
            perita
                .landmarks
                .contains_key("observed:Perita:World-Seeder Oasis")
        );
        assert!(
            regions
                .values()
                .all(|r| r.radius > 0. && !r.nodes.is_empty())
        );
        assert_eq!(regions["Earth"].nodes["SolNode27"].point, [829., 519.]);
        assert_eq!(regions["Perita"].nodes["TauNode151"].point, [510., 645.]);
        assert!(!regions.contains_key("Fornax"));
    }

    #[test]
    fn label_candidates_never_overlap_anchors_or_each_other() {
        let items = (0..20)
            .map(|i| {
                (
                    format!("id{i}"),
                    (80. + (i % 5) as f32 * 35., 70. + (i / 5) as f32 * 42.),
                    format!("Mission {i}"),
                )
            })
            .collect::<Vec<_>>();
        for z in [0.3, 0.7, 1., 2.4] {
            let result = labels((430., 280.), z, &items, Some("id9"));
            assert!(!result.is_empty());
            let side = glyph_size(z);
            for (i, &rect) in result.values().enumerate() {
                assert!(
                    result
                        .values()
                        .skip(i + 1)
                        .all(|other| !overlap(rect, *other))
                );
                assert!(items.iter().all(|(_, (x, y), _)| !overlap(
                    rect,
                    (x * z - side / 2., y * z - side / 2., side, side)
                )));
            }
        }
    }
}
