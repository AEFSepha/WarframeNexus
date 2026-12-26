//! Source-aware mission rewards and regional resource hints for the chart drill-down.
use crate::{
    Nexus,
    design_ui::{button, panel},
    i18n::choose,
};
use gpui::{Context, Div, SharedString, div, prelude::*, px, rgb, rgba};
use nexus_domain::{
    acquisition::percent,
    star_chart::{ChartData, ChartNode},
};
use nexus_glass::THEMES;

impl Nexus {
    pub(crate) fn chart_rewards_view(
        &self,
        data: &ChartData,
        node: &ChartNode,
        relics_only: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = THEMES[self.theme];
        let mut root = panel(t).p_3().gap_2().child(
            div()
                .text_lg()
                .child(choose("Исходные награды миссии", "Base mission rewards")),
        );
        if self.farm.steel_path {
            if node.id.starts_with("TauNode")
                && matches!(node.region_en.as_str(), "Fornax" | "Perita")
            {
                root=root.child(div().text_sm().child(choose("Тау: при победе над братом Хокра — 2 эссенции стали и один из пяти эксклюзивных мистификаторов. Это награда боя, а не гарантированная награда каждой миссии.", "Tau: defeating a Hokra brother awards 2 Steel Essence and one of five exclusive Arcanes. This is an encounter reward, not a guaranteed mission reward.")));
                if node.id == "TauNode153" && node.name == "Garnet" {
                    root=root.child(div().text_sm().child(choose("Garnet: 10 × Дистиллированный Лашали при победе над Древним Молотильщиком (5 в обычном режиме).", "Garnet: 10 × Distilled Lashali for defeating Ancient Thumper (5 on Normal Path).")));
                }
            }
            root = root.child(div().text_xs().text_color(rgb(t.muted)).child(choose("Отдельные вероятности наград Стального пути пока не подтверждены таблицей. Обычные шансы не переносим в этот режим.","No separately verified Steel Path probability table yet. Normal chances are not carried over.")));
        } else if let Some(rows) = data.mission_rewards.get(&node.id) {
            root = root.child(div().text_xs().text_color(rgb(t.muted)).child(format!(
                    "{} · {}",
                    choose(
                        "Таблица DE / WFCD · базовые шансы; награды событий могут отличаться",
                        "DE / WFCD · base odds; event rewards may differ"
                    ),
                    data.mission_table_at
                        .map(|at| crate::i18n::text(&crate::live_ui::age(at)))
                        .unwrap_or_else(|| "—".into())
                )));
            let mut list = div().id("chart-mission-reward-scroll").flex().flex_col();
            let mut last = None;
            for (i, row) in rows.iter().enumerate() {
                if relics_only && !(row.is_relic && row.catalog_id.is_some()) {
                    continue;
                }
                let source = &row.row;
                let group = (&source.node.mode, &source.rotation, source.node.event);
                if last != Some(group) {
                    last = Some(group);
                    let mode = crate::live_ui::world_word(&source.node.mode);
                    let rotation = source
                        .rotation
                        .as_ref()
                        .map(|r| format!(" · {} {r}", choose("Ротация", "Rotation")))
                        .unwrap_or_default();
                    list = list.child(div().py_2().text_sm().text_color(rgb(t.accent)).child(
                        format!(
                            "{mode}{rotation}{}",
                            if source.node.event {
                                choose(" · Событие (условие)", " · Event (conditional)")
                            } else {
                                ""
                            }
                        ),
                    ));
                }
                let name = if crate::i18n::is_english() {
                    source.raw_reward.clone()
                } else if let Some(ru) = &row.localized_name {
                    source
                        .quantity
                        .map(|q| format!("{q} × {ru}"))
                        .unwrap_or_else(|| ru.clone())
                } else {
                    format!("{} (ориг.)", source.raw_reward)
                };
                let mut reward = div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_1()
                    .py_2()
                    .border_t_1()
                    .border_color(rgba(t.border))
                    .child(div().w_full().min_w_0().text_sm().child(name));
                if let Some(id) = &row.catalog_id {
                    let id = id.clone();

                    let is_relic = row.is_relic;
                    reward = reward.child(
                        button(t, false)
                            .id(SharedString::from(format!("chart-drop-item-{i}")))
                            .role(gpui::Role::Button)
                            .text_xs()
                            .tab_index(0)
                            .aria_label(if is_relic {
                                choose("Открыть реликвию", "Open relic")
                            } else {
                                choose("Открыть предмет", "Open item")
                            })
                            .focus_visible(move |el| el.border_color(rgb(t.accent)))
                            .child(if is_relic {
                                choose("Реликвия →", "Relic →")
                            } else {
                                choose("Предмет →", "Item →")
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if is_relic {
                                    this.open_relic_from_map(id.clone(), cx);
                                } else {
                                    this.open_full_item(id.clone(), cx);
                                }
                            })),
                    );
                }
                reward = reward.child(
                    div()
                        .flex_1()
                        .min_w(px(60.))
                        .flex_shrink_0()
                        .text_right()
                        .text_color(rgb(t.accent))
                        .child(percent(source.chance)),
                );
                if !source.complete_table {
                    reward = reward.child(
                        div()
                            .text_xs()
                            .text_color(rgb(t.muted))
                            .child(choose("Условие", "Scoped")),
                    );
                }
                list = list.child(reward);
            }
            root = root
                .child(list)
                .child(div().text_xs().text_color(rgb(t.muted)).child(choose(
                "Шансы отдельных строк не суммируются; состав и число бросков могут различаться.",
                "Row chances are not summed; roll counts and conditions may differ.",
            )));
        } else {
            root = root.child(div().text_xs().text_color(rgb(t.muted)).child(choose(
                "В сохранённых таблицах нет точного совпадения с этим узлом.",
                "No exact match for this node in saved tables.",
            )));
        }
        let regional: Vec<_> = data
            .resources
            .iter()
            .filter(|r| r.listed_in_region(node.region))
            .collect();
        if !relics_only && !regional.is_empty() {
            root=root.child(div().text_lg().child(choose("Ресурсы региона", "Regional resources")))
                .child(div().text_xs().text_color(rgb(t.muted)).child(choose("Общее место добычи из описания предметов, не гарантия выпадения на этой миссии.","General acquisition region from item descriptions, not guaranteed drops on this mission.")));
            let mut chips = div().flex().flex_wrap().gap_2();
            for (i, r) in regional.iter().take(24).enumerate() {
                let id = r.id.clone();
                let name = if crate::i18n::is_english() || r.name_ru.is_empty() {
                    r.name.clone()
                } else {
                    r.name_ru.clone()
                };
                chips = chips.child(
                    button(t, false)
                        .id(("chart-regional-resource", i))
                        .text_xs()
                        .child(name)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_star_chart_resource(id.clone(), cx)
                        })),
                );
            }
            root = root.child(chips);
            if regional.len() > 24 {
                root = root.child(div().text_xs().text_color(rgb(t.muted)).child(format!(
                    "{} {}",
                    choose("Всего ресурсов в каталоге:", "Total catalogue resources:"),
                    regional.len()
                )));
            }
        }
        root
    }
}
