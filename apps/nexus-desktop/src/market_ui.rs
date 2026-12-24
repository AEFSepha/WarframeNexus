//! Local market workspace. Unslop by Damir Sokolovsky (@heydamir), CC BY 4.0.
use crate::{
    Nexus,
    design_ui::{button, heading, metric, page, panel, tab},
    i18n::{child as tr, choose},
    live_ui::PLATFORMS,
};
use gpui::{Context, Div, div, prelude::*, px, rgb, rgba};
use nexus_data_sync::live::now;
use nexus_domain::live::{PriceSummary, summarize, whisper};
use nexus_glass::{THEMES, Theme};

fn source_age(fetched_at: i64) -> String {
    let seconds = now().saturating_sub(fetched_at);
    if seconds < -60 {
        return choose("время устройства неточно", "device clock differs").into();
    }
    let seconds = seconds.max(0);
    if seconds < 60 {
        format!("{seconds} {}", choose("с назад", "s ago"))
    } else if seconds < 3600 {
        format!("{} {}", seconds / 60, choose("мин назад", "min ago"))
    } else if seconds < 86400 {
        format!("{} {}", seconds / 3600, choose("ч назад", "h ago"))
    } else {
        format!("{} {}", seconds / 86400, choose("дн. назад", "d ago"))
    }
}

/// The record is a point-in-time snapshot even after a successful network fetch.
/// Cached data and expired data never imply a successful/current connection.
fn data_status(cached: bool, stale: bool, refreshing: bool, failed: bool) -> &'static str {
    match (stale, cached, refreshing, failed) {
        (true, _, _, true) => choose(
            "Устарел · обновление не удалось",
            "Expired · refresh failed",
        ),
        (true, _, true, _) => choose("Устарел · обновляем", "Expired · refreshing"),
        (true, _, _, _) => choose("Снимок устарел", "Snapshot expired"),
        (_, _, _, true) => choose(
            "Последний снимок · обновление не удалось",
            "Last snapshot · refresh failed",
        ),
        (_, _, true, _) => choose("Последний снимок · обновляем", "Last snapshot · refreshing"),
        (_, true, _, _) => choose("Сохранённый снимок", "Cached snapshot"),
        _ => choose("Полученный снимок", "Fetched snapshot"),
    }
}

fn price(value: Option<u64>) -> String {
    value
        .map(|n| format!("{n} {}", choose("пл.", "p")))
        .unwrap_or_else(|| "—".into())
}

fn market_status_label(status: &str) -> &str {
    match status {
        "ingame" => choose("В игре", "In game"),
        "online" => choose("В сети", "Online"),
        "offline" => choose("Не в сети", "Offline"),
        _ => choose("Статус неизвестен", "Unknown status"),
    }
}

fn market_summary(t: Theme, summary: &PriceSummary, compact: bool) -> Div {
    let mut body = panel(t)
        .gap_3()
        .child(div().text_sm().text_color(rgb(t.muted)).child(choose(
            "Предложения по выбранным фильтрам",
            "Offers matching selected filters",
        )))
        .child(
            div()
                .grid()
                .grid_cols(if compact { 1 } else { 2 })
                .gap_2()
                .child(metric(
                    t,
                    choose("Продажа от", "Lowest ask"),
                    price(summary.min_sell),
                ))
                .child(metric(
                    t,
                    choose("Покупка до", "Highest bid"),
                    price(summary.max_buy),
                )),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_3()
                .child(div().text_sm().child(format!(
                    "{}: {}",
                    choose("Ордера продажи", "Sell orders"),
                    summary.sell_count
                )))
                .child(div().text_sm().child(format!(
                    "{}: {}",
                    choose("Ордера покупки", "Buy orders"),
                    summary.buy_count
                )))
                .child(div().text_sm().text_color(rgb(t.accent)).child(format!(
                    "{}: {}",
                    choose(
                        "Продавцы в сети / игре (в снимке)",
                        "Unique sellers online / in game (snapshot)"
                    ),
                    summary.online_seller_count
                ))),
        );
    if !summary.sell_buckets.is_empty() {
        let max_count = summary
            .sell_buckets
            .iter()
            .map(|b| b.count)
            .max()
            .unwrap_or(1)
            .max(1);
        let chart = div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .child(choose("Разброс цен продажи", "Ask price distribution")),
                    )
                    .child(div().text_xs().text_color(rgb(t.muted)).child(format!(
                        "{} – {}",
                        price(summary.min_sell),
                        price(summary.max_sell)
                    ))),
            )
            .children(summary.sell_buckets.iter().map(|bucket| {
                let label = if bucket.from == bucket.to {
                    bucket.from.to_string()
                } else {
                    format!("{}–{}", bucket.from, bucket.to)
                };
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .w(px(100.))
                            .flex_shrink_0()
                            .text_xs()
                            .text_color(rgb(t.muted))
                            .child(label),
                    )
                    .child(
                        div()
                            .flex_1()
                            .h(px(6.))
                            .rounded(px(3.))
                            .bg(rgba((t.foreground << 8) | 0x14))
                            .child(
                                div()
                                    .h_full()
                                    .rounded(px(3.))
                                    .bg(rgb(t.accent))
                                    .w(gpui::relative(bucket.count as f32 / max_count as f32)),
                            ),
                    )
                    .child(
                        div()
                            .w(px(40.))
                            .text_right()
                            .text_xs()
                            .child(bucket.count.to_string()),
                    )
            }));
        let average = |value: Option<f64>| {
            value
                .map(|n| format!("{n:.1}"))
                .unwrap_or_else(|| "—".into())
        };
        body = body
            .child(chart)
            .child(div().text_xs().text_color(rgb(t.muted)).child(format!(
                "{} {} · {} {} {}",
                choose("Медиана", "Median"),
                average(summary.median_sell),
                choose("Средняя", "Mean"),
                average(summary.mean_sell),
                choose("пл.", "p")
            )));
    } else {
        body = body.child(div().text_xs().text_color(rgb(t.muted)).child(choose(
            "Нет цен продажи для распределения.",
            "No asks to plot for these filters.",
        )));
    }
    body.child(div().text_xs().text_color(rgb(t.muted)).child(choose(
        "Статистика всех отфильтрованных ордеров, не только первых 100. Ранги и варианты могут различаться; уточни фильтры для точного сравнения.",
        "All filtered orders, not just the first 100. Ranks and variants may differ; refine filters for like-for-like comparison.",
    )))
}

impl Nexus {
    pub(crate) fn market_view(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let root = page(t).h_full().min_h_0().child(
            div()
                .flex()
                .flex_wrap()
                .justify_between()
                .items_center()
                .gap_3()
                .child(heading(
                    t,
                    "Маркет",
                    choose(
                        "Торговля между игроками · warframe.market",
                        "Player trading · warframe.market",
                    ),
                ))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_2()
                        .child(
                            button(t, false)
                                .id("market-platform")
                                .child(tr(format!("Платформа: {}", PLATFORMS[self.live.platform])))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.live.platform = (this.live.platform + 1) % PLATFORMS.len();
                                    this.live.orders = None;
                                    this.refresh_orders(false, cx);
                                })),
                        )
                        .child(
                            button(t, self.live.crossplay)
                                .id("market-crossplay")
                                .child("Crossplay")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.live.crossplay = !this.live.crossplay;
                                    this.live.orders = None;
                                    this.refresh_orders(false, cx);
                                })),
                        ),
                ),
        );
        let mut catalog = div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .rounded(px(8.))
                    .border_1()
                    .border_color(rgba(t.border))
                    .child(tr(self.market_input.clone())),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(t.muted))
                            .child(tr("Предметы")),
                    )
                    .child(
                        button(t, false)
                            .id("market-manifest-refresh")
                            .text_xs()
                            .child(tr(if self.live.market_loading {
                                "Загрузка…"
                            } else {
                                "Обновить"
                            }))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if !this.live.market_loading {
                                    this.refresh_manifest(true, cx);
                                }
                            })),
                    ),
            );
        let manifest_status = self
            .live
            .manifest_time
            .map(|time| {
                let stale = now().saturating_sub(time) >= 86400 || time > now() + 60;
                format!(
                    "{} · {}",
                    data_status(
                        self.live.manifest_cached,
                        stale,
                        self.live.market_loading,
                        self.live.market_error.is_some()
                    ),
                    source_age(time)
                )
            })
            .unwrap_or_else(|| {
                if self.live.market_loading {
                    choose("Загружаем каталог…", "Loading catalog…").into()
                } else if self.live.market_error.is_some() || self.startup.online == Some(false) {
                    choose(
                        "Источник не ответил; сохранённого каталога нет.",
                        "Source did not respond; no saved catalog.",
                    )
                    .into()
                } else {
                    choose("Каталог пока не загружен.", "Catalog not loaded yet.").into()
                }
            });
        catalog = catalog.child(
            div()
                .text_xs()
                .text_color(rgb(if self.live.market_error.is_some() {
                    t.accent
                } else {
                    t.muted
                }))
                .child(manifest_status),
        );
        if self.live.market_search_error.is_some() {
            catalog = catalog.child(div().text_xs().text_color(rgb(t.accent)).child(choose(
                "Не удалось выполнить локальный поиск. Повтори запрос.",
                "Local search failed. Try the search again.",
            )));
        } else if self.live.market_items.is_empty() {
            let label = if self.live.manifest_time.is_some() && !self.live.market_loading {
                choose("Нет предметов по запросу.", "No matching items.")
            } else {
                choose(
                    "Дождись загрузки каталога или обнови его.",
                    "Wait for the catalog or refresh it.",
                )
            };
            catalog = catalog.child(div().p_3().text_sm().text_color(rgb(t.muted)).child(label));
        }
        for (index, item) in self.live.market_items.iter().take(48).enumerate() {
            let item = item.clone();
            catalog = catalog.child(
                button(
                    t,
                    self.live
                        .market_item
                        .as_ref()
                        .is_some_and(|s| s.id == item.id),
                )
                .id(("market-item", index))
                .active(|el| el.opacity(0.72))
                .w_full()
                .flex()
                .items_center()
                .gap_3()
                .px_2()
                .child(self.item_image(&crate::media_ui::market_image_key(&item), 40.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(div().line_clamp(2).child(tr(
                            crate::i18n::choose(item.name(), item.english()).to_owned(),
                        )))
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(t.muted))
                                .line_clamp(1)
                                .child(item.english().to_owned()),
                        ),
                )
                .on_click(cx.listener(move |this, _, _, cx| this.market_open(item.clone(), cx))),
            );
        }
        catalog =
            catalog.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .when(self.live.market_offset > 0, |el| {
                        el.child(button(t, false).id("market-prev").child("←").on_click(
                            cx.listener(|this, _, _, cx| {
                                this.live.market_offset =
                                    this.live.market_offset.saturating_sub(48);
                                this.market_search_now(cx);
                            }),
                        ))
                    })
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(t.muted))
                            .child(tr(format!("Страница {}", self.live.market_offset / 48 + 1))),
                    )
                    .when(self.live.market_items.len() > 48, |el| {
                        el.child(button(t, false).id("market-next").child("→").on_click(
                            cx.listener(|this, _, _, cx| {
                                this.live.market_offset += 48;
                                this.market_search_now(cx);
                            }),
                        ))
                    }),
            );
        let mut details = div().flex().flex_col().gap_4().min_w_0();
        if let Some(item) = &self.live.market_item {
            let url = format!("https://warframe.market/items/{}", item.slug);
            details = details.child(
                div()
                    .flex()
                    .items_center()
                    .gap_4()
                    .child(self.item_image(&crate::media_ui::market_image_key(item), 64.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(div().text_size(px(22.)).line_height(px(28.)).child(tr(
                                crate::i18n::choose(item.name(), item.english()).to_owned(),
                            )))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(t.muted))
                                    .child(item.english().to_owned()),
                            ),
                    )
                    .child(
                        button(t, false)
                            .id("market-browser")
                            .child("↗")
                            .tooltip(|_, cx| {
                                cx.new(|_| {
                                    crate::shell_ui::NavTooltip("Открыть на warframe.market ↗")
                                })
                                .into()
                            })
                            .on_click(move |_, _, cx| cx.open_url(&url)),
                    ),
            );
            let (status, warn) = if let Some(snapshot) = &self.live.orders {
                let stale = snapshot.stale(now(), 60);
                (
                    format!(
                        "{} · {} · warframe.market",
                        data_status(
                            self.live.orders_cached,
                            stale,
                            self.live.orders_loading,
                            self.live.orders_error.is_some()
                        ),
                        source_age(snapshot.fetched_at)
                    ),
                    stale || self.live.orders_error.is_some(),
                )
            } else if self.live.orders_loading {
                (
                    choose(
                        "Запрашиваем ордера · warframe.market",
                        "Fetching orders · warframe.market",
                    )
                    .into(),
                    false,
                )
            } else if self.live.orders_error.is_some() {
                (
                    choose(
                        "Источник недоступен · сохранённых ордеров нет",
                        "Source unavailable · no saved orders",
                    )
                    .into(),
                    true,
                )
            } else {
                (
                    choose(
                        "Снимка ордеров пока нет · warframe.market",
                        "No order snapshot yet · warframe.market",
                    )
                    .into(),
                    false,
                )
            };
            details = details.child(
                div().flex().items_center().justify_between().gap_2().child(
                    div()
                        .text_xs()
                        .text_color(rgb(if warn { t.accent } else { t.muted }))
                        .child(status),
                ),
            );
            let active_filters = self
                .market_filters
                .iter()
                .filter(|input| !input.read(cx).text().trim().is_empty())
                .count();
            details = details.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div().flex().gap_1().children(
                            ["Все ордера", "Продажа", "Покупка"]
                                .into_iter()
                                .enumerate()
                                .map(|(index, label)| {
                                    tab(t, self.live.side == index)
                                        .id(("market-side", index))
                                        .child(tr(label))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.live.side = index;
                                            cx.notify();
                                        }))
                                }),
                        ),
                    )
                    .child(
                        button(t, self.market_filters_open)
                            .id("market-filters-toggle")
                            .text_xs()
                            .child(tr(format!("Фильтры · {active_filters}")))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.market_filters_open = !this.market_filters_open;
                                cx.notify();
                            })),
                    ),
            );
            details = details.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(
                        button(t, false)
                            .id("market-status")
                            .text_xs()
                            .child(tr(["Все статусы", "Онлайн + в игре", "Только в игре"]
                                [self.live.status]))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.live.status = (this.live.status + 1) % 3;
                                cx.notify();
                            })),
                    )
                    .child(
                        button(t, false)
                            .id("market-orders-refresh")
                            .text_xs()
                            .child(tr(if self.live.orders_loading {
                                "Обновление…"
                            } else {
                                "Обновить ордера"
                            }))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if !this.live.orders_loading {
                                    this.refresh_orders(true, cx);
                                }
                            })),
                    ),
            );
            if self.market_filters_open {
                details = details.child(
                    panel(t)
                        .gap_3()
                        .child(
                            div().grid().grid_cols(2).gap_3().children(
                                self.market_filters
                                    .iter()
                                    .enumerate()
                                    .map(|(index, input)| {
                                        div()
                                            .min_w_0()
                                            .flex()
                                            .flex_col()
                                            .gap_1()
                                            .child(div().text_xs().text_color(rgb(t.muted)).child(
                                                tr([
                                                    "Цена от",
                                                    "Цена до",
                                                    "Количество от",
                                                    "Ранг =",
                                                ][index]),
                                            ))
                                            .child(
                                                div()
                                                    .rounded(px(8.))
                                                    .border_1()
                                                    .border_color(rgba(t.border))
                                                    .child(tr(input.clone())),
                                            )
                                    }),
                            ),
                        )
                        .when(active_filters > 0, |el| {
                            el.child(
                                button(t, false)
                                    .id("market-clear-filters")
                                    .text_xs()
                                    .child(tr("Сбросить фильтры"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        for input in &this.market_filters {
                                            input.update(cx, |field, cx| {
                                                field.set_text(String::new(), cx)
                                            });
                                        }
                                        cx.notify();
                                    })),
                            )
                        }),
                );
            }
            if let Some(snapshot) = &self.live.orders {
                match self.order_filter() {
                    Err(error) => {
                        details = details
                            .child(div().text_sm().text_color(rgb(t.accent)).child(tr(error)))
                    }
                    Ok(filter) => {
                        let mut orders: Vec<_> = snapshot
                            .data
                            .iter()
                            .filter(|order| filter.matches(order))
                            .collect();
                        orders.sort_by(|a, b| {
                            b.side.cmp(&a.side).then_with(|| {
                                if a.side == "sell" {
                                    a.platinum.cmp(&b.platinum)
                                } else {
                                    b.platinum.cmp(&a.platinum)
                                }
                            })
                        });
                        let summary = summarize(&orders);
                        details = details.child(market_summary(t, &summary, self.compact));
                        if orders.is_empty() {
                            details = details.child(panel(t).child(choose(
                                "В этом снимке нет предложений по выбранным фильтрам.",
                                "No offers match the filters in this snapshot.",
                            )));
                        }
                        let mut table = div()
                            .flex()
                            .flex_col()
                            .border_t_1()
                            .border_color(rgba(t.border))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .px_2()
                                    .py_2()
                                    .text_xs()
                                    .text_color(rgb(t.muted))
                                    .child(div().w(px(64.)).child(tr("Ордер")))
                                    .child(div().w(px(64.)).text_right().child(tr("Платина")))
                                    .child(div().w(px(40.)).text_right().child(tr("Кол-во")))
                                    .child(div().flex_1().child(tr("Игрок")))
                                    .child(div().w(px(92.))),
                            );
                        // Keep the best asks and best bids visible even when the other side
                        // has more than 100 orders. Stats above still use every filtered row.
                        let (sell_limit, buy_limit) = if self.live.side == 0 {
                            (
                                100 - summary.buy_count.min(50),
                                100 - summary.sell_count.min(50),
                            )
                        } else {
                            (100, 100)
                        };
                        let shown: Vec<_> = orders
                            .iter()
                            .filter(|o| o.side == "sell")
                            .take(sell_limit)
                            .chain(orders.iter().filter(|o| o.side == "buy").take(buy_limit))
                            .collect();
                        for (index, order) in shown.iter().enumerate() {
                            let text = whisper(item, order);
                            let variants = format!(
                                "{}{}{}{}{}",
                                order
                                    .rank
                                    .map(|n| format!(" · ранг {n}"))
                                    .unwrap_or_default(),
                                order
                                    .subtype
                                    .as_ref()
                                    .map(|n| format!(" · {n}"))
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
                            table = table.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .px_2()
                                    .py_3()
                                    .border_b_1()
                                    .border_color(rgba((t.foreground << 8) | 0x10))
                                    .bg(rgba(if index % 2 == 0 {
                                        (t.foreground << 8) | 0x03
                                    } else {
                                        0
                                    }))
                                    .child(
                                        div()
                                            .w(px(64.))
                                            .flex_shrink_0()
                                            .text_xs()
                                            .text_color(rgb(t.muted))
                                            .child(tr(if order.side == "sell" {
                                                "Продажа"
                                            } else {
                                                "Покупка"
                                            })),
                                    )
                                    .child(
                                        div()
                                            .w(px(64.))
                                            .flex_shrink_0()
                                            .text_right()
                                            .text_color(rgb(t.accent))
                                            .child(order.platinum.to_string()),
                                    )
                                    .child(
                                        div()
                                            .w(px(40.))
                                            .flex_shrink_0()
                                            .text_right()
                                            .child(order.quantity.to_string()),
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
                                                    .text_sm()
                                                    .child(order.user.ingame_name.clone()),
                                            )
                                            .child(div().text_xs().text_color(rgb(t.muted)).child(
                                                tr(format!(
                                                    "{} · {} · за сделку {}{}",
                                                    market_status_label(&order.user.status),
                                                    order.user.platform,
                                                    order.per_trade.unwrap_or(1),
                                                    variants
                                                )),
                                            )),
                                    )
                                    .child(
                                        button(t, false)
                                            .id(("copy-whisper", index))
                                            .flex_shrink_0()
                                            .w(px(92.))
                                            .px_2()
                                            .text_xs()
                                            .child(tr("Копировать /w"))
                                            .on_click(move |_, _, cx| {
                                                cx.write_to_clipboard(
                                                    gpui::ClipboardItem::new_string(text.clone()),
                                                )
                                            }),
                                    ),
                            );
                        }
                        details = details.child(table);
                        if orders.len() > shown.len() {
                            details = details.child(
                                div().text_xs().text_color(rgb(t.muted)).child(format!(
                                    "{} {} / {}. {}",
                                    choose("Показано лучших ордеров:", "Best orders shown:"),
                                    shown.len(),
                                    orders.len(),
                                    choose(
                                        "Уточни фильтры для остальных.",
                                        "Refine filters for the rest."
                                    ),
                                )),
                            );
                        }
                        details=details.child(div().text_xs().text_color(rgb(t.muted)).child(tr("Цены выставленных ордеров, не завершённых сделок. Варианты и количество за сделку указаны в строке. Трейд доступен по правилам платформы и Crossplay.")));
                    }
                }
            } else {
                details = details.child(panel(t).child(if self.live.orders_loading {
                    choose("Загрузка предложений…", "Loading offers…")
                } else if self.live.orders_error.is_some() {
                    choose(
                        "Не удалось получить ордера. Попробуй обновить; цены неизвестны.",
                        "Could not fetch orders. Try refreshing; prices are unknown.",
                    )
                } else {
                    choose(
                        "Сохранённых ордеров нет. Нажми «Обновить ордера».",
                        "No saved orders. Select Refresh orders.",
                    )
                }));
            }
        } else {
            details=details.child(panel(t).min_h(px(216.)).justify_center().gap_4()
                .child(heading(t,"Ордера выбранного предмета","Выбери предмет в каталоге слева"))
                .child(div().text_sm().text_color(rgb(t.muted)).child(tr("Здесь появятся цены продавцов и покупателей, фильтры и готовая команда для сообщения игроку"))));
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
                        .when(!self.compact, |el| el.w(px(264.)))
                        .when(self.compact, |el| {
                            el.w_full().h(px(if self.live.market_item.is_some() {
                                144.
                            } else {
                                208.
                            }))
                        })
                        .flex_shrink_0()
                        .overflow_y_scroll()
                        .pr_3()
                        .border_r_1()
                        .border_color(rgba(t.border))
                        .child(catalog),
                )
                .child(
                    div()
                        .id(("market-orders-scroll", self.live.order_generation as usize))
                        .flex_1()
                        .min_h_0()
                        .min_w_0()
                        .overflow_y_scroll()
                        .child(details),
                ),
        )
    }
}
