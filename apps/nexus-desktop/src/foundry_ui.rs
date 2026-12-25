use crate::design_ui::{button, panel};
use crate::i18n::child as tr;
use crate::{Nexus, live_ui::countdown};
use gpui::{Context, Div, div, prelude::*, px, rgb, rgba};
use nexus_data_sync::live::now;
use nexus_database::profile::ProfileChange;
use nexus_domain::foundry::utc;
use nexus_glass::THEMES;
#[derive(Default)]
pub struct FoundryState {
    pub filter: usize,
    pub offset: usize,
    pub resources_offset: usize,
    pub candidate: Option<(String, String, u64)>,
    pub pending: bool,
    pub(crate) ocr: crate::foundry_ocr::FoundryOcrState,
}
impl FoundryState {
    fn show_ready(&mut self) {
        self.filter = 1;
        self.offset = 0;
    }
}
impl Nexus {
    pub(crate) fn foundry_ready(&self) -> usize {
        self.profile
            .view
            .as_ref()
            .and_then(|v| v.profile.foundry.as_ref())
            .map(|jobs| jobs.iter().filter(|j| j.ready(now())).count())
            .unwrap_or(0)
    }
    pub(crate) fn open_foundry(&mut self, cx: &mut Context<Self>) {
        self.navigate(crate::FOUNDRY_SECTION, cx);
        self.section_scroll[crate::FOUNDRY_SECTION].set_offset(gpui::point(px(0.), px(0.)));
        cx.notify();
    }
    pub(crate) fn open_ready_foundry(&mut self, cx: &mut Context<Self>) {
        self.foundry.show_ready();
        self.open_foundry(cx);
    }
    pub(crate) fn prepare_foundry(
        &mut self,
        id: String,
        name: String,
        seconds: u64,
        cx: &mut Context<Self>,
    ) {
        self.open_foundry(cx);
        self.foundry.candidate = Some((id, name, seconds));
        self.foundry_duration.update(cx, |i, cx| {
            i.set_text(
                if seconds > 0 {
                    seconds.to_string()
                } else {
                    String::new()
                },
                cx,
            )
        });
    }
    fn schedule_foundry(&mut self, cx: &mut Context<Self>) {
        if self.profile.busy {
            return;
        }
        let Some((id, _, original)) = &self.foundry.candidate else {
            return;
        };
        match self.foundry_duration.read(cx).text().trim().parse::<u64>() {
            Ok(s) if (1..=31_536_000).contains(&s) => {
                let item_id = id.clone();
                let seconds = if s == *original { None } else { Some(s) };
                self.foundry.pending = true;
                self.profile_change(ProfileChange::FoundryAdd { item_id, seconds }, cx);
            }
            _ => {
                self.profile.error=Some("Длительность: целое число секунд от 1 до 31536000. Время из каталога можно исправить вручную.".into());
                cx.notify();
            }
        }
    }
    pub(crate) fn foundry_view(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let mut root = crate::design_ui::page(t).w_full().gap_3().child(
            div()
                .flex()
                .gap_3()
                .flex_wrap()
                .items_center()
                .child(
                    div()
                        .text_2xl()
                        .line_height(gpui::px(32.))
                        .child(tr("Виртуальная кузница")),
                )
                .child(
                    button(t, false)
                        .id("foundry-refresh")
                        .text_xs()
                        .child(tr(if self.profile.busy {
                            "Обработка…"
                        } else {
                            "Обновить"
                        }))
                        .on_click(cx.listener(|this, _, _, cx| this.profile_load(cx))),
                ),
        );
        root=root.child(div().text_xs().text_color(rgb(t.muted)).child(tr("Ручной планировщик: не управляет игрой. Одна запись — одна партия рецепта. Запуск таймера не списывает ресурсы; завершение не выдаёт предмет и не закрывает цель. Сверяй изменения коллекции вручную.")));
        let ocr_at_top = self.foundry.ocr.present_at_top();
        if ocr_at_top {
            root = root.child(self.foundry_ocr_panel(cx));
        }
        if let Some(error) = &self.profile.error {
            root = root.child(div().text_color(rgb(t.accent)).child(tr(error.clone())));
        }
        if let Some((_, name, seconds)) = &self.foundry.candidate {
            root = root.child(
                panel(t)
                    .gap_2()
                    .child(tr(format!("Новая партия: {name}")))
                    .child(div().text_xs().child(tr(if *seconds > 0 {
                        format!(
                            "WFCD: {} с. Можно изменить длительность перед добавлением.",
                            seconds
                        )
                    } else {
                        "В каталоге нет времени. Укажи длительность вручную.".into()
                    })))
                    .child(
                        div()
                            .border_1()
                            .border_color(rgba(t.border))
                            .rounded_lg()
                            .child(tr(self.foundry_duration.clone())),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(
                                button(t, true)
                                    .id("foundry-schedule")
                                    .child(tr("Добавить одну партию"))
                                    .on_click(
                                        cx.listener(|this, _, _, cx| this.schedule_foundry(cx)),
                                    ),
                            )
                            .child(
                                button(t, false)
                                    .id("foundry-close-draft")
                                    .child(tr("Закрыть"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.foundry.candidate = None;
                                        cx.notify();
                                    })),
                            ),
                    ),
            );
        }
        root = root.child(
            crate::design_ui::primary(t)
                .id("foundry-pick")
                .self_start()
                .child(tr("Выбрать рецепт в энциклопедии →"))
                .on_click(cx.listener(|this, _, _, cx| this.navigate(1, cx))),
        );
        let Some(view) = &self.profile.view else {
            return root
                .child(tr("Открываем кузницу…"))
                .when(!ocr_at_top, |el| el.child(self.foundry_ocr_panel(cx)));
        };
        let jobs = view.profile.foundry.as_deref().unwrap_or_default();
        let current = now();
        root = root.child(div().text_color(rgb(t.accent)).child(tr(format!(
                "В плане: {} · таймеров: {} · готовы: {} · в истории: {}",
                jobs.iter().filter(|j| j.state == "planned").count(),
                jobs.iter().filter(|j| j.state == "running").count(),
                self.foundry_ready(),
                jobs.iter()
                    .filter(|j| matches!(j.state.as_str(), "completed" | "cancelled"))
                    .count()
            ))));
        let mut tabs = div().flex().flex_wrap().gap_2();
        for (i, label) in ["Запланировано", "Таймеры / готово", "История"]
            .into_iter()
            .enumerate()
        {
            tabs = tabs.child(
                crate::design_ui::tab(t, self.foundry.filter == i)
                    .id(("foundry-tab", i))
                    .child(tr(label))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.foundry.filter = i;
                        this.foundry.offset = 0;
                        cx.notify();
                    })),
            );
        }
        root = root.child(tr(tabs));
        let filtered: Vec<_> = jobs
            .iter()
            .rev()
            .filter(|j| match self.foundry.filter {
                0 => j.state == "planned",
                1 => j.state == "running",
                _ => matches!(j.state.as_str(), "completed" | "cancelled"),
            })
            .collect();
        let offset = self
            .foundry
            .offset
            .min(filtered.len().saturating_sub(1) / 20 * 20);
        if filtered.is_empty() {
            root = root.child(tr("В этом списке пока нет записей."));
        }
        for (i, j) in filtered.iter().enumerate().skip(offset).take(20) {
            let state = if j.ready(current) {
                "Готово по таймеру"
            } else {
                match j.state.as_str() {
                    "planned" => "Запланировано",
                    "running" => "Таймер запущен",
                    "completed" => "Завершено вручную",
                    _ => "Отменено",
                }
            };
            let mut card = panel(t)
                .gap_2()
                .child(
                    div()
                        .text_lg()
                        .line_height(gpui::px(24.))
                        .text_color(rgb(t.accent))
                        .child(tr(format!(
                            "{} × {} · {state}",
                            view.profile
                                .identities
                                .iter()
                                .find(|i| i.id == j.item_id)
                                .map_or(j.name.as_str(), |i| i.name.as_str()),
                            j.output
                        ))),
                )
                .child(div().text_xs().child(tr(format!(
                    "Одна партия · {} с · {}",
                    j.seconds,
                    if j.manual_duration {
                        "время вручную"
                    } else {
                        "время WFCD"
                    }
                ))));
            if let Some(end) = j.ends_at {
                card = card.child(tr(format!(
                    "Окончание: {} · {}",
                    utc(end),
                    if j.ready(current) {
                        "готово".into()
                    } else if j.state == "running" {
                        countdown(end)
                    } else {
                        "таймер закрыт".into()
                    }
                )));
            }
            if let Some(start) = j.started_at {
                card = card.child(div().text_xs().child(tr(format!("Начало: {}", utc(start)))));
            }
            if let Some(finish) = j.finished_at {
                card = card.child(
                    div()
                        .text_xs()
                        .child(tr(format!("В истории с: {}", utc(finish)))),
                );
            }
            if !j
                .materials
                .iter()
                .any(|m| m.id == nexus_database::profile::CREDITS)
            {
                card=card.child(div().text_xs().text_color(rgb(t.muted)).child(tr("Стоимость в кредитах в снимке не указана; это не подтверждение бесплатного изготовления.")));
            }
            for m in &j.materials {
                card = card.child(div().text_xs().child(tr(format!(
                    "{} × {}{}",
                    m.name,
                    m.quantity,
                    if m.consumed {
                        ""
                    } else {
                        " · не расходуется"
                    }
                ))));
            }
            let mut actions = div().flex().flex_wrap().gap_2();
            if j.state == "planned" || j.ready(current) {
                let id = j.id.clone();
                let action = if j.state == "planned" {
                    "start"
                } else {
                    "complete"
                };
                actions = actions.child(
                    button(t, true)
                        .id(("foundry-action", i))
                        .child(tr(if action == "start" {
                            "Запустить таймер"
                        } else {
                            "Завершить → в историю"
                        }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.profile_change(
                                ProfileChange::FoundryAction {
                                    id: id.clone(),
                                    action: action.into(),
                                },
                                cx,
                            )
                        })),
                );
            }
            if matches!(j.state.as_str(), "planned" | "running") {
                let id = j.id.clone();
                actions = actions.child(
                    button(t, false)
                        .id(("foundry-cancel", i))
                        .child(tr("Отменить → в историю"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.profile_change(
                                ProfileChange::FoundryAction {
                                    id: id.clone(),
                                    action: "cancel".into(),
                                },
                                cx,
                            )
                        })),
                );
            }
            let id = j.item_id.clone();
            actions = actions.child(
                button(t, false)
                    .id(("foundry-detail", i))
                    .child(tr("Подробнее →"))
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.open_full_item(id.clone(), cx)),
                    ),
            );
            root = root.child(tr(card.child(actions)));
        }
        let mut paging = div().flex().gap_2().items_center().child(tr(format!(
            "Страница {} / {}",
            offset / 20 + 1,
            filtered.len().div_ceil(20).max(1)
        )));
        if offset > 0 {
            paging = paging.child(button(t, false).id("foundry-prev").child(tr("←")).on_click(
                cx.listener(move |this, _, _, cx| {
                    this.foundry.offset = offset.saturating_sub(20);
                    cx.notify();
                }),
            ));
        }
        if offset + 20 < filtered.len() {
            paging = paging.child(button(t, false).id("foundry-next").child(tr("→")).on_click(
                cx.listener(move |this, _, _, cx| {
                    this.foundry.offset = offset + 20;
                    cx.notify();
                }),
            ));
        }
        root=root.when(filtered.len() > 20, |el| el.child(tr(paging)))
            .when(!ocr_at_top, |el| el.child(self.foundry_ocr_panel(cx)))
            .child(div().text_lg().line_height(gpui::px(24.)).child(tr("Материалы запланированных партий")))
            .child(div().text_xs().text_color(rgb(t.muted)).child(tr("Прямые компоненты снимков рецептов и кредиты. Запущенные партии исключены. Остаток — после резервов целей; очередь не создаёт вторых резервов и не раскрывает вложенные рецепты. Общая потребность чертежей без расходования берётся по максимуму.")));
        let needs = &view.foundry_needs;
        let offset = self
            .foundry
            .resources_offset
            .min(needs.len().saturating_sub(1) / 25 * 25);
        if needs.is_empty() {
            root = root.child(tr("Нет материалов для будущих партий."));
        }
        for (id, (name, q)) in needs.iter().skip(offset).take(25) {
            let free = view.plan.free.get(id).copied().unwrap_or(0);
            root = root.child(div().text_sm().child(tr(format!(
                "{name}: нужно {q} · свободно {free} · не хватает {}",
                q.saturating_sub(free)
            ))));
        }
        let mut paging = div().flex().gap_2().child(tr(format!(
            "Материалы: страница {} / {}",
            offset / 25 + 1,
            needs.len().div_ceil(25).max(1)
        )));
        if offset > 0 {
            paging = paging.child(
                button(t, false)
                    .id("foundry-res-prev")
                    .child(tr("←"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.foundry.resources_offset = offset.saturating_sub(25);
                        cx.notify();
                    })),
            );
        }
        if offset + 25 < needs.len() {
            paging = paging.child(
                button(t, false)
                    .id("foundry-res-next")
                    .child(tr("→"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.foundry.resources_offset = offset + 25;
                        cx.notify();
                    })),
            );
        }
        root.when(needs.len() > 25, |el| el.child(tr(paging)))
    }
}

#[cfg(test)]
mod ready_navigation_tests {
    use super::*;
    #[test]
    fn ready_link_selects_running_and_resets_page() {
        let mut state = FoundryState {
            filter: 2,
            offset: 60,
            ..Default::default()
        };
        state.show_ready();
        assert_eq!((state.filter, state.offset), (1, 0));
    }
}
