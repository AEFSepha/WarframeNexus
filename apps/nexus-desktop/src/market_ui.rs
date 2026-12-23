//! Local market workspace. Unslop by Damir Sokolovsky (@heydamir), CC BY 4.0.
use crate::{
    Nexus,
    design_ui::{button, heading, metric, page, panel, tab},
    i18n::child as tr,
    live_ui::{PLATFORMS, age},
};
use gpui::{Context, Div, div, prelude::*, px, rgb, rgba};
use nexus_data_sync::live::now;
use nexus_domain::live::{summarize, whisper};
use nexus_glass::THEMES;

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
                    &format!(
                        "Публичные ордера · каталог {}",
                        self.live
                            .manifest_time
                            .map(age)
                            .unwrap_or_else(|| "ещё не загружен".into())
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
                            .on_click(
                                cx.listener(|this, _, _, cx| this.refresh_manifest(true, cx)),
                            ),
                    ),
            );
        if let Some(error) = &self.live.market_error {
            catalog = catalog.child(
                div()
                    .text_xs()
                    .text_color(rgb(t.accent))
                    .child(tr(format!("{error} · Сохранённые данные доступны ниже."))),
            );
        }
        if self.live.market_items.is_empty() {
            catalog = catalog.child(div().p_3().text_sm().text_color(rgb(t.muted)).child(tr(
                "Нет результатов. Дождитесь каталога или измените запрос.",
            )));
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
                            .on_click(cx.listener(|this, _, _, cx| this.refresh_orders(true, cx))),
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
                let stale = snapshot.stale(now(), 60);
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
                            a.side.cmp(&b.side).then_with(|| {
                                if a.side == "sell" {
                                    a.platinum.cmp(&b.platinum)
                                } else {
                                    b.platinum.cmp(&a.platinum)
                                }
                            })
                        });
                        let summary = summarize(&orders);
                        let price = |value: Option<u64>| {
                            value
                                .map(|n| format!("{n} p"))
                                .unwrap_or_else(|| "—".into())
                        };
                        details = details
                            .child(
                                div()
                                    .grid()
                                    .grid_cols(2)
                                    .gap_3()
                                    .child(metric(t, "Продажа от", price(summary.min_sell)))
                                    .child(metric(t, "Покупка до", price(summary.max_buy))),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .justify_between()
                                    .gap_2()
                                    .child(div().text_xs().text_color(rgb(t.muted)).child(tr(
                                        format!(
                                                "{} предложений · медиана продаж {} · средняя {}",
                                                summary.count,
                                                summary
                                                    .median_sell
                                                    .map(|p| format!("{p:.1} p"))
                                                    .unwrap_or_else(|| "—".into()),
                                                summary
                                                    .mean_sell
                                                    .map(|p| format!("{p:.1} p"))
                                                    .unwrap_or_else(|| "—".into())
                                            ),
                                    )))
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(rgb(if stale { t.accent } else { t.muted }))
                                            .child(tr(format!(
                                                "{} · {}",
                                                if stale {
                                                    "Кеш устарел — обновите ордера"
                                                } else {
                                                    "Снимок ордеров"
                                                },
                                                age(snapshot.fetched_at)
                                            ))),
                                    ),
                            );
                        if orders.is_empty() {
                            details = details
                                .child(panel(t).child(tr("По этим фильтрам предложений нет.")));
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
                        for (index, order) in orders.iter().take(100).enumerate() {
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
                                                    order.user.status,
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
                        if orders.len() > 100 {
                            details =
                                details.child(div().text_xs().text_color(rgb(t.muted)).child(tr(
                                    "Показаны первые 100 ордеров. Уточните фильтры для остальных.",
                                )));
                        }
                        details=details.child(div().text_xs().text_color(rgb(t.muted)).child(tr("Цены выставленных ордеров, не завершённых сделок. Варианты и количество за сделку указаны в строке. Трейд доступен по правилам платформы и Crossplay.")));
                    }
                }
            } else {
                details = details.child(panel(t).child(tr(if self.live.orders_loading {
                    "Загрузка реальных ордеров…"
                } else {
                    "Ордеров пока нет в кеше."
                })));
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
