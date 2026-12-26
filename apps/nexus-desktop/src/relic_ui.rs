use crate::design_ui::{accessible_button, button, panel};
use crate::i18n::{child as tr, choose};
use crate::{
    Nexus,
    live_ui::{PLATFORMS, age},
};
use gpui::{Context, Div, Focusable, ScrollHandle, div, prelude::*, px, rgb};
use nexus_data_sync::live::{LiveCommand, now};
use nexus_domain::{
    Refinement,
    catalog::CatalogItem,
    relic::{
        PriceMethod, Reward, best_reward_ev, family_name, independent_opening_ev,
        independent_target_chance, rewards,
    },
};
use nexus_glass::THEMES;
use std::collections::BTreeMap;

struct RelicMatchTooltip(String, nexus_glass::Theme);
impl gpui::Render for RelicMatchTooltip {
    fn render(&mut self, _: &mut gpui::Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
        div()
            .max_w(px(280.))
            .p_2()
            .rounded_md()
            .bg(rgb(self.1.surface >> 8))
            .text_color(rgb(self.1.foreground))
            .border_1()
            .border_color(gpui::rgba(self.1.border))
            .text_sm()
            .child(self.0.clone())
    }
}

const RELIC_PAGE: usize = 48;
pub(crate) const MAX_RELIC_GROUPS: usize = 12;
const FORMA_BLUEPRINT: &str = "/Lotus/Types/Recipes/Components/FormaBlueprint";

pub(crate) struct RelicWorkspaceState {
    pub(crate) show_detail: bool,
    pub(crate) price_filters_open: bool,
    pub(crate) list_scroll: ScrollHandle,
    pub(crate) detail_scroll: ScrollHandle,
    pub(crate) page_history: Vec<usize>,
    pub(crate) exact_reward_filter: Option<String>,
}
impl Default for RelicWorkspaceState {
    fn default() -> Self {
        Self {
            show_detail: false,
            price_filters_open: false,
            list_scroll: ScrollHandle::new(),
            detail_scroll: ScrollHandle::new(),
            page_history: Vec::new(),
            exact_reward_filter: None,
        }
    }
}

/// Stable game identity, not display name. Different catalogue items may
/// share the same family label. Only a documented quality suffix is stripped.
fn relic_identity(item: &CatalogItem) -> &str {
    Refinement::ALL
        .into_iter()
        .zip(["Bronze", "Silver", "Gold", "Platinum"])
        .find_map(|(quality, suffix)| {
            item.name.strip_suffix(&format!(" {}", quality.label()))?;
            item.id.strip_suffix(suffix)
        })
        .unwrap_or(&item.id)
}

fn exact_refinement(item: &CatalogItem) -> Option<Refinement> {
    Refinement::ALL
        .into_iter()
        .find(|q| item.name.strip_suffix(&format!(" {}", q.label())).is_some())
}

// The database keeps its natural ordering and returns one look-ahead row.
// Never split a family across consecutive pages: a partial last family
// belongs on the next page. (The defensive fallback prevents an empty page.)
fn relic_page_end(items: &[CatalogItem]) -> usize {
    let count = items.len().min(RELIC_PAGE);
    if items.len() <= RELIC_PAGE {
        return count;
    }
    let next = family_name(&items[RELIC_PAGE].name).unwrap_or(&items[RELIC_PAGE].name);
    let start = items[..RELIC_PAGE]
        .iter()
        .rposition(|item| family_name(&item.name).unwrap_or(&item.name) != next)
        .map_or(0, |index| index + 1);
    if start == 0 { count } else { start }
}

fn price_method_label(method: PriceMethod) -> &'static str {
    match method {
        PriceMethod::MedianSell => choose("Медиана продаж", "Median sell"),
        PriceMethod::BestBuy => choose("Лучшая покупка", "Best buy"),
    }
}

fn reward_market_label(
    reward: &Reward,
    quote: Option<&nexus_domain::relic::RewardQuote>,
) -> String {
    if reward.id == FORMA_BLUEPRINT {
        return choose("Не продаётся", "Not tradable").into();
    }
    quote
        .and_then(|q| q.platinum)
        .map(|value| format!("{value:.2} {}", choose("пл.", "plat.")))
        .unwrap_or_else(|| choose("Цена неизвестна", "Price unknown").into())
}

fn reward_quote_note(
    reward: &Reward,
    quote: &nexus_domain::relic::RewardQuote,
    method: PriceMethod,
) -> String {
    if reward.id == FORMA_BLUEPRINT {
        return choose("Чертёж Формы · 0 дукатов", "Forma blueprint · 0 ducats").into();
    }
    if quote.slug.is_none() {
        return choose(
            "Нет точного соответствия в Market",
            "No exact Marketplace match",
        )
        .into();
    }
    if quote.fetched_at.is_none() {
        return choose("Снимок заявок недоступен", "Order snapshot unavailable").into();
    }
    if quote.count == 0 {
        return choose("Нет подходящих онлайн-заявок", "No matching online orders").into();
    }
    format!(
        "{} · {} {} · {}",
        price_method_label(method),
        quote.count,
        choose("заявок", "orders"),
        choose("за 1 шт.", "per item")
    )
}

#[derive(Clone)]
pub struct RelicSlot {
    pub family: Vec<CatalogItem>,
    pub quality: Refinement,
    target_hint: Option<String>,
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
            target_hint: None,
            requested: String::new(),
            generation: 0,
            loading: false,
            error: None,
        }
    }
}
impl RelicSlot {
    fn variant(&self, quality: Refinement) -> Option<&CatalogItem> {
        let mut matches = self
            .family
            .iter()
            .filter(|r| exact_refinement(r) == Some(quality));
        let item = matches.next()?;
        if matches.next().is_none() {
            Some(item)
        } else {
            self.family
                .iter()
                .find(|r| r.id == self.requested && exact_refinement(r) == Some(quality))
        }
    }
    pub fn item(&self) -> Option<&CatalogItem> {
        self.variant(self.quality).or_else(|| {
            self.family
                .iter()
                .find(|r| r.name == "Requiem Eterna Relic" && r.id == self.requested)
        })
    }
}
impl Nexus {
    pub fn set_relic_query(&mut self, query: String, cx: &mut Context<Self>) {
        self.relic_workspace_ui.exact_reward_filter = None;
        self.relic_input
            .update(cx, |input, cx| input.set_text(query.clone(), cx));
        self.live.relic_pending = None;
        self.live.relic_query = query;
        self.live.relic_offset = 0;
        self.relic_workspace_ui.page_history.clear();
        self.relic_workspace_ui
            .list_scroll
            .set_offset(Default::default());
        self.relic_search_now(cx);
    }
    pub fn relic_query_changed(&mut self, query: String, cx: &mut Context<Self>) {
        self.relic_workspace_ui.exact_reward_filter = None;
        self.live.relic_query = query;
        self.live.relic_offset = 0;
        self.relic_workspace_ui.page_history.clear();
        self.relic_workspace_ui
            .list_scroll
            .set_offset(Default::default());
        self.live.relic_loading = true;
        self.live.relic_error = None;
        self.live.relic_items.clear();
        self.live.relic_generation += 1;
        let generation = self.live.relic_generation;
        self.live.relic_pending = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(180))
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.live.relic_generation == generation {
                    this.relic_search_now(cx);
                }
            });
        }));
        cx.notify();
    }
    pub fn relic_search_now(&mut self, cx: &mut Context<Self>) {
        self.live.relic_generation += 1;
        self.live.relic_pending = None;
        self.live.relic_loading = true;
        self.live.relic_error = None;
        self.live.relic_items.clear();
        self.begin_relic_page();
        let command = LiveCommand::RelicSearch {
            generation: self.live.relic_generation,
            query: self
                .relic_workspace_ui
                .exact_reward_filter
                .as_ref()
                .map_or_else(
                    || self.live.relic_query.clone(),
                    |id| format!("{}{id}", nexus_domain::relic::EXACT_REWARD_QUERY_PREFIX),
                ),
            offset: self.live.relic_offset,
        };
        if self
            .core
            .commands
            .send(nexus_data_sync::Command::Live(command))
            .is_err()
        {
            self.live.relic_loading = false;
            self.live.relic_error =
                Some(choose("Сервис реликвий недоступен", "Relic service unavailable").into());
        }
        cx.notify();
    }
    fn find_exact_relic_target(&mut self, reward: &Reward, cx: &mut Context<Self>) {
        let label = reward.display_name(crate::i18n::is_english());
        self.relic_input
            .update(cx, |input, cx| input.set_text(label.clone(), cx));
        self.live.relic_pending = None;
        self.live.relic_query = label;
        self.live.relic_offset = 0;
        self.relic_workspace_ui.exact_reward_filter = Some(reward.id.clone());
        self.relic_workspace_ui.page_history.clear();
        self.relic_workspace_ui
            .list_scroll
            .set_offset(Default::default());
        self.relic_workspace_ui.show_detail = false;
        self.relic_search_now(cx);
    }

    pub(crate) fn open_relic_from_map(&mut self, id: String, cx: &mut Context<Self>) {
        self.navigate(2, cx);
        self.live.relic_slots[0].target_hint = None;
        self.set_relic_workspace(0, cx);
        self.live.relic_sources_open = false;
        self.section_scroll[2].set_offset(gpui::Point::default());
        let known_family = self.live.relic_slots[0]
            .family
            .iter()
            .find(|item| item.id == id)
            .map(|item| family_name(&item.name).unwrap_or(&item.name).to_owned());
        self.open_relic(id.clone(), cx);
        if let Some(query) = known_family {
            self.set_relic_query(query, cx);
        } else {
            self.live.relic_map_requested = Some(id);
        }
    }
    pub fn open_relic(&mut self, id: String, cx: &mut Context<Self>) {
        self.relic_workspace_ui.show_detail = true;
        self.relic_workspace_ui
            .detail_scroll
            .set_offset(Default::default());
        self.live.relic_sources_open = false;
        self.live.relic_map_requested = None;
        let slot = &self.live.relic_slots[self.live.active_slot];
        if slot.loading && slot.requested == id {
            cx.notify();
            return;
        }
        if let Some(item) = self.live.relic_slots[self.live.active_slot]
            .family
            .iter()
            .find(|item| item.id == id)
        {
            let quality = exact_refinement(item);
            let slot = &mut self.live.relic_slots[self.live.active_slot];
            slot.requested = id;
            if let Some(quality) = quality {
                slot.quality = quality;
            }
            if let Some(hint) = slot.target_hint.take() {
                self.live.reward_id = hint;
            }
            self.refresh_reward_prices(false, cx);
            cx.notify();
            return;
        }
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
        let Some(selected) = items
            .iter()
            .find(|i| i.id == slot.requested && i.category == "Relics")
        else {
            slot.family.clear();
            slot.loading = false;
            slot.error = Some(
                choose(
                    "Точный вариант реликвии не найден в ответе каталога.",
                    "Exact relic variant missing from catalogue response.",
                )
                .into(),
            );
            if self.live.relic_map_requested.as_ref() == Some(&slot.requested) {
                self.live.relic_map_requested = None;
            }
            cx.notify();
            return;
        };
        let quality = exact_refinement(selected);
        let family = family_name(&selected.name)
            .unwrap_or(&selected.name)
            .to_owned();
        let identity = relic_identity(selected).to_owned();
        let strict_identity = identity != selected.id;
        let requested = slot.requested.clone();
        slot.family = items
            .into_iter()
            .filter(|item| {
                item.category == "Relics"
                    && family_name(&item.name).unwrap_or(&item.name) == family
                    && if strict_identity {
                        relic_identity(item) == identity
                    } else {
                        item.id == requested
                    }
            })
            .collect();
        if let Some(quality) = quality {
            slot.quality = quality;
        }
        slot.loading = false;
        slot.error = None;
        // A comparison keeps independent selections; new groups stay empty until
        // the player chooses a relic. An explicit search target survives loading.
        if let Some(hint) = slot.target_hint.take()
            && slot.item().is_some_and(|item| {
                rewards(item).is_ok_and(|rows| rows.iter().any(|r| r.id == hint))
            })
        {
            self.live.reward_id = hint;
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
    // 0 is the catalogue, 1 comparison calculations, 2 comparison rewards, 3 Prime Vault.
    fn relic_squad_mode(&self) -> bool {
        matches!(self.relic_analysis_tab, 1 | 2)
    }
    fn relic_players(&self) -> usize {
        if self.relic_squad_mode() {
            self.players
        } else {
            1
        }
    }
    fn set_relic_workspace(&mut self, tab: usize, cx: &mut Context<Self>) {
        let changed_mode = self.relic_squad_mode() != matches!(tab, 1 | 2);
        self.relic_analysis_tab = tab;
        if changed_mode {
            self.relic_workspace_ui.show_detail = false;
            self.relic_workspace_ui
                .detail_scroll
                .set_offset(Default::default());
        }
        if !matches!(tab, 1 | 2) {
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
        let detail_only = self.compact && self.relic_workspace_ui.show_detail;
        let mut root = crate::design_ui::page(t)
            .w_full()
            .h_full()
            .min_h_0()
            .when(self.compact, |el| el.p_3())
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_between()
                    .items_center()
                    .gap_3()
                    .child(if self.compact {
                        div().text_lg().child(choose("Реликвии", "Relics"))
                    } else {
                        crate::design_ui::heading(
                            t,
                            "Реликвии",
                            if self.relic_analysis_tab == 3 {
                                "Ротация и доступность прайм-снаряжения"
                            } else if squad {
                                "Сравни реликвии, награды и стоимость"
                            } else {
                                "Награды, шансы выпадения и стоимость"
                            },
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_1()
                            .items_center()
                            .child(
                                accessible_button(
                                    t,
                                    self.relic_analysis_tab == 0,
                                    "relic-catalogue-mode",
                                    choose("Каталог", "Catalogue"),
                                )
                                .child(tr("Каталог"))
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.set_relic_workspace(0, cx)),
                                ),
                            )
                            .child(
                                accessible_button(
                                    t,
                                    squad,
                                    "relic-squad-mode",
                                    choose("Сравнение", "Comparison"),
                                )
                                .child(choose("Сравнение", "Comparison"))
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.set_relic_workspace(1, cx)),
                                ),
                            )
                            .child(
                                accessible_button(
                                    t,
                                    self.relic_analysis_tab == 3,
                                    "relic-vault-mode",
                                    choose("Прайм-хранилище", "Prime Vault"),
                                )
                                .child(choose("Прайм-хранилище", "Prime Vault"))
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.set_relic_workspace(3, cx)),
                                ),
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
                                        .child(choose("Виды реликвий", "Relic types")),
                                )
                                .child(
                                    accessible_button(
                                        t,
                                        false,
                                        "relic-group-less",
                                        choose("Уменьшить число видов", "Fewer relic types"),
                                    )
                                    .child("−")
                                    .when(self.players <= 1, |el| el.opacity(0.45))
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            if this.players > 1 {
                                                this.players -= 1;
                                                this.live.active_slot =
                                                    this.live.active_slot.min(this.players - 1);
                                                this.economy.own_player =
                                                    this.economy.own_player.min(this.players - 1);
                                                this.refresh_reward_prices(false, cx);
                                            }
                                        },
                                    )),
                                )
                                .child(
                                    div()
                                        .w(px(32.))
                                        .text_center()
                                        .child(self.players.to_string()),
                                )
                                .child(
                                    accessible_button(
                                        t,
                                        false,
                                        "relic-group-more",
                                        choose("Добавить вид реликвии", "Add relic type"),
                                    )
                                    .child("+")
                                    .when(self.players >= MAX_RELIC_GROUPS, |el| el.opacity(0.45))
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            if this.players < MAX_RELIC_GROUPS {
                                                this.live.active_slot = this.players;
                                                this.players += 1;
                                                this.relic_workspace_ui.show_detail = false;
                                                this.refresh_reward_prices(false, cx);
                                            }
                                        },
                                    )),
                                ),
                        )
                    }),
            );
        if self.relic_analysis_tab == 3 {
            return root.child(self.prime_vault_view(cx));
        }
        root = root.when(squad && !self.compact && self.players <= 4, |root| {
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
                                .child(div().text_xs().text_color(rgb(t.muted)).child(tr(format!(
                                    "{} {}",
                                    choose("Реликвия", "Relic"),
                                    index + 1
                                ))))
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
                                .child(div().text_xs().text_color(rgb(t.muted)).child(
                                    if selected.item().is_some() {
                                        selected.quality.label().to_owned()
                                    } else {
                                        choose("Не выбрана", "Not selected").to_owned()
                                    },
                                )),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.live.active_slot = index;
                            this.relic_workspace_ui.show_detail =
                                !this.live.relic_slots[index].family.is_empty();
                            this.relic_workspace_ui
                                .detail_scroll
                                .set_offset(Default::default());
                            cx.notify();
                        }))
                    })),
            )
        });
        if squad && (self.compact || self.players > 4) {
            root = root.child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_1()
                    .items_center()
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(t.muted))
                            .child(choose("Выбрать реликвию", "Select relic")),
                    )
                    .children((0..self.players).map(|index| {
                        let assigned = self.live.relic_slots[index].item();
                        button(t, active == index)
                            .id(("compact-squad-slot", index))
                            .min_h(px(30.))
                            .text_xs()
                            .px_2()
                            .py_1()
                            .child(if let Some(item) = assigned {
                                format!(
                                    "{} · {}",
                                    index + 1,
                                    family_name(&item.name).unwrap_or(&item.name)
                                )
                            } else {
                                format!("{} · +", index + 1)
                            })
                            .tab_index(0)
                            .aria_label(format!("{} {}", choose("Реликвия", "Relic"), index + 1))
                            .focus_visible(move |el| el.border_color(rgb(t.accent)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.live.active_slot = index;
                                this.relic_workspace_ui.show_detail =
                                    !this.live.relic_slots[index].family.is_empty();
                                this.relic_workspace_ui
                                    .detail_scroll
                                    .set_offset(Default::default());
                                cx.notify();
                            }))
                    })),
            );
        }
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
            .flex_1()
            .min_h_0()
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
                        format!(
                            "{} {}",
                            choose("Выбор реликвии", "Choose relic"),
                            active + 1
                        )
                    } else {
                        "Каталог реликвий".to_owned()
                    })),
            );
        list = list.child(div().text_xs().text_color(rgb(t.muted)).child(choose(
            "Поиск по названию реликвии, снаряжения или его детали.",
            "Search by relic, equipment or part name.",
        )));
        if self.relic_workspace_ui.exact_reward_filter.is_some() {
            list = list.child(
                div()
                    .flex()
                    .gap_1()
                    .items_center()
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(t.accent))
                            .flex_1()
                            .child(choose("Точный предмет", "Exact reward")),
                    )
                    .child(
                        accessible_button(
                            t,
                            false,
                            "relic-exact-reset",
                            choose("Снять точный фильтр", "Clear exact filter"),
                        )
                        .child("×")
                        .on_click(
                            cx.listener(|this, _, _, cx| this.set_relic_query(String::new(), cx)),
                        ),
                    ),
            );
        }
        if self.compact && (slot.item().is_some() || slot.loading || slot.error.is_some()) {
            list = list.child(
                button(t, true)
                    .id("resume-relic-detail")
                    .text_xs()
                    .child(choose("К выбранной реликвии →", "Selected relic →"))
                    .tab_index(0)
                    .focus_visible(move |el| el.border_color(rgb(t.accent)))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.relic_workspace_ui.show_detail = true;
                        cx.notify();
                    })),
            );
        }
        if self.live.relic_loading || self.live.relic_items.is_empty() {
            list = list.child(div().p_3().text_sm().text_color(rgb(t.muted)).child(
                if self.live.relic_loading {
                    choose("Поиск…", "Searching…")
                } else if self.live.relic_error.is_some() {
                    choose(
                        "Нет доступных результатов поиска. Повтори запрос.",
                        "No available search results. Try again.",
                    )
                } else {
                    choose("Реликвии не найдены", "No matching relics")
                },
            ));
        }
        // Database supplies a naturally sorted look-ahead page. Keep one row per family;
        // refinements belong to the selected relic's own inspector only.
        let page_count = relic_page_end(&self.live.relic_items);
        let mut families: Vec<Vec<&CatalogItem>> = Vec::new();
        for item in self
            .live
            .relic_items
            .iter()
            .take(if self.live.relic_loading || detail_only {
                0
            } else {
                page_count
            })
        {
            let identity = relic_identity(item);
            if let Some(group) = families
                .iter_mut()
                .find(|group| relic_identity(group[0]) == identity)
            {
                group.push(item);
            } else {
                families.push(vec![item]);
            }
        }
        const FAMILY_HEIGHT: f32 = 64.;
        const FAMILY_GAP: f32 = 8.;
        let artwork = crate::media_ui::ArtworkWindow::for_scroll(
            families.len(),
            1,
            FAMILY_HEIGHT,
            FAMILY_GAP,
            &self.relic_workspace_ui.list_scroll,
            480.,
        );
        let mut labels = std::collections::BTreeMap::new();
        for family in &families {
            let label = family_name(&family[0].name).unwrap_or(&family[0].name);
            *labels.entry(label).or_insert(0usize) += 1;
        }
        let mut family_rows = div()
            .id("relic-selector-scroll")
            .flex()
            .flex_col()
            .gap(px(FAMILY_GAP))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.relic_workspace_ui.list_scroll);
        for (index, family) in families.into_iter().enumerate() {
            let first = family[0];
            let name = family_name(&first.name).unwrap_or(&first.name);
            let identity = relic_identity(first);
            let duplicate = labels.get(name).copied().unwrap_or_default() > 1;
            let current = slot.item().filter(|item| relic_identity(item) == identity);
            let selected = current.is_some();
            let id = current.unwrap_or(first).id.clone();
            let hits = first.data["_relicSearchMatches"].as_array();
            let target_hint = hits
                .filter(|rows| rows.len() == 1)
                .and_then(|rows| rows[0]["id"].as_str())
                .map(str::to_owned);
            let matching_label = hits.and_then(|rows| {
                let first = rows.first()?;
                let name = if crate::i18n::is_english() {
                    first["name"].as_str()
                } else {
                    first["name_ru"].as_str().or_else(|| first["name"].as_str())
                }?;
                Some(if rows.len() > 1 {
                    format!("{name} +{}", rows.len() - 1)
                } else {
                    name.to_owned()
                })
            });

            let concrete = nexus_domain::acquisition::relic_aliases(&first.name).is_some();
            family_rows = family_rows.child(
                button(t, selected)
                    .id(format!("relic-family-{}", first.id))
                    .role(gpui::Role::Button)
                    .h(px(FAMILY_HEIGHT))
                    .flex_shrink_0()
                    .overflow_hidden()
                    .p_1()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap_2()
                    .tab_index(0)
                    .aria_label(if let Some(label) = &matching_label {
                        format!("{name} · {label}")
                    } else if duplicate {
                        format!("{name} / {identity}")
                    } else {
                        name.to_owned()
                    })
                    .focus_visible(move |el| el.border_color(rgb(t.accent)))
                    .when_some(matching_label.clone(), |row, label| {
                        row.tooltip(move |_, cx| {
                            cx.new(|_| RelicMatchTooltip(label.clone(), t)).into()
                        })
                    })
                    .child(self.item_image_if_visible(&first.id, 36., artwork.rank(index)))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_sm().line_clamp(1).child(name.to_owned()))
                            .when(selected, |row| {
                                row.child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(t.accent))
                                        .child(slot.quality.label()),
                                )
                            })
                            .when_some(matching_label.clone(), |row, label| {
                                row.child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(t.accent))
                                        .line_clamp(1)
                                        .child(label),
                                )
                            })
                            .when(
                                !selected
                                    && matching_label.is_none()
                                    && !duplicate
                                    && !crate::i18n::is_english()
                                    && !first.name_ru.is_empty(),
                                |row| {
                                    row.child(
                                        div()
                                            .text_xs()
                                            .text_color(rgb(t.muted))
                                            .line_clamp(1)
                                            .child(first.name_ru.clone()),
                                    )
                                },
                            )
                            .when(duplicate, |row| {
                                row.child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(t.muted))
                                        .line_clamp(1)
                                        .child(format!(
                                            "ID: {}",
                                            identity.rsplit('/').next().unwrap_or(identity)
                                        )),
                                )
                            }),
                    )
                    .child(div().text_xs().text_color(rgb(t.muted)).child("›"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if concrete {
                            this.live.relic_slots[this.live.active_slot].target_hint =
                                target_hint.clone();
                            this.open_relic(id.clone(), cx);
                        } else {
                            this.open_full_item(id.clone(), cx);
                        }
                    })),
            );
        }
        list = list.child(family_rows);
        if !self.live.relic_loading {
            list = list.child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .gap_2()
                    .items_center()
                    .when(self.live.relic_offset > 0, |row| {
                        row.child(
                            button(t, false)
                                .id("relic-prev")
                                .child("‹")
                                .aria_label(choose("Предыдущая страница", "Previous page"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.live.relic_offset =
                                        this.relic_workspace_ui.page_history.pop().unwrap_or_else(
                                            || this.live.relic_offset.saturating_sub(RELIC_PAGE),
                                        );
                                    this.relic_workspace_ui
                                        .list_scroll
                                        .set_offset(Default::default());
                                    this.relic_search_now(cx);
                                })),
                        )
                    })
                    .child(div().text_xs().text_color(rgb(t.muted)).child(format!(
                        "{} {}",
                        choose("Страница", "Page"),
                        self.relic_workspace_ui.page_history.len() + 1
                    )))
                    .when(
                        self.live.relic_items.len() > page_count && page_count > 0,
                        |row| {
                            row.child(
                                button(t, false)
                                    .id("relic-next")
                                    .child("›")
                                    .aria_label(choose("Следующая страница", "Next page"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.relic_workspace_ui
                                            .page_history
                                            .push(this.live.relic_offset);
                                        this.live.relic_offset += page_count;
                                        this.relic_workspace_ui
                                            .list_scroll
                                            .set_offset(Default::default());
                                        this.relic_search_now(cx);
                                    })),
                            )
                        },
                    ),
            );
        }
        let selector = div()
            .id("relic-selector")
            .flex()
            .flex_col()
            .when(!self.compact, |el| {
                el.w(px(246.))
                    .pr_3()
                    .border_r_1()
                    .border_color(gpui::rgba((t.foreground << 8) | 0x14))
            })
            .when(self.compact, |el| el.flex_1().w_full())
            .min_h_0()
            .flex_shrink_0()
            .child(list);
        // A compact catalogue never renders the hidden reward cards or queues their artwork.
        if self.compact && !detail_only {
            return root.child(selector);
        }
        let mut setup = div().flex().flex_col().gap_2();
        if detail_only {
            setup = setup.child(
                button(t, false)
                    .id("relic-detail-back")
                    .role(gpui::Role::Button)
                    .aria_label(choose("К каталогу", "Back to catalogue"))
                    .child(choose("← К каталогу", "← Back to catalogue"))
                    .text_xs()
                    .tab_index(0)
                    .focus_visible(move |el| el.border_color(rgb(t.accent)))
                    .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                        if matches!(event.keystroke.key.as_str(), "escape") {
                            this.relic_workspace_ui.show_detail = false;
                            window.focus(&this.relic_input.focus_handle(cx), cx);
                            cx.notify();
                            cx.stop_propagation();
                        }
                    }))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.relic_workspace_ui.show_detail = false;
                        window.focus(&this.relic_input.focus_handle(cx), cx);
                        cx.notify();
                    })),
            );
        }
        if let Some(e) = &slot.error {
            let retry = slot.requested.clone();
            setup = setup.child(
                panel(t)
                    .p_2()
                    .gap_1()
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(t.accent))
                            .child(tr(e.clone())),
                    )
                    .when(!retry.is_empty(), |el| {
                        el.child(
                            button(t, false)
                                .id("relic-family-retry")
                                .child(choose("Повторить", "Retry"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_relic(retry.clone(), cx)
                                })),
                        )
                    }),
            );
        }
        if let Some(item) = slot.item() {
            let id = item.id.clone();
            setup = setup.child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(self.item_image(&item.id, if self.compact { 48. } else { 64. }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(div().text_xs().text_color(rgb(t.muted)).child(tr(if squad {
                                format!("{} {}", choose("Реликвия", "Relic"), active + 1)
                            } else {
                                "Выбранная реликвия".to_owned()
                            })))
                            .child(
                                div()
                                    .text_size(px(if self.compact { 18. } else { 20. }))
                                    .line_height(px(24.))
                                    .child(tr(family_name(&item.name)
                                        .unwrap_or(&item.name)
                                        .to_owned())),
                            ),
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
                        let exists = slot.variant(q).is_some();
                        button(t, slot.quality == q)
                            .id(("quality", index))
                            .role(gpui::Role::Button)
                            .aria_selected(slot.quality == q)
                            .min_h(px(32.))
                            .text_xs()
                            .px_2()
                            .py_1()
                            .when(!exists, |el| el.opacity(0.5))
                            .tab_index(0)
                            .aria_label(q.label())
                            .focus_visible(move |el| el.border_color(rgb(t.accent)))
                            .child(if exists {
                                q.label().to_owned()
                            } else {
                                format!("{} · {}", q.label(), choose("нет данных", "unavailable"))
                            })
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
                            accessible_button(
                                t,
                                false,
                                "relic-clear-group",
                                choose("Очистить выбранную реликвию", "Clear selected relic"),
                            )
                            .child(choose("Убрать из сравнения", "Clear selection"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.live.relic_slots[this.live.active_slot] = RelicSlot::default();
                                this.relic_workspace_ui.show_detail = false;
                                this.refresh_reward_prices(false, cx);
                            })),
                        )
                    })
                    .child(
                        button(t, self.live.relic_sources_open)
                            .id("relic-acquisition")
                            .role(gpui::Role::Button)
                            .text_xs()
                            .tab_index(0)
                            .aria_label(choose(
                                "Показать источники выбранной реликвии",
                                "Show sources for selected relic",
                            ))
                            .focus_visible(move |s| s.border_color(rgb(t.accent)))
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
                let name = family_name(&item.name).unwrap_or(&item.name);
                let duplicate = self.live.relic_items.iter().any(|other| {
                    family_name(&other.name).unwrap_or(&other.name) == name
                        && relic_identity(other) != relic_identity(item)
                });
                setup = setup.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(div().text_xs().text_color(rgb(t.accent)).child(format!(
                            "{}: {}",
                            choose("Источники", "Sources"),
                            item.name
                        )))
                        .when(duplicate, |el| {
                            el.child(
                                div().text_xs().text_color(rgb(t.muted)).child(
                                    relic_identity(item)
                                        .rsplit('/')
                                        .next()
                                        .unwrap_or(&item.id)
                                        .to_owned(),
                                ),
                            )
                        })
                        .child(self.acquisition_panel(item, true, cx)),
                );
            }
        } else {
            setup = setup.child(panel(t).child(crate::design_ui::heading(
                t,
                "Выбери реликвию",
                if slot.loading {
                    "Загружаем варианты…"
                } else if squad {
                    "Выбери реликвию или найди нужную деталь по названию"
                } else {
                    "Выбери реликвию в каталоге, чтобы увидеть награды и цены"
                },
            )));
        }
        setup = setup.when(slot.item().is_some(), |setup| {
            let open = self.relic_workspace_ui.price_filters_open;
            let summary = format!(
                "{} · {} · {}",
                crate::market_ui::platform_label(PLATFORMS[self.live.platform]),
                price_method_label(self.live.price_method),
                if self.live.crossplay {
                    choose("Кроссплей вкл.", "Crossplay on")
                } else {
                    choose("Кроссплей выкл.", "Crossplay off")
                }
            );
            setup.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .child(
                                accessible_button(
                                    t,
                                    open,
                                    "ev-price-filters",
                                    choose("Настройки цен", "Price settings"),
                                )
                                .aria_expanded(open)
                                .text_xs()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(div().min_w_0().child(summary))
                                .child(crate::shell_ui::lucide_icon(
                                    if open { "chevron-up" } else { "chevron-down" },
                                    t.muted,
                                    16.,
                                ))
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.relic_workspace_ui.price_filters_open =
                                            !this.relic_workspace_ui.price_filters_open;
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                accessible_button(
                                    t,
                                    false,
                                    "ev-refresh",
                                    choose("Обновить цены", "Refresh prices"),
                                )
                                .text_xs()
                                .child(if self.live.price_loading {
                                    choose("Цены загружаются…", "Loading prices…")
                                } else {
                                    choose("Обновить цены", "Refresh prices")
                                })
                                .on_click(cx.listener(
                                    |this, _, _, cx| this.refresh_reward_prices(true, cx),
                                )),
                            ),
                    )
                    .when(open, |el| {
                        el.child(
                            panel(t)
                                .p_3()
                                .gap_2()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(t.muted))
                                        .child(choose("Платформа", "Platform")),
                                )
                                .child(div().flex().flex_wrap().gap_1().children(
                                    PLATFORMS.into_iter().enumerate().map(|(i, platform)| {
                                        let label = crate::market_ui::platform_label(platform);
                                        accessible_button(
                                            t,
                                            self.live.platform == i,
                                            ("ev-platform", i),
                                            label,
                                        )
                                        .text_xs()
                                        .child(label)
                                        .on_click(
                                            cx.listener(move |this, _, _, cx| {
                                                if this.live.platform != i {
                                                    this.live.platform = i;
                                                    this.live.reward_quotes.clear();
                                                    this.live.orders = None;
                                                    this.live.order_generation += 1;
                                                    this.refresh_reward_prices(false, cx);
                                                }
                                            }),
                                        )
                                    }),
                                ))
                                .child(
                                    accessible_button(
                                        t,
                                        self.live.crossplay,
                                        "ev-crossplay",
                                        choose("Кроссплей", "Crossplay"),
                                    )
                                    .text_xs()
                                    .child(if self.live.crossplay {
                                        choose("Кроссплей · вкл.", "Crossplay · on")
                                    } else {
                                        choose("Кроссплей · выкл.", "Crossplay · off")
                                    })
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            this.live.crossplay = !this.live.crossplay;
                                            this.live.reward_quotes.clear();
                                            this.live.orders = None;
                                            this.live.order_generation += 1;
                                            this.refresh_reward_prices(false, cx);
                                        },
                                    )),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(t.muted))
                                        .child(choose("Метод расчёта цены", "Price method")),
                                )
                                .child(
                                    div().flex().flex_wrap().gap_1().children(
                                        [PriceMethod::MedianSell, PriceMethod::BestBuy]
                                            .into_iter()
                                            .enumerate()
                                            .map(|(i, method)| {
                                                accessible_button(
                                                    t,
                                                    self.live.price_method == method,
                                                    ("ev-method", i),
                                                    price_method_label(method),
                                                )
                                                .text_xs()
                                                .child(price_method_label(method))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    if this.live.price_method != method {
                                                        this.live.price_method = method;
                                                        this.live.reward_quotes.clear();
                                                        this.refresh_reward_prices(false, cx);
                                                    }
                                                }))
                                            }),
                                    ),
                                ),
                        )
                    }),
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
        let comparison_slots = &self.live.relic_slots[..self.relic_players()];
        let rows: Vec<_> = comparison_slots
            .iter()
            .map(|s| {
                s.item()
                    .and_then(|item| rewards(item).ok())
                    .unwrap_or_default()
            })
            .collect();
        let selected = rows.iter().filter(|row| !row.is_empty()).count();
        let distributions = if selected == 0 {
            Err(choose(
                "Выбери реликвию с полной таблицей наград",
                "Choose a relic with a complete reward table",
            ))
        } else {
            Ok(rows)
        };
        match distributions {
            Err(e) => {
                calc = calc.child(div().text_color(rgb(t.muted)).child(e));
                reward_view = reward_view.child(panel(t).child(e));
            }
            Ok(rows) => {
                let prices = |ducats: bool| {
                    rows.iter()
                        .filter(|row| !row.is_empty())
                        .map(|row| {
                            row.iter()
                                .map(|reward| {
                                    let price = if reward.id == FORMA_BLUEPRINT {
                                        Some(0.)
                                    } else {
                                        self.live.reward_quotes.get(&reward.id).and_then(|q| {
                                            if ducats { q.ducats } else { q.platinum }
                                        })
                                    };
                                    (reward.chance, price)
                                })
                                .collect::<Vec<_>>()
                        })
                        .collect::<Vec<_>>()
                };
                let mut valuation = div()
                    .grid()
                    .grid_cols(if self.compact { 1 } else { 2 })
                    .gap_2();
                for (ducats, label) in [
                    (false, choose("Ожидаемая платина", "Expected platinum")),
                    (true, choose("Ожидаемые дукаты", "Expected ducats")),
                ] {
                    if let Ok(ev) = independent_opening_ev(&prices(ducats)) {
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
                                div()
                                    .text_xs()
                                    .text_color(rgb(t.muted))
                                    .child(if ev.complete {
                                        choose(
                                            "По одному открытию каждой реликвии",
                                            "One opening per relic",
                                        )
                                        .to_owned()
                                    } else {
                                        choose(
                                            "Нижняя оценка · цены неполные",
                                            "Lower bound · missing prices",
                                        )
                                        .to_owned()
                                    }),
                            ),
                        );
                    }
                }
                calc = div().flex().flex_col().gap_3().child(valuation).child(calc);
                if selected != rows.len() {
                    calc = calc.child(div().text_xs().text_color(rgb(t.accent)).child(format!(
                        "{} {selected}/{} · {}",
                        choose("Рассчитано видов:", "Relic types calculated:"),
                        rows.len(),
                        choose(
                            "невыбранные и неполные исключены",
                            "unselected and incomplete excluded"
                        )
                    )));
                }
                let target = self
                    .squad_rewards()
                    .into_iter()
                    .find(|r| r.id == self.live.reward_id);
                let mut target_chances = Vec::new();
                let mut group_cards = div().flex().flex_col().gap_2();
                for (index, (row, selected_slot)) in rows.iter().zip(comparison_slots).enumerate() {
                    let Some(item) = selected_slot.item() else {
                        continue;
                    };
                    if row.is_empty() {
                        group_cards =
                            group_cards.child(panel(t).gap_1().child(item.name.clone()).child(
                                choose("Таблица наград неполная", "Incomplete reward table"),
                            ));
                        continue;
                    }
                    let name = item.name.clone();
                    let row_value = |ducats: bool| {
                        let points =
                            row.iter()
                                .map(|r| {
                                    let value = if r.id == FORMA_BLUEPRINT {
                                        Some(0.)
                                    } else {
                                        self.live.reward_quotes.get(&r.id).and_then(|q| {
                                            if ducats { q.ducats } else { q.platinum }
                                        })
                                    };
                                    (r.chance, value)
                                })
                                .collect::<Vec<_>>();
                        best_reward_ev(&[points]).ok().map_or_else(
                            || "—".into(),
                            |ev| {
                                format!(
                                    "{}{:.2}",
                                    if ev.complete { "" } else { "≥" },
                                    ev.lower_bound
                                )
                            },
                        )
                    };
                    let mut line = panel(t)
                        .p_2()
                        .gap_1()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(self.item_image(&item.id, 32.))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .flex()
                                        .flex_col()
                                        .gap_1()
                                        .child(div().text_xs().text_color(rgb(t.muted)).child(
                                            format!(
                                                "{} {}",
                                                choose("Реликвия", "Relic"),
                                                index + 1
                                            ),
                                        ))
                                        .child(div().text_sm().line_clamp(1).child(name)),
                                )
                                .child(div().text_xs().text_color(rgb(t.accent)).child(format!(
                                    "{} {} / {} {}",
                                    row_value(false),
                                    choose("пл.", "plat."),
                                    row_value(true),
                                    choose("дук.", "duc.")
                                ))),
                        )
                        .child(div().text_xs().text_color(rgb(t.muted)).child(choose(
                            "Средняя ценность одной награды",
                            "Expected value per reward",
                        )));
                    if let Some(target) = &target {
                        let total: f64 = row.iter().map(|r| r.chance).sum();
                        let chance = (row
                            .iter()
                            .filter(|r| r.id == target.id)
                            .map(|r| r.chance)
                            .sum::<f64>()
                            / total)
                            .clamp(0., 1.);
                        target_chances.push(chance);
                        line = line.child(div().text_xs().child(if chance == 0. {
                            choose(
                                "Целевой награды нет в этой реликвии",
                                "Target reward absent from this relic",
                            )
                            .to_owned()
                        } else {
                            format!("{} {:.2}%", choose("Шанс:", "Chance:"), chance * 100.)
                        }));
                    }
                    group_cards = group_cards.child(line);
                }
                if let Some(target) = target
                    && let Ok(chance) = independent_target_chance(&target_chances)
                {
                    let target_for_search = target.clone();
                    let target_panel = panel(t)
                        .gap_2()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(rgb(t.muted))
                                                .child(choose("Целевая награда", "Target reward")),
                                        )
                                        .child(
                                            div().text_sm().line_clamp(2).child(
                                                target.display_name(crate::i18n::is_english()),
                                            ),
                                        ),
                                )
                                .child(
                                    accessible_button(
                                        t,
                                        false,
                                        "relic-target-change",
                                        choose("Выбрать целевую награду", "Choose target reward"),
                                    )
                                    .child(choose("Изменить", "Change"))
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            this.set_relic_workspace(2, cx);
                                        },
                                    )),
                                ),
                        )
                        .child(
                            div()
                                .text_2xl()
                                .text_color(rgb(t.accent))
                                .child(format!("{:.2}%", chance * 100.)),
                        )
                        .child(div().text_xs().text_color(rgb(t.muted)).child(choose(
                            "Хотя бы одна целевая награда из выбранных реликвий",
                            "At least one target reward from the selected relics",
                        )));
                    calc = calc.child(
                        target_panel.child(
                            accessible_button(
                                t,
                                false,
                                "relic-find-target",
                                choose(
                                    "Найти реликвии с этой наградой",
                                    "Find relics with this reward",
                                ),
                            )
                            .child(choose(
                                "Реликвии с этой наградой →",
                                "Relics with this reward →",
                            ))
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.find_exact_relic_target(&target_for_search, cx)
                                },
                            )),
                        ),
                    );
                }
                calc = calc.child(group_cards);
                let traces: u32 = rows
                    .iter()
                    .zip(comparison_slots)
                    .filter(|(r, _)| !r.is_empty())
                    .map(|(_, s)| s.quality.traces())
                    .sum();
                calc = calc.child(div().text_sm().child(format!("{} {traces}", choose("Следы для улучшения из Intact:", "Traces to refine from Intact:"))))
                    .child(div().text_xs().text_color(rgb(t.muted)).child(choose("Каждая выбранная реликвия открывается один раз и приносит одну случайную награду. Это не расчёт выбора лучшей награды отрядом. Цены не гарантируют продажу; неизвестные цены не считаются известным нулём.", "Each selected relic is opened once and yields one random reward. This is not a squad's best-reward calculation. Prices do not guarantee sales; unknown prices are not known zeros.")));
                calc = calc.child(
                    button(t, self.economy.expanded)
                        .id("toggle-relic-economy")
                        .child(if self.economy.expanded {
                            choose(
                                "Скрыть экономику выбранной реликвии",
                                "Hide selected relic economics",
                            )
                        } else {
                            choose("Экономика выбранной реликвии", "Selected relic economics")
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.economy.expanded = !this.economy.expanded;
                            cx.notify();
                        })),
                );
                if self.economy.expanded {
                    calc = calc.child(self.relic_economy_panel(cx));
                }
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
                                        .filter(|q| {
                                            q.error.is_none()
                                                && q.fetched_at.is_some_and(|at| {
                                                    let elapsed = now().saturating_sub(at);
                                                    (0..60).contains(&elapsed)
                                                })
                                        })
                                        .and_then(|q| q.platinum),
                                    !goals_incomplete
                                        && (view.plan.goals.is_empty()
                                            || !reward.name.ends_with(" Blueprint")
                                            || crate::i18n::item_labels(&reward.id).is_some()),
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
                // Reward cards are bounded by the selected relic groups.
                // The calculator tab never renders them, so do not queue its hidden art.
                for (index, r) in squad_rewards.iter().enumerate() {
                    let quote = self.live.reward_quotes.get(&r.id);
                    let value = reward_market_label(r, quote);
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
                                if rows.is_empty() {
                                    format!("{}: —", i + 1)
                                } else {
                                    format!("{}: {:.2}%", i + 1, chance)
                                }
                            } else {
                                format!("{}: {chance:.2}%", crate::i18n::choose("Шанс", "Chance"))
                            }
                        })
                        .collect::<Vec<_>>()
                        .join(" · ");
                    let id = r.id.clone();

                    let mut row = button(t, self.live.reward_id == r.id)
                        .id(format!("relic-reward-{}", r.id))
                        .role(gpui::Role::Button)
                        .tab_index(0)
                        .focus_visible(move |el| el.border_color(rgb(t.accent)))
                        .aria_label(r.display_name(crate::i18n::is_english()))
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
                                .child(tr(self.item_image_if_visible(
                                    r.image_id(),
                                    40.,
                                    (self.relic_analysis_tab != 1).then_some(index),
                                )))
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
                                                    .child(tr((if r.id == FORMA_BLUEPRINT {
                                                        Some(0.)
                                                    } else {
                                                        quote.and_then(|q| q.ducats)
                                                    })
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
                                && crate::i18n::item_labels(&r.id).is_none());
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
                                    "{}{}",
                                    reward_quote_note(r, q, self.live.price_method),
                                    q.fetched_at
                                        .map(|time| format!(
                                            " · {}{}",
                                            crate::i18n::text(&age(time)),
                                            if now().saturating_sub(time) >= 60 {
                                                choose(" · УСТАРЕЛО", " · STALE")
                                            } else {
                                                ""
                                            }
                                        ))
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
                [
                    choose("Сравнение", "Comparison"),
                    choose("Награды и цель", "Rewards & target"),
                ]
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
        let inspector = div()
            .id("relic-calculator-scroll")
            .track_scroll(&self.relic_workspace_ui.detail_scroll)
            .flex()
            .flex_col()
            .gap_3()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .overflow_y_scroll()
            .child(setup.flex_shrink_0())
            .when(squad, |el| el.child(tabs.flex_shrink_0()))
            .child(
                div()
                    .id("relic-analysis-scroll")
                    .w_full()
                    .flex_shrink_0()
                    .child(analysis),
            );
        if self.compact {
            root.child(inspector)
        } else {
            root.child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .gap_3()
                    .child(selector)
                    .child(inspector),
            )
        }
    }
}

#[cfg(test)]
mod workspace_tests {
    use super::*;
    fn item(name: String) -> CatalogItem {
        CatalogItem {
            id: name.clone(),
            name,
            name_ru: String::new(),
            category: "Relics".into(),
            description: String::new(),
            description_ru: String::new(),
            data: serde_json::json!({}),
        }
    }
    #[test]
    fn exact_family_identity_is_not_display_name() {
        let mut a = item("Lith A1 Intact".into());
        a.id = "DuplicateABronze".into();
        let mut refined = item("Lith A1 Radiant".into());
        refined.id = "DuplicateAPlatinum".into();
        let mut b = a.clone();
        b.id = "DuplicateBBronze".into();
        assert_eq!(relic_identity(&a), relic_identity(&refined));
        assert_ne!(relic_identity(&a), relic_identity(&b));
        let slot = RelicSlot {
            family: vec![a.clone(), b, refined],
            requested: a.id.clone(),
            quality: Refinement::Intact,
            target_hint: None,
            ..Default::default()
        };
        assert_eq!(slot.item().unwrap().id, a.id);
        assert!(slot.variant(Refinement::Exceptional).is_none());
    }

    #[test]
    fn page_does_not_split_last_family() {
        let mut items: Vec<_> = (0..47).map(|i| item(format!("Lith A{i} Intact"))).collect();
        items.extend([
            item("Axi A1 Intact".into()),
            item("Axi A1 Exceptional".into()),
        ]);
        assert_eq!(relic_page_end(&items), 47);
        assert_eq!(relic_page_end(&items[..48]), 48);
        assert_eq!(relic_page_end(&[]), 0);
    }
    #[test]
    fn unknown_market_price_is_not_zero_or_untradable() {
        let reward = Reward {
            id: "unknown".into(),
            name: "test".into(),
            name_ru: None,
            art_id: None,
            chance: 0.5,
            rarity: "".into(),
            market_id: None,
        };
        let value = reward_market_label(&reward, None);
        assert!(value == "Цена неизвестна" || value == "Price unknown");
        let forma = Reward {
            id: FORMA_BLUEPRINT.into(),
            ..reward
        };
        let value = reward_market_label(&forma, None);
        assert!(value == "Не продаётся" || value == "Not tradable");
    }
}
