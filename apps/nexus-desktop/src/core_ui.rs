use crate::Nexus;
use crate::design_ui::{button, panel};
use crate::i18n::child as tr;
use gpui::{Context, Div, ScrollHandle, Task, div, prelude::*, px, rgb, rgba};
use nexus_data_sync::{Command, Event};
use nexus_domain::catalog::{CatalogItem, CatalogStats};
use std::{
    path::PathBuf,
    sync::mpsc::Receiver,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub struct CoreState {
    pub commands: tokio::sync::mpsc::UnboundedSender<Command>,
    events: Receiver<Event>,
    pub stats: CatalogStats,
    pub query: String,
    pub category: String,
    pub items: Vec<CatalogItem>,
    pub selected: Option<CatalogItem>,
    pub image: Option<PathBuf>,
    pub error: Option<String>,
    pub status: String,
    pub syncing: bool,
    pub searching: bool,
    pub(crate) offset: usize,
    generation: u64,
    pub detail_generation: u64,
    pub full_page: bool,
    pub show_raw: bool,
    pub detail_tab: usize,
    pub grid: bool,
    pub filters_open: bool,
    pub shelf: nexus_database::library::LibraryShelf,
    pub favorites: std::collections::BTreeSet<String>,
    pub recent_count: usize,
    pub shortcuts_ready: bool,
    pub favorite_busy: bool,
    pub pending_visit: Option<(u64, String)>,
    pub thumbnails: std::collections::BTreeMap<String, PathBuf>,
    pub small_thumbnails: std::collections::BTreeMap<String, PathBuf>,
    pub image_batch: Vec<crate::media_ui::ImageRequest>,
    pub image_demand: std::cell::RefCell<Vec<crate::media_ui::ImageDemand>>,
    pub image_recency: std::collections::BTreeMap<String, u64>,
    pub image_sources: std::collections::BTreeMap<String, (Option<String>, Option<String>)>,
    pub image_clock: u64,
    pub image_batch_time: std::time::Instant,
    pub result_scroll: ScrollHandle,
    pub preview_scroll: ScrollHandle,
    pub full_scroll: ScrollHandle,
    pub full_outer_scroll: ScrollHandle,
    pub market_link: Option<nexus_domain::live::MarketItem>,
    pub(crate) pending: Option<Task<()>>,
}
impl CoreState {
    pub fn new() -> Self {
        let directory = std::env::var_os("NEXUS_DATA_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                std::env::current_exe()
                    .ok()
                    .and_then(|p| p.parent().map(|p| p.join("data")))
                    .unwrap_or_else(|| PathBuf::from("data"))
            });
        let (commands, events) =
            nexus_data_sync::start_with_language(directory, crate::i18n::choose("ru", "en"));
        Self {
            commands,
            events,
            stats: CatalogStats::default(),
            query: String::new(),
            category: String::new(),
            items: vec![],
            selected: None,
            image: None,
            error: None,
            status: "Открытие локальной базы…".into(),
            syncing: false,
            searching: false,
            offset: 0,
            generation: 0,
            detail_generation: 0,
            full_page: false,
            show_raw: false,
            detail_tab: 0,
            grid: true,
            filters_open: false,
            shelf: Default::default(),
            favorites: Default::default(),
            recent_count: 0,
            shortcuts_ready: false,
            favorite_busy: false,
            pending_visit: None,
            thumbnails: Default::default(),
            small_thumbnails: Default::default(),
            image_batch: Vec::new(),
            image_demand: Default::default(),
            image_recency: Default::default(),
            image_sources: Default::default(),
            image_clock: 0,
            image_batch_time: std::time::Instant::now(),
            result_scroll: ScrollHandle::new(),
            preview_scroll: ScrollHandle::new(),
            full_scroll: ScrollHandle::new(),
            full_outer_scroll: ScrollHandle::new(),
            market_link: None,
            pending: None,
        }
    }
    pub fn age(&self) -> String {
        self.stats
            .last_sync
            .map(|t| {
                let now = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs() as i64;
                let hours = now.saturating_sub(t) / 3600;
                if hours == 0 {
                    "Обновлено менее часа назад".into()
                } else {
                    format!("Обновлено {hours} ч назад")
                }
            })
            .unwrap_or_else(|| "Каталог ещё не загружен".into())
    }
}

pub fn category_name(key: &str) -> &str {
    crate::i18n::label(match key {
        "Warframes" => "Варфреймы",
        "Primary" => "Основное оружие",
        "Secondary" => "Вторичное оружие",
        "Melee" => "Ближний бой",
        "Mods" => "Моды",
        "Resources" => "Ресурсы",
        "Relics" => "Реликвии",
        "Arcanes" => "Мистификаторы",
        "Sentinels" => "Стражи",
        "Pets" => "Компаньоны",
        "Components" => "Компоненты",
        "Archwing" => "Арчвинг",
        "Arch-Gun" => "Арчганы",
        "Arch-Melee" => "Арчмили",
        "SentinelWeapons" => "Оружие стражей",
        "Gear" => "Снаряжение",
        "Misc" => "Другое",
        "Node" => "Миссии",
        "Quests" => "Квесты",
        "Fish" => "Рыбалка",
        _ => key,
    })
}
pub(crate) fn name(item: &CatalogItem) -> &str {
    if crate::i18n::is_english() || item.name_ru.is_empty() {
        &item.name
    } else {
        &item.name_ru
    }
}
pub(crate) fn clean(s: &str) -> String {
    let mut tag = false;
    s.chars()
        .filter(|c| match c {
            '<' => {
                tag = true;
                false
            }
            '>' => {
                tag = false;
                false
            }
            _ => !tag,
        })
        .collect::<String>()
        .replace("\\n", "\n")
}

impl Nexus {
    pub fn start_core(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(80))
                    .await;
                if this
                    .update(cx, |this, cx| {
                        this.poll_core(cx);
                        this.poll_updates(cx);
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }
    fn poll_core(&mut self, cx: &mut Context<Self>) {
        if self.startup.needs_frame() {
            cx.notify();
        }
        self.live_tick(cx);
        self.tray_tick(cx);
        self.overlay_tick(cx);
        let events: Vec<_> = self.core.events.try_iter().collect();
        if events.is_empty() {
            return;
        }
        for event in events {
            match event {
                Event::Companion { generation, result }
                    if generation == self.companion.generation =>
                {
                    self.companion.busy = false;
                    self.companion.answer = Some(result);
                }
                Event::DisplayNames(names) => crate::i18n::set_item_names(names),
                Event::Startup(event) => {
                    // The Windows GUI has no console; retain source outcomes in startup.log.
                    match &event {
                        nexus_data_sync::startup::StartupEvent::Step { label, success } => {
                            crate::diagnostics::note(&format!(
                                "Startup source: {label} · success={success}"
                            ));
                        }
                        nexus_data_sync::startup::StartupEvent::PreparingViews { offline } => {
                            crate::diagnostics::note(&format!(
                                "Startup views: preparing · offline={offline}"
                            ));
                        }
                        nexus_data_sync::startup::StartupEvent::Finished { offline, failures } => {
                            crate::diagnostics::note(&format!(
                                "Startup finished · offline={offline} · failures={failures}"
                            ));
                        }
                        _ => {}
                    }
                    match &event {
                        nexus_data_sync::startup::StartupEvent::Step {
                            label: "Состояние мира",
                            ..
                        } => self.live.world_loading = false,
                        nexus_data_sync::startup::StartupEvent::Step {
                            label: "Каталог Market",
                            ..
                        } => self.live.market_loading = false,
                        nexus_data_sync::startup::StartupEvent::Step {
                            label: "Таблицы добычи",
                            success: true,
                        } if self.section == crate::STAR_CHART_SECTION => {
                            self.load_star_chart(true, cx);
                        }
                        nexus_data_sync::startup::StartupEvent::Step {
                            label: "Билды сообщества",
                            success: false,
                        } if self.builds.snapshot.is_none() => {
                            self.builds.loading = false;
                            self.builds.error = Some(
                                crate::i18n::choose(
                                    "Источник билдов недоступен. Повторим при открытии.",
                                    "Community builds source unavailable. Retry on opening.",
                                )
                                .into(),
                            );
                        }
                        nexus_data_sync::startup::StartupEvent::Finished {
                            offline: true, ..
                        } => {
                            self.live.world_loading = false;
                            self.live.market_loading = false;
                            self.core.syncing = false;
                        }
                        _ => {}
                    }
                    let empty_offline = self.core.stats.count == 0
                        && matches!(
                            event,
                            nexus_data_sync::startup::StartupEvent::Finished { offline: true, .. }
                        );
                    self.startup.event(event);
                    if empty_offline {
                        self.startup.status="Нет связи с источниками. Локального каталога ещё нет — подключись к интернету и обнови данные.".into();
                    }
                }
                Event::Builds(event) => self.builds_event(event, cx),
                Event::Editor(event) => self.editor_event(event, cx),
                Event::Profile(event) => self.profile_event(event, cx),
                Event::StarChart { generation, result } => {
                    self.star_chart_event(generation, result, cx)
                }
                Event::Live(event) => self.live_event(event, cx),
                Event::Ready(stats) => {
                    self.startup.ready = true;
                    self.startup.status = "Проверяем доступность источников…".into();
                    self.live.world_attempt = nexus_data_sync::live::now();
                    self.core.stats = stats;
                    self.core.status = self.core.age();
                    // Network startup publishes initial views after source jobs finish.
                }
                Event::Progress(text) => {
                    self.core.status = text;
                    self.core.syncing = true;
                }
                Event::Synced(stats) => {
                    if self.startup.finished {
                        let _ = self.core.commands.send(Command::LibraryLoad);
                    }
                    self.core.stats = stats;
                    self.core.image_batch.clear();
                    self.core.syncing = false;
                    self.core.error = None;
                    self.core.status = self.core.age();
                    if self.startup.finished {
                        if !self.core.full_page {
                            self.search_now(cx);
                        }
                        self.profile_load(cx);
                        if self.section == crate::STAR_CHART_SECTION {
                            self.load_star_chart(true, cx);
                        }
                    }
                }
                Event::Library {
                    state,
                    favorite_finished,
                } => {
                    let refresh = self.core.shortcuts_ready
                        && self.core.shelf != nexus_database::library::LibraryShelf::All;
                    self.core.favorites = state.favorites.into_iter().collect();
                    self.core.recent_count = state.recent_count;
                    self.core.shortcuts_ready = true;
                    if favorite_finished {
                        self.core.favorite_busy = false;
                    }
                    if refresh {
                        self.request_library_results(cx);
                    }
                }
                Event::Results { generation, items } if generation == self.core.generation => {
                    if items.is_empty()
                        && self.core.offset > 0
                        && self.core.shelf != nexus_database::library::LibraryShelf::All
                    {
                        self.core.offset = self.core.offset.saturating_sub(48);
                        self.request_library_results(cx);
                    } else {
                        self.core.items = items;
                        self.core.searching = false;
                    }
                }
                Event::Detail { generation, item } if generation == self.core.detail_generation => {
                    if self
                        .core
                        .pending_visit
                        .as_ref()
                        .is_some_and(|(g, id)| *g == generation && id == &item.id)
                    {
                        self.core.pending_visit = None;
                        let _ = self.core.commands.send(Command::LibraryVisit {
                            id: item.id.clone(),
                        });
                    }
                    self.core.image = self.core.thumbnails.get(&item.id).cloned();
                    self.core.selected = Some(*item);
                    self.link_selected();
                }
                Event::Image {
                    id,
                    source,
                    path,
                    thumbnail,
                } => {
                    if let Some(thumbnail) = thumbnail {
                        self.core.small_thumbnails.insert(id.clone(), thumbnail);
                    } else {
                        self.core.small_thumbnails.remove(&id);
                    }
                    self.core
                        .image_recency
                        .insert(id.clone(), self.core.image_clock);
                    self.core.image_sources.insert(id.clone(), source);
                    if self
                        .core
                        .selected
                        .as_ref()
                        .is_some_and(|item| item.id == id)
                    {
                        self.core.image = Some(path.clone());
                    }
                    self.core.thumbnails.insert(id, path);
                }
                Event::Error {
                    operation,
                    generation,
                    message,
                } => {
                    if operation == "library" {
                        self.core.favorite_busy = false;
                    }
                    let current = match operation {
                        "search" => generation == Some(self.core.generation),
                        "detail" | "image" => generation == Some(self.core.detail_generation),
                        _ => true,
                    };
                    if operation == "init" {
                        self.startup.ready = true;
                        self.startup.dismissed = true;
                        self.startup.finished = true;
                    }
                    if current {
                        if operation == "sync" {
                            self.core.syncing = false;
                            self.core.status = self.core.age();
                        }
                        if operation == "search" {
                            self.core.searching = false;
                        }
                        self.core.error = Some(message);
                    }
                }
                _ => {}
            }
        }
        cx.notify();
    }
    pub fn search_now(&mut self, cx: &mut Context<Self>) {
        self.core.result_scroll.set_offset(gpui::Point::default());
        self.section_scroll[1].set_offset(gpui::Point::default());
        self.request_library_results(cx);
    }
    pub(crate) fn request_library_results(&mut self, cx: &mut Context<Self>) {
        self.core.generation += 1;
        self.core.searching = true;
        if self
            .core
            .commands
            .send(Command::Search {
                shelf: self.core.shelf,
                generation: self.core.generation,
                query: self.core.query.clone(),
                category: self.core.category.clone(),
                offset: self.core.offset,
            })
            .is_err()
        {
            self.core.searching = false;
            self.core.error = Some("Служба каталога остановлена. Перезапустите приложение.".into());
        }
        cx.notify();
    }
    pub fn query_changed(&mut self, query: String, cx: &mut Context<Self>) {
        self.core.query = query;
        self.core.offset = 0;
        if self.quick_search.is_none() {
            self.leave_full();
            self.navigate(1, cx);
            self.navigation.focus_pending = false;
        }
        // Invalidate outstanding results immediately, then debounce local SQLite only.
        self.core.generation += 1;
        self.core.pending = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(180))
                .await;
            let _ = this.update(cx, |this, cx| this.search_now(cx));
        }));
        cx.notify();
    }
    pub fn sync_catalog(&mut self, cx: &mut Context<Self>) {
        if !self.core.syncing {
            self.core.error = None;
            self.core.syncing = true;
            self.core.status = "Подключение к WFCD…".into();
            if self.core.commands.send(Command::Sync).is_err() {
                self.core.syncing = false;
                self.core.error = Some("Служба каталога недоступна".into());
            }
            cx.notify();
        }
    }
    pub fn select_item(&mut self, id: String, cx: &mut Context<Self>) {
        self.core.detail_generation += 1;
        self.core.pending_visit = Some((self.core.detail_generation, id.clone()));
        self.core.selected = None;
        self.core.image = None;
        self.core.market_link = None;
        self.core.preview_scroll.set_offset(gpui::Point::default());
        self.core.error = None;
        if self
            .core
            .commands
            .send(Command::Detail {
                generation: self.core.detail_generation,
                id,
            })
            .is_err()
        {
            self.core.error = Some("Не удалось открыть карточку".into());
        }
        cx.notify();
    }
    pub fn catalogue(&self, cx: &mut Context<Self>) -> Div {
        let theme = nexus_glass::THEMES[self.theme];
        let mut content = panel(theme)
            .w_full()
            .shadow_none()
            .rounded(px(16.))
            .when(!self.compact, |el| el.h_full().min_h_0().overflow_hidden())
            .gap_3()
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .child(
                                div()
                                    .text_2xl()
                                    .line_height(gpui::px(32.))
                                    .child(tr("Библиотека")),
                            )
                            .child(div().text_sm().text_color(rgb(theme.muted)).child(tr(
                                format!(
                                    "{} предметов · {}",
                                    self.core.stats.count,
                                    self.core.age()
                                ),
                            ))),
                    )
                    .child(
                        crate::library_ui::library_control(theme, false)
                            .id("sync-catalog")
                            .text_xs()
                            .on_click(cx.listener(|this, _, _, cx| this.sync_catalog(cx)))
                            .child(tr(if self.core.syncing {
                                "Обновление…"
                            } else {
                                "Обновить данные"
                            })),
                    ),
            )
            .child(self.library_toolbar(cx))
            .child(self.library_shelves(cx))
            .when(self.core.filters_open, |el| {
                el.child(self.library_categories(cx))
            });
        if !self.comparison.selection.items().is_empty() || self.comparison.message.is_some() {
            content = content.child(self.comparison_tray(cx));
        }
        if self.core.syncing {
            content = content.child(
                div()
                    .text_sm()
                    .text_color(rgb(theme.accent))
                    .child(tr(self.core.status.clone())),
            );
        }
        if let Some(error) = &self.core.error {
            content = content.child(
                div()
                    .text_sm()
                    .text_color(rgb(theme.accent))
                    .child(tr(error.clone())),
            );
        }
        let mut results = div().flex().flex_col().gap_2().flex_1().min_w_0();
        if self.core.searching {
            results = results.child(
                div()
                    .text_color(rgb(theme.muted))
                    .child(tr("Поиск в локальном каталоге…")),
            );
        }
        if self.core.items.is_empty() && !self.core.searching {
            results=results.child(tr(if self.core.shelf!=nexus_database::library::LibraryShelf::All {"Здесь пока нет предметов или они скрыты поиском/категорией. Добавляй звёздочкой в избранное или открывай карточки для списка недавних."}else if self.core.stats.count==0 {"Данные ещё не загружены. Нажмите «Обновить данные», если загрузка не началась автоматически."}else{"Ничего не найдено. Измените запрос или категорию."}));
        }
        results = results.child(self.library_results(cx));
        let page = self.core.offset / 48 + 1;
        results = results.child(
            div()
                .flex()
                .gap_2()
                .items_center()
                .when(self.core.offset > 0, |row| {
                    row.child(
                        button(theme, false)
                            .id("previous-results")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.core.offset = this.core.offset.saturating_sub(48);
                                this.search_now(cx);
                            }))
                            .child(tr("← Назад")),
                    )
                })
                .child(div().text_xs().child(tr(format!("Страница {page}"))))
                .when(self.core.items.len() > 48, |row| {
                    row.child(
                        button(theme, false)
                            .id("next-results")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.core.offset += 48;
                                this.search_now(cx);
                            }))
                            .child(tr("Далее →")),
                    )
                }),
        );
        let details = if let Some(item) = &self.core.selected {
            self.item_card(item, false, cx)
        } else {
            panel(theme).w_full().flex_shrink_0().child(div().text_lg().line_height(gpui::px(24.)).child(tr("Выбери предмет")))
                .child(div().text_sm().text_color(rgb(theme.muted)).child(tr("Характеристики, описание и рецепт появятся здесь. Поиск сверху работает локально, в том числе без интернета.")))
        };
        content.child(
            div()
                .flex()
                .when(!self.compact, |el| el.flex_1().min_h_0())
                .gap_4()
                .when(self.compact, |el| el.flex_col())
                .child(
                    div()
                        .id("catalog-results")
                        .when(self.compact, |el| el.w_full().h(px(360.)).flex_shrink_0())
                        .when(!self.compact, |el| el.flex_1().h_full())
                        .min_w_0()
                        .overflow_y_scroll()
                        .track_scroll(&self.core.result_scroll)
                        .child(tr(results)),
                )
                .when(!self.core.grid, |el| {
                    el.child(
                        div()
                            .id(("catalog-details", self.core.detail_generation as usize))
                            .when(!self.compact, |el| el.w(px(340.)).h_full())
                            .when(self.compact, |el| el.w_full().h(px(420.)))
                            .flex_shrink_0()
                            .overflow_y_scroll()
                            .track_scroll(&self.core.preview_scroll)
                            .child(details),
                    )
                }),
        )
    }
    pub fn item_card(&self, item: &CatalogItem, full: bool, cx: &mut Context<Self>) -> Div {
        let theme = nexus_glass::THEMES[self.theme];
        let mut card = panel(theme)
            .when(full, |card| {
                card.w_full().p_0().bg(rgba(0)).border_0().shadow_none()
            })
            .when(!full && !self.compact, |card| card.w(px(340.)))
            .when(self.compact, |card| card.w_full())
            .flex_shrink_0()
            .gap_3();
        if !full {
            card = card
                .child(
                    div()
                        .text_xl()
                        .line_height(gpui::px(28.))
                        .text_color(rgb(theme.accent))
                        .child(tr(name(item).to_owned())),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(rgb(theme.muted))
                        .child(tr(item.name.clone())),
                );
            card = card.child(
                div()
                    .text_xs()
                    .text_color(rgb(theme.muted))
                    .child(tr(category_name(&item.category).to_owned())),
            );
            // Reserve the portrait's size while it is being loaded.
            card = card.child(self.item_image(&item.id, 120.));
        }
        let mut actions = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .py_2()
            .child(self.library_favorite_button(item, "item-page-favorite".into(), cx));
        let compare_item = item.clone();
        actions = actions.child(
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .px_2()
                .border_l_1()
                .border_color(rgba(theme.border))
                .child(
                    crate::library_ui::library_control(
                        theme,
                        self.comparison.selection.contains(&item.id),
                    )
                    .id("item-card-compare")
                    .child(tr(if self.comparison.selection.contains(&item.id) {
                        "Убрать из сравнения ×"
                    } else {
                        "+ Сравнить"
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.toggle_compare(compare_item.clone(), cx)
                    })),
                )
                .when(!self.comparison.selection.items().is_empty(), |el| {
                    el.child(
                        crate::library_ui::library_control(theme, false)
                            .id("item-card-open-comparison")
                            .child(tr(format!(
                                "Открыть сравнение · {} →",
                                self.comparison.selection.items().len()
                            )))
                            .on_click(cx.listener(|this, _, _, cx| this.open_comparison(cx))),
                    )
                })
                .when_some(self.comparison.message.clone(), |el, message| {
                    el.child(
                        div()
                            .text_sm()
                            .text_color(rgb(theme.accent))
                            .child(tr(message)),
                    )
                }),
        );

        if full
            && self.core.detail_tab == 3
            && nexus_domain::editor::category(item) != "unsupported"
        {
            let id = item.id.clone();
            actions = actions.child(
                crate::library_ui::library_control(theme, true)
                    .id("item-editor")
                    .child(tr("Создать свой билд →"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.editor_open(id.clone(), None, None, cx)
                    })),
            );
        }
        let owned_id = item.id.clone();
        let identity = nexus_domain::profile::Identity {
            id: item.id.clone(),
            name: name(item).to_owned(),
            category: item.category.clone(),
        };
        actions = actions
            .child(
                crate::library_ui::library_control(theme, false)
                    .id("item-owned")
                    .text_xs()
                    .child(tr("В коллекцию →"))
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.open_owned(owned_id.clone(), cx)),
                    ),
            )
            .child(
                crate::library_ui::library_control(theme, false)
                    .id("item-goal")
                    .bg(rgba((theme.accent << 8) | 0xff))
                    .text_color(rgb(theme.background))
                    .text_xs()
                    .child(tr("Добавить в цели →"))
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.add_goal(identity.clone(), cx)),
                    ),
            );
        if full
            && self.core.detail_tab == 2
            && item.data["components"]
                .as_array()
                .is_some_and(|c| !c.is_empty())
        {
            let id = item.id.clone();
            let label = name(item).to_owned();
            let seconds = item.data["buildTime"].as_u64().unwrap_or(0);
            actions = actions.child(
                crate::library_ui::library_control(theme, false)
                    .id("item-foundry")
                    .text_xs()
                    .child(tr("Запланировать в кузнице →"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.prepare_foundry(id.clone(), label.clone(), seconds, cx)
                    })),
            );
        }
        if full
            && self.core.detail_tab == 3
            && matches!(
                item.category.as_str(),
                "Warframes"
                    | "Primary"
                    | "Secondary"
                    | "Melee"
                    | "Pets"
                    | "Sentinels"
                    | "Archwing"
                    | "Arch-Gun"
                    | "Arch-Melee"
                    | "SentinelWeapons"
            )
        {
            let id = item.id.clone();
            let label = name(item).to_owned();
            actions = actions.child(
                crate::library_ui::library_control(theme, false)
                    .id("item-builds")
                    .text_xs()
                    .child(tr("Билды сообщества →"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.builds_for_item(id.clone(), label.clone(), cx)
                    })),
            );
        }
        if full && self.core.detail_tab == 3 {
            actions=actions.child(div().w_full().min_w_0().text_sm().child(tr("Создай локальную конфигурацию или открой билды сообщества для поддержанного снаряжения. Для остальных типов предметов редактор недоступен.")));
        }
        if !full {
            let id = item.id.clone();
            actions = actions.child(
                crate::library_ui::library_control(theme, true)
                    .id("preview-full")
                    .child(tr("На весь экран →"))
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.open_full_item(id.clone(), cx)),
                    ),
            );
        }
        if item.category == "Relics"
            && nexus_domain::acquisition::relic_aliases(&item.name).is_some()
        {
            let id = item.id.clone();
            actions = actions.child(
                crate::library_ui::library_control(theme, true)
                    .id("item-relic-calculate")
                    .child(tr("Рассчитать эту реликвию →"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_relic_from_map(id.clone(), cx);
                    })),
            );
        }
        if let Some(link) = &self.core.market_link {
            let item = link.clone();
            actions = actions.child(
                crate::library_ui::library_control(theme, false)
                    .id("item-market")
                    .child(tr(format!(
                        "Market: {} →",
                        crate::i18n::choose(item.name(), item.english())
                    )))
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.market_open(item.clone(), cx)),
                    ),
            );
        }
        card = card.child(actions);
        if full && self.core.detail_tab == 1 {
            card = card.child(self.acquisition_panel(item, true, cx));
        }
        if !full || self.core.detail_tab == 0 {
            if full {
                card = card.child(self.item_overview(item));
            } else {
                let description = if crate::i18n::is_english() || item.description_ru.is_empty() {
                    &item.description
                } else {
                    &item.description_ru
                };
                if !description.is_empty() {
                    card = card.child(div().text_sm().child(tr(clean(description))));
                }
                if let Some(passive) = item.data["_ru"]["passiveDescription"]
                    .as_str()
                    .or_else(|| item.data["passiveDescription"].as_str())
                {
                    card = card
                        .child(
                            div()
                                .text_lg()
                                .line_height(gpui::px(24.))
                                .child(tr("Пассивная способность")),
                        )
                        .child(div().text_sm().child(tr(clean(passive))));
                }
                for (key, label) in [
                    ("type", "Тип"),
                    ("rarity", "Редкость"),
                    ("baseDrain", "Базовая вместимость"),
                    ("fusionLimit", "Максимальный ранг"),
                    ("polarity", "Полярность"),
                    ("masteryReq", "Ранг мастерства"),
                    ("health", "Здоровье"),
                    ("shield", "Щиты"),
                    ("armor", "Броня"),
                    ("power", "Энергия"),
                    ("sprintSpeed", "Скорость бега"),
                    ("criticalChance", "Критический шанс"),
                    ("criticalMultiplier", "Критический множитель"),
                    ("procChance", "Шанс статуса"),
                    ("fireRate", "Скорострельность"),
                    ("magazineSize", "Магазин"),
                    ("reloadTime", "Перезарядка, с"),
                    ("buildPrice", "Изготовление, кредиты"),
                    ("buildTime", "Изготовление, с"),
                    ("ducats", "Дукаты"),
                ] {
                    if let Some(value) = item.data.get(key).filter(|v| !v.is_null()) {
                        let value = if matches!(key, "criticalChance" | "procChance")
                            && value.is_number()
                        {
                            format!("{:.1}%", value.as_f64().unwrap_or_default() * 100.)
                        } else {
                            value
                                .as_str()
                                .map(str::to_owned)
                                .unwrap_or_else(|| value.to_string())
                        };
                        card = card.child(
                            div()
                                .flex()
                                .justify_between()
                                .gap_2()
                                .text_sm()
                                .child(tr(label))
                                .when(key == "polarity", |row| {
                                    row.child(crate::polarity_ui::labeled(
                                        Some(&value),
                                        theme.foreground,
                                        18.,
                                    ))
                                })
                                .when(key != "polarity", |row| row.child(tr(value))),
                        );
                    }
                }
                if let Some(tradable) = item.data["tradable"].as_bool() {
                    card = card.child(div().text_sm().child(tr(if tradable {
                        "Можно обменивать между игроками"
                    } else {
                        "Не обменивается между игроками"
                    })));
                }
                if let Some(abilities) = item.data["abilities"].as_array() {
                    card = card.child(
                        div()
                            .text_lg()
                            .line_height(gpui::px(24.))
                            .child(tr("Способности")),
                    );
                    for ability in abilities {
                        let translation =
                            item.data["_ru"]["abilities"].as_array().and_then(|list| {
                                list.iter()
                                    .find(|ru| ru["abilityUniqueName"] == ability["uniqueName"])
                            });
                        let title = translation
                            .and_then(|ru| ru["abilityName"].as_str())
                            .or_else(|| ability["name"].as_str())
                            .unwrap_or("Способность");
                        let description = translation
                            .and_then(|ru| ru["description"].as_str())
                            .or_else(|| ability["description"].as_str())
                            .unwrap_or_default();
                        card = card
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(rgb(theme.accent))
                                    .child(tr(title.to_owned())),
                            )
                            .child(div().text_xs().child(tr(clean(description))));
                    }
                }
            }
            if let Some(damage) = item.data["damage"].as_object() {
                card = card.child(
                    div()
                        .text_lg()
                        .line_height(gpui::px(24.))
                        .child(tr("Базовый урон")),
                );
                for (key, value) in damage
                    .iter()
                    .filter(|(_, v)| v.as_f64().is_some_and(|n| n > 0.))
                {
                    card = card.child(
                        div()
                            .text_sm()
                            .child(tr(format!("{key}: {:.2}", value.as_f64().unwrap()))),
                    );
                }
            }
            let ranks = item.data["_ru"]["levelStats"]
                .as_array()
                .or_else(|| item.data["levelStats"].as_array());
            if let Some(ranks) = ranks.filter(|r| !r.is_empty()) {
                card = card.child(
                    div()
                        .text_lg()
                        .line_height(gpui::px(24.))
                        .child(tr("Эффекты по рангам")),
                );
                for (rank, effects) in ranks.iter().enumerate() {
                    if let Some(stats) = effects["stats"].as_array() {
                        let text = stats
                            .iter()
                            .filter_map(|s| s.as_str())
                            .map(clean)
                            .collect::<Vec<_>>()
                            .join("\n");
                        card =
                            card.child(div().text_xs().child(tr(format!("Ранг {rank}: {text}"))));
                    }
                }
            }
            if let Some(rewards) = item.data["rewards"].as_array() {
                card = card.child(
                    div()
                        .text_lg()
                        .line_height(gpui::px(24.))
                        .child(tr("Награды реликвии")),
                );
                for reward in rewards {
                    let title = reward["item"]["name"].as_str().unwrap_or("Награда");
                    let chance = reward["chance"].as_f64().unwrap_or_default();
                    card = card.child(div().text_sm().child(tr(format!("{title} · {chance:.2}%"))));
                }
            }
        }
        if full && self.core.detail_tab == 2 {
            card = card.child(
                div()
                    .text_lg()
                    .line_height(gpui::px(24.))
                    .child(tr("Изготовление")),
            );
            card = card.child(div().text_sm().child(tr(format!(
                    "Кредиты: {} · время: {} с",
                    item.data["buildPrice"]
                        .as_u64()
                        .map(|n| n.to_string())
                        .unwrap_or_else(|| "неизвестно".into()),
                    item.data["buildTime"]
                        .as_u64()
                        .map(|n| n.to_string())
                        .unwrap_or_else(|| "неизвестно".into())
                ))));
            if let Some(components) = item.data["components"].as_array().filter(|c| !c.is_empty()) {
                card = card.child(
                    div()
                        .text_lg()
                        .line_height(gpui::px(24.))
                        .child(tr("Рецепт · компоненты")),
                );
                for (index, component) in components.iter().enumerate() {
                    if let Some(id) = component["uniqueName"].as_str() {
                        let id = id.to_owned();
                        let label = component["name"]
                            .as_str()
                            .unwrap_or_else(|| id.rsplit('/').next().unwrap_or("Компонент"));
                        card = card.child(
                            button(theme, false)
                                .id(("component", index))
                                .text_xs()
                                .child(tr(format!(
                                    "{} × {} →",
                                    label,
                                    component["itemCount"].as_u64().unwrap_or(1)
                                )))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if this.core.full_page {
                                        this.open_full_item(id.clone(), cx)
                                    } else {
                                        this.select_item(id.clone(), cx)
                                    }
                                })),
                        );
                    }
                }
            } else {
                card = card.child(tr("Рецепт изготовления в каталоге отсутствует."));
            }
        }
        if full && self.core.detail_tab == 4 {
            card = card.child(
                button(theme, false)
                    .id("all-source-data")
                    .child(tr(if self.core.show_raw {
                        "Скрыть все данные источника ↑"
                    } else {
                        "Все данные источника ↓"
                    }))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.core.show_raw = !this.core.show_raw;
                        cx.notify();
                    })),
            );
            if self.core.show_raw {
                card = card.child(div().font_family("Consolas").text_xs().child(tr(
                    serde_json::to_string_pretty(&item.data).unwrap_or_default(),
                )));
            }
        }
        if let Some(wiki) = item.data["wikiaUrl"]
            .as_str()
            .filter(|u| u.starts_with("https://wiki.warframe.com/"))
        {
            let wiki = wiki.to_owned();
            card = card.child(
                button(theme, false)
                    .id("open-wiki")
                    .on_click(move |_, _, cx| cx.open_url(&wiki))
                    .child(tr("Открыть в Wiki ↗")),
            );
        }
        card.child(div().h(px(1.)).bg(rgba(theme.border)))
            .child(div().text_xs().text_color(rgb(theme.muted)).child(tr("Источник: WFCD / warframe-items. Данные сообщества; игровые материалы принадлежат Digital Extremes.")))
            .child(button(theme,false).id("copy-item-name").on_click({let text=item.name.clone();move |_,_,cx|cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.clone()))}).child(tr("Скопировать название")))
    }
}
