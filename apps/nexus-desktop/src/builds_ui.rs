use crate::Nexus;
use crate::design_ui::{button, panel};
use crate::i18n::child as tr;
use gpui::{Context, Div, Pixels, Point, div, prelude::*, px, rgb, rgba};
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
    pub item_label: Option<String>,
    pub picker_query: String,
    pub picker_generation: u64,
    pub items: Vec<CatalogItem>,
    pub picker_error: Option<String>,
    pub list_offset: Point<Pixels>,
}
fn display_date(ms: i64) -> String {
    nexus_domain::foundry::utc(ms / 1000)
        .replace('T', " ")
        .replace('Z', " UTC")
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
        self.builds.generation += 1;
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
        self.builds.detail = None;
        self.section_scroll[7].set_offset(gpui::point(px(0.), px(0.)));
        self.builds_load(false, cx);
    }
    pub(crate) fn builds_for_item(&mut self, id: String, name: String, cx: &mut Context<Self>) {
        self.builds.query.item = Some(id);
        self.builds.item_label = Some(name);
        self.builds.query.search.clear();
        self.builds_query
            .update(cx, |input, cx| input.set_text(String::new(), cx));
        self.builds_search_changed(String::new(), cx);
        self.builds.query.category.clear();
        self.builds.query.page = 1;
        self.builds.snapshot = None;
        self.builds.slug = None;
        self.navigate(7, cx);
        self.section_scroll[7].set_offset(gpui::point(px(0.), px(0.)));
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
        self.builds.assets.clear();
        self.builds.hovered_mod = None;
        self.builds.pinned_mod = None;
        self.builds.list_offset = self.section_scroll[7].offset();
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
    pub(crate) fn build_back(&mut self, cx: &mut Context<Self>) {
        self.navigation_back(cx);
    }
    pub(crate) fn builds_event(&mut self, event: BuildEvent, cx: &mut Context<Self>) {
        match event {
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
                    self.builds.snapshot = None;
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
        let mut root = crate::design_ui::page(t).gap_4().child(
            div()
                .flex()
                .flex_wrap()
                .justify_between()
                .items_center()
                .gap_3()
                .child(crate::design_ui::heading(
                    t,
                    "Билды сообщества",
                    "Публичные конфигурации Arsenyx",
                ))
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
        root = root.child(div().text_xs().text_color(rgb(t.muted)).child(
            crate::i18n::choose(
                "Точные русские названия снаряжения распознаются по локальной базе. Остальной текст ищется как в источнике.",
                "Exact Russian equipment names are resolved using the local catalogue. Other text is searched as provided by the source.",
            )
        ));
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
                for (i, item) in local_items.into_iter().enumerate() {
                    let id = item.id.clone();
                    let name = crate::core_ui::name(item).to_owned();
                    let selected = name.clone();
                    suggestions = suggestions.child(
                        button(t, self.builds.query.item.as_deref() == Some(id.as_str()))
                            .id(("build-item-suggestion", i))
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
        let mut sorts = div()
            .flex()
            .flex_wrap()
            .gap_1()
            .border_b_1()
            .border_color(rgba(t.border));
        for (i, sort) in Sort::ALL.into_iter().enumerate() {
            sorts = sorts.child(
                crate::design_ui::tab(t, self.builds.query.sort == sort)
                    .id(("build-sort", i))
                    .text_xs()
                    .child(tr(match sort {
                        Sort::Newest => "Новые публикации",
                        Sort::Updated => "Обновлённые",
                        Sort::Popular => "Голоса",
                        Sort::FormaLow => "Меньше Форм",
                        Sort::FormaHigh => "Больше Форм",
                        Sort::Viewed => "Просмотры",
                        Sort::Name => "Название: A → Z",
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.builds.query.sort = sort;
                        this.builds_filter(cx);
                    })),
            );
        }
        root = root.child(sorts);
        if let Some(error) = &self.builds.error {
            root = root.child(
                div()
                    .text_sm()
                    .text_color(rgb(t.accent))
                    .child(tr(error.clone())),
            );
        }
        root = root.when(self.compact, |el| {
            el.child(
                button(t, self.build_filters_open)
                    .id("build-filters-toggle")
                    .child(tr("Снаряжение и фильтры"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.build_filters_open = !this.build_filters_open;
                        cx.notify();
                    })),
            )
        });
        let mut filters = panel(t)
            .gap_3()
            .child(div().text_sm().child(tr("Категория снаряжения")));
        let mut cats = div().flex().flex_col().gap_1();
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
                    .max_h(px(if self.compact { 160. } else { 300. }))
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
        let mut root = div().flex().flex_col().gap_3();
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
        root = root.child(div().text_xs().text_color(rgb(t.muted)).child(tr(format!(
            "Найдено {} · страница {} / {} · снимок {}",
            page.total,
            page.page,
            pages,
            crate::live_ui::age(snapshot.fetched_at)
        ))));
        if snapshot.stale(now(), 300) {
            root = root.child(div().text_xs().text_color(rgb(t.accent)).child(tr(
                "Показан сохранённый список · обнови для проверки новых публикаций",
            )));
        }
        if page.builds.is_empty() {
            root = root.child(tr("Публичных билдов с такими фильтрами нет."));
        }
        for (i, b) in page.builds.iter().enumerate() {
            let slug = b.slug.clone();
            root = root.child(
                panel(t)
                    .p_4()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .items_start()
                            .gap_4()
                            .child(
                                self.item_image(&b.item_id, if self.compact { 64. } else { 80. }),
                            )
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
                                            .child(b.item_name.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(18.))
                                            .line_height(px(24.))
                                            .line_clamp(3)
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
                                    .child(div().text_xs().text_color(rgb(t.muted)).child(tr(
                                        format!("Опубликован {}", display_date(b.created_ms)),
                                    )))
                                    .when(b.updated_ms != b.created_ms, |el| {
                                        el.child(div().text_xs().text_color(rgb(t.muted)).child(
                                            tr(format!("Обновлён {}", display_date(b.updated_ms))),
                                        ))
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .justify_between()
                            .items_center()
                            .gap_2()
                            .pt_3()
                            .border_t_1()
                            .border_color(rgba(t.border))
                            .child(div().text_xs().text_color(rgb(t.muted)).child(tr(format!(
                                "Форм: {} · голосов: {} · просмотров: {}{}{}",
                                b.forma,
                                b.likes,
                                b.views,
                                if b.guide { " · есть гайд" } else { "" },
                                if b.shards && b.category == "warframes" {
                                    " · осколки"
                                } else {
                                    ""
                                }
                            ))))
                            .child(
                                button(t, false)
                                    .id(("build-open", i))
                                    .text_xs()
                                    .child(tr("Открыть билд →"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.build_open(slug.clone(), cx)
                                    })),
                            ),
                    ),
            );
        }
        let mut paging = div()
            .flex()
            .gap_2()
            .items_center()
            .child(tr(format!("Страница {} / {}", page.page, pages)));
        if page.page > 1 {
            paging = paging.child(
                button(t, false)
                    .id("builds-prev")
                    .child(tr("← Назад"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.builds.query.page -= 1;
                        this.builds.snapshot = None;
                        this.section_scroll[7].set_offset(gpui::point(px(0.), px(0.)));
                        this.builds_load(false, cx);
                    })),
            );
        }
        if page.page < pages && page.page < 500 {
            paging = paging.child(
                button(t, false)
                    .id("builds-next")
                    .child(tr("Далее →"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.builds.query.page += 1;
                        this.builds.snapshot = None;
                        this.section_scroll[7].set_offset(gpui::point(px(0.), px(0.)));
                        this.builds_load(false, cx);
                    })),
            );
        }
        root.child(tr(paging)).child(div().text_xs().text_color(rgb(t.muted)).child(tr("Сортировка применяется ко всей выдаче источника. Дата публикации указана по времени создания билда на сайте; отдельное время открытия публичного доступа источник не сообщает. При новых публикациях страницы могут сдвигаться. Overframe открывается отдельно.")))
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
                    .child(tr("← Назад"))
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
                            .child(b.item_name.clone()),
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
                    (crate::i18n::choose("Формы", "Forma"), b.forma),
                    (crate::i18n::choose("Голоса", "Votes"), b.likes),
                    (crate::i18n::choose("Просмотры", "Views"), b.views),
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
                        .child(
                            div()
                                .text_lg()
                                .text_color(rgb(t.accent))
                                .child(number.to_string()),
                        )
                }),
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
        if variant["incarnonEnabled"].as_bool() == Some(true) {
            root = root.child(
                div()
                    .text_lg()
                    .line_height(gpui::px(24.))
                    .child(tr("Инкарнон")),
            );
            if let Some(perks) = variant["incarnonPerks"].as_array() {
                for (i, p) in perks.iter().enumerate().take(8) {
                    root = root.child(tr(format!(
                        "Эволюция {}: {}",
                        i + 1,
                        p.as_str().unwrap_or("не выбрана")
                    )));
                }
            }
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
