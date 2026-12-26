//! Planner dependency chain and bounded, explicit Market estimates.
//! Presentation follows the existing Umbra Glass/Unslop components.
use crate::{
    Nexus,
    design_ui::{button, panel},
    i18n::{child as tr, choose},
    live_ui::PLATFORMS,
};
use gpui::{Context, Div, SharedString, div, prelude::*, px, rgb, rgba};
use nexus_data_sync::{
    Command,
    live::{LiveCommand, now},
};
use nexus_database::profile::CREDITS;
use nexus_domain::{
    acquisition,
    planner_market::{PAGE_SIZE, PlannerQuote},
    profile::{Need, ProfileView},
};
use nexus_glass::THEMES;

fn generic_component(name: &str, english: bool) -> Option<&'static str> {
    Some(match name.trim().to_lowercase().as_str() {
        "blueprint" | "чертёж" | "чертеж" => {
            if english {
                "Blueprint"
            } else {
                "Чертёж"
            }
        }
        "chassis" | "каркас" => {
            if english {
                "Chassis"
            } else {
                "Каркас"
            }
        }
        "neuroptics" | "нейрооптика" => {
            if english {
                "Neuroptics"
            } else {
                "Нейрооптика"
            }
        }
        "systems" | "system" | "система" | "системы" => {
            if english {
                "Systems"
            } else {
                "Система"
            }
        }
        _ => return None,
    })
}

pub(crate) fn planner_item_label(view: &ProfileView, id: &str) -> String {
    let name = view.recipes.get(id).map(|r| r.name.as_str()).unwrap_or(id);
    let Some(component) = generic_component(name, crate::i18n::is_english()) else {
        return crate::i18n::item_label(id, name);
    };
    // Only attach a parent if the current plan really uses this exact component ID.
    let mut parents = std::collections::BTreeSet::new();
    for plan in &view.plan.goals {
        for need in &plan.needs {
            if let Some(recipe) = view.recipes.get(&need.id)
                && recipe
                    .ingredients
                    .iter()
                    .any(|ingredient| ingredient.id == id)
                && recipe.name != name
            {
                parents.insert(crate::i18n::item_label(&need.id, &recipe.name));
            }
        }
    }
    if parents.is_empty() {
        return component.to_owned();
    }
    let mut label = parents
        .iter()
        .take(2)
        .cloned()
        .collect::<Vec<_>>()
        .join(" / ");
    if parents.len() > 2 {
        label.push_str(&format!(" +{}", parents.len() - 2));
    }
    format!("{label} · {component}")
}

pub(crate) fn page_offset(count: usize, offset: usize) -> usize {
    offset.min(count.saturating_sub(1) / PAGE_SIZE * PAGE_SIZE)
}

impl Nexus {
    fn current_planner_quote(&self, id: &str, quantity: u64) -> Option<&PlannerQuote> {
        if self.profile.planner_quote_context != Some((self.live.platform, self.live.crossplay)) {
            return None;
        }
        self.profile
            .planner_quotes
            .get(id)
            .filter(|q| q.estimate.requested == quantity)
    }

    fn refresh_planner_prices(&mut self, cx: &mut Context<Self>) {
        if self.profile.planner_quote_pending {
            return;
        }
        let Some(view) = &self.profile.view else {
            return;
        };
        let offset = page_offset(view.plan.missing.len(), self.profile.planner_offset);
        let requests: Vec<_> = view
            .plan
            .missing
            .iter()
            .skip(offset)
            .take(PAGE_SIZE)
            .filter(|(id, _)| id.as_str() != CREDITS)
            .map(|(id, quantity)| (id.clone(), *quantity))
            .collect();
        if requests.is_empty() {
            return;
        }
        let context = (self.live.platform, self.live.crossplay);
        if self.profile.planner_quote_context != Some(context) {
            self.profile.planner_quotes.clear();
            self.profile.planner_quote_context = Some(context);
        }
        self.profile.planner_quote_generation += 1;
        self.profile.planner_quote_pending = self
            .core
            .commands
            .send(Command::Live(LiveCommand::PlannerPrices {
                generation: self.profile.planner_quote_generation,
                requests,
                platform: PLATFORMS[context.0].into(),
                crossplay: context.1,
            }))
            .is_ok();
        if !self.profile.planner_quote_pending {
            self.profile.error =
                Some(choose("Служба Market недоступна.", "Market service unavailable.").into());
        }
        cx.notify();
    }

    pub(crate) fn planner_shopping_view(&self, view: &ProfileView, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let count = view.plan.missing.len();
        let offset = page_offset(count, self.profile.planner_offset);
        let rows: Vec<_> = view
            .plan
            .missing
            .iter()
            .skip(offset)
            .take(PAGE_SIZE)
            .collect();
        let quoted: Vec<_> = rows
            .iter()
            .filter(|(id, _)| id.as_str() != CREDITS)
            .filter_map(|(id, q)| self.current_planner_quote(id, **q))
            .filter(|q| q.fetched_at.is_some() && q.estimate.covered == q.estimate.requested)
            .collect();
        // Sum only freshly available complete quotes. Missing, stale, and partial
        // quotes are never silently converted into a complete purchase total.
        let tradable_rows = rows.iter().filter(|(id, _)| id.as_str() != CREDITS).count();
        let fresh: Vec<_> = quoted
            .iter()
            .filter(|q| {
                q.fetched_at
                    .is_some_and(|at| (0..60).contains(&now().saturating_sub(at)))
                    && q.error.is_none()
            })
            .collect();
        let subtotal = fresh
            .iter()
            .try_fold(0_u128, |sum, q| sum.checked_add(q.estimate.platinum));
        let mut root = panel(t)
            .p_3()
            .gap_3()
            .child(
                div()
                    .text_lg()
                    .child(choose("Нужно получить", "Still needed")),
            )
            .child(div().text_xs().text_color(rgb(t.muted)).child(format!(
                "{} {count}",
                choose("Видов конечных требований:", "Distinct final requirements:")
            )));
        if rows.is_empty() {
            return root.child(div().text_sm().child(choose(
                "Нет недостающих конечных требований для рассчитанных целей.",
                "No missing final requirements for calculated goals.",
            )));
        }
        if tradable_rows > 0 {
            root = root.child(div().flex().flex_col().gap_1()
                .child(button(t, false).id("planner-prices")
                    .child(if self.profile.planner_quote_pending { choose("Считаем…", "Estimating…") } else { choose("Оценить покупку · Market", "Estimate purchase · Market") })
                    .on_click(cx.listener(|this, _, _, cx| this.refresh_planner_prices(cx))))
                .child(div().text_xs().text_color(rgb(t.muted)).child(format!("{} · Crossplay {} · {}", PLATFORMS[self.live.platform], if self.live.crossplay { choose("вкл.", "on") } else { choose("выкл.", "off") }, choose("только эта страница", "this page only"))))
                .when_some(subtotal.filter(|_| !fresh.is_empty()), |d, subtotal| d.child(div().text_sm().text_color(rgb(t.accent)).child(format!("{} {subtotal} {} · {}/{}", if fresh.len()==tradable_rows {choose("Оценка страницы:", "Page estimate:")} else {choose("Частичная оценка:", "Partial estimate:")}, choose("пл.", "plat"), fresh.len(), tradable_rows))))
                .child(div().text_xs().text_color(rgb(t.muted)).child(choose("По онлайн-ордерам продажи за 1 шт., без вариантов и рангов. Не гарантия сделки, неизвестные цены не включены.", "Single-unit online sell orders, without variants or ranks. Not a guaranteed trade; unknown prices excluded."))));
        }
        for (index, (id, qty)) in rows.into_iter().enumerate() {
            let known = view.recipes.get(id).is_some_and(|r| r.known);
            let name = planner_item_label(view, id);
            let owned_id = id.clone();
            let detail_id = id.clone();
            let item_key = id.as_str();
            let mut row = div()
                .flex()
                .flex_col()
                .gap_2()
                .pt_2()
                .border_t_1()
                .border_color(rgba(t.border))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(self.item_image(item_key, 36.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_sm()
                                .line_clamp(2)
                                .child(tr(name)),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(rgb(t.accent))
                                .child(format!("×{qty}")),
                        ),
                );
            if item_key == CREDITS {
                row = row.child(div().text_xs().text_color(rgb(t.muted)).child(choose(
                    "Кредиты не оцениваются в платине.",
                    "Credits are not priced in platinum.",
                )));
            } else {
                row = row.child(self.planner_source_preview(view, item_key));
                if let Some(q) = self.current_planner_quote(item_key, *qty) {
                    let mut prices = div().flex().flex_col().gap_1();
                    let status = if q.market.is_none() && q.error.is_some() {
                        choose("Каталог Market недоступен", "Market catalogue unavailable")
                            .to_owned()
                    } else if q.market.is_none() {
                        choose("Нет точной связи с Market", "No exact Market link").to_owned()
                    } else if q.fetched_at.is_none() {
                        choose("Котировка недоступна", "No quote available").to_owned()
                    } else if q.estimate.covered == 0 {
                        choose("Нет подходящих ордеров", "No eligible sell orders").to_owned()
                    } else if q.estimate.covered < q.estimate.requested {
                        format!(
                            "{} {} / {} · {} {}",
                            choose("Частично:", "Partial:"),
                            q.estimate.covered,
                            q.estimate.requested,
                            q.estimate.platinum,
                            choose("пл.", "plat")
                        )
                    } else {
                        format!("≈ {} {}", q.estimate.platinum, choose("пл.", "plat"))
                    };
                    prices = prices.child(div().text_sm().text_color(rgb(t.accent)).child(status));
                    if let Some(at) = q.fetched_at {
                        let age = now().saturating_sub(at).max(0);
                        prices =
                            prices.child(div().text_xs().text_color(rgb(t.muted)).child(format!(
                                "Warframe Market · {} {} {}",
                                if age >= 60 || at > now() {
                                    choose("сохранено", "cached")
                                } else {
                                    choose("снимок", "snapshot")
                                },
                                age,
                                choose("с назад", "sec ago")
                            )));
                    }
                    if q.error.is_some() {
                        prices = prices.child(div().text_xs().text_color(rgb(t.muted)).child(
                            choose("Обновление Market не удалось.", "Market refresh failed."),
                        ));
                    }
                    if let Some(market) = &q.market {
                        let market = market.clone();
                        prices = prices.child(
                            button(t, false)
                                .id(("planner-market", index))
                                .text_xs()
                                .child(choose("Ордера →", "Orders →"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.market_open(market.clone(), cx)
                                })),
                        );
                    }
                    row = row.child(prices);
                }
            }
            row = row.child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_1()
                    .child(
                        button(t, false)
                            .id(("planner-own", index))
                            .text_xs()
                            .child(choose("Учесть запас", "Record stock"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_owned(owned_id.clone(), cx)
                            })),
                    )
                    .when(known && item_key != CREDITS, |d| {
                        d.child(
                            button(t, false)
                                .id(("planner-source-link", index))
                                .text_xs()
                                .child(choose("Где добыть →", "Where to get →"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_full_item(detail_id.clone(), cx);
                                    this.core.detail_tab = 1;
                                })),
                        )
                    }),
            );
            root = root.child(row);
        }
        root.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .when(offset > 0, |d| {
                    d.child(
                        button(t, false)
                            .id("planner-prev")
                            .child("←")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.profile.planner_offset = offset.saturating_sub(PAGE_SIZE);
                                cx.notify();
                            })),
                    )
                })
                .child(div().text_xs().text_color(rgb(t.muted)).child(format!(
                    "{}–{} / {count}",
                    offset + 1,
                    (offset + PAGE_SIZE).min(count)
                )))
                .when(offset + PAGE_SIZE < count, |d| {
                    d.child(
                        button(t, false)
                            .id("planner-next")
                            .child("→")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.profile.planner_offset = offset + PAGE_SIZE;
                                cx.notify();
                            })),
                    )
                }),
        )
    }

    fn planner_source_preview(&self, view: &ProfileView, id: &str) -> Div {
        use crate::acquisition_ui::{
            guidance_text, resource_chance, source_detail, source_location, source_scope,
        };
        let t = THEMES[self.theme];
        let mut d = div()
            .flex()
            .flex_col()
            .gap_1()
            .text_xs()
            .text_color(rgb(t.muted));
        let guidance = view.planner_resource_guidance.get(id);
        if let Some(guidance) = guidance {
            d = d
                .child(
                    div()
                        .text_color(rgb(t.foreground))
                        .child(if guidance.blueprint_vendor {
                            choose("Чертёж · место покупки", "Blueprint vendor")
                        } else {
                            if guidance.official_reference.is_some() {
                                choose("Где добыть · справка DE", "Acquisition · DE reference")
                            } else {
                                choose(
                                    "Где добыть · описание игры",
                                    "Acquisition · in-game description",
                                )
                            }
                        }),
                )
                .child(div().child(guidance_text(guidance)))
                .child(choose(
                    "Точный шанс для этого способа не указан",
                    "No exact chance stated for this method",
                ));
        }
        if let Some(sources) = view.planner_sources.get(id) {
            if let Some((at, legacy)) = view.planner_source_times.get(id) {
                d = d.child(div().pt_1().child(format!(
                    "{}: {}",
                    if *legacy {
                        choose(
                            "Прежний сохранённый индекс DE/WFCD",
                            "Previous cached DE/WFCD index",
                        )
                    } else {
                        choose("Снимок таблиц DE/WFCD", "DE/WFCD table snapshot")
                    },
                    nexus_domain::foundry::utc(*at)
                )));
            } else {
                d = d.child(div().pt_1().child(choose(
                    "Сохранённые данные каталога WFCD",
                    "Cached WFCD catalogue data",
                )));
                if let Some(at) = self.core.stats.last_sync {
                    d = d.child(format!(
                        "{}: {}",
                        choose("Последняя синхронизация каталога", "Last catalogue sync"),
                        nexus_domain::foundry::utc(at)
                    ));
                }
            }
            // Keep at most two rows in the shopping page; the detail card has all.
            // Include the stage / scope so percentages from different reward rolls
            // do not look like a single global resource chance.
            for source in sources.iter().take(2) {
                let chance = if guidance.is_some() || view.planner_source_times.contains_key(id) {
                    resource_chance(source)
                } else {
                    acquisition::percent(source.chance)
                };
                d = d
                    .child(
                        div()
                            .pt_1()
                            .child(format!("{} · {}", source_location(source), chance)),
                    )
                    .child(div().child(format!(
                        "{}: {}",
                        choose("Награда", "Reward"),
                        source.reward
                    )))
                    .child(div().child(source_scope(source)));
                let detail = source_detail(source);
                if !detail.is_empty() {
                    d = d.child(div().child(detail));
                }
            }
        } else if guidance.is_none() {
            d = d.child(choose(
                "Нет точных данных о добыче в каталоге",
                "No exact acquisition data in catalogue",
            ));
        }
        d
    }

    pub(crate) fn planner_need_row(
        &self,
        view: &ProfileView,
        goal: i64,
        index: usize,
        need: &Need,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = THEMES[self.theme];
        let name = planner_item_label(view, &need.id);
        let known = view.recipes.get(&need.id).is_some_and(|r| r.known);
        let id = need.id.clone();
        let detail_tab = if need.leaf { 1 } else { 2 };
        let units = [
            (choose("Нужно", "Need"), need.requested),
            (choose("Из запаса", "Reserved"), need.reserved),
            (choose("Из партий", "Projected"), need.projected),
            (
                if need.leaf {
                    choose("Не хватает", "Missing")
                } else {
                    choose("Создать", "To craft")
                },
                need.missing,
            ),
        ];
        div()
            .pl(px((need.depth.min(8) * 9) as f32))
            .flex()
            .flex_col()
            .gap_1()
            .py_2()
            .border_t_1()
            .border_color(rgba(t.border))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().text_color(rgb(t.muted)).child(if need.missing == 0 {
                        "✓"
                    } else if need.depth > 0 {
                        "↳"
                    } else {
                        "◇"
                    }))
                    .child(div().flex_1().min_w_0().text_sm().child(tr(name)))
                    .when(known && id != CREDITS, |d| {
                        d.child(
                            button(t, false)
                                .id(SharedString::from(format!("planner-need-{goal}-{index}")))
                                .text_xs()
                                .child(if need.leaf {
                                    choose("Где добыть →", "Where to get →")
                                } else {
                                    choose("Рецепт →", "Recipe →")
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_full_item(id.clone(), cx);
                                    this.core.detail_tab = detail_tab;
                                })),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .children(units.into_iter().enumerate().map(|(i, (label, q))| {
                        div()
                            .min_w(px(75.))
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(div().text_xs().text_color(rgb(t.muted)).child(label))
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(rgb(if i == 3 && q > 0 {
                                        t.accent
                                    } else {
                                        t.foreground
                                    }))
                                    .child(q.to_string()),
                            )
                    })),
            )
            .when(need.reused, |d| {
                d.child(
                    div()
                        .text_xs()
                        .text_color(rgb(t.muted))
                        .child(choose("Повторно используемый чертёж", "Reusable blueprint")),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn generic_component_names_only_translate_known_exact_labels() {
        assert_eq!(super::generic_component("Blueprint", false), Some("Чертёж"));
        assert_eq!(super::generic_component("Каркас", true), Some("Chassis"));
        assert_eq!(super::generic_component("Forma Blueprint", false), None);
    }
    #[test]
    fn missing_page_offset_clamps_when_goal_changes() {
        assert_eq!(super::page_offset(0, 100), 0);
        assert_eq!(super::page_offset(12, 12), 0);
        assert_eq!(super::page_offset(13, 36), 12);
    }
}
