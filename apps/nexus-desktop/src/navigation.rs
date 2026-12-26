use crate::Nexus;
use crate::design_ui::panel;
use crate::i18n::child as tr;
use gpui::{Context, Div, Pixels, Point, ScrollHandle, div, prelude::*, px, rgb, rgba};
use nexus_domain::{catalog::CatalogItem, live::MarketItem};
use nexus_glass::THEMES;
use std::path::PathBuf;

// Session history only: navigating never restores inventory or edits to a build.
pub struct History<T> {
    back: Vec<T>,
    forward: Vec<T>,
}
impl<T> Default for History<T> {
    fn default() -> Self {
        Self {
            back: Vec::new(),
            forward: Vec::new(),
        }
    }
}
impl<T> History<T> {
    pub fn record(&mut self, current: T) {
        if self.back.len() == 64 {
            self.back.remove(0);
        }
        self.back.push(current);
        self.forward.clear();
    }
    fn back(&mut self, current: T) -> Option<T> {
        let previous = self.back.pop()?;
        self.forward.push(current);
        Some(previous)
    }
    fn forward(&mut self, current: T) -> Option<T> {
        let next = self.forward.pop()?;
        self.back.push(current);
        Some(next)
    }
}
/// Session resume and chronological history are independent. The former
/// restores a workspace even after Back followed by a new branch.
struct WorkspaceHistory<T> {
    history: History<T>,
    resume: std::collections::BTreeMap<usize, T>,
}
impl<T> Default for WorkspaceHistory<T> {
    fn default() -> Self {
        Self {
            history: History::default(),
            resume: Default::default(),
        }
    }
}
impl<T: Clone> WorkspaceHistory<T> {
    fn record(&mut self, section: usize, route: T) {
        self.resume.insert(section, route.clone());
        self.history.record(route);
    }
    fn back(&mut self, section: usize, current: T) -> Option<T> {
        let route = self.history.back(current.clone())?;
        self.resume.insert(section, current);
        Some(route)
    }
    fn forward(&mut self, section: usize, current: T) -> Option<T> {
        let route = self.history.forward(current.clone())?;
        self.resume.insert(section, current);
        Some(route)
    }
    fn resume(&self, section: usize) -> Option<T> {
        self.resume.get(&section).cloned()
    }
    fn last_back(&self) -> Option<&T> {
        self.history.back.last()
    }
}
// Exact scoped cache, separate from history: pages/empty successful results
// do not balloon each cloned route or restore a result for a different query.
struct ScopedCache<K, V>(std::collections::VecDeque<(K, V)>);
impl<K, V> Default for ScopedCache<K, V> {
    fn default() -> Self {
        Self(Default::default())
    }
}
impl<K: PartialEq, V: Clone> ScopedCache<K, V> {
    fn insert(&mut self, key: K, value: V) {
        self.0.retain(|(old, _)| old != &key);
        self.0.push_back((key, value));
        while self.0.len() > 12 {
            self.0.pop_front();
        }
    }
    fn get(&mut self, key: &K) -> Option<V> {
        let index = self.0.iter().position(|(old, _)| old == key)?;
        let entry = self.0.remove(index)?;
        let value = entry.1.clone();
        self.0.push_back(entry);
        Some(value)
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct PageKey {
    query: String,
    offset: usize,
    revision: Option<i64>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct OrderKey {
    id: String,
    platform: usize,
    crossplay: bool,
}
type OrderSnapshot = nexus_domain::live::Snapshot<Vec<nexus_domain::live::Order>>;
#[derive(Default)]
pub struct Navigation {
    history: WorkspaceHistory<Route>,
    market_pages: ScopedCache<PageKey, Vec<MarketItem>>,
    relic_pages: ScopedCache<PageKey, Vec<CatalogItem>>,
    order_pages: ScopedCache<OrderKey, OrderSnapshot>,
    market_request: Option<(u64, PageKey)>,
    relic_request: Option<(u64, PageKey)>,
    order_request: Option<(u64, OrderKey)>,
    market_scroll: Option<(u64, Point<Pixels>)>,
    relic_scroll: Option<(u64, Point<Pixels>)>,
    order_scroll: Option<(u64, Point<Pixels>)>,
    replaying: bool,
    pub editor_replay: bool,
    deferred_editor_open: Option<EditorOpening>,
    editor_view_after_open: Option<SectionView>,
    editor_rebind: Option<EditorOpening>,
    pub focus_pending: bool,
}
#[derive(Clone)]
struct Route {
    view: SectionView,
    section: usize,
    page: PageSnapshot,
    query: String,
    category: String,
    shelf: nexus_database::library::LibraryShelf,
    offset: usize,
    grid: bool,
    filters_open: bool,
    section_scroll: Point<Pixels>,
    build_query: nexus_domain::builds::Query,
    build_label: Option<String>,
    build_item_origin: Option<String>,
    slug: Option<String>,
    variant: usize,
    build_list_scroll: Point<Pixels>,
    editor_active: bool,
    editor_draft: Option<String>,
    editor_opening: Option<EditorOpening>,
}
#[derive(Clone)]
pub struct PageSnapshot {
    acquisition_page: Option<(String, usize)>,
    selected: Option<CatalogItem>,
    pending: Option<String>,
    image: Option<PathBuf>,
    market_link: Option<MarketItem>,
    full: bool,
    raw: bool,
    tab: usize,
    item_build_page: usize,
    scroll: Point<Pixels>,
    outer_scroll: Point<Pixels>,
    list_scroll: Point<Pixels>,
    preview_scroll: Point<Pixels>,
    comparison: bool,
    comparison_scroll: Point<Pixels>,
}
/// Only an unsatisfied open intent may carry imported source data. Existing
/// saved builds are always resolved by ID from the current collection.
#[derive(Clone)]
struct EditorOpening {
    item: String,
    source: Option<serde_json::Value>,
    saved_id: Option<String>,
    generation: Option<u64>,
}
// Capture only view choices, never inventory, goals, settings files or live snapshots.
#[derive(Clone)]
enum SectionView {
    None,
    Market(Box<MarketView>),
    Relics(Box<RelicsView>),
    World(Box<WorldView>),
    Collection(Box<CollectionView>),
    Planner(Box<PlannerView>),
    Foundry(Box<FoundryView>),
    Chart(Box<ChartView>),
    Settings(Box<SettingsView>),
    Builder(Box<BuilderView>),
    Builds(Box<BuildsView>),
}
#[derive(Clone)]
struct MarketView {
    query: String,
    offset: usize,
    item: Option<MarketItem>,
    platform: usize,
    crossplay: bool,
    status: usize,
    side: usize,
    filters: [String; 4],
    filters_open: bool,
    platform_open: bool,
    list_scroll: Point<Pixels>,
    order_scroll: Point<Pixels>,
}
#[derive(Clone)]
struct RelicsView {
    query: String,
    offset: usize,
    slots: Vec<crate::relic_ui::RelicSlot>,
    active: usize,
    sources: bool,
    requested: Option<String>,
    reward: String,
    runs: usize,
    method: nexus_domain::relic::PriceMethod,
    tab: usize,
    players: usize,
    show_detail: bool,
    price_filters: bool,
    page_history: Vec<usize>,
    exact_target: Option<String>,
    list_scroll: Point<Pixels>,
    detail_scroll: Point<Pixels>,
}
#[derive(Clone)]
struct WorldView {
    tab: usize,
    tier: usize,
    mode: usize,
}
#[derive(Clone)]
struct CollectionView {
    query: String,
    offset: usize,
    missing: bool,
    tools: bool,
    tab: usize,
    compact_editor: bool,
    selected_owned: Option<String>,
    compact_scroll: Point<Pixels>,
    mastery_summary: bool,
    mastery_open: bool,
    mastery_query: String,
    category: String,
    filter: usize,
    only_mr: bool,
    mastery_offset: usize,
    mastery_settings: bool,
    categories_open: bool,
}
#[derive(Clone)]
struct PlannerView {
    goal: Option<i64>,
    actions: Option<i64>,
    goal_offset: usize,
    chain: Option<i64>,
    chain_offset: usize,
    offset: usize,
    farm_opened: bool,
    steel_path: bool,
    access_expanded: bool,
    region: Option<String>,
    node_offset: usize,
    party: usize,
    mode_open: bool,
    saved_open: Option<u64>,
}
#[derive(Clone)]
struct FoundryView {
    filter: usize,
    manual: bool,
    expanded: Option<String>,
    materials: usize,
    ocr_options: bool,
    offset: usize,
    resources: usize,
}
#[derive(Clone)]
struct ChartView {
    query: String,
    steel_path: bool,
    kind: crate::star_chart_ui::SearchKind,
    access_filter: crate::star_chart_ui::AccessFilter,
    events_only: bool,
    group: nexus_domain::star_chart::RegionGroup,
    region: Option<u32>,
    node: Option<String>,
    resource: Option<String>,
    node_offset: usize,
    resource_offset: usize,
    map_scroll: Point<Pixels>,
    inspector_scroll: Point<Pixels>,
    node_scroll: Point<Pixels>,
    rewards_scroll: Point<Pixels>,
    rewards_tab: bool,
    relic_only: bool,
    legend: bool,
    inspector: bool,
    filters: bool,
    cameras: [crate::star_chart_ui::MapCamera; 3],
    region_cameras: std::collections::BTreeMap<u32, crate::star_chart_ui::MapCamera>,
    map_region: Option<u32>,
}
#[derive(Clone)]
struct SettingsView {
    tab: usize,
}
#[derive(Clone)]
struct BuilderView {
    item_query: String,
    category: String,
    focus_filter: Option<&'static str>,
    library_offset: Point<Pixels>,
    item_scroll: Point<Pixels>,
    mod_query: String,
    selected_slot: Option<String>,
    variant_index: usize,
    mod_page: usize,
    mod_scroll: Point<Pixels>,
    workspace_scroll: Point<Pixels>,
    inspector_scroll: Point<Pixels>,
    inspector_tab: usize,
    compact_inspector: bool,
    arcane_query: String,
    helminth_query: String,
}
#[derive(Clone)]
struct BuildsView {
    filters: bool,
    stat_attack: Option<usize>,
    incarnon_focus: u8,
    picker_query: String,
}
impl SectionView {
    fn capture(n: &Nexus) -> Self {
        match n.section {
            4 => Self::Market(Box::new(MarketView {
                query: n.live.market_query.clone(),
                offset: n.live.market_offset,
                item: n.live.market_item.clone(),
                platform: n.live.platform,
                crossplay: n.live.crossplay,
                status: n.live.status,
                side: n.live.side,
                filters: n.live.filter_values.clone(),
                filters_open: n.market_filters_open,
                platform_open: n.live.market_platform_open,
                list_scroll: n.live.market_list_scroll.offset(),
                order_scroll: n.live.market_order_scroll.offset(),
            })),
            2 => Self::Relics(Box::new(RelicsView {
                query: n.live.relic_query.clone(),
                offset: n.live.relic_offset,
                slots: n.live.relic_slots.clone(),
                active: n.live.active_slot,
                sources: n.live.relic_sources_open,
                requested: n.live.relic_map_requested.clone(),
                reward: n.live.reward_id.clone(),
                runs: n.live.runs,
                method: n.live.price_method,
                tab: n.relic_analysis_tab,
                players: n.players,
                show_detail: n.relic_workspace_ui.show_detail,
                price_filters: n.relic_workspace_ui.price_filters_open,
                page_history: n.relic_workspace_ui.page_history.clone(),
                exact_target: n.relic_workspace_ui.exact_reward_filter.clone(),
                list_scroll: n.relic_workspace_ui.list_scroll.offset(),
                detail_scroll: n.relic_workspace_ui.detail_scroll.offset(),
            })),
            3 => Self::World(Box::new(WorldView {
                tab: n.world_tab,
                tier: n.world_tier,
                mode: n.world_mode,
            })),
            5 => Self::Collection(Box::new(CollectionView {
                query: n.profile.query.clone(),
                offset: n.profile.offset,
                missing: n.profile.only_missing,
                tools: n.profile.tools_open,
                tab: n.profile.collection_tab,
                compact_editor: n.profile.compact_editor_visible,
                selected_owned: n.profile.editing.as_ref().map(|(i, _)| i.id.clone()),
                compact_scroll: n.profile.compact_list_scroll,
                mastery_summary: n.profile.mastery_summary_open,
                mastery_open: n.mastery.open,
                mastery_query: n.mastery.query.clone(),
                category: n.mastery.category.clone(),
                filter: n.mastery.filter,
                only_mr: n.mastery.only_mr,
                mastery_offset: n.mastery.offset,
                mastery_settings: n.mastery.settings_open,
                categories_open: n.mastery.categories_open,
            })),
            6 => Self::Planner(Box::new(PlannerView {
                goal: n.profile.planner_goal,
                actions: n.profile.planner_actions_open,
                goal_offset: n.profile.planner_goal_offset,
                chain: n.profile.planner_chain_open,
                chain_offset: n.profile.planner_chain_offset,
                offset: n.profile.planner_offset,
                farm_opened: n.farm.opened,
                steel_path: n.farm.steel_path,
                access_expanded: n.farm.access_expanded,
                region: n.farm.region.clone(),
                node_offset: n.farm.node_offset,
                party: n.farm.party,
                mode_open: n.farm.mode_open,
                saved_open: n.farm.saved_open,
            })),
            crate::FOUNDRY_SECTION => Self::Foundry(Box::new(FoundryView {
                filter: n.foundry.filter,
                manual: n.foundry.manual_filter,
                expanded: n.foundry.expanded_job.clone(),
                materials: n.foundry.materials_offset,
                ocr_options: n.foundry.ocr_options_open,
                offset: n.foundry.offset,
                resources: n.foundry.resources_offset,
            })),
            crate::STAR_CHART_SECTION => Self::Chart(Box::new(ChartView {
                query: n.star_chart.query.clone(),
                steel_path: n.farm.steel_path,
                kind: n.star_chart.kind,
                access_filter: n.star_chart.access_filter,
                events_only: n.star_chart.events_only,
                group: n.star_chart.group,
                region: n.star_chart.region,
                node: n.star_chart.selected_node.clone(),
                resource: n.star_chart.resource.clone(),
                node_offset: n.star_chart.node_offset,
                resource_offset: n.star_chart.resource_offset,
                map_scroll: n.star_chart.map_scroll.offset(),
                inspector_scroll: n.star_chart.inspector_scroll.offset(),
                node_scroll: n.star_chart.node_scroll.offset(),
                rewards_scroll: n.star_chart.rewards_scroll.offset(),
                rewards_tab: n.star_chart.rewards_tab,
                relic_only: n.star_chart.relic_rewards_only,
                legend: n.star_chart.legend_open,
                inspector: n.star_chart.inspector_open,
                filters: n.star_chart.filters_open,
                cameras: n.star_chart.cameras,
                region_cameras: n.star_chart.region_cameras.clone(),
                map_region: n.star_chart.map_region,
            })),
            10 => Self::Settings(Box::new(SettingsView {
                tab: n.settings_tab,
            })),
            8 => Self::Builder(Box::new(BuilderView {
                item_query: n.editor.item_query.clone(),
                category: n.editor.item_category.clone(),
                focus_filter: n.editor.focus_filter,
                library_offset: n.editor.library_offset,
                item_scroll: n.editor.item_scroll.offset(),
                mod_query: n.editor.query.clone(),
                selected_slot: n.editor.selected.clone(),
                variant_index: n.editor.index,
                mod_page: n.editor.mod_page,
                mod_scroll: n.editor.mod_scroll.offset(),
                workspace_scroll: n.editor.workspace_scroll.offset(),
                inspector_scroll: n.editor.inspector_scroll.offset(),
                inspector_tab: n.editor_inspector_tab,
                compact_inspector: n.editor.compact_inspector,
                arcane_query: n.editor.arcane_query.clone(),
                helminth_query: n.editor.helminth_query.clone(),
            })),
            7 => Self::Builds(Box::new(BuildsView {
                filters: n.build_filters_open,
                stat_attack: n.builds.stat_attack,
                incarnon_focus: n.builds.incarnon_focus,
                picker_query: n.builds.picker_query.clone(),
            })),
            _ => Self::None,
        }
    }
    fn restore(self, n: &mut Nexus, cx: &mut Context<Nexus>) {
        match self {
            Self::Market(view) => {
                let MarketView {
                    query,
                    offset,
                    item,
                    platform,
                    crossplay,
                    status,
                    side,
                    filters,
                    filters_open,
                    platform_open,
                    list_scroll,
                    order_scroll,
                } = *view;
                let query_changed = n.live.market_query != query
                    || n.live.market_offset != offset
                    || n.live.market_pending.is_some()
                    || n.navigation.market_request.as_ref().map(|(_, key)| key)
                        != Some(&PageKey {
                            query: query.clone(),
                            offset,
                            revision: n.live.manifest_time,
                        });
                let order_changed = n.live.market_item.as_ref().map(|i| &i.id)
                    != item.as_ref().map(|i| &i.id)
                    || n.live.platform != platform
                    || n.live.crossplay != crossplay
                    || n.navigation.order_request.as_ref().map(|(_, key)| key)
                        != item
                            .as_ref()
                            .map(|item| OrderKey {
                                id: item.id.clone(),
                                platform,
                                crossplay,
                            })
                            .as_ref();
                n.live.market_query = query;
                n.live.market_offset = offset;
                n.live.market_item = item;
                n.live.platform = platform;
                n.live.crossplay = crossplay;
                n.live.status = status;
                n.live.side = side;
                n.live.filter_values = filters;
                n.market_filters_open = filters_open;
                n.live.market_platform_open = platform_open;
                n.live.market_list_scroll.set_offset(list_scroll);
                n.live.market_order_scroll.set_offset(order_scroll);
                n.market_input.update(cx, |input, cx| {
                    input.set_text(n.live.market_query.clone(), cx)
                });
                for (field, value) in n.market_filters.iter().zip(n.live.filter_values.iter()) {
                    field.update(cx, |input, cx| input.set_text(value.clone(), cx));
                }
                if query_changed {
                    n.restore_market_results(list_scroll, cx);
                } else if n.live.market_searching {
                    n.navigation.market_scroll = Some((n.live.market_generation, list_scroll));
                }
                if order_changed {
                    n.restore_market_orders(order_scroll, cx);
                } else if n.live.orders_loading {
                    n.navigation.order_scroll = Some((n.live.order_generation, order_scroll));
                }
            }
            Self::Relics(view) => {
                let RelicsView {
                    query,
                    offset,
                    slots,
                    active,
                    sources,
                    requested,
                    reward,
                    runs,
                    method,
                    tab,
                    players,
                    show_detail,
                    price_filters,
                    page_history,
                    exact_target,
                    list_scroll,
                    detail_scroll,
                } = *view;
                let query_changed = n.live.relic_query != query
                    || n.live.relic_offset != offset
                    || n.relic_workspace_ui.exact_reward_filter != exact_target
                    || n.live.relic_pending.is_some()
                    || n.navigation.relic_request.as_ref().map(|(_, key)| key)
                        != Some(&PageKey {
                            query: exact_target.as_ref().map_or_else(
                                || query.clone(),
                                |id| {
                                    format!(
                                        "{}{id}",
                                        nexus_domain::relic::EXACT_REWARD_QUERY_PREFIX
                                    )
                                },
                            ),
                            offset,
                            revision: n.core.stats.last_sync,
                        });
                let current_slots = std::mem::take(&mut n.live.relic_slots);
                n.live.relic_query = query;
                n.live.relic_offset = offset;
                n.live.relic_slots = slots;
                n.live.active_slot = active;
                n.live.relic_sources_open = sources;
                n.live.relic_map_requested = requested;
                n.live.reward_id = reward;
                n.live.runs = runs;
                n.live.price_method = method;
                n.relic_analysis_tab = tab;
                n.players = players;
                n.relic_workspace_ui.show_detail = show_detail;
                n.relic_workspace_ui.price_filters_open = price_filters;
                n.relic_workspace_ui.page_history = page_history;
                n.relic_workspace_ui.exact_reward_filter = exact_target;
                n.relic_workspace_ui.list_scroll.set_offset(list_scroll);
                n.relic_workspace_ui.detail_scroll.set_offset(detail_scroll);
                n.relic_input.update(cx, |input, cx| {
                    input.set_text(n.live.relic_query.clone(), cx)
                });
                if query_changed {
                    n.restore_relic_results(list_scroll, cx);
                } else if n.live.relic_loading {
                    n.navigation.relic_scroll = Some((n.live.relic_generation, list_scroll));
                }
                // Preserve in-flight results only for an identical requested family. Historical
                // outstanding requests must be renewed using fresh generations.
                let mut requests = Vec::new();
                for (index, slot) in n.live.relic_slots.iter_mut().enumerate() {
                    if let Some(current) = current_slots
                        .get(index)
                        .filter(|s| s.requested == slot.requested)
                    {
                        if slot.loading && !current.loading {
                            slot.quality = current.quality;
                        }
                        slot.family = current.family.clone();
                        slot.generation = current.generation;
                        slot.loading = current.loading;
                        slot.error = current.error.clone();
                    } else if slot.loading && !slot.requested.is_empty() {
                        n.live.relic_generation_detail += 1;
                        slot.generation = n.live.relic_generation_detail;
                        requests.push((slot.generation, slot.requested.clone()));
                    }
                }
                for (generation, id) in requests {
                    n.live_send(nexus_data_sync::live::LiveCommand::RelicFamily { generation, id });
                }
                // A map request may have finished while another section was active.
                if let Some(id) = n.live.relic_map_requested.clone()
                    && let Some(item) = n
                        .live
                        .relic_slots
                        .iter()
                        .flat_map(|slot| slot.family.iter())
                        .find(|i| i.id == id)
                {
                    let name = nexus_domain::relic::family_name(&item.name)
                        .unwrap_or(&item.name)
                        .to_owned();
                    n.live.relic_map_requested = None;
                    if n.live.relic_query != name {
                        n.set_relic_query(name, cx);
                    }
                }
                n.refresh_reward_prices(false, cx);
            }
            Self::World(view) => {
                let WorldView { tab, tier, mode } = *view;

                n.world_tab = tab;
                n.world_tier = tier;
                n.world_mode = mode;
            }
            Self::Collection(view) => {
                let CollectionView {
                    query,
                    offset,
                    missing,
                    tools,
                    tab,
                    compact_editor,
                    selected_owned,
                    compact_scroll,
                    mastery_summary,
                    mastery_open,
                    mastery_query,
                    category,
                    filter,
                    only_mr,
                    mastery_offset,
                    mastery_settings,
                    categories_open,
                } = *view;

                n.profile.query = query;
                n.profile.offset = offset;
                n.profile.only_missing = missing;
                n.profile.tools_open = tools;
                n.profile.collection_tab = tab;
                if n.profile.editing.as_ref().map(|(i, _)| &i.id) != selected_owned.as_ref() {
                    n.profile.editing = None;
                    n.profile.identity_generation += 1;
                    if let Some(id) = selected_owned {
                        n.profile_send(
                            nexus_data_sync::profile::ProfileCommand::Identity {
                                generation: n.profile.identity_generation,
                                id,
                            },
                            cx,
                        );
                    }
                }
                n.profile.compact_editor_visible = compact_editor;
                n.profile.compact_list_scroll = compact_scroll;
                n.profile.mastery_summary_open = mastery_summary;
                n.mastery.open = mastery_open;
                n.mastery.query = mastery_query;
                n.mastery.category = category;
                n.mastery.filter = filter;
                n.mastery.only_mr = only_mr;
                n.mastery.offset = mastery_offset;
                n.mastery.settings_open = mastery_settings;
                n.mastery.categories_open = categories_open;
                n.profile_query
                    .update(cx, |input, cx| input.set_text(n.profile.query.clone(), cx));
                n.mastery_query
                    .update(cx, |input, cx| input.set_text(n.mastery.query.clone(), cx));
            }
            Self::Planner(view) => {
                let PlannerView {
                    goal,
                    actions,
                    goal_offset,
                    chain,
                    chain_offset,
                    offset,
                    farm_opened,
                    steel_path,
                    access_expanded,
                    region,
                    node_offset,
                    party,
                    mode_open,
                    saved_open,
                } = *view;

                n.profile.planner_goal = goal;
                n.profile.planner_actions_open = actions;
                n.profile.planner_goal_offset = goal_offset;
                n.profile.planner_chain_open = chain;
                n.profile.planner_chain_offset = chain_offset;
                n.profile.planner_offset = offset;
                n.farm.set_steel_path(steel_path);
                n.farm.opened = farm_opened;
                n.farm.access_expanded = access_expanded;
                n.farm.region = region;
                n.farm.node_offset = node_offset;
                n.farm.party = party;
                n.farm.mode_open = mode_open;
                n.farm.saved_open = saved_open;
                n.profile.goal_remove_confirmation = None;
            }
            Self::Foundry(view) => {
                let FoundryView {
                    filter,
                    manual,
                    expanded,
                    materials,
                    ocr_options,
                    offset,
                    resources,
                } = *view;

                n.foundry.filter = filter;
                n.foundry.manual_filter = manual;
                n.foundry.expanded_job = expanded;
                n.foundry.materials_offset = materials;
                n.foundry.ocr_options_open = ocr_options;
                n.foundry.offset = offset;
                n.foundry.resources_offset = resources;
                n.foundry.confirm_cancel = None;
            }
            Self::Chart(view) => {
                let ChartView {
                    query,
                    steel_path,
                    kind,
                    access_filter,
                    events_only,
                    group,
                    region,
                    node,
                    resource,
                    node_offset,
                    resource_offset,
                    map_scroll,
                    inspector_scroll,
                    node_scroll,
                    rewards_scroll,
                    rewards_tab,
                    relic_only,
                    legend,
                    inspector,
                    filters,
                    cameras,
                    region_cameras,
                    map_region,
                } = *view;

                n.farm.set_steel_path(steel_path);
                n.star_chart.query = query;
                n.star_chart.kind = kind;
                n.star_chart.access_filter = access_filter;
                n.star_chart.events_only = events_only;
                n.star_chart.group = group;
                n.star_chart.region = region;
                n.star_chart.selected_node = node;
                n.star_chart.resource = resource;
                n.star_chart.node_offset = node_offset;
                n.star_chart.resource_offset = resource_offset;
                n.star_chart.map_scroll.set_offset(map_scroll);
                n.star_chart.inspector_scroll.set_offset(inspector_scroll);
                n.star_chart.node_scroll.set_offset(node_scroll);
                n.star_chart.rewards_scroll.set_offset(rewards_scroll);
                n.star_chart.rewards_tab = rewards_tab;
                n.star_chart.relic_rewards_only = relic_only;
                n.star_chart.legend_open = legend;
                n.star_chart.inspector_open = inspector;
                n.star_chart.filters_open = filters;
                n.star_chart.cameras = cameras;
                n.star_chart.region_cameras = region_cameras;
                n.star_chart.map_region = map_region;
                n.star_chart.map_drag = None;
                n.star_chart_query.update(cx, |input, cx| {
                    input.set_text(n.star_chart.query.clone(), cx)
                });
            }
            Self::Settings(view) => {
                let SettingsView { tab } = *view;

                n.settings_tab = tab;
            }
            Self::Builder(view) => {
                let BuilderView {
                    item_query,
                    category,
                    focus_filter,
                    library_offset,
                    item_scroll,
                    mod_query,
                    selected_slot,
                    variant_index,
                    mod_page,
                    mod_scroll,
                    workspace_scroll,
                    inspector_scroll,
                    inspector_tab,
                    compact_inspector,
                    arcane_query,
                    helminth_query,
                } = *view;
                let item_changed =
                    n.editor.item_query != item_query || n.editor.item_category != category;
                n.editor.item_query = item_query;
                n.editor.item_category = category;
                n.editor.focus_filter = focus_filter;
                n.editor.library_offset = library_offset;
                n.editor.item_scroll.set_offset(item_scroll);
                n.editor.query = mod_query;
                n.editor.selected = selected_slot;
                if let Some(draft) = &n.editor.draft {
                    n.editor.index = variant_index.min(draft.configs.len().saturating_sub(1));
                }
                n.editor.mod_page = mod_page;
                n.editor.mod_scroll.set_offset(mod_scroll);
                n.editor.workspace_scroll.set_offset(workspace_scroll);
                n.editor.inspector_scroll.set_offset(inspector_scroll);
                n.editor_inspector_tab = inspector_tab;
                n.editor.compact_inspector = compact_inspector;
                n.editor.arcane_query = arcane_query;
                n.editor.helminth_query = helminth_query;
                n.editor_item_query.update(cx, |input, cx| {
                    input.set_text(n.editor.item_query.clone(), cx)
                });
                n.editor_mod_query
                    .update(cx, |input, cx| input.set_text(n.editor.query.clone(), cx));
                n.editor_arcane_query.update(cx, |input, cx| {
                    input.set_text(n.editor.arcane_query.clone(), cx)
                });
                n.editor_helminth_query.update(cx, |input, cx| {
                    input.set_text(n.editor.helminth_query.clone(), cx)
                });
                if item_changed {
                    let offset = n.editor.library_offset;
                    let scroll = n.editor.item_scroll.offset();
                    n.editor_search_items(n.editor.item_query.clone(), cx);
                    n.editor.library_offset = offset;
                    n.editor.item_scroll.set_offset(scroll);
                }
            }
            Self::Builds(view) => {
                let BuildsView {
                    filters,
                    stat_attack,
                    incarnon_focus,
                    picker_query,
                } = *view;

                n.build_filters_open = filters;
                n.builds.stat_attack = stat_attack;
                n.builds.incarnon_focus = incarnon_focus;
                if n.builds.picker_query != picker_query {
                    n.builds_search_changed(picker_query.clone(), cx);
                }
                n.builds_query
                    .update(cx, |input, cx| input.set_text(picker_query, cx));
            }
            Self::None => {}
        }
    }
}

fn is_item_build_origin(full: bool, tab: usize, selected: Option<&str>, origin: &str) -> bool {
    full && tab == 3 && selected == Some(origin)
}

impl EditorOpening {
    fn deferred(
        request: (
            String,
            Option<serde_json::Value>,
            Option<nexus_domain::editor::Draft>,
        ),
    ) -> Self {
        let (item, source, draft) = request;
        Self {
            item,
            source,
            saved_id: draft.map(|d| d.id),
            generation: None,
        }
    }
}
impl Nexus {
    fn market_key(&self) -> PageKey {
        PageKey {
            query: self.live.market_query.clone(),
            offset: self.live.market_offset,
            revision: self.live.manifest_time,
        }
    }
    fn relic_key(&self) -> PageKey {
        PageKey {
            query: self
                .relic_workspace_ui
                .exact_reward_filter
                .as_ref()
                .map_or_else(
                    || self.live.relic_query.clone(),
                    |id| format!("{}{id}", nexus_domain::relic::EXACT_REWARD_QUERY_PREFIX),
                ),
            offset: self.live.relic_offset,
            revision: self.core.stats.last_sync,
        }
    }
    fn order_key(&self) -> Option<OrderKey> {
        self.live.market_item.as_ref().map(|item| OrderKey {
            id: item.id.clone(),
            platform: self.live.platform,
            crossplay: self.live.crossplay,
        })
    }
    pub(crate) fn begin_market_page(&mut self) {
        self.navigation.market_request = Some((self.live.market_generation, self.market_key()));
        self.navigation.market_scroll = None;
    }
    pub(crate) fn begin_relic_page(&mut self) {
        self.navigation.relic_request = Some((self.live.relic_generation, self.relic_key()));
        self.navigation.relic_scroll = None;
    }
    pub(crate) fn remember_market_page(&mut self, generation: u64) {
        if let Some((g, key)) = &self.navigation.market_request
            && *g == generation
        {
            self.navigation
                .market_pages
                .insert(key.clone(), self.live.market_items.clone());
        }
        if let Some((g, scroll)) = self.navigation.market_scroll.take()
            && g == generation
        {
            self.live.market_list_scroll.set_offset(scroll);
        }
    }
    pub(crate) fn remember_relic_page(&mut self, generation: u64) {
        if let Some((g, key)) = &self.navigation.relic_request
            && *g == generation
        {
            self.navigation
                .relic_pages
                .insert(key.clone(), self.live.relic_items.clone());
        }
        if let Some((g, scroll)) = self.navigation.relic_scroll.take()
            && g == generation
        {
            self.relic_workspace_ui.list_scroll.set_offset(scroll);
        }
    }
    pub(crate) fn begin_market_orders(&mut self) {
        let key = self.order_key();
        self.navigation.order_request = key.clone().map(|key| (self.live.order_generation, key));
        self.navigation.order_scroll = None;
        self.live.orders = key
            .as_ref()
            .and_then(|key| self.navigation.order_pages.get(key));
        self.live.orders_cached = self.live.orders.is_some();
    }
    pub(crate) fn market_order_matches(&self, generation: u64) -> bool {
        self.navigation
            .order_request
            .as_ref()
            .is_some_and(|(g, key)| *g == generation && Some(key) == self.order_key().as_ref())
    }
    pub(crate) fn remember_market_orders(&mut self, generation: u64) {
        if let Some((g, key)) = &self.navigation.order_request
            && *g == generation
            && let Some(snapshot) = &self.live.orders
        {
            self.navigation
                .order_pages
                .insert(key.clone(), snapshot.clone());
        }
        if let Some((g, scroll)) = self.navigation.order_scroll.take()
            && g == generation
        {
            self.live.market_order_scroll.set_offset(scroll);
        }
    }
    fn restore_market_results(&mut self, scroll: Point<Pixels>, cx: &mut Context<Self>) {
        self.live.market_pending = None;
        self.live.market_generation += 1;
        self.begin_market_page();
        let key = self.market_key();
        if let Some(rows) = self.navigation.market_pages.get(&key) {
            self.live.market_items = rows;
            self.live.market_searching = false;
            self.live.market_search_error = None;
            self.live.market_list_scroll.set_offset(scroll);
        } else {
            self.market_search_now(cx);
            self.navigation.market_scroll = Some((self.live.market_generation, scroll));
        }
    }
    fn restore_relic_results(&mut self, scroll: Point<Pixels>, cx: &mut Context<Self>) {
        self.live.relic_pending = None;
        self.live.relic_generation += 1;
        self.begin_relic_page();
        let key = self.relic_key();
        if let Some(rows) = self.navigation.relic_pages.get(&key) {
            self.live.relic_items = rows;
            self.live.relic_loading = false;
            self.live.relic_error = None;
            self.relic_workspace_ui.list_scroll.set_offset(scroll);
        } else {
            self.relic_search_now(cx);
            self.navigation.relic_scroll = Some((self.live.relic_generation, scroll));
        }
    }
    fn restore_market_orders(&mut self, scroll: Point<Pixels>, cx: &mut Context<Self>) {
        self.live.order_generation += 1;
        self.live.orders = None;
        self.live.orders_loading = false;
        self.live.orders_error = None;
        self.refresh_orders(false, cx);
        self.live.market_order_scroll.set_offset(scroll);
        self.navigation.order_scroll = Some((self.live.order_generation, scroll));
    }
    fn editor_opening(&self) -> Option<EditorOpening> {
        if let Some(request) = &self.editor.pending_open {
            return Some(EditorOpening::deferred(request.clone()));
        }
        if !self.editor.loading {
            return None;
        }
        Some(EditorOpening {
            item: self.editor.opening_id.clone()?,
            source: self.editor.source.clone(),
            saved_id: self.editor.pending.as_ref().map(|d| d.id.clone()),
            generation: Some(self.editor.generation),
        })
    }
    fn restore_editor_opening(&mut self, opening: EditorOpening, cx: &mut Context<Self>) {
        if opening.generation == Some(self.editor.generation) && self.editor.loading {
            self.editor.active = true;
            self.editor.library = false;
            return;
        }
        let latest = opening
            .saved_id
            .as_ref()
            .and_then(|id| self.editor.saved.iter().find(|d| &d.id == id))
            .cloned();
        if opening.saved_id.is_some() && latest.is_none() {
            self.editor_library(cx);
            return;
        }
        self.navigation.editor_replay = true;
        self.navigation.editor_rebind = Some(opening.clone());
        self.editor_open(opening.item, opening.source, latest, cx);
        self.navigation.editor_replay = self.editor.pending_open.is_some();
    }
    pub(crate) fn bind_editor_opening(&mut self) {
        let Some(old) = self.navigation.editor_rebind.take() else {
            return;
        };
        let generation = self.editor.generation;
        let history = &mut self.navigation.history;
        for route in history
            .history
            .back
            .iter_mut()
            .chain(history.history.forward.iter_mut())
            .chain(history.resume.values_mut())
        {
            if let Some(open) = route.editor_opening.as_mut()
                && open.item == old.item
                && open.saved_id == old.saved_id
                && open.source == old.source
                && open.generation == old.generation
            {
                open.generation = Some(generation);
            }
        }
    }
    pub(crate) fn resolve_editor_opening(
        &mut self,
        generation: u64,
        id: &str,
        cx: &mut Context<Self>,
    ) {
        let history = &mut self.navigation.history;
        for route in history
            .history
            .back
            .iter_mut()
            .chain(history.history.forward.iter_mut())
            .chain(history.resume.values_mut())
        {
            if route
                .editor_opening
                .as_ref()
                .is_some_and(|open| open.generation == Some(generation))
            {
                route.editor_opening = None;
                route.editor_draft = Some(id.to_owned());
            }
        }
        if let Some(view) = self.navigation.editor_view_after_open.take() {
            view.restore(self, cx);
        }
    }
    pub(crate) fn forget_deleted_builder(&mut self, id: &str) {
        let history = &mut self.navigation.history;
        for route in history
            .history
            .back
            .iter_mut()
            .chain(history.history.forward.iter_mut())
            .chain(history.resume.values_mut())
        {
            if route.editor_draft.as_deref() == Some(id)
                || route
                    .editor_opening
                    .as_ref()
                    .is_some_and(|open| open.saved_id.as_deref() == Some(id))
            {
                route.editor_draft = None;
                route.editor_opening = None;
                route.editor_active = false;
            }
        }
        if self
            .navigation
            .deferred_editor_open
            .as_ref()
            .is_some_and(|open| open.saved_id.as_deref() == Some(id))
        {
            self.navigation.deferred_editor_open = None;
        }
    }
    fn route(&self) -> Route {
        Route {
            section: self.section,
            view: SectionView::capture(self),
            page: PageSnapshot {
                acquisition_page: self.core.acquisition_page.clone(),
                selected: self.core.selected.clone(),
                pending: self.core.pending_visit.as_ref().map(|(_, id)| id.clone()),
                image: self.core.image.clone(),
                market_link: self.core.market_link.clone(),
                full: self.core.full_page,
                raw: self.core.show_raw,
                tab: self.core.detail_tab,
                item_build_page: self
                    .core
                    .selected
                    .as_ref()
                    .map_or(1, |item| self.item_build_page(&item.id)),
                scroll: self.core.full_scroll.offset(),
                outer_scroll: self.core.full_outer_scroll.offset(),
                list_scroll: self.core.result_scroll.offset(),
                preview_scroll: self.core.preview_scroll.offset(),
                comparison: self.comparison.open,
                comparison_scroll: self.comparison.outer_scroll.offset(),
            },
            query: self.core.query.clone(),
            category: self.core.category.clone(),
            shelf: self.core.shelf,
            offset: self.core.offset,
            grid: self.core.grid,
            filters_open: self.core.filters_open,
            section_scroll: self.section_scroll[self.section].offset(),
            build_query: self.builds.query.clone(),
            build_label: self.builds.item_label.clone(),
            build_item_origin: self.builds.item_origin.clone(),
            slug: self.builds.slug.clone(),
            variant: self.builds.variant,
            build_list_scroll: self.builds.list_offset,
            editor_active: self.editor.active,
            editor_draft: (self.section == 8
                && self.editor.active
                && !self.editor.loading
                && self.editor.pending_open.is_none())
            .then(|| self.editor.draft.as_ref().map(|draft| draft.id.clone()))
            .flatten(),
            editor_opening: (self.section == 8).then(|| self.editor_opening()).flatten(),
        }
    }
    pub(crate) fn remember_navigation(&mut self) {
        self.navigation.focus_pending = true;
        if !self.navigation.replaying {
            let route = self.route();
            // The intent is preserved in the route but must not interrupt a
            // different workspace when an asynchronous save finishes.
            if let Some(request) = self.editor.pending_open.take()
                && self.section != 8
            {
                self.navigation.deferred_editor_open = Some(EditorOpening::deferred(request));
            }
            self.navigation.editor_rebind = None;
            self.navigation.editor_replay = false;
            self.navigation.history.record(route.section, route);
        }
    }
    pub(crate) fn navigate_item_build(&mut self, cx: &mut Context<Self>) {
        // If entering from another section, preserve the current global list
        // scroll (which may have been stored while the item page was open).
        if self.section != 7 && self.builds.slug.is_none() {
            self.builds.list_offset = self.section_scroll[7].offset();
        }
        self.remember_navigation();
        self.leave_full();
        self.comparison.open = false;
        self.section = 7;
        self.transition += 1;
        cx.notify();
    }

    pub(crate) fn back_to_item_build(&mut self, id: &str, cx: &mut Context<Self>) -> bool {
        // Only use the immediate previous exact item route. A sidebar visit
        // must never pop an unrelated page because a detail has an old origin.
        let matches = self.navigation.history.last_back().is_some_and(|route| {
            is_item_build_origin(
                route.page.full,
                route.page.tab,
                route.page.selected.as_ref().map(|item| item.id.as_str()),
                id,
            )
        });
        if matches {
            self.navigation_back(cx);
        }
        matches
    }

    pub(crate) fn navigation_back(&mut self, cx: &mut Context<Self>) {
        let current = self.route();
        if let Some(route) = self.navigation.history.back(current.section, current) {
            if self.section != 8
                && let Some(request) = self.editor.pending_open.take()
            {
                self.navigation.deferred_editor_open = Some(EditorOpening::deferred(request));
            }
            self.restore_route(route, cx);
        }
    }
    pub(crate) fn navigation_forward(&mut self, cx: &mut Context<Self>) {
        let current = self.route();
        if let Some(route) = self.navigation.history.forward(current.section, current) {
            if self.section != 8
                && let Some(request) = self.editor.pending_open.take()
            {
                self.navigation.deferred_editor_open = Some(EditorOpening::deferred(request));
            }
            self.restore_route(route, cx);
        }
    }
    fn restore_route(&mut self, route: Route, cx: &mut Context<Self>) {
        self.navigation.focus_pending = true;
        self.navigation.replaying = true;
        self.navigation.editor_replay = false;
        // Preserve the abandoned request in its source history entry; it is
        // replayed only when the corresponding editor workspace is resumed.
        self.editor.pending_open = None;
        self.navigation.editor_view_after_open = None;
        self.navigation.editor_rebind = None;
        // Catalogue query is section-local; unrelated history cannot rewind it.
        if route.section == 1 {
            let pending = self.core.pending.take().is_some();
            let changed = self.core.query != route.query
                || self.core.category != route.category
                || self.core.shelf != route.shelf
                || self.core.offset != route.offset;
            self.core.query = route.query;
            self.core.category = route.category;
            self.core.shelf = route.shelf;
            self.core.offset = route.offset;
            self.core.grid = route.grid;
            self.core.filters_open = route.filters_open;
            self.search
                .update(cx, |input, cx| input.set_text(self.core.query.clone(), cx));
            if changed || pending {
                self.request_library_results(cx);
            }
        }
        self.navigate(route.section, cx);
        if route.section == 7 {
            let changed = self.builds.query != route.build_query;
            self.builds.query = route.build_query;
            self.builds.item_label = route.build_label;
            self.builds_query.update(cx, |input, cx| {
                input.set_text(self.builds.query.search.clone(), cx)
            });
            if changed {
                self.builds.snapshot = None;
                self.builds_load(false, cx);
            }
            if let Some(slug) = route.slug {
                if self
                    .builds
                    .detail
                    .as_ref()
                    .is_none_or(|d| d.data.summary.slug != slug)
                {
                    self.build_open(slug, cx);
                } else {
                    self.builds.slug = Some(slug);
                }
                self.builds.variant = route.variant;
            } else {
                self.builds.slug = None;
                self.builds.detail_generation += 1;
                self.builds.detail_loading = false;
            }
            self.builds.item_origin = route.build_item_origin;
            self.builds.list_offset = route.build_list_scroll;
        }
        if route.section == 8 {
            if let Some(opening) = route.editor_opening {
                self.restore_editor_opening(opening, cx);
            } else if route.editor_active {
                let active = route
                    .editor_draft
                    .as_ref()
                    .and_then(|id| self.editor.saved.iter().find(|d| &d.id == id).cloned());
                if !self.editor.loading
                    && self
                        .editor
                        .draft
                        .as_ref()
                        .is_some_and(|d| Some(&d.id) == route.editor_draft.as_ref())
                {
                    self.editor.active = true;
                    self.editor.library = false;
                } else if let Some(latest) = active {
                    self.editor_open(latest.item.id.clone(), None, Some(latest), cx);
                    self.navigation.editor_replay = self.editor.pending_open.is_some();
                } else {
                    // A deleted or inaccessible ID never recreates a historical draft.
                    self.editor_library(cx);
                }
            } else {
                self.editor_library(cx);
            }
            if self.editor.loading || self.editor.pending_open.is_some() {
                self.navigation.editor_view_after_open = Some(route.view.clone());
            }
        }
        route.view.restore(self, cx);
        let page = route.page;
        let has_item = route.section == 1 || page.full;
        if has_item {
            self.core.pending_visit = None;
            self.core.detail_generation += 1;
            self.core.error = None;
            self.core.acquisition_page = page.acquisition_page;
            self.core.selected = page.selected;
            self.core.image = self
                .core
                .selected
                .as_ref()
                .and_then(|i| self.core.thumbnails.get(&i.id))
                .cloned()
                .or(page.image);
            self.core.market_link = page.market_link;
            self.core.market_link_checked = self.core.market_link.is_some();
            self.core.market_link_failed = false;
            self.core.show_raw = page.raw;
            self.core.detail_tab = page.tab;
        }
        self.core.full_page = page.full;
        self.comparison.open = page.comparison;
        if has_item {
            self.core.full_scroll = ScrollHandle::new();
            self.core.full_scroll.set_offset(page.scroll);
            self.core.full_outer_scroll.set_offset(page.outer_scroll);
            self.core.result_scroll.set_offset(page.list_scroll);
            self.core.preview_scroll.set_offset(page.preview_scroll);
        }
        self.comparison
            .outer_scroll
            .set_offset(page.comparison_scroll);
        self.section_scroll[route.section].set_offset(route.section_scroll);
        if has_item
            && self.core.selected.is_none()
            && let Some(id) = page.pending
        {
            self.select_item(id, cx);
            self.core.preview_scroll.set_offset(page.preview_scroll);
        }
        if has_item && self.core.selected.is_some() && self.core.market_link.is_none() {
            self.link_selected();
        }
        if self.core.full_page
            && self.core.detail_tab == 3
            && let Some(id) = self
                .core
                .selected
                .as_ref()
                .filter(|item| crate::item_page_ui::item_has_builds(item))
                .map(|item| item.id.clone())
        {
            self.ensure_item_builds(id, page.item_build_page, cx);
        }
        self.navigation.replaying = false;
        self.transition += 1;
        cx.notify();
    }
    pub fn navigate_sidebar(&mut self, section: usize, cx: &mut Context<Self>) {
        // A sidebar tab resumes its last workspace independently of Back/Forward.
        if self.section == section {
            return;
        }
        if let Some(route) = self.navigation.history.resume(section) {
            self.remember_navigation();
            self.restore_route(route, cx);
        } else {
            self.navigate(section, cx);
        }
        if section == 8
            && let Some(opening) = self.navigation.deferred_editor_open.take()
        {
            self.restore_editor_opening(opening, cx);
        }
    }

    pub fn navigate(&mut self, section: usize, cx: &mut Context<Self>) {
        if self.section != section || self.core.full_page || self.comparison.open {
            self.remember_navigation();
        }
        self.leave_full();
        self.comparison.open = false;
        if self.section != section {
            self.section = section;
            self.transition += 1;
        }
        match section {
            5 | 6 | 9 | crate::FOUNDRY_SECTION => self.profile_load(cx),
            crate::STAR_CHART_SECTION => self.load_star_chart(false, cx),
            7 if !self.builds.loading
                && self
                    .builds
                    .snapshot
                    .as_ref()
                    .is_none_or(|s| s.stale(nexus_data_sync::live::now(), 120)) =>
            {
                self.builds_load(false, cx)
            }
            8 if !self.editor.active => self.editor_library(cx),
            2 => {
                if !self.navigation.replaying
                    && self.live.relic_items.is_empty()
                    && !self.live.relic_loading
                    && self.navigation.relic_request.as_ref().map(|(_, key)| key)
                        != Some(&self.relic_key())
                {
                    self.relic_search_now(cx);
                }
                self.refresh_reward_prices(false, cx);
            }
            3 => self.refresh_world(false, cx),
            4 if self.live.manifest_time.is_none() => self.refresh_manifest(false, cx),
            _ => {}
        }
        cx.notify();
    }
    pub fn open_full_item(&mut self, id: String, cx: &mut Context<Self>) {
        self.remember_navigation();
        self.comparison.open = false;
        self.core.full_page = true;
        self.core.show_raw = false;
        self.core.detail_tab = 0;
        self.core.full_scroll = ScrollHandle::new();
        self.core.full_outer_scroll.set_offset(Default::default());
        self.transition += 1;
        self.select_item(id, cx);
    }
    pub fn back_item(&mut self, cx: &mut Context<Self>) {
        if self
            .navigation
            .history
            .last_back()
            .is_some_and(|route| route.section == self.section)
        {
            self.navigation_back(cx);
        } else {
            // A resumed item page is still inside its workspace, not a shortcut
            // that sends the user to the section visited immediately before it.
            self.remember_navigation();
            self.leave_full();
            self.transition += 1;
            cx.notify();
        }
    }
    pub fn leave_full(&mut self) {
        self.core.full_page = false;
    }
    pub fn full_item_view(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let mut root = div().flex().flex_col().h_full().min_h_0().gap_3().child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_3()
                .child(
                    crate::library_ui::library_control(t, false)
                        .id("item-back")
                        .child(crate::library_ui::library_icon("\u{e72b}"))
                        .child(tr("Назад"))
                        .on_click(cx.listener(|this, _, _, cx| this.back_item(cx))),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(t.muted))
                        .child(tr("Библиотека / Предмет")),
                ),
        );
        let identity = self.core.selected.as_ref().or_else(|| {
            let (_, id) = self.core.pending_visit.as_ref()?;
            self.core.items.iter().find(|item| &item.id == id)
        });
        root = root.child(self.item_page_hero(identity));
        root = root.child(self.item_page_tabs(cx));
        let body = if let Some(item) = &self.core.selected {
            self.item_card(item, true, cx)
        } else {
            panel(t)
                .w_full()
                .gap_2()
                .child(
                    div()
                        .text_color(rgb(t.muted))
                        .child(if self.core.error.is_some() {
                            crate::i18n::choose("Карточка недоступна", "Item unavailable")
                        } else {
                            crate::i18n::choose(
                                "Загрузка полной карточки…",
                                "Loading item details…",
                            )
                        }),
                )
                .child(
                    div()
                        .h(px(48.))
                        .rounded(px(8.))
                        .bg(rgba((t.foreground << 8) | 0x06)),
                )
        };
        let body = div()
            .flex()
            .flex_col()
            .gap_2()
            .when_some(self.core.error.clone(), |el, error| {
                el.child(div().text_sm().text_color(rgb(t.accent)).child(tr(error)))
            })
            .child(body);
        root.child(
            div()
                .id(("full-item-scroll", self.core.detail_generation as usize))
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(&self.core.full_scroll)
                .child(body),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{History, OrderKey, PageKey, ScopedCache, WorkspaceHistory};

    #[test]
    fn exact_cached_pages_respect_revision_offset_and_empty_results() {
        let mut cache = ScopedCache::default();
        let key = PageKey {
            query: "Нова".into(),
            offset: 48,
            revision: Some(10),
        };
        cache.insert(key.clone(), Vec::<usize>::new());
        assert_eq!(cache.get(&key), Some(vec![]));
        assert_eq!(
            cache.get(&PageKey {
                offset: 0,
                ..key.clone()
            }),
            None
        );
        assert_eq!(
            cache.get(&PageKey {
                revision: Some(11),
                ..key.clone()
            }),
            None
        );
        assert_eq!(
            cache.get(&PageKey {
                query: "Nova".into(),
                ..key.clone()
            }),
            None
        );
        assert_eq!(
            cache.get(&PageKey {
                query: "exactReward:/Lotus/Nova".into(),
                ..key
            }),
            None
        );
    }

    #[test]
    fn cache_bounds_and_order_contexts_never_mix() {
        let mut cache = ScopedCache::default();
        let key = OrderKey {
            id: "adaptation".into(),
            platform: 0,
            crossplay: false,
        };
        cache.insert(key.clone(), 10);
        assert_eq!(
            cache.get(&OrderKey {
                crossplay: true,
                ..key.clone()
            }),
            None
        );
        assert_eq!(
            cache.get(&OrderKey {
                platform: 1,
                ..key.clone()
            }),
            None
        );
        assert_eq!(
            cache.get(&OrderKey {
                id: "arcane".into(),
                ..key.clone()
            }),
            None
        );
        for n in 0..12 {
            cache.insert(
                OrderKey {
                    id: n.to_string(),
                    ..key.clone()
                },
                n,
            );
        }
        assert_eq!(cache.get(&key), None);
        assert_eq!(cache.0.len(), 12);
    }

    #[test]
    fn sidebar_resume_is_independent_of_chronological_back_forward() {
        let mut h = WorkspaceHistory::default();
        h.record(4, ("market", "Nova", 3, 184));
        h.record(3, ("world", "fissures", 2, 51));
        assert_eq!(
            h.back(4, ("market", "Rhino", 1, 0)),
            Some(("world", "fissures", 2, 51))
        );
        assert_eq!(
            h.back(3, ("world", "invasions", 0, 76)),
            Some(("market", "Nova", 3, 184))
        );
        assert_eq!(h.resume(4), Some(("market", "Rhino", 1, 0)));
        assert_eq!(h.resume(3), Some(("world", "invasions", 0, 76)));
        assert_eq!(
            h.forward(4, ("market", "Nova", 3, 200)),
            Some(("world", "invasions", 0, 76))
        );
        h.record(3, ("world", "sorties", 0, 10));
        assert_eq!(h.forward(1, ("library", "item", 1, 12)), None);
        assert_eq!(h.resume(4), Some(("market", "Nova", 3, 200)));
        assert_eq!(h.resume(3), Some(("world", "sorties", 0, 10)));
    }

    #[test]
    fn item_build_back_only_matches_the_immediate_exact_item_tab() {
        assert!(super::is_item_build_origin(
            true,
            3,
            Some("/Lotus/Test"),
            "/Lotus/Test"
        ));
        assert!(!super::is_item_build_origin(
            false,
            3,
            Some("/Lotus/Test"),
            "/Lotus/Test"
        ));
        assert!(!super::is_item_build_origin(
            true,
            0,
            Some("/Lotus/Test"),
            "/Lotus/Test"
        ));
        assert!(!super::is_item_build_origin(
            true,
            3,
            Some("/Lotus/Other"),
            "/Lotus/Test"
        ));
        assert!(!super::is_item_build_origin(true, 3, None, "/Lotus/Test"));
    }

    #[test]
    fn back_forward_restore_positions_and_new_branch_drops_forward() {
        let mut h = History::default();
        h.record(("library", 420));
        h.record(("item", 80));
        assert_eq!(h.back(("market", 200)), Some(("item", 80)));
        assert_eq!(h.back(("item", 120)), Some(("library", 420)));
        assert_eq!(h.forward(("library", 430)), Some(("item", 120)));
        h.record(("item", 120));
        assert_eq!(h.forward(("world", 0)), None);
        assert_eq!(h.back(("world", 0)), Some(("item", 120)));
    }
    #[test]
    fn history_is_bounded_and_empty_moves_do_nothing() {
        let mut h = History::default();
        assert_eq!(h.back(1), None);
        assert_eq!(h.forward(1), None);
        for n in 0..100 {
            h.record(n);
        }
        assert_eq!(h.back.len(), 64);
        for n in (36..100).rev() {
            assert_eq!(h.back(100), Some(n));
        }
        assert_eq!(h.back(100), None);
        for _ in 0..64 {
            assert!(h.forward(100).is_some());
        }
        assert_eq!(h.forward(100), None);
    }
}
