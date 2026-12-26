use crate::design_ui::{button, panel};
use crate::i18n::child as tr;
use crate::{Nexus, core_ui::category_name};
use gpui::{Context, Div, div, prelude::*, px, rgb};
use nexus_database::profile::ProfileChange;
use nexus_domain::{
    catalog::normalize,
    mastery::{MasteryEntry, MasteryRecord, rank_name, threshold},
};
use nexus_glass::{THEMES, Theme};
use std::collections::BTreeSet;
#[derive(Default)]
pub struct MasteryState {
    pub open: bool,
    pub query: String,
    pub category: String,
    pub filter: usize,
    pub only_mr: bool,
    pub offset: usize,
    pub editing: Option<MasteryEntry>,
    pub gilded: bool,
    pub settings_open: bool,
    pub(crate) categories_open: bool,
    selected: BTreeSet<String>,
    pending: Option<(bool, Vec<String>, i64)>,
}
impl MasteryState {
    pub(crate) fn clear_selection(&mut self) {
        self.selected.clear();
        self.pending = None;
    }
}
fn label(ru: &str, en: &str) -> String {
    crate::i18n::choose(ru, en).to_owned()
}
fn progress_bar(t: Theme, done: u64, total: u64) -> Div {
    let ratio = if total == 0 {
        0.
    } else {
        (done as f64 / total as f64).clamp(0., 1.) as f32
    };
    div()
        .h(px(5.))
        .rounded_full()
        .bg(gpui::rgba((t.foreground << 8) | 0x14))
        .overflow_hidden()
        .child(
            div()
                .h_full()
                .w(gpui::relative(ratio))
                .rounded_full()
                .bg(rgb(t.accent)),
        )
}
fn category(key: &str) -> &str {
    match key {
        "Necramechs" => "Некрамехи",
        "K-Drives" => "К-драйвы",
        "Kitguns" => "Китганы",
        "Zaws" => "Зо",
        _ => category_name(key),
    }
}
impl Nexus {
    pub(crate) fn open_mastery(&mut self, cx: &mut Context<Self>) {
        self.mastery.open = true;
        self.mastery.clear_selection();
        let saved = self
            .profile
            .view
            .as_ref()
            .and_then(|v| v.profile.mastery.clone())
            .unwrap_or_default();
        for (i, s) in [saved.passed_rank.to_string(), saved.extra_xp.to_string()]
            .into_iter()
            .enumerate()
        {
            self.mastery_fields[i].update(cx, |v, cx| v.set_text(s, cx));
        }
        self.section_scroll[5].set_offset(gpui::point(px(0.), px(0.)));
        self.transition += 1;
        cx.notify();
    }
    pub(crate) fn collection_mastery_summary(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let mut summary = panel(t)
            .p_3()
            .gap_2()
            .when(self.compact, |el| el.p_2().gap_1());
        let Some(view) = &self.profile.view else {
            return summary.child(tr("Загружаем локальный прогресс…"));
        };
        let report = &view.mastery;
        let settings = view.profile.mastery.clone().unwrap_or_default();
        let mastered = report.entries.iter().filter(|e| e.remaining == 0).count();
        let active = report.entries.iter().filter(|e| e.item.active).count();
        let missing = report
            .entries
            .iter()
            .filter(|e| e.item.active && !e.owned)
            .count();
        let needs_rank = report
            .entries
            .iter()
            .filter(|e| e.owned && e.remaining > 0)
            .count();
        summary = summary.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .flex_wrap()
                .child(div().text_lg().child(tr("Мастерство")))
                .child(
                    button(t, false)
                        .id("collection-mastery-overview")
                        .text_xs()
                        .child(label("Открыть прогресс →", "Open progress →"))
                        .on_click(cx.listener(|this, _, _, cx| this.open_mastery(cx))),
                ),
        );
        let stat = |heading: String, value: String| {
            div()
                .flex()
                .flex_col()
                .gap_1()
                .min_w(px(if self.compact { 65. } else { 96. }))
                .child(div().text_xs().text_color(rgb(t.muted)).child(heading))
                .child(
                    div()
                        .when(self.compact, |el| el.text_sm())
                        .when(!self.compact, |el| el.text_lg())
                        .child(tr(value)),
                )
        };
        summary
            .child(
                div()
                    .flex()
                    .gap_2()
                    .flex_wrap()
                    .child(stat(
                        label("Пройденный ранг", "Passed rank"),
                        rank_name(settings.passed_rank),
                    ))
                    .child(stat(
                        label("Освоено", "Mastered"),
                        format!("{mastered} / {}", report.entries.len()),
                    ))
                    .child(stat(
                        label("XP в наличии", "XP on owned gear"),
                        report.owned_remaining.to_string(),
                    ))
                    .child(
                        button(t, false)
                            .id("collection-missing-gear")
                            .flex()
                            .flex_col()
                            .gap_1()
                            .text_xs()
                            .child(label("Не в коллекции →", "Not in collection →"))
                            .child(
                                div()
                                    .when(self.compact, |el| el.text_sm())
                                    .when(!self.compact, |el| el.text_lg())
                                    .child(format!("{missing} / {active}")),
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.open_mastery(cx);
                                this.mastery.filter = 5;
                                this.mastery.category.clear();
                                this.mastery.offset = 0;
                                this.mastery.only_mr = false;
                                this.mastery.query.clear();
                                this.mastery_query
                                    .update(cx, |input, cx| input.set_text(String::new(), cx));
                            })),
                    )
                    .child(
                        button(t, false)
                            .id("collection-own-rank")
                            .flex()
                            .flex_col()
                            .gap_1()
                            .text_xs()
                            .child(label("Можно докачать →", "Can rank up →"))
                            .child(
                                div()
                                    .when(self.compact, |el| el.text_sm())
                                    .when(!self.compact, |el| el.text_lg())
                                    .child(needs_rank.to_string()),
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.open_mastery(cx);
                                this.mastery.filter = 1;
                                this.mastery.category.clear();
                                this.mastery.offset = 0;
                                this.mastery.only_mr = false;
                                this.mastery.query.clear();
                                this.mastery_query
                                    .update(cx, |input, cx| input.set_text(String::new(), cx));
                            })),
                    ),
            )
            .child(progress_bar(t, report.earned, report.maximum))
            .child(div().text_xs().text_color(rgb(t.muted)).child(format!(
                "{} / {} XP · {}",
                report.earned,
                report.maximum,
                label(
                    "ручной учёт поддержанного каталога",
                    "manual ledger for supported catalog"
                )
            )))
    }
    fn edit_mastery(&mut self, entry: MasteryEntry, cx: &mut Context<Self>) {
        self.mastery_fields[2].update(cx, |v, cx| v.set_text(entry.rank.to_string(), cx));
        self.mastery.gilded = entry.gilded;
        self.mastery.editing = Some(entry);
        self.section_scroll[5].set_offset(gpui::point(px(0.), px(0.)));
        cx.notify();
    }
    fn save_mastery_settings(&mut self, cx: &mut Context<Self>) {
        let rank = self.mastery_fields[0].read(cx).text().parse::<u32>();
        let extra = self.mastery_fields[1].read(cx).text().parse::<u64>();
        match (rank, extra) {
            (Ok(passed_rank), Ok(extra_xp)) if passed_rank <= 60 && extra_xp <= 10_000_000 => self
                .profile_change(
                    ProfileChange::MasterySettings {
                        passed_rank,
                        extra_xp,
                    },
                    cx,
                ),
            _ => {
                self.profile.error = Some(
                    "MR: 0–60 (31 = Л1); дополнительный XP: 0–10000000. Введите целые числа."
                        .into(),
                );
                cx.notify();
            }
        }
    }
    fn save_mastery_record(&mut self, cx: &mut Context<Self>) {
        let Some(e) = &self.mastery.editing else {
            return;
        };
        match self.mastery_fields[2].read(cx).text().parse::<u32>() {
            Ok(rank) if rank <= e.item.max_rank => {
                let identity = e.item.identity.clone();
                let record = MasteryRecord {
                    item_id: identity.id.clone(),
                    rank,
                    gilded: self.mastery.gilded,
                };
                self.profile_change(ProfileChange::MasteryRecord { identity, record }, cx);
            }
            _ => {
                self.profile.error = Some(format!(
                    "Высший ранг должен быть целым числом 0–{}",
                    e.item.max_rank
                ));
                cx.notify();
            }
        }
    }
    pub(crate) fn mastery_view(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let mut root = crate::design_ui::page(t).w_full().gap_3().child(
            div()
                .flex()
                .gap_3()
                .items_center()
                .flex_wrap()
                .child(
                    button(t, false)
                        .id("mastery-back")
                        .child(tr("← Коллекция"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.mastery.open = false;
                            this.mastery.clear_selection();
                            this.section_scroll[5].set_offset(gpui::point(px(0.), px(0.)));
                            this.transition += 1;
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .text_2xl()
                        .line_height(gpui::px(32.))
                        .child(tr("Мастерство")),
                )
                .child(
                    button(t, false)
                        .id("mastery-refresh")
                        .text_xs()
                        .child(tr(if self.profile.busy {
                            "Обработка…"
                        } else {
                            "Обновить"
                        }))
                        .on_click(cx.listener(|this, _, _, cx| this.profile_load(cx))),
                ),
        );
        let Some(view) = &self.profile.view else {
            return root.child(tr("Загружаем локальный прогресс…"));
        };
        if let Some(error) = &self.profile.error {
            root = root.child(div().text_color(rgb(t.accent)).child(tr(error.clone())));
        }
        if let Some(e) = &self.mastery.editing {
            let id = e.item.identity.id.clone();
            root=root.child(panel(t).p_3().gap_2()
                .child(div().text_lg().line_height(gpui::px(24.)).text_color(rgb(t.accent)).child(tr(format!("История XP · {}",crate::i18n::choose(&e.item.identity.name, &e.item.name_en)))))
                .child(div().text_xs().child(tr(format!("Высший достигнутый ранг (0–{}), не текущий ранг после Формы. Эта запись заменяет оценку из коллекции; количество предметов не меняется.",e.item.max_rank))))
                .child(div().border_1().border_color(gpui::rgba(t.border)).rounded_lg().child(tr(self.mastery_fields[2].clone())))
                .when(e.item.gilding,|p|p.child(button(t,self.mastery.gilded).id("mastery-gilded").text_xs().child(tr(if self.mastery.gilded {"Золочение подтверждено"}else{"Без подтверждения золочения: XP не начисляется"})).on_click(cx.listener(|this,_,_,cx|{this.mastery.gilded= !this.mastery.gilded;cx.notify();}))))
                .child(div().flex().gap_2().flex_wrap()
                    .child(button(t,true).id("mastery-save-record").child(tr("Сохранить историю XP")).on_click(cx.listener(|this,_,_,cx|this.save_mastery_record(cx))))
                    .child(button(t,false).id("mastery-reset-record").child(tr("Брать из коллекции")).on_click(cx.listener(move |this,_,_,cx|this.profile_change(ProfileChange::ResetMastery{item_id:id.clone()},cx))))
                    .child(button(t,false).id("mastery-close-editor").child(tr("Закрыть")).on_click(cx.listener(|this,_,_,cx|{this.mastery.editing=None;cx.notify();})))));
        }
        let report = &view.mastery;
        let settings = view.profile.mastery.clone().unwrap_or_default();
        let total = report.earned + settings.extra_xp;
        let mastered = report.entries.iter().filter(|e| e.remaining == 0).count();
        let next = threshold(settings.passed_rank + 1);
        let next_hint = if total >= next {
            tr(format!(
                "По учтённому XP порог {} достигнут. Испытание и условия нужно пройти в игре.",
                rank_name(settings.passed_rank + 1)
            ))
        } else {
            tr(format!(
                "До порога {}: {} XP (порог {}).",
                rank_name(settings.passed_rank + 1),
                next - total,
                next
            ))
        };
        root = root.child(panel(t).p_3().gap_2()
            .child(div().flex().flex_wrap().justify_between().items_center().gap_2()
                .child(div().text_lg().child(tr(format!("Учтено {} XP · освоено {} / {}",report.earned,mastered,report.entries.len()))))
                .child(button(t,self.mastery.settings_open).id("mastery-settings").text_xs()
                    .child(label("Настройки MR и XP", "MR & XP settings"))
                    .on_click(cx.listener(|this,_,_,cx|{this.mastery.settings_open= !this.mastery.settings_open;cx.notify();}))))
            .child(progress_bar(t, report.earned, report.maximum))
            .child(div().text_xs().text_color(rgb(t.muted)).child(tr(format!("Потенциал каталога: {} XP · осталось {} XP · в наличии ещё {} XP",report.maximum,report.maximum-report.earned,report.owned_remaining))))
            .child(div().text_sm().child(tr(format!("Пройденный {} · XP вне каталога {} · всего учтено {}",rank_name(settings.passed_rank),settings.extra_xp,total))))
            .child(div().text_xs().text_color(rgb(t.muted)).child(next_hint))
            .child(div().text_xs().text_color(rgb(t.muted)).child(label("Ручной локальный учёт, не профиль аккаунта. Каталог неполон; дополнительные XP указываются отдельно.", "Manual local ledger, not the game account. Catalog coverage is incomplete; extra XP is recorded separately."))));
        if self.mastery.settings_open {
            root = root.child(
                panel(t)
                    .p_3()
                    .gap_2()
                    .child(div().text_xs().text_color(rgb(t.muted)).child(tr("Ручной учёт, не профиль аккаунта. Один предмет учитывается один раз по высшему рангу, независимо от копий, продажи и Формы. «Освоен» подтверждает полный XP, включая золочение. Частичный ранг модульного снаряжения требует подтверждения в истории XP.")))
                    .child(div().text_xs().text_color(rgb(t.muted)).child(tr("Каталог неполон: карта, Интринсики, Плексус и отсутствующее снаряжение автоматически не считаются. Их XP можно внести отдельно, без уже учтённых предметов. Доступность миссий, эксклюзивов и обход MR не проверена.")))
                    .child(tr("Пройденный MR (31 = Легендарный 1)"))
                    .child(
                        div()
                            .border_1()
                            .border_color(gpui::rgba(t.border))
                            .rounded_lg()
                            .child(tr(self.mastery_fields[0].clone())),
                    )
                    .child(tr(
                        "XP вне этого каталога (карта, Интринсики, отсутствующие предметы)",
                    ))
                    .child(
                        div()
                            .border_1()
                            .border_color(gpui::rgba(t.border))
                            .rounded_lg()
                            .child(tr(self.mastery_fields[1].clone())),
                    )
                    .child(
                        button(t, true)
                            .id("mastery-save-settings")
                            .child(tr("Сохранить MR и XP"))
                            .on_click(cx.listener(|this, _, _, cx| this.save_mastery_settings(cx))),
                    ),
            );
        }
        if !report.warnings.is_empty() {
            root = root.child(div().text_xs().text_color(rgb(t.accent)).child(tr(format!(
                        "Не рассчитаны: {}. {}",
                        report.warnings.len(),
                        report
                            .warnings
                            .iter()
                            .take(5)
                            .cloned()
                            .collect::<Vec<_>>()
                            .join("; ")
                    ))));
        }
        let mut categories = div()
            .grid()
            .grid_cols(if self.compact { 2 } else { 4 })
            .gap_2();
        for (key, c) in &report.categories {
            let key = key.clone();
            categories = categories.child(
                button(t, self.mastery.category == key)
                    .id(gpui::SharedString::from(format!("mastery-category-{key}")))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_sm()
                                    .line_clamp(1)
                                    .child(tr(category(&key).to_owned())),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(t.muted))
                                    .child(format!("{}/{}", c.mastered, c.total)),
                            ),
                    )
                    .child(progress_bar(t, c.mastered as u64, c.total as u64))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.mastery.category = if this.mastery.category == key {
                            String::new()
                        } else {
                            key.clone()
                        };
                        this.mastery.offset = 0;
                        this.mastery.categories_open = false;
                        this.mastery.clear_selection();
                        cx.notify();
                    })),
            );
        }
        root = root
            .when(self.compact, |el| {
                el.child(
                    button(t, self.mastery.categories_open)
                        .id("mastery-categories-toggle")
                        .text_xs()
                        .child(format!(
                            "{}: {} {}",
                            label("Категории", "Categories"),
                            if self.mastery.category.is_empty() {
                                label("Все", "All")
                            } else {
                                crate::i18n::text(category(&self.mastery.category))
                            },
                            if self.mastery.categories_open {
                                "↑"
                            } else {
                                "↓"
                            }
                        ))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.mastery.categories_open = !this.mastery.categories_open;
                            cx.notify();
                        })),
                )
            })
            .when(!self.compact, |el| {
                el.child(
                    div()
                        .text_sm()
                        .text_color(rgb(t.muted))
                        .child(label("Прогресс по категориям", "Category progress")),
                )
            })
            .when(!self.compact || self.mastery.categories_open, |el| {
                el.child(categories)
            })
            .child(
                div()
                    .border_1()
                    .border_color(gpui::rgba(t.border))
                    .rounded_lg()
                    .child(tr(self.mastery_query.clone())),
            );
        let mut filters = div().flex().gap_2().flex_wrap();
        for (i, label) in [
            "Неосвоенные",
            "В наличии: можно докачать",
            "Освоенные",
            "Все",
            "Есть рецепт в базе",
            crate::i18n::choose("Не в коллекции", "Not in collection"),
        ]
        .into_iter()
        .enumerate()
        {
            filters = filters.child(
                button(t, self.mastery.filter == i)
                    .id(("mastery-filter", i))
                    .text_xs()
                    .child(tr(label))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.mastery.filter = i;
                        this.mastery.offset = 0;
                        this.mastery.clear_selection();
                        cx.notify();
                    })),
            );
        }
        filters = filters.child(
            button(t, self.mastery.only_mr)
                .id("mastery-mr-filter")
                .text_xs()
                .child(tr("Требование MR ≤ пройденного"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.mastery.only_mr = !this.mastery.only_mr;
                    this.mastery.offset = 0;
                    this.mastery.clear_selection();
                    cx.notify();
                })),
        );
        root=root.child(tr(filters)).child(div().text_xs().child(tr("Сначала показаны имеющиеся предметы с оставшимся XP. Рецепт и условие MR — подсказки для планирования, не гарантия текущей доступности.")));
        let query = normalize(&self.mastery.query);
        let entries = report
            .entries
            .iter()
            .filter(|e| {
                let text = normalize(&format!("{} {}", e.item.identity.name, e.item.name_en));
                (self.mastery.category.is_empty() || self.mastery.category == e.item.category)
                    && (!self.mastery.only_mr || e.item.required_mr <= settings.passed_rank)
                    && query.split_whitespace().all(|word| text.contains(word))
                    && match self.mastery.filter {
                        0 => e.remaining > 0,
                        1 => e.owned && e.remaining > 0,
                        2 => e.remaining == 0,
                        4 => e.item.recipe && e.remaining > 0,
                        5 => e.item.active && !e.owned,
                        _ => true,
                    }
            })
            .collect::<Vec<_>>();
        let count = entries.len();
        if count == 0 {
            root = root.child(
                panel(t)
                    .p_3()
                    .gap_1()
                    .child(div().text_sm().child(if report.entries.is_empty() {
                        label(
                            "В каталоге пока нет данных мастерства",
                            "No mastery catalogue data yet",
                        )
                    } else {
                        label(
                            "Нет предметов по выбранным фильтрам",
                            "No gear matches the selected filters",
                        )
                    }))
                    .child(div().text_xs().text_color(rgb(t.muted)).child(label(
                        "Измени категорию, поиск или фильтр освоения.",
                        "Change the category, search, or mastery filter.",
                    ))),
            );
            return root;
        }
        let offset = self.mastery.offset.min(count.saturating_sub(1) / 24 * 24);
        root = root.child(
            div()
                .flex()
                .gap_2()
                .items_center()
                .flex_wrap()
                .child(
                    button(t, false)
                        .when(offset == 0, |el| el.opacity(0.45))
                        .id("mastery-prev")
                        .child(tr("←"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.mastery.offset = offset.saturating_sub(24);
                            this.mastery.clear_selection();
                            cx.notify();
                        })),
                )
                .child(tr(format!(
                    "Страница {} / {} · найдено {}",
                    offset / 24 + 1,
                    count.div_ceil(24).max(1),
                    count
                )))
                .child(
                    button(t, false)
                        .when(offset + 24 >= count, |el| el.opacity(0.45))
                        .id("mastery-next")
                        .child(tr("→"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if offset + 24 < count {
                                this.mastery.offset = offset + 24;
                                this.mastery.clear_selection();
                                cx.notify();
                            }
                        })),
                ),
        );
        let current_page = entries
            .into_iter()
            .skip(offset)
            .take(24)
            .collect::<Vec<_>>();
        let selection = current_page
            .iter()
            .filter(|e| e.item.active)
            .map(|e| e.item.identity.id.clone())
            .collect::<Vec<_>>();
        let selected = current_page
            .iter()
            .filter(|e| e.item.active && self.mastery.selected.contains(&e.item.identity.id))
            .count();
        let owned_ids =
            current_page
                .iter()
                .filter(|e| {
                    e.item.active
                        && !e.owned
                        && self.mastery.selected.contains(&e.item.identity.id)
                        && !view.profile.inventory.iter().any(|i| {
                            i.item_id == e.item.identity.id && i.build_status == "building"
                        })
                })
                .map(|e| e.item.identity.id.clone())
                .collect::<Vec<_>>();
        let mastered_ids = current_page
            .iter()
            .filter(|e| {
                e.item.active
                    && e.remaining > 0
                    && self.mastery.selected.contains(&e.item.identity.id)
            })
            .map(|e| e.item.identity.id.clone())
            .collect::<Vec<_>>();
        let rev = view.profile.revision;
        if !selection.is_empty() {
            let select_label = if selected == selection.len() {
                label("Снять выбор", "Clear selection")
            } else {
                label("Выбрать страницу", "Select page")
            };
            let clear = selected == selection.len();
            let owned_n = owned_ids.len();
            let mastered_n = mastered_ids.len();
            root = root.child(panel(t).p_3().gap_2().child(div().flex().items_center().gap_2().flex_wrap()
                .child(button(t, false).id("mastery-select-page").text_xs().child(select_label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.mastery.clear_selection();
                        if !clear { this.mastery.selected.extend(selection.iter().cloned()); }
                        cx.notify();
                    })))
                .child(div().text_xs().text_color(rgb(t.muted)).child(format!("{}: {selected}", label("Выбрано", "Selected"))))
                .when(owned_n > 0 && !self.profile.busy, |r| r.child(button(t, false).id("mastery-select-owned").text_xs()
                    .child(format!("{} ({owned_n})", label("Отметить наличие", "Mark owned")))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.mastery.pending = Some((false, owned_ids.clone(), rev)); cx.notify();
                    }))))
                .when(mastered_n > 0 && !self.profile.busy, |r| r.child(button(t, false).id("mastery-select-mastered").text_xs()
                    .child(format!("{} ({mastered_n})", label("Отметить освоение", "Mark mastered")))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.mastery.pending = Some((true, mastered_ids.clone(), rev)); cx.notify();
                    })))))
                .when_some(self.mastery.pending.as_ref(), |p, (mastered, ids, revision)| {
                    let n = ids.len(); let mastered = *mastered; let ids = ids.clone(); let revision = *revision;
                    p.child(div().flex().flex_col().gap_2()
                        .child(div().text_sm().text_color(rgb(t.accent)).child(format!("{}: {n}", if mastered { label("Подтверди полный ранг (включая золочение)", "Confirm max rank (including gilding)") } else { label("Подтверди наличие по одной копии", "Confirm ownership of one copy each") })))
                        .child(div().text_xs().text_color(rgb(t.muted)).child(if mastered { label("Изменится только история XP: запасы не изменятся.", "Only XP history changes; inventory is unchanged.") } else { label("Добавится только отсутствующее снаряжение; освоение и существующие записи сохраняются.", "Only missing gear is added; mastery and existing records stay intact.") }))
                        .child(div().flex().gap_2().flex_wrap()
                            .child(button(t,true).id("mastery-confirm-bulk").text_xs().child(label("Подтвердить", "Confirm"))
                                .on_click(cx.listener(move |this,_,_,cx| {
                                    if !this.profile.busy && this.profile.view.as_ref().is_some_and(|v| v.profile.revision == revision) {
                                        this.mastery.clear_selection();
                                        this.profile_change(ProfileChange::BulkCollectionMark { item_ids: ids.clone(), mastered }, cx);
                                    } else { this.mastery.clear_selection(); cx.notify(); }
                                })))
                            .child(button(t,false).id("mastery-cancel-bulk").text_xs().child(label("Отмена", "Cancel"))
                                .on_click(cx.listener(|this,_,_,cx| { this.mastery.pending=None; cx.notify(); })))))
                }));
        }
        for e in current_page {
            let item = e.item.identity.clone();
            let key = item.id.clone();
            let owned = item.id.clone();
            let detail = item.id.clone();
            let entry = e.clone();
            root = root.child(
                panel(t)
                    .p_3()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(self.item_image(&key, if self.compact { 32. } else { 40. }))
                            .child(
                                div().flex_1().min_w_0().text_sm().line_clamp(2).child(tr(
                                    crate::i18n::choose(&e.item.identity.name, &e.item.name_en)
                                        .to_owned(),
                                )),
                            )
                            .when(e.item.active, |r| {
                                let id = e.item.identity.id.clone();
                                let selected = self.mastery.selected.contains(&id);
                                r.child(
                                    button(t, selected)
                                        .id(gpui::SharedString::from(format!(
                                            "mastery-select-{key}"
                                        )))
                                        .text_xs()
                                        .child(if selected {
                                            label("Выбрано", "Selected")
                                        } else {
                                            label("Выбрать", "Select")
                                        })
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.mastery.pending = None;
                                            if !this.mastery.selected.remove(&id) {
                                                this.mastery.selected.insert(id.clone());
                                            }
                                            cx.notify();
                                        })),
                                )
                            }),
                    )
                    .child(progress_bar(t, e.earned, e.earned + e.remaining))
                    .child(tr(format!(
                        "{} · ранг {}/{} · XP {}/{} · осталось {} · MR {}{}{}",
                        category(&e.item.category),
                        e.rank,
                        e.item.max_rank,
                        e.earned,
                        e.earned + e.remaining,
                        e.remaining,
                        e.item.required_mr,
                        if e.owned { " · в наличии" } else { "" },
                        if e.manual {
                            " · ручная история"
                        } else {
                            " · из коллекции"
                        }
                    )))
                    .when(e.item.gilding && !e.gilded, |r| {
                        r.child(
                            div()
                                .text_xs()
                                .child(tr("Требуется подтверждение золочения; XP пока 0.")),
                        )
                    })
                    .when(!e.item.active, |r| {
                        r.child(div().text_xs().child(tr(
                            "Предмет отсутствует в текущем каталоге; сохранена история.",
                        )))
                    })
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .flex_wrap()
                            .child(
                                button(t, false)
                                    .id(gpui::SharedString::from(format!("mastery-detail-{key}")))
                                    .text_xs()
                                    .child(tr("Карточка →"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.open_full_item(detail.clone(), cx)
                                    })),
                            )
                            .child(
                                button(t, false)
                                    .id(gpui::SharedString::from(format!("mastery-owned-{key}")))
                                    .text_xs()
                                    .child(tr("В коллекцию →"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.mastery.open = false;
                                        this.mastery.clear_selection();
                                        this.open_owned(owned.clone(), cx);
                                    })),
                            )
                            .child(
                                button(t, false)
                                    .id(gpui::SharedString::from(format!("mastery-goal-{key}")))
                                    .text_xs()
                                    .child(tr("В цели →"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.add_goal(item.clone(), cx)
                                    })),
                            )
                            .child(
                                button(t, false)
                                    .id(gpui::SharedString::from(format!("mastery-record-{key}")))
                                    .text_xs()
                                    .child(tr("История XP"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.edit_mastery(entry.clone(), cx)
                                    })),
                            ),
                    ),
            );
        }
        if count == 0 {
            root = root.child(tr("Нет предметов по выбранным условиям."));
        }
        root
    }
}
