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

fn catalogue_sync_warning(has_cache: bool) -> &'static str {
    if has_cache {
        crate::i18n::choose(
            "Каталог не обновился. Сохранённые предметы доступны.",
            "Catalogue refresh failed. Saved items are available.",
        )
    } else {
        crate::i18n::choose(
            "Каталог не загрузился. Повторите обновление.",
            "Catalogue could not load. Try refreshing again.",
        )
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum CatalogueViewState {
    Pending,
    Items,
    Error,
    Empty,
}
fn catalogue_view_state(
    searching: bool,
    item_count: usize,
    local_error: bool,
) -> CatalogueViewState {
    if searching {
        CatalogueViewState::Pending
    } else if item_count > 0 {
        CatalogueViewState::Items
    } else if local_error {
        CatalogueViewState::Error
    } else {
        CatalogueViewState::Empty
    }
}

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
    pub sync_error: Option<String>,
    pub status: String,
    pub syncing: bool,
    pub searching: bool,
    pub(crate) offset: usize,
    generation: u64,
    pub detail_generation: u64,
    pub full_page: bool,
    pub show_raw: bool,
    pub detail_tab: usize,
    pub acquisition_page: Option<(String, usize)>,
    pub item_parent_page: Option<(String, usize)>,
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
    pub image_protected: Vec<PathBuf>,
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
    pub market_link_checked: bool,
    pub market_link_failed: bool,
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
            sync_error: None,
            status: "Открытие локальной базы…".into(),
            syncing: false,
            searching: false,
            offset: 0,
            generation: 0,
            detail_generation: 0,
            full_page: false,
            show_raw: false,
            detail_tab: 0,
            acquisition_page: None,
            item_parent_page: None,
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
            image_protected: Vec::new(),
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
            market_link_checked: false,
            market_link_failed: false,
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
                        nexus_data_sync::startup::StartupEvent::CachedStep {
                            label,
                            fetched_at,
                        } => {
                            crate::diagnostics::note(&format!(
                                "Startup source: {label} · cached=true · fetched_at={fetched_at}"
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
                        nexus_data_sync::startup::StartupEvent::CachedStep {
                            label: "Каталог и переводы",
                            ..
                        } => self.core.syncing = false,
                        nexus_data_sync::startup::StartupEvent::CachedStep {
                            label: "Каталог Market",
                            ..
                        } => self.live.market_loading = false,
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
                Event::Builds(event) => {
                    use crate::startup_ui::BUILDS_SOURCE;
                    use nexus_data_sync::builds::BuildEvent;
                    if self.startup.finished {
                        match &event {
                            BuildEvent::List {
                                generation,
                                query,
                                snapshot,
                                warning,
                            } if *generation == self.builds.generation
                                && *query == self.builds.query =>
                            {
                                self.startup.source_observed(
                                    BUILDS_SOURCE,
                                    warning.is_none(),
                                    if warning.is_none() {
                                        snapshot.fetched_at
                                    } else {
                                        nexus_data_sync::live::now()
                                    },
                                );
                            }
                            BuildEvent::Error {
                                generation,
                                operation: "list",
                                ..
                            } if *generation == self.builds.generation => {
                                self.startup.source_observed(
                                    BUILDS_SOURCE,
                                    false,
                                    nexus_data_sync::live::now(),
                                );
                            }
                            _ => {}
                        }
                    }
                    self.builds_event(event, cx);
                }
                Event::Editor(event) => self.editor_event(event, cx),
                Event::Profile(event) => self.profile_event(event, cx),
                Event::StarChart { generation, result } => {
                    self.star_chart_event(generation, result, cx)
                }
                Event::Live(event) => {
                    use crate::startup_ui::{MARKET_SOURCE, WORLD_SOURCE};
                    use nexus_data_sync::live::{LiveEvent, now};
                    match &event {
                        LiveEvent::World {
                            language,
                            snapshot,
                            refreshing: false,
                            ..
                        } if *language == crate::i18n::choose("ru", "en") => {
                            let success = !crate::design_ui::stale_world(snapshot, now());
                            self.startup.source_observed(
                                WORLD_SOURCE,
                                success,
                                if success { snapshot.fetched_at } else { now() },
                            );
                        }
                        LiveEvent::Manifest {
                            i64_time,
                            cached,
                            refreshing: false,
                        } if !cached
                            || (*i64_time > 0
                                && *i64_time <= now()
                                && now().saturating_sub(*i64_time) < 900) =>
                        {
                            self.startup.source_observed(MARKET_SOURCE, true, *i64_time);
                        }
                        LiveEvent::Error {
                            operation: "world",
                            generation,
                            ..
                        } if *generation == Some(u64::from(crate::i18n::is_english())) => {
                            self.startup.source_observed(WORLD_SOURCE, false, now());
                        }
                        LiveEvent::Error {
                            operation: "manifest",
                            ..
                        } => {
                            self.startup.source_observed(MARKET_SOURCE, false, now());
                        }
                        _ => {}
                    }
                    self.live_event(event, cx);
                }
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
                    self.startup.source_observed(
                        crate::startup_ui::CATALOG_SOURCE,
                        true,
                        stats.last_sync.unwrap_or_else(nexus_data_sync::live::now),
                    );
                    self.core.stats = stats;
                    self.core.image_batch.clear();
                    self.core.syncing = false;
                    self.core.sync_error = None;
                    self.core.status = self.core.age();
                    if self.startup.finished {
                        if !self.core.full_page {
                            self.request_library_results(cx);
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
                Event::Results { generation, items }
                    if generation & crate::quick_search::QUICK_SEARCH_GENERATION != 0 =>
                {
                    self.quick_search_results(generation, items);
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
                        self.core.error = None;
                    }
                }
                Event::Detail { generation, item } if generation == self.core.detail_generation => {
                    if self.startup.finished {
                        let current = nexus_data_sync::live::now();
                        if item.data["_acquisitionWarning"].as_str().is_some() {
                            self.startup.source_observed(
                                crate::startup_ui::DROPS_SOURCE,
                                false,
                                current,
                            );
                        } else if let Some(at) = item.data["_acquisitionAt"].as_i64()
                            && item.data["_acquisitionLegacy"].as_bool() == Some(false)
                            && at <= current
                            && current.saturating_sub(at) <= 86400
                        {
                            self.startup
                                .source_observed(crate::startup_ui::DROPS_SOURCE, true, at);
                        }
                    }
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
                    if self.core.full_page
                        && self.core.detail_tab == 3
                        && let Some(id) = self
                            .core
                            .selected
                            .as_ref()
                            .filter(|item| crate::item_page_ui::item_has_builds(item))
                            .map(|item| item.id.clone())
                    {
                        let page = self.item_build_page(&id);
                        self.ensure_item_builds(id, page, cx);
                    }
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
                Event::ArtworkCachePruned { paths } => {
                    let paths: std::collections::BTreeSet<_> = paths.into_iter().collect();
                    let mut removed = std::collections::BTreeSet::new();
                    self.core.thumbnails.retain(|id, path| {
                        let keep = !paths.contains(path);
                        if !keep {
                            removed.insert(id.clone());
                        }
                        keep
                    });
                    self.core.small_thumbnails.retain(|id, path| {
                        let keep = !paths.contains(path);
                        if !keep {
                            removed.insert(id.clone());
                        }
                        keep
                    });
                    for id in removed {
                        self.core.image_sources.remove(&id);
                    }
                    if self.core.image.as_ref().is_some_and(|p| paths.contains(p)) {
                        self.core.image = None;
                    }
                }
                Event::Error {
                    operation,
                    generation,
                    message,
                } => {
                    if operation == "search"
                        && generation
                            .is_some_and(|g| g & crate::quick_search::QUICK_SEARCH_GENERATION != 0)
                    {
                        self.quick_search_error(generation.unwrap_or_default());
                        continue;
                    }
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
                            self.record_catalog_sync_failure(message);
                        } else {
                            if operation == "search" {
                                self.core.searching = false;
                            }
                            self.core.error = Some(message);
                        }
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
        self.core.items.clear();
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
        self.navigate(1, cx);
        self.core.query = query;
        self.core.offset = 0;
        self.navigation.focus_pending = false;
        self.core.searching = true; // invalidate displayed matches before debounce
        self.core.items.clear();
        self.core.error = None;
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
    fn record_catalog_sync_failure(&mut self, message: String) {
        crate::diagnostics::note(&format!("Catalogue refresh failed: {message}"));
        self.core.sync_error = Some(message);
        self.startup.source_observed(
            crate::startup_ui::CATALOG_SOURCE,
            false,
            nexus_data_sync::live::now(),
        );
    }
    pub fn sync_catalog(&mut self, cx: &mut Context<Self>) {
        if !self.core.syncing {
            self.core.syncing = true;
            self.core.status = "Подключение к WFCD…".into();
            if self.core.commands.send(Command::Sync).is_err() {
                self.core.syncing = false;
                self.core.status = self.core.age();
                self.record_catalog_sync_failure("Служба каталога недоступна".into());
            }
            cx.notify();
        }
    }
    pub fn select_item(&mut self, id: String, cx: &mut Context<Self>) {
        self.core.detail_generation += 1;
        self.core.acquisition_page = None;
        self.core.item_parent_page = None;
        self.core.pending_visit = Some((self.core.detail_generation, id.clone()));
        self.core.selected = None;
        self.core.image = None;
        self.core.market_link = None;
        self.core.market_link_checked = false;
        self.core.market_link_failed = false;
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
            .h_full()
            .min_h_0()
            .overflow_hidden()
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
            .when(self.core.sync_error.is_some(), |el| {
                el.child(
                    div()
                        .text_sm()
                        .text_color(rgb(theme.accent))
                        .child(catalogue_sync_warning(self.core.stats.count > 0)),
                )
            })
            .when(self.core.filters_open, |el| {
                el.child(self.library_categories(cx))
            });
        if !self.comparison.selection.items().is_empty() || self.comparison.message.is_some() {
            content = content.child(self.comparison_tray(cx));
        }
        let mut results = div().flex().flex_col().gap_2().flex_1().min_w_0();
        match catalogue_view_state(
            self.core.searching,
            self.core.items.len(),
            self.core.error.is_some(),
        ) {
            CatalogueViewState::Pending => {
                results = results.child(self.library_pending_results());
            }
            CatalogueViewState::Error => {
                results = results.child(div().text_sm().text_color(rgb(theme.accent)).child(tr(
                    self.core.error.as_deref().unwrap_or_default().to_owned(),
                )));
            }
            CatalogueViewState::Empty => {
                results=results.child(tr(if self.core.shelf!=nexus_database::library::LibraryShelf::All {"Здесь пока нет предметов или они скрыты поиском/категорией. Добавляй звёздочкой в избранное или открывай карточки для списка недавних."}else if self.core.stats.count==0 {"Данные ещё не загружены. Нажмите «Обновить данные», если загрузка не началась автоматически."}else{"Ничего не найдено. Измените запрос или категорию."}));
            }
            CatalogueViewState::Items => {
                if let Some(error) = &self.core.error {
                    results = results.child(
                        div()
                            .text_sm()
                            .text_color(rgb(theme.accent))
                            .child(tr(error.clone())),
                    );
                }
                results = results.child(self.library_results(cx));
            }
        }
        let page = self.core.offset / 48 + 1;
        let prev = !self.core.searching && self.core.offset > 0;
        let next = !self.core.searching && self.core.items.len() > 48;
        let status = if self.core.searching {
            crate::i18n::choose("Поиск…", "Searching…").to_owned()
        } else if self.core.syncing {
            crate::i18n::text(&self.core.status)
        } else if self.core.error.is_some() && self.core.items.is_empty() {
            crate::i18n::choose("Ошибка", "Error").to_owned()
        } else {
            format!(
                "{} {}",
                self.core.items.len().min(48),
                crate::i18n::choose("на странице", "on page")
            )
        };
        content = content.child(
            div()
                .flex()
                .gap_2()
                .items_center()
                .child(if prev {
                    button(theme, false)
                        .id("previous-results")
                        .child(tr("← Назад"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.core.offset = this.core.offset.saturating_sub(48);
                            this.search_now(cx);
                        }))
                } else {
                    button(theme, false)
                        .id("previous-results")
                        .tab_stop(false)
                        .opacity(0.42)
                        .child(tr("← Назад"))
                })
                .child(
                    div()
                        .text_xs()
                        .flex_shrink_0()
                        .child(tr(format!("Страница {page}"))),
                )
                .child(if next {
                    button(theme, false)
                        .id("next-results")
                        .child(tr("Далее →"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.core.offset += 48;
                            this.search_now(cx);
                        }))
                } else {
                    button(theme, false)
                        .id("next-results")
                        .tab_stop(false)
                        .opacity(0.42)
                        .child(tr("Далее →"))
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .line_clamp(1)
                        .text_xs()
                        .text_color(rgb(theme.muted))
                        .child(status),
                ),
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
                .flex_1()
                .min_h_0()
                .gap_4()
                .when(self.compact, |el| el.flex_col())
                .child(
                    div()
                        .id("catalog-results")
                        .when(self.compact, |el| el.w_full().flex_1().min_h_0())
                        .when(!self.compact, |el| el.flex_1().h_full())
                        .min_w_0()
                        .overflow_y_scroll()
                        .track_scroll(&self.core.result_scroll)
                        .child(tr(results)),
                )
                .when(!self.core.grid && !self.compact, |el| {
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
        let tab = crate::item_page_ui::effective_item_tab(item, self.core.detail_tab);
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
                        .child(crate::library_ui::qualified_item_name(item)),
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
        let inventory_record = nexus_domain::catalog::is_inventory_record(item);
        if (inventory_record || nexus_domain::catalog::is_attached_equipment(item))
            && !nexus_domain::catalog::is_modular_ingredient(item)
        {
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
        }
        if full && tab == 3 && crate::item_page_ui::item_has_builds(item) {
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
        if inventory_record {
            let owned_id = item.id.clone();
            let identity = nexus_domain::profile::Identity {
                id: item.id.clone(),
                name: name(item).to_owned(),
                category: item.category.clone(),
            };
            actions =
                actions
                    .child(
                        crate::library_ui::library_control(theme, false)
                            .id("item-owned")
                            .text_xs()
                            .child(tr("В коллекцию →"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_owned(owned_id.clone(), cx)
                            })),
                    )
                    .child(
                        crate::library_ui::library_control(theme, false)
                            .id("item-goal")
                            .bg(rgba((theme.accent << 8) | 0xff))
                            .text_color(rgb(theme.background))
                            .text_xs()
                            .child(tr("Добавить в цели →"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.add_goal(identity.clone(), cx)
                            })),
                    );
        }
        if item.category == "Node" {
            let id = item.id.clone();
            actions =
                actions.child(
                    crate::library_ui::library_control(theme, true)
                        .id("item-open-node")
                        .child(crate::i18n::choose("На карте →", "Open star chart →"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_star_chart_node(id.clone(), cx)
                        })),
                );
        }
        if full && tab == 2 && crate::item_page_ui::item_has_recipe(item) {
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
        card = card.child(actions);
        // Reserve one exact-height row in every applicable item card. Loading,
        // missing and resolved states share the same bounds; other controls
        // and item content do not move after a Market lookup.
        if full && inventory_record {
            use crate::i18n::choose;
            use nexus_domain::live::ListingScope;
            let row = div()
                .w_full()
                .h(px(crate::design_ui::CONTROL_HEIGHT))
                .flex_shrink_0()
                .flex()
                .items_center()
                .overflow_hidden();
            let row =
                if let Some(listing) = self.core.market_link.clone() {
                    let scope = match listing.listing_scope(&item.id) {
                        ListingScope::Set => {
                            choose("Market — комплект деталей", "Market — component set")
                        }
                        ListingScope::Exact => {
                            choose("Market — предложение предмета", "Market — item listing")
                        }
                        ListingScope::Linked => {
                            choose("Market — связанное предложение", "Market — related listing")
                        }
                    };
                    let label = format!("{}: {}", scope, choose(listing.name(), listing.english()));
                    row.child(
                        crate::library_ui::library_control(theme, false)
                            .id("item-market")
                            .h(px(crate::design_ui::CONTROL_HEIGHT))
                            .w_full()
                            .min_w_0()
                            .overflow_hidden()
                            .aria_label(label.clone())
                            .child(div().flex_1().min_w_0().line_clamp(1).child(label))
                            .child(crate::shell_ui::lucide_icon(
                                "arrow-up-right",
                                theme.muted,
                                14.,
                            ))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.market_open(listing.clone(), cx)
                            })),
                    )
                } else {
                    let text = if self.core.market_link_failed {
                        choose(
                            "Не удалось проверить предложение Market",
                            "Could not check Market listing",
                        )
                    } else if self.live.manifest_time.is_none() {
                        choose(
                            "Каталог Market ещё не загружен",
                            "Market catalog not loaded",
                        )
                    } else if !self.core.market_link_checked {
                        choose("Проверяем предложение Market…", "Checking Market listing…")
                    } else {
                        choose(
                            "Подтверждённое сопоставление Market не найдено",
                            "No confirmed Market match",
                        )
                    };
                    row.child(
                        div()
                            .text_xs()
                            .line_clamp(1)
                            .text_color(rgb(theme.muted))
                            .child(text),
                    )
                };
            card = card.child(row);
        }
        if full && tab == 1 {
            card = card.child(self.acquisition_panel(item, true, cx));
        }
        if !full || tab == 0 {
            if let Some(vault) = self.prime_vault_item_panel(item, cx) {
                card = card.child(vault);
            }
            card = card.child(self.item_overview(item, self.compact || !full));
            if full {
                card = card
                    .child(self.item_combat_details(item))
                    .child(self.item_rank_details(item));
                if item.category == "Relics" {
                    card = card.child(self.item_relic_details(item, cx));
                }
                card = card.child(self.item_related_parents(item, cx));
            }
        }
        if full && tab == 3 {
            card = card.child(self.item_community_builds(item, cx));
        }
        if full && tab == 2 {
            card = card.child(
                div()
                    .text_lg()
                    .line_height(gpui::px(24.))
                    .child(tr("Изготовление")),
            );
            let mut craft = div().flex().flex_wrap().gap_3().text_sm();
            if let Some(price) = item.data["buildPrice"].as_u64() {
                craft = craft.child(format!(
                    "{}: {price}",
                    crate::i18n::choose("Кредиты", "Credits")
                ));
            }
            if let Some(seconds) = item.data["buildTime"].as_u64() {
                craft = craft.child(format!(
                    "{}: {}",
                    crate::i18n::choose("Время", "Duration"),
                    crate::i18n::duration_seconds(seconds)
                ));
            }
            if let Some(quantity) = item.data["buildQuantity"].as_u64() {
                craft = craft.child(format!(
                    "{}: {quantity}",
                    crate::i18n::choose("Количество", "Output")
                ));
            }
            card = card.child(craft);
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
                        let fallback = if crate::i18n::is_english() {
                            None
                        } else {
                            component["_nameRu"]
                                .as_str()
                                .filter(|name| !name.is_empty())
                        }
                        .or_else(|| component["name"].as_str())
                        .unwrap_or_else(|| id.rsplit('/').next().unwrap_or("Component"));
                        let label = crate::item_page_ui::recipe_component_label(&id, fallback);
                        if component["_catalogPresent"] == true
                            || crate::i18n::item_labels(&id).is_some()
                        {
                            card = card.child(
                                button(theme, false)
                                    .id(gpui::SharedString::from(format!("component:{id}:{index}")))
                                    .text_xs()
                                    .child(tr(format!(
                                        "{} × {} →",
                                        label,
                                        component["itemCount"]
                                            .as_u64()
                                            .map(|n| n.to_string())
                                            .unwrap_or_else(|| crate::i18n::choose(
                                                "не указано",
                                                "not stated"
                                            )
                                            .into())
                                    )))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if this.core.full_page {
                                            this.open_full_item(id.clone(), cx)
                                        } else {
                                            this.select_item(id.clone(), cx)
                                        }
                                    })),
                            );
                        } else {
                            card = card.child(div().text_sm().child(format!(
                                    "{} × {} · {}",
                                    label,
                                    component["itemCount"]
                                        .as_u64()
                                        .map(|n| n.to_string())
                                        .unwrap_or_else(|| crate::i18n::choose(
                                            "не указано",
                                            "not stated"
                                        )
                                        .into()),
                                    crate::i18n::choose(
                                        "Карточка отсутствует в локальном каталоге",
                                        "Not in local catalogue"
                                    )
                                )));
                        }
                    } else {
                        card = card.child(div().text_xs().text_color(rgb(theme.muted)).child(
                            crate::i18n::choose(
                                "Компонент без идентификатора источника",
                                "Component without a source ID",
                            ),
                        ));
                    }
                }
            } else {
                card = card.child(tr("Рецепт изготовления в каталоге отсутствует."));
            }
        }
        // The source is not a blank tab. Keep provenance and technical detail
        // together with the overview, with the potentially large JSON collapsed.
        if full && tab == 0 {
            let time = self.core.stats.last_sync.map(crate::i18n::local_datetime);
            card = card.child(
                div().flex().flex_col().gap_2().pt_2()
                    .child(div().text_lg().child(crate::i18n::choose("Данные каталога", "Catalogue data")))
                    .child(div().text_xs().text_color(rgb(theme.muted)).child(
                        time.map(|time| format!("WFCD / warframe-items · {} {time}", crate::i18n::choose("снимок", "snapshot")))
                            .unwrap_or_else(|| crate::i18n::choose("WFCD / warframe-items · дата снимка неизвестна", "WFCD / warframe-items · snapshot date unknown").into())
                    ))
                    .child(div().text_xs().text_color(rgb(theme.muted)).child(crate::i18n::choose(
                        "Отсутствующее свойство не означает нулевое значение. Источники получения проверяются отдельно.",
                        "An absent field is not a zero value. Acquisition sources are checked separately.",
                    )))
            );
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
                let mut raw = item.data.clone();
                if let Some(fields) = raw.as_object_mut() {
                    fields.retain(|key, _| {
                        !key.starts_with("_acquisition")
                            && key != "_displayParents"
                            && key != "_catalogComponentSources"
                            && key != "_abilityEquipmentParents"
                    });
                }
                let json = serde_json::to_string_pretty(&raw).unwrap_or_default();
                let preview: String = json.chars().take(20_000).collect();
                let truncated = preview.len() < json.len();
                card = card.child(
                    button(theme, false)
                        .id("copy-source-json")
                        .text_sm()
                        .child(crate::i18n::choose(
                            "Скопировать полный JSON",
                            "Copy complete JSON",
                        ))
                        .on_click(move |_, _, cx| {
                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(json.clone()))
                        }),
                );
                if truncated {
                    card=card.child(div().text_xs().text_color(rgb(theme.muted)).child(crate::i18n::choose(
                        "Большая запись: показаны первые 20 000 символов. Полные данные доступны через копирование.",
                        "Large record: showing the first 20,000 characters. Copy to access the complete data.",
                    )));
                }
                card = card.child(
                    div()
                        .min_w_0()
                        .font_family("Consolas")
                        .text_xs()
                        .child(preview),
                );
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

#[cfg(test)]
mod catalogue_state_tests {
    use super::*;

    #[test]
    fn cached_library_results_stay_visible_after_an_error() {
        assert_eq!(
            catalogue_view_state(false, 48, true),
            CatalogueViewState::Items
        );
        assert_eq!(
            catalogue_view_state(false, 0, true),
            CatalogueViewState::Error
        );
        assert_eq!(
            catalogue_view_state(false, 0, false),
            CatalogueViewState::Empty
        );
        assert_eq!(
            catalogue_view_state(true, 48, true),
            CatalogueViewState::Pending
        );
    }
}
