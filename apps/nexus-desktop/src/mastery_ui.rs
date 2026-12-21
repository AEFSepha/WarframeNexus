use crate::{Nexus, core_ui::category_name};
use gpui::{Context, Div, div, prelude::*, px, rgb};
use nexus_database::profile::ProfileChange;
use nexus_domain::{
    catalog::normalize,
    mastery::{MasteryEntry, MasteryRecord, rank_name, threshold},
};
use nexus_glass::{THEMES, button, panel};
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
        let mut root = panel(t).w_full().gap_3().child(
            div()
                .flex()
                .gap_3()
                .items_center()
                .flex_wrap()
                .child(
                    button(t, false)
                        .id("mastery-back")
                        .child("← Коллекция")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.mastery.open = false;
                            this.section_scroll[5].set_offset(gpui::point(px(0.), px(0.)));
                            this.transition += 1;
                            cx.notify();
                        })),
                )
                .child(div().text_2xl().child("Мастерство"))
                .child(
                    button(t, false)
                        .id("mastery-refresh")
                        .text_xs()
                        .child(if self.profile.busy {
                            "Обработка…"
                        } else {
                            "Обновить"
                        })
                        .on_click(cx.listener(|this, _, _, cx| this.profile_load(cx))),
                ),
        );
        let Some(view) = &self.profile.view else {
            return root.child("Загружаем локальный прогресс…");
        };
        if let Some(error) = &self.profile.error {
            root = root.child(div().text_color(rgb(t.accent)).child(error.clone()));
        }
        if let Some(e) = &self.mastery.editing {
            let id = e.item.identity.id.clone();
            root=root.child(panel(t).p_3().gap_2()
                .child(div().text_lg().text_color(rgb(t.accent)).child(format!("История XP · {}",e.item.identity.name)))
                .child(div().text_xs().child(format!("Высший достигнутый ранг (0–{}), не текущий ранг после Формы. Эта запись заменяет оценку из коллекции; количество предметов не меняется.",e.item.max_rank)))
                .child(div().border_1().border_color(gpui::rgba(t.border)).rounded_lg().child(self.mastery_fields[2].clone()))
                .when(e.item.gilding,|p|p.child(button(t,self.mastery.gilded).id("mastery-gilded").text_xs().child(if self.mastery.gilded {"Золочение подтверждено"}else{"Без подтверждения золочения: XP не начисляется"}).on_click(cx.listener(|this,_,_,cx|{this.mastery.gilded= !this.mastery.gilded;cx.notify();}))))
                .child(div().flex().gap_2().flex_wrap()
                    .child(button(t,true).id("mastery-save-record").child("Сохранить историю XP").on_click(cx.listener(|this,_,_,cx|this.save_mastery_record(cx))))
                    .child(button(t,false).id("mastery-reset-record").child("Брать из коллекции").on_click(cx.listener(move |this,_,_,cx|this.profile_change(ProfileChange::ResetMastery{item_id:id.clone()},cx))))
                    .child(button(t,false).id("mastery-close-editor").child("Закрыть").on_click(cx.listener(|this,_,_,cx|{this.mastery.editing=None;cx.notify();})))));
        }
        let report = &view.mastery;
        let settings = view.profile.mastery.clone().unwrap_or_default();
        let total = report.earned + settings.extra_xp;
        let mastered = report.entries.iter().filter(|e| e.remaining == 0).count();
        let next = threshold(settings.passed_rank + 1);
        root=root.child(div().text_lg().text_color(rgb(t.accent)).child(format!("Учтено {} XP · освоено {} / {}",report.earned,mastered,report.entries.len())))
            .child(format!("Потенциал каталога: {} XP · осталось {} XP · в наличии ещё {} XP",report.maximum,report.maximum-report.earned,report.owned_remaining))
            .child(format!("Пройденный {} · XP вне каталога {} · всего учтено {}",rank_name(settings.passed_rank),settings.extra_xp,total))
            .child(if total>=next {format!("По учтённому XP порог {} достигнут. Испытание и условия нужно пройти в игре.",rank_name(settings.passed_rank+1))}else{format!("До порога {}: {} XP (порог {}).",rank_name(settings.passed_rank+1),next-total,next)})
            .child(div().text_xs().text_color(rgb(t.muted)).child("Ручной учёт, не профиль аккаунта. Один предмет учитывается один раз по высшему рангу, независимо от копий, продажи и Формы. «Освоен» подтверждает полный XP, включая золочение. Частичный ранг модульного снаряжения требует подтверждения в истории XP."))
            .child(div().text_xs().text_color(rgb(t.muted)).child("Каталог неполон: карта, Интринсики, Плексус и отсутствующее снаряжение автоматически не считаются. Их XP можно внести отдельно, без уже учтённых предметов. Доступность миссий, эксклюзивов и обход MR не проверена."))
            .child(button(t,self.mastery.settings_open).id("mastery-settings").text_xs().child("Настройки пройденного MR и дополнительного XP").on_click(cx.listener(|this,_,_,cx|{this.mastery.settings_open= !this.mastery.settings_open;cx.notify();})));
        if self.mastery.settings_open {
            root = root.child(
                panel(t)
                    .p_3()
                    .gap_2()
                    .child("Пройденный MR (31 = Легендарный 1)")
                    .child(
                        div()
                            .border_1()
                            .border_color(gpui::rgba(t.border))
                            .rounded_lg()
                            .child(self.mastery_fields[0].clone()),
                    )
                    .child("XP вне этого каталога (карта, Интринсики, отсутствующие предметы)")
                    .child(
                        div()
                            .border_1()
                            .border_color(gpui::rgba(t.border))
                            .rounded_lg()
                            .child(self.mastery_fields[1].clone()),
                    )
                    .child(
                        button(t, true)
                            .id("mastery-save-settings")
                            .child("Сохранить MR и XP")
                            .on_click(cx.listener(|this, _, _, cx| this.save_mastery_settings(cx))),
                    ),
            );
        }
        if !report.warnings.is_empty() {
            root = root.child(div().text_xs().text_color(rgb(t.accent)).child(format!(
                    "Не рассчитаны: {}. {}",
                    report.warnings.len(),
                    report
                        .warnings
                        .iter()
                        .take(5)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join("; ")
                )));
        }
        let mut categories = div().flex().gap_2().flex_wrap();
        for (key, c) in &report.categories {
            let key = key.clone();
            categories = categories.child(
                button(t, self.mastery.category == key)
                    .id(gpui::SharedString::from(format!("mastery-category-{key}")))
                    .text_xs()
                    .child(format!(
                        "{} · {}/{} · {}/{} XP",
                        category(&key),
                        c.mastered,
                        c.total,
                        c.earned,
                        c.maximum
                    ))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.mastery.category = if this.mastery.category == key {
                            String::new()
                        } else {
                            key.clone()
                        };
                        this.mastery.offset = 0;
                        cx.notify();
                    })),
            );
        }
        root = root.child(categories).child(
            div()
                .border_1()
                .border_color(gpui::rgba(t.border))
                .rounded_lg()
                .child(self.mastery_query.clone()),
        );
        let mut filters = div().flex().gap_2().flex_wrap();
        for (i, label) in [
            "Неосвоенные",
            "В наличии: можно докачать",
            "Освоенные",
            "Все",
            "Есть рецепт в базе",
        ]
        .into_iter()
        .enumerate()
        {
            filters = filters.child(
                button(t, self.mastery.filter == i)
                    .id(("mastery-filter", i))
                    .text_xs()
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.mastery.filter = i;
                        this.mastery.offset = 0;
                        cx.notify();
                    })),
            );
        }
        filters = filters.child(
            button(t, self.mastery.only_mr)
                .id("mastery-mr-filter")
                .text_xs()
                .child("Требование MR ≤ пройденного")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.mastery.only_mr = !this.mastery.only_mr;
                    this.mastery.offset = 0;
                    cx.notify();
                })),
        );
        root=root.child(filters).child(div().text_xs().child("Сначала показаны имеющиеся предметы с оставшимся XP. Рецепт и условие MR — подсказки для планирования, не гарантия текущей доступности."));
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
                        _ => true,
                    }
            })
            .collect::<Vec<_>>();
        let count = entries.len();
        let offset = self.mastery.offset.min(count.saturating_sub(1) / 24 * 24);
        root = root.child(
            div()
                .flex()
                .gap_2()
                .items_center()
                .child(
                    button(t, false)
                        .id("mastery-prev")
                        .child("←")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.mastery.offset = offset.saturating_sub(24);
                            cx.notify();
                        })),
                )
                .child(format!(
                    "Страница {} / {} · найдено {}",
                    offset / 24 + 1,
                    count.div_ceil(24).max(1),
                    count
                ))
                .child(
                    button(t, false)
                        .id("mastery-next")
                        .child("→")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.mastery.offset + 24 < count {
                                this.mastery.offset += 24;
                                cx.notify();
                            }
                        })),
                ),
        );
        for (index, e) in entries.into_iter().skip(offset).take(24).enumerate() {
            let item = e.item.identity.clone();
            let owned = item.id.clone();
            let detail = item.id.clone();
            let entry = e.clone();
            root =
                root.child(
                    panel(t)
                        .p_3()
                        .gap_2()
                        .child(
                            div()
                                .text_lg()
                                .text_color(rgb(t.accent))
                                .child(e.item.identity.name.clone()),
                        )
                        .child(format!(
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
                        ))
                        .when(e.item.gilding && !e.gilded, |r| {
                            r.child(
                                div()
                                    .text_xs()
                                    .child("Требуется подтверждение золочения; XP пока 0."),
                            )
                        })
                        .when(!e.item.active, |r| {
                            r.child(div().text_xs().child(
                                "Предмет отсутствует в текущем каталоге; сохранена история.",
                            ))
                        })
                        .child(
                            div()
                                .flex()
                                .gap_2()
                                .flex_wrap()
                                .child(
                                    button(t, false)
                                        .id(("mastery-detail", index))
                                        .text_xs()
                                        .child("Карточка →")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.open_full_item(detail.clone(), cx)
                                        })),
                                )
                                .child(
                                    button(t, false)
                                        .id(("mastery-owned", index))
                                        .text_xs()
                                        .child("В коллекцию →")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.mastery.open = false;
                                            this.open_owned(owned.clone(), cx);
                                        })),
                                )
                                .child(
                                    button(t, false)
                                        .id(("mastery-goal", index))
                                        .text_xs()
                                        .child("В цели →")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.add_goal(item.clone(), cx)
                                        })),
                                )
                                .child(
                                    button(t, true)
                                        .id(("mastery-record", index))
                                        .text_xs()
                                        .child("История XP")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.edit_mastery(entry.clone(), cx)
                                        })),
                                ),
                        ),
                );
        }
        if count == 0 {
            root = root.child("Нет предметов по выбранным условиям.");
        }
        root
    }
}
