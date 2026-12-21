use crate::i18n::child as tr;
use crate::{Nexus, core_ui::category_name};
use gpui::{Context, Div, div, prelude::*, px, rgb};
use nexus_data_sync::{
    Command,
    profile::{ProfileCommand, ProfileEvent},
};
use nexus_database::profile::{CREDITS, ProfileChange};
use nexus_domain::{
    catalog::normalize,
    profile::{Goal, Identity, Owned, ProfileView},
};
use nexus_glass::{THEMES, button, panel};
pub struct ProfileState {
    pub view: Option<ProfileView>,
    pub generation: u64,
    pub identity_generation: u64,
    pub busy: bool,
    pub error: Option<String>,
    pub status: String,
    pub editing: Option<(Identity, Owned)>,
    pub query: String,
    pub offset: usize,
    pub only_missing: bool,
    pub import_preview: Option<Box<nexus_data_sync::profile_transfer::ImportPreview>>,
    pub import_offset: usize,
    pub exported_path: Option<std::path::PathBuf>,
}
impl Default for ProfileState {
    fn default() -> Self {
        Self {
            view: None,
            generation: 0,
            identity_generation: 0,
            busy: false,
            error: None,
            status: "Ручной локальный учёт · без синхронизации с игрой".into(),
            editing: None,
            query: String::new(),
            offset: 0,
            only_missing: true,
            import_preview: None,
            import_offset: 0,
            exported_path: None,
        }
    }
}
impl Nexus {
    pub fn profile_load(&mut self, cx: &mut Context<Self>) {
        if self.profile.busy {
            return;
        }
        self.profile.generation += 1;
        self.profile.busy = true;
        self.profile_send(
            ProfileCommand::Load {
                generation: self.profile.generation,
            },
            cx,
        );
    }
    pub(crate) fn profile_send(&mut self, command: ProfileCommand, cx: &mut Context<Self>) {
        if self.core.commands.send(Command::Profile(command)).is_err() {
            self.profile.error = Some("Сервис коллекции недоступен".into());
            self.profile.busy = false;
        }
        cx.notify();
    }
    pub fn profile_event(&mut self, event: ProfileEvent, cx: &mut Context<Self>) {
        match event {
            ProfileEvent::Prepared {
                generation,
                preview,
            } if generation == self.profile.generation => {
                self.navigate(5, cx);
                self.profile.import_preview = Some(preview);
                self.profile.import_offset = 0;
                self.profile.busy = false;
                self.profile.error = None;
            }
            ProfileEvent::Imported {
                generation,
                view,
                backup,
            } if generation == self.profile.generation => {
                self.profile.view = Some(*view);
                self.profile.import_preview = None;
                self.profile.editing = None;
                self.profile.offset = 0;
                self.profile.busy = false;
                self.profile.error = None;
                self.profile.exported_path = Some(backup.clone().into());
                self.profile.status = format!("Импорт сохранён. Предыдущий профиль: {backup}");
            }
            ProfileEvent::View { generation, view } if generation == self.profile.generation => {
                self.profile.view = Some(*view);
                if self.foundry.pending {
                    self.foundry.candidate = None;
                    self.foundry.pending = false;
                }
                self.profile.busy = false;
                self.profile.error = None;
                self.profile.status = "Сохранено локально · ручной учёт".into();
            }
            ProfileEvent::Identity {
                generation,
                identity,
            } if generation == self.profile.identity_generation => {
                let owned = self
                    .profile
                    .view
                    .as_ref()
                    .and_then(|v| {
                        v.profile
                            .inventory
                            .iter()
                            .find(|i| i.item_id == identity.id && i.rank == 0)
                    })
                    .cloned()
                    .unwrap_or_else(|| Owned {
                        item_id: identity.id.clone(),
                        build_status: "none".into(),
                        ..Default::default()
                    });
                self.edit_owned(identity, owned, cx);
            }
            ProfileEvent::Exported { generation, path }
                if generation == self.profile.generation =>
            {
                self.profile.busy = false;
                self.profile.exported_path = Some(path.clone().into());
                self.profile.status = format!("Файл сохранён: {path}");
            }
            ProfileEvent::Error {
                generation,
                message,
            } if generation == self.profile.generation => {
                self.profile.busy = false;
                self.foundry.pending = false;
                self.profile.error = Some(message);
            }
            _ => {}
        }
        cx.notify();
    }
    fn edit_owned(&mut self, id: Identity, owned: Owned, cx: &mut Context<Self>) {
        for (index, value) in [
            owned.quantity.to_string(),
            owned.rank.to_string(),
            owned.notes.clone(),
        ]
        .into_iter()
        .enumerate()
        {
            self.profile_fields[index].update(cx, |input, cx| input.set_text(value, cx));
        }
        self.profile.editing = Some((id, owned));
        cx.notify();
    }
    pub fn open_owned(&mut self, id: String, cx: &mut Context<Self>) {
        self.navigate(5, cx);
        self.profile.identity_generation += 1;
        self.profile_send(
            ProfileCommand::Identity {
                generation: self.profile.identity_generation,
                id,
            },
            cx,
        );
    }
    pub fn profile_change(&mut self, change: ProfileChange, cx: &mut Context<Self>) {
        if self.profile.busy {
            return;
        }
        let Some(view) = &self.profile.view else {
            self.profile_load(cx);
            return;
        };
        let revision = view.profile.revision;
        self.profile.generation += 1;
        self.profile.busy = true;
        self.profile.error = None;
        self.profile_send(
            ProfileCommand::Change {
                generation: self.profile.generation,
                revision,
                change: Box::new(change),
            },
            cx,
        );
    }
    pub fn add_goal(&mut self, identity: Identity, cx: &mut Context<Self>) {
        self.profile_change(ProfileChange::AddGoal { identity }, cx);
        self.navigate(6, cx);
    }
    fn save_owned(&mut self, cx: &mut Context<Self>) {
        let Some((id, draft)) = &self.profile.editing else {
            return;
        };
        let mut owned = draft.clone();
        let quantity = self.profile_fields[0].read(cx).text().parse::<u64>();
        let rank = self.profile_fields[1].read(cx).text().parse::<u32>();
        let (Ok(quantity), Ok(rank)) = (quantity, rank) else {
            self.profile.error =
                Some("Количество и ранг должны быть целыми неотрицательными числами".into());
            cx.notify();
            return;
        };
        if quantity > 1_000_000_000_000 || rank > 1000 {
            self.profile.error = Some("Количество слишком велико или ранг больше 1000".into());
            cx.notify();
            return;
        }
        owned.quantity = quantity;
        owned.rank = rank;
        owned.notes = self.profile_fields[2].read(cx).text().to_string();
        self.profile_change(
            ProfileChange::Save {
                owned,
                identity: id.clone(),
            },
            cx,
        );
    }
    fn profile_header(&self, title: &str, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let mut h = div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .child(div().text_2xl().child(tr(title.to_owned())))
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(
                                button(t, false)
                                    .id("profile-refresh")
                                    .text_xs()
                                    .child(tr(if self.profile.busy {
                                        "Обработка…"
                                    } else {
                                        "Обновить"
                                    }))
                                    .on_click(cx.listener(|this, _, _, cx| this.profile_load(cx))),
                            )
                            .child(
                                button(t, false)
                                    .id("profile-export")
                                    .text_xs()
                                    .child(tr("Резервная копия JSON"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if !this.profile.busy {
                                            this.profile.generation += 1;
                                            this.profile.busy = true;
                                            this.profile_send(
                                                ProfileCommand::Export {
                                                    generation: this.profile.generation,
                                                },
                                                cx,
                                            );
                                        }
                                    })),
                            ),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(t.muted))
                    .child(tr(self.profile.status.clone())),
            );
        h = h.child(
            div()
                .flex()
                .gap_2()
                .flex_wrap()
                .child(
                    button(t, false)
                        .id("profile-import")
                        .text_xs()
                        .child(tr("Импорт CSV / JSON…"))
                        .on_click(cx.listener(|this, _, _, cx| this.choose_import(cx))),
                )
                .child(
                    button(t, false)
                        .id("profile-csv")
                        .text_xs()
                        .child(tr("Экспорт CSV"))
                        .on_click(cx.listener(|this, _, _, cx| this.export_csv(cx))),
                )
                .when_some(self.profile.exported_path.clone(), |r, path| {
                    r.child(
                        button(t, false)
                            .id("profile-reveal")
                            .text_xs()
                            .child(tr("Показать файл →"))
                            .on_click(cx.listener(move |_, _, _, cx| cx.reveal_path(&path))),
                    )
                }),
        );
        if let Some(e) = &self.profile.error {
            h = h.child(
                div()
                    .text_sm()
                    .text_color(rgb(t.accent))
                    .child(tr(e.clone())),
            );
        }
        h
    }
    pub fn collection_view(&self, cx: &mut Context<Self>) -> Div {
        if self.profile.import_preview.is_some() {
            return self.import_view(cx);
        }
        if self.mastery.open {
            return self.mastery_view(cx);
        }
        let t = THEMES[self.theme];
        let mut root = panel(t)
            .w_full()
            .h_full()
            .min_h_0()
            .gap_3()
            .child(self.profile_header("Коллекция · ручной учёт", cx));
        root = root
            .child(
                div()
                    .flex()
                    .gap_2()
                    .flex_wrap()
                    .child(
                        button(t, true)
                            .id("collection-add")
                            .text_xs()
                            .child(tr("Добавить из энциклопедии →"))
                            .on_click(cx.listener(|this, _, _, cx| this.navigate(1, cx))),
                    )
                    .child(
                        button(t, false)
                            .id("collection-credits")
                            .text_xs()
                            .child(tr("Учесть кредиты"))
                            .on_click(
                                cx.listener(|this, _, _, cx| this.open_owned(CREDITS.into(), cx)),
                            ),
                    )
                    .child(
                        button(t, false)
                            .id("open-mastery")
                            .text_xs()
                            .child(tr("Мастерство →"))
                            .on_click(cx.listener(|this, _, _, cx| this.open_mastery(cx))),
                    ),
            )
            .child(
                div()
                    .border_1()
                    .border_color(gpui::rgba(t.border))
                    .rounded_lg()
                    .child(tr(self.profile_query.clone())),
            );
        let mut list = div().flex().flex_col().gap_2();
        if let Some(view) = &self.profile.view {
            let mastered = view
                .profile
                .inventory
                .iter()
                .filter(|i| i.mastered)
                .map(|i| &i.item_id)
                .collect::<std::collections::BTreeSet<_>>()
                .len();
            root = root.child(
                panel(t)
                    .p_3()
                    .child(div().text_lg().child(tr(format!(
                        "{} записей · {} освоенных вариантов",
                        view.profile.inventory.len(),
                        mastered
                    ))))
                    .child(div().text_sm().child(tr(format!(
                            "Активных целей: {} · выбери запись для изменения количества и статуса",
                            view.profile
                                .goals
                                .iter()
                                .filter(|g| g.active && !g.completed)
                                .count()
                        )))),
            );
            let tokens = normalize(&self.profile.query);
            let records = view
                .profile
                .inventory
                .iter()
                .filter(|i| {
                    let name = view
                        .profile
                        .identities
                        .iter()
                        .find(|n| n.id == i.item_id)
                        .map(|n| n.name.as_str())
                        .unwrap_or(&i.item_id);
                    let text = normalize(&format!("{name} {}", i.item_id));
                    tokens.split_whitespace().all(|w| text.contains(w))
                })
                .collect::<Vec<_>>();
            if records.is_empty() {
                list = list.child(tr(
                    "Пока нет записей. Открой предмет в энциклопедии и нажми «В коллекцию». ",
                ));
            }
            for (index, owned) in records
                .iter()
                .skip(self.profile.offset)
                .take(48)
                .enumerate()
            {
                let identity = view
                    .profile
                    .identities
                    .iter()
                    .find(|n| n.id == owned.item_id)
                    .cloned()
                    .unwrap_or(Identity {
                        id: owned.item_id.clone(),
                        name: owned.item_id.clone(),
                        category: String::new(),
                    });
                let label = identity.name.clone();
                let owned = (*owned).clone();
                let selected = self
                    .profile
                    .editing
                    .as_ref()
                    .is_some_and(|(_, v)| v.item_id == owned.item_id && v.rank == owned.rank);
                list = list.child(
                    button(t, selected)
                        .id(("owned", index))
                        .active(|style| style.opacity(0.72))
                        .w_full()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_3()
                        .child(tr(self.item_image(&owned.item_id, 48.)))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w_0()
                                .child(tr(label))
                                .child(div().text_xs().text_color(rgb(t.muted)).child(tr(
                                    format!(
                                        "×{} · ранг {}{}{}",
                                        owned.quantity,
                                        owned.rank,
                                        if owned.mastered {
                                            " · освоен"
                                        } else {
                                            ""
                                        },
                                        if owned.locked {
                                            " · заблокирован"
                                        } else {
                                            ""
                                        }
                                    ),
                                ))),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.edit_owned(identity.clone(), owned.clone(), cx)
                        })),
                );
            }
            list = list.child(
                div()
                    .flex()
                    .gap_2()
                    .items_center()
                    .when(self.profile.offset > 0, |r| {
                        r.child(button(t, false).id("owned-prev").child(tr("←")).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.profile.offset = this.profile.offset.saturating_sub(48);
                                cx.notify();
                            }),
                        ))
                    })
                    .child(tr(format!("{}", self.profile.offset / 48 + 1)))
                    .when(records.len() > self.profile.offset + 48, |r| {
                        r.child(button(t, false).id("owned-next").child(tr("→")).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.profile.offset += 48;
                                cx.notify();
                            }),
                        ))
                    }),
            );
        }
        let mut editor = div().flex().flex_col().gap_3();
        if let Some((identity, owned)) = &self.profile.editing {
            editor = editor
                .child(
                    div()
                        .text_lg()
                        .text_color(rgb(t.accent))
                        .child(tr(identity.name.clone())),
                )
                .child(div().text_xs().text_color(rgb(t.muted)).child(tr(format!(
                    "{} · {}",
                    category_name(&identity.category),
                    identity.id
                ))));
            for (index, label) in [
                "Количество",
                "Ранг · отдельная запись для каждого ранга",
                "Заметка",
            ]
            .into_iter()
            .enumerate()
            {
                editor = editor.child(div().text_xs().child(tr(label))).child(
                    div()
                        .border_1()
                        .border_color(gpui::rgba(t.border))
                        .rounded_lg()
                        .child(tr(self.profile_fields[index].clone())),
                );
            }
            editor = editor.child(
                div()
                    .flex()
                    .gap_2()
                    .flex_wrap()
                    .child(
                        button(t, owned.mastered)
                            .id("owned-mastered")
                            .text_xs()
                            .child(tr("Освоен"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some((_, v)) = &mut this.profile.editing {
                                    v.mastered = !v.mastered;
                                }
                                cx.notify();
                            })),
                    )
                    .child(
                        button(t, owned.locked)
                            .id("owned-lock")
                            .text_xs()
                            .child(tr("Не расходовать"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some((_, v)) = &mut this.profile.editing {
                                    v.locked = !v.locked;
                                }
                                cx.notify();
                            })),
                    )
                    .child(
                        button(t, owned.blueprint)
                            .id("owned-blueprint")
                            .text_xs()
                            .child(tr("Есть чертёж"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some((_, v)) = &mut this.profile.editing {
                                    v.blueprint = !v.blueprint;
                                }
                                cx.notify();
                            })),
                    ),
            );
            editor=editor.child(button(t,false).id("owned-build-status").text_xs().child(tr(format!("Состояние: {}",match owned.build_status.as_str() {"building"=>"изготавливается","ready"=>"готово",_=>"в наличии"}))).on_click(cx.listener(|this,_,_,cx| {if let Some((_,v))=&mut this.profile.editing {v.build_status=match v.build_status.as_str(){"none"=>"building","building"=>"ready",_=>"none"}.into();}cx.notify();})))
                .child(button(t,true).id("owned-save").child(tr(if self.profile.busy {"Сохранение…"} else {"Сохранить"})).on_click(cx.listener(|this,_,_,cx|this.save_owned(cx))))
                .child(div().text_xs().text_color(rgb(t.muted)).child(tr("Смена ранга создаёт отдельную запись; старый вариант сохраняется. Количество 0 оставляет заметку и освоение. Чертежи рецепта учитываются отдельными предметами. Ничего не списывается из игры.")));
            let identity = identity.clone();
            editor = editor.child(
                button(t, false)
                    .id("owned-goal")
                    .child(tr("Добавить цель →"))
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.add_goal(identity.clone(), cx)),
                    ),
            );
            if let Some(view) = &self.profile.view {
                editor = editor.child(div().text_sm().child(tr(format!(
                    "В целях зарезервировано по предмету: {} · свободно: {}",
                    view.plan.reserved.get(&owned.item_id).copied().unwrap_or(0),
                    view.plan.free.get(&owned.item_id).copied().unwrap_or(0)
                ))));
            }
        } else {
            editor = editor.child(tr(
                "Выбери запись слева или добавь предмет из энциклопедии.",
            ));
        }
        root.child(
            div()
                .flex()
                .flex_1()
                .min_h_0()
                .gap_4()
                .child(
                    div()
                        .id("owned-list")
                        .w(px(340.))
                        .flex_shrink_0()
                        .overflow_y_scroll()
                        .child(list),
                )
                .child(
                    div()
                        .id("owned-editor")
                        .flex_1()
                        .min_w_0()
                        .overflow_y_scroll()
                        .child(tr(editor)),
                ),
        )
    }
    pub fn planner_view(&self, cx: &mut Context<Self>) -> Div {
        if self.foundry.open {
            return self.foundry_view(cx);
        }
        let t = THEMES[self.theme];
        let mut root = panel(t)
            .w_full()
            .gap_3()
            .child(self.profile_header("Планировщик · цели и резервы", cx))
            .child(
                button(t, false)
                    .id("open-foundry")
                    .child(tr("Кузница →"))
                    .on_click(cx.listener(|this, _, _, cx| this.open_foundry(cx))),
            );
        let Some(view) = &self.profile.view else {
            return root.child(tr("Открываем локальные цели…"));
        };
        root = root.child(
            div()
                .flex()
                .gap_2()
                .flex_wrap()
                .child(
                    button(t, true)
                        .id("goal-add")
                        .text_xs()
                        .child(tr("Выбрать предмет →"))
                        .on_click(cx.listener(|this, _, _, cx| this.navigate(1, cx))),
                )
                .child(
                    button(t, view.profile.expand_resources)
                        .id("goal-resources")
                        .text_xs()
                        .child(tr("Раскрывать рецепты ресурсов"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(v) = &this.profile.view {
                                this.profile_change(
                                    ProfileChange::ExpandResources(!v.profile.expand_resources),
                                    cx,
                                );
                            }
                        })),
                )
                .child(
                    button(t, self.profile.only_missing)
                        .id("goal-missing-only")
                        .text_xs()
                        .child(tr(if self.profile.only_missing {
                            "Только недостающие"
                        } else {
                            "Все зависимости"
                        }))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.profile.only_missing = !this.profile.only_missing;
                            cx.notify();
                        })),
                ),
        );
        root=root.child(div().text_xs().text_color(rgb(t.muted)).child(tr("Цели распределяют запас сверху вниз по приоритету. Резерв — план, а не списание. Заблокированные и изготавливаемые предметы не расходуются; ранговое снаряжение учитывается как готовая цель, но не как ингредиент. Рецепты WFCD могут быть неполными.")));
        if view.plan.goals.iter().any(|g| !g.issues.is_empty()) {
            root = root.child(div().text_sm().text_color(rgb(t.accent)).child(tr(
                "Есть неполные или циклические зависимости — проверь предупреждения целей.",
            )));
        }
        let mut summary = div().flex().flex_col().gap_2().child(
            div()
                .text_lg()
                .child(tr("Общий список получения · конечные требования")),
        );
        if view.plan.missing.is_empty() {
            summary = summary.child(tr(
                "Нет недостающих конечных требований для рассчитанных целей.",
            ));
        }
        for (index, (id, qty)) in view.plan.missing.iter().enumerate() {
            let label = view.recipes.get(id).map(|r| r.name.as_str()).unwrap_or(id);
            let id = id.clone();
            let detail = id.clone();
            summary = summary.child(
                div()
                    .flex()
                    .justify_between()
                    .gap_2()
                    .items_center()
                    .child(tr(format!("{label} × {qty}")))
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(
                                button(t, false)
                                    .id(("need-own", index))
                                    .text_xs()
                                    .child(tr("Учесть запас"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.open_owned(id.clone(), cx)
                                    })),
                            )
                            .when(
                                detail != CREDITS
                                    && view.recipes.get(&detail).is_some_and(|r| r.known),
                                |r| {
                                    r.child(
                                        button(t, false)
                                            .id(("need-info", index))
                                            .text_xs()
                                            .child(tr("Источники →"))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.open_full_item(detail.clone(), cx)
                                            })),
                                    )
                                },
                            ),
                    ),
            );
        }
        let shopping_summary = panel(t).p_3().gap_2().child(tr(summary));
        if view.profile.goals.is_empty() {
            root = root.child(tr(
                "Добавь цель из карточки предмета. Запасы и прогресс будут учтены автоматически.",
            ));
        }
        let mut goals = view.profile.goals.iter().collect::<Vec<_>>();
        goals.sort_by_key(|g| (g.completed, !g.active, g.priority, g.id));
        for goal in goals {
            let name = view
                .profile
                .identities
                .iter()
                .find(|i| i.id == goal.item_id)
                .map(|i| i.name.as_str())
                .unwrap_or(&goal.item_id);
            let mut card =
                panel(t)
                    .p_3()
                    .gap_2()
                    .child(div().text_lg().text_color(rgb(t.accent)).child(tr(format!(
                        "{name} × {} · приоритет {}{}",
                        goal.quantity,
                        goal.priority,
                        if goal.completed {
                            " · завершена"
                        } else if !goal.active {
                            " · пауза"
                        } else {
                            ""
                        }
                    ))));
            let mut controls = div().flex().gap_2().flex_wrap();
            for (action, label) in [
                (0, "− количество"),
                (1, "+ количество"),
                (2, "↑ Приоритет"),
                (3, "↓ Приоритет"),
                (
                    4,
                    if goal.active {
                        "Пауза"
                    } else {
                        "Возобновить"
                    },
                ),
                (
                    5,
                    if goal.completed {
                        "Открыть снова"
                    } else {
                        "Отметить выполненной"
                    },
                ),
            ] {
                let g: Goal = goal.clone();
                controls = controls.child(
                    button(t, false)
                        .id(gpui::SharedString::from(format!(
                            "goal-{}-{action}",
                            goal.id
                        )))
                        .text_xs()
                        .child(tr(label))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let mut g = g.clone();
                            match action {
                                0 => g.quantity = g.quantity.saturating_sub(1).max(1),
                                1 => g.quantity = (g.quantity + 1).min(1_000_000),
                                2 => g.priority = g.priority.saturating_sub(1),
                                3 => g.priority = g.priority.saturating_add(1),
                                4 => g.active = !g.active,
                                _ => g.completed = !g.completed,
                            };
                            this.profile_change(ProfileChange::UpdateGoal(g.clone()), cx);
                        })),
                );
            }
            if let Some(recipe) = view
                .recipes
                .get(&goal.item_id)
                .filter(|r| !r.ingredients.is_empty())
            {
                let id = goal.item_id.clone();
                let name = name.to_owned();
                let seconds = recipe.seconds;
                controls = controls.child(
                    button(t, false)
                        .id(gpui::SharedString::from(format!(
                            "goal-foundry-{}",
                            goal.id
                        )))
                        .text_xs()
                        .child(tr("В кузницу →"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.prepare_foundry(id.clone(), name.clone(), seconds, cx)
                        })),
                );
            }
            card = card.child(controls);
            if let Some(plan) = view.plan.goals.iter().find(|p| p.goal.id == goal.id) {
                let leaves = plan.needs.iter().filter(|n| n.leaf).collect::<Vec<_>>();
                let ready = leaves.iter().filter(|n| n.missing == 0).count();
                card=card.child(div().text_sm().child(tr(format!("Обеспечено конечных требований: {ready}/{} · известное время изготовления по рецептам: {:.1} ч (без параллелизма)",leaves.len(),plan.craft_seconds as f64/3600.))));
                let progress = if leaves.is_empty() {
                    0.
                } else {
                    ready as f32 / leaves.len() as f32
                };
                card = card.child(
                    div()
                        .w_full()
                        .h(px(5.))
                        .rounded_md()
                        .bg(gpui::rgba(t.border))
                        .child(div().w(gpui::relative(progress)).h_full().bg(rgb(t.accent))),
                );
                if let Some(next) = leaves.iter().find(|n| n.missing > 0) {
                    let id = next.id.clone();
                    let label = view
                        .recipes
                        .get(&id)
                        .map(|r| r.name.as_str())
                        .unwrap_or(&id);
                    card = card.child(
                        button(t, true)
                            .id(gpui::SharedString::from(format!("goal-next-{}", goal.id)))
                            .text_xs()
                            .child(tr(format!(
                                "Следующий шаг: {label} × {} · где добыть →",
                                next.missing
                            )))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_full_item(id.clone(), cx);
                                this.core.detail_tab = 1;
                            })),
                    );
                }
                for issue in &plan.issues {
                    card = card.child(
                        div()
                            .text_xs()
                            .text_color(rgb(t.accent))
                            .child(tr(issue.clone())),
                    );
                }
                for need in plan
                    .needs
                    .iter()
                    .filter(|n| !self.profile.only_missing || n.missing > 0)
                    .take(500)
                {
                    let name = view
                        .recipes
                        .get(&need.id)
                        .map(|r| r.name.as_str())
                        .unwrap_or(&need.id);
                    card=card.child(div().pl(px((need.depth.min(12)*12) as f32)).text_xs().child(tr(format!("{} {name}: нужно {}, из запаса {}, из плановых партий {}, не хватает {}{}",if need.leaf {"•"} else {"↳"},need.requested,need.reserved,need.projected,need.missing,if need.reused {" · чертёж используется повторно"} else {""}))));
                }
                if plan.needs.len() > 500 {
                    card = card.child(div().text_xs().child(tr(
                        "Показаны первые 500 зависимостей; общий список рассчитан по всему дереву.",
                    )));
                }
            }
            root = root.child(card);
        }
        root.child(tr(shopping_summary))
    }
}
