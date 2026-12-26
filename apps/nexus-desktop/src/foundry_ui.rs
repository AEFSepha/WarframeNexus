use crate::design_ui::{button, panel};
use crate::i18n::{child as tr, choose};
use crate::{Nexus, live_ui::countdown};
use gpui::{Context, Div, div, prelude::*, px, rgb, rgba};
use nexus_data_sync::live::now;
use nexus_database::profile::ProfileChange;
use nexus_domain::foundry::Job;
use nexus_glass::THEMES;
#[derive(Default)]
pub struct FoundryState {
    pub filter: usize,
    pub(crate) manual_filter: bool,
    pub(crate) expanded_job: Option<String>,
    pub(crate) materials_offset: usize,
    pub(crate) confirm_cancel: Option<String>,
    pub(crate) ocr_options_open: bool,
    pub offset: usize,
    pub resources_offset: usize,
    pub candidate: Option<(String, String, u64)>,
    pub pending: bool,
    pub(crate) ocr: crate::foundry_ocr::FoundryOcrState,
}
impl FoundryState {
    fn effective_filter(&self, jobs: &[Job]) -> usize {
        if self.manual_filter || self.filter != 0 {
            self.filter
        } else if jobs.iter().any(|j| j.state == "running") {
            1
        } else {
            0
        }
    }
    fn select_filter(&mut self, filter: usize) {
        self.manual_filter = true;
        self.filter = filter;
        self.offset = 0;
        self.confirm_cancel = None;
        self.materials_offset = 0;
    }
    fn show_ready(&mut self) {
        self.select_filter(1);
    }
}
const MATERIAL_PAGE_SIZE: usize = 12;
fn material_page_offset(count: usize, position: usize) -> usize {
    position.min(count.saturating_sub(1)) / MATERIAL_PAGE_SIZE * MATERIAL_PAGE_SIZE
}
fn filtered_jobs(jobs: &[Job], filter: usize, current: i64) -> Vec<&Job> {
    let mut filtered: Vec<_> = jobs
        .iter()
        .rev()
        .filter(|j| match filter {
            0 => j.state == "planned",
            1 => j.state == "running",
            _ => matches!(j.state.as_str(), "completed" | "cancelled"),
        })
        .collect();
    if filter == 1 {
        filtered.sort_by(|a, b| {
            (!a.ready(current), a.ends_at.unwrap_or(i64::MAX), &a.id).cmp(&(
                !b.ready(current),
                b.ends_at.unwrap_or(i64::MAX),
                &b.id,
            ))
        });
    }
    filtered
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
        self.open_foundry(cx);
        self.foundry.show_ready();
    }
    pub(crate) fn prepare_foundry(
        &mut self,
        id: String,
        name: String,
        seconds: u64,
        cx: &mut Context<Self>,
    ) {
        self.open_foundry(cx);
        self.foundry.select_filter(0);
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
    fn optional_foundry_import(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        panel(t)
            .p_2()
            .gap_1()
            .child(
                button(t, self.foundry.ocr_options_open)
                    .id("foundry-import-options")
                    .w_full()
                    .text_sm()
                    .child(if self.foundry.ocr_options_open {
                        choose("Скрыть настройки импорта", "Hide import settings")
                    } else {
                        choose(
                            "Импорт из игры · эксперимент · выключен ↓",
                            "Import from game · experimental · off ↓",
                        )
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.foundry.ocr_options_open = !this.foundry.ocr_options_open;
                        cx.notify();
                    })),
            )
            .when(self.foundry.ocr_options_open, |el| {
                el.child(self.foundry_ocr_panel(cx))
            })
    }

    fn foundry_add_controls(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let mut root = div().flex().flex_col().gap_1();
        if let Some((id, name, seconds)) = &self.foundry.candidate {
            let name = crate::i18n::item_label(id, name);
            root = root.child(
                panel(t)
                    .gap_2()
                    .child(tr(format!("Новая партия: {name}")))
                    .child(div().text_xs().child(tr(if *seconds > 0 {
                        format!(
                            "WFCD: {}. {}",
                            crate::i18n::duration_seconds(*seconds),
                            choose(
                                "Время можно изменить в секундах.",
                                "You can edit the duration in seconds."
                            )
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
        root
    }

    pub(crate) fn foundry_view(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let mut root = crate::design_ui::page(t).w_full().gap_2().child(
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
                    crate::design_ui::primary(t)
                        .id("foundry-pick")
                        .child(tr("Выбрать рецепт в энциклопедии →"))
                        .on_click(cx.listener(|this, _, _, cx| this.navigate(1, cx))),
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
        root = root.child(div().text_xs().text_color(rgb(t.muted)).child(choose(
            "Локальные таймеры · без списания ресурсов",
            "Local timers · no inventory consumption",
        )));
        let ocr_at_top = self.foundry.ocr.present_at_top();
        if ocr_at_top {
            root = root.child(self.foundry_ocr_panel(cx));
        }
        if let Some(error) = &self.profile.error {
            root = root.child(div().text_color(rgb(t.accent)).child(tr(error.clone())));
        }
        let ready_first = self
            .profile
            .view
            .as_ref()
            .and_then(|v| v.profile.foundry.as_ref())
            .is_some_and(|jobs| self.foundry.effective_filter(jobs) == 1);
        if !ready_first {
            root = root.child(self.foundry_add_controls(cx));
        }
        let Some(view) = &self.profile.view else {
            return root
                .child(tr("Открываем кузницу…"))
                .when(!ocr_at_top, |el| el.child(self.optional_foundry_import(cx)));
        };
        let jobs = view.profile.foundry.as_deref().unwrap_or_default();
        let current = now();
        let filter = self.foundry.effective_filter(jobs);
        root = root.when(!self.compact, |el| {
            el.child(div().text_color(rgb(t.accent)).child(tr(format!(
                "В плане: {} · таймеров: {} · готовы: {} · в истории: {}",
                jobs.iter().filter(|j| j.state == "planned").count(),
                jobs.iter().filter(|j| j.state == "running").count(),
                self.foundry_ready(),
                jobs.iter()
                    .filter(|j| matches!(j.state.as_str(), "completed" | "cancelled"))
                    .count()
            ))))
        });
        let mut tabs = div().flex().flex_wrap().gap_2();
        let counts = [
            jobs.iter().filter(|j| j.state == "planned").count(),
            jobs.iter().filter(|j| j.state == "running").count(),
            jobs.iter()
                .filter(|j| matches!(j.state.as_str(), "completed" | "cancelled"))
                .count(),
        ];
        for (i, label) in [
            choose("В плане", "Planned"),
            choose("Таймеры", "Timers"),
            choose("История", "History"),
        ]
        .into_iter()
        .enumerate()
        {
            tabs = tabs.child(
                crate::design_ui::tab(t, filter == i)
                    .id(("foundry-tab", i))
                    .child(if i == 1 {
                        format!(
                            "{label} {} · {} {}",
                            counts[i],
                            self.foundry_ready(),
                            choose("готово", "ready")
                        )
                    } else {
                        format!("{label} {}", counts[i])
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.foundry.select_filter(i);
                        cx.notify();
                    })),
            );
        }
        root = root.child(tr(tabs));
        let filtered = filtered_jobs(jobs, filter, current);
        let offset = self
            .foundry
            .offset
            .min(filtered.len().saturating_sub(1) / 20 * 20);
        if filtered.is_empty() {
            root = root.child(tr("В этом списке пока нет записей."));
        }
        for j in filtered.iter().skip(offset).take(20) {
            let ready = j.ready(current);
            let state = if ready {
                choose("Готово по таймеру", "Timer finished")
            } else {
                match j.state.as_str() {
                    "planned" => choose("В плане", "Planned"),
                    "running" => choose("Изготавливается", "In progress"),
                    "completed" => choose("Завершено вручную", "Completed manually"),
                    _ => choose("Отменено", "Cancelled"),
                }
            };
            let name = crate::i18n::item_label(
                &j.item_id,
                view.profile
                    .identities
                    .iter()
                    .find(|i| i.id == j.item_id)
                    .map_or(j.name.as_str(), |i| i.name.as_str()),
            );
            let duration = crate::i18n::duration_seconds(j.seconds);
            let expanded = self.foundry.expanded_job.as_ref() == Some(&j.id);
            let mut card = panel(t)
                .p_3()
                .gap_2()
                .min_w_0()
                .when(ready, |el| el.border_color(rgba((t.accent << 8) | 0x70)))
                .child(
                    div()
                        .flex()
                        .gap_3()
                        .items_center()
                        .min_w_0()
                        .child(self.item_image(&j.item_id, 48.))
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
                                        .line_clamp(2)
                                        .child(format!("{name} ×{}", j.output)),
                                )
                                .child(div().text_xs().text_color(rgb(t.muted)).child(format!(
                                    "{duration} · {}",
                                    if j.manual_duration {
                                        choose("вручную", "manual")
                                    } else {
                                        "WFCD"
                                    }
                                ))),
                        )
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
                                        .text_color(rgb(if ready {
                                            t.accent
                                        } else {
                                            t.foreground
                                        }))
                                        .child(state),
                                )
                                .when(j.state == "running" && !ready, |el| {
                                    el.child(div().text_lg().text_color(rgb(t.accent)).child(
                                        j.ends_at.map(countdown).unwrap_or_else(|| "—".into()),
                                    ))
                                }),
                        ),
                );
            if let Some(end) = j.ends_at
                && matches!(j.state.as_str(), "running" | "completed")
            {
                card = card.child(div().text_xs().text_color(rgb(t.muted)).child(format!(
                    "{}: {}",
                    choose("Окончание", "Ends"),
                    crate::i18n::local_datetime(end)
                )));
            }
            if ready {
                card = card.child(div().text_xs().text_color(rgb(t.muted)).child(choose(
                    "Проверь предмет в игре",
                    "Verify completion in game",
                )));
            }
            let key = j.id.clone();
            let mut actions = div().flex().flex_wrap().gap_2().items_center();
            if j.state == "planned" || ready {
                let id = j.id.clone();
                let action = if j.state == "planned" {
                    "start"
                } else {
                    "complete"
                };
                actions = actions.child(
                    crate::design_ui::primary(t)
                        .id(gpui::SharedString::from(format!("foundry-action-{key}")))
                        .text_xs()
                        .when(self.profile.busy, |el| el.opacity(0.55))
                        .child(if action == "start" {
                            choose("Запустить таймер", "Start timer")
                        } else {
                            choose("Подтвердить готовность", "Confirm completion")
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !this.profile.busy {
                                this.profile_change(
                                    ProfileChange::FoundryAction {
                                        id: id.clone(),
                                        action: action.into(),
                                    },
                                    cx,
                                );
                                if action == "start" {
                                    this.foundry.show_ready();
                                }
                            }
                        })),
                );
            }
            let id = j.id.clone();
            actions = actions.child(
                button(t, expanded)
                    .id(gpui::SharedString::from(format!("foundry-expand-{key}")))
                    .text_xs()
                    .child(if expanded {
                        choose("Скрыть детали ↑", "Hide details ↑")
                    } else {
                        choose("Детали ↓", "Details ↓")
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.foundry.expanded_job = if expanded { None } else { Some(id.clone()) };
                        this.foundry.materials_offset = 0;
                        this.foundry.confirm_cancel = None;
                        cx.notify();
                    })),
            );
            card = card.child(actions);
            if expanded {
                if let Some(start) = j.started_at {
                    card = card.child(div().text_xs().text_color(rgb(t.muted)).child(format!(
                        "{}: {}",
                        choose("Начало", "Started"),
                        crate::i18n::local_datetime(start)
                    )));
                }
                if let Some(finish) = j.finished_at {
                    card = card.child(div().text_xs().text_color(rgb(t.muted)).child(format!(
                        "{}: {}",
                        choose("В архиве с", "Archived"),
                        crate::i18n::local_datetime(finish)
                    )));
                }
                if !j
                    .materials
                    .iter()
                    .any(|m| m.id == nexus_database::profile::CREDITS)
                {
                    card = card.child(div().text_xs().text_color(rgb(t.muted)).child(choose("Стоимость в кредитах в снимке не указана; бесплатное изготовление не подтверждено.", "The snapshot has no credit cost; free crafting is not confirmed.")));
                }
                card = card.child(
                    div()
                        .text_sm()
                        .text_color(rgb(t.muted))
                        .child(choose("Материалы рецепта", "Recipe materials")),
                );
                let material_offset =
                    material_page_offset(j.materials.len(), self.foundry.materials_offset);
                let mut materials = div().flex().flex_col().gap_1();
                for m in j
                    .materials
                    .iter()
                    .skip(material_offset)
                    .take(MATERIAL_PAGE_SIZE)
                {
                    materials = materials.child(
                        div()
                            .flex()
                            .gap_2()
                            .items_center()
                            .min_w_0()
                            .child(self.item_image(&m.id, 28.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(
                                        div()
                                            .line_clamp(2)
                                            .text_xs()
                                            .child(crate::i18n::item_label(&m.id, &m.name)),
                                    )
                                    .when(!m.consumed, |el| {
                                        el.child(
                                            div()
                                                .text_xs()
                                                .text_color(rgb(t.muted))
                                                .child(choose("Не расходуется", "Reusable")),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_xs()
                                    .child(format!("×{}", m.quantity)),
                            ),
                    );
                }
                if j.materials.len() > MATERIAL_PAGE_SIZE {
                    let has_next = material_offset + MATERIAL_PAGE_SIZE < j.materials.len();
                    materials = materials.child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .when(material_offset > 0, |el| {
                                el.child(
                                    button(t, false)
                                        .id("foundry-material-prev")
                                        .text_xs()
                                        .child("←")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.foundry.materials_offset =
                                                material_offset.saturating_sub(MATERIAL_PAGE_SIZE);
                                            cx.notify();
                                        })),
                                )
                            })
                            .child(format!(
                                "{} / {}",
                                material_offset / MATERIAL_PAGE_SIZE + 1,
                                j.materials.len().div_ceil(MATERIAL_PAGE_SIZE)
                            ))
                            .when(has_next, |el| {
                                el.child(
                                    button(t, false)
                                        .id("foundry-material-next")
                                        .text_xs()
                                        .child("→")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.foundry.materials_offset =
                                                material_offset + MATERIAL_PAGE_SIZE;
                                            cx.notify();
                                        })),
                                )
                            }),
                    );
                }
                card = card.child(materials);
                let item = j.item_id.clone();
                card =
                    card.child(
                        button(t, false)
                            .id(gpui::SharedString::from(format!("foundry-detail-{key}")))
                            .text_xs()
                            .self_start()
                            .child(choose("О предмете и рецепте →", "Item and recipe →"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_full_item(item.clone(), cx)
                            })),
                    );
                if matches!(j.state.as_str(), "planned" | "running") {
                    let confirming = self.foundry.confirm_cancel.as_ref() == Some(&j.id);
                    if confirming {
                        let id = j.id.clone();
                        card = card.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(div().text_xs().text_color(rgb(t.accent)).child(format!(
                                    "{}: {name}?",
                                    choose("Отменить и перенести в историю", "Cancel and archive")
                                )))
                                .child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .gap_2()
                                        .child(
                                            button(t, false)
                                                .id("foundry-confirm-cancel")
                                                .child(choose("Да, отменить", "Yes, cancel"))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    if !this.profile.busy
                                                        && this.foundry.confirm_cancel.as_ref()
                                                            == Some(&id)
                                                    {
                                                        this.profile_change(
                                                            ProfileChange::FoundryAction {
                                                                id: id.clone(),
                                                                action: "cancel".into(),
                                                            },
                                                            cx,
                                                        );
                                                        this.foundry.confirm_cancel = None;
                                                    }
                                                })),
                                        )
                                        .child(
                                            button(t, false)
                                                .id("foundry-keep-job")
                                                .child(choose("Не отменять", "Keep timer"))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.foundry.confirm_cancel = None;
                                                    cx.notify();
                                                })),
                                        ),
                                ),
                        );
                    } else {
                        let id = j.id.clone();
                        card = card.child(
                            button(t, false)
                                .id(gpui::SharedString::from(format!("foundry-cancel-{key}")))
                                .text_xs()
                                .self_start()
                                .child(choose("Отменить → в историю", "Cancel → archive"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.foundry.confirm_cancel = Some(id.clone());
                                    cx.notify();
                                })),
                        );
                    }
                }
            }
            root = root.child(card);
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
            .when(ready_first, |el| el.child(self.foundry_add_controls(cx)))
            .child(div().text_xs().text_color(rgb(t.muted)).child(choose("Одна запись — одна партия рецепта. Готовность таймера не выдаёт предмет и не закрывает цель. Проверь изменения коллекции вручную.", "One entry is one recipe batch. Timer completion does not grant items or close goals. Update inventory manually.")))
            .when(!ocr_at_top, |el| el.child(self.optional_foundry_import(cx)))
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
            let name = crate::i18n::item_label(id, name);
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
    fn running_tab_prioritizes_ready_even_with_many_jobs() {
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
        let mut jobs = (0..30)
            .map(|i| job(&format!("running-{i}"), "running", Some(101 + i)))
            .collect::<Vec<_>>();
        jobs.push(job("ready", "running", Some(99)));
        jobs.push(job("claimed", "completed", Some(98)));
        assert_eq!(filtered_jobs(&jobs, 1, 100)[0].id, "ready");
        let mut state = FoundryState::default();
        assert_eq!(state.effective_filter(&jobs), 1);
        state.select_filter(0);
        assert_eq!(state.effective_filter(&jobs), 0);
    }
    #[test]
    fn large_material_snapshot_pages_clamp() {
        assert_eq!(material_page_offset(1000, 999), 996);
        assert_eq!(material_page_offset(12, 96), 0);
        assert_eq!(material_page_offset(0, 96), 0);
    }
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
