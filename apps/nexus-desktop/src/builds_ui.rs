use crate::Nexus;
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
use nexus_glass::{THEMES, button, panel};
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
fn value(v: &Value, key: &str) -> String {
    v[key].as_str().unwrap_or("—").chars().take(4096).collect()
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
        self.builds.query.category.clear();
        self.builds.query.page = 1;
        self.builds.snapshot = None;
        self.builds.slug = None;
        self.navigate(7, cx);
        self.section_scroll[7].set_offset(gpui::point(px(0.), px(0.)));
    }
    pub(crate) fn builds_search_changed(&mut self, query: String, cx: &mut Context<Self>) {
        self.builds.picker_query = query.clone();
        self.builds.picker_generation += 1;
        self.builds.picker_error = None;
        self.builds.items.clear();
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
        let mut root=panel(t).w_full().gap_3().child(div().flex().justify_between().items_center().child(div().text_2xl().child(tr("Билды сообщества")))
   .child(button(t,false).id("builds-refresh").child(tr(if self.builds.loading{"Загрузка…"}else{"Обновить"})).on_click(cx.listener(|this,_,_,cx|this.builds_load(true,cx)))))
   .child(div().text_xs().text_color(rgb(t.muted)).child(tr("Источник: Arsenyx · публичные билды игроков. Сначала новые — по дате публикации; обновление старого билда не делает его новым. Авторские пояснения доступны в оригинале.")));
        root = root.child(
            button(t, true)
                .id("my-builds-editor")
                .child(tr("Открыть конструктор билдов →"))
                .on_click(cx.listener(|this, _, _, cx| this.editor_library(cx))),
        );
        if let Some(error) = &self.builds.error {
            root = root.child(
                div()
                    .text_sm()
                    .text_color(rgb(t.accent))
                    .child(tr(error.clone())),
            );
        }
        let mut sorts = div().flex().flex_wrap().gap_2();
        for (i, sort) in Sort::ALL.into_iter().enumerate() {
            sorts = sorts.child(
                button(t, self.builds.query.sort == sort)
                    .id(("build-sort", i))
                    .text_xs()
                    .child(tr(sort.label()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.builds.query.sort = sort;
                        this.builds_filter(cx);
                    })),
            );
        }
        root = root.child(tr(sorts));
        let mut cats = div().flex().flex_wrap().gap_2();
        for (i, (key, label)) in CATEGORIES.into_iter().enumerate() {
            cats = cats.child(
                button(t, self.builds.query.category == key)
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
        root = root.child(tr(cats));
        root = root.child(
            div()
                .flex()
                .gap_2()
                .flex_wrap()
                .child(
                    button(t, self.builds.query.guide)
                        .id("builds-guide")
                        .text_xs()
                        .child(tr("Только с гайдом"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.builds.query.guide = !this.builds.query.guide;
                            this.builds_filter(cx);
                        })),
                )
                .child(
                    button(t, false)
                        .id("builds-provider")
                        .text_xs()
                        .child(tr("Arsenyx ↗"))
                        .on_click(|_, _, cx| cx.open_url("https://www.arsenyx.com/builds")),
                )
                .child(
                    button(t, false)
                        .id("builds-overframe")
                        .text_xs()
                        .child(tr("Overframe · внешний сайт ↗"))
                        .on_click(|_, _, cx| cx.open_url("https://overframe.gg/builds/")),
                ),
        );
        root = root.child(div().flex().gap_2().items_center()
            .child(div().flex_1().min_w_0().border_1().border_color(rgba(t.border)).rounded_lg().child(tr(self.builds_query.clone())))
            .child(button(t, false).id("builds-find").child(tr("Найти"))
                .on_click(cx.listener(|this, _, _, cx| this.builds_submit(cx)))))
            .child(div().text_xs().text_color(rgb(t.muted)).child(tr("Поиск билдов на Arsenyx: Enter или «Найти». Для русского названия снаряжения используй поле ниже.")));
        root = root.child(
            div()
                .border_1()
                .border_color(rgba(t.border))
                .rounded_lg()
                .child(tr(self.builds_input.clone())),
        );
        if let Some(error) = &self.builds.picker_error {
            root = root.child(div().text_xs().child(tr(error.clone())));
        }
        if !self.builds.picker_query.trim().is_empty() {
            if self.builds.items.is_empty() {
                root=root.child(div().text_xs().text_color(rgb(t.muted)).child(tr("Поиск снаряжения в локальной базе · до 16 результатов. Название билда и автор здесь не ищутся.")));
            }
            for (i, item) in self.builds.items.iter().enumerate() {
                let id = item.id.clone();
                let name = if crate::i18n::is_english() || item.name_ru.is_empty() {
                    item.name.clone()
                } else {
                    item.name_ru.clone()
                };
                let selected = name.clone();
                root = root.child(
                    button(t, false)
                        .id(("build-item", i))
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(tr(self.item_image(&item.id, 48.)))
                        .text_xs()
                        .child(tr(format!("{name} · {} → билды", item.name)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.builds.query.item = Some(id.clone());
                            this.builds.item_label = Some(selected.clone());
                            this.builds.query.category.clear();
                            this.builds_input
                                .update(cx, |v, cx| v.set_text(String::new(), cx));
                            this.builds.picker_query.clear();
                            this.builds.items.clear();
                            this.builds_filter(cx);
                        })),
                );
            }
        }
        if let Some(item) = &self.builds.query.item {
            root = root.child(
                div()
                    .flex()
                    .gap_2()
                    .items_center()
                    .child(tr(format!(
                        "Предмет: {}",
                        self.builds.item_label.as_deref().unwrap_or(item)
                    )))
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
            "{} билдов · страница {} / {} · снимок {} · возраст {} с",
            page.total,
            page.page,
            pages,
            display_date(snapshot.fetched_at * 1000),
            now().saturating_sub(snapshot.fetched_at)
        ))));
        if page.builds.is_empty() {
            root = root.child(tr("Публичных билдов с такими фильтрами нет."));
        }
        for (i, b) in page.builds.iter().enumerate() {
            let slug = b.slug.clone();
            root =
                root.child(
                    panel(t)
                        .p_4()
                        .gap_2()
                        .child(tr(self.item_image(&b.item_id, 80.)))
                        .child(
                            div()
                                .text_lg()
                                .text_color(rgb(t.accent))
                                .child(b.title.clone()),
                        )
                        .child(tr(format!(
                            "{} · {}{}",
                            b.item_name,
                            b.author,
                            b.organization
                                .as_ref()
                                .map(|n| format!(" · {n}"))
                                .unwrap_or_default()
                        )))
                        .child(div().text_sm().child(tr(format!(
                            "Опубликован: {} · обновлён: {}",
                            display_date(b.created_ms),
                            display_date(b.updated_ms)
                        ))))
                        .child(div().text_xs().text_color(rgb(t.muted)).child(tr(format!(
                            "Форм: {} · голосов: {} · просмотров: {}{}{}",
                            b.forma,
                            b.likes,
                            b.views,
                            if b.guide { " · есть гайд" } else { "" },
                            if b.shards { " · осколки" } else { "" }
                        ))))
                        .child(
                            button(t, true)
                                .id(("build-open", i))
                                .active(|style| style.opacity(0.72))
                                .child(tr("Открыть билд →"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.build_open(slug.clone(), cx)
                                })),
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
            actions = actions.child(tr(self.item_image(&d.data.summary.item_id, 72.)));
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
        actions = actions.child(
            button(t, true)
                .id("edit-community-copy")
                .text_xs()
                .child(tr("Редактировать копию →"))
                .on_click(cx.listener(|this, _, _, cx| this.editor_from_community(cx))),
        );
        let mut root = panel(t).p_4().gap_2().w_full().child(actions);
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
        root = root
            .child(
                div()
                    .text_xl()
                    .child(tr(format!("УЛУЧШЕНИЯ: {}", b.item_name.to_uppercase()))),
            )
            .child(div().text_sm().child(b.title.clone()))
            .child(div().text_xs().text_color(rgb(t.muted)).child(tr(format!(
                "{} · {} · Форм: {} · голосов: {}",
                b.item_name, b.author, b.forma, b.likes
            ))))
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(rgb(t.muted))
                    .child(tr(format!(
                        "Опубликован: {} · обновлён: {} · Arsenyx, снимок {}",
                        display_date(b.created_ms),
                        display_date(b.updated_ms),
                        display_date(snapshot.fetched_at * 1000)
                    ))),
            );
        let variants = d.config["variants"].as_array().filter(|v| !v.is_empty());
        if let Some(variants) = variants {
            let mut tabs = div().flex().flex_wrap().gap_2();
            for (i, v) in variants.iter().enumerate() {
                let label = v["label"].as_str().unwrap_or("Конфигурация");
                tabs = tabs.child(
                    button(t, self.builds.variant == i)
                        .id(("build-variant", i))
                        .text_xs()
                        .child(tr(format!("КОНФИГУРАЦИЯ {} · {label}", i + 1)))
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
                    .child(tr("КОНФИГУРАЦИЯ A")),
            );
        }
        let variant = variants
            .and_then(|vs| vs.get(self.builds.variant))
            .unwrap_or(&d.config);
        root = root.child(self.build_mod_board(&b.category, variant, cx));
        let shard_source = variant
            .get("shards")
            .or_else(|| {
                variant["formIndex"]
                    .as_u64()
                    .and_then(|i| d.config["formShards"].get(i.to_string()))
            })
            .or_else(|| d.config.get("shards"));
        if let Some(shards) = shard_source
            .and_then(Value::as_array)
            .filter(|s| !s.is_empty())
        {
            root = root.child(div().text_lg().child(tr("Осколки Архонта")));
            for s in shards.iter().filter(|s| !s.is_null()).take(16) {
                root = root.child(tr(format!(
                    "{} · {}{}",
                    value(s, "color"),
                    value(s, "stat"),
                    if s["tauforged"].as_bool() == Some(true) {
                        " · Тау"
                    } else {
                        ""
                    }
                )));
            }
        }
        if let Some(abilities) = variant["helminth"].as_object().filter(|m| !m.is_empty()) {
            root = root.child(div().text_lg().child(tr("Гельминт")));
            for (slot, a) in abilities.iter().take(8) {
                root = root.child(tr(format!(
                    "Слот {slot}: {} · {}",
                    value(a, "name"),
                    value(a, "source")
                )));
            }
        }
        if variant["incarnonEnabled"].as_bool() == Some(true) {
            root = root.child(div().text_lg().child(tr("Инкарнон")));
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
