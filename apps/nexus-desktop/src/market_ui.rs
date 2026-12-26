//! Local market workspace. Unslop by Damir Sokolovsky (@heydamir), CC BY 4.0.
use crate::{
    Nexus,
    design_ui::{accessible_button, accessible_tab, button, heading, page, panel},
    i18n::{child as tr, choose},
    live_ui::PLATFORMS,
};
use gpui::{Context, Div, div, prelude::*, px, rgb, rgba};
use nexus_data_sync::live::now;
use nexus_domain::live::{MarketItem, Order, PriceSummary, summarize, whisper};
use nexus_glass::{THEMES, Theme};

/// Deep links and catalog filters are independent. The look-ahead item (49th)
/// is not visible on the current page; a selected item there still needs a pin.
fn selected_outside_page<'a>(
    selected: Option<&'a MarketItem>,
    page: &[MarketItem],
) -> Option<&'a MarketItem> {
    selected.filter(|item| !page.iter().take(48).any(|row| row.id == item.id))
}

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

pub(crate) fn platform_label(platform: &str) -> &str {
    match platform {
        "pc" => "PC",
        "ps4" => "PlayStation",
        "xbox" => "Xbox",
        "switch" => "Switch",
        "mobile" => choose("Мобильная", "Mobile"),
        _ => platform,
    }
}

fn market_summary(t: Theme, summary: &PriceSummary, mixed_ranks: bool) -> Div {
    let quote = |label: &str, value: Option<u64>, count: usize| {
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(112.))
            .gap_1()
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(t.muted))
                    .child(label.to_owned()),
            )
            .child(
                div()
                    .text_size(px(26.))
                    .line_height(px(32.))
                    .child(price(value)),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(t.muted))
                    .child(format!("{}: {count}", choose("Предложений", "Offers"))),
            )
    };
    panel(t)
        .gap_3()
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_4()
                .child(quote(
                    choose("Купить от", "Buy from"),
                    summary.min_sell,
                    summary.sell_count,
                ))
                .child(quote(
                    choose("Продать до", "Sell up to"),
                    summary.max_buy,
                    summary.buy_count,
                )),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .items_center()
                .child(div().size(px(8.)).rounded(px(4.)).bg(rgb(
                    if summary.online_seller_count > 0 {
                        t.accent
                    } else {
                        t.muted
                    },
                )))
                .child(div().text_xs().text_color(rgb(t.muted)).child(format!(
                    "{}: {}",
                    choose("Продавцов в сети по снимку", "Online sellers in snapshot"),
                    summary.online_seller_count
                ))),
        )
        .when(mixed_ranks, |el| {
            el.child(div().text_xs().text_color(rgb(t.muted)).child(choose(
                "Выбери конкретный ранг для сопоставления цен.",
                "Choose a specific rank for comparable prices.",
            )))
        })
}

fn market_order_row(t: Theme, item: &MarketItem, order: &Order, index: usize) -> Div {
    let text = whisper(item, order);
    let mut variant = Vec::new();
    if let Some(rank) = order.rank {
        variant.push(if let Some(max) = item.max_rank() {
            format!("{} {rank}/{max}", choose("Ранг", "Rank"))
        } else {
            format!("{} {rank}", choose("Ранг", "Rank"))
        });
    } else if item.max_rank().is_some() {
        variant.push(choose("Ранг не указан", "Rank not stated").into());
    }
    if let Some(subtype) = &order.subtype {
        variant.push(subtype.clone());
    }
    if let Some(charges) = order.charges {
        variant.push(format!("{} {charges}", choose("Заряды", "Charges")));
    }
    if let Some(stars) = order.amber_stars {
        variant.push(format!("{} {stars}", choose("Янтарь", "Amber")));
    }
    if let Some(stars) = order.cyan_stars {
        variant.push(format!("{} {stars}", choose("Циан", "Cyan")));
    }
    let trade = order
        .per_trade
        .map(|n| n.to_string())
        .unwrap_or_else(|| choose("не указано", "not stated").into());
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_3()
        .px_3()
        .py_2()
        .border_b_1()
        .border_color(rgba((t.foreground << 8) | 0x10))
        .bg(rgba(if index % 2 == 0 {
            (t.foreground << 8) | 0x03
        } else {
            0
        }))
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .flex_1()
                .min_w(px(128.))
                .child(
                    div()
                        .text_sm()
                        .line_clamp(2)
                        .child(order.user.ingame_name.clone()),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_1()
                        .child(div().size(px(8.)).rounded(px(4.)).bg(rgb(
                            if matches!(order.user.status.as_str(), "ingame" | "online") {
                                t.accent
                            } else {
                                t.muted
                            },
                        )))
                        .child(div().text_xs().text_color(rgb(t.muted)).child(format!(
                            "{} · {}",
                            market_status_label(&order.user.status),
                            platform_label(&order.user.platform)
                        ))),
                )
                .child(div().text_xs().text_color(rgb(t.muted)).child(format!(
                    "{}: {} · {} {trade}",
                    if order.side == "sell" {
                        choose("В наличии", "Available")
                    } else {
                        choose("Запрошено", "Requested")
                    },
                    order.quantity,
                    choose("за сделку", "per trade"),
                )))
                .when(!variant.is_empty(), |el| {
                    el.child(div().text_xs().child(variant.join(" · ")))
                }),
        )
        .child(
            div()
                .min_w(px(76.))
                .text_right()
                .text_lg()
                .child(price(Some(order.platinum))),
        )
        .child(
            accessible_button(
                t,
                false,
                format!("copy-whisper:{}", order.id),
                choose("Копировать сообщение для игрока", "Copy message for player"),
            )
            .text_xs()
            .child(crate::shell_ui::lucide_icon("copy", t.muted, 16.))
            .child("/w")
            .tooltip(move |_, cx| {
                cx.new(|_| {
                    crate::shell_ui::ThemedTooltip(
                        choose("Копировать сообщение для игрока", "Copy message for player"),
                        t,
                    )
                })
                .into()
            })
            .on_click(move |_, _, cx| {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.clone()))
            }),
        )
}

fn market_order_group(
    t: Theme,
    item: &MarketItem,
    orders: &[&Order],
    side_index: usize,
    both: bool,
    cx: &mut Context<Nexus>,
) -> Div {
    let (side, label, order_label) = if side_index == 1 {
        (
            "sell",
            choose("Купить у продавцов", "Buy from sellers"),
            choose("Цена ↑", "Price ↑"),
        )
    } else {
        (
            "buy",
            choose("Продать покупателям", "Sell to buyers"),
            choose("Цена ↓", "Price ↓"),
        )
    };
    let total = orders.iter().filter(|o| o.side == side).count();
    let limit = if both { 8 } else { 100 };
    let rows = orders
        .iter()
        .copied()
        .filter(|o| o.side == side)
        .take(limit);
    div()
        .flex()
        .flex_col()
        .gap_2()
        .min_w_0()
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(div().text_lg().child(label))
                        .child(div().text_xs().text_color(rgb(t.muted)).child(format!(
                            "{} {} / {total} · {order_label}",
                            choose("Показано", "Showing"),
                            total.min(limit)
                        ))),
                )
                .when(both && total > limit, |el| {
                    el.child(
                        accessible_button(
                            t,
                            false,
                            ("market-all-side", side_index),
                            choose("Больше предложений", "More offers"),
                        )
                        .text_xs()
                        .child(choose("Ещё предложения", "More offers"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.live.side = side_index;
                            this.live.market_order_scroll.set_offset(Default::default());
                            cx.notify();
                        })),
                    )
                }),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .border_t_1()
                .border_color(rgba(t.border))
                .children(
                    rows.enumerate()
                        .map(|(index, order)| market_order_row(t, item, order, index)),
                )
                .when(total == 0, |el| {
                    el.child(div().p_3().text_sm().text_color(rgb(t.muted)).child(choose(
                        "Нет предложений в этом снимке по выбранным фильтрам.",
                        "No matching offers in this snapshot.",
                    )))
                }),
        )
        .when(!both && total > limit, |el| {
            el.child(div().text_xs().text_color(rgb(t.muted)).child(choose(
                "Показаны 100 лучших предложений. Уточни фильтры для остальных.",
                "Showing the best 100 offers. Refine filters for the rest.",
            )))
        })
}

fn market_distribution(t: Theme, summary: &PriceSummary) -> Div {
    let mut body = panel(t).gap_2();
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
        "Статистика всех отфильтрованных ордеров снимка, включая скрытые строки. Ранги и варианты могут различаться; уточни фильтры для точного сравнения.",
        "All matching orders in the snapshot, including hidden rows. Ranks and variants may differ; refine filters for like-for-like comparison.",
    )))
}

impl Nexus {
    pub(crate) fn market_view(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let root = page(t)
            .h_full()
            .min_h_0()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_between()
                    .items_center()
                    .gap_3()
                    .child(if self.compact {
                        div()
                            .flex()
                            .gap_2()
                            .items_center()
                            .when(self.live.market_item.is_some(), |el| {
                                el.child(
                                    button(t, false)
                                        .id("market-back-to-catalog")
                                        .aria_label(choose("К каталогу", "Back to catalog"))
                                        .child(crate::shell_ui::lucide_icon(
                                            "arrow-left",
                                            t.muted,
                                            16.,
                                        ))
                                        .child(choose("Каталог", "Catalog"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.live.market_item = None;
                                            this.live.orders = None;
                                            this.live.order_generation += 1;
                                            this.live.orders_loading = false;
                                            this.live.orders_error = None;
                                            cx.notify();
                                        })),
                                )
                            })
                            .child(div().text_xl().child(choose("Маркет", "Market")))
                    } else {
                        heading(
                            t,
                            "Маркет",
                            choose(
                                "Торговля между игроками · warframe.market",
                                "Player trading · warframe.market",
                            ),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .child(
                                accessible_button(
                                    t,
                                    false,
                                    "market-platform",
                                    choose("Выбрать платформу", "Choose platform"),
                                )
                                .aria_expanded(self.live.market_platform_open)
                                .child(format!(
                                    "{}: {} {}",
                                    choose("Платформа", "Platform"),
                                    platform_label(PLATFORMS[self.live.platform]),
                                    if self.live.market_platform_open {
                                        "↑"
                                    } else {
                                        "↓"
                                    }
                                ))
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.live.market_platform_open =
                                            !this.live.market_platform_open;
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                button(t, self.live.crossplay)
                                    .id("market-crossplay")
                                    .aria_selected(self.live.crossplay)
                                    .child(if self.live.crossplay {
                                        choose("Кроссплей: вкл.", "Crossplay: on")
                                    } else {
                                        choose("Кроссплей: выкл.", "Crossplay: off")
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.live.crossplay = !this.live.crossplay;
                                        this.live.orders = None;
                                        this.refresh_orders(false, cx);
                                    })),
                            ),
                    ),
            )
            .when(self.live.market_platform_open, |el| {
                el.child(
                    div()
                        .id("market-platform-options")
                        .flex()
                        .flex_wrap()
                        .gap_1()
                        .p_2()
                        .rounded(px(8.))
                        .border_1()
                        .border_color(rgba(t.border))
                        .children(PLATFORMS.iter().enumerate().map(|(index, platform)| {
                            accessible_button(
                                t,
                                self.live.platform == index,
                                ("market-platform-option", index),
                                platform_label(platform),
                            )
                            .child(platform_label(platform).to_owned())
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.live.market_platform_open = false;
                                    if this.live.platform != index {
                                        this.live.platform = index;
                                        this.live.orders = None;
                                        this.refresh_orders(false, cx);
                                    }
                                    cx.notify();
                                },
                            ))
                        })),
                )
            });
        let mut catalog = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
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
                .h(px(32.))
                .line_clamp(2)
                .child(manifest_status),
        );
        let search_message = if self.live.market_searching {
            choose("Поиск…", "Searching…")
        } else if self.live.market_search_error.is_some() {
            choose(
                "Ошибка поиска; повтори запрос.",
                "Search failed; try again.",
            )
        } else if self.live.market_items.is_empty() {
            if self.live.manifest_time.is_some() && !self.live.market_loading {
                choose("Нет предметов по запросу.", "No matching items.")
            } else {
                choose("Ожидаем каталог.", "Waiting for catalog.")
            }
        } else {
            choose("Предметы каталога", "Catalogue items")
        };
        catalog = catalog.child(
            div()
                .h(px(20.))
                .text_xs()
                .line_clamp(1)
                .text_color(rgb(if self.live.market_search_error.is_some() {
                    t.accent
                } else {
                    t.muted
                }))
                .child(search_message),
        );
        // The narrow detail route doesn't render the catalogue at all. The
        // scroll handle measures only the actual result rows, never its header.
        const ROW_HEIGHT: f32 = 76.;
        const ROW_GAP: f32 = 8.;
        let count = if self.compact && self.live.market_item.is_some() {
            0
        } else {
            self.live.market_items.len().min(48)
        };
        if !self.compact
            && let Some(item) =
                selected_outside_page(self.live.market_item.as_ref(), &self.live.market_items)
        {
            catalog = catalog.child(
                div()
                    .flex_shrink_0()
                    .h(px(66.))
                    .w_full()
                    .rounded(px(8.))
                    .border_1()
                    .border_color(rgba((t.accent << 8) | 0x77))
                    .bg(rgba((t.accent << 8) | 0x0b))
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .child(self.item_image(&crate::media_ui::market_image_key(item), 36.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(t.accent))
                                    .line_clamp(1)
                                    .child(choose("Выбран вне списка", "Selected outside results")),
                            )
                            .child(
                                div()
                                    .line_clamp(2)
                                    .child(choose(item.name(), item.english()).to_owned()),
                            ),
                    ),
            );
        }
        let artwork = crate::media_ui::ArtworkWindow::for_scroll(
            count,
            1,
            ROW_HEIGHT,
            ROW_GAP,
            &self.live.market_list_scroll,
            480.,
        );
        let mut rows = div()
            .id("market-list-scroll")
            .flex()
            .flex_col()
            .gap(px(ROW_GAP))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.live.market_list_scroll);
        if self.live.market_searching && (!self.compact || self.live.market_item.is_none()) {
            rows = rows.children((0..6).map(|_| {
                div()
                    .h(px(ROW_HEIGHT))
                    .flex_shrink_0()
                    .flex()
                    .gap_3()
                    .items_center()
                    .p_2()
                    .rounded(px(8.))
                    .border_1()
                    .border_color(rgba(t.border))
                    .child(
                        div()
                            .size(px(40.))
                            .rounded(px(6.))
                            .bg(rgba((t.foreground << 8) | 0x09)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(
                                div()
                                    .w(gpui::relative(0.65))
                                    .h(px(12.))
                                    .rounded(px(4.))
                                    .bg(rgba((t.foreground << 8) | 0x09)),
                            )
                            .child(
                                div()
                                    .w(gpui::relative(0.4))
                                    .h(px(9.))
                                    .rounded(px(3.))
                                    .bg(rgba((t.foreground << 8) | 0x06)),
                            ),
                    )
            }));
        }
        for (index, item) in self.live.market_items.iter().take(count).enumerate() {
            let item = item.clone();
            rows = rows.child(
                button(
                    t,
                    self.live
                        .market_item
                        .as_ref()
                        .is_some_and(|s| s.id == item.id),
                )
                .id(format!("market-item:{}", item.id))
                .h(px(ROW_HEIGHT))
                .flex_shrink_0()
                .overflow_hidden()
                .active(|el| el.opacity(0.72))
                .w_full()
                .flex()
                .items_center()
                .gap_3()
                .px_2()
                .child(self.item_image_if_visible(
                    &crate::media_ui::market_image_key(&item),
                    40.,
                    artwork.rank(index),
                ))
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
                        .when(
                            !crate::i18n::is_english() && item.name() != item.english(),
                            |el| {
                                el.child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(t.muted))
                                        .line_clamp(1)
                                        .child(item.english().to_owned()),
                                )
                            },
                        ),
                )
                .on_click(cx.listener(move |this, _, _, cx| this.market_open(item.clone(), cx))),
            );
        }
        catalog = catalog.child(rows);
        catalog = catalog.child(
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    if !self.live.market_searching && self.live.market_offset > 0 {
                        button(t, false)
                            .id("market-prev")
                            .aria_label(choose("Назад", "Previous"))
                            .child("←")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.live.market_offset =
                                    this.live.market_offset.saturating_sub(48);
                                this.market_search_now(cx);
                            }))
                    } else {
                        button(t, false)
                            .id("market-prev")
                            .tab_stop(false)
                            .opacity(0.42)
                            .child("←")
                    },
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(t.muted))
                        .child(tr(format!("Страница {}", self.live.market_offset / 48 + 1))),
                )
                .child(
                    if !self.live.market_searching && self.live.market_items.len() > 48 {
                        button(t, false)
                            .id("market-next")
                            .aria_label(choose("Далее", "Next"))
                            .child("→")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.live.market_offset += 48;
                                this.market_search_now(cx);
                            }))
                    } else {
                        button(t, false)
                            .id("market-next")
                            .tab_stop(false)
                            .opacity(0.42)
                            .child("→")
                    },
                ),
        );
        let mut details = div().flex().flex_col().gap_4().min_w_0();
        if let Some(item) = &self.live.market_item {
            let url = format!("https://warframe.market/items/{}", item.slug);
            if item.is_set_listing() {
                details = details.child(div().text_xs().text_color(rgb(t.muted)).child(choose(
                    "Это комплект деталей или чертежей, а не готовый предмет.",
                    "This is a set of components or blueprints, not a finished item.",
                )));
            }
            details = details.child(
                div()
                    .flex()
                    .items_center()
                    .gap_4()
                    .h(px(if self.compact { 64. } else { 80. }))
                    .flex_shrink_0()
                    .child(self.item_image(
                        &crate::media_ui::market_image_key(item),
                        if self.compact { 48. } else { 64. },
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_size(px(if self.compact { 20. } else { 22. }))
                                    .line_height(px(24.))
                                    .line_clamp(2)
                                    .child(tr(
                                        crate::i18n::choose(item.name(), item.english()).to_owned()
                                    )),
                            )
                            .when(
                                !crate::i18n::is_english() && item.name() != item.english(),
                                |el| {
                                    el.child(
                                        div()
                                            .text_xs()
                                            .text_color(rgb(t.muted))
                                            .child(item.english().to_owned()),
                                    )
                                },
                            ),
                    )
                    .child(
                        button(t, false)
                            .id("market-browser")
                            .role(gpui::Role::Button)
                            .aria_label(choose(
                                "Открыть на warframe.market",
                                "Open on warframe.market",
                            ))
                            .child(crate::shell_ui::lucide_icon("external-link", t.muted, 16.))
                            .tooltip(move |_, cx| {
                                cx.new(|_| {
                                    crate::shell_ui::ThemedTooltip(
                                        choose(
                                            "Открыть на warframe.market",
                                            "Open on warframe.market",
                                        ),
                                        t,
                                    )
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
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .min_h(px(24.))
                    .flex_shrink_0()
                    .child(
                        div()
                            .text_xs()
                            .line_clamp(2)
                            .text_color(rgb(if warn { t.accent } else { t.muted }))
                            .child(status),
                    ),
            );
            let active_filters = self
                .live
                .filter_values
                .iter()
                .filter(|value| !value.trim().is_empty())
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
                            [
                                choose("Все ордера", "All orders"),
                                choose("Купить", "Buy"),
                                choose("Продать", "Sell"),
                            ]
                            .into_iter()
                            .enumerate()
                            .map(|(index, label)| {
                                accessible_tab(
                                    t,
                                    self.live.side == index,
                                    ("market-side", index),
                                    label,
                                )
                                .child(label)
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.live.side = index;
                                        this.live
                                            .market_order_scroll
                                            .set_offset(Default::default());
                                        cx.notify();
                                    },
                                ))
                            }),
                        ),
                    )
                    .child(
                        accessible_button(
                            t,
                            self.market_filters_open,
                            "market-filters-toggle",
                            choose("Фильтры", "Filters"),
                        )
                        .aria_expanded(self.market_filters_open)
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
                        div().flex().flex_wrap().gap_1().children(
                            [
                                choose("Все статусы", "All statuses"),
                                choose("В сети и в игре", "Online and in game"),
                                choose("В игре", "In game"),
                            ]
                            .into_iter()
                            .enumerate()
                            .map(|(index, label)| {
                                accessible_button(
                                    t,
                                    self.live.status == index,
                                    ("market-status", index),
                                    label,
                                )
                                .text_xs()
                                .child(label)
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.live.status = index;
                                        this.live
                                            .market_order_scroll
                                            .set_offset(Default::default());
                                        cx.notify();
                                    },
                                ))
                            }),
                        ),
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
            if let Some(max_rank) = item.max_rank() {
                let current = item.rank_filter(&self.live.filter_values[3]);
                details = details.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(t.muted))
                                .child(choose("Ранг", "Rank")),
                        )
                        .children(
                            [
                                (None, choose("Все ранги", "All ranks").to_owned()),
                                (
                                    Some(0),
                                    choose("0 · Без прокачки", "0 · Unranked").to_owned(),
                                ),
                                (
                                    Some(max_rank),
                                    format!("{max_rank} · {}", choose("Макс. ранг", "Max rank")),
                                ),
                            ]
                            .into_iter()
                            .enumerate()
                            .map(|(index, (rank, label))| {
                                accessible_button(
                                    t,
                                    current == Ok(rank),
                                    ("market-rank-quick", index),
                                    label.clone(),
                                )
                                .text_xs()
                                .child(label)
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        let value = rank.map(|n| n.to_string()).unwrap_or_default();
                                        this.set_market_filter_value(3, value, cx);
                                    },
                                ))
                            }),
                        ),
                );
            }
            if self.market_filters_open {
                details = details.child(
                    panel(t)
                        .gap_3()
                        .child(
                            div().grid().grid_cols(2).gap_3().children(
                                self.market_filters
                                    .iter()
                                    .take(if item.max_rank().is_some() { 4 } else { 3 })
                                    .enumerate()
                                    .map(|(index, input)| {
                                        div()
                                            .min_w_0()
                                            .flex()
                                            .flex_col()
                                            .gap_1()
                                            .child(div().text_xs().text_color(rgb(t.muted)).child(
                                                [
                                                    choose("Цена от, пл.", "Min price, p"),
                                                    choose("Цена до, пл.", "Max price, p"),
                                                    choose("Количество от", "Min quantity"),
                                                    choose("Точный ранг", "Exact rank"),
                                                ][index],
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
                        .when(
                            active_filters > 0 || self.live.status != 0 || self.live.side != 0,
                            |el| {
                                el.child(
                                    button(t, false)
                                        .id("market-clear-filters")
                                        .text_xs()
                                        .child(choose("Сбросить фильтры", "Reset filters"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.live.status = 0;
                                            this.live.side = 0;
                                            for index in 0..this.market_filters.len() {
                                                this.set_market_filter_value(
                                                    index,
                                                    String::new(),
                                                    cx,
                                                );
                                            }
                                            cx.notify();
                                        })),
                                )
                            },
                        ),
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
                            let availability = |o: &Order| match o.user.status.as_str() {
                                "ingame" => 0,
                                "online" => 1,
                                "offline" => 2,
                                _ => 3,
                            };
                            b.side
                                .cmp(&a.side)
                                .then_with(|| {
                                    if a.side == "sell" {
                                        a.platinum.cmp(&b.platinum)
                                    } else {
                                        b.platinum.cmp(&a.platinum)
                                    }
                                })
                                .then_with(|| availability(a).cmp(&availability(b)))
                                .then_with(|| b.quantity.cmp(&a.quantity))
                                .then_with(|| a.id.cmp(&b.id))
                        });
                        let summary = summarize(&orders);
                        if !orders.is_empty() {
                            details = details.child(market_summary(
                                t,
                                &summary,
                                filter.rank.is_none() && item.max_rank().is_some(),
                            ));
                        }
                        if orders.is_empty() {
                            details = details.child(panel(t).child(choose(
                                "В этом снимке нет предложений по выбранным фильтрам.",
                                "No offers match the filters in this snapshot.",
                            )));
                        } else {
                            // Present a short, ordered preview of each side. Clicking a side
                            // reveals up to 100 offers without pushing the other preview down.
                            if self.live.side != 2 {
                                details = details.child(market_order_group(
                                    t,
                                    item,
                                    &orders,
                                    1,
                                    self.live.side == 0,
                                    cx,
                                ));
                            }
                            if self.live.side != 1 {
                                details = details.child(market_order_group(
                                    t,
                                    item,
                                    &orders,
                                    2,
                                    self.live.side == 0,
                                    cx,
                                ));
                            }
                            if summary.sell_count > 0 {
                                details = details.child(market_distribution(t, &summary));
                            }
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
            details = details.child(panel(t).gap_2().child(heading(
                t,
                "Предложения Market",
                "Выбери предмет слева, чтобы увидеть цены продавцов и покупателей",
            )));
        }
        // A narrow window has room for either a catalog or full order details,
        // not two vertically clipped scroll regions. Preserve the search and page.
        if self.compact {
            if self.live.market_item.is_some() {
                return root.child(
                    div()
                        .id(("market-orders-scroll", self.live.order_generation as usize))
                        .flex_1()
                        .min_h_0()
                        .min_w_0()
                        .overflow_y_scroll()
                        .track_scroll(&self.live.market_order_scroll)
                        .child(details),
                );
            }
            return root.child(
                div()
                    .id("market-catalogue")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .child(catalog),
            );
        }
        root.child(
            div()
                .flex()
                .flex_1()
                .min_h_0()
                .gap_4()
                .child(
                    div()
                        .id("market-catalogue")
                        .w(px(264.))
                        .flex()
                        .flex_col()
                        .min_h_0()
                        .flex_shrink_0()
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
                        .track_scroll(&self.live.market_order_scroll)
                        .child(details),
                ),
        )
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn deep_link_pin_uses_exact_visible_listing_identity() {
        let listing = |id: &str| {
            serde_json::from_value::<nexus_domain::live::MarketItem>(serde_json::json!({"id":id,"slug":"test","gameRef":"","i18n":{"en":{"name":"Same name"}}})).unwrap()
        };
        let selected = listing("same-name-distinct-id");
        let matches = vec![listing("different-id")];
        assert_eq!(
            super::selected_outside_page(Some(&selected), &matches).map(|i| i.id.as_str()),
            Some("same-name-distinct-id")
        );
        assert!(
            super::selected_outside_page(Some(&selected), std::slice::from_ref(&selected))
                .is_none()
        );
        let mut page: Vec<_> = (0..48).map(|n| listing(&n.to_string())).collect();
        page.push(selected.clone());
        assert!(super::selected_outside_page(Some(&selected), &page).is_some());
        assert!(super::selected_outside_page(None, &page).is_none());
    }
}
