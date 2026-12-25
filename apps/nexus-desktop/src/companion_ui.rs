//! Cephalon: bounded, read-only next steps; visual language from Unslop
//! by Damir Sokolovsky (@heydamir), CC BY 4.0.
use crate::{
    Nexus, STAR_CHART_SECTION,
    design_ui::{button, heading, panel, primary},
    i18n::choose,
    planner_ui::planner_item_label,
};
use gpui::{Context, Div, div, prelude::*, px, rgb, rgba};
use nexus_data_sync::live::now;
use nexus_domain::{
    companion::{self, Evidence},
    farm::Access,
    profile::ProfileView,
};
use nexus_glass::{THEMES, Theme};
use std::collections::BTreeSet;

fn meta(t: Theme, text: impl Into<String>) -> Div {
    div()
        .text_sm()
        .line_height(px(20.))
        .text_color(rgb(t.muted))
        .child(text.into())
}
fn title(t: Theme, text: impl Into<String>) -> Div {
    div()
        .text_size(px(18.))
        .line_height(px(24.))
        .text_color(rgb(t.foreground))
        .child(text.into())
}
fn row(t: Theme) -> Div {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_3()
        .min_w_0()
        .py_3()
        .border_t_1()
        .border_color(rgba((t.foreground << 8) | 0x14))
}
fn text_group(t: Theme, name: String, note: String) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap_1()
        .child(div().line_clamp(2).child(name))
        .when(!note.is_empty(), |el| el.child(meta(t, note)))
}
fn access_label(access: &Access) -> &'static str {
    match access {
        Access::Open => choose("Отмечено доступным", "Marked open"),
        Access::Unknown => choose("Доступность не отмечена", "Access unmarked"),
        Access::Locked => choose("Отмечено закрытым", "Marked locked"),
    }
}
fn goal_name(view: &ProfileView, item_id: &str) -> String {
    if view.recipes.contains_key(item_id) {
        return planner_item_label(view, item_id);
    }
    view.profile
        .identities
        .iter()
        .find(|i| i.id == item_id)
        .map(|i| crate::i18n::text(&i.name))
        .unwrap_or_else(|| planner_item_label(view, item_id))
}
fn snapshot_age(at: i64, current: i64) -> String {
    format!(
        "{} {} {}",
        choose("Снимок:", "Snapshot:"),
        current.saturating_sub(at).max(0) / 60,
        choose("мин назад", "min ago")
    )
}

impl Nexus {
    pub(crate) fn companion_preview(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let current = now();
        let mut root = div()
            .w_full()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .p_2()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(heading(
                        t,
                        "Cephalon",
                        choose(
                            "Локальный помощник по твоим целям и источникам",
                            "Local assistant for your goals and sources",
                        ),
                    ))
                    .child(
                        button(t, false)
                            .id("cephalon-refresh")
                            .tab_index(0)
                            .focus_visible(move |el| el.border_color(rgb(t.accent)))
                            .child(if self.profile.busy {
                                choose("Обновление…", "Refreshing…")
                            } else {
                                choose("Обновить учёт", "Refresh records")
                            })
                            .when(self.profile.busy, |el| el.opacity(0.55))
                            .on_click(cx.listener(|this, _, _, cx| this.profile_load(cx))),
                    ),
            )
            .child(meta(
                t,
                choose(
                    "Использует локальный учёт и сохранённые источники. Ничего не списывает.",
                    "Uses local records and saved sources. Nothing is consumed.",
                ),
            ));
        if self.profile.busy || self.profile.error.is_some() {
            root = root.child(panel(t).p_3().child(meta(t, if self.profile.busy {
                choose("Обновляю данные профиля; ниже последний успешно загруженный учёт.", "Refreshing profile; the last successfully loaded records are shown below.")
            } else {
                choose("Последний запрос профиля не удался. Проверь данные в коллекции перед действиями.", "The latest profile request failed. Check Collection before taking action.")
            })));
        }
        let Some(view) = self.profile.view.as_ref() else {
            return root.child(
                panel(t)
                    .child(title(
                        t,
                        choose("Профиль ещё не загружен", "Profile not loaded yet"),
                    ))
                    .child(meta(
                        t,
                        choose(
                            "Для персональных подсказок нужен локальный учёт.",
                            "Local records are required for personal recommendations.",
                        ),
                    ))
                    .child(
                        button(t, false)
                            .id("cephalon-empty-collection")
                            .tab_index(0)
                            .focus_visible(move |el| el.border_color(rgb(t.accent)))
                            .child(choose("Коллекция", "Collection"))
                            .on_click(cx.listener(|this, _, _, cx| this.navigate(5, cx))),
                    ),
            );
        };
        let jobs = view.profile.foundry.as_deref().unwrap_or(&[]);
        let ready = companion::ready_jobs(jobs, current);
        let goals = companion::active_goals(&view.plan);
        let hints = companion::missing(
            &view.plan,
            &view.farm,
            &self.farm.constraints,
            self.farm.steel_path,
        );
        let total_missing = view
            .plan
            .missing
            .iter()
            .filter(|(id, q)| id.as_str() != nexus_database::profile::CREDITS && **q > 0)
            .count();
        let failed = goals.iter().filter(|g| !g.issues.is_empty()).count();

        let next = if !ready.is_empty() {
            choose(
                "Проверь готовые предметы в кузнице",
                "Check ready items in Foundry",
            )
        } else if failed > 0 {
            choose("Проверь зависимости целей", "Check goal dependencies")
        } else if !hints.is_empty() {
            choose(
                "Посмотри недостающие компоненты",
                "Review missing components",
            )
        } else if goals.is_empty() {
            choose("Выбери свою следующую цель", "Choose your next goal")
        } else {
            choose(
                "Проверь текущие цели в планировщике",
                "Review your goals in Planner",
            )
        };
        let action = if !ready.is_empty() {
            crate::FOUNDRY_SECTION
        } else if goals.is_empty() {
            1
        } else {
            6
        };
        let lead = panel(t)
            .p_4()
            .gap_2()
            .border_color(rgba((t.accent << 8) | 0x40))
            .child(meta(t, choose("Следующий шаг", "Next step")))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_between()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(24.))
                            .line_height(px(32.))
                            .child(next),
                    )
                    .child(
                        primary(t)
                            .id("cephalon-primary")
                            .tab_index(0)
                            .focus_visible(move |el| el.border_color(rgb(t.foreground)))
                            .child(match action {
                                crate::FOUNDRY_SECTION => {
                                    choose("Готовые таймеры →", "Ready timers →")
                                }
                                1 => choose("Выбрать предмет", "Choose an item"),
                                _ => choose("Планировщик →", "Planner →"),
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if action == crate::FOUNDRY_SECTION {
                                    this.open_ready_foundry(cx);
                                } else {
                                    this.navigate(action, cx);
                                }
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_4()
                    .child(meta(
                        t,
                        format!(
                            "{}: {}",
                            choose("Готовых таймеров", "Ready timers"),
                            ready.len()
                        ),
                    ))
                    .child(meta(
                        t,
                        format!(
                            "{}: {}",
                            choose("Активных целей", "Active goals"),
                            goals.len()
                        ),
                    ))
                    .child(meta(
                        t,
                        format!(
                            "{}: {total_missing}",
                            choose("Недостающих типов", "Missing types")
                        ),
                    )),
            );
        root = root.child(lead);

        let has_ready = !ready.is_empty();
        let mut queue = panel(t).gap_2().child(
            div()
                .flex()
                .flex_wrap()
                .justify_between()
                .items_center()
                .gap_2()
                .child(title(t, choose("Кузница", "Foundry")))
                .child(
                    button(t, false)
                        .id("cephalon-foundry")
                        .text_xs()
                        .tab_index(0)
                        .focus_visible(move |el| el.border_color(rgb(t.accent)))
                        .child(if has_ready {
                            choose("Готовые →", "Ready →")
                        } else {
                            choose("Очередь →", "Queue →")
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if has_ready {
                                this.open_ready_foundry(cx);
                            } else {
                                this.open_foundry(cx);
                            }
                        })),
                ),
        );
        if ready.is_empty() {
            let running = jobs.iter().filter(|j| j.state == "running").count();
            queue = queue.child(meta(
                t,
                format!(
                    "{}: {running}",
                    choose(
                        "В процессе; нет завершённых таймеров",
                        "In progress; no ready timers"
                    )
                ),
            ));
        } else {
            for job in ready.iter().take(3) {
                queue = queue.child(
                    row(t).child(text_group(
                        t,
                        format!(
                            "{} ×{}",
                            if view.recipes.contains_key(&job.item_id) {
                                planner_item_label(view, &job.item_id)
                            } else {
                                crate::i18n::text(&job.name)
                            },
                            job.output
                        ),
                        choose(
                            "Таймер завершён в Nexus; проверь игру",
                            "Nexus timer ended; check the game",
                        )
                        .into(),
                    )),
                );
            }
            if ready.len() > 3 {
                queue = queue.child(meta(
                    t,
                    format!("{}: {}", choose("Ещё", "More"), ready.len() - 3),
                ));
            }
        }
        let mut goals_panel = panel(t)
            .gap_2()
            .child(title(t, choose("Приоритетные цели", "Priority goals")));
        if goals.is_empty() {
            goals_panel = goals_panel.child(meta(
                t,
                choose(
                    "Нет рассчитанных активных целей",
                    "No calculated active goals",
                ),
            ));
        }
        for g in goals.iter().take(3) {
            let count = g
                .needs
                .iter()
                .filter(|n| n.leaf && n.missing > 0)
                .map(|n| n.id.as_str())
                .collect::<BTreeSet<_>>()
                .len();
            let note = if !g.issues.is_empty() {
                choose(
                    "Расчёт неполный: проверь рецепт",
                    "Incomplete calculation: check recipe",
                )
                .to_owned()
            } else if count == 0 {
                choose("По расчёту нехватки нет", "No calculated shortage").into()
            } else {
                format!(
                    "{}: {count}",
                    choose("Недостающих позиций", "Missing component types")
                )
            };
            let id = g.goal.id;
            goals_panel = goals_panel.child(
                row(t)
                    .child(text_group(
                        t,
                        format!("{} ×{}", goal_name(view, &g.goal.item_id), g.goal.quantity),
                        note,
                    ))
                    .child(
                        button(t, false)
                            .id(("cephalon-goal", id as u64))
                            .tab_index(0)
                            .focus_visible(move |el| el.border_color(rgb(t.accent)))
                            .child(choose("Цель →", "Goal →"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.profile.planner_goal = Some(id);
                                this.navigate(6, cx);
                                this.section_scroll[6].set_offset(gpui::point(px(0.), px(0.)));
                            })),
                    ),
            );
        }
        root = root.child(
            div()
                .grid()
                .grid_cols(if self.compact { 1 } else { 2 })
                .gap_3()
                .child(queue)
                .child(goals_panel),
        );

        let mut farm = panel(t).gap_3().child(div().flex().flex_wrap().items_center().justify_between().gap_2()
            .child(title(t, choose("Что добывать", "What to farm")))
            .child(meta(t, if self.farm.steel_path { choose("Стальной путь", "Steel Path") } else { choose("Обычный режим", "Normal mode") })))
            .child(meta(t, if self.farm.steel_path {
                choose("Отдельные таблицы Стального пути пока не подтверждены. Обычные шансы не переносим.", "Separate Steel Path tables are unverified. Normal-mode chances are not carried over.")
            } else {
                choose("Первые недостающие типы по приоритету целей. Количество — общая нехватка после резервов, не обещание добычи.", "First missing types by goal priority. Quantity is the total remaining after reservations, not promised yield.")
            }));
        if hints.is_empty() {
            farm = farm.child(meta(
                t,
                choose(
                    "Нет подтверждённых недостающих компонентов в рассчитанных целях.",
                    "No confirmed missing components in calculated goals.",
                ),
            ));
        }
        for (index, hint) in hints.iter().enumerate() {
            let (note, node) = match &hint.evidence {
                Evidence::Node { node, access } => (
                    format!(
                        "{} · {} ({}) · {}",
                        choose("Таблица наград DE / WFCD", "DE / WFCD reward table"),
                        node.node,
                        node.area,
                        access_label(access)
                    ),
                    node.node_id.clone(),
                ),
                Evidence::Region { area, access } => (
                    format!(
                        "{}: {} · {}",
                        choose(
                            "Подсказка каталога (не шанс узла)",
                            "Catalogue hint (not node chance)"
                        ),
                        crate::live_ui::world_word(area),
                        access_label(access)
                    ),
                    None,
                ),
                Evidence::Details => (
                    choose(
                        "Доступный узел не подтверждён.",
                        "No confirmed accessible node.",
                    )
                    .to_owned(),
                    None,
                ),
                Evidence::SteelPath => (String::new(), None),
            };
            let item_id = hint.id.to_owned();
            let mut line = row(t)
                .child(text_group(
                    t,
                    format!("{} ×{}", planner_item_label(view, hint.id), hint.quantity),
                    note,
                ))
                .child(
                    button(t, false)
                        .id(("cephalon-acquisition", index))
                        .tab_index(0)
                        .focus_visible(move |el| el.border_color(rgb(t.accent)))
                        .child(if self.farm.steel_path {
                            choose("Справка", "Reference")
                        } else {
                            choose("Где добыть", "Where to get")
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_full_item(item_id.clone(), cx);
                            this.core.detail_tab = 1;
                        })),
                );
            if let Some(node) = node {
                line = line.child(
                    button(t, false)
                        .id(("cephalon-node", index))
                        .tab_index(0)
                        .focus_visible(move |el| el.border_color(rgb(t.accent)))
                        .child(choose("Карта →", "Chart →"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_star_chart_node(node.clone(), cx)
                        })),
                );
            }
            farm = farm.child(line);
        }
        farm = farm.child(div().flex().flex_wrap().gap_2()
            .child(button(t, false).id("cephalon-routes").tab_index(0).focus_visible(move |el| el.border_color(rgb(t.accent))).child(choose("Все маршруты", "All routes"))
                .on_click(cx.listener(|this, _, _, cx| this.open_farm_routes(cx))))
            .child(button(t, false).id("cephalon-chart").tab_index(0).focus_visible(move |el| el.border_color(rgb(t.accent))).child(choose("Звёздная карта", "Star chart"))
                .on_click(cx.listener(|this, _, _, cx| this.navigate(STAR_CHART_SECTION, cx)))))
            .child(meta(t, view.farm.fetched_at.map(|at| snapshot_age(at, current)).unwrap_or_else(
                || choose("Структурированного снимка таблиц нет; подсказки каталога остаются справочными.", "No structured table snapshot; catalogue hints remain reference information.").into())));
        root = root.child(farm);

        let world_snapshot = self
            .live
            .world
            .as_ref()
            .map(|s| {
                let server = s.data["timestamp"]
                    .as_str()
                    .and_then(nexus_domain::live::timestamp);
                let stale = s.stale(current, 660)
                    || server.is_none_or(|at| {
                        s.fetched_at.saturating_sub(at) > 180 || at > current.saturating_add(60)
                    });
                let status = if stale {
                    choose(
                        "Устарел; доступность не подтверждена",
                        "Stale; availability unconfirmed",
                    )
                } else if self.live.world_error.is_some() {
                    choose("Не удалось обновить", "Refresh failed")
                } else {
                    choose("Последний снимок", "Last snapshot")
                };
                format!("{status} · {}", snapshot_age(s.fetched_at, current))
            })
            .unwrap_or_else(|| choose("Нет полного снимка", "No full snapshot").into());
        let enabled = self.overlay.prefs.enabled;
        root.child(panel(t).gap_2().child(title(t, choose("Источники и инструменты", "Sources and tools")))
            .child(row(t).child(text_group(t, "WarframeStat.us".into(), world_snapshot))
                .child(button(t, false).id("cephalon-world").tab_index(0).focus_visible(move |el| el.border_color(rgb(t.accent))).child(choose("Мир →", "World →"))
                    .on_click(cx.listener(|this, _, _, cx| this.navigate(3, cx)))))
            .child(row(t).child(text_group(t, choose("Игровой оверлей", "Game overlay").into(), if enabled {
                choose("Включён в настройках; работу в игре нужно проверить", "Enabled in Settings; in-game behavior still needs verification").into()
            } else {
                choose("Выключен; включается только по желанию", "Off; enable only if wanted").into()
            })).child(button(t, false).id("cephalon-overlay").tab_index(0).focus_visible(move |el| el.border_color(rgb(t.accent))).child(choose("Настройки →", "Settings →"))
                .on_click(cx.listener(|this, _, _, cx| this.navigate(10, cx)))))
            .child(meta(t, choose("Cephalon не использует облачный ИИ. Сведения основаны на текущих локальных данных; отсутствие источника не заменяется догадкой.", "Cephalon does not use cloud AI. Advice is based on current local data; missing evidence is never replaced with a guess."))))
    }
}
