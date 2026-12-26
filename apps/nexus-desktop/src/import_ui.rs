use crate::Nexus;
use crate::design_ui::{accessible_button, panel};
use crate::i18n::{child as tr, choose};
use gpui::{Context, Div, PathPromptOptions, div, prelude::*, rgb};
use nexus_data_sync::profile::ProfileCommand;
use nexus_glass::THEMES;
impl Nexus {
    pub(crate) fn choose_import(&mut self, cx: &mut Context<Self>) {
        if self.profile.busy {
            return;
        }
        self.profile.generation += 1;
        let generation = self.profile.generation;
        self.profile.busy = true;
        self.profile.error = None;
        let result = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Выбрать CSV или JSON коллекции".into()),
        });
        cx.spawn(async move |this, cx| {
            let result = result.await;
            let _ = this.update(cx, |this, cx| {
                if generation != this.profile.generation {
                    return;
                }
                match result {
                    Ok(Ok(Some(paths))) if paths.len() == 1 => this.profile_send(
                        ProfileCommand::PrepareImport {
                            generation,
                            path: paths[0].clone(),
                        },
                        cx,
                    ),
                    Ok(Ok(_)) => {
                        this.profile.busy = false;
                        cx.notify();
                    }
                    error => {
                        this.profile.busy = false;
                        this.profile.error = Some(format!("Не удалось открыть файл: {error:?}"));
                        cx.notify();
                    }
                }
            });
        })
        .detach();
        cx.notify();
    }
    pub(crate) fn export_csv(&mut self, cx: &mut Context<Self>) {
        if self.profile.busy {
            return;
        }
        self.profile.generation += 1;
        self.profile.busy = true;
        self.profile.error = None;
        self.profile_send(
            ProfileCommand::ExportCsv {
                generation: self.profile.generation,
            },
            cx,
        );
    }
    fn apply_import(&mut self, cx: &mut Context<Self>) {
        if self.profile.busy {
            return;
        }
        let Some(preview) = self.profile.import_preview.clone() else {
            return;
        };
        self.profile.generation += 1;
        self.profile.busy = true;
        self.profile.error = None;
        self.profile_send(
            ProfileCommand::ApplyImport {
                generation: self.profile.generation,
                preview,
            },
            cx,
        );
    }
    pub(crate) fn import_view(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let p = self.profile.import_preview.as_ref().unwrap();
        let mut root=crate::design_ui::page(t).w_full().when(!self.compact, |el| el.h_full().min_h_0()).gap_2()
            .child(div().text_2xl().line_height(gpui::px(32.)).child(tr("Предпросмотр импорта")))
            .child(div().text_xs().text_color(rgb(t.muted)).child(tr(p.source.clone())))
            .child(tr(format!("Новых: {} · изменённых: {} · без изменений: {} · остаются вне файла: {}",p.added,p.changed,p.unchanged,p.untouched)))
            .child(tr(format!("Целей добавится: {} · совпадающих целей пропущено: {}",p.new_goals,p.skipped_goals)))
            .child(div().text_xs().text_color(rgb(t.muted)).child(choose("Импорт объединяет данные. Он не затрагивает сохранённые билды, настройки приложения или маршруты и не удаляет отсутствующие в файле записи.", "Import merges data. It does not touch saved builds, app settings or routes, and does not remove records absent from the file.")))
            .child(div().text_xs().child(tr("Совпадающие предмет и ранг заменяются целиком: количество, отметки и заметка. Отсутствующие записи сохраняются. Перед записью создаётся JSON-копия.")));
        if let Some(m) = &p.profile.mastery {
            root=root.child(div().text_xs().child(tr(format!("Мастерство: {} изменений записей · {} записей в файле · пройденный {} · дополнительный XP {}{}",p.mastery_changes,m.records.len(),nexus_domain::mastery::rank_name(m.passed_rank),m.extra_xp,if p.mastery_settings_changed {" · настройки изменятся"} else {""}))));
        }
        if p.settings_changed {
            root = root.child(tr(format!(
                "Рецепты ресурсов после импорта: {}",
                if p.profile.expand_resources {
                    "раскрывать"
                } else {
                    "оставлять конечными"
                }
            )));
        }
        if let Some(error) = &self.profile.error {
            root = root.child(div().text_color(rgb(t.accent)).child(tr(error.clone())));
        }
        root = root.child(
            div()
                .flex()
                .gap_2()
                .flex_wrap()
                .child(
                    accessible_button(
                        t,
                        true,
                        "import-apply",
                        choose("Применить импорт", "Apply import"),
                    )
                    .child(tr(if self.profile.busy {
                        "Сохраняем…"
                    } else {
                        "Применить импорт"
                    }))
                    .on_click(cx.listener(|this, _, _, cx| this.apply_import(cx))),
                )
                .child(
                    accessible_button(t, false, "import-cancel", choose("Отмена", "Cancel"))
                        .child(tr("← Отмена"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if !this.profile.busy {
                                this.profile.import_preview = None;
                                this.profile.error = None;
                                cx.notify();
                            }
                        })),
                ),
        );
        let mastery_records = p
            .profile
            .mastery
            .as_ref()
            .map(|m| m.records.as_slice())
            .unwrap_or_default();
        let jobs = p.profile.foundry.as_deref().unwrap_or_default();
        root = root.child(div().text_xs().child(tr(format!(
            "Кузница: {} записей в файле · {} новых/изменённых; отсутствующие записи сохраняются",
            jobs.len(),
            p.foundry_changes
        ))));
        let total = p.rows.len() + p.profile.goals.len() + mastery_records.len() + jobs.len();
        let mut list = div().flex().flex_col().gap_2();
        let offset = self
            .profile
            .import_offset
            .min(total.saturating_sub(1) / 50 * 50);
        for index in (offset..total).take(50) {
            let row = if let Some(row) = p.rows.get(index) {
                let a = &row.after;
                let label = match &row.before {
                    None => "Новая",
                    Some(b) if b == a => "Без изменений",
                    _ => "Замена",
                };
                let mut card = panel(t)
                    .p_3()
                    .gap_1()
                    .child(
                        div()
                            .text_color(rgb(t.accent))
                            .child(tr(format!("{label} · {} · ранг {}", row.name, a.rank))),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(t.muted))
                            .child(tr(a.item_id.clone())),
                    )
                    .child(tr(format!(
                        "Количество: {} → {}",
                        row.before
                            .as_ref()
                            .map(|b| b.quantity.to_string())
                            .unwrap_or_else(|| "—".into()),
                        a.quantity
                    )));
                let flags = |i: &nexus_domain::profile::Owned| {
                    let yes = |flag| if flag { "да" } else { "нет" };
                    let status = match i.build_status.as_str() {
                        "building" => "изготавливается",
                        "ready" => "готов",
                        _ => "в наличии",
                    };
                    format!(
                        "освоен {} · не расходовать {} · чертёж {} · {}",
                        yes(i.mastered),
                        yes(i.locked),
                        yes(i.blueprint),
                        status
                    )
                };
                if let Some(b) = &row.before {
                    card = card.child(div().text_xs().child(tr(format!("Было: {}", flags(b)))));
                }
                card = card.child(div().text_xs().child(tr(format!("Будет: {}", flags(a)))));
                if let Some(b) = &row.before
                    && b.notes != a.notes
                {
                    card = card.child(
                        div()
                            .text_xs()
                            .child(tr(format!("Прежняя заметка: {}", b.notes))),
                    );
                }
                card.child(div().text_xs().child(tr(format!("Заметка: {}", a.notes))))
            } else if index < p.rows.len() + p.profile.goals.len() {
                let g = &p.profile.goals[index - p.rows.len()];
                let name = p
                    .profile
                    .identities
                    .iter()
                    .find(|i| i.id == g.item_id)
                    .map(|i| i.name.as_str())
                    .unwrap_or(&g.item_id);
                panel(t)
                    .p_3()
                    .gap_1()
                    .child(tr(format!(
                        "Цель · {name} × {} · приоритет {} · активна {} · завершена {}",
                        g.quantity,
                        g.priority,
                        if g.active { "да" } else { "нет" },
                        if g.completed { "да" } else { "нет" }
                    )))
                    .child(div().text_xs().child(tr(g.item_id.clone())))
            } else if index < p.rows.len() + p.profile.goals.len() + mastery_records.len() {
                let r = &mastery_records[index - p.rows.len() - p.profile.goals.len()];
                let old = self
                    .profile
                    .view
                    .as_ref()
                    .and_then(|v| v.profile.mastery.as_ref())
                    .and_then(|m| m.records.iter().find(|m| m.item_id == r.item_id));
                let name = p
                    .profile
                    .identities
                    .iter()
                    .find(|i| i.id == r.item_id)
                    .map(|i| i.name.as_str())
                    .unwrap_or(&r.item_id);
                panel(t)
                    .p_3()
                    .gap_1()
                    .child(tr(format!(
                        "Мастерство · {name} · высший ранг {} → {} · после золочения: {}",
                        old.map(|r| r.rank.to_string())
                            .unwrap_or_else(|| "из коллекции".into()),
                        r.rank,
                        if r.gilded { "да" } else { "нет" }
                    )))
                    .child(div().text_xs().child(tr(r.item_id.clone())))
            } else {
                let j = &jobs[index - p.rows.len() - p.profile.goals.len() - mastery_records.len()];
                let old = self
                    .profile
                    .view
                    .as_ref()
                    .and_then(|v| v.profile.foundry.as_ref())
                    .and_then(|jobs| jobs.iter().find(|r| r.id == j.id));
                let label = |state: &str| match state {
                    "planned" => "запланировано",
                    "running" => "таймер запущен",
                    "completed" => "завершено вручную",
                    "cancelled" => "отменено",
                    _ => "новая",
                };
                let date = |t: Option<i64>| {
                    t.map(crate::i18n::local_datetime)
                        .unwrap_or_else(|| "—".into())
                };
                let mut card = panel(t)
                    .p_3()
                    .gap_1()
                    .child(tr(format!(
                        "Кузница · {} × {} · {} → {} · {}{}",
                        j.name,
                        j.output,
                        old.map(|r| label(&r.state)).unwrap_or("новая"),
                        label(&j.state),
                        crate::i18n::duration_seconds(j.seconds),
                        if j.manual_duration {
                            " · время вручную"
                        } else {
                            " · время WFCD"
                        }
                    )))
                    .child(
                        div()
                            .text_xs()
                            .child(tr(format!("ID: {} · предмет: {}", j.id, j.item_id))),
                    );
                card = card.child(div().text_xs().child(tr(format!(
                    "Начало: {} · окончание: {} · в истории: {}",
                    date(j.started_at),
                    date(j.ends_at),
                    date(j.finished_at)
                ))));
                for m in &j.materials {
                    card = card.child(div().text_xs().child(tr(format!(
                        "{} × {}{} · {}",
                        m.name,
                        m.quantity,
                        if m.consumed {
                            ""
                        } else {
                            " (не расходуется)"
                        },
                        m.id
                    ))));
                }
                card
            };
            list = list.child(row);
        }
        if total == 0 {
            list = list.child(choose(
                "В файле нет записей коллекции, целей, мастерства или кузницы.",
                "No collection, goals, mastery or foundry records in this file.",
            ));
        }
        let pagination = div()
            .id("import-pagination")
            .flex()
            .gap_2()
            .flex_wrap()
            .items_center()
            .when(offset > 0, |row| {
                row.child(
                    accessible_button(
                        t,
                        false,
                        "import-prev",
                        choose("Предыдущая страница", "Previous page"),
                    )
                    .child("←")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.profile.import_offset = offset.saturating_sub(50);
                        cx.notify();
                    })),
                )
            })
            .child(format!(
                "{} {} / {} · {} {}",
                choose("Страница", "Page"),
                offset / 50 + 1,
                total.div_ceil(50).max(1),
                total,
                choose("записей", "records")
            ))
            .when(offset + 50 < total, |row| {
                row.child(
                    accessible_button(
                        t,
                        false,
                        "import-next",
                        choose("Следующая страница", "Next page"),
                    )
                    .child("→")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.profile.import_offset = offset + 50;
                        cx.notify();
                    })),
                )
            });
        root.child(pagination).child(
            div()
                // A new page starts from its top rather than keeping the previous page's inner offset.
                .id(("import-rows", offset))
                .when(!self.compact, |el| {
                    el.flex_1().min_h_0().overflow_y_scroll()
                })
                .child(list),
        )
    }
}
