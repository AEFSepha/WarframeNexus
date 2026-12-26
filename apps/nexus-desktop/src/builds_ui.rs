mod incarnon_ui;
mod item_builds_ui;
use crate::Nexus;
use crate::design_ui::{button, panel};
use crate::i18n::child as tr;
use gpui::{Context, Div, Pixels, Point, div, prelude::*, px, rgb, rgba};
use item_builds_ui::{ITEM_BUILD_LIST_GENERATION, ItemBuildsState};
use nexus_data_sync::{
    Command,
    builds::{BuildCommand, BuildEvent},
    live::now,
};
use nexus_domain::{
    builds::{self, CATEGORIES, Detail, Page, Query, Sort},
    catalog::CatalogItem,
    live::Snapshot,
};
use nexus_glass::THEMES;
use serde_json::Value;
pub struct BuildAsset {
    pub name: String,
    pub path: Option<std::path::PathBuf>,
    pub data: Value,
}
#[derive(Default)]
pub struct BuildsState {
    pub assets: std::collections::BTreeMap<String, BuildAsset>,
    catalog_item: Option<Box<CatalogItem>>,
    catalog_complete: bool,
    pub stat_attack: Option<usize>,
    pub hover_epoch: u64,
    pub hovered_mod: Option<String>,
    pub pinned_mod: Option<String>,
    pub query: Query,
    pub snapshot: Option<Snapshot<Page>>,
    pub generation: u64,
    pub loading: bool,
    pub error: Option<String>,
    pub detail: Option<Snapshot<Detail>>,
    pub detail_generation: u64,
    pub detail_loading: bool,
    pub detail_error: Option<String>,
    pub slug: Option<String>,
    pub variant: usize,
    pub incarnon_focus: u8,
    pub item_label: Option<String>,
    pub picker_query: String,
    pub picker_generation: u64,
    pub items: Vec<CatalogItem>,
    pub picker_error: Option<String>,
    pub list_offset: Point<Pixels>,
    item_list: ItemBuildsState,
    pub(crate) item_origin: Option<String>,
    views: std::collections::BTreeMap<(String, String), ViewObservations>,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ViewSource {
    List,
    Detail,
}
impl ViewSource {
    fn label(self) -> &'static str {
        match self {
            Self::List => crate::i18n::choose("список", "list"),
            Self::Detail => crate::i18n::choose("детали", "detail"),
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct ViewEvidence {
    count: u64,
    fetched_at: i64,
    source: ViewSource,
}
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
struct ViewObservations {
    list: Option<ViewEvidence>,
    detail: Option<ViewEvidence>,
}
impl ViewObservations {
    fn update(&mut self, evidence: ViewEvidence) {
        let slot = match evidence.source {
            ViewSource::List => &mut self.list,
            ViewSource::Detail => &mut self.detail,
        };
        if slot.is_none_or(|old| evidence.fetched_at >= old.fetched_at) {
            *slot = Some(evidence);
        }
    }
    fn latest(self) -> i64 {
        [self.list, self.detail]
            .into_iter()
            .flatten()
            .map(|v| v.fetched_at)
            .max()
            .unwrap_or(0)
    }
    fn label(self) -> String {
        let format = |evidence: ViewEvidence| {
            format!(
                "{} · {} {}",
                evidence.count,
                evidence.source.label(),
                crate::i18n::local_datetime(evidence.fetched_at)
            )
        };
        match (self.list, self.detail) {
            (Some(list), Some(detail)) if list.count != detail.count => format!(
                "{}: {}  /  {}",
                crate::i18n::choose("Расхождение", "Mismatch"),
                format(list),
                format(detail)
            ),
            (Some(list), Some(_)) => format!(
                "{} · {}",
                list.count,
                crate::i18n::choose("список и детали", "list and detail")
            ),
            (Some(value), None) | (None, Some(value)) => format(value),
            (None, None) => crate::i18n::choose("— нет данных", "— not reported").to_owned(),
        }
    }
}
impl BuildsState {
    // Exact build identities only. Keep the latest independently reported count
    // per source. Missing fields never erase dated evidence and do not mean zero.
    fn observe_views(&mut self, summary: &builds::Summary, fetched_at: i64, source: ViewSource) {
        let Some(count) = summary.view_count() else {
            return;
        };
        let key = (summary.id.clone(), summary.slug.clone());
        self.views.entry(key).or_default().update(ViewEvidence {
            count,
            fetched_at,
            source,
        });
        if self.views.len() > 512
            && let Some(key) = self
                .views
                .iter()
                .min_by_key(|(_, v)| v.latest())
                .map(|(k, _)| k.clone())
        {
            self.views.remove(&key);
        }
    }
    fn view_values(
        &self,
        summary: &builds::Summary,
        fetched_at: i64,
        source: ViewSource,
    ) -> ViewObservations {
        let mut observed = self
            .views
            .get(&(summary.id.clone(), summary.slug.clone()))
            .copied()
            .unwrap_or_default();
        if let Some(count) = summary.view_count() {
            observed.update(ViewEvidence {
                count,
                fetched_at,
                source,
            });
        }
        observed
    }
    fn view_label(&self, summary: &builds::Summary, fetched_at: i64, source: ViewSource) -> String {
        self.view_values(summary, fetched_at, source).label()
    }
}
fn sort_label(sort: Sort) -> &'static str {
    match sort {
        Sort::Newest => crate::i18n::choose("Новые", "Newest"),
        Sort::Updated => crate::i18n::choose("Обновлённые", "Updated"),
        Sort::Popular => crate::i18n::choose("Голоса", "Votes"),
        Sort::FormaLow => crate::i18n::choose("Меньше Форм", "Fewer Forma"),
        Sort::FormaHigh => crate::i18n::choose("Больше Форм", "More Forma"),
        Sort::Viewed => crate::i18n::choose("Просмотры", "Views"),
        Sort::Name => crate::i18n::choose("Название", "Name"),
    }
}
fn display_date(ms: i64) -> String {
    crate::i18n::local_datetime(ms / 1000)
}
pub(crate) fn clean(s: &str) -> String {
    let mut inside = false;
    s.chars()
        .filter(|c| match c {
            '<' => {
                inside = true;
                false
            }
            '>' => {
                inside = false;
                false
            }
            _ => !inside,
        })
        .collect()
}
impl Nexus {
    pub(crate) fn builds_submit(&mut self, cx: &mut Context<Self>) {
        self.builds.query.search = self.builds_query.read(cx).text().trim().to_owned();
        self.builds_filter(cx);
    }
    fn builds_send(&mut self, command: BuildCommand, cx: &mut Context<Self>) {
        if self.core.commands.send(Command::Builds(command)).is_err() {
            self.builds.loading = false;
            self.builds.detail_loading = false;
            self.builds.error = Some("Сервис билдов недоступен".into());
        }
        cx.notify();
    }
    pub(crate) fn builds_load(&mut self, force: bool, cx: &mut Context<Self>) {
        // The high bit is reserved for item-only requests.
        self.builds.generation =
            self.builds.generation.wrapping_add(1) & !ITEM_BUILD_LIST_GENERATION;
        self.builds.loading = true;
        self.builds.error = None;
        self.builds_send(
            BuildCommand::List {
                generation: self.builds.generation,
                query: self.builds.query.clone(),
                force,
            },
            cx,
        );
    }
    fn builds_filter(&mut self, cx: &mut Context<Self>) {
        self.builds.query.search = self.builds_query.read(cx).text().trim().to_owned();
        self.builds.query.page = 1;
        self.builds.snapshot = None;
        self.builds.slug = None;
        self.builds.item_origin = None;
        self.builds.detail = None;
        self.section_scroll[7].set_offset(gpui::point(px(0.), px(0.)));
        self.builds_load(false, cx);
    }
    pub(crate) fn builds_search_changed(&mut self, query: String, cx: &mut Context<Self>) {
        let query = query.trim().to_owned();
        self.builds.picker_query = query.clone();
        self.builds.picker_generation += 1;
        self.builds.picker_error = None;
        self.builds.items.clear();
        // Suggestions are optional local lookups, not network searches.
        // Skip empty/one-character queries and long guide sentences.
        if !(2..=80).contains(&query.chars().count()) || query.split_whitespace().count() > 5 {
            cx.notify();
            return;
        }
        self.builds_send(
            BuildCommand::Items {
                generation: self.builds.picker_generation,
                query,
            },
            cx,
        );
    }
    pub(crate) fn build_open(&mut self, slug: String, cx: &mut Context<Self>) {
        self.remember_navigation();
        self.builds.item_origin = None;
        self.open_build_detail(slug, cx);
    }

    pub(crate) fn build_open_from_item(
        &mut self,
        id: String,
        slug: String,
        cx: &mut Context<Self>,
    ) {
        if !self.can_open_item_build(&id, &slug) {
            return;
        }
        // Save the item route exactly once, including its tab, page and scroll.
        // Do not touch the global query/snapshot/filters to open this detail.
        self.navigate_item_build(cx);
        self.builds.item_origin = Some(id);
        self.open_build_detail(slug, cx);
    }

    fn open_build_detail(&mut self, slug: String, cx: &mut Context<Self>) {
        self.builds.assets.clear();
        self.builds.catalog_item = None;
        self.builds.catalog_complete = false;
        self.builds.stat_attack = None;
        self.builds.hovered_mod = None;
        self.builds.pinned_mod = None;
        if self.builds.item_origin.is_none() {
            self.builds.list_offset = self.section_scroll[7].offset();
        }
        self.section_scroll[7].set_offset(gpui::point(px(0.), px(0.)));
        self.builds.slug = Some(slug.clone());
        self.builds.detail = None;
        self.builds.detail_error = None;
        self.builds.detail_loading = true;
        self.builds.variant = 0;
        self.builds.detail_generation += 1;
        self.builds_send(
            BuildCommand::Detail {
                generation: self.builds.detail_generation,
                slug,
                force: false,
            },
            cx,
        );
    }
    pub(crate) fn clear_item_build_detail(&mut self) {
        self.builds.item_origin = None;
        self.builds.slug = None;
        self.builds.detail_generation += 1;
        self.builds.detail = None;
        self.builds.detail_loading = false;
        self.builds.detail_error = None;
        self.builds.catalog_item = None;
        self.builds.catalog_complete = false;
        self.builds.stat_attack = None;
        self.builds.hovered_mod = None;
        self.builds.pinned_mod = None;
        self.section_scroll[7].set_offset(self.builds.list_offset);
    }

    pub(crate) fn build_back(&mut self, cx: &mut Context<Self>) {
        if let Some(origin) = self.builds.item_origin.clone() {
            // Capture the current detail before restoring its exact item route
            // so Forward can reopen the same build. No unrelated history pop.
            if self.back_to_item_build(&origin, cx) {
                return;
            }
        }
        // Ordinary public-list detail Back is local to the list.
        self.clear_item_build_detail();
        if self.builds.snapshot.is_none() {
            self.builds_load(false, cx);
        }
        cx.notify();
    }

    pub(crate) fn builds_event(&mut self, event: BuildEvent, cx: &mut Context<Self>) {
        match event {
            BuildEvent::List {
                generation,
                query,
                snapshot,
                warning,
            } if generation & ITEM_BUILD_LIST_GENERATION != 0 => {
                self.item_builds_result(generation, query, snapshot, warning);
            }
            BuildEvent::Error {
                generation,
                operation: "list",
                message,
            } if generation & ITEM_BUILD_LIST_GENERATION != 0 => {
                self.item_builds_error(generation, message);
            }

            BuildEvent::CatalogComplete {
                generation,
                slug,
                item,
            } if generation == self.builds.detail_generation
                && self.builds.slug.as_deref() == Some(&slug) =>
            {
                self.builds.catalog_item = item;
                self.builds.catalog_complete = true;
            }
            BuildEvent::Asset {
                generation,
                slug,
                id,
                name,
                path,
                data,
            } if generation == self.builds.detail_generation
                && self.builds.slug.as_deref() == Some(&slug) =>
            {
                self.builds
                    .assets
                    .insert(id, BuildAsset { name, path, data });
            }
            BuildEvent::List {
                generation,
                query,
                snapshot,
                warning,
            } if generation == self.builds.generation && query == self.builds.query => {
                for summary in &snapshot.data.builds {
                    self.builds
                        .observe_views(summary, snapshot.fetched_at, ViewSource::List);
                }
                self.builds.snapshot = Some(snapshot);
                self.builds.loading = false;
                self.builds.error = warning;
            }
            BuildEvent::Detail {
                generation,
                snapshot,
                warning,
            } if generation == self.builds.detail_generation
                && self.builds.slug.as_deref() == Some(&snapshot.data.summary.slug) =>
            {
                if self
                    .builds
                    .item_origin
                    .as_ref()
                    .is_some_and(|id| id != &snapshot.data.summary.item_id)
                {
                    self.builds.detail_loading = false;
                    self.builds.detail = None;
                    self.builds.detail_error = Some(
                        crate::i18n::choose(
                            "Источник вернул билд другого предмета.",
                            "The source returned a build for a different item.",
                        )
                        .into(),
                    );
                    cx.notify();
                    return;
                }
                self.builds.observe_views(
                    &snapshot.data.summary,
                    snapshot.fetched_at,
                    ViewSource::Detail,
                );
                self.builds.detail = Some(*snapshot);
                self.builds.detail_loading = false;
                self.builds.detail_error = warning;
            }
            BuildEvent::Items { generation, items }
                if generation == self.builds.picker_generation =>
            {
                self.builds.items = items
            }
            BuildEvent::Error {
                generation,
                operation,
                message,
            } => match operation {
                "list" if generation == self.builds.generation => {
                    self.builds.loading = false;
                    // Keep the last successfully loaded page for the same query.
                    self.builds.error = Some(message);
                }
                "detail" if generation == self.builds.detail_generation => {
                    self.builds.detail_loading = false;
                    self.builds.detail = None;
                    self.builds.detail_error = Some(message);
                }
                "items" if generation == self.builds.picker_generation => {
                    self.builds.picker_error = Some(message)
                }
                _ => {}
            },
            _ => {}
        }
        cx.notify();
    }
    pub(crate) fn builds_view(&self, cx: &mut Context<Self>) -> Div {
        if self.builds.slug.is_some() {
            return self.build_detail_view(cx);
        }
        let t = THEMES[self.theme];
        let mut root = crate::design_ui::page(t).gap_2().child(
            div()
                .flex()
                .flex_wrap()
                .justify_between()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .text_size(px(if self.compact { 17. } else { 23. }))
                        .line_clamp(1)
                        .child(crate::i18n::choose("Билды сообщества", "Community builds")),
                )
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(
                            button(t, false)
                                .id("my-builds-editor")
                                .text_xs()
                                .child(tr("Конструктор →"))
                                .on_click(cx.listener(|this, _, _, cx| this.editor_library(cx))),
                        )
                        .child(
                            button(t, false)
                                .id("builds-refresh")
                                .text_xs()
                                .child(tr(if self.builds.loading {
                                    "Загрузка…"
                                } else {
                                    "Обновить"
                                }))
                                .on_click(cx.listener(|this, _, _, cx| this.builds_load(true, cx))),
                        ),
                ),
        );
        root = root.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .border_1()
                        .border_color(rgba(t.border))
                        .rounded_lg()
                        .child(self.builds_query.clone()),
                )
                .child(
                    crate::design_ui::primary(t)
                        .id("builds-find")
                        .child(tr("Найти"))
                        .on_click(cx.listener(|this, _, _, cx| this.builds_submit(cx))),
                ),
        );

        if let Some(item) = &self.builds.query.item {
            root = root.child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .items_center()
                    .child(div().text_sm().text_color(rgb(t.accent)).child(tr(format!(
                        "Предмет: {}",
                        self.builds.item_label.as_deref().unwrap_or(item)
                    ))))
                    .child(
                        button(t, false)
                            .id("build-clear-item")
                            .text_xs()
                            .child(tr("Все предметы"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.builds.query.item = None;
                                this.builds.item_label = None;
                                this.builds_filter(cx);
                            })),
                    ),
            );
        }
        // The same main query supplies optional local exact-equipment suggestions.
        // Choosing one replaces the free-text term with a chip, so a fuzzy input
        // does not additionally restrict the exact item's results on the server.
        let local_items = self
            .builds
            .items
            .iter()
            .filter(|item| {
                self.builds.query.category.is_empty()
                    || nexus_domain::editor::category(item) == self.builds.query.category
            })
            .collect::<Vec<_>>();
        let current_picker_query = self.builds_query.read(cx).text().trim().to_owned();
        if !current_picker_query.is_empty() && current_picker_query == self.builds.picker_query {
            if let Some(error) = &self.builds.picker_error {
                root = root.child(
                    div()
                        .text_xs()
                        .text_color(rgb(t.muted))
                        .child(tr(error.clone())),
                );
            }
            if !local_items.is_empty() {
                let mut suggestions = div().flex().flex_wrap().gap_2();
                for item in local_items {
                    let id = item.id.clone();
                    let name = crate::core_ui::name(item).to_owned();
                    let selected = name.clone();
                    suggestions = suggestions.child(
                        button(t, self.builds.query.item.as_deref() == Some(id.as_str()))
                            .id(format!("build-item-suggestion-{}", item.id))
                            .text_xs()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(self.item_image(&item.id, 28.))
                            .child(tr(name))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.builds.query.item = Some(id.clone());
                                this.builds.item_label = Some(selected.clone());
                                this.builds_query
                                    .update(cx, |v, cx| v.set_text(String::new(), cx));
                                this.builds_search_changed(String::new(), cx);
                                this.builds_filter(cx);
                            })),
                    );
                }
                root =
                    root.child(
                        panel(t)
                            .p_2()
                            .gap_2()
                            .child(div().text_xs().text_color(rgb(t.muted)).child(
                                crate::i18n::choose(
                                    "Фильтр по конкретному предмету",
                                    "Filter by exact equipment",
                                ),
                            ))
                            .child(
                                div()
                                    .id("build-picker-results")
                                    .max_h(px(112.))
                                    .overflow_y_scroll()
                                    .child(suggestions),
                            ),
                    );
            }
        }
        let mut sorts = div().flex().flex_wrap().gap_1();
        for (i, sort) in Sort::ALL.into_iter().enumerate() {
            let activate = move |this: &mut Self, cx: &mut Context<Self>| {
                this.builds.query.sort = sort;
                this.builds_filter(cx);
            };
            sorts = sorts.child(
                crate::design_ui::tab(t, self.builds.query.sort == sort)
                    .id(("build-sort", i))
                    .text_xs()
                    .px_2()
                    .tab_index(0)
                    .focus_visible(move |el| el.border_color(rgb(t.accent)))
                    .child(sort_label(sort))
                    .on_click(cx.listener(move |this, _, _, cx| activate(this, cx))),
            );
        }
        let mut compact_sorts = Some(sorts);
        if !self.compact {
            root = root.child(compact_sorts.take().unwrap());
        }
        if let Some(error) = &self.builds.error {
            root = root.child(
                div()
                    .text_sm()
                    .text_color(rgb(t.accent))
                    .child(tr(error.clone())),
            );
        }
        root = root.when(self.compact, |el| {
            let category = CATEGORIES
                .into_iter()
                .find(|(key, _)| *key == self.builds.query.category.as_str())
                .map(|(_, label)| crate::i18n::label(label))
                .unwrap_or_else(|| crate::i18n::choose("Все", "All"));
            el.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .text_color(rgb(t.muted))
                            .line_clamp(1)
                            .child(format!(
                                "{} · {}{}",
                                sort_label(self.builds.query.sort),
                                category,
                                if self.builds.query.guide {
                                    crate::i18n::choose(" · гайд", " · guide")
                                } else {
                                    ""
                                }
                            )),
                    )
                    .child(
                        button(t, self.build_filters_open)
                            .id("build-filters-toggle")
                            .text_xs()
                            .px_2()
                            .tab_index(0)
                            .focus_visible(move |el| el.border_color(rgb(t.accent)))
                            .child(crate::i18n::choose(
                                "Сортировка и фильтры",
                                "Sort & filters",
                            ))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.build_filters_open = !this.build_filters_open;
                                cx.notify();
                            })),
                    ),
            )
        });
        let mut filters = panel(t)
            .p_2()
            .gap_2()
            .when_some(compact_sorts, |el, sorts| el.child(sorts))
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(t.muted))
                    .child(tr("Категория снаряжения")),
            );
        let mut cats = div()
            .flex()
            .when(self.compact, |el| el.flex_wrap())
            .when(!self.compact, |el| el.flex_col())
            .gap_1();
        for (i, (key, label)) in CATEGORIES.into_iter().enumerate() {
            cats = cats.child(
                button(
                    t,
                    self.builds.query.category == key && self.builds.query.item.is_none(),
                )
                .id(("build-category", i))
                .text_xs()
                .child(tr(label))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.builds.query.category = key.into();
                    this.builds.query.item = None;
                    this.builds.item_label = None;
                    this.builds_filter(cx);
                })),
            );
        }
        filters = filters
            .child(
                div()
                    .id("build-category-list")
                    .max_h(px(if self.compact { 96. } else { 300. }))
                    .overflow_y_scroll()
                    .child(cats),
            )
            .child(
                button(t, self.builds.query.guide)
                    .id("builds-guide")
                    .text_xs()
                    .child(tr("Только с гайдом"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.builds.query.guide = !this.builds.query.guide;
                        this.builds_filter(cx);
                    })),
            );

        filters = filters
            .child(
                button(t, false)
                    .id("builds-reset")
                    .text_xs()
                    .child(tr("Сбросить фильтры"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.builds.query.category.clear();
                        this.builds.query.item = None;
                        this.builds.item_label = None;
                        this.builds.query.guide = false;
                        // Retain the main free-text query; resetting filters is not clearing search.
                        this.builds_filter(cx);
                    })),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        button(t, false)
                            .id("builds-provider")
                            .text_xs()
                            .child("Arsenyx ↗")
                            .on_click(|_, _, cx| cx.open_url("https://www.arsenyx.com/builds")),
                    )
                    .child(
                        button(t, false)
                            .id("builds-overframe")
                            .text_xs()
                            .child("Overframe ↗")
                            .on_click(|_, _, cx| cx.open_url("https://overframe.gg/builds/")),
                    ),
            );
        root.child(
            div()
                .flex()
                .items_start()
                .gap_4()
                .when(self.compact, |el| el.flex_col())
                .when(!self.compact || self.build_filters_open, |el| {
                    el.child(
                        div()
                            .when(!self.compact, |el| el.w(px(232.)).flex_shrink_0())
                            .when(self.compact, |el| el.w_full())
                            .child(filters),
                    )
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .w_full()
                        .child(self.builds_results(cx)),
                ),
        )
    }
    fn builds_results(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let mut root = div().flex().flex_col().gap_2();
        let Some(snapshot) = &self.builds.snapshot else {
            return root.child(tr(if self.builds.loading {
                if self.builds.query.search.is_empty() {
                    "Загружаем публичные билды…"
                } else {
                    "Ищем билды: загружаем все совпадения перед сортировкой…"
                }
            } else {
                "Список не загружен. Повторите обновление."
            }));
        };
        let page = &snapshot.data;
        let pages = page.total.div_ceil(page.limit).max(1);
        root = root.child(
            div()
                .flex()
                .flex_wrap()
                .gap_1()
                .items_center()
                .justify_between()
                .child(div().text_xs().text_color(rgb(t.muted)).child(format!(
                    "{} {} · {}",
                    crate::i18n::choose("Найдено", "Found"),
                    page.total,
                    crate::live_ui::age(snapshot.fetched_at)
                )))
                .child(self.build_pager(page.page, pages, "top", cx)),
        );
        if snapshot.stale(now(), 300) {
            root = root.child(div().text_xs().text_color(rgb(t.accent)).child(tr(
                "Показан сохранённый список · обнови для проверки новых публикаций",
            )));
        }
        if page.builds.is_empty() {
            root = root.child(tr("Публичных билдов с такими фильтрами нет."));
        }
        for b in &page.builds {
            let slug = b.slug.clone();
            let views = self
                .builds
                .view_label(b, snapshot.fetched_at, ViewSource::List);
            let guide = if b.guide {
                crate::i18n::choose(" · есть гайд", " · guide")
            } else {
                ""
            };
            let shards = if b.shards && b.category == "warframes" {
                crate::i18n::choose(" · осколки", " · shards")
            } else {
                ""
            };
            let author = format!(
                "{}{}",
                b.author,
                b.organization
                    .as_ref()
                    .map(|n| format!(" · {n}"))
                    .unwrap_or_default()
            );
            let date = if b.updated_ms != b.created_ms {
                format!(
                    "{} {} · {} {}",
                    crate::i18n::choose("Опубликован", "Published"),
                    display_date(b.created_ms),
                    crate::i18n::choose("Обновлён", "Updated"),
                    display_date(b.updated_ms)
                )
            } else {
                format!(
                    "{} {}",
                    crate::i18n::choose("Опубликован", "Published"),
                    display_date(b.created_ms)
                )
            };
            let metrics = format!(
                "{} {} · {} {}{guide}{shards}",
                crate::i18n::choose("Формы:", "Forma:"),
                b.forma,
                crate::i18n::choose("Голоса:", "Votes:"),
                b.likes
            );
            root = root.child(
                panel(t)
                    .id(format!("build-open-{slug}"))
                    .role(gpui::Role::Button)
                    .aria_label(format!(
                        "{}: {}",
                        crate::i18n::choose("Открыть билд", "Open build"),
                        b.title
                    ))
                    .tab_index(0)
                    .cursor_pointer()
                    .focus_visible(move |el| el.border_color(rgb(t.accent)))
                    .hover(move |el| {
                        el.bg(rgba((t.foreground << 8) | 0x0c))
                            .border_color(rgba((t.accent << 8) | 0x48))
                    })
                    .active(move |el| el.bg(rgba((t.accent << 8) | 0x16)))
                    .p_2()
                    .gap_1()
                    .on_click(cx.listener(move |this, _, _, cx| this.build_open(slug.clone(), cx)))
                    .child(
                        div()
                            .flex()
                            .gap_3()
                            .items_center()
                            .child(
                                self.item_image(&b.item_id, if self.compact { 48. } else { 64. }),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_size(px(16.))
                                            .line_height(px(20.))
                                            .line_clamp(2)
                                            .child(b.title.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(rgb(t.accent))
                                            .line_clamp(1)
                                            .child(format!(
                                                "{} · {author}",
                                                crate::i18n::item_label(&b.item_id, &b.item_name)
                                            )),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(rgb(t.muted))
                                            .line_clamp(2)
                                            .child(tr(date)),
                                    )
                                    .child(div().text_xs().text_color(rgb(t.muted)).child(metrics))
                                    .child(div().text_xs().text_color(rgb(t.muted)).child(
                                        format!(
                                            "{} {views}",
                                            crate::i18n::choose("Просмотры:", "Views:")
                                        ),
                                    )),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .text_xs()
                                    .text_color(rgb(t.muted))
                                    .when(!self.compact, |el| {
                                        el.child(crate::i18n::choose("Открыть", "Open"))
                                    })
                                    .child(crate::shell_ui::lucide_icon(
                                        "arrow-right",
                                        t.muted,
                                        16.,
                                    )),
                            ),
                    ),
            );
        }
        root.child(self.build_pager(page.page, pages, "bottom", cx))
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(t.muted))
                    .child(crate::i18n::choose(
                        "Сортировка по данным списка Arsenyx, не по счётчикам в деталях.",
                        "Sorted by Arsenyx list data, not detail counters.",
                    )),
            )
    }
    fn build_pager(
        &self,
        current: usize,
        pages: usize,
        location: &'static str,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = THEMES[self.theme];
        let mut paging = div()
            .flex()
            .flex_wrap()
            .gap_1()
            .items_center()
            .text_xs()
            .child(format!(
                "{} {current} / {pages}",
                crate::i18n::choose("Страница", "Page")
            ));
        for (prev, enabled, target) in [
            (true, current > 1, current.saturating_sub(1)),
            (
                false,
                current < pages && current < 500,
                current.saturating_add(1),
            ),
        ] {
            let switch = move |this: &mut Self, cx: &mut Context<Self>| {
                this.builds.query.page = target;
                this.builds.snapshot = None;
                this.section_scroll[7].set_offset(gpui::point(px(0.), px(0.)));
                this.builds_load(false, cx);
            };
            let mut action = button(t, false)
                .id(format!(
                    "builds-{}-{location}",
                    if prev { "prev" } else { "next" }
                ))
                .text_xs()
                .px_2()
                .opacity(if enabled { 1. } else { 0.4 })
                .child(if prev {
                    crate::i18n::choose("← Назад", "← Previous")
                } else {
                    crate::i18n::choose("Далее →", "Next →")
                });
            if enabled {
                action = action
                    .tab_index(0)
                    .focus_visible(move |el| el.border_color(rgb(t.accent)))
                    .on_click(cx.listener(move |this, _, _, cx| switch(this, cx)));
            }
            paging = paging.child(action);
        }
        paging
    }
    fn community_stats(
        &self,
        summary: &builds::Summary,
        variant: &Value,
        cx: &mut Context<Self>,
    ) -> Div {
        use nexus_domain::editor;
        let t = THEMES[self.theme];
        let mut section = panel(t).gap_2().child(
            div()
                .text_lg()
                .child(crate::i18n::choose("Характеристики билда", "Build stats")),
        );
        if !self.builds.catalog_complete {
            return section.child(div().text_xs().text_color(rgb(t.muted)).child(
                crate::i18n::choose(
                    "Сверяем моды с локальным каталогом…",
                    "Checking installed mods against the local catalogue…",
                ),
            ));
        }
        let Some(item) =
            self.builds.catalog_item.as_ref().filter(|item| {
                item.id == summary.item_id && editor::category(item) != "unsupported"
            })
        else {
            return section.child(div().text_xs().text_color(rgb(t.muted)).child(
                crate::i18n::choose(
                    "Нет подтверждённых базовых характеристик этого снаряжения.",
                    "No verified base stats for this equipment.",
                ),
            ));
        };
        let mut c = editor::imported(item, variant);
        if let Some(attack) = self.builds.stat_attack {
            c["attack"] = attack.into();
        }
        if let Some(modes) = item.data["attacks"].as_array().filter(|a| !a.is_empty()) {
            let selected = c["attack"].as_u64().unwrap_or(0) as usize;
            if selected >= modes.len() {
                c["attack"] = 0.into();
            }
            section = section.child(div().text_xs().text_color(rgb(t.muted)).child(
                crate::i18n::choose("Режим атаки · просмотр", "Attack mode · preview"),
            ));
            let mut attacks = div().flex().flex_wrap().gap_1();
            for (index, attack) in modes.iter().enumerate() {
                let label = attack["name"].as_str().unwrap_or("Режим").to_owned();
                attacks = attacks.child(
                    button(t, c["attack"].as_u64().unwrap_or(0) == index as u64)
                        .id(("community-attack", index))
                        .text_xs()
                        .child(tr(label))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.builds.stat_attack = Some(index);
                            cx.notify();
                        })),
                );
            }
            section = section.child(attacks).child(div().text_xs().text_color(rgb(t.muted)).child(crate::i18n::choose("Урон отдельного компонента атаки, не сумма попадания и взрыва.", "Damage of an individual attack component, not combined impact and explosion.")));
        }
        editor::hydrate_catalog(&mut c, |id| self.builds.assets.get(id).map(|a| &a.data));
        let calculated = editor::stats(item, &c);
        let mut original = editor::new_config(item);
        original["attack"] = c["attack"].clone();
        original["equipmentRank"] = c["equipmentRank"].clone();
        let base = editor::stats(item, &original);
        section = section.child(
            div()
                .flex()
                .justify_between()
                .text_xs()
                .text_color(rgb(t.muted))
                .child(crate::i18n::choose("Без модов", "Unmodded"))
                .child(crate::i18n::choose("С билдом / Δ", "With build / Δ")),
        );
        for (name, value, unit) in &calculated.values {
            let before = base
                .values
                .iter()
                .find(|(k, _, u)| k == name && u == unit)
                .map(|(_, v, _)| *v);
            section = section.child(crate::editor_ui::build_stat_row(
                t, name, before, *value, unit,
            ));
        }
        if !calculated.damage.is_empty() || !base.damage.is_empty() {
            section = section
                .child(
                    div()
                        .text_sm()
                        .text_color(rgb(t.muted))
                        .child(crate::i18n::choose("Типы урона", "Damage types")),
                )
                .children(crate::editor_ui::build_damage_rows(t, &base, &calculated));
        }
        if !calculated.mechanics.is_empty() {
            section = section.child(div().text_sm().text_color(rgb(t.muted)).child(
                crate::i18n::choose(
                    "Специальные и сценарные эффекты",
                    "Special and scenario effects",
                ),
            ));
            for mechanic in &calculated.mechanics {
                section = section.child(
                    div()
                        .text_xs()
                        .text_color(rgb(t.muted))
                        .child(tr(mechanic.clone())),
                );
            }
        }
        if !calculated.warnings.is_empty() {
            section = section.child(div().text_sm().text_color(rgb(t.accent)).child(
                crate::i18n::choose(
                    "Частичный расчёт: неподтверждённые или условные эффекты",
                    "Partial calculation: unverified or conditional effects",
                ),
            ));
            for warning in calculated.warnings.iter().take(12) {
                section = section.child(
                    div()
                        .text_xs()
                        .text_color(rgb(t.muted))
                        .child(tr(warning.clone())),
                );
            }
            if calculated.warnings.len() > 12 {
                section = section.child(
                    div()
                        .text_xs()
                        .child(tr(format!("+{}", calculated.warnings.len() - 12))),
                );
            }
        }
        section.child(div().text_xs().text_color(rgb(t.muted)).child(crate::i18n::choose("Каталог и ранги автора. Условия боя не предполагаются. Данные не являются измерением в игре.", "Catalogue and author ranks. Combat conditions are not assumed. Not measured in-game.")))
    }
    fn build_detail_view(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let mut actions = div()
            .flex()
            .flex_wrap()
            .gap_2()
            .child(
                button(t, false)
                    .id("build-back")
                    .text_xs()
                    .child(if self.builds.item_origin.is_some() {
                        crate::i18n::choose("← К предмету", "← Back to item")
                    } else {
                        crate::i18n::choose("← К билдам", "← Back to builds")
                    })
                    .on_click(cx.listener(|this, _, _, cx| this.build_back(cx))),
            )
            .child(
                button(t, false)
                    .id("build-detail-refresh")
                    .text_xs()
                    .child(tr("Обновить билд"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(slug) = this.builds.slug.clone() {
                            this.builds.detail_generation += 1;
                            this.builds.catalog_complete = false;
                            this.builds.stat_attack = None;
                            this.builds.catalog_item = None;
                            this.builds.assets.clear();
                            this.builds.hovered_mod = None;
                            this.builds.pinned_mod = None;
                            this.builds.variant = 0;
                            this.builds.detail = None;
                            this.builds.detail_loading = true;
                            this.builds.detail_error = None;
                            this.builds_send(
                                BuildCommand::Detail {
                                    generation: this.builds.detail_generation,
                                    slug,
                                    force: true,
                                },
                                cx,
                            );
                        }
                    })),
            )
            .when_some(
                self.builds.slug.as_deref().and_then(builds::url),
                |row, url| {
                    row.child(
                        button(t, false)
                            .id("build-original")
                            .text_xs()
                            .child(tr("Оригинал и гайд ↗"))
                            .on_click(move |_, _, cx| cx.open_url(&url)),
                    )
                },
            );
        if let Some(d) = &self.builds.detail {
            let id = d.data.summary.item_id.clone();
            actions = actions.child(
                button(t, false)
                    .id("build-item-details")
                    .text_xs()
                    .child(tr("Предмет в энциклопедии →"))
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.open_full_item(id.clone(), cx)),
                    ),
            );
        }
        let mut root = crate::design_ui::page(t)
            .p_4()
            .gap_2()
            .w_full()
            .child(actions);
        if let Some(error) = &self.builds.detail_error {
            root = root.child(div().text_color(rgb(t.accent)).child(tr(error.clone())));
        }
        let Some(snapshot) = &self.builds.detail else {
            return root.child(tr(if self.builds.detail_loading {
                "Загружаем состав билда…"
            } else {
                "Конфигурация недоступна. Можно открыть оригинал."
            }));
        };
        let d = &snapshot.data;
        let b = &d.summary;
        let identity = div()
            .flex()
            .gap_4()
            .items_start()
            .child(self.item_image(&b.item_id, if self.compact { 72. } else { 128. }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(t.accent))
                            .child(crate::i18n::item_label(&b.item_id, &b.item_name)),
                    )
                    .child(
                        div()
                            .text_size(px(22.))
                            .line_height(px(28.))
                            .child(b.title.clone()),
                    )
                    .child(div().text_sm().child(tr(format!(
                            "Автор: {}{}",
                            b.author,
                            b.organization
                                .as_ref()
                                .map(|n| format!(" · {n}"))
                                .unwrap_or_default()
                        ))))
                    .child(div().text_xs().text_color(rgb(t.muted)).child(tr(format!(
                        "Опубликован: {} · обновлён: {}",
                        display_date(b.created_ms),
                        display_date(b.updated_ms)
                    )))),
            );
        let statistics = div()
            .flex()
            .flex_wrap()
            .gap_2()
            .items_center()
            .children(
                [
                    (crate::i18n::choose("Формы", "Forma"), b.forma.to_string()),
                    (crate::i18n::choose("Голоса", "Votes"), b.likes.to_string()),
                ]
                .into_iter()
                .map(|(label, number)| {
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .rounded(px(8.))
                        .border_1()
                        .border_color(rgba(t.border))
                        .p_2()
                        .min_w(px(84.))
                        .child(div().text_xs().text_color(rgb(t.muted)).child(label))
                        .child(div().text_lg().text_color(rgb(t.accent)).child(number))
                }),
            )
            .child(
                div()
                    .min_w(px(84.))
                    .max_w(px(320.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(rgba(t.border))
                    .p_2()
                    .text_xs()
                    .child(
                        div()
                            .text_color(rgb(t.muted))
                            .child(crate::i18n::choose("Просмотры", "Views")),
                    )
                    .child(
                        self.builds
                            .view_label(b, snapshot.fetched_at, ViewSource::Detail),
                    ),
            )
            .child(
                crate::design_ui::primary(t)
                    .id("edit-community-copy")
                    .text_sm()
                    .child(tr("Редактировать копию →"))
                    .on_click(cx.listener(|this, _, _, cx| this.editor_from_community(cx))),
            );
        root = root.child(panel(t).gap_3().child(identity).child(statistics).child(
            div().text_xs().text_color(rgb(t.muted)).child(tr(format!(
                "Arsenyx · снимок {}",
                display_date(snapshot.fetched_at * 1000)
            ))),
        ));
        let variants = d.config["variants"].as_array().filter(|v| !v.is_empty());
        if let Some(variants) = variants {
            let mut tabs = div().flex().flex_wrap().gap_2();
            for (i, v) in variants.iter().enumerate() {
                let label = v["label"].as_str().unwrap_or("Конфигурация");
                tabs = tabs.child(
                    button(t, self.builds.variant == i)
                        .id(("build-variant", i))
                        .text_xs()
                        .child(format!(
                            "{} {} · {label}",
                            crate::i18n::choose("Конфигурация", "Configuration"),
                            i + 1
                        ))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.builds.variant = i;
                            this.builds.stat_attack = None;
                            this.builds.hovered_mod = None;
                            this.builds.pinned_mod = None;
                            cx.notify();
                        })),
                );
            }
            root = root.child(tr(tabs));
        } else {
            root = root.child(
                div()
                    .text_xs()
                    .text_color(rgb(t.accent))
                    .pb_2()
                    .border_b_1()
                    .border_color(rgb(t.accent))
                    .child(crate::i18n::choose("Конфигурация A", "Configuration A")),
            );
        }
        let variant = variants
            .and_then(|vs| vs.get(self.builds.variant))
            .unwrap_or(&d.config);
        root = root.child(
            panel(t)
                .gap_3()
                .child(
                    div()
                        .text_lg()
                        .child(crate::i18n::choose("Установленные моды", "Installed mods")),
                )
                .child(self.build_mod_board(&b.category, variant, cx)),
        );
        let shard_source = variant
            .get("shards")
            .or_else(|| {
                variant["formIndex"]
                    .as_u64()
                    .and_then(|i| d.config["formShards"].get(i.to_string()))
            })
            .or_else(|| d.config.get("shards"));
        let mut stat_variant = variant.clone();
        if stat_variant.get("hasReactor").is_none()
            && let Some(value) = d.config.get("hasReactor")
        {
            stat_variant["hasReactor"] = value.clone();
        }
        if b.category == "warframes"
            && let Some(shards) = shard_source
        {
            stat_variant["shards"] = shards.clone();
        }
        root = root.child(self.community_stats(b, &stat_variant, cx));
        if b.category == "warframes"
            && let Some(shards) = shard_source
                .and_then(Value::as_array)
                .filter(|s| !s.is_empty())
        {
            root = root.child(self.community_shards(shards, cx));
        }
        if let Some(abilities) = variant["helminth"].as_object().filter(|m| !m.is_empty()) {
            root = root.child(self.community_helminth(abilities));
        }
        if builds::incarnon::enabled(variant) {
            root = root.child(self.incarnon_panel(&b.item_id, &b.item_name, variant, false, cx));
        }
        for (key, label) in [
            ("operatorAmp", "Усилитель"),
            ("focusSchool", "Школа Фокуса"),
            ("deploymentContext", "Контекст"),
        ] {
            if let Some(s) = variant[key].as_str() {
                root = root.child(tr(format!("{label}: {s}")));
            }
        }
        root.child(div().text_xs().text_color(rgb(t.muted)).child(tr("Варианты и дополнительные условия могут содержать особенности, которые этот просмотр ещё не интерпретирует. Полный авторский гайд и актуальная конфигурация доступны по ссылке на оригинал.")))
    }
}

#[cfg(test)]
mod view_evidence_tests {
    use super::*;
    fn summary(id: &str, slug: &str, views: Option<u64>) -> builds::Summary {
        let mut raw = serde_json::json!({"id":id,"slug":slug,"name":"Build","visibility":"PUBLIC","item":{"uniqueName":"/Lotus/Frame","name":"Frame","category":"warframes"},"createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z","likeCount":1,"formaCount":2});
        if let Some(views) = views {
            raw["viewCount"] = views.into();
        }
        builds::summary(&raw).unwrap()
    }
    #[test]
    fn conflicting_sources_are_retained_without_overwriting_or_reordering() {
        let mut state = BuildsState::default();
        let list = summary("id", "slug", Some(24));
        let missing = summary("id", "slug", None);
        state.observe_views(&list, 10, ViewSource::List);
        state.observe_views(&missing, 20, ViewSource::Detail);
        let known = state.view_values(&missing, 20, ViewSource::Detail);
        assert_eq!(known.list.unwrap().count, 24);
        assert!(known.detail.is_none());
        let other = summary("other", "slug", None);
        assert_eq!(
            state.view_values(&other, 20, ViewSource::Detail),
            ViewObservations::default()
        );
        let explicit = summary("id", "slug", Some(0));
        state.observe_views(&explicit, 21, ViewSource::Detail);
        let conflict = state.view_values(&list, 10, ViewSource::List);
        assert_eq!(conflict.list.unwrap().count, 24);
        assert_eq!(conflict.detail.unwrap().count, 0);
        assert_eq!(
            conflict,
            state.view_values(&explicit, 21, ViewSource::Detail)
        );
        assert_eq!(
            conflict,
            state.view_values(&missing, 30, ViewSource::Detail)
        );
        assert_eq!(list.view_count(), Some(24));
        assert!(conflict.label().contains("24") && conflict.label().contains("0"));
        state.observe_views(&summary("id", "slug", Some(25)), 22, ViewSource::List);
        state.observe_views(&list, 10, ViewSource::List);
        assert_eq!(
            state
                .view_values(&list, 10, ViewSource::List)
                .list
                .unwrap()
                .count,
            25
        );
    }
}
