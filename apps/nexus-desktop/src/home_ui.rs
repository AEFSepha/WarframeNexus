//! Personal dashboard. The compact cards summarize existing local state; they never
//! fetch external prices or mutate a craft/goal while rendering.
use crate::Nexus;
use crate::design_ui::{button, panel, primary};
use crate::i18n::{child as tr, choose};
use crate::live_ui::{
    age, countdown, world_game_node, world_nightwave_text, world_node, world_word,
};
use gpui::{Context, Div, div, img, prelude::*, px, rgb, rgba};
use nexus_data_sync::live::{now, world_cycles};
use nexus_domain::{
    foundry::Job,
    live::{Snapshot, is_active, timestamp},
    profile::Goal,
};
use nexus_glass::{THEMES, Theme};
use serde_json::Value;

const MAX_PREVIEW_ROWS: usize = 3;
const MAX_EVENTS: usize = 4;

#[derive(Debug, PartialEq, Eq)]
struct WorldEvent {
    label: &'static str,
    detail: String,
    at: i64,
    timer_label: &'static str,
    tab: usize,
    source: &'static str,
}

/// The World source timestamp is separate from the local fetch time. A recently fetched
/// but stale upstream response is still a saved snapshot, not verified live information.
fn stale_world(snapshot: &Snapshot<Value>, current: i64) -> bool {
    snapshot.stale(current, 660)
        || snapshot.data["timestamp"]
            .as_str()
            .and_then(timestamp)
            .is_none_or(|server| {
                server > snapshot.fetched_at.saturating_add(60)
                    || snapshot.fetched_at.saturating_sub(server) > 180
            })
}

fn ending_at(entry: &Value, current: i64) -> Option<i64> {
    if is_active(entry, current) {
        entry["expiry"].as_str().and_then(timestamp)
    } else {
        None
    }
}

fn soonest_active(entries: &Value, current: i64) -> Option<(&Value, i64)> {
    entries
        .as_array()?
        .iter()
        .filter_map(|entry| Some((entry, ending_at(entry, current)?)))
        .min_by_key(|(_, end)| *end)
}

fn source_text<'a>(entry: &'a Value, field: &str) -> &'a str {
    entry[field].as_str().unwrap_or("—")
}

/// One row per activity class: otherwise many short fissures crowd out alerts and hunts.
/// No new missions are inferred; invalid/expired entries are omitted, and the upcoming
/// Baro arrival appears only with a real, internally consistent schedule.
fn world_events(data: &Value, current: i64) -> Vec<WorldEvent> {
    let mut events = Vec::new();
    let end = choose("До окончания", "Ends in");
    for (key, label) in [
        ("sortie", choose("Вылазка", "Sortie")),
        ("archonHunt", choose("Архонтская охота", "Archon Hunt")),
        ("arbitration", choose("Арбитраж", "Arbitration")),
    ] {
        let event = &data[key];
        if let Some(at) = ending_at(event, current) {
            let detail = event["boss"]
                .as_str()
                .map(world_word)
                .unwrap_or_else(|| world_game_node(data, source_text(event, "node")));
            events.push(WorldEvent {
                label,
                detail,
                at,
                timer_label: end,
                tab: 0,
                source: "WarframeStat.us",
            });
        }
    }
    if let Some((fissure, at)) = soonest_active(&data["fissures"], current) {
        let detail = format!(
            "{} · {}{}{}",
            world_word(source_text(fissure, "tier")),
            world_game_node(data, source_text(fissure, "node")),
            if fissure["isHard"].as_bool() == Some(true) {
                choose(" · Стальной путь", " · Steel Path")
            } else {
                ""
            },
            if fissure["isStorm"].as_bool() == Some(true) {
                choose(" · Шторм", " · Void Storm")
            } else {
                ""
            },
        );
        events.push(WorldEvent {
            label: choose("Разлом", "Fissure"),
            detail,
            at,
            timer_label: end,
            tab: 1,
            source: "WarframeStat.us",
        });
    }
    if let Some((alert, at)) = soonest_active(&data["alerts"], current) {
        let mission = &alert["mission"];
        let detail = format!(
            "{} · {}",
            world_word(source_text(mission, "type")),
            world_node(data, source_text(mission, "node"))
        );
        events.push(WorldEvent {
            label: choose("Оповещение", "Alert"),
            detail,
            at,
            timer_label: end,
            tab: 0,
            source: "WarframeStat.us",
        });
    }
    if let Some((task, at)) = soonest_active(&data["nightwave"]["activeChallenges"], current) {
        events.push(WorldEvent {
            label: choose("Ночная волна", "Nightwave"),
            detail: world_nightwave_text(task, true),
            at,
            timer_label: end,
            tab: 3,
            source: "WarframeStat.us",
        });
    }
    let trader = &data["voidTrader"];
    if let Some(at) = ending_at(trader, current) {
        events.push(WorldEvent {
            label: choose("Баро Ки’Тиир", "Baro Ki'Teer"),
            detail: world_node(data, source_text(trader, "location")),
            at,
            timer_label: choose("До отлёта", "Departs in"),
            tab: 0,
            source: "WarframeStat.us",
        });
    } else if let Some(at) = trader["activation"]
        .as_str()
        .and_then(timestamp)
        .filter(|at| *at > current)
        && trader["expiry"]
            .as_str()
            .and_then(timestamp)
            .is_some_and(|expiry| expiry > at)
        && trader["expired"].as_bool() != Some(true)
    {
        events.push(WorldEvent {
            label: choose("Баро Ки’Тиир", "Baro Ki'Teer"),
            detail: world_node(data, source_text(trader, "location")),
            at,
            timer_label: choose("До прибытия", "Arrives in"),
            tab: 0,
            source: "WarframeStat.us",
        });
    }
    events
}

fn available_cycles(
    primary: Option<&Snapshot<Value>>,
    fallback: Option<&Snapshot<world_cycles::CycleSnapshot>>,
    current: i64,
) -> Vec<WorldEvent> {
    let fallback = fallback.filter(|snapshot| snapshot.data.fresh(current));
    let mut cycles = Vec::new();
    for (key, label) in [
        ("earthCycle", choose("Земля", "Earth")),
        ("cetusCycle", choose("Цетус", "Cetus")),
        ("vallisCycle", choose("Долина Сфер", "Orb Vallis")),
        ("cambionCycle", choose("Камбион", "Cambion Drift")),
        ("zarimanCycle", choose("Зариман", "Zariman")),
        ("duviriCycle", choose("Дувири", "Duviri")),
    ] {
        let current_phase = primary
            .filter(|s| {
                world_cycles::usable_primary(&s.data, key, s.fetched_at, current)
                    && !stale_world(s, current)
            })
            .and_then(|s| {
                Some((
                    s.data[key]["state"].as_str()?,
                    s.data[key]["expiry"].as_str().and_then(timestamp)?,
                    "WarframeStat.us",
                ))
            })
            .or_else(|| {
                fallback
                    .and_then(|s| s.data.cycles.get(key))
                    .filter(|c| c.expires_at > current)
                    .map(|c| {
                        (
                            c.state.as_str(),
                            c.expires_at,
                            choose("Расчёт · DE", "Calculated · DE"),
                        )
                    })
            });
        let Some((state, at, source)) = current_phase else {
            continue;
        };
        let detail = match state {
            "day" => choose("День", "Day"),
            "night" => choose("Ночь", "Night"),
            "warm" => choose("Тепло", "Warm"),
            "cold" => choose("Холод", "Cold"),
            "fass" => choose("Фасс", "Fass"),
            "vome" => choose("Воум", "Vome"),
            "grineer" => choose("Гринир", "Grineer"),
            "corpus" => choose("Корпус", "Corpus"),
            "joy" => choose("Радость", "Joy"),
            "anger" => choose("Гнев", "Anger"),
            "envy" => choose("Зависть", "Envy"),
            "sorrow" => choose("Печаль", "Sorrow"),
            "fear" => choose("Страх", "Fear"),
            _ => state,
        };
        cycles.push(WorldEvent {
            label,
            detail: detail.to_owned(),
            at,
            timer_label: choose("Смена цикла", "Cycle changes in"),
            tab: 0,
            source,
        });
    }
    cycles
}

fn nearest_cycle(
    primary: Option<&Snapshot<Value>>,
    fallback: Option<&Snapshot<world_cycles::CycleSnapshot>>,
    current: i64,
) -> Option<WorldEvent> {
    available_cycles(primary, fallback, current)
        .into_iter()
        .min_by_key(|event| event.at)
}

fn ready_first(jobs: &[Job], current: i64) -> Vec<&Job> {
    let mut active: Vec<_> = jobs.iter().filter(|j| j.state == "running").collect();
    active.sort_by(|a, b| {
        (!a.ready(current), a.ends_at.unwrap_or(i64::MAX), &a.id).cmp(&(
            !b.ready(current),
            b.ends_at.unwrap_or(i64::MAX),
            &b.id,
        ))
    });
    active
}

fn preview_columns(compact: bool, active: usize) -> u16 {
    if compact {
        1
    } else {
        active.clamp(1, MAX_PREVIEW_ROWS) as u16
    }
}

fn active_goals(goals: &[Goal]) -> Vec<&Goal> {
    let mut active: Vec<_> = goals.iter().filter(|g| g.active && !g.completed).collect();
    active.sort_by_key(|g| (g.priority, g.id));
    active
}

fn title(t: Theme, text: &str) -> Div {
    div()
        .text_lg()
        .line_height(px(24.))
        .text_color(rgb(t.foreground))
        .child(text.to_owned())
}
fn muted(t: Theme, text: impl Into<String>) -> Div {
    div()
        .text_xs()
        .line_height(px(18.))
        .text_color(rgb(t.muted))
        .child(text.into())
}
fn row(t: Theme) -> Div {
    div()
        .min_w_0()
        .flex()
        .gap_3()
        .items_center()
        .py_2()
        .border_t_1()
        .border_color(rgba((t.foreground << 8) | 0x14))
}
fn summary(t: Theme, name: String, description: String) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap_1()
        .child(div().line_clamp(2).child(name))
        .child(muted(t, description))
}
fn link(t: Theme, text: &str) -> Div {
    button(t, false)
        .min_h(px(28.))
        .text_xs()
        .py_1()
        .child(format!("{text} →"))
}

impl Nexus {
    pub(crate) fn home_view(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let current = now();
        let root = div().w_full().flex().flex_col().gap_3();
        let header = div()
            .flex()
            .flex_wrap()
            .justify_between()
            .items_center()
            .gap_3()
            .p_2()
            .child(
                div()
                    .flex()
                    .gap_3()
                    .items_center()
                    .min_w_0()
                    .child(img(self.icon.clone()).size(px(44.)).flex_shrink_0())
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(24.))
                                    .line_height(px(32.))
                                    .child(choose("Мой Nexus", "My Nexus")),
                            )
                            .child(muted(
                                t,
                                choose("Арсенал, планы и события", "Arsenal, plans and events"),
                            )),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(
                        primary(t)
                            .id("home-open-library")
                            .child(choose("Библиотека", "Library"))
                            .on_click(cx.listener(|this, _, _, cx| this.navigate_sidebar(1, cx))),
                    )
                    .child(
                        button(t, false)
                            .id("home-sync")
                            .child(choose("Обновить каталог", "Refresh catalogue"))
                            .when(self.core.syncing, |el| el.opacity(0.55))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if !this.core.syncing {
                                    this.sync_catalog(cx);
                                }
                            })),
                    ),
            );
        // Ready crafts are directly after the page title. Nothing destructive happens on Home.
        let foundry = self.home_foundry(current, cx);
        let middle = div()
            .grid()
            .grid_cols(if self.compact { 1 } else { 2 })
            .gap_3()
            .child(self.home_world(current, cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .min_w_0()
                    .child(self.home_goals(cx))
                    .child(self.home_saved_builds(cx)),
            );
        let mut quick = div()
            .grid()
            .grid_cols(if self.compact { 2 } else { 4 })
            .gap_2();
        for (index, label) in [
            (2, choose("Реликвии", "Relics")),
            (4, "Market"),
            (5, choose("Коллекция", "Collection")),
            (7, choose("Билды сообщества", "Community builds")),
        ] {
            quick = quick.child(
                button(t, false)
                    .id(("home-link", index))
                    .flex()
                    .items_center()
                    .gap_2()
                    .min_w_0()
                    .child(crate::library_ui::library_icon(crate::ICONS[index]))
                    .child(div().min_w_0().child(label))
                    .on_click(cx.listener(move |this, _, _, cx| this.navigate(index, cx))),
            );
        }
        let catalogue = panel(t)
            .p_3()
            .gap_1()
            .child(muted(
                t,
                format!(
                    "{}: {} · {}",
                    choose("Предметов в каталоге", "Catalogue items"),
                    self.core.stats.count,
                    crate::i18n::text(&self.core.status)
                ),
            ))
            .when_some(self.core.error.as_ref(), |el, error| {
                el.child(
                    div()
                        .text_sm()
                        .text_color(rgb(t.accent))
                        .child(tr(error.clone())),
                )
            });
        root.child(header)
            .when(self.startup.finished && (self.startup.failures > 0 || self.startup.online == Some(false)), |el| {
                let failed = self.startup.sources.iter().filter(|(_, ok)| !ok)
                    .map(|(label, _)| match *label {
                        "Каталог и переводы" => choose("Каталог", "Catalogue"),
                        "Каталог Market" => choose("Market", "Market"),
                        "Состояние мира" => choose("Мир", "World"),
                        "Таблицы добычи" => choose("Добыча", "Drops"),
                        "Билды сообщества" => choose("Билды", "Builds"),
                        _ => choose("Разделы", "Sections"),
                    }).collect::<Vec<_>>().join(" · ");
                el.child(panel(t).p_3().gap_1()
                    .child(div().text_sm().text_color(rgb(t.accent)).child(if self.startup.online == Some(false) {
                        choose("Источники недоступны · сохранённые данные", "Sources unreachable · saved data")
                    } else {
                        choose("Часть источников не обновилась", "Some sources could not refresh")
                    }))
                    .when(!failed.is_empty(), |row| row.child(muted(t, failed)))
                    .child(muted(t, choose("Показаны только полученные либо ранее сохранённые данные. Мир обновляется автоматически.", "Showing received or previously saved data only. World refreshes automatically."))))
            })
            .child(foundry)
            .child(middle)
            .child(quick)
            .child(catalogue)
    }

    fn home_foundry(&self, current: i64, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let ready = self
            .profile
            .view
            .as_ref()
            .and_then(|v| v.profile.foundry.as_ref())
            .map_or(0, |jobs| jobs.iter().filter(|j| j.ready(current)).count());
        let mut result = panel(t)
            .p_4()
            .gap_2()
            .when(ready > 0, |el| {
                el.border_color(rgba((t.accent << 8) | 0x70))
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_between()
                    .items_center()
                    .gap_2()
                    .child(title(t, choose("Кузница", "Foundry")))
                    .child(
                        link(t, choose("Открыть", "Open"))
                            .id("home-foundry")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if ready > 0 {
                                    this.open_ready_foundry(cx);
                                } else {
                                    this.open_foundry(cx);
                                }
                            })),
                    ),
            );
        let Some(view) = &self.profile.view else {
            return result.child(muted(
                t,
                choose(
                    "Локальная очередь пока недоступна.",
                    "Local queue is not available yet.",
                ),
            ));
        };
        let jobs = view.profile.foundry.as_deref().unwrap_or_default();
        let active = ready_first(jobs, current);
        let planned = jobs.iter().filter(|j| j.state == "planned").count();
        if active.is_empty() {
            return result.child(muted(
                t,
                if planned == 0 {
                    choose(
                        "Нет активных таймеров. Добавь рецепт в локальную очередь.",
                        "No active timers. Add a recipe to your local queue.",
                    )
                    .to_owned()
                } else {
                    format!(
                        "{}: {planned}",
                        choose("Планируемых партий", "Planned batches")
                    )
                },
            ));
        }
        result = result.child(muted(
            t,
            format!(
                "{}: {ready} · {}: {} · {}: {planned}",
                choose("Готово по таймеру", "Timers elapsed"),
                choose("В работе", "In progress"),
                active.len().saturating_sub(ready),
                choose("В плане", "Planned")
            ),
        ));
        let mut list = div()
            .grid()
            .grid_cols(preview_columns(self.compact, active.len()))
            .gap_3();
        for job in active.iter().take(MAX_PREVIEW_ROWS) {
            let job_ready = job.ready(current);
            list = list.child(
                row(t)
                    .items_start()
                    .child(summary(
                        t,
                        format!(
                            "{} ×{}",
                            crate::i18n::text(
                                view.profile
                                    .identities
                                    .iter()
                                    .find(|i| i.id == job.item_id)
                                    .map_or(job.name.as_str(), |i| i.name.as_str())
                            ),
                            job.output
                        ),
                        if job_ready {
                            choose("Проверь готовность в игре", "Verify completion in game").into()
                        } else {
                            choose("До окончания таймера", "Timer remaining").into()
                        },
                    ))
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_color(rgb(if job_ready { t.accent } else { t.foreground }))
                            .text_sm()
                            .child(if job_ready {
                                choose("Готово", "Ready").into()
                            } else {
                                job.ends_at.map(countdown).unwrap_or_else(|| "—".into())
                            }),
                    ),
            );
        }
        result = result.child(list);
        if active.len() > MAX_PREVIEW_ROWS {
            result = result.child(muted(
                t,
                format!(
                    "{}: {}",
                    choose("Ещё в очереди", "More in queue"),
                    active.len() - MAX_PREVIEW_ROWS
                ),
            ));
        }
        result.child(muted(
            t,
            choose(
                "Локальные таймеры, без автоматического получения предметов из игры.",
                "Local timers; items are not claimed from the game.",
            ),
        ))
    }

    pub(crate) fn overlay_world_lines(&self, current: i64) -> (String, Vec<(String, String)>) {
        let primary = self.live.world.as_ref();
        let stale = primary.is_some_and(|s| stale_world(s, current))
            || self.live.world_error.is_some()
            || self.live.world_cached;
        let mut events = primary
            .map(|s| world_events(&s.data, current))
            .unwrap_or_default();
        events.sort_by_key(|e| e.at);
        let mut cycles = available_cycles(
            primary.filter(|_| !self.live.world_cached),
            self.live.world_cycles.as_ref(),
            current,
        );
        cycles.sort_by_key(|e| e.at);
        cycles.extend(events.into_iter().take(6));
        let summary = primary
            .map(|s| {
                format!(
                    "WarframeStat.us · {} · {}",
                    crate::i18n::text(&age(s.fetched_at)),
                    if stale {
                        choose("Сохранённые данные", "Saved data")
                    } else {
                        choose("Последний снимок", "Latest snapshot")
                    }
                )
            })
            .unwrap_or_else(|| choose("Снимок событий отсутствует", "No event snapshot").into());
        let lines = cycles
            .into_iter()
            .take(12)
            .map(|event| {
                (
                    format!("{} · {}", event.label, event.detail),
                    format!("{} · {}", countdown(event.at), event.source),
                )
            })
            .collect();
        (summary, lines)
    }
    fn home_world(&self, current: i64, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let mut result = panel(t).p_4().gap_2().min_w_0().child(
            div()
                .flex()
                .flex_wrap()
                .justify_between()
                .items_center()
                .gap_2()
                .child(title(t, choose("Ближайшие события", "Upcoming events")))
                .child(
                    link(t, choose("Мир", "World"))
                        .id("home-world")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.world_tab = 0;
                            this.navigate(3, cx);
                        })),
                ),
        );
        let primary = self.live.world.as_ref();
        let stale = primary.is_some_and(|s| stale_world(s, current))
            || self.live.world_error.is_some()
            || self.live.world_cached;
        let mut events = primary
            .map(|s| world_events(&s.data, current))
            .unwrap_or_default();
        if let Some(cycle) = nearest_cycle(
            primary.filter(|_| !self.live.world_cached),
            self.live.world_cycles.as_ref(),
            current,
        ) {
            events.push(cycle);
        }
        events.sort_by_key(|event| event.at);
        if let Some(s) = primary {
            result = result.child(
                div()
                    .text_xs()
                    .line_height(px(18.))
                    .text_color(rgb(if stale { t.accent } else { t.muted }))
                    .child(format!(
                        "WarframeStat.us · {} · {}",
                        crate::i18n::text(&age(s.fetched_at)),
                        if stale {
                            choose(
                                "Снимок — проверь доступность",
                                "Saved snapshot — verify availability",
                            )
                        } else {
                            choose("Последний снимок", "Latest snapshot")
                        }
                    )),
            );
        } else {
            result = result.child(muted(
                t,
                choose(
                    "Снимка событий WarframeStat.us пока нет.",
                    "No WarframeStat.us event snapshot yet.",
                ),
            ));
        }
        if events.iter().any(|e| e.source != "WarframeStat.us")
            && let Some(s) = self.live.world_cycles.as_ref()
        {
            result = result.child(muted(
                t,
                format!(
                    "Digital Extremes · {} · {}",
                    crate::i18n::text(&age(s.data.source_at)),
                    if self.live.world_cycles_error.is_some() {
                        choose(
                            "Резервный снимок — обновление недоступно",
                            "Saved fallback — refresh unavailable",
                        )
                    } else {
                        choose("Расчёт по снимку", "Calculated from snapshot")
                    }
                ),
            ));
        }
        if events.is_empty() {
            return result.child(muted(
                t,
                choose(
                    "Нет событий с подтверждённым временем в имеющихся данных.",
                    "No timed events in the available data.",
                ),
            ));
        }
        for (index, event) in events.into_iter().take(MAX_EVENTS).enumerate() {
            let tab = event.tab;
            result = result.child(
                row(t)
                    .id(("home-event", index))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .hover(move |el| el.bg(rgba((t.foreground << 8) | 0x08)))
                    .child(summary(t, event.label.into(), event.detail))
                    .child(
                        div()
                            .flex_shrink_0()
                            .flex()
                            .flex_col()
                            .items_end()
                            .gap_1()
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(rgb(t.accent))
                                    .child(countdown(event.at)),
                            )
                            .child(muted(t, event.timer_label))
                            .child(muted(t, event.source)),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.world_tab = tab;
                        if tab == 1 {
                            this.world_tier = 0;
                            this.world_mode = 0;
                        }
                        this.navigate(3, cx);
                        this.section_scroll[3].set_offset(gpui::point(px(0.), px(0.)));
                    })),
            );
        }
        result
    }

    fn home_goals(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let mut result = panel(t).p_4().gap_2().min_w_0().child(
            div()
                .flex()
                .flex_wrap()
                .justify_between()
                .items_center()
                .gap_2()
                .child(title(t, choose("Активные цели", "Active goals")))
                .child(
                    link(t, choose("Планировщик", "Planner"))
                        .id("home-planner")
                        .on_click(cx.listener(|this, _, _, cx| this.navigate(6, cx))),
                ),
        );
        let Some(view) = &self.profile.view else {
            return result.child(muted(
                t,
                choose(
                    "Локальные цели пока недоступны.",
                    "Local goals are not available yet.",
                ),
            ));
        };
        let goals = active_goals(&view.profile.goals);
        if goals.is_empty() {
            return result.child(muted(
                t,
                choose(
                    "Нет активных целей. Добавь нужный предмет из библиотеки.",
                    "No active goals. Add an item from the Library.",
                ),
            ));
        }
        for (index, goal) in goals.iter().take(MAX_PREVIEW_ROWS).enumerate() {
            let name = view
                .profile
                .identities
                .iter()
                .find(|i| i.id == goal.item_id)
                .map(|i| i.name.as_str())
                .unwrap_or(&goal.item_id);
            let plan = view.plan.goals.iter().find(|p| p.goal.id == goal.id);
            let description = match plan {
                Some(plan) if !plan.issues.is_empty() => {
                    choose("Проверь зависимости", "Check dependencies").to_owned()
                }
                Some(plan) => {
                    let missing = plan
                        .needs
                        .iter()
                        .filter(|n| n.leaf && n.missing > 0)
                        .map(|n| n.id.as_str())
                        .collect::<std::collections::BTreeSet<_>>()
                        .len();
                    format!(
                        "{}: {missing}",
                        choose("Недостающих позиций", "Missing component types")
                    )
                }
                None => choose("Расчёт ещё недоступен", "Calculation not available yet").into(),
            };
            let id = goal.id;
            result = result.child(
                row(t)
                    .id(("home-goal", index))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .hover(move |el| el.bg(rgba((t.foreground << 8) | 0x08)))
                    .child(summary(
                        t,
                        format!("{} ×{}", crate::i18n::text(name), goal.quantity),
                        description,
                    ))
                    .child(div().text_color(rgb(t.muted)).child("→"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.profile.planner_goal = Some(id);
                        this.navigate(6, cx);
                        this.section_scroll[6].set_offset(gpui::point(px(0.), px(0.)));
                    })),
            );
        }
        if goals.len() > MAX_PREVIEW_ROWS {
            result = result.child(muted(
                t,
                format!(
                    "{}: {}",
                    choose("Ещё целей", "More goals"),
                    goals.len() - MAX_PREVIEW_ROWS
                ),
            ));
        }
        result
    }

    fn home_saved_builds(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let mut result = panel(t).p_4().gap_2().min_w_0().child(
            div()
                .flex()
                .flex_wrap()
                .justify_between()
                .items_center()
                .gap_2()
                .child(title(t, choose("Последние билды", "Recent builds")))
                .child(
                    link(t, choose("Конструктор", "Builder"))
                        .id("home-editor")
                        .on_click(cx.listener(|this, _, _, cx| this.navigate(8, cx))),
                ),
        );
        if !self.editor.saved_loaded && self.editor.saved.is_empty() {
            return result.child(muted(
                t,
                choose(
                    "Локальные билды ещё не загружены.",
                    "Local builds have not been loaded yet.",
                ),
            ));
        }
        if self.editor.saved.is_empty() {
            return result.child(muted(
                t,
                choose(
                    "Нет сохранённых билдов. Собери свою первую конфигурацию.",
                    "No saved builds. Create your first configuration.",
                ),
            ));
        }
        // Storage orders by updated_at DESC; EditorEvent::Saved also moves the saved draft to the front.
        for (index, draft) in self.editor.saved.iter().take(MAX_PREVIEW_ROWS).enumerate() {
            let draft = draft.clone();
            result = result.child(
                row(t)
                    .id(("home-build", index))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .hover(move |el| el.bg(rgba((t.foreground << 8) | 0x08)))
                    .child(summary(
                        t,
                        draft.title.clone(),
                        format!(
                            "{} · {}: {}",
                            crate::core_ui::name(&draft.item),
                            choose("Конфигураций", "Configurations"),
                            draft.configs.len()
                        ),
                    ))
                    .child(div().text_color(rgb(t.muted)).child("→"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.editor_open(draft.item.id.clone(), None, Some(draft.clone()), cx)
                    })),
            );
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn ignores_expired_and_future_activity_and_uses_soonest_fissure() {
        let current = timestamp("2026-01-01T10:00:00Z").unwrap();
        let data = json!({
            "sortie": {"activation":"2026-01-01T11:00:00Z", "expiry":"2026-01-01T12:00:00Z"},
            "arbitration": {"expiry":"2026-01-01T09:00:00Z"},
            "fissures":[{"expiry":"2026-01-01T10:40:00Z"}, {"expiry":"2026-01-01T10:12:00Z"}, {"expiry":"2026-01-01T10:05:00Z","expired":true}],
            "voidTrader": {"activation":"2026-01-02T10:00:00Z","expiry":"2026-01-03T10:00:00Z"}
        });
        let events = world_events(&data, current);
        assert_eq!(events.len(), 2);
        let fissure = events.iter().find(|e| e.tab == 1).unwrap();
        assert_eq!(fissure.at, current + 720);
        assert_eq!(
            events.iter().find(|e| e.tab == 0).unwrap().at,
            current + 86_400
        );
    }
    #[test]
    fn stale_server_and_missing_source_are_distinguished() {
        let now = timestamp("2026-01-01T10:10:00Z").unwrap();
        let source = Snapshot {
            fetched_at: now,
            data: json!({"timestamp":"2026-01-01T10:00:00Z"}),
        };
        assert!(stale_world(&source, now));
        assert!(nearest_cycle(Some(&source), None, now).is_none());
        let source = Snapshot {
            fetched_at: now,
            data: json!({"timestamp":"2026-01-01T10:09:00Z"}),
        };
        assert!(!stale_world(&source, now));
        assert!(stale_world(&source, now + 660));
    }
    #[test]
    fn cycle_fallback_is_distinct_from_events_and_ignores_expired_phases() {
        let current = 1000;
        let fallback = Snapshot {
            fetched_at: current,
            data: world_cycles::CycleSnapshot {
                source_at: current,
                cycles: std::collections::BTreeMap::from([
                    (
                        "cetusCycle".into(),
                        world_cycles::Cycle {
                            state: "night".into(),
                            expires_at: 1050,
                        },
                    ),
                    (
                        "earthCycle".into(),
                        world_cycles::Cycle {
                            state: "day".into(),
                            expires_at: 999,
                        },
                    ),
                ]),
            },
        };
        let cycle = nearest_cycle(None, Some(&fallback), current).unwrap();
        assert_eq!(cycle.at, 1050);
        assert_ne!(cycle.source, "WarframeStat.us");
        assert!(nearest_cycle(None, Some(&fallback), 1050).is_none());
    }
    #[test]
    fn goal_preview_respects_priority_and_excludes_completed_paused() {
        let goal = |id, priority, active, completed| Goal {
            id,
            priority,
            active,
            completed,
            item_id: id.to_string(),
            quantity: 1,
        };
        let goals = [
            goal(2, 1, true, false),
            goal(3, 0, false, false),
            goal(1, 0, true, false),
            goal(4, -1, true, true),
        ];
        assert_eq!(
            active_goals(&goals)
                .iter()
                .map(|g| g.id)
                .collect::<Vec<_>>(),
            vec![1, 2]
        );
    }
    #[test]
    fn foundry_preview_uses_only_as_many_columns_as_jobs() {
        assert_eq!(preview_columns(false, 0), 1);
        assert_eq!(preview_columns(false, 1), 1);
        assert_eq!(preview_columns(false, 2), 2);
        assert_eq!(preview_columns(false, 9), 3);
        assert_eq!(preview_columns(true, 3), 1);
    }

    #[test]
    fn ready_preview_never_includes_claimed_or_planned_jobs() {
        let job = |id: &str, state: &str, ends_at| Job {
            id: id.into(),
            item_id: id.into(),
            name: id.into(),
            output: 1,
            seconds: 60,
            manual_duration: false,
            materials: vec![],
            state: state.into(),
            started_at: Some(20),
            ends_at,
            finished_at: None,
        };
        let jobs = [
            job("a", "running", Some(80)),
            job("b", "running", Some(60)),
            job("c", "completed", Some(40)),
            job("d", "planned", None),
            job("e", "running", Some(120)),
        ];
        let ordered = ready_first(&jobs, 100);
        assert_eq!(
            ordered.iter().map(|j| j.id.as_str()).collect::<Vec<_>>(),
            vec!["b", "a", "e"]
        );
        assert!(ordered[0].ready(100));
        assert!(!ordered[2].ready(100));
    }
}
