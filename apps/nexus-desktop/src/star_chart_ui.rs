//! Interactive schematic based on current public catalogue nodes. No game-asset map
//! or unverified links: pan/zoom positions are intentionally illustrative.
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

const NODE_PAGE: usize = 24;
const RESOURCE_PAGE: usize = 16;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum SearchKind {
    #[default]
    Nodes,
    Resources,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum AccessFilter {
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
    query: String,
    kind: SearchKind,
    access_filter: AccessFilter,
    events_only: bool,
    group: RegionGroup,
    region: Option<u32>,
    selected_node: Option<String>,
    resource: Option<String>,
    node_offset: usize,
    resource_offset: usize,
    map_scroll: ScrollHandle,
    zoom: f32,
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
            zoom: 1.,
        }
    }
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
        self.star_chart.query = value;
        self.star_chart.node_offset = 0;
        self.star_chart.resource_offset = 0;
        cx.notify();
    }
    pub(crate) fn open_star_chart_node(&mut self, id: String, cx: &mut Context<Self>) {
        self.star_chart.selected_node = Some(id.clone());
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
        self.navigate(STAR_CHART_SECTION, cx);
        self.section_scroll[STAR_CHART_SECTION].set_offset(gpui::point(px(0.), px(0.)));
        cx.notify();
    }
    pub(crate) fn open_star_chart_resource(&mut self, id: String, cx: &mut Context<Self>) {
        self.chart_select_resource(id, cx);
        self.navigate(STAR_CHART_SECTION, cx);
        cx.notify();
    }
    fn chart_select_region(&mut self, region: u32, cx: &mut Context<Self>) {
        self.star_chart.region = Some(region);
        self.star_chart.selected_node = None;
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
        cx.notify();
    }
    fn chart_search_kind(&mut self, kind: SearchKind, cx: &mut Context<Self>) {
        self.star_chart.kind = kind;
        self.star_chart.query.clear();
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
            .gap_2()
            .child(muted(t, choose("Доступность узлов", "Node availability")));
        for (index, filter) in AccessFilter::ALL.into_iter().enumerate() {
            row = row.child(
                small(t, self.star_chart.access_filter == filter)
                    .id(("chart-access-filter", index))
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
        let mut root = crate::design_ui::page(t).gap_3().child(
            div()
                .flex()
                .flex_wrap()
                .justify_between()
                .items_center()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_size(px(24.))
                                .line_height(px(32.))
                                .child(choose("Звёздная карта", "Star Chart")),
                        )
                        .child(muted(
                            t,
                            choose(
                                "Регионы, миссии и подтверждённые места получения ресурсов",
                                "Regions, missions and documented resource locations",
                            ),
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_2()
                        .items_center()
                        .child(self.path_switch(cx))
                        .child(
                            button(t, false)
                                .id("chart-reload")
                                .child(if self.star_chart.loading {
                                    choose("Загрузка…", "Loading…")
                                } else {
                                    choose("Обновить из каталога", "Reload catalogue")
                                })
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.load_star_chart(true, cx)),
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
        root = root.child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .child(crate::chart_world_events::status(t, &events))
                .child(muted(
                    t,
                    format!(
                        "{} · {}: {marked} · {}: {locked} · {}: {unknown}",
                        choose("Ручные отметки", "Manual marks"),
                        choose("Доступно", "Open"),
                        choose("Закрыто", "Locked"),
                        choose("Не отмечено", "Unmarked")
                    ),
                )),
        );
        let selected_resource = self
            .star_chart
            .resource
            .as_ref()
            .and_then(|id| data.resources.iter().find(|r| &r.id == id));
        let mut top = div().flex().flex_wrap().gap_2().items_center();
        for (index, kind) in [(0, SearchKind::Nodes), (1, SearchKind::Resources)] {
            top = top.child(
                tab(t, self.star_chart.kind == kind)
                    .id(("chart-search-kind", index as usize))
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
                .gap_2()
                .child(top)
                .child(
                    div()
                        .flex_1()
                        .min_w(px(210.))
                        .border_1()
                        .border_color(rgba(t.border))
                        .rounded(px(8.))
                        .child(tr(self.star_chart_query.clone())),
                ),
        );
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
            root = root.child(selected);
        }
        if self.star_chart.kind == SearchKind::Resources {
            root = root.child(self.chart_resource_results(data, cx));
        }
        let query = if self.star_chart.kind == SearchKind::Nodes {
            self.star_chart.query.as_str()
        } else {
            ""
        };
        root = root.child(self.chart_node_filters(t, cx));
        root = root.child(self.chart_map(data, selected_resource, query, &events, cx));
        if self.farm.steel_path {
            root = root.child(muted(t, choose("Уровни Стального пути: обычные миссии +100, Арчвинг +50, Тау 170–175; особые варианты могут отличаться. Отметки доступа отдельные, шансы без подтверждения не переносим.","Steel Path levels: standard +100, Archwing +50, Tau 170–175; special variants may differ. Separate access marks; unverified odds are not carried over.")));
        }
        let selected_region = self
            .star_chart
            .region
            .and_then(|id| data.regions.iter().find(|r| r.id == id));
        let mut drill = div().flex().flex_col().gap_3().min_w_0();
        if let Some(region) = selected_region {
            drill = drill.child(self.chart_region_header(region, cx));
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
        let selected_node = self
            .star_chart
            .selected_node
            .as_ref()
            .and_then(|id| data.nodes.iter().find(|n| &n.id == id));
        if let Some(node) = selected_node {
            drill = drill.child(self.chart_node_detail(node, selected_resource, cx));
            if !events.node(&node.id).is_empty() {
                drill = drill.child(
                    panel(t)
                        .p_3()
                        .child(crate::chart_world_events::node_details(
                            t, &events, &node.id,
                        )),
                );
            }
            drill = drill.child(self.chart_rewards_view(data, node, cx));
        }
        if selected_region.is_some()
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
        root = root.child(drill);
        root.child(muted(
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
        ))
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

    fn chart_map(
        &self,
        data: &ChartData,
        resource: Option<&ChartResource>,
        query: &str,
        events: &crate::chart_world_events::Projection,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = THEMES[self.theme];
        let mut tabs = div().flex().flex_wrap().gap_2();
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
                    .child(format!("{} · {count}", group_name(group)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.star_chart.group = group;
                        this.star_chart.region = None;
                        this.star_chart.selected_node = None;
                        this.star_chart.node_offset = 0;
                        this.star_chart
                            .map_scroll
                            .set_offset(gpui::point(px(0.), px(0.)));
                        cx.notify();
                    })),
            );
        }
        let zoom = self.star_chart.zoom;
        let regions: Vec<_> = data
            .regions
            .iter()
            .filter(|r| r.group == self.star_chart.group)
            .collect();
        // Visual composition only. Guide ellipses deliberately encode no links,
        // distances or unlock order. Unknown future regions get their own overflow row.
        // Do not shrink text below a readable size at compact window widths. Pan instead.
        let z = zoom;
        let tight_marker = z < 1.;
        let origin = self.star_chart.group == RegionGroup::Origin;
        let base_width = if origin { 864. } else { 624. };
        let base_height = if origin { 504. } else { 260. };
        let slots = [
            ("Mercury", 216., 142.),
            ("Venus", 514., 124.),
            ("Earth", 504., 298.),
            ("Mars", 216., 280.),
            ("Lua", 72., 106.),
            ("Phobos", 76., 294.),
            ("Deimos", 198., 404.),
            ("Ceres", 334., 414.),
            ("Jupiter", 468., 414.),
            ("Europa", 602., 390.),
            ("Saturn", 728., 306.),
            ("Uranus", 744., 198.),
            ("Neptune", 724., 86.),
            ("Pluto", 594., 16.),
            ("Sedna", 450., 8.),
            ("Eris Mortem", 306., 14.),
            ("Kuva Fortress", 164., 28.),
            ("Void", 10., 200.),
        ];
        let overflow_count = if origin {
            regions
                .iter()
                .filter(|r| !slots.iter().any(|(name, _, _)| *name == r.name_en))
                .count()
        } else {
            regions.len().saturating_sub(4)
        };
        let columns = if origin { 6 } else { 4 };
        let width = base_width * z;
        let height = (base_height + overflow_count.div_ceil(columns) as f32 * 100.) * z;
        let mut board = div()
            .relative()
            .w(px(width))
            .h(px(height))
            .bg(rgba((t.background << 8) | 0xb0))
            .child(
                gpui::canvas(
                    |_, _, _| (),
                    move |bounds, (), window, _| {
                        let cx = bounds.origin.x + px(base_width * z / 2.);
                        let cy = bounds.origin.y + px(base_height * z / 2.);
                        let rings: &[(f32, f32)] = if origin {
                            &[(117., 74.), (234., 146.), (378., 221.)]
                        } else {
                            &[(102., 50.), (226., 104.)]
                        };
                        for &(rx, ry) in rings {
                            let mut guide = gpui::PathBuilder::stroke(px(1.));
                            for i in 0..=96 {
                                let angle = std::f32::consts::TAU * i as f32 / 96.;
                                let p = gpui::point(
                                    cx + px(rx * z * angle.cos()),
                                    cy + px(ry * z * angle.sin()),
                                );
                                if i == 0 {
                                    guide.move_to(p);
                                } else {
                                    guide.line_to(p);
                                }
                            }
                            if let Ok(path) = guide.build() {
                                window.paint_path(path, rgba((t.foreground << 8) | 0x16));
                            }
                        }
                    },
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
            .child(
                div()
                    .absolute()
                    .left(px((base_width / 2. - 80.) * z))
                    .top(px((base_height / 2. - 24.) * z))
                    .w(px(160. * z))
                    .h(px(48. * z))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_1()
                    .child(
                        div()
                            .size(px(16. * z))
                            .rounded_full()
                            .border_1()
                            .border_color(rgba((t.accent << 8) | 0x90))
                            .bg(rgba((t.accent << 8) | 0x22)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(t.muted))
                            .child(group_name(self.star_chart.group)),
                    ),
            );
        let mut extra = 0;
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
            let (x, y) = if origin {
                if let Some((_, x, y)) = slots.iter().find(|(name, _, _)| *name == region.name_en) {
                    (*x, *y)
                } else {
                    let p = (
                        12. + (extra % columns) as f32 * 140.,
                        base_height + (extra / columns) as f32 * 100.,
                    );
                    extra += 1;
                    p
                }
            } else if index < 4 {
                // Compact arc for specialized regions. Actual system geography is not implied.
                let short = [(72., 38.), (440., 38.), (72., 152.), (440., 152.)];
                short[index]
            } else {
                (
                    12. + ((index - 4) % columns) as f32 * 150.,
                    base_height + ((index - 4) / columns) as f32 * 100.,
                )
            };
            let access = self.region_access(region);
            // Muted material colors are limited to the planets themselves, never chrome.
            let (color, radius, ring) = match region.name_en.as_str() {
                "Mercury" => (0x968c80, 11., false),
                "Venus" => (0xc09261, 14., false),
                "Earth" => (0x608eaa, 15., false),
                "Mars" => (0xb46c50, 13., false),
                "Lua" => (0xa5abb1, 10., false),
                "Phobos" => (0x9c806b, 9., false),
                "Deimos" => (0xa06a5d, 13., false),
                "Ceres" => (0x99978c, 10., false),
                "Jupiter" => (0xb19b83, 17., false),
                "Europa" => (0xb5b7b0, 10., false),
                "Saturn" => (0xc2a57a, 14., true),
                "Uranus" => (0x79a9b0, 14., true),
                "Neptune" => (0x6180a6, 14., false),
                "Pluto" => (0xb2a19d, 10., false),
                "Sedna" => (0xa27d72, 10., false),
                "Eris Mortem" => (0x9a8b86, 12., false),
                "Kuva Fortress" => (0xb18070, 11., true),
                "Void" => (0xb5ad88, 14., true),
                _ => (0x829497, 13., true),
            };
            let orb = gpui::canvas(
                |_, _, _| (),
                move |bounds, (), window, _| {
                    let center = bounds.center();
                    let r = radius * z;
                    // Original drawn silhouettes, not game artwork. A ring and one
                    // offset muted face give a distinct material without any glow.
                    if ring {
                        let mut ellipse = gpui::PathBuilder::stroke(px(1.4 * z));
                        for j in 0..=48 {
                            let angle = std::f32::consts::TAU * j as f32 / 48.;
                            let p = gpui::point(
                                center.x + px(r * 1.55 * angle.cos()),
                                center.y + px(r * 0.48 * angle.sin()),
                            );
                            if j == 0 {
                                ellipse.move_to(p);
                            } else {
                                ellipse.line_to(p);
                            }
                        }
                        if let Ok(path) = ellipse.build() {
                            window.paint_path(path, rgba((color << 8) | 0xb0));
                        }
                    }
                    for (dx, dy, rr, ink) in [
                        (0., 0., r, rgba((color << 8) | 0xff)),
                        (
                            -r * 0.19,
                            -r * 0.16,
                            r * 0.72,
                            rgba((t.foreground << 8) | 0x18),
                        ),
                    ] {
                        let mut disk = gpui::PathBuilder::fill();
                        for j in 0..=40 {
                            let angle = std::f32::consts::TAU * j as f32 / 40.;
                            let p = gpui::point(
                                center.x + px(dx + rr * angle.cos()),
                                center.y + px(dy + rr * angle.sin()),
                            );
                            if j == 0 {
                                disk.move_to(p);
                            } else {
                                disk.line_to(p);
                            }
                        }
                        disk.close();
                        if let Ok(path) = disk.build() {
                            window.paint_path(path, ink);
                        }
                    }
                },
            )
            .w(px(56. * z))
            .h(px(if tight_marker { 28. } else { 36. * z }));
            board = board.child(
                div()
                    .absolute()
                    .left(px(x * z))
                    .top(px(y * z))
                    .w(px(120. * z))
                    .h(px((92. * z).max(80.)))
                    .child(
                        div()
                            .id(("chart-marker", id as usize))
                            .tab_index(0)
                            .aria_label(format!(
                                "{} · {} · {}",
                                region_name(region),
                                region.node_count,
                                access_name(&access)
                            ))
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .gap(px(2.))
                            .p(px(if tight_marker { 2. } else { 4. }))
                            .size_full()
                            .rounded(px(8.))
                            .border_1()
                            .border_color(rgba(if selected || highlighted {
                                (t.accent << 8) | if selected { 0xff } else { 0x78 }
                            } else {
                                0
                            }))
                            .bg(rgba(if selected { (t.accent << 8) | 0x14 } else { 0 }))
                            .cursor_pointer()
                            .focus_visible(move |s| s.border_color(rgb(t.accent)))
                            .hover(move |s| s.bg(rgba((t.foreground << 8) | 0x10)))
                            .opacity(if resource_match && query_match {
                                1.
                            } else {
                                0.42
                            })
                            .relative()
                            .child(orb)
                            .when(events.region_count(id) > 0, |el| {
                                el.child(
                                    div()
                                        .absolute()
                                        .top_0()
                                        .right_0()
                                        .p_1()
                                        .rounded(px(4.))
                                        .bg(rgba((t.background << 8) | 0xe8))
                                        .child(crate::chart_world_events::region_badge(
                                            t, events, id,
                                        )),
                                )
                            })
                            .child(
                                div()
                                    .text_size(px(if tight_marker { 12. } else { 14. }))
                                    .line_height(px(if tight_marker { 14. } else { 16. }))
                                    .text_color(rgb(if highlighted || selected {
                                        t.accent
                                    } else {
                                        t.foreground
                                    }))
                                    .line_clamp(2)
                                    .child(if region.name_en == "Dark Refractory, Deimos" {
                                        choose("Тёмный Рефракторий", "Dark Refractory").to_owned()
                                    } else {
                                        region_name(region).to_owned()
                                    }),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .line_height(px(14.))
                                    .text_color(rgb(t.muted))
                                    .whitespace_nowrap()
                                    .child(if tight_marker {
                                        format!(
                                            "{} · {}",
                                            region.node_count,
                                            match access {
                                                Access::Open => "✓",
                                                Access::Locked => "×",
                                                Access::Unknown => "—",
                                            }
                                        )
                                    } else {
                                        format!("{} · {}", region.node_count, access_name(&access))
                                    }),
                            )
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.chart_select_region(id, cx)),
                            ),
                    ),
            );
        }
        let controls = div()
            .flex()
            .items_center()
            .gap_1()
            .child(
                small(t, false)
                    .id("chart-zoom-out")
                    .aria_label(choose("Уменьшить карту", "Zoom out"))
                    .child("−")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.star_chart.zoom = (this.star_chart.zoom - 0.15).max(0.85);
                        cx.notify();
                    })),
            )
            .child(muted(t, format!("{:.0}%", zoom * 100.)))
            .child(
                small(t, false)
                    .id("chart-zoom-in")
                    .aria_label(choose("Увеличить карту", "Zoom in"))
                    .child("+")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.star_chart.zoom = (this.star_chart.zoom + 0.15).min(1.6);
                        cx.notify();
                    })),
            )
            .child(
                small(t, false)
                    .id("chart-map-reset")
                    .child(choose("Сброс", "Reset"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.star_chart.zoom = 1.;
                        this.star_chart
                            .map_scroll
                            .set_offset(gpui::point(px(0.), px(0.)));
                        cx.notify();
                    })),
            );
        panel(t).p_3().gap_2().child(div().flex().flex_wrap().items_center().justify_between().gap_2().child(div().text_lg().child(choose("Схема регионов","Region schematic"))).child(controls)).child(tabs)
            .child(muted(t,choose("Расположение условное; переходы, расстояния и порядок открытия не показаны. Цифры рядом с планетами — события. Прокрутка перемещает карту.","Illustrative placement; connections, distances and unlock order are not shown. Numbers by planets are events. Scroll to pan.")))
            .child(div().id("chart-map-board").track_scroll(&self.star_chart.map_scroll).w_full().h(px(height.clamp(160.,510.))).overflow_scroll().rounded(px(8.)).border_1().border_color(rgba(t.border)).child(board))
            .child(muted(t,choose("Рейлджек, Узлы-переходы и другие отсутствующие в каталоге режимы пока не показаны.","Railjack, Junctions and other modes absent from the catalogue are not shown yet.")))
    }

    fn chart_region_header(&self, region: &ChartRegion, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let area = region.name_en.clone();
        let access = self.region_access(region);
        panel(t).p_3().gap_2().child(div().flex().flex_wrap().items_center().justify_between().gap_2().child(div().flex().gap_2().items_center().child(div().text_lg().child(format!("{} · {}",region_name(region),region.node_count)))
            .child(small(t,false).id("chart-clear-region").child(choose("Все регионы","All regions")).on_click(cx.listener(|this,_,_,cx|{this.star_chart.region=None;this.star_chart.selected_node=None;this.star_chart.node_offset=0;cx.notify();}))))
            .child(small(t,access==Access::Open).id("chart-region-access").child(format!("{}: {}",choose("Доступ вручную","Manual access"),access_name(&access))).on_click(cx.listener(move|this,_,_,cx|{let next=this.farm.constraints.regions.get(&area).cloned().unwrap_or_default().next();this.farm.constraints.regions.insert(area.clone(),next);this.farm.save_access();cx.notify();}))))
            .child(muted(t,choose("Отметки сохраняются отдельно для каждого режима. Nexus не знает реальный прогресс аккаунта.","Marks are saved separately for each path. Nexus does not know actual game account progress.")))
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
        for (index, node) in matches.iter().skip(start).take(NODE_PAGE).enumerate() {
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
                    .id(("chart-node", start + index))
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
                        this.star_chart.selected_node = Some(id.clone());
                        this.star_chart.region = Some(region_id);
                        this.star_chart.group = group;
                        this.star_chart.node_offset = 0;
                        cx.notify();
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
            .border_color(rgba((t.accent << 8) | 0x60))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_between()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_size(px(22.))
                                    .line_height(px(28.))
                                    .child(node.name.clone()),
                            )
                            .child(muted(t, format!("{} · {}", node_region(node), node.id))),
                    )
                    .child(
                        small(t, false)
                            .id("chart-node-detail-close")
                            .child(choose("Закрыть", "Close"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.star_chart.selected_node = None;
                                cx.notify();
                            })),
                    ),
            );
        if !crate::i18n::is_english() && !node.name_ru.is_empty() && node.name_ru != node.name {
            detail = detail.child(muted(t, node.name_ru.clone()));
        }
        let mut fields = div()
            .grid()
            .grid_cols(if self.compact { 1 } else { 3 })
            .gap_2();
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
