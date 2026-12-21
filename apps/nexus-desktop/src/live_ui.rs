use crate::Nexus;
use crate::i18n::child as tr;
use gpui::{Context, Div, div, prelude::*, px, rgb};
use nexus_data_sync::{
    Command,
    live::{LiveCommand, LiveEvent, now},
};
use nexus_domain::{
    catalog::CatalogItem,
    live::{MarketItem, Order, OrderFilter, Snapshot, is_active, summarize, timestamp, whisper},
};
use nexus_glass::{THEMES, button, panel};
use serde_json::Value;

pub struct LiveState {
    pub market_query: String,
    pub market_offset: usize,
    pub market_generation: u64,
    pub market_items: Vec<MarketItem>,
    pub market_item: Option<MarketItem>,
    pub orders: Option<Snapshot<Vec<Order>>>,
    pub order_generation: u64,
    pub manifest_time: Option<i64>,
    pub market_error: Option<String>,
    pub market_loading: bool,
    pub orders_loading: bool,
    pub platform: usize,
    pub crossplay: bool,
    pub status: usize,
    pub side: usize,
    pub filter_values: [String; 4],
    pub world: Option<Snapshot<Value>>,
    pub world_error: Option<String>,
    pub world_loading: bool,
    pub world_attempt: i64,
    pub clock: i64,
    pub relic_query: String,
    pub relic_offset: usize,
    pub relic_generation: u64,
    pub relic_items: Vec<CatalogItem>,
    pub relic_slots: [crate::relic_ui::RelicSlot; 4],
    pub active_slot: usize,
    pub relic_generation_detail: u64,
    pub relic_error: Option<String>,
    pub relic_loading: bool,
    pub reward_id: String,
    pub runs: usize,
    pub price_context: Option<(usize, bool, nexus_domain::relic::PriceMethod)>,
    pub price_generation: u64,
    pub price_loading: bool,
    pub price_method: nexus_domain::relic::PriceMethod,
    pub reward_quotes: std::collections::HashMap<String, nexus_domain::relic::RewardQuote>,
    pub market_pending: Option<gpui::Task<()>>,
    pub relic_pending: Option<gpui::Task<()>>,
}
impl Default for LiveState {
    fn default() -> Self {
        Self {
            market_query: String::new(),
            market_offset: 0,
            market_generation: 0,
            market_items: vec![],
            market_item: None,
            orders: None,
            order_generation: 0,
            manifest_time: None,
            market_error: None,
            market_loading: false,
            orders_loading: false,
            platform: 0,
            crossplay: false,
            status: 1,
            side: 0,
            filter_values: Default::default(),
            world: None,
            world_error: None,
            world_loading: false,
            world_attempt: 0,
            clock: now(),
            relic_query: String::new(),
            relic_offset: 0,
            relic_generation: 0,
            relic_items: vec![],
            relic_slots: std::array::from_fn(|_| crate::relic_ui::RelicSlot::default()),
            active_slot: 0,
            relic_generation_detail: 0,
            relic_error: None,
            relic_loading: false,
            reward_id: String::new(),
            runs: 1,
            price_context: None,
            price_generation: 0,
            price_loading: false,
            price_method: Default::default(),
            reward_quotes: Default::default(),
            market_pending: None,
            relic_pending: None,
        }
    }
}
pub const PLATFORMS: [&str; 5] = ["pc", "ps4", "xbox", "switch", "mobile"];
pub fn age(time: i64) -> String {
    let seconds = now().saturating_sub(time);
    if seconds < 60 {
        format!("{seconds} с назад")
    } else {
        format!("{} мин назад", seconds / 60)
    }
}
pub fn left(entry: &Value) -> String {
    entry["expiry"]
        .as_str()
        .and_then(timestamp)
        .map(countdown)
        .unwrap_or_else(|| "Время не указано".into())
}
pub fn countdown(end: i64) -> String {
    let s = end.saturating_sub(now()).max(0);
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}
fn string<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("—")
}
impl Nexus {
    pub fn live_send(&mut self, command: LiveCommand) {
        if self.core.commands.send(Command::Live(command)).is_err() {
            self.live.market_error = Some("Служба данных остановлена".into());
        }
    }
    pub fn live_tick(&mut self, cx: &mut Context<Self>) {
        let current = now();
        if current == self.live.clock {
            return;
        }
        self.live.clock = current;
        if self.startup.finished
            && matches!(self.section, 0 | 3)
            && current.saturating_sub(self.live.world_attempt) >= 60
        {
            self.refresh_world(false, cx);
        }
        if self.section == 4
            && !self.live.orders_loading
            && self
                .live
                .orders
                .as_ref()
                .is_some_and(|s| s.stale(current, 60))
        {
            // Age is always visible; refresh is explicit to avoid repeatedly querying an idle page.
            cx.notify();
        }
        if matches!(self.section, 0 | 2 | 3 | 4 | 6 | 7) || self.foundry_ready() > 0 {
            cx.notify();
        }
    }
    pub fn live_event(&mut self, event: LiveEvent, cx: &mut Context<Self>) {
        match event {
            LiveEvent::Manifest { i64_time } => {
                self.live.manifest_time = Some(i64_time);
                self.live.market_loading = false;
                self.market_search_now(cx);
                if self
                    .live
                    .relic_slots
                    .iter()
                    .any(|slot| slot.item().is_some())
                {
                    self.refresh_reward_prices(false, cx);
                }
                if self.core.selected.is_some() {
                    self.link_selected();
                }
            }
            LiveEvent::MarketResults { generation, items }
                if generation == self.live.market_generation =>
            {
                self.live.market_items = items;
            }
            LiveEvent::Orders {
                generation,
                snapshot,
            } if generation == self.live.order_generation => {
                self.live.orders_loading = snapshot.stale(now(), 60);
                self.live.orders = Some(snapshot);
            }
            LiveEvent::Link { generation, item } if generation == self.core.detail_generation => {
                self.core.market_link = item;
            }
            LiveEvent::World {
                language,
                snapshot,
                refreshing,
            } if language == crate::i18n::choose("ru", "en") => {
                self.live.world_loading = refreshing;
                if !self.live.world_loading {
                    self.live.world_error = None;
                }
                self.live.world = Some(snapshot);
            }
            LiveEvent::RelicResults { generation, items }
                if generation == self.live.relic_generation =>
            {
                self.live.relic_items = items;
                self.live.relic_loading = false;
            }
            LiveEvent::RelicFamily { generation, items } => {
                self.relic_family_loaded(generation, items, cx);
            }
            LiveEvent::RewardPrice { generation, quote }
                if generation == self.live.price_generation =>
            {
                self.live.reward_quotes.insert(quote.id.clone(), quote);
            }
            LiveEvent::RewardPricesDone { generation }
                if generation == self.live.price_generation =>
            {
                self.live.price_loading = false;
            }
            LiveEvent::Error {
                operation,
                generation,
                message,
                status,
            } => match operation {
                "world" if generation == Some(u64::from(crate::i18n::is_english())) => {
                    self.live.world_loading = false;
                    crate::diagnostics::note(&format!("Worldstate update failed: {message}"));
                    self.live.world_error = Some(match status {
                        Some(code) => format!(
                            "Источник мира временно недоступен (HTTP {code}). Повторим автоматически."
                        ),
                        None => {
                            "Не удалось обновить состояние мира. Повторим автоматически.".into()
                        }
                    });
                }
                "relic-search" if generation == Some(self.live.relic_generation) => {
                    self.live.relic_loading = false;
                    self.live.relic_error = Some(message);
                }
                "relic-family" => {
                    if let Some(slot) = self
                        .live
                        .relic_slots
                        .iter_mut()
                        .find(|s| Some(s.generation) == generation)
                    {
                        slot.loading = false;
                        slot.error = Some(message);
                    }
                }
                "orders" if generation == Some(self.live.order_generation) => {
                    self.live.orders_loading = false;
                    self.live.market_error = Some(message);
                }
                "manifest" | "market-search" => {
                    self.live.market_loading = false;
                    self.live.market_error = Some(message);
                }
                _ => {}
            },
            _ => {}
        }
        cx.notify();
    }
    pub fn market_search_now(&mut self, cx: &mut Context<Self>) {
        self.live.market_generation += 1;
        self.live_send(LiveCommand::MarketSearch {
            generation: self.live.market_generation,
            query: self.live.market_query.clone(),
            offset: self.live.market_offset,
        });
        cx.notify();
    }
    pub fn market_query_changed(&mut self, query: String, cx: &mut Context<Self>) {
        self.live.market_query = query;
        self.live.market_offset = 0;
        self.live.market_generation += 1;
        self.live.market_pending = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(180))
                .await;
            let _ = this.update(cx, |this, cx| this.market_search_now(cx));
        }));
        cx.notify();
    }
    pub fn refresh_manifest(&mut self, force: bool, cx: &mut Context<Self>) {
        self.live.market_loading = true;
        self.live.market_error = None;
        self.live_send(LiveCommand::Manifest { force });
        cx.notify();
    }
    pub fn refresh_world(&mut self, force: bool, cx: &mut Context<Self>) {
        self.live.world_loading = true;
        self.live.world_error = None;
        self.live.world_attempt = now();
        self.live_send(LiveCommand::World {
            force,
            language: crate::i18n::choose("ru", "en"),
        });
        cx.notify();
    }
    pub fn link_selected(&mut self) {
        if let Some(item) = &self.core.selected {
            self.live_send(LiveCommand::Link {
                generation: self.core.detail_generation,
                id: item.id.clone(),
            });
        }
    }
    pub fn market_open(&mut self, item: MarketItem, cx: &mut Context<Self>) {
        self.live.market_item = Some(item);
        self.live.orders = None;
        self.refresh_orders(false, cx);
        self.navigate(4, cx);
    }
    pub fn refresh_orders(&mut self, force: bool, cx: &mut Context<Self>) {
        if let Some(item) = self.live.market_item.clone() {
            self.live.order_generation += 1;
            self.live.orders_loading = true;
            self.live.market_error = None;
            self.live_send(LiveCommand::Orders {
                generation: self.live.order_generation,
                item: Box::new(item),
                platform: PLATFORMS[self.live.platform].into(),
                crossplay: self.live.crossplay,
                force,
            });
        }
        cx.notify();
    }
    fn order_filter(&self) -> Result<OrderFilter, String> {
        let mut values = [None; 4];
        for (i, s) in self.live.filter_values.iter().enumerate() {
            if !s.trim().is_empty() {
                values[i] = Some(
                    s.trim()
                        .parse::<u64>()
                        .map_err(|_| "В фильтрах нужны целые неотрицательные числа".to_owned())?,
                );
            }
        }
        if matches!((values[0],values[1]),(Some(a),Some(b)) if a>b) {
            return Err("Минимальная цена больше максимальной".into());
        }
        Ok(OrderFilter {
            status: ["", "online", "ingame"][self.live.status].into(),
            side: ["", "sell", "buy"][self.live.side].into(),
            min_price: values[0],
            max_price: values[1],
            min_quantity: values[2].unwrap_or(1),
            rank: values[3],
        })
    }
    pub fn market_view(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let mut root = panel(t)
            .w_full()
            .h_full()
            .min_h_0()
            .gap_3()
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .child(div().text_2xl().child(tr("Warframe Market")))
                            .child(div().text_xs().text_color(rgb(t.muted)).child(tr(format!(
                                        "Публичные ордера · каталог {}",
                                        self.live
                                            .manifest_time
                                            .map(age)
                                            .unwrap_or_else(|| "ещё не загружен".into())
                                    )))),
                    )
                    .child(
                        button(t, false)
                            .id("market-manifest-refresh")
                            .on_click(cx.listener(|this, _, _, cx| this.refresh_manifest(true, cx)))
                            .child(tr(if self.live.market_loading {
                                "Загрузка…"
                            } else {
                                "Обновить каталог"
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .rounded_lg()
                            .border_1()
                            .border_color(gpui::rgba(t.border))
                            .child(tr(self.market_input.clone())),
                    )
                    .child(
                        button(t, false)
                            .id("market-platform")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.live.platform = (this.live.platform + 1) % PLATFORMS.len();
                                this.live.orders = None;
                                this.refresh_orders(false, cx);
                            }))
                            .child(tr(format!("Платформа: {}", PLATFORMS[self.live.platform]))),
                    )
                    .child(
                        button(t, self.live.crossplay)
                            .id("market-crossplay")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.live.crossplay = !this.live.crossplay;
                                this.live.orders = None;
                                this.refresh_orders(false, cx);
                            }))
                            .child(tr("Crossplay")),
                    ),
            );
        if let Some(e) = &self.live.market_error {
            root = root.child(
                div()
                    .text_sm()
                    .text_color(rgb(t.accent))
                    .child(tr(format!("{e} · Сохранённые данные доступны ниже."))),
            );
        }
        let mut list = div().flex().flex_col().gap_2();
        if self.live.market_items.is_empty() {
            list = list.child(tr(
                "Нет результатов. Дождитесь каталога или измените запрос.",
            ));
        }
        for (index, item) in self.live.market_items.iter().take(48).enumerate() {
            let item = item.clone();
            list = list.child(
                button(
                    t,
                    self.live
                        .market_item
                        .as_ref()
                        .is_some_and(|s| s.id == item.id),
                )
                .id(("market-item", index))
                .active(|style| style.opacity(0.72))
                .w_full()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(tr(
                    self.item_image(&crate::media_ui::market_image_key(&item), 48.)
                ))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .child(tr(
                            crate::i18n::choose(item.name(), item.english()).to_owned()
                        ))
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(t.muted))
                                .child(tr(item.english().to_owned())),
                        ),
                )
                .on_click(cx.listener(move |this, _, _, cx| this.market_open(item.clone(), cx))),
            );
        }
        list = list.child(
            div()
                .flex()
                .gap_2()
                .items_center()
                .when(self.live.market_offset > 0, |r| {
                    r.child(button(t, false).id("market-prev").child(tr("←")).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.live.market_offset = this.live.market_offset.saturating_sub(48);
                            this.market_search_now(cx);
                        }),
                    ))
                })
                .child(tr(format!("{}", self.live.market_offset / 48 + 1)))
                .when(self.live.market_items.len() > 48, |r| {
                    r.child(button(t, false).id("market-next").child(tr("→")).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.live.market_offset += 48;
                            this.market_search_now(cx);
                        }),
                    ))
                }),
        );
        let mut details = div().flex().flex_col().gap_3();
        if let Some(item) = &self.live.market_item {
            details =
                details
                    .child(tr(
                        self.item_image(&crate::media_ui::market_image_key(item), 112.)
                    ))
                    .child(div().text_xl().text_color(rgb(t.accent)).child(tr(
                        crate::i18n::choose(item.name(), item.english()).to_owned(),
                    )))
                    .child(div().text_xs().child(tr(item.english().to_owned())))
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .flex_wrap()
                            .child(
                                button(t, false)
                                    .id("market-orders-refresh")
                                    .child(tr(if self.live.orders_loading {
                                        "Обновление…"
                                    } else {
                                        "Обновить ордера"
                                    }))
                                    .on_click(
                                        cx.listener(|this, _, _, cx| this.refresh_orders(true, cx)),
                                    ),
                            )
                            .child(
                                button(t, false)
                                    .id("market-status")
                                    .child(tr(["Все статусы", "Онлайн + в игре", "Только в игре"]
                                        [self.live.status]))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.live.status = (this.live.status + 1) % 3;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                button(t, false)
                                    .id("market-side")
                                    .child(tr(
                                        ["Покупка и продажа", "Продажа", "Покупка"][self.live.side]
                                    ))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.live.side = (this.live.side + 1) % 3;
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(div().flex().gap_2().children(
                        self.market_filters.iter().enumerate().map(|(i, input)| {
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(div().text_xs().child(tr([
                                    "Цена от",
                                    "Цена до",
                                    "Количество от",
                                    "Ранг =",
                                ][i])))
                                .child(
                                    div()
                                        .border_1()
                                        .border_color(gpui::rgba(t.border))
                                        .rounded_lg()
                                        .child(tr(input.clone())),
                                )
                        }),
                    ));
            if let Some(snapshot) = &self.live.orders {
                let stale = snapshot.stale(now(), 60);
                details = details.child(
                    div()
                        .text_sm()
                        .text_color(rgb(if stale { t.accent } else { t.muted }))
                        .child(tr(format!(
                            "{} · {} · {} · Crossplay {}",
                            if stale {
                                "Кеш устарел — обновите ордера"
                            } else {
                                "Снимок ордеров"
                            },
                            age(snapshot.fetched_at),
                            PLATFORMS[self.live.platform],
                            if self.live.crossplay {
                                "вкл."
                            } else {
                                "выкл."
                            }
                        ))),
                );
                match self.order_filter() {
                    Err(e) => details = details.child(tr(e)),
                    Ok(filter) => {
                        let mut orders: Vec<_> =
                            snapshot.data.iter().filter(|o| filter.matches(o)).collect();
                        orders.sort_by(|a, b| {
                            a.side.cmp(&b.side).then_with(|| {
                                if a.side == "sell" {
                                    a.platinum.cmp(&b.platinum)
                                } else {
                                    b.platinum.cmp(&a.platinum)
                                }
                            })
                        });
                        let summary = summarize(&orders);
                        let price = |p: Option<u64>| {
                            p.map(|n| format!("{n} p")).unwrap_or_else(|| "—".into())
                        };
                        details=details.child(div().text_sm().child(tr(format!("Продажа от {} · Покупка до {} · {} предложений",price(summary.min_sell),price(summary.max_buy),summary.count))))
                            .child(div().text_xs().text_color(rgb(t.muted)).child(tr(format!("Медиана продаж: {} · Средняя: {}",summary.median_sell.map(|p|format!("{p:.1} p")).unwrap_or_else(||"—".into()),summary.mean_sell.map(|p|format!("{p:.1} p")).unwrap_or_else(||"—".into())))))
                            .child(div().text_xs().text_color(rgb(t.muted)).child(tr("Цены выставленных ордеров, не завершённых сделок. Варианты и количество за сделку указаны в строке. Трейд доступен по правилам платформы и Crossplay.")));
                        if orders.is_empty() {
                            details = details.child(tr("По этим фильтрам предложений нет."));
                        }
                        details = details.child(
                            div()
                                .flex()
                                .gap_2()
                                .text_xs()
                                .text_color(rgb(t.muted))
                                .child(div().w(px(90.)).child(tr("Ордер")))
                                .child(div().w(px(75.)).child(tr("Платина")))
                                .child(div().w(px(60.)).child(tr("Кол-во")))
                                .child(div().flex_1().child(tr("Игрок · статус / варианты"))),
                        );
                        for (index, order) in orders.iter().take(100).enumerate() {
                            let text = whisper(item, order);
                            let variants = format!(
                                "{}{}{}{}{}",
                                order
                                    .rank
                                    .map(|r| format!(" · ранг {r}"))
                                    .unwrap_or_default(),
                                order
                                    .subtype
                                    .as_ref()
                                    .map(|s| format!(" · {s}"))
                                    .unwrap_or_default(),
                                order
                                    .charges
                                    .map(|n| format!(" · заряды {n}"))
                                    .unwrap_or_default(),
                                order
                                    .amber_stars
                                    .map(|n| format!(" · янтарь {n}"))
                                    .unwrap_or_default(),
                                order
                                    .cyan_stars
                                    .map(|n| format!(" · циан {n}"))
                                    .unwrap_or_default()
                            );
                            details = details.child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .p_2()
                                    .border_b_1()
                                    .border_color(gpui::rgba(t.border))
                                    .child(
                                        div()
                                            .flex()
                                            .gap_2()
                                            .items_center()
                                            .child(div().w(px(90.)).text_sm().child(tr(
                                                if order.side == "sell" {
                                                    "Продажа"
                                                } else {
                                                    "Покупка"
                                                },
                                            )))
                                            .child(
                                                div()
                                                    .w(px(75.))
                                                    .text_sm()
                                                    .text_color(rgb(t.accent))
                                                    .child(tr(order.platinum.to_string())),
                                            )
                                            .child(
                                                div()
                                                    .w(px(60.))
                                                    .text_sm()
                                                    .child(tr(order.quantity.to_string())),
                                            )
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .text_sm()
                                                    .child(order.user.ingame_name.clone()),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_wrap()
                                            .gap_2()
                                            .justify_between()
                                            .items_center()
                                            .child(div().text_xs().text_color(rgb(t.muted)).child(
                                                tr(format!(
                                                    "{} · {} · за сделку {}{}",
                                                    order.user.status,
                                                    order.user.platform,
                                                    order.per_trade.unwrap_or(1),
                                                    variants
                                                )),
                                            ))
                                            .child(
                                                button(t, false)
                                                    .id(("copy-whisper", index))
                                                    .text_xs()
                                                    .child(tr("Копировать /w"))
                                                    .on_click(move |_, _, cx| {
                                                        cx.write_to_clipboard(
                                                            gpui::ClipboardItem::new_string(
                                                                text.clone(),
                                                            ),
                                                        )
                                                    }),
                                            ),
                                    ),
                            );
                        }
                        if orders.len() > 100 {
                            details = details.child(tr(
                                "Показаны первые 100 ордеров. Уточните фильтры для остальных.",
                            ));
                        }
                    }
                }
            } else {
                details = details.child(tr(if self.live.orders_loading {
                    "Загрузка реальных ордеров…"
                } else {
                    "Ордеров пока нет в кеше."
                }));
            }
            let url = format!("https://warframe.market/items/{}", item.slug);
            details = details.child(
                button(t, false)
                    .id("market-browser")
                    .child(tr("Открыть на warframe.market ↗"))
                    .on_click(move |_, _, cx| cx.open_url(&url)),
            );
        } else {
            details = details.child(tr(
                "Выберите предмет слева — появятся реальные ордера и фильтры.",
            ));
        }
        root.child(
            div()
                .flex()
                .flex_1()
                .min_h_0()
                .gap_4()
                .when(self.compact, |el| el.flex_col())
                .child(
                    div()
                        .id("market-list-scroll")
                        .when(!self.compact, |el| el.w(px(300.)))
                        .when(self.compact, |el| el.w_full().max_h(px(250.)))
                        .flex_shrink_0()
                        .overflow_y_scroll()
                        .child(list),
                )
                .child(
                    div()
                        .id(("market-orders-scroll", self.live.order_generation as usize))
                        .flex_1()
                        .min_w_0()
                        .overflow_y_scroll()
                        .child(details),
                ),
        )
    }
    pub fn world_view(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let now = now();
        let mut root = panel(t).w_full().gap_4().child(
            div()
                .flex()
                .justify_between()
                .items_center()
                .child(div().text_2xl().child(tr("Состояние мира · PC")))
                .child(
                    button(t, false)
                        .id("world-refresh")
                        .child(tr(if self.live.world_loading {
                            "Обновление…"
                        } else {
                            "Обновить мир"
                        }))
                        .on_click(cx.listener(|this, _, _, cx| this.refresh_world(true, cx))),
                ),
        );
        if let Some(e) = &self.live.world_error {
            root = root.child(
                div()
                    .text_sm()
                    .text_color(rgb(t.accent))
                    .child(tr(e.clone()))
                    .child(div().child(tr(if self.live.world.is_some() {
                        "Показан последний сохранённый снимок."
                    } else {
                        "Сохранённого снимка пока нет."
                    }))),
            );
        }
        let Some(snapshot) = &self.live.world else {
            return root.child(tr(if self.live.world_loading {
                "Загрузка Worldstate… Сохранённого снимка пока нет."
            } else {
                "Данные мира пока недоступны. Нажмите «Обновить мир», чтобы попробовать снова."
            }));
        };
        let data = &snapshot.data;
        let server = data["timestamp"].as_str().and_then(timestamp);
        let stale = snapshot.stale(now, 120) || server.is_none_or(|s| now.saturating_sub(s) > 180);
        root = root.child(
            div()
                .text_sm()
                .text_color(rgb(if stale { t.accent } else { t.muted }))
                .child(tr(format!(
                    "{} · загружено {} · время источника {}",
                    if stale {
                        "Устаревший снимок — активность не подтверждена"
                    } else {
                        "Снимок Worldstate"
                    },
                    age(snapshot.fetched_at),
                    string(data, "timestamp")
                ))),
        );
        let mut cycles = div().flex().flex_wrap().gap_3();
        for (key, label) in [
            ("earthCycle", "Земля"),
            ("cetusCycle", "Цетус"),
            ("vallisCycle", "Долина Сфер"),
            ("cambionCycle", "Камбион"),
            ("zarimanCycle", "Зариман"),
            ("duviriCycle", "Дувири"),
        ] {
            let cycle = &data[key];
            if cycle.is_object() {
                let active = is_active(cycle, now);
                cycles = cycles.child(
                    panel(t)
                        .w(px(230.))
                        .p_3()
                        .gap_2()
                        .child(div().text_lg().child(tr(label)))
                        .child(div().text_color(rgb(t.accent)).child(tr(if active {
                            match string(cycle, "state") {
                                "day" => "День",
                                "night" => "Ночь",
                                "warm" => "Тепло",
                                "cold" => "Холод",
                                "fass" => "Фэз",
                                "vome" => "Воум",
                                "grineer" => "Гринир",
                                "corpus" => "Корпус",
                                "joy" => "Радость",
                                "anger" => "Гнев",
                                "envy" => "Зависть",
                                "sorrow" => "Печаль",
                                "fear" => "Страх",
                                other => other,
                            }
                            .to_owned()
                        } else {
                            "Переход завершён · ожидаем обновления".into()
                        })))
                        .child(tr(if active { left(cycle) } else { "—".into() })),
                );
            }
        }
        root = root
            .child(tr(cycles))
            .child(div().text_xl().child(tr("Разломы Бездны")));
        let fissures: Vec<_> = data["fissures"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|f| is_active(f, now))
            .collect();
        if fissures.is_empty() {
            root = root.child(tr("В сохранённом снимке нет неистёкших разломов."));
        }
        for fissure in fissures {
            let tier = string(fissure, "tier").to_owned();
            let query = tier.clone();
            root = root.child(
                panel(t)
                    .p_3()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .items_center()
                            .child(tr(format!(
                                "{} · {} · {}{}{}",
                                tier,
                                string(fissure, "node"),
                                string(fissure, "missionType"),
                                if fissure["isHard"].as_bool() == Some(true) {
                                    " · Стальной путь"
                                } else {
                                    ""
                                },
                                if fissure["isStorm"].as_bool() == Some(true) {
                                    " · Шторм"
                                } else {
                                    ""
                                }
                            )))
                            .child(
                                button(t, false)
                                    .id(gpui::SharedString::from(format!(
                                        "fissure-{}",
                                        string(fissure, "id")
                                    )))
                                    .text_xs()
                                    .child(tr("Подобрать реликвии →"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.set_relic_query(query.clone(), cx);
                                        this.navigate(2, cx);
                                    })),
                            ),
                    )
                    .child(div().text_xs().text_color(rgb(t.muted)).child(tr(format!(
                        "До окончания {}{}",
                        left(fissure),
                        if stale {
                            " · доступность требует обновления"
                        } else {
                            ""
                        }
                    )))),
            );
        }
        for (key, label) in [
            ("sortie", "Вылазка"),
            ("archonHunt", "Архонтская охота"),
            ("arbitration", "Арбитраж"),
        ] {
            let event = &data[key];
            if is_active(event, now) {
                let mut card = panel(t)
                    .p_3()
                    .gap_2()
                    .child(div().text_lg().child(tr(label)))
                    .child(tr(format!(
                        "{} · до окончания {}",
                        event["boss"]
                            .as_str()
                            .or_else(|| event["node"].as_str())
                            .unwrap_or(""),
                        left(event)
                    )));
                for mission in event["variants"]
                    .as_array()
                    .or_else(|| event["missions"].as_array())
                    .into_iter()
                    .flatten()
                {
                    card = card.child(div().text_sm().child(tr(format!(
                            "{} · {}",
                            string(mission, "node"),
                            mission["missionType"]
                                .as_str()
                                .or_else(|| mission["type"].as_str())
                                .unwrap_or("—")
                        ))));
                }
                root = root.child(card);
            }
        }
        for (index, alert) in data["alerts"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|e| is_active(e, now))
            .take(12)
            .enumerate()
        {
            let mission = &alert["mission"];
            let mut card = panel(t)
                .p_3()
                .gap_2()
                .child(div().text_lg().child(tr(format!(
                    "{} · {}",
                    string(mission, "description"),
                    string(mission, "node")
                ))))
                .child(div().text_xs().text_color(rgb(t.muted)).child(tr(format!(
                    "{} · до окончания {}",
                    string(mission, "type"),
                    left(alert)
                ))));
            for (reward_index, reward) in mission["reward"]["countedItems"]
                .as_array()
                .into_iter()
                .flatten()
                .take(6)
                .enumerate()
            {
                let id = string(reward, "uniqueName").to_owned();
                card = card.child(
                    button(t, false)
                        .id(gpui::SharedString::from(format!(
                            "alert-{index}-{reward_index}"
                        )))
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(tr(self.item_image(&id, 56.)))
                        .child(div().flex_1().min_w_0().child(tr(format!(
                            "{} ×{}",
                            string(reward, "type"),
                            reward["count"].as_u64().unwrap_or(1)
                        ))))
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.open_full_item(id.clone(), cx)),
                        ),
                );
            }
            root = root.child(card);
        }
        let trader = &data["voidTrader"];
        if trader.is_object() {
            let arrival = trader["activation"].as_str().and_then(timestamp);
            root = root.child(
                panel(t)
                    .p_3()
                    .child(div().text_lg().child(tr("Баро Ки’Тиир")))
                    .child(tr(format!(
                        "{} · {}",
                        string(trader, "location"),
                        if is_active(trader, now) {
                            format!("до отлёта {}", left(trader))
                        } else if let Some(arrival) = arrival.filter(|a| *a > now) {
                            format!("до прибытия {}", countdown(arrival))
                        } else {
                            "Расписание требует обновления".into()
                        }
                    ))),
            );
        }
        if let Some(invasions) = data["invasions"].as_array() {
            root = root.child(div().text_xl().child(tr("Вторжения")));
            for entry in invasions
                .iter()
                .filter(|e| e["completed"].as_bool() != Some(true))
            {
                root = root.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .p_3()
                        .rounded_lg()
                        .bg(gpui::rgba(t.surface))
                        .child(div().text_sm().child(tr(format!(
                            "{} · {} · {:.1}%{}",
                            string(entry, "node"),
                            string(entry, "desc"),
                            entry["completion"].as_f64().unwrap_or_default(),
                            if stale {
                                " · снимок устарел"
                            } else {
                                ""
                            }
                        ))))
                        .children(["attacker", "defender"].into_iter().map(|side| {
                            let reward = &entry[side]["reward"];
                            let names = reward["countedItems"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .map(|v| {
                                    format!(
                                        "{} ×{}",
                                        v["type"].as_str().unwrap_or("Награда"),
                                        v["count"].as_u64().unwrap_or(1)
                                    )
                                })
                                .chain(
                                    reward["items"]
                                        .as_array()
                                        .into_iter()
                                        .flatten()
                                        .filter_map(|v| v.as_str().map(str::to_owned)),
                                )
                                .collect::<Vec<_>>()
                                .join(", ");
                            div()
                                .flex()
                                .items_center()
                                .gap_3()
                                .child(tr(
                                    self.item_image(crate::media_ui::world_reward_key(reward), 48.)
                                ))
                                .child(div().flex_1().min_w_0().text_sm().child(tr(format!(
                                    "{} · {}{}",
                                    string(&entry[side], "faction"),
                                    names,
                                    if reward["credits"].as_u64().unwrap_or(0) > 0 {
                                        format!(" · {} кредитов", reward["credits"])
                                    } else {
                                        String::new()
                                    }
                                ))))
                        })),
                );
            }
        }
        let nightwave = &data["nightwave"];
        if is_active(nightwave, now) {
            root = root.child(div().text_xl().child(tr("Ночная волна")));
            for task in nightwave["activeChallenges"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|e| is_active(e, now))
            {
                root = root.child(
                    panel(t)
                        .p_3()
                        .gap_1()
                        .child(tr(string(task, "title").to_owned()))
                        .child(div().text_sm().child(tr(string(task, "desc").to_owned())))
                        .child(div().text_xs().text_color(rgb(t.muted)).child(tr(format!(
                            "{} репутации · {}",
                            task["reputation"],
                            left(task)
                        )))),
                );
            }
        }
        if let Some(news) = data["news"].as_array() {
            root = root.child(div().text_xl().child(tr("Новости Warframe")));
            for (index, n) in news.iter().take(5).enumerate() {
                if let Some(url) = n["link"].as_str().filter(|u| {
                    u.starts_with("https://www.warframe.com/")
                        || u.starts_with("https://forums.warframe.com/")
                }) {
                    let url = url.to_owned();
                    root = root.child(
                        button(t, false)
                            .id(("world-news", index))
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(tr(
                                self.item_image(n["imageLink"].as_str().unwrap_or(""), 88.)
                            ))
                            .child(tr(n["message"].as_str().unwrap_or("Новость").to_owned()))
                            .on_click(move |_, _, cx| cx.open_url(&url)),
                    );
                }
            }
        }
        root.child(div().text_xs().text_color(rgb(t.muted)).child(tr("Источник: WFCD / api.warframestat.us. Истёкшие события скрываются. Обновление раз в минуту при открытом разделе.")))
    }
}
