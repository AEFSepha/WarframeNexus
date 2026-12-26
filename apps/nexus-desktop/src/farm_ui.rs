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

#[path = "farm_saved.rs"]
mod saved;

#[derive(Default)]
pub(crate) struct FarmState {
    pub(crate) constraints: Constraints,
    pub(crate) steel_path: bool,
    other_path_constraints: Constraints,
    pub(crate) access_error: Option<String>,
    pub(crate) opened: bool,
    pub(crate) access_expanded: bool,
    pub(crate) region: Option<String>,
    pub(crate) node_offset: usize,
    pub(crate) party: usize,
    pub(crate) mode_open: bool,
    saved_remove_confirmation: Option<u64>,
    saved: Option<saved::Store>,
    pub(crate) saved_open: Option<u64>,
    saved_error: Option<String>,
}
impl FarmState {
    pub(crate) fn load_access(&mut self) {
        self.access_error = crate::star_chart_access::load(
            &mut self.constraints,
            &mut self.other_path_constraints,
            self.steel_path,
        )
        .err()
        .map(|e| e.to_string());
    }
    pub(crate) fn save_access(&mut self) {
        self.access_error = crate::star_chart_access::save(
            &self.constraints,
            &self.other_path_constraints,
            self.steel_path,
        )
        .err()
        .map(|e| e.to_string());
    }
    fn saved_path() -> std::path::PathBuf {
        crate::settings_ui::path().with_file_name("saved-farm-routes.json")
    }
    fn load_saved(&mut self) {
        match saved::Store::load(&Self::saved_path()) {
            Ok(store) => {
                self.saved = Some(store);
                self.saved_error = None;
            }
            Err(e) => {
                self.saved_error = Some(format!("{e}"));
            }
        }
    }
    fn save_route(&mut self, mut route: saved::Route) {
        route.saved_at = nexus_data_sync::live::now();
        match saved::Store::add(&Self::saved_path(), route) {
            Ok((store, _id)) => {
                self.saved = Some(store);
                // Saving changes the button state, but does not expand the long archive.
                self.saved_open = None;
                self.saved_remove_confirmation = None;
                self.saved_error = None;
            }
            Err(e) => self.saved_error = Some(format!("{e}")),
        }
    }
    fn remove_saved(&mut self, id: u64) {
        match saved::Store::remove(&Self::saved_path(), id) {
            Ok(store) => {
                self.saved = Some(store);
                if self.saved_open == Some(id) {
                    self.saved_open = None;
                }
                self.saved_error = None;
            }
            Err(e) => self.saved_error = Some(format!("{e}")),
        }
    }
    pub(crate) fn set_steel_path(&mut self, steel: bool) {
        if self.steel_path != steel {
            self.steel_path = steel;
            std::mem::swap(&mut self.constraints, &mut self.other_path_constraints);
            self.region = None;
            self.node_offset = 0;
            self.mode_open = false;
        }
    }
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
    pub(crate) fn path_switch(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        div()
            .flex()
            .flex_wrap()
            .gap_2()
            .items_center()
            .child(
                button(t, !self.farm.steel_path)
                    .id("difficulty-normal")
                    .child(choose("Обычный режим", "Normal Path"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.farm.set_steel_path(false);
                        cx.notify();
                    })),
            )
            .child(
                button(t, self.farm.steel_path)
                    .id("difficulty-steel")
                    .child(choose("Стальной путь", "Steel Path"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.farm.set_steel_path(true);
                        cx.notify();
                    })),
            )
    }
    pub(crate) fn open_farm_routes(&mut self, cx: &mut Context<Self>) {
        self.navigate(6, cx);
        self.farm.opened = true;
        self.farm.load_saved();
        cx.notify();
    }

    pub(crate) fn farm_panel(&self, view: &ProfileView, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let missing: BTreeMap<_, _> = view
            .plan
            .missing
            .iter()
            .filter(|(id, q)| id.as_str() != nexus_database::profile::CREDITS && **q > 0)
            .map(|(id, q)| (id.clone(), *q))
            .collect();
        let mut root = panel(t).gap_2().when(self.compact, |el| el.p_2()).child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .flex_wrap()
                .gap_2()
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
                            if this.farm.opened {
                                this.farm.load_saved();
                            }
                            cx.notify();
                        })),
                ),
        );
        if !self.farm.opened {
            return root;
        }
        root = root.child(self.saved_farm_panel(view, cx));
        if missing.is_empty() {
            return root.child(div().text_sm().child(choose(
                "Нет недостающих ресурсов и компонентов.",
                "No missing resources or components.",
            )));
        }
        root = root.child(self.path_switch(cx));
        if let Some(error) = &self.farm.access_error {
            root = root.child(div().text_xs().text_color(rgb(t.accent)).child(format!(
                "{}: {error}",
                choose(
                    "Не удалось сохранить/прочитать доступность",
                    "Could not save/read access marks"
                )
            )));
        }
        if self.farm.steel_path {
            return root.child(div().text_sm().text_color(rgb(t.muted)).child(choose(
                "Стальной путь: отдельной подтверждённой таблицы маршрутов пока нет. Обычные шансы не переносим в этот режим. Отметить доступность можно на звёздной карте.",
                "Steel Path: no separately verified route table yet. Normal chances are not carried over. Mark access on the Star Chart.",
            )))
            .child(button(t, false).id("farm-steel-chart").child(choose("Карта Стального пути →", "Steel Path chart →"))
                .on_click(cx.listener(|this, _, _, cx| this.navigate(crate::STAR_CHART_SECTION, cx))));
        }
        let suggestions = farm::suggest(&view.farm, &missing, &self.farm.constraints);
        root=root.child(div().text_xs().text_color(rgb(t.muted)).child(choose(
            "Источники для всех активных целей, после учёта резервов. Покрытие — число типов, а не количество добытого или время фарма. Ничего не списывается.",
            "Sources for all active goals after reservations. Coverage counts types, not obtained quantities or farm time. Nothing is consumed.")))
            .child(div().text_xs().text_color(rgb(t.muted)).child(match view.farm.fetched_at {
                Some(at)=>format!("{} · {} {} мин / min",choose("Таблицы DE / WFCD, сохранены","DE / WFCD tables, saved"),choose("возраст:","age:"),nexus_data_sync::live::now().saturating_sub(at).max(0)/60),
                None=>choose("Нет нового снимка таблиц. Только проверенные подсказки каталога; обновите данные при доступе к сети.","No structured drop-table snapshot. Verified catalogue hints only; refresh data when online.").to_owned(),
            }))
            .child(div().flex().flex_wrap().gap_2()
                .child(button(t,self.farm.constraints.include_unknown).id("farm-unknown").text_xs().child(if self.farm.constraints.include_unknown {choose("Неизвестные: показать варианты","Unknown: included for exploration")} else {choose("Неизвестные: исключены","Unknown: excluded")})
                    .on_click(cx.listener(|this,_,_,cx|{this.farm.constraints.include_unknown = !this.farm.constraints.include_unknown;cx.notify();})))
                .children([choose("Любая группа", "Any party"), choose("Соло", "Solo"), choose("Отряд", "Squad")].into_iter().enumerate().map(|(index, name)| button(t,self.farm.party==index).id(("farm-party",index)).text_xs().child(name).on_click(cx.listener(move |this,_,_,cx| {this.farm.party=index;cx.notify();}))))
                .child(button(t,self.farm.mode_open).id("farm-mode").text_xs().child(format!("{}: {} {}",choose("Режим","Mode"),self.farm.constraints.preferred_mode.as_deref().map(|m|if crate::i18n::is_english(){m.to_owned()}else{crate::live_ui::world_ru_word(m).unwrap_or(m).into()}).unwrap_or_else(||choose("Любой","Any").into()), if self.farm.mode_open {"↑"}else{"↓"}))
                    .on_click(cx.listener(|this,_,_,cx|{this.farm.mode_open = !this.farm.mode_open;cx.notify();}))))
            .when(self.farm.mode_open, |el| {
                let mut modes=div().flex().flex_wrap().gap_1().child(button(t,self.farm.constraints.preferred_mode.is_none()).id("farm-mode-any").text_xs().child(choose("Любой режим","Any mode")).on_click(cx.listener(|this,_,_,cx|{this.farm.constraints.preferred_mode=None;this.farm.mode_open=false;cx.notify();})));
                for value in &suggestions.available_modes {
                    let mode=value.clone();
                    let display=if crate::i18n::is_english(){value.as_str()}else{crate::live_ui::world_ru_word(value).unwrap_or(value)};
                    modes=modes.child(button(t,self.farm.constraints.preferred_mode.as_ref()==Some(value)).id(SharedString::from(format!("farm-mode-{value}"))).text_xs().child(display.to_owned()).on_click(cx.listener(move |this,_,_,cx|{this.farm.constraints.preferred_mode=Some(mode.clone());this.farm.mode_open=false;cx.notify();})));
                }
                el.child(modes)
            })
            .child(div().text_xs().text_color(rgb(t.muted)).child(choose("Соло/отряд — только ваше предпочтение: состав и время не меняют указанные шансы.","Party is a preference only: no inferred squad scaling or timing.")));
        let open_nodes = self
            .farm
            .constraints
            .nodes
            .values()
            .filter(|a| **a == Access::Open)
            .count();
        let open_regions = self
            .farm
            .constraints
            .regions
            .values()
            .filter(|a| **a == Access::Open)
            .count();
        root = root.child(
            div()
                .flex()
                .flex_wrap()
                .justify_between()
                .items_center()
                .gap_2()
                .child(div().text_xs().text_color(rgb(t.muted)).child(format!(
                    "{}: {open_regions} · {}: {open_nodes}",
                    choose("Доступных регионов", "Open regions"),
                    choose("узлов", "nodes")
                )))
                .child(
                    button(t, self.farm.access_expanded)
                        .id("farm-access-expand")
                        .text_xs()
                        .child(if self.farm.access_expanded {
                            choose("Скрыть доступность", "Hide availability")
                        } else {
                            choose("Настроить доступность", "Set availability")
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.farm.access_expanded = !this.farm.access_expanded;
                            cx.notify();
                        })),
                ),
        );
        if self.farm.access_expanded {
            root=root.child(div().text_xs().text_color(rgb(t.muted)).child(choose("Статус: неизвестно → открыто → закрыто. Открытый регион не подтверждает доступ к каждому узлу.","Status: unknown → open → locked. An open region does not prove access to every node.")));
            let mut region_controls = div().flex().flex_wrap().gap_2();
            let selected = self
                .farm
                .region
                .as_ref()
                .filter(|r| suggestions.available_regions.contains(*r))
                .or_else(|| suggestions.available_regions.first());
            for area in &suggestions.available_regions {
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
                                .id(SharedString::from(format!("farm-region-{area}")))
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
                                .id(SharedString::from(format!("farm-region-access-{area}")))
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
                                    this.farm.save_access();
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
                    let has_next = offset + 12 < nodes.len();
                    let mut controls = div().flex().flex_wrap().gap_2();
                    for (id, node) in nodes.iter().skip(offset).take(12) {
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
                                .id(SharedString::from(format!("farm-node-{id}")))
                                .text_xs()
                                .child(format!("{} · {}", node.node, access_label(&state)))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let v =
                                        this.farm.constraints.nodes.entry(id.clone()).or_default();
                                    *v = v.next();
                                    this.farm.save_access();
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
                                .flex_wrap()
                                .gap_1()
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
                                                .when(offset == 0, |el| el.opacity(0.45))
                                                .id("farm-nodes-prev")
                                                .text_xs()
                                                .child("‹")
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.farm.node_offset =
                                                        offset.saturating_sub(12);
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
                                                .when(offset + 12 >= nodes.len(), |el| {
                                                    el.opacity(0.45)
                                                })
                                                .id("farm-nodes-next")
                                                .text_xs()
                                                .child("›")
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    if has_next {
                                                        this.farm.node_offset = offset + 12;
                                                    }
                                                    cx.notify();
                                                })),
                                        ),
                                ),
                        )
                        .child(controls);
                }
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
            let saved_snapshot = saved::snapshot(
                route,
                &missing,
                |id| planner_item_label(view, id),
                view.farm.fetched_at,
                nexus_data_sync::live::now(),
            );
            let existing = self
                .farm
                .saved
                .as_ref()
                .and_then(|store| store.find(&saved_snapshot));
            let save_button = button(t, existing.is_some())
                .id(SharedString::from(format!("farm-save-{ri}")))
                .text_xs()
                .child(if existing.is_some() {
                    choose("В сохранённых", "Saved · open")
                } else {
                    choose("Сохранить маршрут", "Save route")
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(id) = existing {
                        this.farm.saved_open = Some(id);
                    } else {
                        this.farm.save_route(saved_snapshot.clone());
                    }
                    cx.notify();
                }));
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
                        .flex()
                        .flex_wrap()
                        .justify_between()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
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
                                ))),
                        )
                        .child(save_button),
                );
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
    fn saved_farm_panel(&self, view: &ProfileView, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let mut panel = div()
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
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .child(choose("Сохранённые маршруты", "Saved routes")),
                    )
                    .child(div().text_xs().text_color(rgb(t.muted)).child(format!(
                        "{} / {}",
                        self.farm.saved.as_ref().map_or(0, |s| s.routes.len()),
                        saved::MAX_SAVED
                    ))),
            );
        if let Some(error) = &self.farm.saved_error {
            panel = panel.child(div().text_xs().text_color(rgb(t.accent)).child(format!(
                "{}: {error}",
                choose(
                    "Не удалось открыть или изменить сохранённые маршруты",
                    "Could not open or modify saved routes"
                )
            )));
        }
        let Some(store) = &self.farm.saved else {
            return panel.child(
                button(t, false)
                    .id("farm-saved-retry")
                    .text_xs()
                    .child(choose("Повторить загрузку", "Retry loading"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.farm.load_saved();
                        cx.notify();
                    })),
            );
        };
        if store.routes.is_empty() {
            return panel.child(div().text_xs().text_color(rgb(t.muted)).child(choose(
                "Сохраните подходящий вариант, чтобы вернуться к нему позже.",
                "Save a suitable route to revisit it later.",
            )));
        }
        panel=panel.child(div().text_xs().text_color(rgb(t.muted)).child(choose("Архив выбранных источников. Не пересчитывает количество, доступность или шансы после сохранения.","Archive of selected sources. Quantities, accessibility and chances are not refreshed after saving.")));
        for route in &store.routes {
            let id = route.id;
            let open = self.farm.saved_open == Some(id);
            let name = route
                .stops
                .iter()
                .map(|stop| match &stop.node {
                    Some(node) => format!("{} / {}", area_label(&stop.area), node.node),
                    None => area_label(&stop.area),
                })
                .collect::<Vec<_>>()
                .join(" · ");
            let path = if route.steel_path {
                choose("Стальной путь", "Steel Path")
            } else {
                choose("Обычный режим", "Normal Path")
            };
            let now = nexus_data_sync::live::now();
            let source = route
                .source_at
                .map(|at| {
                    format!(
                        "{} {} {}",
                        choose("Возраст таблицы на сейчас:", "Original table age now:"),
                        now.saturating_sub(at).max(0) / 60,
                        choose("мин", "min")
                    )
                })
                .unwrap_or_else(|| {
                    choose(
                        "Только подсказки каталога; без снимка таблицы",
                        "Catalogue hints only; no table snapshot",
                    )
                    .into()
                });
            let mut card = div()
                .flex()
                .flex_col()
                .gap_2()
                .p_3()
                .rounded_md()
                .border_1()
                .border_color(rgba(t.border))
                .child(
                    button(t, open)
                        .id(SharedString::from(format!("saved-farm-open-{id}")))
                        .w_full()
                        .child(name)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.farm.saved_open = if this.farm.saved_open == Some(id) {
                                None
                            } else {
                                Some(id)
                            };
                            this.farm.saved_remove_confirmation = None;
                            cx.notify();
                        })),
                )
                .child(div().text_xs().text_color(rgb(t.muted)).child(format!(
                    "{path} · {} {} {} · {source}",
                    choose("Сохранено:", "Saved:"),
                    now.saturating_sub(route.saved_at).max(0) / 60,
                    choose("мин назад", "min ago")
                )));
            if open {
                for (i, stop) in route.stops.iter().enumerate() {
                    let mut section = div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .pt_2()
                        .border_t_1()
                        .border_color(rgba(t.border))
                        .child(
                            div().text_sm().child(
                                stop.node
                                    .as_ref()
                                    .map(|n| {
                                        format!(
                                            "{} · {} · {}",
                                            area_label(&stop.area),
                                            n.node,
                                            if crate::i18n::is_english() {
                                                n.mode.clone()
                                            } else {
                                                crate::live_ui::world_ru_word(&n.mode)
                                                    .unwrap_or(&n.mode)
                                                    .into()
                                            }
                                        )
                                    })
                                    .unwrap_or_else(|| {
                                        format!(
                                            "{} · {}",
                                            area_label(&stop.area),
                                            choose("Региональная подсказка", "Regional hint")
                                        )
                                    }),
                            ),
                        );
                    if let Some(node_id) = stop.node.as_ref().and_then(|n| n.node_id.clone()) {
                        let steel = route.steel_path;
                        section = section.child(
                            button(t, false)
                                .id(SharedString::from(format!("saved-farm-chart-{id}-{i}")))
                                .text_xs()
                                .child(choose("Узел на карте", "Node on chart"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.farm.set_steel_path(steel);
                                    this.open_star_chart_node(node_id.clone(), cx);
                                })),
                        );
                    }
                    for (j, target) in stop.targets.iter().enumerate() {
                        let target_id = target.id.clone();
                        let label = if view.recipes.contains_key(&target.id) {
                            planner_item_label(view, &target.id)
                        } else {
                            target.label.clone()
                        };
                        section = section.child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(div().flex_1().text_sm().child(format!(
                                    "{label} ×{} · {}",
                                    target.requested,
                                    choose("при сохранении", "when saved")
                                )))
                                .child(
                                    button(t, false)
                                        .id(SharedString::from(format!(
                                            "saved-farm-item-{id}-{i}-{j}"
                                        )))
                                        .text_xs()
                                        .child(choose("Карточка предмета", "Item card"))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.open_full_item(target_id.clone(), cx);
                                            this.core.detail_tab = 1;
                                        })),
                                ),
                        );
                        for row in target.rewards.iter().take(6) {
                            let scope = row
                                .rotation
                                .as_ref()
                                .map(|r| format!("{} {r}", choose("Ротация", "Rotation")))
                                .unwrap_or_else(|| {
                                    choose("Награда задания", "Mission reward").into()
                                });
                            let qty = row.quantity.map(|q| format!("×{q}")).unwrap_or_else(|| {
                                choose("Кол-во неизвестно", "Quantity unknown").into()
                            });
                            let chance = if row.complete_table {
                                row.chance
                                    .map(|p| {
                                        format!(
                                            "≈{p:.2}% ({})",
                                            choose("в сохранённом снимке", "saved snapshot")
                                        )
                                    })
                                    .unwrap_or_else(|| {
                                        choose("Шанс неизвестен", "Chance unknown").into()
                                    })
                            } else {
                                choose("Общий шанс неизвестен", "Overall chance unknown").into()
                            };
                            section =
                                section.child(div().text_xs().text_color(rgb(t.muted)).child(
                                    format!("{} · {scope} · {qty} · {chance}", row.raw_reward),
                                ));
                        }
                        if target.rewards.is_empty() {
                            section = section.child(
                                div().text_xs().text_color(rgb(t.muted)).child(choose(
                                    "Регион указан в игре; без числовой вероятности.",
                                    "Region listed in game; no numerical probability.",
                                )),
                            );
                        }
                        if target.rewards.len() > 6 {
                            section = section.child(
                                div().text_xs().text_color(rgb(t.muted)).child(format!(
                                    "+{} {}",
                                    target.rewards.len() - 6,
                                    choose("сохранённых строк", "saved rows")
                                )),
                            );
                        }
                    }
                    card = card.child(section);
                }
                if !route.uncovered.is_empty() {
                    card = card.child(div().text_xs().text_color(rgb(t.muted)).child(format!(
                            "{} {}",
                            choose(
                                "Без источника на момент сохранения:",
                                "Uncovered at save time:"
                            ),
                            route
                                .uncovered
                                .iter()
                                .take(12)
                                .map(|target| format!("{} ×{}", target.label, target.requested))
                                .collect::<Vec<_>>()
                                .join(", ")
                        )));
                }
                card = card.child(
                    button(t, false)
                        .id(SharedString::from(format!("saved-farm-remove-{id}")))
                        .text_xs()
                        .child(choose("Убрать из сохранённых", "Remove from saved"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.farm.saved_remove_confirmation = Some(id);
                            cx.notify();
                        })),
                );
            }
            if open && self.farm.saved_remove_confirmation == Some(id) {
                card = card.child(div().flex().flex_col().gap_1()
                    .child(div().text_xs().text_color(rgb(t.accent)).child(choose("Удалить этот маршрут из локального архива? Цели и запасы не изменятся.", "Remove this route from the local archive? Goals and inventory will not change.")))
                    .child(div().flex().flex_wrap().gap_1()
                        .child(button(t,false).id("farm-remove-confirm").text_xs().child(choose("Да, удалить", "Yes, remove")).on_click(cx.listener(move |this,_,_,cx| {if this.farm.saved_remove_confirmation == Some(id) {this.farm.remove_saved(id);this.farm.saved_remove_confirmation=None;}cx.notify();})))
                        .child(button(t,false).id("farm-remove-cancel").text_xs().child(choose("Отмена", "Cancel")).on_click(cx.listener(|this,_,_,cx|{this.farm.saved_remove_confirmation=None;cx.notify();})))));
            }
            panel = panel.child(card);
        }
        panel
    }
}
