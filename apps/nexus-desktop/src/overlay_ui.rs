//! Optional, read-only companion window. A native hotkey opens it only for the
//! foreground Warframe window; settings preview is explicit and independent.
use crate::{
    Nexus,
    design_ui::{accessible_button, accessible_tab, button, panel},
    i18n::{child as tr, choose},
    search_input::{Changed, TextInput},
};
use gpui::{
    Bounds, Context, Div, Entity, Subscription, TitlebarOptions, WeakEntity, Window,
    WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind, WindowOptions, div,
    prelude::*, px, rgb, rgba, size,
};
use nexus_domain::{
    Refinement, farm,
    live::{MarketItem, Order},
    relic::{family_name, rewards},
};
use nexus_glass::{THEMES, Theme};
use serde::{Deserialize, Serialize};

#[path = "overlay_native.rs"]
mod native;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum OverlayKey {
    #[default]
    F7,
    F8,
}
impl OverlayKey {
    fn label(self) -> &'static str {
        match self {
            Self::F7 => "Ctrl+Alt+F7",
            Self::F8 => "Ctrl+Alt+F8",
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct OverlayPreferences {
    pub enabled: bool,
    pub hotkey: OverlayKey,
    pub modules: [bool; 5],
    pub left: bool,
}
impl Default for OverlayPreferences {
    fn default() -> Self {
        Self {
            enabled: false,
            hotkey: OverlayKey::F7,
            modules: [true; 5],
            left: false,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Module {
    World,
    Relics,
    Farm,
    Market,
    Foundry,
}
impl Module {
    const ALL: [Self; 5] = [
        Self::World,
        Self::Relics,
        Self::Farm,
        Self::Market,
        Self::Foundry,
    ];
    fn index(self) -> usize {
        self as usize
    }
    fn label(self) -> &'static str {
        match self {
            Self::World => choose("Таймеры", "Timers"),
            Self::Relics => choose("Реликвии", "Relics"),
            Self::Farm => choose("Фарм", "Farm"),
            Self::Market => "Market",
            Self::Foundry => choose("Кузница", "Foundry"),
        }
    }
}
#[derive(Default)]
pub(crate) struct OverlayState {
    pub prefs: OverlayPreferences,
    service: Option<native::Service>,
    ready: bool,
    error: Option<String>,
    popup: Option<WindowHandle<OverlayPopup>>,
    opening: bool,
    generation: u64,
    game: Option<usize>,
    pub main_hwnd: Option<usize>,
    last_tick: i64,
}
impl OverlayState {
    pub(crate) fn new(prefs: OverlayPreferences) -> Self {
        Self {
            prefs,
            ..Default::default()
        }
    }
}

struct OverlayPopup {
    owner: WeakEntity<Nexus>,
    module: Module,
    relic_input: Entity<TextInput>,
    market_input: Entity<TextInput>,
    _subs: Vec<Subscription>,
    show_relic_results: bool,
    show_market_results: bool,
    topmost: bool,
}
#[derive(Default)]
struct Model {
    rows: Vec<(String, String)>,
    note: String,
    relic_results: Vec<(String, String)>,
    market_results: Vec<MarketItem>,
    qualities: Vec<Refinement>,
    quality: Option<Refinement>,
    selected: String,
    market_detail: bool,
}
fn localized_market(item: &MarketItem) -> String {
    if crate::i18n::is_english() {
        item.english().into()
    } else {
        item.name().into()
    }
}
fn best_sells(rows: &[Order]) -> Vec<&Order> {
    let mut list = rows
        .iter()
        .filter(|o| {
            o.visible
                && o.side == "sell"
                && o.quantity > 0
                && matches!(o.user.status.as_str(), "online" | "ingame")
        })
        .collect::<Vec<_>>();
    list.sort_by_key(|o| o.platinum);
    list.truncate(5);
    list
}
fn order_detail(o: &Order) -> String {
    let mut p = format!("{} {} · ×{}", o.platinum, choose("пл.", "p"), o.quantity);
    if let Some(r) = o.rank {
        p.push_str(&format!(" · {} {r}", choose("ранг", "rank")));
    }
    if let Some(s) = &o.subtype {
        p.push_str(&format!(" · {s}"));
    }
    if let Some(n) = o.charges {
        p.push_str(&format!(" · {} {n}", choose("заряды", "charges")));
    }
    if let Some(n) = o.amber_stars {
        p.push_str(&format!(" · {} {n}", choose("янтарные", "amber")));
    }
    if let Some(n) = o.cyan_stars {
        p.push_str(&format!(" · {} {n}", choose("голубые", "cyan")));
    }
    if let Some(n) = o.per_trade {
        p.push_str(&format!(" · {} {n}", choose("за сделку", "per trade")));
    }
    p
}
impl Nexus {
    pub(crate) fn overlay_attach_main_window(&mut self, window: &Window) {
        self.overlay.main_hwnd = native::hwnd(window);
    }
    fn overlay_model(&self, module: Module) -> Model {
        let mut m = Model::default();
        let now = nexus_data_sync::live::now();
        match module {
            Module::World => {
                (m.note, m.rows) = self.overlay_world_lines(now);
            }
            Module::Foundry => {
                m.note = self.foundry.ocr.overlay_shortcut();
                if let Some(view) = &self.profile.view
                    && let Some(jobs) = &view.profile.foundry
                {
                    m.rows = jobs
                        .iter()
                        .filter(|j| j.state == "running")
                        .take(8)
                        .map(|j| {
                            (
                                format!("{} ×{}", j.name, j.output),
                                if j.ready(now) {
                                    choose("Готово · проверь в игре", "Ready · check in game")
                                        .into()
                                } else {
                                    j.ends_at
                                        .map(crate::live_ui::countdown)
                                        .unwrap_or_else(|| "—".into())
                                },
                            )
                        })
                        .collect();
                }
            }
            Module::Farm => {
                if let Some(view) = &self.profile.view {
                    for g in view.plan.goals.iter().take(3) {
                        let remaining = g
                            .needs
                            .iter()
                            .filter(|n| n.leaf && n.missing > 0)
                            .map(|n| n.id.as_str())
                            .collect::<std::collections::BTreeSet<_>>()
                            .len();
                        m.rows.push((
                            crate::planner_ui::planner_item_label(view, &g.goal.item_id),
                            format!(
                                "{} {}",
                                choose("Недостающих позиций:", "Missing types:"),
                                remaining
                            ),
                        ));
                    }
                    for (id, qty) in view
                        .plan
                        .missing
                        .iter()
                        .filter(|(id, q)| {
                            id.as_str() != nexus_database::profile::CREDITS && **q > 0
                        })
                        .take(4)
                    {
                        m.rows.push((
                            crate::planner_ui::planner_item_label(view, id),
                            format!("{} ×{qty}", choose("Нужно", "Need")),
                        ));
                    }
                    if self.farm.steel_path {
                        m.note = choose(
                            "Стальной путь: отдельной подтверждённой таблицы фарма пока нет.",
                            "Steel Path: no separately verified route table.",
                        )
                        .into();
                    } else {
                        let missing: std::collections::BTreeMap<_, _> = view
                            .plan
                            .missing
                            .iter()
                            .filter(|(id, q)| {
                                id.as_str() != nexus_database::profile::CREDITS && **q > 0
                            })
                            .map(|(id, q)| (id.clone(), *q))
                            .collect();
                        let routes = farm::suggest(&view.farm, &missing, &self.farm.constraints);
                        if let Some(route) = routes.routes.first() {
                            m.note = format!(
                                "{} {}/{} · {}",
                                choose("Покрытие типов:", "Types covered:"),
                                route.covered.len(),
                                missing.len(),
                                choose("не гарантия добычи", "not guaranteed loot")
                            );
                            for stop in route.stops.iter().take(3) {
                                m.rows.push((
                                    stop.node
                                        .as_ref()
                                        .map(|n| {
                                            format!(
                                                "{} · {}",
                                                crate::live_ui::world_ru_planet(&stop.area)
                                                    .filter(|_| !crate::i18n::is_english())
                                                    .unwrap_or(&stop.area),
                                                n.node
                                            )
                                        })
                                        .unwrap_or_else(|| stop.area.clone()),
                                    match stop.access(&self.farm.constraints) {
                                        farm::Access::Open => choose("Доступно", "Open"),
                                        farm::Access::Locked => choose("Закрыто", "Locked"),
                                        farm::Access::Unknown => choose("Не отмечено", "Unknown"),
                                    }
                                    .into(),
                                ));
                            }
                        } else {
                            m.note = choose(
                                "Настрой доступность и маршрут в Планировщике.",
                                "Set access and routes in Planner.",
                            )
                            .into();
                        }
                    }
                } else {
                    m.note = choose("Профиль ещё загружается.", "Profile is loading.").into();
                }
            }
            Module::Relics => {
                let slot = &self.live.relic_slots[self.live.active_slot];
                m.note = choose(
                    "Шансы по выбранному улучшению; цены из Market, если получены.",
                    "Odds for chosen refinement; Market prices when available.",
                )
                .into();
                if self.live.relic_loading || slot.loading {
                    m.note = choose("Загрузка…", "Loading…").into();
                }
                if let Some(e) = &self.live.relic_error {
                    m.note = e.clone();
                }
                let mut families = std::collections::BTreeSet::new();
                m.relic_results = self
                    .live
                    .relic_items
                    .iter()
                    .filter_map(|i| {
                        let family = family_name(&i.name)?;
                        if !families.insert(family.to_owned()) {
                            return None;
                        }
                        Some((
                            i.id.clone(),
                            if crate::i18n::is_english() || i.name_ru.is_empty() {
                                family.into()
                            } else {
                                i.name_ru.clone()
                            },
                        ))
                    })
                    .take(6)
                    .collect();
                m.qualities = Refinement::ALL
                    .into_iter()
                    .filter(|q| slot.family.iter().any(|r| r.name.ends_with(q.label())))
                    .collect();
                m.quality = Some(slot.quality);
                if let Some(item) = slot.item() {
                    m.selected = if crate::i18n::is_english() || item.name_ru.is_empty() {
                        item.name.clone()
                    } else {
                        format!("{} · {}", item.name_ru, slot.quality.label())
                    };
                    if let Ok(rows) = rewards(item) {
                        m.rows = rows
                            .into_iter()
                            .map(|r| {
                                let quote = self.live.reward_quotes.get(&r.id);
                                let price = quote
                                    .and_then(|q| q.platinum)
                                    .map(|v| format!("{v:.1} {}", choose("пл.", "p")))
                                    .unwrap_or_else(|| "—".into());
                                let ducats = quote
                                    .and_then(|q| q.ducats)
                                    .map(|v| format!("{v:.0} {}", choose("дук.", "ducats")))
                                    .unwrap_or_else(|| "—".into());
                                let age = quote
                                    .and_then(|q| q.fetched_at)
                                    .map(|at| {
                                        format!(
                                            " · {}",
                                            crate::i18n::text(&crate::live_ui::age(at))
                                        )
                                    })
                                    .unwrap_or_default();
                                (
                                    r.display_name(crate::i18n::is_english()),
                                    format!("{:.2}% · {price} · {ducats}{age}", r.chance * 100.),
                                )
                            })
                            .collect();
                    }
                }
            }
            Module::Market => {
                m.note=choose("Сравнивай одинаковый ранг и вариант. Только видимые продавцы онлайн; цены не гарантируют сделку.","Compare matching rank and variant. Visible online sellers only; prices do not guarantee a trade.").into();
                m.market_results = self.live.market_items.iter().take(6).cloned().collect();
                if let Some(e) = &self.live.market_search_error {
                    m.note = e.clone();
                }
                if let Some(e) = &self.live.orders_error {
                    m.note = e.clone();
                }
                if self.live.orders_loading {
                    m.note = choose("Запрашиваю предложения…", "Loading offers…").into();
                }
                if let Some(item) = &self.live.market_item {
                    m.selected = localized_market(item);
                    m.market_detail = true;
                }
                if let Some(s) = &self.live.orders {
                    m.note = format!(
                        "{} · {} · {}",
                        m.note,
                        crate::i18n::text(&crate::live_ui::age(s.fetched_at)),
                        if self.live.orders_cached || s.stale(now, 300) {
                            choose("Сохранённые данные", "Saved data")
                        } else {
                            choose("Последний снимок", "Latest snapshot")
                        }
                    );
                    m.rows = best_sells(&s.data)
                        .into_iter()
                        .map(|o| (o.user.ingame_name.clone(), order_detail(o)))
                        .collect();
                }
            }
        }
        m
    }
    pub(crate) fn overlay_apply(&mut self, cx: &mut Context<Self>) {
        self.overlay.service = None;
        self.overlay.ready = false;
        self.overlay.error = None;
        if self.overlay.prefs.enabled {
            match native::Service::start(self.overlay.prefs.hotkey) {
                Ok(service) => self.overlay.service = Some(service),
                Err(e) => self.overlay.error = Some(e),
            }
        } else {
            self.overlay_close(cx);
        }
        cx.notify();
    }
    fn overlay_close(&mut self, cx: &mut Context<Self>) {
        self.overlay.generation = self.overlay.generation.wrapping_add(1);
        self.overlay.opening = false;
        self.overlay.game = None;
        if let Some(h) = self.overlay.popup.take() {
            let _ = h.update(cx, |_, window, _| window.remove_window());
        }
        cx.notify();
    }
    pub(crate) fn overlay_tick(&mut self, cx: &mut Context<Self>) {
        if self.overlay.service.is_none() && self.overlay.popup.is_none() && !self.overlay.opening {
            return;
        }
        let events: Vec<_> = self
            .overlay
            .service
            .as_ref()
            .map(|s| s.events.try_iter().collect())
            .unwrap_or_default();
        for event in events {
            match event {
                native::Event::Ready => {
                    self.overlay.ready = true;
                    cx.notify();
                }
                native::Event::Failed(e) => {
                    self.overlay.error = Some(format!(
                        "{}: {e}",
                        choose("Горячая клавиша недоступна", "Hotkey unavailable")
                    ));
                    self.overlay.ready = false;
                    self.overlay.service = None;
                    cx.notify();
                }
                native::Event::Pressed(game) => {
                    if self.overlay.popup.is_some() || self.overlay.opening {
                        self.overlay_close(cx);
                    } else if let Some(game) = game {
                        self.overlay_open(Some(game), cx);
                    }
                }
            }
        }
        let now = nexus_data_sync::live::now();
        if now == self.overlay.last_tick {
            return;
        }
        self.overlay.last_tick = now;
        if let Some(game) = self.overlay.game
            && !native::foreground_allowed(game)
        {
            self.overlay_close(cx);
            return;
        }
        if let Some(h) = self.overlay.popup
            && h.update(cx, |_, _, cx| cx.notify()).is_err()
        {
            self.overlay.popup = None;
            self.overlay.game = None;
        }
    }
    fn overlay_open(&mut self, game: Option<usize>, cx: &mut Context<Self>) {
        if self.overlay.opening || self.overlay.popup.is_some() {
            return;
        }
        if game.is_some() && !self.overlay.prefs.enabled {
            return;
        }
        let Some(display) = cx.primary_display() else {
            self.overlay.error = Some(choose("Дисплей недоступен", "Display unavailable").into());
            return;
        };
        let work = display.visible_bounds();
        let wanted = size(
            px(430.).min(work.size.width - px(24.)),
            px(640.).min(work.size.height - px(32.)),
        );
        let origin = gpui::point(
            if self.overlay.prefs.left {
                work.origin.x + px(12.)
            } else {
                work.origin.x + work.size.width - wanted.width - px(12.)
            },
            work.origin.y + px(16.),
        );
        self.overlay.opening = true;
        self.overlay.game = game;
        self.overlay.generation = self.overlay.generation.wrapping_add(1);
        let generation = self.overlay.generation;
        let owner = cx.weak_entity();
        let window_owner = owner.clone();
        let theme = THEMES[self.theme];
        let perf = crate::settings_ui::opaque_window(self.performance);
        let initial = Module::ALL
            .into_iter()
            .find(|module| self.overlay.prefs.modules[module.index()])
            .unwrap_or(Module::World);
        let rquery = self.live.relic_query.clone();
        let mquery = self.live.market_query.clone();
        let opening = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds {
                    origin,
                    size: wanted,
                })),
                display_id: Some(display.id()),
                titlebar: Some(TitlebarOptions {
                    title: Some("Nexus Overlay".into()),
                    appears_transparent: true,
                    ..Default::default()
                }),
                kind: WindowKind::Normal,
                focus: true,
                show: true,
                is_movable: true,
                is_resizable: true,
                is_minimizable: false,
                window_min_size: Some(size(px(330.), px(320.))),
                window_background: if perf {
                    WindowBackgroundAppearance::Opaque
                } else {
                    WindowBackgroundAppearance::Blurred
                },
                ..Default::default()
            },
            move |window, cx| {
                let topmost = native::topmost(window);
                cx.new(|cx| {
                    let relic_input = cx.new(|cx| {
                        let mut i = TextInput::new(cx);
                        i.theme = theme;
                        i.clearable = true;
                        i.placeholder = choose("Поиск реликвии", "Relic search").into();
                        i.set_text(rquery, cx);
                        i
                    });
                    let market_input = cx.new(|cx| {
                        let mut i = TextInput::new(cx);
                        i.theme = theme;
                        i.clearable = true;
                        i.placeholder =
                            choose("Поиск предмета · RU / EN", "Item search · RU / EN").into();
                        i.set_text(mquery, cx);
                        i
                    });
                    let relic_sub = cx.subscribe(
                        &relic_input,
                        |this: &mut OverlayPopup, _, event: &Changed, cx| {
                            this.show_relic_results = true;
                            let q = event.0.clone();
                            let _ = this.owner.update(cx, |owner, cx| {
                                owner.live.relic_items.clear();
                                owner.set_relic_query(q, cx)
                            });
                            cx.notify();
                        },
                    );
                    let market_sub = cx.subscribe(
                        &market_input,
                        |this: &mut OverlayPopup, _, event: &Changed, cx| {
                            this.show_market_results = true;
                            let q = event.0.clone();
                            let _ = this.owner.update(cx, |owner, cx| {
                                owner
                                    .market_input
                                    .update(cx, |i, cx| i.set_text(q.clone(), cx));
                                owner.market_query_changed(q, cx);
                            });
                            cx.notify();
                        },
                    );
                    OverlayPopup {
                        owner: window_owner,
                        module: initial,
                        relic_input,
                        market_input,
                        _subs: vec![relic_sub, market_sub],
                        show_relic_results: true,
                        show_market_results: true,
                        topmost,
                    }
                })
            },
        );
        cx.spawn(async move |this, cx| {
            let handle = opening.await.ok();
            let ready = handle
                .as_ref()
                .is_some_and(|h| h.update(cx, |view, _, _| view.topmost).unwrap_or(false));
            let accepted = this
                .update(cx, |owner, cx| {
                    if owner.overlay.generation != generation {
                        return false;
                    }
                    owner.overlay.opening = false;
                    if ready {
                        owner.overlay.popup = handle;
                        owner.overlay.error = None;
                    } else {
                        owner.overlay.game = None;
                        owner.overlay.error = Some(
                            choose(
                                "Не удалось создать окно поверх игры",
                                "Could not create topmost window",
                            )
                            .into(),
                        );
                    }
                    cx.notify();
                    ready
                })
                .unwrap_or(false);
            if !accepted && let Some(h) = handle {
                let _ = h.update(cx, |_, window, _| window.remove_window());
            }
        })
        .detach();
    }
    pub(crate) fn overlay_settings(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let mut root=panel(t).gap_2().child(div().text_lg().child(choose("Игровой оверлей","Game overlay")))
            .child(div().text_sm().text_color(rgb(t.muted)).child(choose("По умолчанию выключен. Окно Nexus поверх игры, без внедрения, постоянного захвата экрана или управления игрой. Для оконного и безрамочного режима.","Off by default. Nexus window over the game; no injection, continuous capture or game input. For windowed and borderless modes.")))
            .child(div().flex().flex_wrap().gap_2().child(accessible_button(t,self.overlay.prefs.enabled,"overlay-toggle",choose("Игровой оверлей","Game overlay")).child(if self.overlay.prefs.enabled{choose("Оверлей включён","Overlay enabled")}else{choose("Включить оверлей","Enable overlay")}).on_click(cx.listener(|this,_,_,cx|{this.overlay.prefs.enabled = !this.overlay.prefs.enabled;this.save_preferences();this.overlay_apply(cx);})))
                .child(accessible_button(t,false,"overlay-preview",choose("Предпросмотр","Preview")).child(choose("Предпросмотр","Preview")).on_click(cx.listener(|this,_,_,cx|this.overlay_open(None,cx)))));
        if let Some(e) = &self.overlay.error {
            root = root.child(div().text_xs().text_color(rgb(t.accent)).child(e.clone()));
        }
        if self.overlay.prefs.enabled {
            root = root.child(div().text_xs().text_color(rgb(t.muted)).child(
                if self.overlay.ready {
                    choose("Горячая клавиша зарегистрирована", "Hotkey registered")
                } else {
                    choose(
                        "Горячая клавиша ожидает регистрации",
                        "Hotkey registration pending",
                    )
                },
            ));
        }
        let mut keys = div()
            .flex()
            .flex_wrap()
            .gap_2()
            .items_center()
            .child(div().text_sm().child(choose("Горячая клавиша", "Hotkey")));
        for (i, key) in [OverlayKey::F7, OverlayKey::F8].into_iter().enumerate() {
            keys = keys.child(
                accessible_button(
                    t,
                    self.overlay.prefs.hotkey == key,
                    ("overlay-key", i),
                    key.label(),
                )
                .child(key.label())
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.overlay.prefs.hotkey != key {
                        this.overlay.prefs.hotkey = key;
                        this.save_preferences();
                        this.overlay_apply(cx);
                    }
                })),
            );
        }
        root = root.child(keys).child(
            div()
                .text_sm()
                .child(choose("Показывать модули", "Show modules")),
        );
        let mut modules = div().flex().flex_wrap().gap_2();
        for module in Module::ALL {
            let i = module.index();
            let enabled = self.overlay.prefs.modules[i];
            modules = modules.child(
                accessible_button(t, enabled, ("overlay-module", i), module.label())
                    .child(format!(
                        "{} {}",
                        if enabled { "✓" } else { "○" },
                        module.label()
                    ))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.overlay.prefs.modules[i] = !this.overlay.prefs.modules[i];
                        this.save_preferences();
                        cx.notify();
                    })),
            );
        }
        root.child(modules).child(div().flex().flex_wrap().gap_2().items_center().child(div().text_sm().child(choose("Положение при открытии","Startup position"))).child(accessible_button(t,self.overlay.prefs.left,"overlay-left",choose("Слева","Left")).child(choose("Слева","Left")).on_click(cx.listener(|this,_,_,cx|{this.overlay.prefs.left=true;this.save_preferences();cx.notify();}))).child(accessible_button(t,!self.overlay.prefs.left,"overlay-right",choose("Справа","Right")).child(choose("Справа","Right")).on_click(cx.listener(|this,_,_,cx|{this.overlay.prefs.left=false;this.save_preferences();cx.notify();})))).child(div().text_xs().text_color(rgb(t.muted)).child(choose("Размер окна можно изменить. Горячая клавиша открывает оверлей только в Warframe. Поиск использует общие данные Nexus. При переключении в другое приложение игровое окно закрывается.","Resize the window as needed. Hotkey opens only in Warframe. Search uses shared Nexus data. Leaving the game closes the in-game overlay.")))
    }
}
impl OverlayPopup {
    fn search_tab(&self, t: Theme) -> Div {
        div()
            .rounded(px(8.))
            .border_1()
            .border_color(rgba(t.border))
            .child(tr(if self.module == Module::Relics {
                self.relic_input.clone()
            } else {
                self.market_input.clone()
            }))
    }
}
impl gpui::Render for OverlayPopup {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl gpui::IntoElement {
        let Some(owner) = self.owner.upgrade() else {
            return div().size_full();
        };
        let prefs = owner.read(cx).overlay.prefs.clone();
        let theme = THEMES[owner.read(cx).theme];
        let font = owner.read(cx).preview_font_family();
        let performance = crate::settings_ui::opaque_window(owner.read(cx).performance);
        if self.relic_input.read(cx).theme.name != theme.name {
            self.relic_input.update(cx, |i, cx| {
                i.theme = theme;
                cx.notify();
            });
            self.market_input.update(cx, |i, cx| {
                i.theme = theme;
                cx.notify();
            });
        }
        if !prefs.modules[self.module.index()]
            && let Some(module) = Module::ALL.into_iter().find(|m| prefs.modules[m.index()])
        {
            self.module = module;
        }
        let model = owner.read(cx).overlay_model(self.module);
        let t = theme;
        let mut tabs = div()
            .id("overlay-tablist")
            .role(gpui::Role::TabList)
            .flex()
            .flex_wrap()
            .gap_1();
        for m in Module::ALL.into_iter().filter(|m| prefs.modules[m.index()]) {
            tabs = tabs.child(
                accessible_tab(t, self.module == m, ("overlay-tab", m.index()), m.label())
                    .text_xs()
                    .child(m.label())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.module = m;
                        cx.notify();
                    })),
            );
        }
        let mut content = div()
            .id("overlay-content")
            .min_h_0()
            .flex_1()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_2();
        if !prefs.modules.iter().any(|b| *b) {
            content = content.child(div().text_sm().text_color(rgb(t.muted)).child(choose(
                "Все модули отключены. Выбери нужные в настройках.",
                "All modules are disabled. Pick modules in Settings.",
            )));
        } else {
            content = content.child(div().text_xs().text_color(rgb(t.muted)).child(model.note));
            if matches!(self.module, Module::Relics | Module::Market) {
                content = content.child(self.search_tab(t));
                let relic = self.module == Module::Relics;
                let showing = if relic {
                    self.show_relic_results
                } else {
                    self.show_market_results
                };
                let count = if relic {
                    model.relic_results.len()
                } else {
                    model.market_results.len()
                };
                if count > 0 {
                    content = content.child(
                        button(t, false)
                            .id("overlay-search-results")
                            .text_xs()
                            .child(format!(
                                "{} · {count}",
                                if showing {
                                    choose("Скрыть результаты", "Hide results")
                                } else {
                                    choose("Результаты поиска", "Search results")
                                }
                            ))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if relic {
                                    this.show_relic_results = !this.show_relic_results;
                                } else {
                                    this.show_market_results = !this.show_market_results;
                                }
                                cx.notify();
                            })),
                    );
                }
            }
            if self.module == Module::Relics && self.show_relic_results {
                for (i, (id, name)) in model.relic_results.into_iter().enumerate() {
                    let owner = self.owner.clone();
                    content = content.child(
                        button(t, false)
                            .id(("overlay-relic-result", i))
                            .text_xs()
                            .child(name)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.show_relic_results = false;
                                let _ = owner.update(cx, |n, cx| n.open_relic(id.clone(), cx));
                                cx.notify();
                            })),
                    );
                }
            }
            if self.module == Module::Market && self.show_market_results {
                for (i, item) in model.market_results.into_iter().enumerate() {
                    let owner = self.owner.clone();
                    content = content.child(
                        button(t, false)
                            .id(("overlay-market-result", i))
                            .text_xs()
                            .child(localized_market(&item))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.show_market_results = false;
                                let _ = owner.update(cx, |n, cx| {
                                    n.market_select(item.clone(), cx);
                                });
                                cx.notify();
                            })),
                    );
                }
            }
            if !model.selected.is_empty() {
                content = content.child(
                    div()
                        .text_sm()
                        .text_color(rgb(t.accent))
                        .child(model.selected),
                );
            }
            if !model.qualities.is_empty() {
                let mut row = div().flex().flex_wrap().gap_1();
                for (i, q) in model.qualities.into_iter().enumerate() {
                    let owner = self.owner.clone();
                    row = row.child(
                        button(t, model.quality == Some(q))
                            .id(("overlay-relic-quality", i))
                            .text_xs()
                            .child(q.label())
                            .on_click(move |_, _, cx| {
                                let _ = owner.update(cx, |n, cx| {
                                    n.live.relic_slots[n.live.active_slot].quality = q;
                                    n.refresh_reward_prices(false, cx);
                                });
                            }),
                    );
                }
                content = content.child(row);
            }
            if model.market_detail {
                let owner = self.owner.clone();
                content = content.child(
                    button(t, false)
                        .id("overlay-refresh-market")
                        .text_xs()
                        .child(choose("Обновить предложения", "Refresh offers"))
                        .on_click(move |_, _, cx| {
                            let _ = owner.update(cx, |n, cx| n.refresh_orders(true, cx));
                        }),
                );
            }
            if model.rows.is_empty() {
                content = content.child(
                    div()
                        .text_xs()
                        .text_color(rgb(t.muted))
                        .child(choose("Нет данных для отображения", "No data to display")),
                );
            }
            for (name, value) in model.rows {
                content = content.child(
                    div()
                        .py_2()
                        .px_1()
                        .border_b_1()
                        .border_color(rgba(t.border))
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(div().text_sm().child(name))
                        .child(div().text_xs().text_color(rgb(t.accent)).child(value)),
                );
            }
        }
        let owner = self.owner.clone();
        let module = self.module;
        div()
            .size_full()
            .font_family(font)
            .text_color(rgb(t.foreground))
            .bg(rgba(
                (t.background << 8)
                    | if performance {
                        0xff
                    } else {
                        u32::from(t.backdrop_alpha)
                    },
            ))
            .child(
                div()
                    .size_full()
                    .p_3()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .rounded(px(12.))
                    .bg(rgba(t.surface))
                    .border_1()
                    .border_color(rgba(t.border))
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(gpui::img(crate::app_icon::render(t)).size(px(22.)))
                                    .child(div().text_sm().child("Nexus · Overlay")),
                            )
                            .child(
                                button(t, false)
                                    .id("overlay-close")
                                    .text_xs()
                                    .child("×")
                                    .on_click(|_, window, _| window.remove_window()),
                            ),
                    )
                    .child(tabs)
                    .child(content)
                    .child(
                        button(t, false)
                            .id("overlay-open-nexus")
                            .text_xs()
                            .child(choose("Открыть раздел Nexus →", "Open Nexus section →"))
                            .on_click(move |_, window, cx| {
                                let _ = owner.update(cx, |n, cx| {
                                    let target = match module {
                                        Module::World => 3,
                                        Module::Relics => 2,
                                        Module::Farm => 6,
                                        Module::Market => 4,
                                        Module::Foundry => crate::FOUNDRY_SECTION,
                                    };
                                    n.navigate(target, cx);
                                    if let Some(h) = n.overlay.main_hwnd {
                                        native::restore_main(h);
                                    }
                                });
                                window.remove_window();
                            }),
                    ),
            )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn market_preview_excludes_hidden_offline_and_buy_rows() {
        let order = |side: &str, status: &str, price: u64, visible: bool| {
            serde_json::from_value::<Order>(serde_json::json!({"id":format!("{side}-{status}-{price}"),"type":side,"platinum":price,"quantity":1,"visible":visible,"user":{"ingameName":"Test","status":status,"platform":"pc"}})).unwrap()
        };
        let rows = [
            order("sell", "offline", 1, true),
            order("buy", "online", 2, true),
            order("sell", "online", 3, false),
            order("sell", "ingame", 10, true),
            order("sell", "online", 7, true),
        ];
        let result = best_sells(&rows);
        assert_eq!(
            result.iter().map(|o| o.platinum).collect::<Vec<_>>(),
            vec![7, 10]
        );
    }
    #[test]
    fn optional_overlay_migrates_and_module_preferences_roundtrip() {
        let p: OverlayPreferences = serde_json::from_str("{}").unwrap();
        assert!(!p.enabled);
        let mut p = p;
        p.modules[2] = false;
        p.hotkey = OverlayKey::F8;
        p.enabled = true;
        let after: OverlayPreferences =
            serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert_eq!(p, after);
        assert!(!after.modules[2]);
    }
}
