//! Interactive star chart with independently measured screen positions where verified.
//! No game-asset map or inferred edges; unmeasured geometry remains schematic.
#[path = "star_chart_positions.rs"]
mod positions;
#[path = "star_chart_topology.rs"]
mod topology;
use crate::{
    Nexus, STAR_CHART_SECTION,
    design_ui::{button, panel, tab},
    i18n::{child as tr, choose},
};
use gpui::{Context, Div, ScrollHandle, div, prelude::*, px, rgb, rgba};
use nexus_data_sync::Command;
use nexus_domain::{
    acquisition::{self, SourceScope},
    catalog::normalize,
    farm::Access,
    star_chart::{
        ChartData, ChartNode, ChartRegion, ChartResource, NODE_LABEL_SOURCE, RegionEvidence,
        RegionGroup,
    },
};
use nexus_glass::{THEMES, Theme};

struct MapMarkerTooltip(String, Theme);
impl gpui::Render for MapMarkerTooltip {
    fn render(&mut self, _: &mut gpui::Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
        div()
            .max_w(px(280.))
            .p_2()
            .rounded_md()
            .bg(rgb(self.1.surface >> 8))
            .text_color(rgb(self.1.foreground))
            .border_1()
            .border_color(rgba(self.1.border))
            .text_sm()
            .child(self.0.clone())
    }
}

const NODE_PAGE: usize = 24;
const RESOURCE_PAGE: usize = 16;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SearchKind {
    #[default]
    Nodes,
    Resources,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum AccessFilter {
    #[default]
    All,
    Open,
    Unknown,
    Locked,
}
impl AccessFilter {
    const ALL: [Self; 4] = [Self::All, Self::Open, Self::Unknown, Self::Locked];
    fn matches(self, access: &Access) -> bool {
        matches!(
            (self, access),
            (Self::All, _)
                | (Self::Open, Access::Open)
                | (Self::Unknown, Access::Unknown)
                | (Self::Locked, Access::Locked)
        )
    }
    fn label(self) -> &'static str {
        match self {
            Self::All => choose("Все", "All"),
            Self::Open => choose("Доступные", "Open"),
            Self::Unknown => choose("Не отмечены", "Unmarked"),
            Self::Locked => choose("Закрытые", "Locked"),
        }
    }
}

pub(crate) struct StarChartState {
    pub(crate) data: Option<ChartData>,
    generation: u64,
    loading: bool,
    reload_after: bool,
    error: Option<String>,
    pub(crate) query: String,
    pub(crate) kind: SearchKind,
    pub(crate) access_filter: AccessFilter,
    pub(crate) events_only: bool,
    pub(crate) group: RegionGroup,
    pub(crate) region: Option<u32>,
    pub(crate) selected_node: Option<String>,
    pub(crate) resource: Option<String>,
    pub(crate) node_offset: usize,
    pub(crate) resource_offset: usize,
    pub(crate) map_scroll: ScrollHandle,
    measured_view: Option<Extent>,
    pub(crate) inspector_scroll: ScrollHandle,
    pub(crate) node_scroll: ScrollHandle,
    pub(crate) rewards_scroll: ScrollHandle,
    pub(crate) rewards_tab: bool,
    pub(crate) relic_rewards_only: bool,
    pub(crate) legend_open: bool,
    pub(crate) inspector_open: bool,
    pub(crate) filters_open: bool,
    pub(crate) cameras: [MapCamera; 3],
    pub(crate) region_cameras: std::collections::BTreeMap<u32, MapCamera>,
    pub(crate) map_region: Option<u32>,
    pub(crate) map_drag: Option<(gpui::MouseButton, gpui::Point<gpui::Pixels>)>,
}
impl Default for StarChartState {
    fn default() -> Self {
        Self {
            data: None,
            generation: 0,
            loading: false,
            reload_after: false,
            error: None,
            query: String::new(),
            kind: SearchKind::Nodes,
            access_filter: AccessFilter::All,
            events_only: false,
            group: RegionGroup::Origin,
            region: None,
            selected_node: None,
            resource: None,
            node_offset: 0,
            resource_offset: 0,
            map_scroll: ScrollHandle::new(),
            measured_view: None,
            inspector_scroll: ScrollHandle::new(),
            node_scroll: ScrollHandle::new(),
            rewards_scroll: ScrollHandle::new(),
            rewards_tab: false,
            relic_rewards_only: false,
            legend_open: false,
            inspector_open: false,
            filters_open: false,
            cameras: [MapCamera::default(); 3],
            region_cameras: Default::default(),
            map_region: None,
            map_drag: None,
        }
    }
}

// Pan the remaining extent instead of shrinking system labels below legibility.
const MIN_CHART_ZOOM: f32 = 0.30;
fn fitted_zoom(width: f32, height: f32, board_width: f32, board_height: f32) -> f32 {
    if width <= 0. || height <= 0. || board_width <= 0. || board_height <= 0. {
        return 1.;
    }
    (width / board_width)
        .min(height / board_height)
        .clamp(MIN_CHART_ZOOM, 1.)
}
const MAX_CHART_ZOOM: f32 = 2.4;

fn camera_index(group: RegionGroup) -> usize {
    match group {
        RegionGroup::Origin => 0,
        RegionGroup::Special => 1,
        RegionGroup::Tau => 2,
    }
}

/// Screen-space camera with a stored world-space center. Each region group has
/// its own camera so a return from Tau does not change the Origin view.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct MapCamera {
    zoom: Option<f32>,
    center: Option<(f32, f32)>,
}
type Extent = (f32, f32);

fn axis_pan_bounds(view: f32, board: f32) -> (f32, f32) {
    // At most a small overscan beyond either edge, to keep useful zoom anchoring
    // near the edge without ever letting the entire scene be dragged away.
    let margin = (view * 0.18).min(72.);
    let spare = view - board;
    (spare.min(0.) - margin, spare.max(0.) + margin)
}
fn clamp_origin(origin: Extent, view: Extent, world: Extent, zoom: f32) -> Extent {
    let (xmin, xmax) = axis_pan_bounds(view.0, world.0 * zoom);
    let (ymin, ymax) = axis_pan_bounds(view.1, world.1 * zoom);
    (origin.0.clamp(xmin, xmax), origin.1.clamp(ymin, ymax))
}
impl MapCamera {
    fn resolved(self, view: Extent, world: Extent) -> (f32, Extent) {
        let zoom = self
            .zoom
            .unwrap_or_else(|| fitted_zoom(view.0, view.1, world.0, world.1));
        let center = self.center.unwrap_or((world.0 / 2., world.1 / 2.));
        let origin = clamp_origin(
            (view.0 / 2. - center.0 * zoom, view.1 / 2. - center.1 * zoom),
            view,
            world,
            zoom,
        );
        (zoom, origin)
    }
    fn set_origin(&mut self, zoom: f32, origin: Extent, view: Extent, world: Extent) {
        let origin = clamp_origin(origin, view, world, zoom);
        self.zoom = Some(zoom);
        self.center = Some((
            (view.0 / 2. - origin.0) / zoom,
            (view.1 / 2. - origin.1) / zoom,
        ));
    }
    fn zoom_at(&mut self, factor: f32, anchor: Extent, view: Extent, world: Extent) {
        if factor <= 0. || !factor.is_finite() {
            return;
        }
        let (zoom, origin) = self.resolved(view, world);
        let next = (zoom * factor).clamp(MIN_CHART_ZOOM, MAX_CHART_ZOOM);
        if (next - zoom).abs() < 0.0001 {
            return;
        }
        let ratio = next / zoom;
        let anchor = (anchor.0.clamp(0., view.0), anchor.1.clamp(0., view.1));
        self.set_origin(
            next,
            (
                anchor.0 - (anchor.0 - origin.0) * ratio,
                anchor.1 - (anchor.1 - origin.1) * ratio,
            ),
            view,
            world,
        );
    }
    fn pan_by(&mut self, delta: Extent, view: Extent, world: Extent) {
        let (zoom, origin) = self.resolved(view, world);
        self.set_origin(zoom, (origin.0 + delta.0, origin.1 + delta.1), view, world);
    }
}
const ORIGIN_SLOTS: [(&str, f32, f32); 18] = [
    // Live 2026-12-25 overview centers, scaled and nudged for readable labels.
    // These are UI positions; not navigational coordinates or adjacency.
    ("Sedna", 540., 10.),
    ("Ceres", 406., 135.),
    ("Phobos", 750., 90.),
    ("Deimos", 583., 201.),
    ("Mars", 709., 188.),
    ("Eris Mortem", 876., 168.),
    ("Void", 8., 310.),
    ("Europa", 142., 288.),
    ("Jupiter", 268., 301.),
    ("Earth", 694., 304.),
    ("Pluto", 1018., 304.),
    ("Mercury", 457., 377.),
    ("Venus", 604., 437.),
    ("Saturn", 343., 491.),
    ("Uranus", 539., 588.),
    ("Neptune", 864., 526.),
    ("Lua", 820., 304.),
    ("Kuva Fortress", 134., 386.),
];
fn overview_marker_height(z: f32) -> f32 {
    92. * z
}
fn region_marker_height(z: f32) -> f32 {
    52. * z
}
const REGION_MARKER_W: f32 = 192.;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MapScene {
    System(RegionGroup),
    Region(u32),
}
impl StarChartState {
    fn camera(&self, scene: MapScene) -> MapCamera {
        match scene {
            MapScene::System(group) => self.cameras[camera_index(group)],
            MapScene::Region(id) => self.region_cameras.get(&id).copied().unwrap_or_default(),
        }
    }
    fn camera_mut(&mut self, scene: MapScene) -> &mut MapCamera {
        match scene {
            MapScene::System(group) => &mut self.cameras[camera_index(group)],
            MapScene::Region(id) => self.region_cameras.entry(id).or_default(),
        }
    }
}

struct MapLayout {
    guide: Extent,
    world: Extent,
    positions: Vec<Extent>,
}
impl MapLayout {
    fn compact(group: RegionGroup, regions: &[&ChartRegion]) -> Self {
        if group == RegionGroup::Tau {
            let positions = regions
                .iter()
                .enumerate()
                .map(|(i, r)| match r.name_en.as_str() {
                    "Fornax" => (580., 60.),
                    "Perita" => (405., 112.),
                    _ => (12. + (i % 5) as f32 * 146., 220. + (i / 5) as f32 * 100.),
                })
                .collect::<Vec<_>>();
            let height = positions.iter().map(|p| p.1 + 100.).fold(220., f32::max);
            return Self {
                guide: (780., 220.),
                world: (780., height),
                positions,
            };
        }
        let columns = if group == RegionGroup::Origin { 6 } else { 4 };
        let width = if group == RegionGroup::Origin {
            960.
        } else {
            624.
        };
        let height = (regions.len().div_ceil(columns) as f32 * 100. + 10.).max(200.);
        let ordered = if group == RegionGroup::Origin {
            let mut rows = regions.iter().enumerate().collect::<Vec<_>>();
            rows.sort_by_key(|(_, r)| {
                ORIGIN_SLOTS
                    .iter()
                    .position(|(name, _, _)| *name == r.name_en)
                    .unwrap_or(usize::MAX)
            });
            rows
        } else {
            regions.iter().enumerate().collect::<Vec<_>>()
        };
        let mut positions = vec![(0., 0.); regions.len()];
        for (i, (index, _)) in ordered.into_iter().enumerate() {
            let row = i / columns;
            let col = i % columns;
            let stride = width / columns as f32;
            positions[index] = (
                col as f32 * stride + (stride - 120.) / 2.,
                5. + row as f32 * 100.,
            );
        }
        Self {
            guide: (width, height),
            world: (width, height),
            positions,
        }
    }
    fn for_regions(group: RegionGroup, regions: &[&ChartRegion]) -> Self {
        let origin = group == RegionGroup::Origin;
        let guide = if origin {
            (1150., 690.)
        } else if group == RegionGroup::Tau {
            (780., 420.)
        } else {
            (624., 260.)
        };
        let columns: usize = if origin { 6 } else { 4 };
        let mut extra = 0;
        let positions = regions
            .iter()
            .enumerate()
            .map(|(index, region)| {
                let fixed = if origin {
                    ORIGIN_SLOTS
                        .iter()
                        .find(|(name, _, _)| *name == region.name_en)
                        .map(|(_, x, y)| (*x, *y))
                } else if group == RegionGroup::Tau {
                    // Both known Tau regions flank the hub; future ones use a separate row.
                    match region.name_en.as_str() {
                        "Fornax" => Some((582., 205.)),
                        "Perita" => Some((404., 305.)),
                        _ => None,
                    }
                } else {
                    [(72., 38.), (432., 38.), (72., 152.), (432., 152.)]
                        .get(index)
                        .copied()
                };
                fixed.unwrap_or_else(|| {
                    let p = (
                        12. + (extra % columns) as f32 * if origin { 140. } else { 150. },
                        guide.1 + 12. + (extra / columns) as f32 * 112.,
                    );
                    extra += 1;
                    p
                })
            })
            .collect();
        Self {
            guide,
            world: (guide.0, guide.1 + extra.div_ceil(columns) as f32 * 112.),
            positions,
        }
    }
}

struct RegionLayout {
    world: Extent,
    planet: Extent,
    radius: f32,
    positions: Vec<Extent>,
}
impl RegionLayout {
    /// Orbit of label slots around the body. Geometry is schematic, order
    /// follows only verified topology. Adjacent slots never overlap.
    fn orbit(count: usize) -> Self {
        if count < 5 {
            return Self::for_nodes(count, false);
        }
        let row = if count >= 14 { 3 } else { 2 };
        let remainder = count - 2 * row;
        let right = remainder.div_ceil(2);
        let left = remainder - right;
        let width = 960.;
        let height = ((right.max(left).saturating_sub(1)) as f32 * 64. + 224.).max(440.);
        let mut positions = Vec::with_capacity(count);
        let top_x = |i: usize| width * (i + 1) as f32 / (row + 1) as f32 - REGION_MARKER_W / 2.;
        for i in 0..row {
            positions.push((top_x(i), 18.));
        }
        let side_y = |i: usize, n: usize| {
            if n <= 1 {
                height / 2. - 26.
            } else {
                90. + (height - 224.) * i as f32 / (n - 1) as f32
            }
        };
        for i in 0..right {
            let y = side_y(i, right);
            let dy = (y + 26. - height / 2.) / (height / 2.);
            positions.push((width - 36. - REGION_MARKER_W - 38. * dy.abs().powi(2), y));
        }
        for i in (0..row).rev() {
            positions.push((top_x(i), height - 70.));
        }
        for i in (0..left).rev() {
            let y = side_y(i, left);
            let dy = (y + 26. - height / 2.) / (height / 2.);
            positions.push((36. + 38. * dy.abs().powi(2), y));
        }
        Self {
            world: (width, height),
            planet: (width / 2., height / 2.),
            radius: height.min(520.) * 0.39,
            positions,
        }
    }
    fn compact(count: usize, fornax: bool) -> Self {
        if fornax && count == 6 {
            return Self {
                world: (840., 260.),
                planet: (420., 126.),
                radius: 98.,
                positions: vec![
                    (102., 18.),
                    (324., 18.),
                    (546., 18.),
                    (212., 96.),
                    (436., 96.),
                    (324., 174.),
                ],
            };
        }
        let columns = count.clamp(1, 6);
        let width = (columns as f32 * 212. + 20.).max(650.);
        let height = (count.div_ceil(columns) as f32 * 70. + 20.).max(200.);
        let positions = (0..count)
            .map(|i| {
                let row = i / columns;
                let last_count = (count - row * columns).min(columns);
                let row_width = last_count as f32 * 212.;
                let x = (width - row_width) / 2. + (i % columns) as f32 * 212. + 10.;
                (x, 10. + row as f32 * 70.)
            })
            .collect();
        Self {
            world: (width, height),
            planet: (width / 2., height / 2.),
            radius: height * 0.42,
            positions,
        }
    }
    fn for_nodes(count: usize, fornax: bool) -> Self {
        if fornax && count == 6 {
            return Self {
                world: (840., 500.),
                planet: (420., 250.),
                radius: 185.,
                positions: vec![
                    (102., 126.),
                    (324., 126.),
                    (546., 126.),
                    (212., 212.),
                    (436., 212.),
                    (324., 298.),
                ],
            };
        }
        let side = count.div_ceil(2);
        let height = (side as f32 * 64. + 80.).max(440.);
        let width = 900.;
        let positions = (0..count)
            .map(|i| {
                let left = i < side;
                let row = if left { i } else { i - side };
                let side_count = if left { side } else { count - side };
                let y = height * (row + 1) as f32 / (side_count + 1) as f32 - 26.;
                let dy = (y + 26. - height / 2.) / (height / 2.);
                let curve = 42. * dy.abs().powi(2);
                let x = if left {
                    48. + curve
                } else {
                    width - 48. - REGION_MARKER_W - curve
                };
                (x, y)
            })
            .collect();
        Self {
            world: (width, height),
            planet: (width / 2., height / 2.),
            radius: height.min(480.) * 0.39,
            positions,
        }
    }
}
#[path = "star_chart_art.rs"]
mod art;
use art::{celestial, paint_celestial};

fn mix_rgb(a: u32, b: u32, t: f32) -> u32 {
    let mix = |shift: u32| {
        ((((a >> shift) & 0xff) as f32 * (1. - t) + ((b >> shift) & 0xff) as f32 * t).round()
            as u32)
            << shift
    };
    mix(16) | mix(8) | mix(0)
}
fn paint_disk(window: &mut gpui::Window, center: gpui::Point<gpui::Pixels>, radius: f32, ink: u32) {
    if radius <= 0. {
        return;
    }
    let mut disk = gpui::PathBuilder::fill();
    let divisions = if radius < 3. {
        6
    } else if radius < 15. {
        20
    } else {
        40
    };
    for i in 0..divisions {
        let angle = std::f32::consts::TAU * i as f32 / divisions as f32;
        let at = gpui::point(
            center.x + px(radius * angle.cos()),
            center.y + px(radius * angle.sin()),
        );
        if i == 0 {
            disk.move_to(at);
        } else {
            disk.line_to(at);
        }
    }
    disk.close();
    if let Ok(path) = disk.build() {
        window.paint_path(path, rgba(ink));
    }
}
fn paint_ellipse(
    window: &mut gpui::Window,
    center: gpui::Point<gpui::Pixels>,
    rx: f32,
    ry: f32,
    angle: f32,
    ink: u32,
    dash: bool,
) {
    if rx <= 0. || ry <= 0. {
        return;
    }
    let mut path = gpui::PathBuilder::stroke(px(0.9));
    let segments = if rx.max(ry) > 40. { 96 } else { 40 };
    for i in 0..=segments {
        let a = std::f32::consts::TAU * i as f32 / segments as f32;
        let (x, y) = (rx * a.cos(), ry * a.sin());
        let at = gpui::point(
            center.x + px(x * angle.cos() - y * angle.sin()),
            center.y + px(x * angle.sin() + y * angle.cos()),
        );
        if i == 0 || dash && i % 4 == 0 {
            path.move_to(at);
        } else {
            path.line_to(at);
        }
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, rgba(ink));
    }
}
fn paint_stars(
    window: &mut gpui::Window,
    bounds: gpui::Bounds<gpui::Pixels>,
    world: Extent,
    z: f32,
) {
    // Stable tiny dots (no RNG state, no animation, no galaxy raster).
    for i in 0..112_u32 {
        let x = (i.wrapping_mul(15731).wrapping_add(789221) % 1009) as f32 / 1009.;
        let y = (i.wrapping_mul(31337).wrapping_add(1376312589) % 1013) as f32 / 1013.;
        let at = gpui::point(
            bounds.origin.x + px(x * world.0 * z),
            bounds.origin.y + px(y * world.1 * z),
        );
        paint_disk(
            window,
            at,
            if i % 17 == 0 { 1.25 } else { 0.65 },
            if i % 17 == 0 { 0xb2c9d4a0 } else { 0x9eb0bb38 },
        );
    }
}
fn paint_sun(window: &mut gpui::Window, center: gpui::Point<gpui::Pixels>, r: f32, ink: u32) {
    for (scale, alpha) in [(2.4, 0x08), (1.8, 0x12), (1.35, 0x28), (1., 0xc8)] {
        paint_disk(window, center, r * scale, (ink << 8) | alpha);
    }
    paint_disk(window, center, r * 0.52, 0xffefd9ff);
}

fn muted(t: Theme, text: impl Into<String>) -> Div {
    div()
        .text_xs()
        .line_height(px(18.))
        .text_color(rgb(t.muted))
        .child(text.into())
}
fn small(t: Theme, active: bool) -> Div {
    button(t, active).text_xs().min_h(px(30.)).py_1().px_2()
}
fn group_name(group: RegionGroup) -> &'static str {
    match group {
        RegionGroup::Origin => choose("Система Истока", "Origin system"),
        RegionGroup::Special => choose("Особые регионы", "Special regions"),
        RegionGroup::Tau => choose("Тау", "Tau"),
    }
}
fn region_name(region: &ChartRegion) -> &str {
    if crate::i18n::is_english() {
        &region.name_en
    } else {
        &region.name_ru
    }
}
fn node_region(node: &ChartNode) -> &str {
    if crate::i18n::is_english() {
        &node.region_en
    } else {
        &node.region_ru
    }
}
fn raw_or_ru(en: Option<&str>, ru: Option<&str>, index: Option<u32>) -> String {
    let Some(en) = en else {
        return format!(
            "{}{}",
            choose("Не подтверждено", "Unverified"),
            index.map(|i| format!(" · #{i}")).unwrap_or_default()
        );
    };
    if crate::i18n::is_english() {
        return en.to_owned();
    }
    let canonical = crate::live_ui::world_word(en);
    if !canonical.ends_with(" (ориг.)") {
        return canonical;
    }
    if let Some(ru) = ru.filter(|s| s.chars().any(|c| ('\u{0400}'..='\u{04ff}').contains(&c))) {
        return ru.to_owned();
    }
    canonical
}
fn mission_name(node: &ChartNode) -> String {
    raw_or_ru(
        node.mission_en.as_deref(),
        node.mission_ru.as_deref(),
        node.mission_index,
    )
}
fn faction_name(node: &ChartNode) -> String {
    if node.faction_en.as_deref() == Some("Crossfire") {
        return choose("Перекрёстный огонь", "Crossfire").into();
    }
    raw_or_ru(
        node.faction_en.as_deref(),
        node.faction_ru.as_deref(),
        node.faction_index,
    )
}
fn level(node: &ChartNode, steel: bool) -> String {
    if steel {
        return nexus_domain::star_chart::steel_path_levels(node)
            .map(|(min, max)| format!("≈ {min}–{max}"))
            .unwrap_or_else(|| choose("Не подтверждено", "Unverified").into());
    }
    node.min_level
        .zip(node.max_level)
        .map(|(min, max)| format!("{min}–{max}"))
        .unwrap_or_else(|| "—".into())
}
fn resource_name(resource: &ChartResource) -> &str {
    if crate::i18n::is_english() || resource.name_ru.is_empty() {
        &resource.name
    } else {
        &resource.name_ru
    }
}
fn access_name(access: &Access) -> &'static str {
    match access {
        Access::Unknown => choose("Не отмечено", "Unknown"),
        Access::Open => choose("Доступно", "Open"),
        Access::Locked => choose("Закрыто", "Locked"),
    }
}
fn match_query(query: &str, fields: &str) -> bool {
    let fields = normalize(fields);
    normalize(query)
        .split_whitespace()
        .all(|token| fields.contains(token))
}
fn matches_node(query: &str, node: &ChartNode) -> bool {
    match_query(
        query,
        &format!(
            "{} {} {} {} {} {} {} {} {}",
            node.id,
            node.name,
            node.name_ru,
            node.region_en,
            node.region_ru,
            node.mission_en.as_deref().unwrap_or(""),
            node.mission_ru.as_deref().unwrap_or(""),
            node.faction_en.as_deref().unwrap_or(""),
            node.faction_ru.as_deref().unwrap_or("")
        ),
    )
}
fn matches_resource(query: &str, resource: &ChartResource) -> bool {
    match_query(query, &format!("{} {}", resource.name, resource.name_ru))
}

impl Nexus {
    pub(crate) fn load_star_chart(&mut self, force: bool, cx: &mut Context<Self>) {
        if self.star_chart.loading {
            self.star_chart.reload_after |= force;
            return;
        }
        if self.star_chart.data.is_some() && !force {
            return;
        }
        self.star_chart.loading = true;
        self.star_chart.error = None;
        self.star_chart.generation += 1;
        if self
            .core
            .commands
            .send(Command::StarChart {
                generation: self.star_chart.generation,
            })
            .is_err()
        {
            self.star_chart.loading = false;
            self.star_chart.error = Some(
                choose(
                    "Локальная база карты недоступна.",
                    "Local chart database unavailable.",
                )
                .into(),
            );
        }
        cx.notify();
    }
    pub(crate) fn star_chart_event(
        &mut self,
        generation: u64,
        result: Result<ChartData, String>,
        cx: &mut Context<Self>,
    ) {
        if generation != self.star_chart.generation {
            return;
        }
        self.star_chart.loading = false;
        match result {
            Ok(data) => {
                if let Some(id) = &self.star_chart.selected_node {
                    if let Some(node) = data.nodes.iter().find(|n| &n.id == id) {
                        self.star_chart.region = Some(node.region);
                        self.star_chart.map_region = Some(node.region);
                        if let Some(region) = data.regions.iter().find(|r| r.id == node.region) {
                            self.star_chart.group = region.group;
                        }
                    } else {
                        self.star_chart.selected_node = None;
                        self.star_chart.error = Some(
                            choose(
                                "Узел не найден в текущем каталоге.",
                                "Node missing from current catalogue.",
                            )
                            .into(),
                        );
                    }
                }
                if self
                    .star_chart
                    .region
                    .is_some_and(|id| !data.regions.iter().any(|r| r.id == id))
                {
                    self.star_chart.region = None;
                }
                if self
                    .star_chart
                    .resource
                    .as_ref()
                    .is_some_and(|id| !data.resources.iter().any(|r| &r.id == id))
                {
                    self.star_chart.resource = None;
                }
                self.star_chart.data = Some(data);
            }
            Err(error) => self.star_chart.error = Some(error),
        }
        if self.star_chart.reload_after {
            self.star_chart.reload_after = false;
            self.load_star_chart(true, cx);
        }
        cx.notify();
    }
    pub(crate) fn star_chart_query_changed(&mut self, value: String, cx: &mut Context<Self>) {
        let changed = self.star_chart.query != value;
        self.star_chart.query = value;
        if changed {
            self.star_chart.inspector_open = true;
            self.star_chart
                .inspector_scroll
                .set_offset(Default::default());
        }
        self.star_chart.node_offset = 0;
        self.star_chart.resource_offset = 0;
        cx.notify();
    }
    pub(crate) fn open_star_chart_node(&mut self, id: String, cx: &mut Context<Self>) {
        if self.section == STAR_CHART_SECTION && !self.core.full_page && !self.comparison.open {
            self.remember_navigation();
        }
        self.navigate(STAR_CHART_SECTION, cx);
        self.star_chart.map_drag = None;
        self.star_chart.selected_node = Some(id.clone());
        self.star_chart.inspector_open = true;
        self.star_chart
            .inspector_scroll
            .set_offset(Default::default());
        self.star_chart.node_scroll.set_offset(Default::default());
        self.star_chart
            .rewards_scroll
            .set_offset(Default::default());
        self.star_chart.rewards_tab = false;
        self.star_chart.relic_rewards_only = false;
        self.star_chart.access_filter = AccessFilter::All;
        self.star_chart.events_only = false;
        self.chart_search_kind(SearchKind::Nodes, cx);
        self.star_chart.query.clear();
        self.star_chart.resource = None;
        self.star_chart.node_offset = 0;
        self.star_chart_query
            .update(cx, |field, cx| field.set_text(String::new(), cx));
        if let Some(data) = &self.star_chart.data {
            if let Some(node) = data.nodes.iter().find(|n| n.id == id) {
                self.star_chart.region = Some(node.region);
                self.star_chart.map_region = Some(node.region);
                if let Some(region) = data.regions.iter().find(|r| r.id == node.region) {
                    self.star_chart.group = region.group;
                }
            } else {
                self.star_chart.selected_node = None;
                self.star_chart.error = Some(
                    choose(
                        "Узел не найден в текущем каталоге.",
                        "Node missing from current catalogue.",
                    )
                    .into(),
                );
            }
        }
        self.section_scroll[STAR_CHART_SECTION].set_offset(gpui::point(px(0.), px(0.)));
        cx.notify();
    }
    pub(crate) fn open_star_chart_resource(&mut self, id: String, cx: &mut Context<Self>) {
        if self.section == STAR_CHART_SECTION && !self.core.full_page && !self.comparison.open {
            self.remember_navigation();
        }
        self.navigate(STAR_CHART_SECTION, cx);
        self.chart_select_resource(id, cx);
        cx.notify();
    }
    fn chart_show_node(
        &mut self,
        id: String,
        group: RegionGroup,
        rewards: bool,
        cx: &mut Context<Self>,
    ) {
        self.star_chart.map_drag = None;
        self.star_chart.map_region = self
            .star_chart
            .data
            .as_ref()
            .and_then(|d| d.nodes.iter().find(|n| n.id == id))
            .map(|n| n.region);
        self.star_chart.selected_node = Some(id);
        self.star_chart.group = group;
        self.star_chart.inspector_open = true;
        self.star_chart.rewards_tab = rewards;
        self.star_chart.relic_rewards_only = false;
        self.star_chart.node_scroll.set_offset(Default::default());
        self.star_chart
            .rewards_scroll
            .set_offset(Default::default());
        cx.notify();
    }

    fn chart_close_node(&mut self, cx: &mut Context<Self>) {
        self.star_chart.selected_node = None;
        self.star_chart.rewards_tab = false;
        self.star_chart.relic_rewards_only = false;
        cx.notify();
    }

    fn chart_select_region(&mut self, region: u32, cx: &mut Context<Self>) {
        self.star_chart.map_drag = None;
        self.star_chart.region = Some(region);
        self.star_chart.map_region = Some(region);
        self.star_chart.selected_node = None;
        self.star_chart.inspector_open = false;
        self.star_chart
            .inspector_scroll
            .set_offset(Default::default());
        self.star_chart.node_offset = 0;
        if let Some(group) = self
            .star_chart
            .data
            .as_ref()
            .and_then(|d| d.regions.iter().find(|r| r.id == region))
            .map(|r| r.group)
        {
            self.star_chart.group = group;
        }
        cx.notify();
    }
    fn chart_select_resource(&mut self, id: String, cx: &mut Context<Self>) {
        self.star_chart.map_drag = None;
        self.star_chart.map_region = None;
        self.star_chart.resource = Some(id.clone());
        self.star_chart.access_filter = AccessFilter::All;
        self.star_chart.events_only = false;
        self.chart_search_kind(SearchKind::Nodes, cx);
        self.star_chart.query.clear();
        self.star_chart.region = None;
        self.star_chart.selected_node = None;
        self.star_chart.node_offset = 0;
        self.star_chart_query
            .update(cx, |field, cx| field.set_text(String::new(), cx));
        if let Some(group) = self.star_chart.data.as_ref().and_then(|data| {
            data.resources
                .iter()
                .find(|r| r.id == id)
                .and_then(|resource| {
                    resource
                        .regions
                        .iter()
                        .find_map(|e| data.regions.iter().find(|r| r.id == e.region))
                })
                .map(|r| r.group)
        }) {
            self.star_chart.group = group;
        }
        self.star_chart.inspector_open = false;
        cx.notify();
    }
    fn chart_search_kind(&mut self, kind: SearchKind, cx: &mut Context<Self>) {
        self.star_chart.kind = kind;
        self.star_chart.query.clear();
        self.star_chart.inspector_open = true;
        self.star_chart
            .inspector_scroll
            .set_offset(Default::default());
        self.star_chart.node_offset = 0;
        self.star_chart.resource_offset = 0;
        self.star_chart_query.update(cx, |field, cx| {
            field.placeholder = choose(
                if kind == SearchKind::Nodes {
                    "Узел, планета, миссия · RU / EN"
                } else {
                    "Ресурс · RU / EN"
                },
                if kind == SearchKind::Nodes {
                    "Node, planet, mission · RU / EN"
                } else {
                    "Resource · RU / EN"
                },
            )
            .into();
            field.set_text(String::new(), cx);
        });
        cx.notify();
    }
    fn region_access(&self, region: &ChartRegion) -> Access {
        self.farm
            .constraints
            .regions
            .get(&region.name_en)
            .cloned()
            .unwrap_or_default()
    }
    fn node_access(&self, node: &ChartNode) -> Access {
        if self.farm.constraints.regions.get(&node.region_en) == Some(&Access::Locked) {
            Access::Locked
        } else {
            self.farm
                .constraints
                .nodes
                .get(&node.id)
                .cloned()
                .unwrap_or_default()
        }
    }

    fn chart_node_matches(
        &self,
        node: &ChartNode,
        query: &str,
        events: &crate::chart_world_events::Projection,
    ) -> bool {
        matches_node(query, node)
            && self
                .star_chart
                .access_filter
                .matches(&self.node_access(node))
            && (!self.star_chart.events_only || !events.node(&node.id).is_empty())
    }
    fn chart_node_filters(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        let mut row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .child(muted(t, choose("Доступ", "Access")));
        for (index, filter) in AccessFilter::ALL.into_iter().enumerate() {
            row = row.child(
                small(t, self.star_chart.access_filter == filter)
                    .id(("chart-access-filter", index))
                    .tab_index(0)
                    .aria_label(filter.label())
                    .focus_visible(move |el| el.border_color(rgb(t.accent)))
                    .child(filter.label())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.star_chart.access_filter = filter;
                        this.star_chart.node_offset = 0;
                        cx.notify();
                    })),
            );
        }
        row.child(
            small(t, self.star_chart.events_only)
                .id("chart-events-only")
                .child(choose("События снимка", "Snapshot events"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.star_chart.events_only = !this.star_chart.events_only;
                    this.star_chart.node_offset = 0;
                    cx.notify();
                })),
        )
    }

    pub(crate) fn star_chart_view(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let filters_count = usize::from(self.star_chart.access_filter != AccessFilter::All)
            + usize::from(self.star_chart.events_only);
        let mut root = crate::design_ui::page(t)
            .h_full()
            .min_h_0()
            .p_3()
            .gap_2()
            .when(self.compact, |el| el.p_2().gap_1())
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_between()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .text_size(px(if self.compact { 18. } else { 22. }))
                            .line_height(px(26.))
                            .child(choose("Звёздная карта", "Star Chart")),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(
                                small(t, !self.farm.steel_path)
                                    .id("chart-path-normal")
                                    .tab_index(0)
                                    .aria_label(choose("Обычный режим", "Normal Path"))
                                    .focus_visible(move |el| el.border_color(rgb(t.accent)))
                                    .child(choose("Обычный", "Normal"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.farm.set_steel_path(false);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                small(t, self.farm.steel_path)
                                    .id("chart-path-steel")
                                    .tab_index(0)
                                    .focus_visible(move |el| el.border_color(rgb(t.accent)))
                                    .child(choose("Стальной путь", "Steel Path"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.farm.set_steel_path(true);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                small(t, false)
                                    .id("chart-reload")
                                    .aria_label(choose("Обновить из каталога", "Reload catalogue"))
                                    .tab_index(0)
                                    .focus_visible(move |el| el.border_color(rgb(t.accent)))
                                    .child(if self.star_chart.loading {
                                        "…"
                                    } else {
                                        "↻"
                                    })
                                    .on_click(
                                        cx.listener(|this, _, _, cx| {
                                            this.load_star_chart(true, cx)
                                        }),
                                    ),
                            ),
                    ),
            );
        if let Some(error) = &self.star_chart.error {
            root = root.child(
                div()
                    .text_sm()
                    .text_color(rgb(t.accent))
                    .child(error.clone()),
            );
        }
        let Some(data) = &self.star_chart.data else {
            return root.child(muted(
                t,
                choose(
                    "Открываем локальные данные карты…",
                    "Opening local chart data…",
                ),
            ));
        };
        if data.nodes.is_empty() {
            return root.child(
                panel(t)
                    .child(choose(
                        "Пока нет узлов в каталоге. Подключись к сети и обнови библиотеку.",
                        "No chart nodes in the catalogue yet. Connect and refresh the Library.",
                    ))
                    .child(
                        button(t, false)
                            .id("chart-library")
                            .child(choose("Библиотека →", "Library →"))
                            .on_click(cx.listener(|this, _, _, cx| this.navigate(1, cx))),
                    ),
            );
        }
        let events = crate::chart_world_events::projection(self, data);
        if let Some(error) = &self.farm.access_error {
            root = root.child(muted(
                t,
                format!(
                    "{}: {error}",
                    choose(
                        "Не удалось сохранить/прочитать доступность",
                        "Could not save/read access marks"
                    )
                ),
            ));
        }
        let (mut marked, mut locked, mut unknown) = (0, 0, 0);
        for node in &data.nodes {
            match self.node_access(node) {
                Access::Open => marked += 1,
                Access::Locked => locked += 1,
                Access::Unknown => unknown += 1,
            }
        }
        root = root.child(crate::chart_world_events::status(t, &events));
        let selected_resource = self
            .star_chart
            .resource
            .as_ref()
            .and_then(|id| data.resources.iter().find(|r| &r.id == id));
        let mut search_modes = div().flex().items_center().gap_1();
        for (index, kind) in [(0, SearchKind::Nodes), (1, SearchKind::Resources)] {
            search_modes = search_modes.child(
                small(t, self.star_chart.kind == kind)
                    .id(("chart-search-kind", index as usize))
                    .tab_index(0)
                    .focus_visible(move |el| el.border_color(rgb(t.accent)))
                    .child(if kind == SearchKind::Nodes {
                        choose("Узлы", "Nodes")
                    } else {
                        choose("Ресурсы", "Resources")
                    })
                    .on_click(cx.listener(move |this, _, _, cx| this.chart_search_kind(kind, cx))),
            );
        }
        root = root.child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_1()
                .child(search_modes)
                .child(
                    div()
                        .flex_1()
                        .min_w(px(140.))
                        .border_1()
                        .border_color(rgba(t.border))
                        .rounded(px(8.))
                        .child(tr(self.star_chart_query.clone())),
                )
                .child(
                    small(t, self.star_chart.filters_open)
                        .id("chart-filters-toggle")
                        .tab_index(0)
                        .focus_visible(move |el| el.border_color(rgb(t.accent)))
                        .child(if filters_count == 0 {
                            choose("Фильтры", "Filters").to_owned()
                        } else {
                            format!("{} · {filters_count}", choose("Фильтры", "Filters"))
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.star_chart.filters_open = !this.star_chart.filters_open;
                            cx.notify();
                        })),
                )
                .child(
                    small(t, self.star_chart.inspector_open)
                        .id("chart-inspector-toggle")
                        .tab_index(0)
                        .focus_visible(move |el| el.border_color(rgb(t.accent)))
                        .child(if self.star_chart.inspector_open {
                            choose("К карте", "Map")
                        } else {
                            choose("Инспектор", "Inspector")
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.star_chart.inspector_open = !this.star_chart.inspector_open;
                            cx.notify();
                        })),
                ),
        );
        if self.star_chart.filters_open {
            root = root.child(self.chart_node_filters(t, cx)).child(muted(
                t,
                format!(
                    "{}: {marked} · {}: {locked} · {}: {unknown}",
                    choose("Доступно", "Open"),
                    choose("Закрыто", "Locked"),
                    choose("Не отмечено", "Unmarked")
                ),
            ));
        }
        let mut drill = div().flex().flex_col().gap_2().min_w_0();
        let selected_node = self
            .star_chart
            .selected_node
            .as_ref()
            .and_then(|id| data.nodes.iter().find(|n| &n.id == id));
        if let Some(resource) = selected_resource {
            let id = resource.id.clone();
            let mut selected = panel(t)
                .gap_2()
                .p_3()
                .border_color(rgba((t.accent << 8) | 0x60))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .justify_between()
                        .items_center()
                        .gap_2()
                        .child(div().text_color(rgb(t.accent)).child(format!(
                            "{}: {}",
                            choose("Ресурс", "Resource"),
                            resource_name(resource)
                        )))
                        .child(
                            div()
                                .flex()
                                .gap_2()
                                .child(
                                    small(t, false)
                                        .id("chart-resource-item")
                                        .child(choose("Карточка →", "Item →"))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.open_full_item(id.clone(), cx)
                                        })),
                                )
                                .child(
                                    small(t, false)
                                        .id("chart-resource-clear")
                                        .child(choose("Снять фильтр", "Clear filter"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.star_chart.resource = None;
                                            cx.notify();
                                        })),
                                ),
                        ),
                );
            if let Some(guidance) = &resource.guidance {
                selected = selected.child(div().text_sm().child(if crate::i18n::is_english() {
                    guidance.english.clone()
                } else {
                    guidance
                        .russian
                        .clone()
                        .unwrap_or_else(|| format!("{} (ориг.)", guidance.english))
                }));
            } else {
                selected = selected.child(muted(
                    t,
                    choose(
                        "Условия получения пока не подтверждены каталогом.",
                        "Catalogue has no verified acquisition guidance.",
                    ),
                ));
            }
            selected=selected.child(muted(t,format!("{}: {} · {}: {}",choose("Регионов с данными","Regions with evidence"),resource.regions.iter().map(|r|r.region).collect::<std::collections::BTreeSet<_>>().len(),choose("Узлов с исходными наградами","Nodes with source rewards"),resource.drops.iter().map(|d|&d.node_id).collect::<std::collections::BTreeSet<_>>().len())))
                .child(muted(t,choose("Цвет региона означает наличие исходных данных, а не выпадение на всех его миссиях.","A highlighted region indicates source data, not drops in every mission.")));
            if !self.star_chart.inspector_open {
                root = root.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .min_w_0()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_xs()
                                .text_color(rgb(t.accent))
                                .line_clamp(1)
                                .child(format!(
                                    "{}: {}",
                                    choose("Ресурс", "Resource"),
                                    resource_name(resource)
                                )),
                        )
                        .child(
                            small(t, false)
                                .id("chart-resource-clear-map")
                                .child(choose("Снять фильтр", "Clear filter"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.star_chart.resource = None;
                                    cx.notify();
                                })),
                        ),
                );
            }
            if selected_node.is_none() {
                drill = drill.child(selected);
            }
        }
        let query = if self.star_chart.kind == SearchKind::Nodes {
            self.star_chart.query.as_str()
        } else {
            ""
        };
        if !self.star_chart.inspector_open {
            return root.child(
                self.chart_map(data, selected_resource, query, &events, cx)
                    .flex_1()
                    .min_h_0(),
            );
        }
        if selected_node.is_none() && self.star_chart.kind == SearchKind::Resources {
            drill = drill.child(self.chart_resource_results(data, cx));
        }
        if selected_node.is_none() && self.farm.steel_path {
            drill = drill.child(muted(t, choose("Уровни Стального пути: обычные миссии +100, Арчвинг +50, Тау 170–175; особые варианты могут отличаться. Отметки доступа отдельные, шансы без подтверждения не переносим.","Steel Path levels: standard +100, Archwing +50, Tau 170–175; special variants may differ. Separate access marks; unverified odds are not carried over.")));
        }
        let selected_region = self
            .star_chart
            .region
            .and_then(|id| data.regions.iter().find(|r| r.id == id));
        if let Some(region) = selected_region.filter(|_| selected_node.is_none()) {
            drill = drill.child(self.chart_region_header(region, cx));
            if !self.star_chart.events_only {
                drill = drill.child(self.chart_region_events(data, region, &events, cx));
            }
            if let Some(resource) = selected_resource {
                let mut reasons = Vec::new();
                for evidence in resource.regions.iter().filter(|e| e.region == region.id) {
                    reasons.push(match evidence.evidence {
                        RegionEvidence::CatalogueLocation => choose(
                            "Регион указан в описании предмета",
                            "Region listed in item description",
                        ),
                        RegionEvidence::Conditional => choose(
                            "Условный источник — смотри описание",
                            "Conditional source — see guidance",
                        ),
                        RegionEvidence::PublishedNodeReward => choose(
                            "Есть опубликованные награды отдельных узлов",
                            "Published rewards of individual nodes",
                        ),
                    });
                }
                reasons.sort_unstable();
                reasons.dedup();
                drill = drill.child(muted(
                    t,
                    if reasons.is_empty() {
                        choose(
                            "Для этого региона нет точной подтверждённой строки источника.",
                            "No exact verified source for this region.",
                        )
                        .into()
                    } else {
                        reasons.join(" · ")
                    },
                ));
            }
        }
        if let Some(node) = selected_node {
            drill =
                drill.child(self.chart_inspector_node(data, node, selected_resource, &events, cx));
        } else if selected_region.is_some()
            || !query.trim().is_empty()
            || self.star_chart.access_filter != AccessFilter::All
            || self.star_chart.events_only
        {
            drill = drill.child(self.chart_node_list(
                data,
                selected_region,
                selected_resource,
                query,
                &events,
                cx,
            ));
        } else {
            drill = drill.child(panel(t).p_3().child(choose(
                "Выбери регион на карте или введи название узла.",
                "Select a region on the chart or search for a node.",
            )));
        }
        drill = drill.child(muted(
            t,
            format!(
                "{}: {} · {}: {} · {}: {}",
                choose("Узлов каталога", "Catalogue nodes"),
                data.nodes.len(),
                choose("Снимок каталога", "Catalogue snapshot"),
                data.catalog_at
                    .map(|at| crate::i18n::text(&crate::live_ui::age(at)))
                    .unwrap_or_else(|| "—".into()),
                choose("Снимок таблиц наград", "Reward-table snapshot"),
                data.drop_table_at
                    .map(|at| crate::i18n::text(&crate::live_ui::age(at)))
                    .unwrap_or_else(|| choose("Только каталог", "Catalogue only").into())
            ),
        ))
        .child(muted(
            t,
            format!(
                "{} · {}",
                NODE_LABEL_SOURCE,
                choose(
                    "Названия узлов и уровни из PublicExport/WFCD; неполные данные помечены.",
                    "Node names and levels from PublicExport/WFCD; incomplete metadata is marked."
                )
            ),
        ));
        let inspector = div()
            .id(if selected_node.is_none() {
                "chart-inspector-list"
            } else if self.star_chart.rewards_tab {
                "chart-inspector-rewards"
            } else {
                "chart-inspector-node"
            })
            .track_scroll(if selected_node.is_none() {
                &self.star_chart.inspector_scroll
            } else if self.star_chart.rewards_tab {
                &self.star_chart.rewards_scroll
            } else {
                &self.star_chart.node_scroll
            })
            .min_w_0()
            .min_h_0()
            .flex_1()
            .overflow_y_scroll()
            .child(drill);
        if self.compact && self.star_chart.inspector_open {
            return root.child(inspector);
        }
        let map = self.chart_map(data, selected_resource, query, &events, cx);
        root.child(
            div()
                .flex()
                .flex_1()
                .min_h_0()
                .gap_2()
                .child(map.flex_1().min_w_0())
                .child(
                    div()
                        .w(px(326.))
                        .min_h_0()
                        .flex()
                        .flex_col()
                        .flex_shrink_0()
                        .child(inspector),
                ),
        )
    }

    fn chart_resource_results(&self, data: &ChartData, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let matches: Vec<_> = data
            .resources
            .iter()
            .filter(|r| matches_resource(&self.star_chart.query, r))
            .collect();
        let start = self
            .star_chart
            .resource_offset
            .min(matches.len().saturating_sub(1) / RESOURCE_PAGE * RESOURCE_PAGE);
        let mut root = panel(t).p_3().gap_2().child(div().text_sm().child(format!(
            "{}: {}",
            choose("Результаты ресурсов", "Resource results"),
            matches.len()
        )));
        if matches.is_empty() {
            return root.child(muted(t, choose("Ресурс не найден.", "Resource not found.")));
        }
        let mut list = div()
            .grid()
            .grid_cols(if self.compact { 1 } else { 2 })
            .gap_1();
        for (index, r) in matches.iter().skip(start).take(RESOURCE_PAGE).enumerate() {
            let id = r.id.clone();
            list = list.child(
                small(t, self.star_chart.resource.as_ref() == Some(&id))
                    .id(("chart-resource", start + index))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(resource_name(r).to_owned())
                            .child(muted(
                                t,
                                if r.regions.is_empty() {
                                    choose("Нет точного региона", "No exact region").into()
                                } else {
                                    format!(
                                        "{}: {}",
                                        choose("Регионов", "Regions"),
                                        r.regions
                                            .iter()
                                            .map(|r| r.region)
                                            .collect::<std::collections::BTreeSet<_>>()
                                            .len()
                                    )
                                },
                            )),
                    )
                    .child("→")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_star_chart_resource(id.clone(), cx)
                    })),
            );
        }
        root = root.child(list);
        let can_next = start + RESOURCE_PAGE < matches.len();
        if start > 0 || can_next {
            root = root.child(
                div()
                    .flex()
                    .justify_between()
                    .gap_2()
                    .child(
                        small(t, false)
                            .id("chart-resource-prev")
                            .child("‹")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.star_chart.resource_offset = this
                                    .star_chart
                                    .resource_offset
                                    .saturating_sub(RESOURCE_PAGE);
                                cx.notify();
                            })),
                    )
                    .child(muted(
                        t,
                        format!(
                            "{} / {}",
                            start / RESOURCE_PAGE + 1,
                            matches.len().div_ceil(RESOURCE_PAGE)
                        ),
                    ))
                    .child(
                        small(t, false)
                            .id("chart-resource-next")
                            .child("›")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if can_next {
                                    this.star_chart.resource_offset = start + RESOURCE_PAGE;
                                    cx.notify();
                                }
                            })),
                    ),
            );
        }
        root
    }

    fn chart_viewport_size(&self) -> Extent {
        // The scroll handle is not populated until initial layout. Use a
        // meaningful provisional viewport and replace it with measured bounds
        // on the next frame, never fit a map into a 1px placeholder.
        self.star_chart.measured_view.unwrap_or((960., 440.))
    }

    fn chart_map(
        &self,
        data: &ChartData,
        resource: Option<&ChartResource>,
        query: &str,
        events: &crate::chart_world_events::Projection,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = THEMES[self.theme];
        let map_text = 0xe8eff1;
        let map_muted = 0xa6bcc3;
        let map_accent = mix_rgb(t.accent, 0xe8cc97, 0.32);
        let selected_region = self
            .star_chart
            .map_region
            .and_then(|id| data.regions.iter().find(|r| r.id == id));
        let scene = selected_region.map_or(MapScene::System(self.star_chart.group), |r| {
            MapScene::Region(r.id)
        });
        let mut tabs = div().flex().flex_wrap().items_center().gap_1();
        if let Some(region) = selected_region {
            tabs = tabs
                .child(
                    small(t, false)
                        .id("chart-map-back-system")
                        .role(gpui::Role::Button)
                        .aria_label(choose("Назад к системе", "Back to system"))
                        .child(choose("← Система", "← System"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.star_chart.map_region = None;
                            this.star_chart.region = None;
                            this.star_chart.selected_node = None;
                            this.star_chart.inspector_open = false;
                            this.star_chart.map_drag = None;
                            cx.notify();
                        })),
                )
                .child(div().text_sm().text_color(rgb(t.foreground)).child(format!(
                    "{} · {}",
                    region_name(region),
                    region.node_count
                )))
                .child(
                    small(t, false)
                        .id("chart-map-region-list")
                        .role(gpui::Role::Button)
                        .aria_label(choose(
                            "Открыть список узлов региона",
                            "Open region node list",
                        ))
                        .child(choose("Список", "List"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.star_chart.region = this.star_chart.map_region;
                            this.star_chart.selected_node = None;
                            this.star_chart.inspector_open = true;
                            cx.notify();
                        })),
                );
        } else {
            for (index, group) in [RegionGroup::Origin, RegionGroup::Special, RegionGroup::Tau]
                .into_iter()
                .enumerate()
            {
                let count = data.regions.iter().filter(|r| r.group == group).count();
                if count == 0 {
                    continue;
                }
                tabs = tabs.child(
                    tab(t, self.star_chart.group == group)
                        .id(("chart-group", index))
                        .role(gpui::Role::Tab)
                        .aria_selected(self.star_chart.group == group)
                        .aria_label(format!("{} · {count}", group_name(group)))
                        .text_xs()
                        .px_2()
                        .py_1()
                        .min_h(px(30.))
                        .child(format!("{} · {count}", group_name(group)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.star_chart.group = group;
                            this.star_chart.region = None;
                            this.star_chart.map_region = None;
                            this.star_chart.selected_node = None;
                            this.star_chart.node_offset = 0;
                            this.star_chart.map_drag = None;
                            cx.notify();
                        })),
                );
            }
        }
        let regions: Vec<_> = data
            .regions
            .iter()
            .filter(|r| r.group == self.star_chart.group)
            .collect();
        let nodes: Vec<_> = selected_region.map_or_else(Vec::new, |r| {
            data.nodes.iter().filter(|n| n.region == r.id).collect()
        });
        let view = self.chart_viewport_size();
        let short_scene = self.compact && view.1 < 195. && view.0 >= 360.;
        let mut graph = selected_region.map_or_else(topology::RegionGraph::default, |r| {
            topology::region_graph(data, r.id)
        });
        if !short_scene && let Some(region) = selected_region {
            graph
                .references
                .extend(positions::landmarks(&region.name_en));
        }
        let mut ordered_ids = topology::ordered_ids(&nodes, &graph);
        // An edge-free menu can still contain verified informational landmarks.
        for reference in &graph.references {
            if !ordered_ids.contains(&reference.id) {
                ordered_ids.push(reference.id.clone());
            }
        }
        let observed_layout = if short_scene {
            None
        } else {
            selected_region.and_then(|r| {
                positions::layout(&r.name_en, &ordered_ids, &nodes, &graph.references)
            })
        };
        let live_scene = observed_layout.is_some();
        let system_layout = if short_scene {
            MapLayout::compact(self.star_chart.group, &regions)
        } else {
            MapLayout::for_regions(self.star_chart.group, &regions)
        };
        if !short_scene && !live_scene && !graph.edges.is_empty() {
            topology::optimize_ring_order(&mut ordered_ids, &graph);
        }
        let planet_layout = selected_region.map(|r| {
            if let Some(layout) = &observed_layout {
                RegionLayout {
                    world: layout.world,
                    planet: layout.planet,
                    radius: layout.radius,
                    positions: layout.centers.clone(),
                }
            } else if short_scene {
                RegionLayout::compact(ordered_ids.len(), r.name_en == "Fornax")
            } else if !graph.edges.is_empty() {
                RegionLayout::orbit(ordered_ids.len())
            } else {
                RegionLayout::for_nodes(ordered_ids.len(), r.name_en == "Fornax")
            }
        });
        let mut marker_positions = std::collections::BTreeMap::new();
        if let Some(layout) = &planet_layout {
            marker_positions.extend(
                ordered_ids
                    .iter()
                    .cloned()
                    .zip(layout.positions.iter().copied()),
            );
        }
        let edge_points = graph
            .edges
            .iter()
            .filter_map(|(a, b)| {
                let &(x, y) = marker_positions.get(a)?;
                let &(u, v) = marker_positions.get(b)?;
                Some(if live_scene {
                    ((x, y), (u, v))
                } else {
                    (
                        (x + REGION_MARKER_W / 2., y + 26.),
                        (u + REGION_MARKER_W / 2., v + 26.),
                    )
                })
            })
            .collect::<Vec<_>>();
        let world = planet_layout
            .as_ref()
            .map_or(system_layout.world, |p| p.world);
        let (z, origin_offset) = self.star_chart.camera(scene).resolved(view, world);
        let zoom = z;
        let width = world.0 * z;
        let height = world.1 * z;
        let micro = z < 0.62;
        let base = system_layout.guide;
        let group = self.star_chart.group;
        let planet_material = selected_region.map(|r| celestial(&r.name_en));
        let planet_geometry = planet_layout.as_ref().map(|p| (p.planet, p.radius));
        let menu_scene = selected_region.is_some_and(|r| {
            matches!(
                r.name_en.as_str(),
                "Duviri" | "Fornax" | "Hollvania" | "Höllvania" | "Dark Refractory, Deimos"
            )
        });
        let observed_labels = if live_scene {
            let entries = nodes
                .iter()
                .filter_map(|n| {
                    let p = *marker_positions.get(&n.id)?;
                    let event_count = events.node(&n.id).len();
                    let label = if event_count > 0 {
                        format!("{} · {event_count}", n.name)
                    } else {
                        n.name.clone()
                    };
                    Some((n.id.clone(), p, label))
                })
                .chain(graph.references.iter().filter_map(|r| {
                    let p = *marker_positions.get(&r.id)?;
                    let label = selected_region.map_or_else(
                        || r.name.clone(),
                        |region| positions::reference_label(&region.name_en, r),
                    );
                    Some((r.id.clone(), p, label))
                }))
                .collect::<Vec<_>>();
            positions::labels(world, z, &entries, self.star_chart.selected_node.as_deref())
        } else {
            Default::default()
        };
        // Region anchors use measured relative scene positions where available.
        // Art is independently drawn; lines come only from direct screen observations.
        let mut board = div()
            .absolute()
            .left(px(origin_offset.0))
            .top(px(origin_offset.1))
            .w(px(width))
            .h(px(height))
            .child(
                gpui::canvas(
                    |_, _, _| (),
                    move |bounds, (), window, _| {
                        paint_stars(window, bounds, world, z);
                        let at = |x: f32, y: f32| {
                            gpui::point(bounds.origin.x + px(x * z), bounds.origin.y + px(y * z))
                        };
                        if let (Some((center, radius)), Some(material)) =
                            (planet_geometry, planet_material)
                        {
                            let center = at(center.0, center.1);
                            for k in [1.12, 1.30, 1.55]
                                .into_iter()
                                .filter(|_| !live_scene && !menu_scene)
                            {
                                paint_ellipse(
                                    window,
                                    center,
                                    radius * k * z,
                                    radius * k * 0.86 * z,
                                    -0.12,
                                    0x829eaa24,
                                    true,
                                );
                            }
                            paint_celestial(window, center, radius * z, material);
                            // Solid lines show only observed pairs;
                            // guides stay dashed and encode no routes.
                            for &((x, y), (u, v)) in &edge_points {
                                let mut edge = gpui::PathBuilder::stroke(px(1.2));
                                edge.move_to(at(x, y));
                                if live_scene {
                                    // A shallow quadratic curve between the exact anchors.
                                    // It shows the observed line, not its literal route shape.
                                    let dx = u - x;
                                    let dy = v - y;
                                    let control =
                                        ((x + u) / 2. - dy * 0.08, (y + v) / 2. + dx * 0.08);
                                    for i in 1..8 {
                                        let t = i as f32 / 8.;
                                        let s = 1. - t;
                                        edge.line_to(at(
                                            s * s * x + 2. * s * t * control.0 + t * t * u,
                                            s * s * y + 2. * s * t * control.1 + t * t * v,
                                        ));
                                    }
                                } else if !short_scene {
                                    // A short inward bend keeps orbital connections clear
                                    // of labels on the same side of the body.
                                    let middle = planet_geometry
                                        .map_or((base.0 / 2., base.1 / 2.), |(p, _)| p);
                                    let pull = 0.28;
                                    edge.line_to(at(
                                        x + (middle.0 - x) * pull,
                                        y + (middle.1 - y) * pull,
                                    ));
                                    edge.line_to(at(
                                        u + (middle.0 - u) * pull,
                                        v + (middle.1 - v) * pull,
                                    ));
                                }
                                edge.line_to(at(u, v));
                                if let Ok(path) = edge.build() {
                                    window.paint_path(path, rgba(0xd0e0e0aa));
                                }
                            }
                        } else {
                            let (cx, cy) = if group == RegionGroup::Tau {
                                (282., if short_scene { 76. } else { 146. })
                            } else {
                                (base.0 / 2., base.1 / 2.)
                            };
                            let center = at(cx, cy);
                            let rings = if group == RegionGroup::Origin {
                                [(132., 78.), (238., 145.), (346., 211.), (470., 253.)]
                                    .map(|(x, y)| (x * base.0 / 960., y * base.1 / 550.))
                            } else if group == RegionGroup::Tau {
                                [(105., 64.), (192., 98.), (285., 154.), (432., 218.)]
                            } else {
                                [(95., 45.), (165., 80.), (235., 105.), (300., 124.)]
                            };
                            for (i, (rx, ry)) in rings.into_iter().enumerate() {
                                paint_ellipse(
                                    window,
                                    center,
                                    rx * z,
                                    ry * z,
                                    -0.06,
                                    if group == RegionGroup::Tau {
                                        0xd4b77744
                                    } else {
                                        0x9caeb535
                                    },
                                    i % 2 == 1,
                                );
                            }
                            if group == RegionGroup::Origin {
                                paint_sun(window, center, 8. * z, 0xf5c58b);
                            } else if group == RegionGroup::Tau {
                                paint_sun(window, center, 24. * z, 0xc0e5ff);
                                paint_sun(window, at(cx + 82., cy + 32.), 11. * z, 0xe0f3ff);
                            } else {
                                paint_ellipse(
                                    window,
                                    center,
                                    18. * z,
                                    18. * z,
                                    0.,
                                    0x99b3bd80,
                                    false,
                                );
                            }
                        }
                    },
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            );

        let drag_rects: Vec<(f32, f32, f32, f32)>;
        if let (Some(region), Some(layout)) = (selected_region, planet_layout.as_ref()) {
            let group = region.group;
            if region.name_en == "Fornax" && !short_scene {
                for (name, x, y) in [
                    ("Lastbloom Lounge", 56., 52.),
                    ("Manifold 90-BF", 592., 52.),
                    ("Elder Rustgarden", 318., 420.),
                ] {
                    board = board.child(
                        div()
                            .absolute()
                            .left(px(x * z))
                            .top(px(y * z))
                            .w(px(200. * z))
                            .text_size(px((13. * z).clamp(10., 15.)))
                            .text_color(rgb(map_muted))
                            .child(format!("{} · {name}", choose("Хаб", "Hub"))),
                    );
                }
            }
            drag_rects = if live_scene {
                let side = positions::glyph_size(z) / z;
                layout
                    .positions
                    .iter()
                    .map(|&(x, y)| (x - side / 2., y - side / 2., side, side))
                    .chain(
                        observed_labels
                            .values()
                            .map(|&(x, y, w, h)| (x / z, y / z, w / z, h / z)),
                    )
                    .collect()
            } else {
                layout
                    .positions
                    .iter()
                    .map(|&(x, y)| (x, y, REGION_MARKER_W, 52.))
                    .collect()
            };
            if let Some(y) = observed_layout.as_ref().and_then(|l| l.fallback_top) {
                board = board.child(
                    div()
                        .absolute()
                        .left(px(12. * z))
                        .top(px(y * z))
                        .w(px((world.0 - 24.) * z))
                        .border_t_1()
                        .border_color(rgba(0x84b0b160))
                        .text_size(px(positions::label_font(z)))
                        .text_color(rgb(map_muted))
                        .child(choose("Позиции не проверены", "Positions not verified")),
                );
            }
            for node in &nodes {
                let Some(&(x, y)) = marker_positions.get(&node.id) else {
                    continue;
                };
                let id = node.id.clone();
                let active = self.star_chart.selected_node.as_ref() == Some(&id);
                let access = self.node_access(node);
                let matched = self.chart_node_matches(node, query, events);
                let event_count = events.node(&id).len();
                let documented = !self.farm.steel_path
                    && resource.is_some_and(|r| r.drops.iter().any(|d| d.node_id == id));
                let color = if active || documented || (event_count > 0 && events.current()) {
                    map_accent
                } else {
                    match access {
                        Access::Open => 0xb3ddd2,
                        Access::Locked => 0x9b8b83,
                        Access::Unknown => map_text,
                    }
                };
                let glyph = gpui::canvas(
                    |_, _, _| (),
                    move |bounds, (), window, _| {
                        let center = bounds.center();
                        let r = if live_scene {
                            (positions::glyph_size(z) / 2. - 2.).max(3.)
                        } else {
                            (7. * z).max(3.2)
                        };
                        let points = [(0., -r), (r, 0.), (0., r), (-r, 0.)];
                        let mut diamond = gpui::PathBuilder::stroke(px(1.3));
                        for (i, (x, y)) in points.into_iter().enumerate() {
                            let at = gpui::point(center.x + px(x), center.y + px(y));
                            if i == 0 {
                                diamond.move_to(at);
                            } else {
                                diamond.line_to(at);
                            }
                        }
                        diamond.close();
                        if let Ok(path) = diamond.build() {
                            window.paint_path(path, rgba((color << 8) | 0xff));
                        }
                        if active || documented || event_count > 0 {
                            paint_disk(window, center, (r * 0.37).max(1.2), (color << 8) | 0xff);
                        }
                    },
                )
                .size(px(if live_scene {
                    positions::glyph_size(z)
                } else {
                    (20. * z).max(10.)
                }));
                if live_scene {
                    let side = positions::glyph_size(z);
                    let verified = observed_layout
                        .as_ref()
                        .is_some_and(|l| l.matched.contains(&id));
                    let tooltip = format!(
                        "{} · {} · {} · {}{}",
                        node.name,
                        mission_name(node),
                        level(node, self.farm.steel_path),
                        access_name(&access),
                        if verified {
                            ""
                        } else {
                            choose(" · позиция не проверена", " · position not verified")
                        }
                    );
                    let label = if event_count > 0 {
                        format!("{} · {event_count}", node.name)
                    } else {
                        node.name.clone()
                    };
                    let anchor_id = id.clone();
                    let opacity = if matched { 1. } else { 0.33 };
                    board = board.child(
                        div()
                            .absolute()
                            .left(px(x * z - side / 2.))
                            .top(px(y * z - side / 2.))
                            .size(px(side))
                            .child(
                                div()
                                    .id(format!("chart-map-node-{id}"))
                                    .role(gpui::Role::Button)
                                    .tab_index(0)
                                    .aria_label(tooltip.clone())
                                    .size_full()
                                    .rounded(px(3.))
                                    .cursor_pointer()
                                    .border_1()
                                    .border_color(rgba(if active {
                                        (map_accent << 8) | 0xb0
                                    } else {
                                        0
                                    }))
                                    .bg(rgba(if active { 0x263e48ef } else { 0x0b161c60 }))
                                    .focus_visible(move |s| s.border_color(rgb(map_accent)))
                                    .hover(move |s| {
                                        s.bg(rgba(0x263e48ef)).border_color(rgb(map_accent))
                                    })
                                    .opacity(opacity)
                                    .child(glyph)
                                    .tooltip(move |_, cx| {
                                        let text = tooltip.clone();
                                        cx.new(|_| MapMarkerTooltip(text, t)).into()
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.chart_show_node(anchor_id.clone(), group, false, cx)
                                    })),
                            ),
                    );
                    if let Some(&(lx, ly, lw, lh)) = observed_labels.get(&id) {
                        board = board.child(
                            div()
                                .absolute()
                                .left(px(lx))
                                .top(px(ly))
                                .w(px(lw))
                                .h(px(lh))
                                .child(
                                    div()
                                        .id(format!("chart-map-label-{id}"))
                                        .size_full()
                                        .px(px(3.))
                                        .rounded(px(3.))
                                        .bg(rgba(if active { 0x283c43ee } else { 0x0b161c98 }))
                                        .text_size(px(positions::label_font(z)))
                                        .line_height(px(lh))
                                        .text_color(rgb(color))
                                        .cursor_pointer()
                                        .line_clamp(1)
                                        .opacity(opacity)
                                        .hover(move |s| {
                                            s.bg(rgba(0x263e48ef)).text_color(rgb(map_accent))
                                        })
                                        .child(label)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.chart_show_node(id.clone(), group, false, cx)
                                        })),
                                ),
                        );
                    }
                    continue;
                }
                board = board.child(
                    div()
                        .absolute()
                        .left(px(x * z))
                        .top(px(y * z))
                        .w(px(REGION_MARKER_W * z))
                        .h(px(region_marker_height(z)))
                        .child(
                            div()
                                .id(format!("chart-map-node-{id}"))
                                .role(gpui::Role::Button)
                                .tab_index(0)
                                .aria_label(format!(
                                    "{} · {} · {} · {}",
                                    node.name,
                                    mission_name(node),
                                    level(node, self.farm.steel_path),
                                    access_name(&access)
                                ))
                                .size_full()
                                .flex()
                                .items_center()
                                .gap(px(if micro { 1. } else { 5. }))
                                .px(px(if micro { 1. } else { 5. }))
                                .rounded(px(5.))
                                .cursor_pointer()
                                .border_1()
                                .border_color(rgba(if active || documented {
                                    (map_accent << 8) | 0xb0
                                } else {
                                    0x52636c30
                                }))
                                .bg(rgba(if active { 0x283c43ee } else { 0x0b161cb8 }))
                                .focus_visible(move |s| s.border_color(rgb(map_accent)))
                                .hover(move |s| {
                                    s.bg(rgba(0x263e48ef)).border_color(rgb(map_accent))
                                })
                                .opacity(if matched { 1. } else { 0.33 })
                                .child(glyph)
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .min_w_0()
                                        .flex_1()
                                        .gap(px(1.))
                                        .child(
                                            div()
                                                .text_size(px(if micro {
                                                    10.
                                                } else {
                                                    (13. * z).clamp(11., 16.)
                                                }))
                                                .line_height(px(if micro { 11. } else { 16. }))
                                                .text_color(rgb(color))
                                                .line_clamp(1)
                                                .child(node.name.clone()),
                                        )
                                        .when(z >= 0.76, |el| {
                                            el.child(
                                                div()
                                                    .text_xs()
                                                    .text_color(rgb(map_muted))
                                                    .line_clamp(1)
                                                    .child(mission_name(node)),
                                            )
                                        }),
                                )
                                .when(event_count > 0, |el| {
                                    el.child(
                                        div()
                                            .text_size(px(9.))
                                            .text_color(rgb(if events.current() {
                                                map_accent
                                            } else {
                                                map_muted
                                            }))
                                            .child(format!("{event_count}")),
                                    )
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.chart_show_node(id.clone(), group, false, cx)
                                })),
                        ),
                );
            }
            for reference in &graph.references {
                let Some(&(x, y)) = marker_positions.get(&reference.id) else {
                    continue;
                };
                let (kind, glyph) = match reference.kind.as_str() {
                    "junction" => (choose("Переход", "Junction"), "◇"),
                    "hub" => (choose("Хаб", "Hub"), "⌂"),
                    "region" => (choose("Другой регион", "Other region"), "↗"),
                    _ => (choose("Нет в каталоге", "Outside catalogue"), "○"),
                };
                let ref_id = reference.id.clone();
                if live_scene {
                    let side = positions::glyph_size(z);
                    let name = positions::reference_label(&region.name_en, reference);
                    let is_landmark = reference.kind == "landmark";
                    let detail = if is_landmark {
                        choose(
                            "Игровой ориентир · вне каталога",
                            "Observed landmark · outside catalogue",
                        )
                    } else {
                        kind
                    };
                    let tooltip = format!("{} · {} · {}", reference.name, reference.region, detail);
                    let glyph = match reference.kind.as_str() {
                        "junction" | "region" => "↗",
                        "hub" | "landmark" => "□",
                        _ => "◇",
                    };
                    let mut anchor = div()
                        .id(format!("chart-map-reference-{ref_id}"))
                        .role(gpui::Role::Group)
                        .aria_label(tooltip.clone())
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(3.))
                        .border_1()
                        .border_color(rgba(0x84b0b160))
                        .bg(rgba(0x0b161c80))
                        .text_size(px((side - 2.).max(10.)))
                        .text_color(rgb(0xbde2e0))
                        .child(glyph)
                        .tooltip(move |_, cx| {
                            let text = tooltip.clone();
                            cx.new(|_| MapMarkerTooltip(text, t)).into()
                        });
                    if let Some(target) = reference.target_id.clone() {
                        anchor = anchor
                            .role(gpui::Role::Button)
                            .tab_index(0)
                            .cursor_pointer()
                            .focus_visible(move |s| s.border_color(rgb(map_accent)))
                            .hover(move |s| s.bg(rgba(0x29414aef)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_star_chart_node(target.clone(), cx)
                            }));
                    }
                    board = board.child(
                        div()
                            .absolute()
                            .left(px(x * z - side / 2.))
                            .top(px(y * z - side / 2.))
                            .size(px(side))
                            .child(anchor),
                    );
                    if let Some(&(lx, ly, lw, lh)) = observed_labels.get(&ref_id) {
                        let mut label = div()
                            .id(format!("chart-reference-label-{ref_id}"))
                            .size_full()
                            .px(px(3.))
                            .rounded(px(3.))
                            .bg(rgba(0x0b161c98))
                            .text_size(px(positions::label_font(z)))
                            .line_height(px(lh))
                            .text_color(rgb(0xbde2e0))
                            .line_clamp(1)
                            .child(name);
                        if let Some(target) = reference.target_id.clone() {
                            label = label
                                .cursor_pointer()
                                .hover(move |s| s.bg(rgba(0x29414aef)))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_star_chart_node(target.clone(), cx)
                                }));
                        }
                        board = board.child(
                            div()
                                .absolute()
                                .left(px(lx))
                                .top(px(ly))
                                .w(px(lw))
                                .h(px(lh))
                                .child(label),
                        );
                    }
                    continue;
                }
                let mut marker = div()
                    .id(format!("chart-map-reference-{ref_id}"))
                    .role(gpui::Role::Group)
                    .aria_label(format!(
                        "{} · {} · {} · {}",
                        reference.name,
                        reference.region,
                        kind,
                        choose("Наблюдаемый ориентир", "Observed game marker")
                    ))
                    .size_full()
                    .flex()
                    .items_center()
                    .gap(px(if micro { 2. } else { 5. }))
                    .px(px(if micro { 2. } else { 5. }))
                    .rounded(px(5.))
                    .border_1()
                    .border_color(rgba(0x84b0b1a0))
                    .bg(rgba(0x10232bd9))
                    .child(
                        div()
                            .text_size(px(if micro { 10. } else { 15. }))
                            .text_color(rgb(0x9ed4d1))
                            .child(glyph),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .flex_col()
                            .gap(px(1.))
                            .child(
                                div()
                                    .text_size(px(if micro {
                                        10.
                                    } else {
                                        (13. * z).clamp(11., 16.)
                                    }))
                                    .line_height(px(if micro { 11. } else { 16. }))
                                    .text_color(rgb(0xbde2e0))
                                    .line_clamp(1)
                                    .child(reference.name.clone()),
                            )
                            .when(z >= 0.76, |el| {
                                el.child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(map_muted))
                                        .line_clamp(1)
                                        .child(format!("{kind} · {}", reference.region)),
                                )
                            }),
                    );
                if let Some(target) = reference.target_id.clone() {
                    marker = marker
                        .role(gpui::Role::Button)
                        .tab_index(0)
                        .cursor_pointer()
                        .focus_visible(move |s| s.border_color(rgb(map_accent)))
                        .hover(move |s| s.bg(rgba(0x29414aef)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_star_chart_node(target.clone(), cx)
                        }));
                }
                board = board.child(
                    div()
                        .absolute()
                        .left(px(x * z))
                        .top(px(y * z))
                        .w(px(REGION_MARKER_W * z))
                        .h(px(region_marker_height(z)))
                        .child(marker),
                );
            }
        } else {
            drag_rects = system_layout
                .positions
                .iter()
                .map(|&(x, y)| (x, y, 120., 92.))
                .collect();
            for (index, region) in regions.iter().enumerate() {
                let id = region.id;
                let selected = self.star_chart.region == Some(id);
                let resource_match =
                    resource.is_none_or(|r| r.regions.iter().any(|ev| ev.region == id));
                let filter_active = !query.trim().is_empty()
                    || self.star_chart.access_filter != AccessFilter::All
                    || self.star_chart.events_only;
                let query_match = !filter_active
                    || data
                        .nodes
                        .iter()
                        .any(|n| n.region == id && self.chart_node_matches(n, query, events));
                let highlighted =
                    resource_match && query_match && (resource.is_some() || filter_active);
                let (x, y) = system_layout.positions[index];
                let access = self.region_access(region);
                let material = celestial(&region.name_en);
                let orb = gpui::canvas(
                    |_, _, _| (),
                    move |bounds, (), window, _| {
                        let r = (material.radius * z).min(f32::from(bounds.size.height) / 2. - 1.);
                        paint_celestial(window, bounds.center(), r, material);
                    },
                )
                .w(px(90. * z))
                .h(px(if micro { 48. * z } else { 53. * z }));
                let title = if z < 0.78 {
                    match region.name_en.as_str() {
                        "Kuva Fortress" => choose("Кува", "Kuva"),
                        "Dark Refractory, Deimos" => choose("Рефрактерий", "Refractory"),
                        "Eris Mortem" => choose("Эрида", "Eris"),
                        _ => region_name(region),
                    }
                } else if region.name_en == "Dark Refractory, Deimos" {
                    choose("Рефрактерий", "Refractory")
                } else {
                    region_name(region)
                };
                let event_count = events.region_count(id);
                board = board.child(
                    div()
                        .absolute()
                        .left(px(x * z))
                        .top(px(y * z))
                        .w(px(120. * z))
                        .h(px(overview_marker_height(z)))
                        .child(
                            div()
                                .id(("chart-marker", id as usize))
                                .role(gpui::Role::Button)
                                .tab_index(0)
                                .aria_label(format!(
                                    "{} · {} · {} · {}: {}",
                                    region_name(region),
                                    region.node_count,
                                    access_name(&access),
                                    choose("События", "Events"),
                                    event_count
                                ))
                                .size_full()
                                .relative()
                                .flex()
                                .flex_col()
                                .items_center()
                                .justify_center()
                                .gap(px(if micro { 0. } else { 2. }))
                                .p(px(if micro { 0.5 } else { 2. }))
                                .rounded(px(8.))
                                .border_1()
                                .border_color(rgba(if selected || highlighted {
                                    (map_accent << 8) | 0xa0
                                } else {
                                    0
                                }))
                                .bg(rgba(if selected { 0x14303c80 } else { 0 }))
                                .cursor_pointer()
                                .focus_visible(move |s| s.border_color(rgb(map_accent)))
                                .hover(move |s| {
                                    s.bg(rgba(0x29414a70))
                                        .border_color(rgba((map_accent << 8) | 0x98))
                                })
                                .opacity(if resource_match && query_match {
                                    1.
                                } else {
                                    0.38
                                })
                                .child(
                                    div()
                                        .text_size(px(if micro {
                                            9.5
                                        } else {
                                            (13. * z).clamp(11., 16.)
                                        }))
                                        .line_height(px(if micro { 10.5 } else { 14. }))
                                        .text_color(rgb(if highlighted || selected {
                                            map_accent
                                        } else {
                                            map_text
                                        }))
                                        .line_clamp(if micro { 1 } else { 2 })
                                        .child(title.to_owned()),
                                )
                                .child(orb)
                                .when(z >= 0.76, |el| {
                                    el.child(
                                        div()
                                            .text_size(px(10.))
                                            .line_height(px(12.))
                                            .text_color(rgb(map_muted))
                                            .child(format!(
                                                "{} · {}",
                                                region.node_count,
                                                match access {
                                                    Access::Open => "✓",
                                                    Access::Locked => "×",
                                                    Access::Unknown => "–",
                                                }
                                            )),
                                    )
                                })
                                .when(event_count > 0, |el| {
                                    el.child(
                                        div()
                                            .absolute()
                                            .top_0()
                                            .right_0()
                                            .rounded(px(3.))
                                            .px_1()
                                            .bg(rgba(0x0c1820ee))
                                            .text_size(px(9.))
                                            .text_color(rgb(if events.current() {
                                                map_accent
                                            } else {
                                                map_muted
                                            }))
                                            .child(format!("{event_count}")),
                                    )
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.chart_select_region(id, cx)
                                })),
                        ),
                );
            }
        }
        let controls = div()
            .flex()
            .items_center()
            .gap_1()
            .child(
                small(t, false)
                    .id("chart-zoom-out")
                    .role(gpui::Role::Button)
                    .tab_index(0)
                    .aria_label(choose("Уменьшить масштаб", "Zoom out"))
                    .child("−")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let view = this.chart_viewport_size();
                        this.star_chart.camera_mut(scene).zoom_at(
                            1. / 1.2,
                            (view.0 / 2., view.1 / 2.),
                            view,
                            world,
                        );
                        cx.notify();
                    })),
            )
            .child(muted(t, format!("{:.0}%", zoom * 100.)))
            .child(
                small(t, false)
                    .id("chart-zoom-in")
                    .role(gpui::Role::Button)
                    .tab_index(0)
                    .aria_label(choose("Увеличить масштаб", "Zoom in"))
                    .child("+")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let view = this.chart_viewport_size();
                        this.star_chart.camera_mut(scene).zoom_at(
                            1.2,
                            (view.0 / 2., view.1 / 2.),
                            view,
                            world,
                        );
                        cx.notify();
                    })),
            )
            .child(
                small(t, self.star_chart.camera(scene).zoom.is_none())
                    .id("chart-map-reset")
                    .role(gpui::Role::Button)
                    .tab_index(0)
                    .aria_label(choose("Вписать и центрировать карту", "Fit and center map"))
                    .child(choose("Вписать", "Fit"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        *this.star_chart.camera_mut(scene) = MapCamera::default();
                        this.star_chart.map_drag = None;
                        cx.notify();
                    })),
            );

        // Measure the actual clipped viewport, not the previous content layout.
        // On resize/first paint re-render once using the new bounds, keeping the
        // world center fixed. No continuous animation or scroll polling.
        let entity = cx.entity().downgrade();
        let measure = gpui::canvas(
            move |bounds, window, _| {
                let new = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                if (new.0 - view.0).abs() > 1. || (new.1 - view.1).abs() > 1. {
                    let entity = entity.clone();
                    window.on_next_frame(move |_, cx| {
                        let _ = entity.update(cx, |this, cx| {
                            if this.star_chart.measured_view != Some(new) {
                                this.star_chart.measured_view = Some(new);
                                cx.notify();
                            }
                        });
                    });
                }
            },
            |_, (), _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();

        let viewport = div()
            .id("chart-map-board")
            .track_scroll(&self.star_chart.map_scroll)
            .relative()
            .w_full()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .rounded(px(8.))
            .bg(rgba(0x07141cec))
            .cursor(if self.star_chart.map_drag.is_some() {
                gpui::CursorStyle::ClosedHand
            } else {
                gpui::CursorStyle::OpenHand
            })
            .role(gpui::Role::Group)
            .aria_label(choose(
                "Карта: колесо меняет масштаб, перетаскивание перемещает карту",
                "Map: wheel zooms, dragging pans",
            ))
            .tab_index(0)
            .on_scroll(cx.listener(move |this, event: &gpui::ScrollEvent, _, cx| {
                let view = this.chart_viewport_size();
                let bounds = this.star_chart.map_scroll.bounds();
                let anchor = (
                    f32::from(event.position.x - bounds.origin.x),
                    f32::from(event.position.y - bounds.origin.y),
                );
                let delta = event.delta.pixel_delta(px(18.));
                let dx = f32::from(delta.x);
                let dy = f32::from(delta.y);
                let camera = this.star_chart.camera_mut(scene);
                if event.source == gpui::ScrollSource::Touch {
                    camera.pan_by((dx, dy), view, world);
                } else if event.modifiers.shift {
                    camera.pan_by((if dx.abs() > 0. { dx } else { dy }, 0.), view, world);
                } else if dy.abs() >= dx.abs() {
                    if dy.abs() > 0. {
                        camera.zoom_at((dy / 430.).clamp(-0.9, 0.9).exp(), anchor, view, world);
                    }
                } else {
                    camera.pan_by((dx, 0.), view, world);
                }
                cx.stop_propagation();
                cx.notify();
            }))
            .on_pinch(cx.listener(move |this, event: &gpui::PinchEvent, _, cx| {
                let view = this.chart_viewport_size();
                let bounds = this.star_chart.map_scroll.bounds();
                let anchor = (
                    f32::from(event.position.x - bounds.origin.x),
                    f32::from(event.position.y - bounds.origin.y),
                );
                this.star_chart.camera_mut(scene).zoom_at(
                    (1. + event.delta).max(0.1),
                    anchor,
                    view,
                    world,
                );
                cx.stop_propagation();
                cx.notify();
            }))
            .on_mouse_down(
                gpui::MouseButton::Middle,
                cx.listener(|this, event: &gpui::MouseDownEvent, _, cx| {
                    this.star_chart.map_drag = Some((gpui::MouseButton::Middle, event.position));
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                    let view = this.chart_viewport_size();
                    let bounds = this.star_chart.map_scroll.bounds();
                    let point = (
                        f32::from(event.position.x - bounds.origin.x),
                        f32::from(event.position.y - bounds.origin.y),
                    );
                    let (z, origin) = this.star_chart.camera(scene).resolved(view, world);
                    // Only blank space starts a left drag; clicking a region still opens it.
                    let on_marker = drag_rects.iter().any(|&(x, y, w, h)| {
                        let left = origin.0 + x * z;
                        let top = origin.1 + y * z;
                        point.0 >= left
                            && point.0 <= left + w * z
                            && point.1 >= top
                            && point.1 <= top + h * z
                    });
                    if !on_marker {
                        this.star_chart.map_drag = Some((gpui::MouseButton::Left, event.position));
                        cx.notify();
                    }
                }),
            )
            .on_mouse_move(
                cx.listener(move |this, event: &gpui::MouseMoveEvent, _, cx| {
                    if let Some((button, last)) = this.star_chart.map_drag {
                        if event.pressed_button == Some(button) {
                            let view = this.chart_viewport_size();
                            this.star_chart.camera_mut(scene).pan_by(
                                (
                                    f32::from(event.position.x - last.x),
                                    f32::from(event.position.y - last.y),
                                ),
                                view,
                                world,
                            );
                            this.star_chart.map_drag = Some((button, event.position));
                        } else {
                            this.star_chart.map_drag = None;
                        }
                        cx.notify();
                    }
                }),
            )
            .on_mouse_up(
                gpui::MouseButton::Middle,
                cx.listener(|this, _, _, cx| {
                    if this.star_chart.map_drag.take().is_some() {
                        cx.notify();
                    }
                }),
            )
            .on_mouse_up(
                gpui::MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.star_chart.map_drag.take().is_some() {
                        cx.notify();
                    }
                }),
            )
            .on_mouse_up_out(
                gpui::MouseButton::Middle,
                cx.listener(|this, _, _, cx| {
                    if this.star_chart.map_drag.take().is_some() {
                        cx.notify();
                    }
                }),
            )
            .on_mouse_up_out(
                gpui::MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.star_chart.map_drag.take().is_some() {
                        cx.notify();
                    }
                }),
            )
            .on_key_down(cx.listener(move |this, event: &gpui::KeyDownEvent, _, cx| {
                let view = this.chart_viewport_size();
                let camera = this.star_chart.camera_mut(scene);
                match event.keystroke.key.as_str() {
                    "left" => camera.pan_by((48., 0.), view, world),
                    "right" => camera.pan_by((-48., 0.), view, world),
                    "up" => camera.pan_by((0., 48.), view, world),
                    "down" => camera.pan_by((0., -48.), view, world),
                    "+" | "=" => camera.zoom_at(1.2, (view.0 / 2., view.1 / 2.), view, world),
                    "-" => camera.zoom_at(1. / 1.2, (view.0 / 2., view.1 / 2.), view, world),
                    "home" => *camera = MapCamera::default(),
                    _ => return,
                }
                cx.stop_propagation();
                cx.notify();
            }))
            .child(measure)
            .child(board);
        div().flex().flex_col().min_h_0().gap_1()
            .child(div().flex().flex_wrap().justify_between().items_center().gap_1().child(tabs).child(controls))
            .child(viewport)
            .child(div().flex().items_center().gap_1()
                .child(div().flex_1().min_w_0().child(muted(t, if let Some(layout) = &observed_layout {
                    let count = nodes.iter().filter(|n| layout.matched.contains(&n.id)).count();
                    format!("{}: {count}/{} · {}: {} · {}",
                        choose("Наблюдаемые позиции", "Observed positions"), nodes.len(),
                        choose("Наблюдаемые линии", "Observed lines"), graph.edges.len(),
                        choose("колесо — масштаб", "wheel to zoom"))
                } else if selected_region.is_some() {
                    format!("{}: {} · {}", choose("Наблюдаемые линии", "Observed lines"), graph.edges.len(),
                        if short_scene { choose("компактный вид · колесо — масштаб", "compact view · wheel to zoom") }
                        else { choose("позиции не проверены · колесо — масштаб", "positions not verified · wheel to zoom") })
                } else {
                    if group == RegionGroup::Origin {
                        choose("Обзор сверён · колесо — масштаб к курсору · перетаскивание — обзор", "Observed overview · wheel zoom at cursor · drag to pan").to_owned()
                    } else {
                        choose("Схема · колесо — масштаб к курсору · перетаскивание — обзор", "Schematic · wheel zoom at cursor · drag to pan").to_owned()
                    }
                })))
                .child(small(t,self.star_chart.legend_open).id("chart-legend-toggle").role(gpui::Role::Button).aria_label(choose("Легенда", "Legend")).tab_index(0).focus_visible(move|s|s.border_color(rgb(t.accent)))
                    .child(choose("Легенда","Legend"))
                    .on_click(cx.listener(|this,_,_,cx| {this.star_chart.legend_open = !this.star_chart.legend_open;cx.notify();}))))
            .when(self.star_chart.legend_open, |el| el
                .child(crate::chart_world_events::legend(t))
                .child(muted(t, choose(
                    "Позиции и линии сверены вручную по игровым экранам 25.12.2026, приблизительны и неполны. Ненаблюдаемые позиции условны. Увеличьте масштаб, чтобы увидеть больше подписей. Сплошные линии — наблюдаемые связи, а не требования для открытия узлов; пунктир — декоративный. Отсутствие линии не означает отсутствие перехода. Ориентиры без карточки не входят в каталог. Цвет не подтверждает доступ игрока. Railjack не показан.",
                    "Positions and lines were measured by eye from live game screens on 2026-12-25; they are approximate and incomplete. Unobserved positions are schematic. Zoom to reveal more labels. Solid lines show manually observed relationships, not unlock routes; dashed guides are decorative. A missing line does not establish no route. Markers without a detail card are outside the catalogue. Color does not verify account access. Railjack is not shown."
                )))
                .when(selected_region.is_some(), |el| el.child(muted(t, format!(
                    "{}: {}/{} · {}",
                    choose("Совпадения каталога", "Catalogue matches"), graph.verified_nodes, nodes.len(), choose("ручное наблюдение 25.12.2026", "live observation 2026-12-25")
                )))))
    }

    fn chart_region_header(&self, region: &ChartRegion, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let area = region.name_en.clone();
        let access = self.region_access(region);
        panel(t).p_3().gap_2().child(div().flex().flex_wrap().items_center().justify_between().gap_2().child(div().flex().gap_2().items_center().child(div().text_lg().child(format!("{} · {}",region_name(region),region.node_count)))
            .child(small(t,false).id("chart-clear-region").child(choose("Все регионы","All regions")).on_click(cx.listener(|this,_,_,cx|{this.star_chart.region=None;this.star_chart.map_region=None;this.star_chart.selected_node=None;this.star_chart.node_offset=0;cx.notify();}))))
            .child(small(t,access==Access::Open).id("chart-region-access").child(format!("{}: {}",choose("Доступ вручную","Manual access"),access_name(&access))).on_click(cx.listener(move|this,_,_,cx|{let next=this.farm.constraints.regions.get(&area).cloned().unwrap_or_default().next();this.farm.constraints.regions.insert(area.clone(),next);this.farm.save_access();cx.notify();}))))
            .child(muted(t,choose("Отметки сохраняются отдельно для каждого режима. Nexus не знает реальный прогресс аккаунта.","Marks are saved separately for each path. Nexus does not know actual game account progress.")))
    }

    fn chart_region_events(
        &self,
        data: &ChartData,
        region: &ChartRegion,
        events: &crate::chart_world_events::Projection,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = THEMES[self.theme];
        let entries = events.region_nodes(region.id);
        let mut root = panel(t).p_2().gap_1().child(div().text_sm().child(format!(
            "{} · {}",
            if events.current() {
                choose("События региона", "Region events")
            } else {
                choose("События по снимку", "Snapshot events")
            },
            events.region_count(region.id)
        )));
        if entries.is_empty() {
            return root.child(muted(
                t,
                choose(
                    "Нет подтверждённых меток на узлах этого региона.",
                    "No confirmed node markers in this region.",
                ),
            ));
        }
        for (id, _) in entries.iter().take(5) {
            let Some(node) = data.nodes.iter().find(|n| n.id == *id) else {
                continue;
            };
            let id = node.id.clone();

            let group = region.group;
            root = root.child(
                button(t, false)
                    .id(format!("chart-region-event-{id}"))
                    .role(gpui::Role::Button)
                    .p_2()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap_1()
                    .min_w_0()
                    .tab_index(0)
                    .aria_label(format!("{} · {}", node.name, choose("События", "Events")))
                    .focus_visible(move |s| s.border_color(rgb(t.accent)))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .w_full()
                            .child(node.name.clone())
                            .child("›"),
                    )
                    .child(crate::chart_world_events::node_badges(t, events, &id))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.chart_show_node(id.clone(), group, false, cx)
                    })),
            );
        }
        if entries.len() > 5 {
            root = root.child(
                small(t, false)
                    .id("chart-region-all-events")
                    .child(format!(
                        "{} ({})",
                        choose("Все узлы с событиями", "All event nodes"),
                        entries.len()
                    ))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.chart_search_kind(SearchKind::Nodes, cx);
                        this.star_chart.access_filter = AccessFilter::All;
                        this.star_chart.events_only = true;
                        this.star_chart.node_offset = 0;
                        this.star_chart
                            .inspector_scroll
                            .set_offset(Default::default());
                        cx.notify();
                    })),
            );
        }
        root
    }

    fn chart_node_connections(
        &self,
        data: &ChartData,
        node: &ChartNode,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = THEMES[self.theme];
        let graph = topology::region_graph(data, node.region);
        let mut neighbors = graph
            .edges
            .iter()
            .filter_map(|(a, b)| {
                if a == &node.id {
                    Some(b.as_str())
                } else if b == &node.id {
                    Some(a.as_str())
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        neighbors.sort_unstable();
        neighbors.dedup();
        let mut root = panel(t).p_2().gap_1().child(div().text_sm().child(choose(
            "Наблюдаемые линии · неполные данные",
            "Observed lines · incomplete data",
        )));
        if neighbors.is_empty() {
            return root.child(muted(t,choose("Связи этого узла не удалось зафиксировать. Это не означает, что переходов нет.","No observed lines recorded for this node. This does not establish that no routes exist.")));
        }
        let mut list = div().flex().flex_wrap().gap_1();
        for id in neighbors {
            if let Some(target) = data.nodes.iter().find(|n| n.id == id) {
                let target_id = target.id.clone();
                list = list.child(
                    small(t, false)
                        .id(format!("chart-link-{}", target.id))
                        .role(gpui::Role::Button)
                        .aria_label(format!("{} · {}", target.name, node_region(target)))
                        .child(format!("{} · {} ↗", target.name, node_region(target)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_star_chart_node(target_id.clone(), cx)
                        })),
                );
            } else if let Some(reference) = graph.references.iter().find(|r| r.id == id) {
                let kind = match reference.kind.as_str() {
                    "junction" => choose("Переход", "Junction"),
                    "hub" => choose("Хаб", "Hub"),
                    _ => choose("Вне каталога", "Outside catalogue"),
                };
                list = list.child(
                    div()
                        .rounded(px(5.))
                        .border_1()
                        .border_color(rgba(t.border))
                        .p_1()
                        .child(muted(t, format!("{} · {kind}", reference.name))),
                );
            }
        }
        root = root.child(list).child(muted(
            t,
            choose(
                "Линии не означают, что узлы доступны игроку.",
                "Links do not establish account access.",
            ),
        ));
        root
    }

    fn chart_inspector_node(
        &self,
        data: &ChartData,
        node: &ChartNode,
        resource: Option<&ChartResource>,
        events: &crate::chart_world_events::Projection,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = THEMES[self.theme];
        let count = if self.farm.steel_path {
            0
        } else {
            data.mission_rewards
                .get(&node.id)
                .map_or(0, |rows| rows.len())
        };
        let relic_count = if self.farm.steel_path {
            0
        } else {
            data.mission_rewards.get(&node.id).map_or(0, |rows| {
                rows.iter()
                    .filter(|r| r.is_relic && r.catalog_id.is_some())
                    .count()
            })
        };
        let mut root = div()
            .flex()
            .flex_col()
            .gap_2()
            .min_w_0()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_between()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .flex_1()
                            .child(div().text_lg().child(node.name.clone()))
                            .child(muted(t, format!("{} · {}", node_region(node), node.id))),
                    )
                    .child(
                        small(t, false)
                            .id("chart-node-detail-close")
                            .role(gpui::Role::Button)
                            .aria_label(choose("К списку узлов", "Back to node list"))
                            .tab_index(0)
                            .focus_visible(move |s| s.border_color(rgb(t.accent)))
                            .child(choose("← К списку", "← Back to list"))
                            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, _, cx| {
                                if matches!(event.keystroke.key.as_str(), "escape") {
                                    this.chart_close_node(cx);
                                    cx.stop_propagation();
                                }
                            }))
                            .on_click(cx.listener(|this, _, _, cx| this.chart_close_node(cx))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_1()
                    .child(
                        small(t, !self.star_chart.rewards_tab)
                            .id("chart-node-details-tab")
                            .role(gpui::Role::Tab)
                            .aria_selected(!self.star_chart.rewards_tab)
                            .aria_label(choose("Миссия и события", "Mission & events"))
                            .tab_index(0)
                            .focus_visible(move |s| s.border_color(rgb(t.accent)))
                            .child(choose("Миссия и события", "Mission & events"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.star_chart.rewards_tab = false;
                                cx.notify();
                            })),
                    )
                    .child(
                        small(t, self.star_chart.rewards_tab)
                            .id("chart-node-rewards-tab")
                            .role(gpui::Role::Tab)
                            .aria_selected(self.star_chart.rewards_tab)
                            .aria_label(choose("Награды", "Rewards"))
                            .tab_index(0)
                            .focus_visible(move |s| s.border_color(rgb(t.accent)))
                            .child(if count > 0 {
                                format!("{} · {count}", choose("Награды", "Rewards"))
                            } else {
                                choose("Награды", "Rewards").into()
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.star_chart.rewards_tab = true;
                                cx.notify();
                            })),
                    ),
            );
        if self.star_chart.rewards_tab {
            if relic_count > 0 {
                root = root.child(
                    small(t, self.star_chart.relic_rewards_only)
                        .id("chart-node-relic-filter")
                        .role(gpui::Role::Button)
                        .aria_label(choose("Только реликвии", "Relics only"))
                        .tab_index(0)
                        .focus_visible(move |s| s.border_color(rgb(t.accent)))
                        .child(format!(
                            "{} · {relic_count}",
                            choose("Только реликвии", "Relics only")
                        ))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.star_chart.relic_rewards_only =
                                !this.star_chart.relic_rewards_only;
                            this.star_chart
                                .rewards_scroll
                                .set_offset(Default::default());
                            cx.notify();
                        })),
                );
            }
            root.child(self.chart_rewards_view(
                data,
                node,
                self.star_chart.relic_rewards_only && !self.farm.steel_path,
                cx,
            ))
        } else {
            if !events.node(&node.id).is_empty() {
                root = root.child(
                    panel(t)
                        .p_2()
                        .child(crate::chart_world_events::node_details(t, events, &node.id)),
                );
            } else {
                root = root.child(muted(
                    t,
                    choose(
                        "На выбранном узле нет подтверждённых меток событий.",
                        "No confirmed event markers on this node.",
                    ),
                ));
            }
            root.child(self.chart_node_connections(data, node, cx))
                .child(self.chart_node_detail(node, resource, cx))
        }
    }

    fn chart_node_list(
        &self,
        data: &ChartData,
        region: Option<&ChartRegion>,
        resource: Option<&ChartResource>,
        query: &str,
        events: &crate::chart_world_events::Projection,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = THEMES[self.theme];
        let matches: Vec<_> = data
            .nodes
            .iter()
            .filter(|n| {
                region.is_none_or(|r| r.id == n.region) && self.chart_node_matches(n, query, events)
            })
            .collect();
        let start = self
            .star_chart
            .node_offset
            .min(matches.len().saturating_sub(1) / NODE_PAGE * NODE_PAGE);
        let mut root = panel(t).p_3().gap_1().child(div().text_lg().child(format!(
            "{} · {}",
            choose("Узлы миссий", "Mission nodes"),
            matches.len()
        )));
        if matches.is_empty() {
            return root.child(muted(
                t,
                choose("Нет узлов по этому запросу.", "No matching nodes."),
            ));
        }
        for node in matches.iter().skip(start).take(NODE_PAGE) {
            let id = node.id.clone();
            let region_id = node.region;
            let group = data
                .regions
                .iter()
                .find(|r| r.id == region_id)
                .map_or(RegionGroup::Origin, |r| r.group);
            let known_reward = !self.farm.steel_path
                && resource.is_some_and(|r| r.drops.iter().any(|d| d.node_id == id));

            root = root.child(
                button(t, self.star_chart.selected_node.as_ref() == Some(&id))
                    .id(format!("chart-node-{id}"))
                    .role(gpui::Role::Button)
                    .aria_label(format!("{} · {}", node.name, node_region(node)))
                    .p_2()
                    .flex()
                    .items_center()
                    .gap_2()
                    .min_w_0()
                    .tab_index(0)
                    .focus_visible(move |s| s.border_color(rgb(t.accent)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .items_center()
                                    .gap_2()
                                    .child(node.name.clone())
                                    .when(known_reward, |el| {
                                        el.child(muted(
                                            t,
                                            choose("Подтверждённая награда", "Documented reward"),
                                        ))
                                    }),
                            )
                            .child(muted(
                                t,
                                format!(
                                    "{} · {} · {}",
                                    node_region(node),
                                    mission_name(node),
                                    faction_name(node)
                                ),
                            ))
                            .when(!events.node(&id).is_empty(), |el| {
                                el.child(crate::chart_world_events::node_badges(t, events, &id))
                            }),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .flex()
                            .flex_col()
                            .items_end()
                            .gap_1()
                            .child(level(node, self.farm.steel_path))
                            .child(muted(t, access_name(&self.node_access(node)))),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.chart_show_node(id.clone(), group, false, cx);
                    })),
            );
        }
        if start > 0 || start + NODE_PAGE < matches.len() {
            let can_next = start + NODE_PAGE < matches.len();
            root =
                root.child(
                    div()
                        .flex()
                        .justify_between()
                        .items_center()
                        .child(small(t, false).id("chart-node-prev").child("‹").on_click(
                            cx.listener(|this, _, _, cx| {
                                this.star_chart.node_offset =
                                    this.star_chart.node_offset.saturating_sub(NODE_PAGE);
                                cx.notify();
                            }),
                        ))
                        .child(muted(
                            t,
                            format!(
                                "{} / {}",
                                start / NODE_PAGE + 1,
                                matches.len().div_ceil(NODE_PAGE)
                            ),
                        ))
                        .child(small(t, false).id("chart-node-next").child("›").on_click(
                            cx.listener(move |this, _, _, cx| {
                                if can_next {
                                    this.star_chart.node_offset = start + NODE_PAGE;
                                    cx.notify();
                                }
                            }),
                        )),
                );
        }
        root
    }

    fn chart_node_detail(
        &self,
        node: &ChartNode,
        resource: Option<&ChartResource>,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = THEMES[self.theme];
        let id = node.id.clone();
        let item_id = id.clone();
        let access = self.node_access(node);
        let region_closed =
            self.farm.constraints.regions.get(&node.region_en) == Some(&Access::Locked);
        let mut detail = panel(t)
            .p_4()
            .gap_2()
            .border_color(rgba((t.accent << 8) | 0x60));
        if !crate::i18n::is_english() && !node.name_ru.is_empty() && node.name_ru != node.name {
            detail = detail.child(muted(t, node.name_ru.clone()));
        }
        let mut fields = div().grid().grid_cols(1).gap_2();
        for (label, value) in [
            (choose("Тип миссии", "Mission type"), mission_name(node)),
            (choose("Фракция", "Faction"), faction_name(node)),
            (
                choose("Уровни противников", "Enemy levels"),
                level(node, self.farm.steel_path),
            ),
        ] {
            fields = fields.child(panel(t).p_3().gap_1().child(muted(t, label)).child(value));
        }
        detail = detail.child(fields);
        if node.mastery_req.is_some_and(|rank| rank > 0) {
            detail = detail.child(muted(
                t,
                format!(
                    "{}: {}",
                    choose(
                        "Требование ранга (каталог)",
                        "Mastery requirement (catalogue)"
                    ),
                    node.mastery_req.unwrap_or_default()
                ),
            ));
        }
        detail = detail.child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(
                    small(t, false)
                        .id("chart-node-library")
                        .child(choose("В библиотеку →", "Open Library →"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_full_item(item_id.clone(), cx)
                        })),
                )
                .child(
                    small(t, access == Access::Open)
                        .id("chart-node-access")
                        .child(format!(
                            "{}: {}",
                            choose("Доступ вручную", "Manual access"),
                            access_name(&access)
                        ))
                        .when(region_closed, |el| el.opacity(0.45))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !region_closed {
                                let next = this
                                    .farm
                                    .constraints
                                    .nodes
                                    .get(&id)
                                    .cloned()
                                    .unwrap_or_default()
                                    .next();
                                this.farm.constraints.nodes.insert(id.clone(), next);
                                this.farm.save_access();
                                cx.notify();
                            }
                        })),
                ),
        );
        if region_closed {
            detail = detail.child(muted(
                t,
                choose(
                    "Регион вручную отмечен закрытым. Сначала измени отметку региона.",
                    "Region manually marked locked. Change the region mark first.",
                ),
            ));
        }
        if node.mission_en.is_none() || node.faction_en.is_none() {
            detail = detail.child(muted(
                t,
                choose(
                    "Неподтверждённые типы и фракции не угадываем по номеру индекса.",
                    "Unknown types and factions are not inferred from numeric indices.",
                ),
            ));
        }
        if let Some(resource) = resource {
            if self.farm.steel_path {
                return detail.child(div().text_lg().child(resource_name(resource).to_owned()))
                    .child(muted(t, choose("Отдельные шансы наград Стального пути для этого узла не подтверждены. Переключись на обычный режим для исходных данных.", "Separate Steel Path reward odds for this node are not verified. Switch to Normal Path for source data.")));
            }
            let rows: Vec<_> = resource
                .drops
                .iter()
                .filter(|d| d.node_id == node.id)
                .collect();
            detail = detail.child(div().text_lg().child(resource_name(resource).to_owned()));
            if rows.is_empty() {
                detail=detail.child(muted(t,choose("Нет подтверждённой строки награды именно для этого узла. Региональная подсказка не является гарантией выпадения.","No confirmed reward row for this node. Regional guidance is not a guaranteed drop.")));
            }
            for row in rows.iter().take(12) {
                detail=detail.child(div().flex().gap_2().items_center().justify_between().border_t_1().border_color(rgba(t.border)).py_2().child(div().flex_1().min_w_0().flex().flex_col().gap_1().child(row.location.clone()).child(muted(t,format!("{}{}",row.reward,if row.detail.is_empty(){String::new()}else{format!(" · {}",row.detail)}))).child(muted(t,if row.from_cached_table {choose("Сохранённая официальная таблица · шанс за бросок награды","Cached official table · reward roll chance")}else{choose("Данные каталога · исходный шанс","Catalogue · source chance")}))).child(div().text_color(rgb(t.accent)).child(if matches!(row.scope,SourceScope::RewardRoll|SourceScope::CatalogueReward){acquisition::percent(row.chance)}else{"—".into()})));
            }
        }
        detail
    }
}

#[cfg(test)]
mod access_filter_tests {
    use super::*;
    #[test]
    fn chart_zoom_fits_only_as_far_as_readable() {
        assert_eq!(fitted_zoom(720., 480., 864., 504.), 720. / 864.);
        assert_eq!(fitted_zoom(240., 140., 864., 504.), MIN_CHART_ZOOM);
        assert_eq!(fitted_zoom(1440., 800., 864., 504.), 1.);
        assert_eq!(fitted_zoom(0., 0., 864., 504.), 1.);
    }

    #[test]
    fn camera_zoom_preserves_cursor_world_point_and_reverses() {
        let view = (640., 420.);
        let world = (864., 516.);
        let anchor = (460., 140.);
        let mut camera = MapCamera::default();
        let (zoom, before) = camera.resolved(view, world);
        let point = ((anchor.0 - before.0) / zoom, (anchor.1 - before.1) / zoom);
        camera.zoom_at(1.35, anchor, view, world);
        let (zoom, after) = camera.resolved(view, world);
        assert!((after.0 + point.0 * zoom - anchor.0).abs() < 0.01);
        assert!((after.1 + point.1 * zoom - anchor.1).abs() < 0.01);
        camera.zoom_at(1. / 1.35, anchor, view, world);
        let (_, roundtrip) = camera.resolved(view, world);
        assert!((roundtrip.0 - before.0).abs() < 0.01);
        assert!((roundtrip.1 - before.1).abs() < 0.01);
    }
    #[test]
    fn repeated_camera_events_and_pan_stay_bounded() {
        let view = (530., 260.);
        let world = (864., 516.);
        let mut camera = MapCamera::default();
        for _ in 0..50 {
            camera.zoom_at(1.3, (500., 240.), view, world);
        }
        assert_eq!(camera.resolved(view, world).0, MAX_CHART_ZOOM);
        camera.pan_by((100000., -100000.), view, world);
        let (zoom, offset) = camera.resolved(view, world);
        assert_eq!(offset, clamp_origin(offset, view, world, zoom));
        assert!(offset.0 <= 72.01 && offset.1 + world.1 * zoom >= view.1 - 72.01);
        for _ in 0..60 {
            camera.zoom_at(0.7, (20., 10.), view, world);
        }
        assert_eq!(camera.resolved(view, world).0, MIN_CHART_ZOOM);
        camera = MapCamera::default();
        let (zoom, origin) = camera.resolved(view, world);
        assert!((origin.0 - (view.0 - world.0 * zoom) / 2.).abs() < 0.01);
        assert!((origin.1 - (view.1 - world.1 * zoom) / 2.).abs() < 0.01);
    }
    #[test]
    fn camera_preserves_center_on_resize_and_systems_are_independent() {
        let view = (640., 400.);
        let new_view = (800., 460.);
        let world = (864., 516.);
        let mut cameras = [MapCamera::default(); 3];
        let origin = camera_index(RegionGroup::Origin);
        let tau = camera_index(RegionGroup::Tau);
        cameras[origin].zoom_at(1.7, (320., 200.), view, world);
        let (z, p) = cameras[origin].resolved(view, world);
        let (new_z, q) = cameras[origin].resolved(new_view, world);
        assert_eq!(z, new_z);
        assert!(((view.0 / 2. - p.0) / z - (new_view.0 / 2. - q.0) / new_z).abs() < 0.01);
        assert!(((view.1 / 2. - p.1) / z - (new_view.1 / 2. - q.1) / new_z).abs() < 0.01);
        assert!(cameras[tau].zoom.is_none() && cameras[tau].center.is_none());
    }
    fn map_region(index: usize, name: &str, group: RegionGroup) -> ChartRegion {
        ChartRegion {
            id: index as u32,
            name_en: name.into(),
            name_ru: name.into(),
            group,
            node_count: 1,
        }
    }
    #[test]
    fn maps_all_system_groups_and_future_regions_without_overlapping_markers() {
        for (group, names) in [
            (
                RegionGroup::Origin,
                ORIGIN_SLOTS
                    .iter()
                    .map(|(name, _, _)| *name)
                    .collect::<Vec<_>>(),
            ),
            (
                RegionGroup::Special,
                vec!["Dark Refractory, Deimos", "Duviri", "Zariman", "Höllvania"],
            ),
            (RegionGroup::Tau, vec!["Fornax", "Perita"]),
        ] {
            let regions: Vec<_> = names
                .into_iter()
                .chain([
                    "Future A", "Future B", "Future C", "Future D", "Future E", "Future F",
                    "Future G",
                ])
                .enumerate()
                .map(|(i, name)| map_region(i, name, group))
                .collect();
            let refs = regions.iter().collect::<Vec<_>>();
            let layout = MapLayout::for_regions(group, &refs);
            assert_eq!(layout.positions.len(), regions.len());
            for z in [MIN_CHART_ZOOM, 1., MAX_CHART_ZOOM] {
                let w = 120. * z;
                let h = overview_marker_height(z);
                for (i, &(x, y)) in layout.positions.iter().enumerate() {
                    assert!(
                        x >= 0.
                            && y >= 0.
                            && x * z + w <= layout.world.0 * z + 0.01
                            && y * z + h <= layout.world.1 * z + 0.01
                    );
                    for &(u, v) in &layout.positions[i + 1..] {
                        assert!(
                            (x - u).abs() * z >= w - 0.01 || (y - v).abs() * z >= h - 0.01,
                            "{group:?} overlapping at {z}: ({x},{y}) and ({u},{v})"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn regional_layout_fits_all_catalogue_counts_and_fornax() {
        for (count, fornax) in (0..=32).map(|n| (n, false)).chain([(6, true)]) {
            let layout = RegionLayout::for_nodes(count, fornax);
            assert_eq!(layout.positions.len(), count);
            for z in [MIN_CHART_ZOOM, 0.65, 1., MAX_CHART_ZOOM] {
                for (i, &(x, y)) in layout.positions.iter().enumerate() {
                    let w = REGION_MARKER_W * z;
                    let h = region_marker_height(z);
                    assert!(
                        x >= 0.
                            && y >= 0.
                            && x * z + w <= layout.world.0 * z + 0.01
                            && y * z + h <= layout.world.1 * z + 0.01
                    );
                    assert!(
                        layout.positions[i + 1..]
                            .iter()
                            .all(|&(u, v)| (x - u).abs() * z >= w - 0.01
                                || (y - v).abs() * z >= h - 0.01)
                    );
                }
            }
        }
        let world = RegionLayout::for_nodes(18, false).world;
        let view = (540., 220.);
        let (zoom, origin) = MapCamera::default().resolved(view, world);
        assert!(world.0 * zoom <= view.0 + 0.01 && world.1 * zoom <= view.1 + 0.01);
        assert!(origin.0 >= -0.01 && origin.1 >= -0.01);
        let world = (960., 550.);
        let (zoom, origin) = MapCamera::default().resolved(view, world);
        assert!(world.0 * zoom <= view.0 + 0.01 && world.1 * zoom <= view.1 + 0.01);
        assert!(origin.0 >= -0.01 && origin.1 >= -0.01);
    }

    #[test]
    fn wide_short_compact_maps_fit_actual_720_window_viewport() {
        let view = (560., 145.);
        for (group, names) in [
            (
                RegionGroup::Origin,
                ORIGIN_SLOTS.iter().map(|(n, _, _)| *n).collect::<Vec<_>>(),
            ),
            (
                RegionGroup::Special,
                vec!["Dark Refractory, Deimos", "Duviri", "Zariman", "Höllvania"],
            ),
            (RegionGroup::Tau, vec!["Fornax", "Perita"]),
        ] {
            let regions = names
                .into_iter()
                .enumerate()
                .map(|(i, n)| map_region(i, n, group))
                .collect::<Vec<_>>();
            let refs = regions.iter().collect::<Vec<_>>();
            let layout = MapLayout::compact(group, &refs);
            let (z, origin) = MapCamera::default().resolved(view, layout.world);
            assert!(layout.world.0 * z <= view.0 + 0.01 && layout.world.1 * z <= view.1 + 0.01);
            assert!(origin.0 >= -0.01 && origin.1 >= -0.01);
            assert!(z >= 0.45);
            assert_eq!(layout.positions.len(), regions.len());
            assert!(layout.positions.iter().enumerate().all(|(i, &(x, y))| {
                x >= 0.
                    && y >= 0.
                    && x + 120. <= layout.world.0 + 0.01
                    && y + 92. <= layout.world.1 + 0.01
                    && layout.positions[i + 1..]
                        .iter()
                        .all(|&(u, v)| (x - u).abs() >= 120. - 0.01 || (y - v).abs() >= 92. - 0.01)
            }));
        }
        for (n, fornax) in (1..=22).map(|n| (n, false)).chain([(6, true)]) {
            let layout = RegionLayout::compact(n, fornax);
            let (z, origin) = MapCamera::default().resolved(view, layout.world);
            assert!(layout.world.0 * z <= view.0 + 0.01 && layout.world.1 * z <= view.1 + 0.01);
            assert!(origin.0 >= -0.01 && origin.1 >= -0.01);
            assert!(REGION_MARKER_W * z >= 80.);
            assert_eq!(layout.positions.len(), n);
            assert!(layout.positions.iter().enumerate().all(|(i, &(x, y))| {
                x >= 0.
                    && y >= 0.
                    && x + REGION_MARKER_W <= layout.world.0 + 0.01
                    && y + 52. <= layout.world.1 + 0.01
                    && layout.positions[i + 1..].iter().all(|&(u, v)| {
                        (x - u).abs() >= REGION_MARKER_W - 0.01 || (y - v).abs() >= 52. - 0.01
                    })
            }));
        }
    }
    #[test]
    fn schematic_orbit_positions_do_not_overlap() {
        for count in 5..=32 {
            let layout = RegionLayout::orbit(count);
            assert_eq!(layout.positions.len(), count);
            for (i, &(x, y)) in layout.positions.iter().enumerate() {
                assert!(
                    x >= 0.
                        && y >= 0.
                        && x + REGION_MARKER_W <= layout.world.0 + 0.01
                        && y + 52. <= layout.world.1 + 0.01
                );
                assert!(
                    layout.positions[i + 1..]
                        .iter()
                        .all(|&(u, v)| (x - u).abs() >= REGION_MARKER_W - 0.01
                            || (y - v).abs() >= 52. - 0.01),
                    "orbit count {count}: overlap at {x},{y}"
                );
            }
        }
    }

    #[test]
    fn region_cameras_are_independent_from_overview() {
        let mut state = StarChartState::default();
        let region = MapScene::Region(2);
        let other = MapScene::Region(3);
        state
            .camera_mut(region)
            .zoom_at(1.7, (240., 130.), (540., 300.), (900., 500.));
        assert!(state.camera(region).zoom.is_some());
        assert!(state.camera(other).zoom.is_none());
        assert!(
            state
                .camera(MapScene::System(RegionGroup::Origin))
                .zoom
                .is_none()
        );
    }

    #[test]
    fn accessibility_filters_keep_unknown_separate() {
        for access in [Access::Open, Access::Unknown, Access::Locked] {
            assert!(AccessFilter::All.matches(&access));
            assert_eq!(AccessFilter::Open.matches(&access), access == Access::Open);
            assert_eq!(
                AccessFilter::Unknown.matches(&access),
                access == Access::Unknown
            );
            assert_eq!(
                AccessFilter::Locked.matches(&access),
                access == Access::Locked
            );
        }
    }
}
