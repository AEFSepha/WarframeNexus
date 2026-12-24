//! Read-only farm alternatives; preserves the existing planner and profile.
use crate::{
    Nexus,
    design_ui::{button, panel},
    i18n::choose,
    planner_ui::planner_item_label,
};
use gpui::{Context, Div, SharedString, div, prelude::*, rgb, rgba};
use nexus_domain::{
    farm::{self, Access, Constraints, Reason},
    profile::ProfileView,
};
use nexus_glass::THEMES;
use std::collections::BTreeMap;

#[derive(Default)]
pub(crate) struct FarmState {
    pub(crate) constraints: Constraints,
    opened: bool,
    region: Option<String>,
    node_offset: usize,
    party: usize,
}
fn access_label(value: &Access) -> &'static str {
    match value {
        Access::Unknown => choose("Неизвестно", "Unknown"),
        Access::Open => choose("Открыто", "Open"),
        Access::Locked => choose("Закрыто", "Locked"),
    }
}
fn area_label(area: &str) -> String {
    if crate::i18n::is_english() {
        area.into()
    } else {
        crate::live_ui::world_ru_planet(area).unwrap_or(area).into()
    }
}
fn reason_label(reason: Reason) -> &'static str {
    match reason {
        Reason::Overlap => choose("Больше общих ресурсов", "More shared resource types"),
        Reason::ExactRewards => choose("Подтверждённые награды", "Verified reward rows"),
        Reason::PreferredMode => choose("Предпочитаемый режим", "Preferred mission mode"),
        Reason::Alternative => choose("Другой источник", "Alternative source"),
    }
}
impl Nexus {
    pub(crate) fn farm_panel(&self, view: &ProfileView, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let missing: BTreeMap<_, _> = view
            .plan
            .missing
            .iter()
            .filter(|(id, q)| id.as_str() != nexus_database::profile::CREDITS && **q > 0)
            .map(|(id, q)| (id.clone(), *q))
            .collect();
        let mut root = panel(t).gap_3().child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_lg()
                                .child(choose("Маршруты фарма", "Farm routes")),
                        )
                        .child(div().text_xs().text_color(rgb(t.muted)).child(format!(
                            "{} {}",
                            choose("Недостающих типов:", "Missing types:"),
                            missing.len()
                        ))),
                )
                .child(
                    button(t, self.farm.opened)
                        .id("farm-toggle")
                        .child(if self.farm.opened {
                            choose("Свернуть", "Collapse")
                        } else {
                            choose("Подобрать фарм", "Find farm routes")
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.farm.opened = !this.farm.opened;
                            cx.notify();
                        })),
                ),
        );
        if !self.farm.opened {
            return root;
        }
        if missing.is_empty() {
            return root.child(div().text_sm().child(choose(
                "Нет недостающих ресурсов и компонентов.",
                "No missing resources or components.",
            )));
        }
        let suggestions = farm::suggest(&view.farm, &missing, &self.farm.constraints);
        root=root.child(div().text_xs().text_color(rgb(t.muted)).child(choose(
            "Источники для всех активных целей, после учёта резервов. Покрытие — число типов, а не количество добытого или время фарма. Ничего не списывается.",
            "Sources for all active goals after reservations. Coverage counts types, not obtained quantities or farm time. Nothing is consumed.")))
            .child(div().text_xs().text_color(rgb(t.muted)).child(match view.farm.fetched_at {
                Some(at)=>format!("{} · {} {} мин / min",choose("Таблицы DE / WFCD, сохранены","DE / WFCD tables, saved"),choose("возраст:","age:"),nexus_data_sync::live::now().saturating_sub(at).max(0)/60),
                None=>choose("Нет нового снимка таблиц. Только проверенные подсказки каталога; обновите данные при доступе к сети.","No structured drop-table snapshot. Verified catalogue hints only; refresh data when online.").to_owned(),
            }))
            .child(div().text_sm().child(choose("Доступность вручную","Manual availability")))
            .child(div().text_xs().text_color(rgb(t.muted)).child(choose("Отметьте доступные планеты и узлы. Нажатие на статус: неизвестно → открыто → закрыто. Открытая планета не подтверждает доступ к каждому узлу.","Mark accessible planets and nodes. Click a status to cycle unknown → open → locked. An open planet does not prove access to every node.")))
            .child(div().flex().flex_wrap().gap_2()
                .child(button(t,self.farm.constraints.include_unknown).id("farm-unknown").text_xs().child(if self.farm.constraints.include_unknown {choose("Неизвестные: показать варианты","Unknown: included for exploration")} else {choose("Неизвестные: исключены","Unknown: excluded")})
                    .on_click(cx.listener(|this,_,_,cx|{this.farm.constraints.include_unknown = !this.farm.constraints.include_unknown;cx.notify();})))
                .child(button(t,self.farm.party>0).id("farm-party").text_xs().child(match self.farm.party {1=>choose("Соло","Solo"),2=>choose("Отряд","Squad"),_=>choose("Любая группа","Any party")})
                    .on_click(cx.listener(|this,_,_,cx|{this.farm.party=(this.farm.party+1)%3;cx.notify();})))
                .child(button(t,self.farm.constraints.preferred_mode.is_some()).id("farm-mode").text_xs().child(format!("{}: {}",choose("Режим","Mode"),self.farm.constraints.preferred_mode.as_deref().map(|m|if crate::i18n::is_english(){m.to_owned()}else{crate::live_ui::world_ru_word(m).unwrap_or(m).into()}).unwrap_or_else(||choose("Любой","Any").into())))
                    .on_click(cx.listener(|this,_,_,cx|{
                        if let Some(view)=&this.profile.view {
                            let options=farm::suggest(&view.farm,&view.plan.missing,&this.farm.constraints).available_modes.into_iter().collect::<Vec<_>>();
                            this.farm.constraints.preferred_mode=match this.farm.constraints.preferred_mode.as_ref().and_then(|m|options.iter().position(|v|v==m)) {Some(i)=>options.get(i+1).cloned(),None=>options.first().cloned()};
                        } cx.notify();
                    }))))
            .child(div().text_xs().text_color(rgb(t.muted)).child(choose("Соло/отряд — только ваше предпочтение: состав и время не меняют указанные шансы.","Party is a preference only: no inferred squad scaling or timing.")));
        let mut region_controls = div().flex().flex_wrap().gap_2();
        let selected = self
            .farm
            .region
            .as_ref()
            .filter(|r| suggestions.available_regions.contains(*r))
            .or_else(|| suggestions.available_regions.first());
        for (i, area) in suggestions.available_regions.iter().enumerate() {
            let state = self
                .farm
                .constraints
                .regions
                .get(area)
                .cloned()
                .unwrap_or_default();
            let key = area.clone();
            let drill = area.clone();
            region_controls = region_controls.child(
                div()
                    .flex()
                    .gap_1()
                    .child(
                        button(t, selected == Some(area))
                            .id(SharedString::from(format!("farm-region-{i}")))
                            .text_xs()
                            .child(area_label(area))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.farm.region = Some(drill.clone());
                                this.farm.node_offset = 0;
                                cx.notify();
                            })),
                    )
                    .child(
                        button(t, state == Access::Open)
                            .id(SharedString::from(format!("farm-region-access-{i}")))
                            .text_xs()
                            .child(access_label(&state))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let v = this
                                    .farm
                                    .constraints
                                    .regions
                                    .entry(key.clone())
                                    .or_default();
                                *v = v.next();
                                cx.notify();
                            })),
                    ),
            );
        }
        root = root.child(region_controls);
        if let Some(area) = selected {
            let nodes = suggestions
                .available_nodes
                .iter()
                .filter(|(_, n)| n.access_region.as_ref().unwrap_or(&n.area) == area)
                .collect::<Vec<_>>();
            if !nodes.is_empty() {
                let offset = self
                    .farm
                    .node_offset
                    .min(nodes.len().saturating_sub(1) / 12 * 12);
                let mut controls = div().flex().flex_wrap().gap_2();
                for (i, (id, node)) in nodes.iter().skip(offset).take(12).enumerate() {
                    let state = self
                        .farm
                        .constraints
                        .nodes
                        .get(*id)
                        .cloned()
                        .unwrap_or_default();
                    let id = (*id).clone();
                    controls = controls.child(
                        button(t, state == Access::Open)
                            .id(SharedString::from(format!("farm-node-{i}")))
                            .text_xs()
                            .child(format!("{} · {}", node.node, access_label(&state)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let v = this.farm.constraints.nodes.entry(id.clone()).or_default();
                                *v = v.next();
                                cx.notify();
                            })),
                    );
                }
                root = root
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(div().text_sm().child(format!(
                                "{} · {}",
                                area_label(area),
                                choose("Узлы", "Nodes")
                            )))
                            .child(
                                div()
                                    .flex()
                                    .gap_1()
                                    .child(
                                        button(t, false)
                                            .id("farm-nodes-prev")
                                            .text_xs()
                                            .child("‹")
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.farm.node_offset = offset.saturating_sub(12);
                                                cx.notify();
                                            })),
                                    )
                                    .child(div().text_xs().child(format!(
                                        "{}–{} / {}",
                                        offset + 1,
                                        (offset + 12).min(nodes.len()),
                                        nodes.len()
                                    )))
                                    .child(
                                        button(t, false)
                                            .id("farm-nodes-next")
                                            .text_xs()
                                            .child("›")
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.farm.node_offset = offset + 12;
                                                cx.notify();
                                            })),
                                    ),
                            ),
                    )
                    .child(controls);
            }
        }
        if suggestions.routes.is_empty() {
            root=root.child(div().text_sm().text_color(rgb(t.accent)).child(choose("Нет подтверждённых доступных остановок. Отметьте доступность либо разрешите просмотр неизвестных вариантов.","No verified accessible stops. Mark availability or include unknown alternatives for exploration.")));
        }
        if suggestions.bounded {
            root = root.child(div().text_xs().text_color(rgb(t.muted)).child(choose(
                "Показана ограниченная подборка, не полный поиск всех комбинаций.",
                "Bounded candidate selection, not an exhaustive combination search.",
            )));
        }
        for (ri, route) in suggestions.routes.iter().enumerate() {
            let mut card = div()
                .p_3()
                .border_1()
                .border_color(rgba(t.border))
                .rounded_md()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .text_color(rgb(t.accent))
                        .child(reason_label(route.reason)),
                )
                .child(div().text_xs().text_color(rgb(t.muted)).child(format!(
                    "{} {}/{} · {} {}",
                    choose("Типы с источниками:", "Types with sources:"),
                    route.covered.len(),
                    missing.len(),
                    choose("остановок:", "stops:"),
                    route.stops.len()
                )));
            for (si, stop) in route.stops.iter().enumerate() {
                let node = stop.node.as_ref();
                let status = stop.access(&self.farm.constraints);
                let heading = match node {
                    Some(node) => format!(
                        "{} · {} · {}",
                        area_label(&stop.area),
                        node.node,
                        if crate::i18n::is_english() {
                            node.mode.clone()
                        } else {
                            crate::live_ui::world_ru_word(&node.mode)
                                .unwrap_or(&node.mode)
                                .into()
                        }
                    ),
                    None => format!(
                        "{} · {}",
                        area_label(&stop.area),
                        choose("Региональная подсказка", "Regional hint")
                    ),
                };
                let mut section = div()
                    .pt_2()
                    .border_t_1()
                    .border_color(rgba(t.border))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(div().flex_1().text_sm().child(heading))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(t.muted))
                                    .child(access_label(&status)),
                            ),
                    );
                if let Some(id) = node.and_then(|n| n.node_id.clone()) {
                    section = section.child(
                        button(t, false)
                            .id(SharedString::from(format!("farm-map-{ri}-{si}")))
                            .text_xs()
                            .child(choose("Открыть узел на карте", "Open node on chart"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_star_chart_node(id.clone(), cx);
                            })),
                    );
                }
                for (ii, id) in stop.ids().iter().enumerate() {
                    let item_id = id.clone();
                    let name = planner_item_label(view, id);
                    section = section.child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(div().flex_1().text_sm().child(format!(
                                "{} · {} {}",
                                name,
                                choose("нужно", "need"),
                                missing[id]
                            )))
                            .child(
                                button(t, false)
                                    .id(SharedString::from(format!("farm-item-{ri}-{si}-{ii}")))
                                    .text_xs()
                                    .child(choose("Где добыть", "Where to get"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.open_full_item(item_id.clone(), cx);
                                        this.core.detail_tab = 1;
                                    })),
                            ),
                    );
                    if let Some(rows) = stop.rewards.get(id) {
                        for row in rows.iter().take(6) {
                            let rotation = row
                                .rotation
                                .as_ref()
                                .map(|r| format!("{} {r}", choose("Ротация", "Rotation")))
                                .unwrap_or_else(|| {
                                    choose("Награда задания", "Mission reward").into()
                                });
                            let amount =
                                row.quantity.map(|q| format!("×{q}")).unwrap_or_else(|| {
                                    choose("Кол-во не указано", "Quantity unspecified").into()
                                });
                            let chance = if row.complete_table {
                                row.chance
                                    .map(|p| {
                                        format!(
                                            "≈{p:.2}% · {}",
                                            choose("строка таблицы", "published row")
                                        )
                                    })
                                    .unwrap_or_else(|| {
                                        choose("Шанс не указан", "Chance unspecified").into()
                                    })
                            } else {
                                choose(
                                    "Несколько бросков / неполная таблица; общий шанс неизвестен",
                                    "Multiple rolls / incomplete table; overall chance unknown",
                                )
                                .into()
                            };
                            section = section.child(
                                div().text_xs().text_color(rgb(t.muted)).child(format!(
                                    "{rotation} · {amount} · {chance} · {}",
                                    row.raw_reward
                                )),
                            );
                        }
                        if rows.len() > 6 {
                            section = section.child(
                                div().text_xs().text_color(rgb(t.muted)).child(format!(
                                    "+{} {}",
                                    rows.len() - 6,
                                    choose("строк в источнике", "more source rows")
                                )),
                            );
                        }
                    } else {
                        section = section
                            .child(div().text_xs().text_color(rgb(t.muted)).child(choose(
                            "Регион указан в игре. Шанс, объём и длительность миссии неизвестны.",
                            "Region listed in game. Chance, quantity and mission time unknown.",
                        )));
                    }
                }
                card = card.child(section);
            }
            if !route.uncovered.is_empty() {
                card = card.child(div().text_xs().text_color(rgb(t.muted)).child(format!(
                        "{} {}",
                        choose(
                            "Без источника в этом варианте:",
                            "Not covered in this alternative:"
                        ),
                        route
                            .uncovered
                            .iter()
                            .take(12)
                            .map(|(id, q)| format!("{} ×{q}", planner_item_label(view, id)))
                            .collect::<Vec<_>>()
                            .join(", ")
                    )));
            }
            root = root.child(card);
        }
        // Unmapped, special, conditional and unsupported rows stay on actual item
        // acquisition pages. They never masquerade as currently accessible locations.
        let mut hints = div().flex().flex_col().gap_2();
        for (i, id) in missing.keys().take(20).enumerate() {
            let key = id.clone();
            let name = planner_item_label(view, id);
            let guidance = view.planner_resource_guidance.get(id).map(|g| {
                if crate::i18n::is_english() {
                    g.english.clone()
                } else {
                    g.russian
                        .clone()
                        .unwrap_or_else(|| format!("{} (orig.)", g.english))
                }
            });
            hints = hints.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .text_sm()
                                    .child(format!("{name} ×{}", missing[id])),
                            )
                            .child(
                                button(t, false)
                                    .id(SharedString::from(format!("farm-source-{i}")))
                                    .text_xs()
                                    .child(choose("Все источники", "All sources"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.open_full_item(key.clone(), cx);
                                        this.core.detail_tab = 1;
                                    })),
                            ),
                    )
                    .when_some(guidance, |d, g| {
                        d.child(div().text_xs().text_color(rgb(t.muted)).child(g))
                    }),
            );
        }
        root.child(div().text_sm().child(choose("Другие и условные источники","Other and conditional sources"))).child(hints)
            .child(div().text_xs().text_color(rgb(t.muted)).child(choose("Маршруты не гарантируют выпадение, не суммируют проценты разных ротаций, не учитывают время, усилители и частоту появления врагов. Проверяйте условия в карточке предмета.","Routes do not guarantee drops, sum probabilities across rotations, assume time, boosters or enemy spawn frequency. Check conditions on the item card.")))
    }
}
