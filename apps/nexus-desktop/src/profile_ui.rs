use crate::design_ui::{button, panel};
use crate::i18n::{child as tr, choose};
use crate::{Nexus, core_ui::category_name};
use gpui::{Context, Div, div, prelude::*, px, rgb, rgba};
use nexus_data_sync::{
    Command,
    profile::{ProfileCommand, ProfileEvent},
};
use nexus_database::profile::{CREDITS, ProfileChange};
use nexus_domain::{
    catalog::normalize,
    profile::{Goal, Identity, Owned, ProfileView},
};
use nexus_glass::THEMES;
const GOALS_PAGE_SIZE: usize = 12;
fn inventory_page_offset(count: usize, position: usize) -> usize {
    position.min(count.saturating_sub(1)) / 48 * 48
}
fn rank_collision(inventory: &[Owned], item_id: &str, old_rank: u32, new_rank: u32) -> bool {
    old_rank != new_rank
        && inventory
            .iter()
            .any(|row| row.item_id == item_id && row.rank == new_rank)
}
fn goal_page_offset(count: usize, position: usize) -> usize {
    position.min(count.saturating_sub(1)) / GOALS_PAGE_SIZE * GOALS_PAGE_SIZE
}
pub struct ProfileState {
    pub view: Option<ProfileView>,
    pub generation: u64,
    pub identity_generation: u64,
    pub busy: bool,
    pub error: Option<String>,
    pub status: String,
    pub editing: Option<(Identity, Owned)>,
    pub(crate) compact_editor_visible: bool,
    pub(crate) compact_list_scroll: gpui::Point<gpui::Pixels>,
    pub(crate) mastery_summary_open: bool,
    remove_confirmation: Option<(String, u32, i64)>,
    removing: Option<(String, u32)>,
    pending_saved_rank: Option<(String, u32, u32)>,
    pub query: String,
    pub offset: usize,
    pub only_missing: bool,
    pub tools_open: bool,
    pub collection_tab: usize,
    pub planner_goal: Option<i64>,
    pub(crate) planner_actions_open: Option<i64>,
    pub(crate) goal_remove_confirmation: Option<(i64, String, i64)>,
    pub(crate) planner_goal_offset: usize,
    pub(crate) planner_chain_open: Option<i64>,
    pub(crate) planner_chain_offset: usize,
    pub planner_offset: usize,
    pub planner_quote_generation: u64,
    pub planner_quotes:
        std::collections::BTreeMap<String, nexus_domain::planner_market::PlannerQuote>,
    pub planner_quote_context: Option<(usize, bool)>,
    pub planner_quote_pending: bool,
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
            compact_editor_visible: false,
            compact_list_scroll: gpui::point(px(0.), px(0.)),
            mastery_summary_open: false,
            remove_confirmation: None,
            removing: None,
            pending_saved_rank: None,
            query: String::new(),
            offset: 0,
            only_missing: false,
            tools_open: false,
            collection_tab: 0,
            planner_goal: None,
            planner_actions_open: None,
            goal_remove_confirmation: None,
            planner_goal_offset: 0,
            planner_chain_open: None,
            planner_chain_offset: 0,
            planner_offset: 0,
            planner_quote_generation: 0,
            planner_quotes: Default::default(),
            planner_quote_context: None,
            planner_quote_pending: false,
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
        self.profile.remove_confirmation = None;
        self.profile.goal_remove_confirmation = None;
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
            self.profile.removing = None;
            self.profile.pending_saved_rank = None;
        }
        cx.notify();
    }
    pub fn profile_event(&mut self, event: ProfileEvent, cx: &mut Context<Self>) {
        match event {
            ProfileEvent::FoundryMatches {
                generation,
                matches,
            } => {
                self.foundry.ocr.set_matches(generation, matches);
            }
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
                self.profile.pending_saved_rank = None;
                self.profile.remove_confirmation = None;
                self.profile.removing = None;
                self.profile.offset = 0;
                self.profile.busy = false;
                self.profile.error = None;
                self.profile.exported_path = Some(backup.clone().into());
                self.profile.status = format!("Импорт сохранён. Предыдущий профиль: {backup}");
            }
            ProfileEvent::View { generation, view } if generation == self.profile.generation => {
                self.profile.view = Some(*view);
                self.profile.goal_remove_confirmation = None;
                if self.profile.planner_goal.is_some_and(|id| {
                    id > 0
                        && self
                            .profile
                            .view
                            .as_ref()
                            .is_some_and(|v| !v.profile.goals.iter().any(|g| g.id == id))
                }) {
                    self.profile.planner_goal = None;
                    self.profile.planner_goal_offset = 0;
                    self.profile.planner_actions_open = None;
                    self.profile.planner_chain_open = None;
                    self.profile.planner_chain_offset = 0;
                    self.profile.planner_quote_generation += 1;
                    self.profile.planner_quote_pending = false;
                    self.profile.planner_quotes.clear();
                    self.profile.planner_quote_context = None;
                }
                if let Some((id, old_rank, new_rank)) = self.profile.pending_saved_rank.take()
                    && let Some((_, draft)) = self.profile.editing.as_mut()
                    && draft.item_id == id
                    && draft.rank == old_rank
                {
                    draft.rank = new_rank;
                }
                if self.foundry.pending {
                    self.foundry.candidate = None;
                    self.foundry.pending = false;
                    self.foundry.ocr.import_saved();
                }
                self.profile.busy = false;
                self.profile.error = None;
                if let Some((id, rank)) = self.profile.removing.take() {
                    if self
                        .profile
                        .editing
                        .as_ref()
                        .is_some_and(|(_, item)| item.item_id == id && item.rank == rank)
                    {
                        self.profile.editing = None;
                    }
                    self.profile.compact_editor_visible = false;
                    self.profile.status = crate::i18n::choose(
                        "Запись удалена из коллекции",
                        "Collection record removed",
                    )
                    .into();
                } else {
                    self.profile.status = "Сохранено локально · ручной учёт".into();
                }
                self.profile.remove_confirmation = None;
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
                self.profile.removing = None;
                self.profile.pending_saved_rank = None;
                self.profile.remove_confirmation = None;
                self.profile.goal_remove_confirmation = None;
                self.foundry.pending = false;
                self.foundry.ocr.import_failed();
                self.profile.error = Some(message);
            }
            _ => {}
        }
        cx.notify();
    }
    fn edit_owned(&mut self, id: Identity, owned: Owned, cx: &mut Context<Self>) {
        self.profile.remove_confirmation = None;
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
        if self.compact && self.section == 5 && !self.profile.compact_editor_visible {
            self.profile.compact_list_scroll = self.section_scroll[5].offset();
        }
        self.profile.compact_editor_visible = true;
        if self.compact && self.section == 5 {
            self.section_scroll[5].set_offset(gpui::point(px(0.), px(0.)));
        }
        cx.notify();
    }
    pub fn open_owned(&mut self, id: String, cx: &mut Context<Self>) {
        self.navigate(5, cx);
        self.profile.remove_confirmation = None;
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
        self.profile.remove_confirmation = None;
        self.profile.goal_remove_confirmation = None;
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
    fn request_remove_owned(&mut self, cx: &mut Context<Self>) {
        if self.profile.busy {
            return;
        }
        if let (Some((_, owned)), Some(view)) = (&self.profile.editing, &self.profile.view)
            && view
                .profile
                .inventory
                .iter()
                .any(|entry| entry.item_id == owned.item_id && entry.rank == owned.rank)
        {
            self.profile.remove_confirmation =
                Some((owned.item_id.clone(), owned.rank, view.profile.revision));
            cx.notify();
        }
    }
    fn confirm_remove_owned(&mut self, cx: &mut Context<Self>) {
        if self.profile.busy {
            return;
        }
        let Some((item_id, rank, revision)) = self.profile.remove_confirmation.take() else {
            return;
        };
        let valid = self.profile.view.as_ref().is_some_and(|v| {
            v.profile.revision == revision
                && v.profile
                    .inventory
                    .iter()
                    .any(|entry| entry.item_id == item_id && entry.rank == rank)
        }) && self
            .profile
            .editing
            .as_ref()
            .is_some_and(|(_, entry)| entry.item_id == item_id && entry.rank == rank);
        if !valid {
            self.profile.error = Some(
                crate::i18n::choose(
                    "Запись изменилась. Выберите её заново.",
                    "The record changed. Select it again.",
                )
                .into(),
            );
            cx.notify();
            return;
        }
        self.profile.removing = Some((item_id.clone(), rank));
        self.profile_change(ProfileChange::RemoveOwned { item_id, rank }, cx);
    }
    fn save_owned(&mut self, cx: &mut Context<Self>) {
        if self.profile.busy {
            return;
        }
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
        if let Some(view) = &self.profile.view
            && rank_collision(&view.profile.inventory, &draft.item_id, draft.rank, rank)
        {
            self.profile.error = Some(choose("Запись этого ранга уже есть. Открой её из списка, чтобы не перезаписать случайно.", "A record for this rank already exists. Open it from the list to avoid overwriting it.").into());
            cx.notify();
            return;
        }
        self.profile.pending_saved_rank = Some((draft.item_id.clone(), draft.rank, rank));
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
        let mut h = div().flex().flex_col().gap_2().child(
            div()
                .flex()
                .flex_wrap()
                .gap_3()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_2xl()
                        .line_height(px(32.))
                        .child(tr(title.to_owned())),
                )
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
                            button(t, self.profile.tools_open)
                                .id("profile-tools")
                                .text_xs()
                                .child(tr("Управление данными"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.profile.tools_open = !this.profile.tools_open;
                                    cx.notify();
                                })),
                        ),
                ),
        );
        h = h.child(
            div()
                .text_xs()
                .text_color(rgb(t.muted))
                .child(tr(self.profile.status.clone())),
        );
        if self.profile.tools_open {
            h = h.child(
                panel(t).p_2().gap_2().child(div().text_xs().text_color(rgb(t.muted)).child(choose("CSV: только коллекция. JSON: коллекция, цели, мастерство и кузница. Своих билдов, настроек приложения и сохранённых маршрутов в файле нет. Импорт объединяет записи, а не заменяет весь профиль.", "CSV: inventory only. JSON: inventory, goals, mastery and foundry. Local builds, app settings and saved routes are not included. Import merges records rather than replacing the entire profile."))).child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_2()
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
                        .child(
                            button(t, false)
                                .id("profile-export")
                                .text_xs()
                                .child(choose("Копия профиля JSON", "Profile backup JSON"))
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
                        )
                        .when_some(self.profile.exported_path.clone(), |r, path| {
                            r.child(
                                button(t, false)
                                    .id("profile-reveal")
                                    .text_xs()
                                    .child(tr("Показать файл →"))
                                    .on_click(
                                        cx.listener(move |_, _, _, cx| cx.reveal_path(&path)),
                                    ),
                            )
                        }),
                ),
            );
        }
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
        let editing_compact =
            self.compact && self.profile.compact_editor_visible && self.profile.editing.is_some();
        let mut root = crate::design_ui::page(t)
            .w_full()
            .when(!self.compact, |el| el.h_full().min_h_0())
            .gap_2()
            .child(self.profile_header("Коллекция", cx))
            .when(
                !editing_compact && (!self.compact || self.profile.mastery_summary_open),
                |el| el.child(self.collection_mastery_summary(cx)),
            )
            .when(!editing_compact && self.compact, |el| {
                el.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_1()
                        .items_center()
                        .child(
                            button(t, false)
                                .id("collection-mastery-toggle")
                                .text_xs()
                                .child(if self.profile.mastery_summary_open {
                                    choose("Свернуть мастерство ↑", "Hide mastery ↑")
                                } else {
                                    choose("Сводка мастерства ↓", "Mastery summary ↓")
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.profile.mastery_summary_open =
                                        !this.profile.mastery_summary_open;
                                    cx.notify();
                                })),
                        )
                        .child(
                            button(t, false)
                                .id("collection-mastery-compact-open")
                                .text_xs()
                                .child(choose("Мастерство →", "Mastery →"))
                                .on_click(cx.listener(|this, _, _, cx| this.open_mastery(cx))),
                        ),
                )
            });
        let toolbar = div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .gap_2()
                    .flex_wrap()
                    .child(
                        crate::design_ui::primary(t)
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
                    ),
            )
            .child(
                div()
                    .border_1()
                    .border_color(gpui::rgba(t.border))
                    .rounded_lg()
                    .child(tr(self.profile_query.clone())),
            );
        let mut list = div().flex().flex_col().gap_1();
        if !editing_compact && let Some(view) = &self.profile.view {
            root = root.child(
                div()
                    .flex()
                    .gap_3()
                    .flex_wrap()
                    .text_xs()
                    .text_color(rgb(t.muted))
                    .child(tr(format!(
                        "{}: {}",
                        crate::i18n::choose("Записей в коллекции", "Inventory records"),
                        view.profile.inventory.len()
                    )))
                    .child(format!(
                        "{}: {}",
                        choose("Записей в наличии", "Owned records"),
                        view.profile
                            .inventory
                            .iter()
                            .filter(|i| i.quantity > 0)
                            .count()
                    ))
                    .child(tr(format!(
                        "Не хватает для целей: {}",
                        view.plan.missing.len()
                    )))
                    .child(tr(format!(
                        "{}: {}",
                        crate::i18n::choose("Активных целей", "Active goals"),
                        view.profile
                            .goals
                            .iter()
                            .filter(|g| g.active && !g.completed)
                            .count()
                    ))),
            );
            let tokens = normalize(&self.profile.query);
            let records = view
                .profile
                .inventory
                .iter()
                .filter(|i| {
                    self.profile.collection_tab != 2
                        || view.plan.reserved.get(&i.item_id).copied().unwrap_or(0) > 0
                })
                .filter(|i| {
                    let name = view
                        .profile
                        .identities
                        .iter()
                        .find(|n| n.id == i.item_id)
                        .map(|n| n.name.as_str())
                        .unwrap_or(&i.item_id);
                    let localized = crate::i18n::item_label(&i.item_id, name);
                    let text = normalize(&format!("{localized} {name} {}", i.item_id));
                    tokens.split_whitespace().all(|w| text.contains(w))
                })
                .collect::<Vec<_>>();
            if self.profile.collection_tab == 1 {
                list = self.collection_missing_list(cx);
            } else {
                if records.is_empty() {
                    list = list.child(tr(if self.profile.query.is_empty() {
                        "Здесь пока нет записей. Добавь предмет из библиотеки."
                    } else {
                        "По этому запросу ничего не найдено"
                    }));
                }
                let offset = inventory_page_offset(records.len(), self.profile.offset);
                for owned in records.iter().skip(offset).take(48) {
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
                    let label = crate::i18n::item_label(&identity.id, &identity.name);
                    let owned = (*owned).clone();
                    let previous_quantity = owned.quantity;
                    let mut incremented = owned.clone();
                    incremented.quantity = incremented
                        .quantity
                        .saturating_add(1)
                        .min(1_000_000_000_000);
                    let increment_identity = identity.clone();
                    let selected =
                        self.profile.editing.as_ref().is_some_and(|(_, v)| {
                            v.item_id == owned.item_id && v.rank == owned.rank
                        });
                    let key = format!("{}-{}", owned.item_id, owned.rank);
                    let quantity_label = if owned.quantity == 0 {
                        choose("Нет в наличии · запись учёта", "Not owned · tracked record")
                            .to_owned()
                    } else {
                        format!("{} ×{}", choose("В наличии", "Owned"), owned.quantity)
                    };
                    let reserved = view.plan.reserved.get(&owned.item_id).copied().unwrap_or(0);
                    let free = view.plan.free.get(&owned.item_id).copied().unwrap_or(0);
                    list = list.child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                button(t, selected)
                                    .id(gpui::SharedString::from(format!("owned-{key}")))
                                    .py_1()
                                    .px_2()
                                    .flex_1()
                                    .min_w_0()
                                    .active(|style| style.opacity(0.72))
                                    .w_full()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap_3()
                                    .child(tr(self.item_image(&owned.item_id, 36.)))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .flex_1()
                                            .min_w_0()
                                            .child(div().line_clamp(2).child(label))
                                            .child(div().text_xs().text_color(rgb(t.muted)).child(
                                                format!(
                                                    "{quantity_label} · {} {}{}{}",
                                                    choose("ранг", "rank"),
                                                    owned.rank,
                                                    if owned.mastered {
                                                        choose(" · освоен", " · mastered")
                                                    } else {
                                                        ""
                                                    },
                                                    if owned.locked {
                                                        choose(" · заблокирован", " · locked")
                                                    } else {
                                                        ""
                                                    }
                                                ),
                                            ))
                                            .when(self.compact && reserved > 0, |el| {
                                                el.child(
                                                    div().text_xs().text_color(rgb(t.muted)).child(
                                                        format!(
                                                            "{} {reserved} · {} {free}",
                                                            choose("Резерв", "Reserved"),
                                                            choose("свободно", "free")
                                                        ),
                                                    ),
                                                )
                                            }),
                                    )
                                    .when(!self.compact, |el| {
                                        el.child(
                                            div()
                                                .flex_shrink_0()
                                                .text_xs()
                                                .text_color(rgb(t.muted))
                                                .child(format!(
                                                    "{} {reserved} · {} {free}",
                                                    choose("Резерв", "Reserved"),
                                                    choose("свободно", "free")
                                                )),
                                        )
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.edit_owned(identity.clone(), owned.clone(), cx)
                                    })),
                            )
                            .child(
                                button(t, false)
                                    .id(gpui::SharedString::from(format!("owned-quick-add-{key}")))
                                    .when(self.profile.busy, |el| el.opacity(0.55))
                                    .w(px(36.))
                                    .px_0()
                                    .flex()
                                    .justify_center()
                                    .child("+1")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if this.profile.busy {
                                            return;
                                        }
                                        // Only update a matching editor; leave a different unsaved draft intact.
                                        if this.profile.editing.as_ref().is_some_and(|(_, item)| {
                                            item.item_id == incremented.item_id
                                                && item.rank == incremented.rank
                                        }) {
                                            if this.profile_fields[0].read(cx).text()
                                                == previous_quantity.to_string()
                                            {
                                                this.profile_fields[0].update(cx, |input, cx| {
                                                    input.set_text(
                                                        incremented.quantity.to_string(),
                                                        cx,
                                                    )
                                                });
                                            }
                                            if let Some((_, owned)) = this.profile.editing.as_mut()
                                            {
                                                owned.quantity = incremented.quantity;
                                            }
                                        }
                                        this.profile_change(
                                            ProfileChange::Save {
                                                owned: incremented.clone(),
                                                identity: increment_identity.clone(),
                                            },
                                            cx,
                                        );
                                    })),
                            ),
                    );
                }
                list = list.child(
                    div()
                        .flex()
                        .gap_2()
                        .items_center()
                        .when(offset > 0, |r| {
                            r.child(button(t, false).id("owned-prev").child(tr("←")).on_click(
                                cx.listener(move |this, _, _, cx| {
                                    this.profile.offset = offset.saturating_sub(48);
                                    cx.notify();
                                }),
                            ))
                        })
                        .child(format!(
                            "{} / {}",
                            offset / 48 + 1,
                            records.len().div_ceil(48).max(1)
                        ))
                        .when(records.len() > offset + 48, |r| {
                            r.child(button(t, false).id("owned-next").child(tr("→")).on_click(
                                cx.listener(move |this, _, _, cx| {
                                    this.profile.offset = offset + 48;
                                    cx.notify();
                                }),
                            ))
                        }),
                );
            }
        }
        let mut editor = div().flex().flex_col().gap_2();
        if let Some((identity, owned)) = &self.profile.editing {
            editor =
                editor.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(self.item_image(&identity.id, 48.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div().text_lg().line_height(px(24.)).line_clamp(2).child(
                                        crate::i18n::item_label(&identity.id, &identity.name),
                                    ),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(t.muted))
                                        .child(tr(category_name(&identity.category).to_owned())),
                                ),
                        ),
                );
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
                .child(crate::design_ui::primary(t).id("owned-save").child(tr(if self.profile.busy {"Сохранение…"} else {"Сохранить"})).on_click(cx.listener(|this,_,_,cx|this.save_owned(cx))))
                .child(div().text_xs().text_color(rgb(t.muted)).child(tr("Смена ранга создаёт отдельную запись; старый вариант сохраняется. Количество 0 оставляет заметку и освоение. Чертежи рецепта учитываются отдельными предметами. Ничего не списывается из игры.")));
            // The delete action is only shown for a saved inventory row, never for
            // a new unsaved draft opened from the encyclopedia.
            if let Some(saved) = self.profile.view.as_ref().and_then(|v| {
                v.profile
                    .inventory
                    .iter()
                    .find(|row| row.item_id == owned.item_id && row.rank == owned.rank)
            }) {
                let confirming = self
                    .profile
                    .remove_confirmation
                    .as_ref()
                    .is_some_and(|(id, rank, _)| id == &saved.item_id && *rank == saved.rank);
                let danger = if self.theme == 1 { 0x9b3434 } else { 0xf0a09b };
                if confirming {
                    editor = editor.child(panel(t).p_3().gap_2()
                        .child(div().text_sm().text_color(rgb(danger)).child(crate::i18n::choose("Удалить запись?", "Remove record?")))
                        .child(div().text_sm().child(tr(identity.name.clone())))
                        .child(div().text_xs().text_color(rgb(t.muted)).child(format!("{} {} · ×{}", crate::i18n::choose("Ранг", "Rank"), saved.rank, saved.quantity)))
                        .child(div().text_xs().text_color(rgb(t.muted)).child(crate::i18n::choose("Удаляется вся запись этого ранга: количество, заметка и отметки. Каталог, другие ранги, цели и история мастерства сохраняются. Резервы пересчитаются; при необходимости исправь XP отдельно в Мастерстве.", "The entire record for this rank will be removed, including quantity, note and flags. The catalog, other ranks, goals and mastery history stay intact. Reservations are recalculated; adjust XP separately in Mastery if needed.")))
                        .child(div().flex().gap_2().flex_wrap()
                            .child(button(t,false).id("owned-confirm-remove").text_xs().text_color(rgb(danger)).child(crate::i18n::choose("Да, удалить", "Yes, remove"))
                                .on_click(cx.listener(|this,_,_,cx|this.confirm_remove_owned(cx))))
                            .child(button(t,false).id("owned-cancel-remove").text_xs().child(crate::i18n::choose("Отмена", "Cancel"))
                                .on_click(cx.listener(|this,_,_,cx|{this.profile.remove_confirmation=None;cx.notify();})))));
                } else if !self.profile.busy {
                    editor = editor.child(
                        button(t, false)
                            .id("owned-remove")
                            .text_xs()
                            .text_color(rgb(danger))
                            .child(crate::i18n::choose(
                                "Удалить запись из коллекции",
                                "Remove collection record",
                            ))
                            .on_click(cx.listener(|this, _, _, cx| this.request_remove_owned(cx))),
                    );
                }
            }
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
            if let Some(view) = &self.profile.view {
                editor =
                    editor.child(div().text_sm().text_color(rgb(t.accent)).child(tr(format!(
                        "Не хватает для целей: {}",
                        view.plan.missing.get(&owned.item_id).copied().unwrap_or(0)
                    ))));
            }
            let item_id = owned.item_id.clone();
            editor = editor.child(
                button(t, false)
                    .id("owned-full-info")
                    .child(tr("О предмете и источниках →"))
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.open_full_item(item_id.clone(), cx)),
                    ),
            );
        } else {
            editor = editor
                .child(crate::design_ui::heading(
                    t,
                    "Запас и использование",
                    "Выбери запись слева или добавь предмет из энциклопедии, чтобы изменить количество, ранг или заметку",
                ));
        }
        let tabs = div()
            .flex()
            .flex_wrap()
            .gap_1()
            .border_b_1()
            .border_color(gpui::rgba(t.border))
            .children(
                ["Запасы", "Не хватает для целей", "Зарезервировано"]
                    .into_iter()
                    .enumerate()
                    .map(|(index, label)| {
                        crate::design_ui::tab(t, self.profile.collection_tab == index)
                            .id(("collection-tab", index))
                            .text_xs()
                            .child(tr(label))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.profile.collection_tab = index;
                                this.profile.offset = 0;
                                cx.notify();
                            }))
                    }),
            );
        if editing_compact {
            return root
                .child(
                    button(t, false)
                        .id("collection-back-list")
                        .self_start()
                        .child(choose("← К списку", "← Back to list"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.profile.compact_editor_visible = false;
                            this.profile.remove_confirmation = None;
                            this.section_scroll[5].set_offset(this.profile.compact_list_scroll);
                            cx.notify();
                        })),
                )
                .child(panel(t).p_3().child(editor));
        }
        root.child(
            div()
                .flex()
                .gap_3()
                .when(!self.compact, |el| el.flex_1().min_h_0())
                .when(self.compact, |el| el.flex_col())
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .flex_1()
                        .min_w_0()
                        .min_h_0()
                        .child(toolbar)
                        .when(self.compact && self.profile.editing.is_some(), |el| {
                            el.child(
                                button(t, false)
                                    .id("collection-resume-editor")
                                    .text_xs()
                                    .child(choose(
                                        "Открыть текущую запись →",
                                        "Open current record →",
                                    ))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.profile.compact_list_scroll =
                                            this.section_scroll[5].offset();
                                        this.profile.compact_editor_visible = true;
                                        this.section_scroll[5]
                                            .set_offset(gpui::point(px(0.), px(0.)));
                                        cx.notify();
                                    })),
                            )
                        })
                        .child(tabs)
                        .child(
                            div()
                                .id("owned-list")
                                .flex_1()
                                .min_h_0()
                                .when(!self.compact, |el| el.overflow_y_scroll())
                                .child(list),
                        ),
                )
                .when(!self.compact, |container| {
                    container.child(
                        panel(t)
                            .w(px(300.))
                            .flex_shrink_0()
                            .h_full()
                            .min_h_0()
                            .child(
                                div()
                                    .id("owned-editor")
                                    .when(!self.compact, |el| {
                                        el.flex_1().min_h_0().overflow_y_scroll()
                                    })
                                    .child(editor),
                            ),
                    )
                }),
        )
    }
    fn collection_missing_list(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let mut list = div().flex().flex_col().gap_2();
        let Some(view) = &self.profile.view else {
            return list.child(tr("Открываем локальные цели…"));
        };
        let query = normalize(&self.profile.query);
        let entries = view
            .plan
            .missing
            .iter()
            .filter(|(id, _)| {
                let name = view.recipes.get(*id).map(|r| r.name.as_str()).unwrap_or(id);
                let localized = crate::planner_ui::planner_item_label(view, id);
                let text = normalize(&format!("{localized} {name} {id}"));
                query.split_whitespace().all(|w| text.contains(w))
            })
            .collect::<Vec<_>>();
        if entries.is_empty() {
            list = list.child(tr(if query.is_empty() {
                "Нет недостающих требований для рассчитанных целей"
            } else {
                "По этому запросу ничего не найдено"
            }));
        }
        let offset = inventory_page_offset(entries.len(), self.profile.offset);
        for (id, qty) in entries.iter().skip(offset).take(48) {
            let label = crate::planner_ui::planner_item_label(view, id);
            let id = (*id).clone();
            list = list.child(
                button(t, false)
                    .id(gpui::SharedString::from(format!("collection-need-{id}")))
                    .flex()
                    .items_center()
                    .gap_3()
                    .min_w_0()
                    .child(self.item_image(&id, if self.compact { 32. } else { 40. }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().line_clamp(2).child(tr(label.to_owned())))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(t.accent))
                                    .child(tr(format!("Не хватает: {qty}"))),
                            ),
                    )
                    .child(div().text_xs().child(tr("Учесть →")))
                    .on_click(cx.listener(move |this, _, _, cx| this.open_owned(id.clone(), cx))),
            );
        }
        list.child(
            div()
                .flex()
                .gap_2()
                .items_center()
                .when(offset > 0, |el| {
                    el.child(
                        button(t, false)
                            .id("need-prev")
                            .child("←")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.profile.offset = offset.saturating_sub(48);
                                cx.notify();
                            })),
                    )
                })
                .child(format!(
                    "{} / {}",
                    offset / 48 + 1,
                    entries.len().div_ceil(48).max(1)
                ))
                .when(entries.len() > offset + 48, |el| {
                    el.child(
                        button(t, false)
                            .id("need-next")
                            .child("→")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.profile.offset = offset + 48;
                                cx.notify();
                            })),
                    )
                }),
        )
    }
    pub(crate) fn open_planner_goal(&mut self, id: i64, cx: &mut Context<Self>) {
        if self.section == 6
            && !self.core.full_page
            && !self.comparison.open
            && self.profile.planner_goal != Some(id)
        {
            self.remember_navigation();
        }
        self.navigate(6, cx);
        self.profile.planner_goal = Some(id);
        self.profile.planner_actions_open = None;
        self.profile.planner_chain_open = None;
        self.profile.planner_chain_offset = 0;
        if let Some(view) = &self.profile.view {
            let mut goals = view.profile.goals.iter().collect::<Vec<_>>();
            goals.sort_by_key(|g| (g.completed, !g.active, g.priority, g.id));
            self.profile.planner_goal_offset = goal_page_offset(
                goals.len(),
                goals.iter().position(|g| g.id == id).unwrap_or_default(),
            );
        }
        self.section_scroll[6].set_offset(gpui::point(px(0.), px(0.)));
        cx.notify();
    }
    pub fn planner_view(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let mut root = crate::design_ui::page(t)
            .w_full()
            .gap_2()
            .child(self.profile_header("Планировщик", cx));
        let Some(view) = &self.profile.view else {
            return root.child(tr("Открываем локальные цели…"));
        };
        root = root.child(
            div()
                .flex()
                .gap_2()
                .flex_wrap()
                .child(
                    crate::design_ui::primary(t)
                        .id("goal-add")
                        .text_xs()
                        .child(tr("Добавить цель →"))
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
                        .child(crate::i18n::choose("Только недостающие", "Missing only"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.profile.only_missing = !this.profile.only_missing;
                            this.profile.planner_chain_offset = 0;
                            cx.notify();
                        })),
                ),
        );
        root = root.child(div().text_xs().text_color(rgb(t.muted)).child(crate::i18n::choose(
            "Запасы распределяются по приоритету. Резерв — расчёт, не списание. Заблокированные и изготавливаемые предметы не расходуются. Рецепты WFCD могут быть неполными.",
            "Inventory is allocated by priority. A reservation is a plan, not consumption. Locked and crafting items are excluded. WFCD recipes may be incomplete.",
        )));
        if view.plan.goals.iter().any(|g| !g.issues.is_empty()) {
            root = root.child(div().text_sm().text_color(rgb(t.accent)).child(tr(
                "Есть неполные или циклические зависимости — проверь предупреждения целей.",
            )));
        }
        root = root.child(self.farm_panel(view, cx));
        let shopping_summary = self.planner_shopping_view(view, cx);
        let mut goals_list = div().flex().flex_col().gap_3();
        if view.profile.goals.is_empty() {
            root = root.child(tr(
                "Добавь цель из карточки предмета. Запасы и прогресс будут учтены автоматически.",
            ));
        }
        let mut goals = view.profile.goals.iter().collect::<Vec<_>>();
        goals.sort_by_key(|g| (g.completed, !g.active, g.priority, g.id));
        let selected_goal = self
            .profile
            .planner_goal
            .or_else(|| goals.first().map(|g| g.id));
        let page_offset = goal_page_offset(goals.len(), self.profile.planner_goal_offset);
        let goal_count = goals.len();
        for goal in goals.into_iter().skip(page_offset).take(GOALS_PAGE_SIZE) {
            let expanded = selected_goal == Some(goal.id);
            let name = view
                .profile
                .identities
                .iter()
                .find(|i| i.id == goal.item_id)
                .map(|i| i.name.as_str())
                .unwrap_or(&goal.item_id);
            let goal_id = goal.id;
            let mut card = panel(t).p_3().gap_2().min_w_0().child(
                button(t, expanded)
                    .id(gpui::SharedString::from(format!("goal-select-{goal_id}")))
                    .w_full()
                    .flex()
                    .items_center()
                    .gap_3()
                    .min_w_0()
                    .child(self.item_image(&goal.item_id, 40.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_lg()
                                    .line_height(px(24.))
                                    .line_clamp(2)
                                    .child(crate::i18n::item_label(&goal.item_id, name)),
                            )
                            .child(div().text_xs().text_color(rgb(t.muted)).child(tr(format!(
                                "Количество {} · приоритет {} · {}",
                                goal.quantity,
                                goal.priority,
                                if goal.completed {
                                    "Завершена"
                                } else if !goal.active {
                                    "На паузе"
                                } else {
                                    "Активна"
                                }
                            )))),
                    )
                    .child(if expanded { "↑" } else { "↓" })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.profile.planner_goal = if expanded { Some(-1) } else { Some(goal_id) };
                        this.profile.planner_actions_open = None;
                        this.profile.goal_remove_confirmation = None;
                        this.profile.planner_chain_open = None;
                        this.profile.planner_chain_offset = 0;
                        cx.notify();
                    })),
            );
            // A named, revision-bound confirmation is visible even if the
            // goal has no recipe or component chain.
            let remove_id = goal.item_id.clone();
            let revision = view.profile.revision;
            if self
                .profile
                .goal_remove_confirmation
                .as_ref()
                .is_some_and(|(id, item, rev)| {
                    *id == goal_id && item == &goal.item_id && *rev == revision
                })
            {
                let confirm_id = remove_id.clone();
                card = card.child(
                    div().p_3().rounded_md().border_1().border_color(rgba(t.border))
                        .flex().flex_col().gap_2()
                        .child(div().text_sm().child(format!("{} {}?",
                            choose("Удалить цель", "Remove goal"),
                            crate::i18n::item_label(&goal.item_id, name))))
                        .child(div().text_xs().text_color(rgb(t.muted)).child(choose(
                            "Удалится только эта цель. Коллекция, кузница и сохранённые маршруты останутся; резервы пересчитаются.",
                            "Only this goal is removed. Inventory, Foundry and saved routes stay; reservations are recalculated.",
                        )))
                        .child(div().flex().flex_wrap().gap_2()
                            .child(crate::design_ui::accessible_button(t, false, ("goal-delete-cancel", goal_id as usize), choose("Отмена удаления", "Cancel removal"))
                                .child(choose("Отмена", "Cancel"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.profile.goal_remove_confirmation = None;
                                    cx.notify();
                                })))
                            .child(crate::design_ui::accessible_button(t, false, ("goal-delete-confirm", goal_id as usize), choose("Подтвердить удаление цели", "Confirm goal removal"))
                                .child(choose("Удалить цель", "Remove goal"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let valid = !this.profile.busy
                                        && this.profile.view.as_ref().is_some_and(|v| v.profile.revision == revision
                                            && v.profile.goals.iter().any(|g| g.id == goal_id && g.item_id == confirm_id));
                                    if valid {
                                        this.profile_change(ProfileChange::RemoveGoal { id: goal_id, item_id: confirm_id.clone() }, cx);
                                    }
                                })))))
            } else if expanded {
                card = card.child(
                    crate::design_ui::accessible_button(
                        t,
                        false,
                        ("goal-delete", goal_id as usize),
                        choose("Удалить цель", "Remove goal"),
                    )
                    .text_xs()
                    .child(choose("Удалить цель…", "Remove goal…"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.profile.busy {
                            this.profile.goal_remove_confirmation =
                                Some((goal_id, remove_id.clone(), revision));
                            cx.notify();
                        }
                    })),
                );
            }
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
            if let Some(plan) = view.plan.goals.iter().find(|p| p.goal.id == goal.id) {
                let leaves = plan.needs.iter().filter(|n| n.leaf).collect::<Vec<_>>();
                let ready = leaves.iter().filter(|n| n.missing == 0).count();
                card = card.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(div().text_sm().child(format!(
                            "{} {ready}/{}",
                            crate::i18n::choose("Готово требований", "Requirements ready"),
                            leaves.len()
                        )))
                        .child(div().text_xs().text_color(rgb(t.muted)).child(format!(
                            "{} {:.1} {}",
                            crate::i18n::choose(
                                "Известное время по рецептам:",
                                "Known serial craft time:"
                            ),
                            plan.craft_seconds as f64 / 3600.,
                            crate::i18n::choose("ч", "h")
                        ))),
                );
                let progress = if leaves.is_empty() {
                    0.
                } else {
                    ready as f32 / leaves.len() as f32
                };
                card = card.child(
                    div()
                        .w_full()
                        .h(px(4.))
                        .rounded_md()
                        .bg(gpui::rgba(t.border))
                        .child(div().w(gpui::relative(progress)).h_full().bg(rgb(t.accent))),
                );
                if let Some(next) = leaves.iter().find(|n| {
                    n.missing > 0
                        && n.id != CREDITS
                        && view.recipes.get(&n.id).is_some_and(|r| r.known)
                }) {
                    let id = next.id.clone();
                    let label = crate::planner_ui::planner_item_label(view, &id);
                    card = card.child(
                        crate::design_ui::primary(t)
                            .id(gpui::SharedString::from(format!("goal-next-{}", goal.id)))
                            .text_xs()
                            .child(format!(
                                "{}: {label} × {} · {} →",
                                choose("Следующий шаг", "Next step"),
                                next.missing,
                                choose("где добыть", "where to get it")
                            ))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_full_item(id.clone(), cx);
                                this.core.detail_tab = 1;
                            })),
                    );
                }
                if expanded {
                    for issue in &plan.issues {
                        card = card.child(
                            div()
                                .text_xs()
                                .text_color(rgb(t.accent))
                                .child(tr(issue.clone())),
                        );
                    }
                    let chain_open = self.profile.planner_chain_open == Some(goal_id);
                    let actions_open = self.profile.planner_actions_open == Some(goal_id);
                    card = card.child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .child(
                                button(t, chain_open)
                                    .id(gpui::SharedString::from(format!("goal-chain-{goal_id}")))
                                    .text_xs()
                                    .child(if chain_open {
                                        choose("Скрыть компоненты ↑", "Hide components ↑")
                                    } else {
                                        choose("Цепочка компонентов ↓", "Component chain ↓")
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.profile.planner_chain_open =
                                            if chain_open { None } else { Some(goal_id) };
                                        this.profile.planner_chain_offset = 0;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                button(t, actions_open)
                                    .id(gpui::SharedString::from(format!("goal-actions-{goal_id}")))
                                    .text_xs()
                                    .child(if actions_open {
                                        choose("Скрыть действия ↑", "Hide actions ↑")
                                    } else {
                                        choose("Управление целью ↓", "Manage goal ↓")
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.profile.planner_actions_open =
                                            if actions_open { None } else { Some(goal_id) };
                                        cx.notify();
                                    })),
                            ),
                    );
                    if actions_open {
                        card = card.child(controls);
                    }
                    if chain_open {
                        let filtered = plan
                            .needs
                            .iter()
                            .enumerate()
                            .filter(|(_, n)| !self.profile.only_missing || n.missing > 0)
                            .collect::<Vec<_>>();
                        let offset = self
                            .profile
                            .planner_chain_offset
                            .min(filtered.len().saturating_sub(1) / 24 * 24);
                        for (index, need) in filtered.iter().skip(offset).take(24) {
                            card =
                                card.child(self.planner_need_row(view, goal.id, *index, need, cx));
                        }
                        if filtered.is_empty() {
                            card =
                                card.child(div().text_xs().text_color(rgb(t.muted)).child(choose(
                                    "Нет компонентов по этому фильтру",
                                    "No components match this filter",
                                )));
                        }
                        if filtered.len() > 24 {
                            card = card.child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .items_center()
                                    .gap_2()
                                    .when(offset > 0, |el| {
                                        el.child(
                                            button(t, false)
                                                .id("goal-chain-prev")
                                                .child("←")
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.profile.planner_chain_offset =
                                                        offset.saturating_sub(24);
                                                    cx.notify();
                                                })),
                                        )
                                    })
                                    .child(format!(
                                        "{} / {}",
                                        offset / 24 + 1,
                                        filtered.len().div_ceil(24)
                                    ))
                                    .when(offset + 24 < filtered.len(), |el| {
                                        el.child(
                                            button(t, false)
                                                .id("goal-chain-next")
                                                .child("→")
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.profile.planner_chain_offset = offset + 24;
                                                    cx.notify();
                                                })),
                                        )
                                    }),
                            );
                        }
                    }
                }
            } else if expanded {
                card = card.child(controls);
            }
            goals_list = goals_list.child(card);
        }
        if goal_count > GOALS_PAGE_SIZE {
            goals_list = goals_list.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .when(page_offset > 0, |el| {
                        el.child(
                            button(t, false)
                                .id("planner-goals-prev")
                                .child("←")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.profile.planner_goal_offset =
                                        page_offset.saturating_sub(GOALS_PAGE_SIZE);
                                    this.section_scroll[6].set_offset(gpui::point(px(0.), px(0.)));
                                    cx.notify();
                                })),
                        )
                    })
                    .child(format!(
                        "{} / {}",
                        page_offset / GOALS_PAGE_SIZE + 1,
                        goal_count.div_ceil(GOALS_PAGE_SIZE)
                    ))
                    .when(page_offset + GOALS_PAGE_SIZE < goal_count, |el| {
                        el.child(
                            button(t, false)
                                .id("planner-goals-next")
                                .child("→")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.profile.planner_goal_offset =
                                        page_offset + GOALS_PAGE_SIZE;
                                    this.section_scroll[6].set_offset(gpui::point(px(0.), px(0.)));
                                    cx.notify();
                                })),
                        )
                    }),
            );
        }
        root.child(
            div()
                .flex()
                .items_start()
                .gap_4()
                .when(self.compact, |el| el.flex_col())
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().text_lg().mb_3().child(tr("Цели по приоритету")))
                        .child(goals_list),
                )
                .child(
                    div()
                        .when(!self.compact, |el| el.w(px(320.)).flex_shrink_0())
                        .when(self.compact, |el| el.w_full())
                        .child(shopping_summary),
                ),
        )
    }
}

#[cfg(test)]
mod workflow_paging_tests {
    use super::*;
    #[test]
    fn goal_pages_cover_entire_large_profile_and_clamp_shrinking_profile() {
        assert_eq!(goal_page_offset(1000, 999), 996);
        assert_eq!(goal_page_offset(13, 999), 12);
        assert_eq!(goal_page_offset(0, 999), 0);
        assert_eq!(goal_page_offset(24, 11), 0);
    }
    #[test]
    fn collection_pages_clamp_after_last_missing_resource_is_satisfied() {
        assert_eq!(inventory_page_offset(0, 96), 0);
        assert_eq!(inventory_page_offset(48, 96), 0);
        assert_eq!(inventory_page_offset(49, 96), 48);
    }
    #[test]
    fn changing_rank_never_overwrites_another_saved_record() {
        let rows = [
            Owned {
                item_id: "one".into(),
                rank: 2,
                ..Default::default()
            },
            Owned {
                item_id: "two".into(),
                rank: 3,
                ..Default::default()
            },
        ];
        assert!(rank_collision(&rows, "one", 1, 2));
        assert!(!rank_collision(&rows, "one", 2, 2));
        assert!(!rank_collision(&rows, "one", 2, 3));
    }
}
