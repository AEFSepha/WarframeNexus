use crate::design_ui::{button, panel};
use crate::i18n::child as tr;
use crate::{
    Nexus,
    live_ui::{PLATFORMS, age},
};
use gpui::{Context, Div, div, prelude::*, px, rgb};
use nexus_data_sync::live::{LiveCommand, now};
use nexus_domain::{
    Refinement, at_least_one, attempts_for_target,
    catalog::CatalogItem,
    relic::{PriceMethod, Reward, best_reward_ev, family_name, rewards},
};
use nexus_glass::THEMES;
use std::collections::BTreeMap;

#[derive(Clone)]
pub struct RelicSlot {
    pub family: Vec<CatalogItem>,
    pub quality: Refinement,
    pub requested: String,
    pub generation: u64,
    pub loading: bool,
    pub error: Option<String>,
}
impl Default for RelicSlot {
    fn default() -> Self {
        Self {
            family: vec![],
            quality: Refinement::Intact,
            requested: String::new(),
            generation: 0,
            loading: false,
            error: None,
        }
    }
}
impl RelicSlot {
    pub fn item(&self) -> Option<&CatalogItem> {
        self.family
            .iter()
            .find(|r| r.name.ends_with(self.quality.label()))
            .or_else(|| {
                self.family
                    .iter()
                    .find(|r| r.name == "Requiem Eterna Relic")
            })
    }
}
impl Nexus {
    pub fn set_relic_query(&mut self, query: String, cx: &mut Context<Self>) {
        self.relic_input
            .update(cx, |input, cx| input.set_text(query.clone(), cx));
        self.live.relic_query = query;
        self.live.relic_offset = 0;
        self.relic_search_now(cx);
    }
    pub fn relic_query_changed(&mut self, query: String, cx: &mut Context<Self>) {
        self.live.relic_query = query;
        self.live.relic_offset = 0;
        self.live.relic_generation += 1;
        self.live.relic_pending = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(180))
                .await;
            let _ = this.update(cx, |this, cx| this.relic_search_now(cx));
        }));
        cx.notify();
    }
    pub fn relic_search_now(&mut self, cx: &mut Context<Self>) {
        self.live.relic_generation += 1;
        self.live.relic_loading = true;
        self.live_send(LiveCommand::RelicSearch {
            generation: self.live.relic_generation,
            query: self.live.relic_query.clone(),
            offset: self.live.relic_offset,
        });
        cx.notify();
    }
    pub(crate) fn open_relic_from_map(&mut self, id: String, cx: &mut Context<Self>) {
        self.navigate(2, cx);
        self.set_relic_workspace(0, cx);
        self.live.relic_sources_open = false;
        self.section_scroll[2].set_offset(gpui::Point::default());
        self.open_relic(id.clone(), cx);
        self.live.relic_map_requested = Some(id);
    }
    pub fn open_relic(&mut self, id: String, cx: &mut Context<Self>) {
        self.live.relic_map_requested = None;
        self.live.relic_generation_detail += 1;
        let slot = &mut self.live.relic_slots[self.live.active_slot];
        slot.family.clear();
        slot.error = None;
        slot.loading = true;
        slot.requested = id.clone();
        slot.generation = self.live.relic_generation_detail;
        self.live_send(LiveCommand::RelicFamily {
            generation: self.live.relic_generation_detail,
            id,
        });
        self.refresh_reward_prices(false, cx);
        cx.notify();
    }
    pub fn relic_family_loaded(
        &mut self,
        generation: u64,
        items: Vec<CatalogItem>,
        cx: &mut Context<Self>,
    ) {
        let Some(index) = self
            .live
            .relic_slots
            .iter()
            .position(|s| s.generation == generation && s.loading)
        else {
            return;
        };
        let map_query = self.live.relic_map_requested.as_ref().and_then(|id| {
            items
                .iter()
                .find(|i| &i.id == id)
                .map(|i| family_name(&i.name).unwrap_or(&i.name).to_owned())
        });
        let slot = &mut self.live.relic_slots[index];
        if let Some(selected) = items.iter().find(|i| i.id == slot.requested)
            && let Some(q) = Refinement::ALL
                .into_iter()
                .find(|q| selected.name.ends_with(q.label()))
        {
            slot.quality = q;
        }
        slot.family = items;
        slot.loading = false;
        slot.error = None;
        // First selection gives a useful identical squad; each slot is independent afterwards.
        let template = slot.clone();
        for s in &mut self.live.relic_slots {
            if s.family.is_empty() && !s.loading && s.requested.is_empty() {
                *s = template.clone();
                s.generation = 0;
            }
        }
        let union = self.squad_rewards();
        if !union.iter().any(|r| r.id == self.live.reward_id) {
            self.live.reward_id = union
                .iter()
                .min_by(|a, b| a.chance.total_cmp(&b.chance))
                .map(|r| r.id.clone())
                .unwrap_or_default();
        }
        self.refresh_reward_prices(false, cx);
        if let Some(query) = map_query {
            self.live.relic_map_requested = None;
            self.set_relic_query(query, cx);
        }
    }
    // The existing analysis tab now also represents the workspace: 0 is the solo catalogue,
    // 1 is squad calculation and 2 is squad rewards. Keep squad choices when returning to solo.
    fn relic_squad_mode(&self) -> bool {
        self.relic_analysis_tab != 0
    }
    fn relic_players(&self) -> usize {
        if self.relic_squad_mode() {
            self.players
        } else {
            1
        }
    }
    fn set_relic_workspace(&mut self, tab: usize, cx: &mut Context<Self>) {
        let changed_mode = self.relic_squad_mode() != (tab != 0);
        self.relic_analysis_tab = tab;
        if tab == 0 {
            self.live.active_slot = 0;
        }
        if changed_mode {
            let available = self.squad_rewards();
            if !available.iter().any(|r| r.id == self.live.reward_id) {
                self.live.reward_id = available
                    .iter()
                    .min_by(|a, b| a.chance.total_cmp(&b.chance))
                    .map(|r| r.id.clone())
                    .unwrap_or_default();
            }
            self.refresh_reward_prices(false, cx);
        }
        cx.notify();
    }
    fn squad_rewards(&self) -> Vec<Reward> {
        let mut union = BTreeMap::new();
        for s in self.live.relic_slots.iter().take(self.relic_players()) {
            if let Some(i) = s.item()
                && let Ok(rows) = rewards(i)
            {
                for r in rows {
                    union
                        .entry(r.id.clone())
                        .and_modify(|previous: &mut Reward| {
                            if previous.market_id.is_none() {
                                previous.market_id = r.market_id.clone();
                            }
                        })
                        .or_insert(r);
                }
            }
        }
        let mut rows: Vec<_> = union.into_values().collect();
        if !self.relic_squad_mode() {
            rows.sort_by(|a, b| {
                b.chance
                    .total_cmp(&a.chance)
                    .then_with(|| a.name.cmp(&b.name))
            });
        }
        rows
    }
    pub fn refresh_reward_prices(&mut self, force: bool, cx: &mut Context<Self>) {
        let context = (
            self.live.platform,
            self.live.crossplay,
            self.live.price_method,
        );
        if self.live.price_context != Some(context) {
            self.live.reward_quotes.clear();
            self.live.price_context = Some(context);
        }
        let rewards = self.squad_rewards();
        if !rewards.iter().any(|r| r.id == self.live.reward_id) {
            self.live.reward_id = rewards
                .iter()
                .min_by(|a, b| a.chance.total_cmp(&b.chance))
                .map(|r| r.id.clone())
                .unwrap_or_default();
        }
        self.live.price_generation += 1;
        self.live.price_loading = true;
        self.live_send(LiveCommand::RewardPrices {
            generation: self.live.price_generation,
            rewards,
            platform: PLATFORMS[self.live.platform].into(),
            crossplay: self.live.crossplay,
            method: self.live.price_method,
            force,
        });
        cx.notify();
    }
    pub fn relic_view(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let squad = self.relic_squad_mode();
        let active = if squad { self.live.active_slot } else { 0 };
        let slot = &self.live.relic_slots[active];
        let mut root = crate::design_ui::page(t)
            .w_full()
            .when(!self.compact, |el| el.h_full().min_h_0())
            .gap_4()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_between()
                    .items_center()
                    .gap_3()
                    .child(crate::design_ui::heading(
                        t,
                        "Реликвии",
                        if squad {
                            "Состав отряда и ценность наград"
                        } else {
                            "Награды, шансы выпадения и стоимость"
                        },
                    ))
                    .child(
                        div()
                            .flex()
                            .gap_1()
                            .items_center()
                            .child(
                                button(t, !squad)
                                    .id("relic-catalogue-mode")
                                    .child(tr("Каталог"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.set_relic_workspace(0, cx)
                                    })),
                            )
                            .child(
                                button(t, squad)
                                    .id("relic-squad-mode")
                                    .child(tr("Отряд"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.set_relic_workspace(1, cx)
                                    })),
                            ),
                    )
                    .when(squad, |root| {
                        root.child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(t.muted))
                                        .mr_2()
                                        .child(tr("Игроков")),
                                )
                                .children((1..=4).map(|n| {
                                    button(t, self.players == n)
                                        .id(("squad-size", n))
                                        .w(px(36.))
                                        .px_0()
                                        .flex()
                                        .justify_center()
                                        .child(n.to_string())
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.players = n;
                                            this.live.active_slot =
                                                this.live.active_slot.min(n - 1);
                                            this.refresh_reward_prices(false, cx);
                                        }))
                                })),
                        )
                    }),
            );
        root = root.when(squad, |root| {
            root.child(
                div()
                    .grid()
                    .grid_cols(if self.compact { 2 } else { self.players as u16 })
                    .gap_2()
                    .children((0..self.players).map(|index| {
                        let selected = &self.live.relic_slots[index];
                        let mut card = button(t, active == index)
                            .id(("squad-slot", index))
                            .flex()
                            .items_center()
                            .gap_2()
                            .min_w_0()
                            .p_3();
                        if let Some(item) = selected.item() {
                            card = card.child(self.item_image(&item.id, 40.));
                        }
                        card.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(t.muted))
                                        .child(tr(format!("Игрок {}", index + 1))),
                                )
                                .child(
                                    div().text_sm().line_clamp(1).child(tr(selected
                                        .item()
                                        .map(|r| family_name(&r.name).unwrap_or(&r.name).to_owned())
                                        .unwrap_or_else(|| {
                                            if selected.loading {
                                                "Загрузка…"
                                            } else {
                                                "Выбрать реликвию"
                                            }
                                            .into()
                                        }))),
                                )
                                .child(div().text_xs().text_color(rgb(t.muted)).child(tr(
                                    if selected.item().is_some() {
                                        selected.quality.label()
                                    } else {
                                        "Не выбрана"
                                    },
                                ))),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.live.active_slot = index;
                            cx.notify();
                        }))
                    })),
            )
        });
        if let Some(e) = &self.live.relic_error {
            root = root.child(
                div()
                    .text_sm()
                    .text_color(rgb(t.accent))
                    .child(tr(e.clone())),
            );
        }
        let mut list = div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .rounded(px(8.))
                    .border_1()
                    .border_color(gpui::rgba(t.border))
                    .child(tr(self.relic_input.clone())),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(t.accent))
                    .child(tr(if squad {
                        format!("Выбор для игрока {}", active + 1)
                    } else {
                        "Каталог реликвий".to_owned()
                    })),
            );
        if self.live.relic_items.is_empty() {
            list = list.child(tr(if self.live.relic_loading {
                "Поиск…"
            } else {
                "Реликвии не найдены"
            }));
        }
        // Families are returned in natural order by the database before pagination.
        // Group the visible rows into one compact card with up to four refinement choices.
        let mut families: Vec<Vec<&CatalogItem>> = Vec::new();
        for item in self.live.relic_items.iter().take(48) {
            let name = family_name(&item.name).unwrap_or(&item.name);
            if let Some(group) = families
                .last_mut()
                .filter(|group| family_name(&group[0].name).is_some_and(|n| n == name))
            {
                group.push(item);
            } else {
                families.push(vec![item]);
            }
        }
        for (index, family) in families.into_iter().enumerate() {
            let first = family[0];
            let name = family_name(&first.name).unwrap_or(&first.name);
            let selected = slot
                .item()
                .is_some_and(|current| family_name(&current.name).unwrap_or(&current.name) == name);
            let id = first.id.clone();
            let concrete = nexus_domain::acquisition::relic_aliases(&first.name).is_some();
            let mut card = panel(t).p_2().gap_1().rounded(px(8.));
            if selected {
                card = card.border_color(gpui::rgba((t.accent << 8) | 0x48));
            }
            card = card.child(
                button(t, selected)
                    .id(("relic-family", index))
                    .min_h(px(36.))
                    .p_1()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(self.item_image(&first.id, 36.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_sm().line_clamp(1).child(tr(name.to_owned())))
                            .when(
                                !crate::i18n::is_english() && !first.name_ru.is_empty(),
                                |row| {
                                    row.child(
                                        div()
                                            .text_xs()
                                            .text_color(rgb(t.muted))
                                            .line_clamp(1)
                                            .child(tr(first.name_ru.clone())),
                                    )
                                },
                            ),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if concrete {
                            this.open_relic(id.clone(), cx);
                        } else {
                            this.open_full_item(id.clone(), cx);
                        }
                    })),
            );
            let choices = Refinement::ALL
                .into_iter()
                .enumerate()
                .filter_map(|(quality_index, q)| {
                    family
                        .iter()
                        .find(|item| item.name.ends_with(q.label()))
                        .map(|item| {
                            let id = item.id.clone();
                            let keyboard_id = id.clone();
                            button(t, slot.item().is_some_and(|current| current.id == id))
                                .id(("relic-refinement", index * 4 + quality_index))
                                .min_h(px(28.))
                                .px_2()
                                .py_1()
                                .flex()
                                .items_center()
                                .justify_center()
                                .tab_index(0)
                                .focus_visible(move |el| el.border_color(rgb(t.accent)))
                                .text_xs()
                                .child(tr(q.label()))
                                .on_key_down(cx.listener(
                                    move |this, event: &gpui::KeyDownEvent, _, cx| {
                                        if matches!(event.keystroke.key.as_str(), "enter" | "space")
                                        {
                                            this.open_relic(keyboard_id.clone(), cx);
                                            cx.stop_propagation();
                                        }
                                    },
                                ))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_relic(id.clone(), cx)
                                }))
                        })
                })
                .collect::<Vec<_>>();
            if !choices.is_empty() {
                card = card.child(div().grid().grid_cols(2).gap_1().children(choices));
            }
            list = list.child(card);
        }
        list =
            list.child(
                div()
                    .flex()
                    .gap_2()
                    .items_center()
                    .when(self.live.relic_offset > 0, |r| {
                        r.child(button(t, false).id("relic-prev").child(tr("←")).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.live.relic_offset = this.live.relic_offset.saturating_sub(48);
                                this.relic_search_now(cx);
                            }),
                        ))
                    })
                    .child(tr(format!("{}", self.live.relic_offset / 48 + 1)))
                    .when(self.live.relic_items.len() > 48, |r| {
                        r.child(button(t, false).id("relic-next").child(tr("→")).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.live.relic_offset += 48;
                                this.relic_search_now(cx);
                            }),
                        ))
                    }),
            );
        let mut setup = div().flex().flex_col().gap_3();
        if let Some(e) = &slot.error {
            setup = setup.child(div().text_color(rgb(t.accent)).child(tr(e.clone())));
        }
        if let Some(item) = slot.item() {
            let id = item.id.clone();
            setup = setup.child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(self.item_image(&item.id, 64.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(div().text_xs().text_color(rgb(t.muted)).child(tr(if squad {
                                format!("Игрок {}", active + 1)
                            } else {
                                "Выбранная реликвия".to_owned()
                            })))
                            .child(div().text_size(px(20.)).line_height(px(28.)).child(tr(
                                family_name(&item.name).unwrap_or(&item.name).to_owned(),
                            ))),
                    ),
            );
            if item.name == "Requiem Eterna Relic" {
                setup = setup.child(div().text_sm().text_color(rgb(t.muted)).child(crate::i18n::choose(
                    "Особая реликвия без степеней улучшения. Таблица наград неполная: расчёт шансов недоступен.",
                    "Special relic without refinement levels. Reward table is incomplete: probability calculations unavailable."
                )));
            } else {
                setup = setup.child(div().flex().flex_wrap().gap_1().children(
                    Refinement::ALL.into_iter().enumerate().map(|(index, q)| {
                        let exists = slot.family.iter().any(|r| r.name.ends_with(q.label()));
                        crate::design_ui::tab(t, slot.quality == q)
                            .id(("quality", index))
                            .text_xs()
                            .child(tr(if exists {
                                q.label().to_owned()
                            } else {
                                format!("{} · нет данных", q.label())
                            }))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if exists {
                                    this.live.relic_slots[this.live.active_slot].quality = q;
                                    this.refresh_reward_prices(false, cx);
                                }
                            }))
                    }),
                ));
            }
            setup = setup.child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .when(squad, |row| {
                        row.child(
                            button(t, false)
                                .id("copy-squad")
                                .text_xs()
                                .child(tr("Повторить для отряда"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let template =
                                        this.live.relic_slots[this.live.active_slot].clone();
                                    for slot in &mut this.live.relic_slots {
                                        *slot = template.clone();
                                        slot.generation = 0;
                                    }
                                    this.refresh_reward_prices(false, cx);
                                })),
                        )
                    })
                    .child(
                        button(t, self.live.relic_sources_open)
                            .id("relic-acquisition")
                            .text_xs()
                            .child(crate::i18n::choose("Где добыть", "Where to get"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.live.relic_sources_open = !this.live.relic_sources_open;
                                cx.notify();
                            })),
                    )
                    .child(
                        button(t, false)
                            .id("relic-full-info")
                            .text_xs()
                            .child(tr("О реликвии →"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_full_item(id.clone(), cx)
                            })),
                    ),
            );
            if self.live.relic_sources_open {
                setup = setup.child(self.acquisition_panel(item, true, cx));
            }
        } else {
            setup = setup.child(panel(t).child(crate::design_ui::heading(
                t,
                "Выбери реликвию",
                if slot.loading {
                    "Загружаем варианты…"
                } else if squad {
                    "Найди реликвию слева и назначь её выбранному игроку"
                } else {
                    "Выбери реликвию слева, чтобы увидеть награды и цены"
                },
            )));
        }
        setup = setup.when(slot.item().is_some(), |setup| {
            setup.child(
                div()
                    .flex()
                    .gap_2()
                    .flex_wrap()
                    .child(
                        button(t, false)
                            .id("ev-platform")
                            .text_xs()
                            .child(tr(format!("Платформа: {}", PLATFORMS[self.live.platform])))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.live.platform = (this.live.platform + 1) % PLATFORMS.len();
                                this.live.reward_quotes.clear();
                                this.live.orders = None;
                                this.live.order_generation += 1;
                                this.refresh_reward_prices(false, cx);
                            })),
                    )
                    .child(
                        button(t, self.live.crossplay)
                            .id("ev-crossplay")
                            .text_xs()
                            .child(tr("Crossplay"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.live.crossplay = !this.live.crossplay;
                                this.live.reward_quotes.clear();
                                this.live.orders = None;
                                this.live.order_generation += 1;
                                this.refresh_reward_prices(false, cx);
                            })),
                    )
                    .child(
                        button(t, false)
                            .id("ev-method")
                            .text_xs()
                            .child(tr(self.live.price_method.label()))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.live.price_method =
                                    if this.live.price_method == PriceMethod::MedianSell {
                                        PriceMethod::BestBuy
                                    } else {
                                        PriceMethod::MedianSell
                                    };
                                this.live.reward_quotes.clear();
                                this.refresh_reward_prices(false, cx);
                            })),
                    )
                    .child(
                        button(t, false)
                            .id("ev-refresh")
                            .text_xs()
                            .child(tr(if self.live.price_loading {
                                "Цены загружаются…"
                            } else {
                                "Обновить цены"
                            }))
                            .on_click(
                                cx.listener(|this, _, _, cx| this.refresh_reward_prices(true, cx)),
                            ),
                    ),
            )
        });
        let mut calc = div().flex().flex_col().gap_3();
        let mut reward_view = div().flex().flex_col().gap_3();
        let current_quotes = self
            .squad_rewards()
            .iter()
            .filter_map(|r| self.live.reward_quotes.get(&r.id))
            .collect::<Vec<_>>();
        if let Some(oldest) = current_quotes.iter().filter_map(|q| q.fetched_at).min() {
            calc = calc.child(div().text_xs().text_color(rgb(t.muted)).child(tr(format!(
                "Market · {} · Crossplay {} · самый старый снимок: {}",
                PLATFORMS[self.live.platform],
                if self.live.crossplay {
                    "вкл."
                } else {
                    "выкл."
                },
                age(oldest)
            ))));
            if now().saturating_sub(oldest) >= 60 {
                calc = calc.child(
                    div()
                        .text_sm()
                        .text_color(rgb(t.accent))
                        .child(tr("EV использует устаревшие цены — обнови снимок.")),
                );
            }
        }
        if current_quotes.iter().any(|q| q.error.is_some()) {
            calc = calc.child(div().text_sm().text_color(rgb(t.accent)).child(tr(
                "Не все цены удалось обновить. Подробности у наград ниже.",
            )));
        }
        let distributions: Result<Vec<_>, _> = self
            .live
            .relic_slots
            .iter()
            .take(self.relic_players())
            .map(|s| {
                s.item()
                    .ok_or(if squad {
                        "Выберите реликвию каждому игроку"
                    } else {
                        "Реликвия не выбрана"
                    })
                    .and_then(rewards)
            })
            .collect();
        match distributions {
            Err(e) => {
                if slot.item().is_some() {
                    calc = calc.child(div().text_color(rgb(t.accent)).child(tr(e)));
                    reward_view = reward_view.child(panel(t).child(tr(e)));
                }
            }
            Ok(rows) => {
                let prices = |ducats: bool| {
                    rows.iter()
                        .map(|r| {
                            r.iter()
                                .map(|r| {
                                    (
                                        r.chance,
                                        self.live.reward_quotes.get(&r.id).and_then(|q| {
                                            if ducats { q.ducats } else { q.platinum }
                                        }),
                                    )
                                })
                                .collect::<Vec<_>>()
                        })
                        .collect::<Vec<_>>()
                };
                let mut valuation = div().grid().grid_cols(2).gap_3();
                for (ducats, label) in [(false, "EV · платина"), (true, "EV · дукаты")]
                {
                    if let Ok(ev) = best_reward_ev(&prices(ducats)) {
                        valuation = valuation.child(
                            crate::design_ui::metric(
                                t,
                                label,
                                format!(
                                    "{}{:.2}",
                                    if ev.complete { "" } else { "≥" },
                                    ev.lower_bound
                                ),
                            )
                            .child(
                                div().text_xs().text_color(rgb(t.muted)).child(tr(
                                    if ev.complete {
                                        "На игрока за один заход"
                                    } else {
                                        "Нижняя оценка · цены неполные"
                                    },
                                )),
                            ),
                        );
                        if !ev.complete {
                            calc=calc.child(div().text_xs().text_color(rgb(t.muted)).child(tr(format!("Вероятность встретить награду без оценки: {:.2}%. Полный EV пока неизвестен.",ev.unknown_probability*100.))));
                        }
                        if !ducats {
                            let singles = prices(false)
                                .iter()
                                .enumerate()
                                .filter_map(|(i, row)| {
                                    best_reward_ev(std::slice::from_ref(row)).ok().map(|ev| {
                                        format!(
                                            "Игрок {}: {}{:.2} пл.",
                                            i + 1,
                                            if ev.complete { "" } else { "≥" },
                                            ev.lower_bound
                                        )
                                    })
                                })
                                .collect::<Vec<_>>()
                                .join(" · ");
                            calc = calc.child(
                                div()
                                    .text_xs()
                                    .child(tr(format!("EV одиночных открытий: {singles}"))),
                            );
                            calc = calc.child(
                                button(t, self.economy.expanded)
                                    .id("toggle-relic-economy")
                                    .child(tr(if self.economy.expanded {
                                        "Скрыть личные затраты и время ↑"
                                    } else {
                                        "Рассчитать личные затраты и время ↓"
                                    }))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.economy.expanded = !this.economy.expanded;
                                        cx.notify();
                                    })),
                            );
                            if self.economy.expanded {
                                calc = calc.child(self.relic_economy_panel(&ev, cx));
                            }
                        }
                    }
                }
                calc = div().flex().flex_col().gap_3().child(valuation).child(calc);
                let target = self
                    .squad_rewards()
                    .into_iter()
                    .find(|r| r.id == self.live.reward_id);
                if let Some(target) = target {
                    let chances = rows
                        .iter()
                        .map(|r| {
                            r.iter()
                                .filter(|r| r.id == target.id)
                                .map(|r| r.chance)
                                .sum()
                        })
                        .collect::<Vec<f64>>();
                    let p = at_least_one(&chances).unwrap_or(0.);
                    let total = at_least_one(&vec![p; self.live.runs]).unwrap_or(0.);
                    let attempts = attempts_for_target(p, 0.9)
                        .ok()
                        .flatten()
                        .map(|n| n.to_string())
                        .unwrap_or_else(|| "Недостижимо".into());
                    calc = calc
                        .child(div().text_lg().line_height(gpui::px(24.)).child(tr(format!(
                            "Цель: {}",
                            target.display_name(crate::i18n::is_english())
                        ))))
                        .child(
                            div()
                                .text_2xl()
                                .line_height(gpui::px(32.))
                                .text_color(rgb(t.accent))
                                .child(tr(format!("{:.2}% за заход отрядом", p * 100.))),
                        )
                        .child(
                            div().text_xs().child(tr(chances
                                .iter()
                                .enumerate()
                                .map(|(i, p)| format!("Игрок {}: {:.2}%", i + 1, p * 100.))
                                .collect::<Vec<_>>()
                                .join(" · "))),
                        )
                        .child(
                            div()
                                .flex()
                                .gap_2()
                                .flex_wrap()
                                .items_center()
                                .child(tr("Заходов:"))
                                .children([1usize, 5, 10, 20, 50].into_iter().map(|n| {
                                    button(t, self.live.runs == n)
                                        .id(("runs", n))
                                        .text_xs()
                                        .child(tr(n.to_string()))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.live.runs = n;
                                            cx.notify();
                                        }))
                                })),
                        )
                        .child(tr(format!(
                            "За выбранные заходы: {:.2}% · до ≥90%: {attempts}",
                            total * 100.
                        )));
                    if p > 0. {
                        calc = calc.child(tr(format!("Среднее ожидание: {:.2} захода", 1. / p)));
                    }
                }
                let traces: u32 = self
                    .live
                    .relic_slots
                    .iter()
                    .take(self.relic_players())
                    .map(|s| s.quality.traces())
                    .sum();
                calc=calc.child(tr(format!("Следов на отряд: {traces} за заход / {} за выбранные заходы",traces as usize*self.live.runs)))
                    .child(div().text_xs().text_color(rgb(t.muted)).child(tr("EV — средняя стоимость одной лучшей награды на игрока, не сумма наград отряда. Платина и дукаты оптимизируются отдельно. Онлайн-ордера не гарантируют продажу. Шансы источника округлены; для EV распределения нормированы. Вероятность не гарантирует выпадение.")))
                    ;
                let squad_rewards = self.squad_rewards();
                let goals_incomplete = self
                    .profile
                    .view
                    .as_ref()
                    .is_some_and(|view| view.plan.goals.iter().any(|g| !g.issues.is_empty()));
                let best_sale = self
                    .profile
                    .view
                    .as_ref()
                    .filter(|_| !goals_incomplete)
                    .and_then(|view| {
                        squad_rewards
                            .iter()
                            .filter_map(|reward| {
                                let usefulness = nexus_domain::relic::collection_use(
                                    &view.profile,
                                    &view.plan,
                                    &reward.id,
                                );
                                nexus_domain::relic::sale_duplicate(
                                    &usefulness,
                                    self.live
                                        .reward_quotes
                                        .get(&reward.id)
                                        .and_then(|q| q.platinum),
                                    !goals_incomplete
                                        && (view.plan.goals.is_empty()
                                            || !reward.name.ends_with(" Blueprint")
                                            || view.recipes.contains_key(&reward.id)),
                                )
                                .map(|price| (reward.id.clone(), price))
                            })
                            .max_by(|a, b| a.1.total_cmp(&b.1))
                    });
                if let Some((reward, price)) = squad_rewards
                    .iter()
                    .filter_map(|r| {
                        self.live
                            .reward_quotes
                            .get(&r.id)
                            .and_then(|q| q.platinum)
                            .filter(|p| p.is_finite() && *p > 0.)
                            .map(|p| (r, p))
                    })
                    .max_by(|a, b| a.1.total_cmp(&b.1))
                {
                    reward_view = reward_view.child(
                        div().text_sm().text_color(rgb(t.accent)).child(tr(format!(
                            "Самая дорогая по Market: {} · {price:.2} пл. за награду",
                            reward.display_name(crate::i18n::is_english())
                        ))),
                    );
                }
                if let Some((id, price)) = &best_sale
                    && let Some(reward) = squad_rewards.iter().find(|r| &r.id == id)
                {
                    reward_view = reward_view.child(panel(t).p_3().gap_1().child(div().text_color(rgb(t.accent)).child(tr(format!("К продаже среди дубликатов: {} · {price:.2} пл.", reward.display_name(crate::i18n::is_english()))))).child(div().text_xs().child(tr("Сравнение одной новой награды: уже есть в коллекции, нет нехватки по рассчитанным целям и блокировки. Это цена ордеров выбранного метода, продажа не гарантирована."))));
                }
                reward_view = reward_view.child(div().text_xs().text_color(rgb(t.muted)).child(tr("Коллекция учитывается по ручному локальному учёту. Нехватка включает детали для активных целей, в том числе ещё не собранные компоненты. Запасы, отложенные для целей, не предлагаются к продаже. Неизвестная цена не считается нулём.")));
                if self
                    .profile
                    .view
                    .as_ref()
                    .is_some_and(|v| v.plan.goals.iter().any(|g| !g.issues.is_empty()))
                {
                    reward_view = reward_view.child(div().text_xs().text_color(rgb(t.accent)).child(tr("В рецептах целей есть неполные данные. Проверь планировщик перед продажей: рассчитанная потребность может быть неполной.")));
                }
                let mut reward_grid = div()
                    .grid()
                    .grid_cols(if self.compact { 1 } else { 2 })
                    .gap_3();
                for (index, r) in squad_rewards.iter().enumerate() {
                    let quote = self.live.reward_quotes.get(&r.id);
                    let value = quote
                        .and_then(|q| q.platinum)
                        .map(|v| format!("{v:.2} пл."))
                        .unwrap_or_else(|| "Цена неизвестна".into());
                    let chances = rows
                        .iter()
                        .enumerate()
                        .map(|(i, rows)| {
                            let chance = rows
                                .iter()
                                .filter(|v| v.id == r.id)
                                .map(|r| r.chance)
                                .sum::<f64>()
                                * 100.;
                            if squad {
                                format!("{}: {:.2}%", i + 1, chance)
                            } else {
                                format!("{}: {chance:.2}%", crate::i18n::choose("Шанс", "Chance"))
                            }
                        })
                        .collect::<Vec<_>>()
                        .join(" · ");
                    let id = r.id.clone();
                    let mut row = button(t, self.live.reward_id == r.id)
                        .id(("reward", index))
                        .min_w_0()
                        .min_h(px(96.))
                        .p_3()
                        .gap_1()
                        .flex_shrink_0()
                        .active(|style| style.opacity(0.72))
                        .w_full()
                        .flex()
                        .flex_col()
                        .items_start()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_3()
                                .w_full()
                                .min_w_0()
                                .child(tr(self.item_image(r.image_id(), 40.)))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .child(
                                            div().line_clamp(2).child(tr(
                                                r.display_name(crate::i18n::is_english())
                                            )),
                                        )
                                        .child(
                                            div().text_xs().text_color(rgb(t.accent)).child(
                                                div()
                                                    .flex()
                                                    .flex_wrap()
                                                    .gap_2()
                                                    .child(tr(value))
                                                    .child(tr(quote
                                                        .and_then(|q| q.ducats)
                                                        .map(|v| {
                                                            format!(
                                                                "{v:.0} {}",
                                                                crate::i18n::choose(
                                                                    "дукатов",
                                                                    "ducats"
                                                                )
                                                            )
                                                        })
                                                        .unwrap_or_else(|| {
                                                            crate::i18n::choose(
                                                                "Дукаты неизвестны",
                                                                "Ducats unknown",
                                                            )
                                                            .into()
                                                        }))),
                                            ),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap_2()
                                .text_xs()
                                .child(tr(chances))
                                .when(!r.rarity.is_empty(), |row| {
                                    row.child(
                                        div().text_color(rgb(t.muted)).child(tr(match r
                                            .rarity
                                            .as_str()
                                        {
                                            "Common" => crate::i18n::choose("Обычная", "Common"),
                                            "Uncommon" => {
                                                crate::i18n::choose("Необычная", "Uncommon")
                                            }
                                            "Rare" => crate::i18n::choose("Редкая", "Rare"),
                                            other => other,
                                        }
                                        .to_owned())),
                                    )
                                }),
                        );
                    if let Some(view) = &self.profile.view {
                        let usefulness =
                            nexus_domain::relic::collection_use(&view.profile, &view.plan, &r.id);
                        let reward_plan_unknown = goals_incomplete
                            || (!view.plan.goals.is_empty()
                                && r.name.ends_with(" Blueprint")
                                && !view.recipes.contains_key(&r.id));
                        let status = if usefulness.needed > 0 {
                            format!(
                                "Нужно для целей: ещё {} · есть {}",
                                usefulness.needed, usefulness.owned
                            )
                        } else if usefulness.owned == 0 {
                            "Нет в коллекции · новая деталь".into()
                        } else if goals_incomplete {
                            format!(
                                "Уже есть: {} · потребность для целей не полностью известна",
                                usefulness.owned
                            )
                        } else {
                            format!("Уже есть: {} · нехватки для целей нет", usefulness.owned)
                        };
                        row = row.child(
                            div()
                                .text_sm()
                                .text_color(rgb(if usefulness.needed > 0 {
                                    t.accent
                                } else {
                                    t.foreground
                                }))
                                .child(tr(status)),
                        );
                        if reward_plan_unknown && !goals_incomplete {
                            row = row.child(div().text_xs().text_color(rgb(t.accent)).child(tr("Связь этого чертежа с компонентами целей отсутствует в рецептах: потребность неизвестна.")));
                        }
                        let goals = view
                            .plan
                            .goals
                            .iter()
                            .filter(|g| g.needs.iter().any(|n| n.id == r.id && n.missing > 0))
                            .take(3)
                            .map(|g| {
                                view.profile
                                    .identities
                                    .iter()
                                    .find(|i| i.id == g.goal.item_id)
                                    .map(|i| i.name.clone())
                                    .unwrap_or_else(|| g.goal.item_id.clone())
                            })
                            .collect::<Vec<_>>();
                        if !goals.is_empty() {
                            row = row.child(
                                div()
                                    .text_xs()
                                    .child(tr(format!("Для: {}", goals.join(", ")))),
                            );
                        }
                        if usefulness.reserved > 0
                            || usefulness.protected > 0
                            || usefulness.building > 0
                        {
                            row = row.child(div().text_xs().child(tr(format!(
                                "В целях зарезервировано: {} · защищено: {} · в изготовлении: {}",
                                usefulness.reserved, usefulness.protected, usefulness.building
                            ))));
                        }
                        if best_sale.as_ref().is_some_and(|(id, _)| id == &r.id) {
                            row = row.child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(t.accent))
                                    .child(tr("↑ Самый дорогой дубликат без нехватки для целей")),
                            );
                        }
                    } else {
                        row = row.child(
                            div()
                                .text_xs()
                                .child(tr("Коллекция ещё не загружена · потребность неизвестна")),
                        );
                    }
                    if goals_incomplete {
                        row = row.child(div().text_xs().text_color(rgb(t.accent)).child(tr("Неполные рецепты целей: отсутствие рассчитанной нехватки не означает, что награду можно продать.")));
                    }
                    if let Some(q) = quote {
                        row =
                            row.child(div().text_xs().text_color(rgb(t.muted)).child(tr(format!(
                                    "{}{}{}",
                                    q.note,
                                    q.fetched_at
                                        .map(|time| format!(
                                            " · {}{}",
                                            age(time),
                                            if now().saturating_sub(time) >= 60 {
                                                " · УСТАРЕЛО"
                                            } else {
                                                ""
                                            }
                                        ))
                                        .unwrap_or_default(),
                                    q.ducats
                                        .map(|v| format!(" · {v:.0} дукатов"))
                                        .unwrap_or_default()
                                ))));
                        if let Some(e) = &q.error {
                            row = row.child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(t.accent))
                                    .child(tr(format!("Ошибка обновления: {e}"))),
                            );
                        }
                    }
                    reward_grid =
                        reward_grid.child(tr(row.on_click(cx.listener(move |this, _, _, cx| {
                            this.live.reward_id = id.clone();
                            if this.relic_squad_mode() {
                                this.relic_analysis_tab = 1;
                            }
                            cx.notify();
                        }))));
                }
                // In catalogue mode the actual rewards are the principal content, not the notes.
                reward_view = if squad {
                    reward_view.child(reward_grid)
                } else {
                    div()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .child(reward_grid)
                        .child(reward_view)
                };
                if self.live.reward_quotes.values().any(|q| {
                    q.fetched_at
                        .is_some_and(|time| now().saturating_sub(time) >= 60)
                }) {
                    reward_view =
                        reward_view.child(div().text_sm().text_color(rgb(t.accent)).child(tr(
                            "Есть устаревшие цены. Обнови снимок перед сравнением EV.",
                        )));
                }
            }
        }
        let tabs = div()
            .flex()
            .gap_2()
            .border_b_1()
            .border_color(gpui::rgba(t.border))
            .children(
                ["Расчёт", "Награды"]
                    .into_iter()
                    .enumerate()
                    .map(|(index, label)| {
                        crate::design_ui::tab(t, self.relic_analysis_tab == index + 1)
                            .id(("relic-analysis-tab", index))
                            .child(tr(label))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.set_relic_workspace(index + 1, cx);
                            }))
                    }),
            );
        let analysis = if self.relic_analysis_tab == 1 {
            calc
        } else {
            reward_view
        };
        root.child(
            div()
                .flex()
                .when(!self.compact, |el| el.flex_1().min_h_0())
                .when(self.compact, |el| el.flex_col())
                .gap_4()
                .child(
                    div()
                        .id("relic-selector-scroll")
                        .pr_3()
                        .border_r_1()
                        .border_color(gpui::rgba((t.foreground << 8) | 0x14))
                        .when(!self.compact, |el| el.w(px(280.)))
                        .when(self.compact, |el| el.w_full().h(px(260.)))
                        .flex_shrink_0()
                        .overflow_y_scroll()
                        .child(list),
                )
                .child(
                    div()
                        .id("relic-calculator-scroll")
                        .flex()
                        .flex_col()
                        .gap_4()
                        .when(!self.compact, |el| {
                            el.flex_1().min_h_0().overflow_y_scroll()
                        })
                        .when(self.compact, |el| el.w_full())
                        .min_w_0()
                        .child(setup.flex_shrink_0())
                        .when(squad, |el| el.child(tabs.flex_shrink_0()))
                        .child(
                            div()
                                .id("relic-analysis-scroll")
                                .w_full()
                                .flex_shrink_0()
                                .child(analysis),
                        ),
                ),
        )
    }
}
