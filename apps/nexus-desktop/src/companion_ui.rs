//! Local question-led Cephalon.
use crate::{
    Nexus,
    design_ui::{button, heading, panel, primary},
    i18n::choose,
    planner_ui::planner_item_label,
};
use gpui::{Context, Div, div, prelude::*, px, rgb};
use nexus_data_sync::{
    Command,
    companion::{Answer, Query},
    live::now,
};
use nexus_domain::{
    companion::{self, Evidence},
    editor_comparison::Key,
};
use nexus_glass::{THEMES, Theme};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Mode {
    #[default]
    Idle,
    Acquire,
    Relics,
    Now,
    Build,
}
#[derive(Default)]
pub(crate) struct State {
    mode: Mode,
    pub generation: u64,
    pub busy: bool,
    pub answer: Option<Result<Answer, String>>,
}
fn hint(t: Theme, text: impl Into<String>) -> Div {
    div()
        .text_sm()
        .text_color(rgb(t.muted))
        .line_height(px(20.))
        .child(text.into())
}
fn title(text: impl Into<String>) -> Div {
    div()
        .text_size(px(20.))
        .line_height(px(28.))
        .child(text.into())
}
fn question(text: &str) -> (Mode, String) {
    let text = text.trim().trim_end_matches('?').trim();
    let lower = text.to_lowercase();
    for prefix in [
        "как получить ",
        "где добыть ",
        "где найти ",
        "how to get ",
        "where to farm ",
        "where to get ",
    ] {
        if lower.starts_with(prefix) {
            return (Mode::Acquire, text[prefix.len()..].trim().to_owned());
        }
    }
    if lower.contains("реликви") || lower.contains("relic") {
        return (Mode::Relics, String::new());
    }
    if lower.contains("билд") || lower.contains("конфигураци") || lower.contains("build")
    {
        return (Mode::Build, String::new());
    }
    if lower.contains("что делать") || lower.contains("сейчас") || lower.contains("what now")
    {
        return (Mode::Now, String::new());
    }
    (Mode::Acquire, text.to_owned())
}
fn age(at: i64) -> String {
    format!(
        "{} {} {}",
        choose("Снимок:", "Snapshot:"),
        now().saturating_sub(at).max(0) / 60,
        choose("мин назад", "min ago")
    )
}
fn evidence_text(e: Evidence<'_>) -> String {
    match e {
        Evidence::Node { node, access } => format!(
            "{} · {} · {} · {}",
            node.node,
            node.area,
            node.mode,
            if access == nexus_domain::farm::Access::Open {
                choose("доступ открыт", "marked open")
            } else {
                choose("доступ не отмечен", "access unmarked")
            }
        ),
        Evidence::Region { area, .. } => format!(
            "{}: {area}",
            choose("Регион по каталогу", "Catalogue region")
        ),
        Evidence::SteelPath => choose(
            "Для Стального пути источник не подтверждён.",
            "Steel Path source not verified.",
        )
        .into(),
        Evidence::Details => choose("Подробности в карточке предмета.", "See item details.").into(),
    }
}
impl Nexus {
    fn companion_mode(&mut self, mode: Mode, cx: &mut Context<Self>) {
        self.companion.generation += 1;
        self.companion.mode = mode;
        self.companion.answer = None;
        self.companion.busy = false;
        if mode == Mode::Relics {
            self.companion_request(Query::Relics, cx);
        }
        cx.notify();
    }
    fn companion_request(&mut self, query: Query, cx: &mut Context<Self>) {
        self.companion.generation += 1;
        self.companion.answer = None;
        self.companion.busy = true;
        if self
            .core
            .commands
            .send(Command::Companion {
                generation: self.companion.generation,
                query,
                platform: self.live.platform,
                crossplay: self.live.crossplay,
            })
            .is_err()
        {
            self.companion.busy = false;
            self.companion.answer = Some(Err(choose(
                "Локальная база недоступна",
                "Local database unavailable",
            )
            .into()));
        }
        cx.notify();
    }
    pub(crate) fn companion_submit(&mut self, cx: &mut Context<Self>) {
        let q = self.companion_query.read(cx).text().to_owned();
        if q.trim().is_empty() {
            return;
        }
        let (mode, term) = question(&q);
        self.companion_mode(mode, cx);
        if mode == Mode::Acquire && !term.is_empty() {
            self.companion_request(Query::Search(term), cx);
        }
    }
    pub(crate) fn companion_preview(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let modes = [
            (
                Mode::Acquire,
                choose("Как получить предмет?", "How do I get an item?"),
            ),
            (
                Mode::Relics,
                choose("Какую реликвию открыть?", "Which relic should I open?"),
            ),
            (
                Mode::Now,
                choose("Что делать сейчас?", "What should I do now?"),
            ),
            (
                Mode::Build,
                choose("Сравнить мои билды", "Compare my builds"),
            ),
        ];
        let mut shortcuts = div().flex().flex_wrap().gap_2();
        for (i, (mode, label)) in modes.into_iter().enumerate() {
            shortcuts = shortcuts.child(
                button(t, self.companion.mode == mode)
                    .id(("cephalon-mode", i))
                    .tab_index(0)
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| this.companion_mode(mode, cx))),
            );
        }
        let mut root=div().w_full().flex().flex_col().gap_4()
            .child(heading(t,"Cephalon",choose("Локальный помощник Тэнно","Your local Tenno assistant")))
            .child(panel(t).gap_3().child(title(choose("Чем помочь?","How can I help?")))
            .child(div().flex().items_center().gap_2().child(div().flex_1().min_w_0().child(self.companion_query.clone()))
            .child(primary(t).id("cephalon-ask").tab_index(0).child(choose("Спросить","Ask")).on_click(cx.listener(|this,_,_,cx|this.companion_submit(cx)))))
            .child(shortcuts)
            .child(hint(t,choose("Четыре поддерживаемых сценария. Вопросы не отправляются в сеть; ответы строятся по локальной коллекции и сохранённым данным.","Four supported workflows. Questions stay offline; answers use local collection and cached data."))));
        if self.companion.busy {
            return root.child(panel(t).child(hint(
                t,
                choose("Проверяю локальные данные…", "Checking local records…"),
            )));
        }
        if let Some(result) = &self.companion.answer {
            root=root.child(match result {
                Err(e)=>panel(t).child(title(choose("Не удалось ответить","Could not answer"))).child(hint(t,e.clone())),
                Ok(Answer::Choices(items))=>{
                    let mut p=panel(t).gap_2().child(title(choose("Уточни предмет","Choose the item")));
                    if items.is_empty(){p=p.child(hint(t,choose("Нет совпадений. Попробуй точное название на русском или английском.","No matches. Try an exact Russian or English name.")));}
                    for item in items {
                        let id=item.item.id.clone();
                        p=p.child(button(t,false).id(format!("cephalon-item-{id}")).tab_index(0)
                        .child(format!("{} · {}",item.label(crate::i18n::is_english()),crate::core_ui::category_name(&item.item.category)))
                        .on_click(cx.listener(move|this,_,_,cx|this.companion_request(Query::Target(id.clone()),cx))));
                    } p
                },
                Ok(Answer::Target(a))=>{
                    let view=&a.view;
                    let mut p=panel(t).gap_3().child(title(format!("{} {}",choose("Как получить:","How to obtain:"),crate::core_ui::name(&a.item))));
                    if let Some(goal)=view.plan.goals.iter().find(|g|g.goal.id==a.goal) {
                        if !goal.issues.is_empty(){p=p.child(hint(t,choose("Рецепт неполный: расчёт отсутствующих компонентов ненадёжен.","Recipe incomplete; missing components cannot be reliably calculated.")));}
                        else {
                            p=p.child(hint(t,format!("×{} · {}",goal.goal.quantity,choose("с учётом отмеченной коллекции и резервов других целей","uses recorded collection and existing goal reserves"))));
                            let missing:Vec<_>=goal.needs.iter().filter(|n|n.leaf&&n.missing>0).collect();
                            if missing.is_empty(){p=p.child(title(choose("По сохранённому учёту всё необходимое есть.","Recorded requirements are covered.")));}
                            for (i,n) in missing.iter().take(12).enumerate() {
                                let id=n.id.clone();
                                let source=if let Some(s)=view.planner_sources.get(&n.id).and_then(|v|v.first()) {
                                    let probability=s.chance.map(|v|format!(" · {v:.2}% ({})",choose("по таблице источника","source table"))).unwrap_or_default();
                                    let stamp=view.planner_source_times.get(&n.id).map(|(at,_)|format!(" · {}",age(*at))).unwrap_or_default();
                                    format!("{} · {}{}{}",s.location,s.detail,probability,stamp)
                                } else {evidence_text(companion::evidence(&n.id,&view.farm,&self.farm.constraints,false))};
                                p=p.child(div().flex().items_center().gap_3().child(div().flex_1().min_w_0().child(format!("{} ×{}",planner_item_label(view,&n.id),n.missing)).child(hint(t,source)))
                                .when(n.id!=nexus_database::profile::CREDITS,|row|row.child(button(t,false).id(("cephalon-part",i)).child(choose("Источники","Sources")).on_click(cx.listener(move|this,_,_,cx|this.open_full_item(id.clone(),cx))))));
                            }
                            if missing.len()>12{p=p.child(hint(t,format!("{} {}",choose("Ещё компонентов:","More components:"),missing.len()-12)));}
                        }
                    }
                    if let Some((price,at))=a.price{p=p.child(hint(t,format!("Market · {price:.1} Pt · {} · {}",choose("медиана онлайн-продавцов","online sellers median"),age(at))));}
                    else {p=p.child(hint(t,choose("Сохранённой цены покупки нет. Можно проверить в Market.","No cached purchase price. Check Market.")));}
                    let id=a.item.id.clone(); let mut actions=div().flex().flex_wrap().gap_2().child(button(t,false).id("cephalon-target-detail").child(choose("Карточка предмета","Item details")).on_click(cx.listener(move|this,_,_,cx|this.open_full_item(id.clone(),cx))));
                    if let Some(market)=&a.market {let market=market.clone(); actions=actions.child(button(t,false).id("cephalon-target-market").child("Market").on_click(cx.listener(move|this,_,_,cx|this.market_open(market.clone(),cx))));}
                    p.child(actions).child(hint(t,choose("Расчёт ознакомительный. Цель не добавлена, ресурсы не списаны.","Preview only. No goal added and no resources consumed.")))
                },
                Ok(Answer::Relics{rows,considered,total,incomplete})=>{
                    let mut p=panel(t).gap_3().child(title(choose("Реликвии из твоей коллекции","Relics from your collection")))
                    .child(hint(t,format!("{} {considered}/{total} · {} {incomplete} · {}",choose("Проверено","Checked"),choose("неполных таблиц:","incomplete tables:"),choose("одиночный заход; сначала шанс на недостающую деталь цели","solo opening; ranked by chance of a missing goal reward first"))));
                    if rows.is_empty(){p=p.child(hint(t,choose("Нет отмеченных доступных реликвий с полной таблицей. Добавь их в коллекцию.","No recorded available relics with complete rewards. Add them in Collection.")));}
                    for (i,r) in rows.iter().take(12).enumerate(){
                        let id=r.item.id.clone();
                        let pt=r.platinum.map(|v|format!("{v:.1} Pt")).unwrap_or_else(||choose("Pt: неполные цены","Pt: incomplete prices").into());
                        let dc=r.ducats.map(|v|format!("{v:.1} {}",choose("дукатов","ducats"))).unwrap_or_else(||choose("дукаты: нет полной оценки","ducats: incomplete").into());
                        let stamp=r.quote_at.filter(|_|r.platinum.is_some()).map(|at|format!(" · {}",age(at))).unwrap_or_default();
                        p=p.child(div().flex().items_center().gap_3().child(div().flex_1().min_w_0().child(format!("{} ×{}",crate::core_ui::name(&r.item),r.owned)).child(hint(t,format!("{} {:.1}% · {pt} · {dc}{stamp}",choose("Для целей:","Goal reward:"),r.goal_chance*100.))))
                        .child(button(t,false).id(("cephalon-relic",i)).child(choose("Открыть","Open")).on_click(cx.listener(move|this,_,_,cx|this.open_relic_from_map(id.clone(),cx)))));
                    }
                    p.child(hint(t,choose("Pt и дукаты — ожидаемое среднее при известных всех наградах, не гарантированный доход.","Pt and ducats are expected means only with complete reward values, not guaranteed income.")))
                }
            });
        } else {
            root = match self.companion.mode {
                Mode::Now => root.child(self.companion_next(cx)),
                Mode::Build => root.child(self.companion_builds(cx)),
                Mode::Acquire => root.child(hint(
                    t,
                    choose(
                        "Напиши название предмета, например «Нова Прайм» или «Nova Prime».",
                        "Enter an item name, e.g. Nova Prime.",
                    ),
                )),
                _ => root,
            };
        }
        root
    }
    fn companion_next(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let p = panel(t)
            .gap_3()
            .child(title(choose("Следующее действие", "Next action")));
        let Some(view) = self.profile.view.as_ref() else {
            return p.child(hint(
                t,
                choose("Дождись загрузки профиля.", "Wait for the local profile."),
            ));
        };
        if let Some(job) =
            companion::ready_jobs(view.profile.foundry.as_deref().unwrap_or(&[]), now()).first()
        {
            return p
                .child(title(crate::i18n::text(&job.name)))
                .child(hint(
                    t,
                    choose(
                        "Таймер кузницы завершён. Проверь готовность в игре.",
                        "Foundry timer has elapsed. Confirm in game.",
                    ),
                ))
                .child(
                    primary(t)
                        .id("cephalon-ready")
                        .child(choose("Кузница", "Foundry"))
                        .on_click(cx.listener(|this, _, _, cx| this.open_ready_foundry(cx))),
                );
        }
        if let Some(m) = companion::missing(
            &view.plan,
            &view.farm,
            &self.farm.constraints,
            self.farm.steel_path,
        )
        .first()
        {
            let id = m.id.to_owned();
            return p
                .child(title(format!(
                    "{} ×{}",
                    planner_item_label(view, &id),
                    m.quantity
                )))
                .child(hint(
                    t,
                    choose(
                        "Недостающий компонент активной цели.",
                        "Missing component of an active goal.",
                    ),
                ))
                .child(hint(t, evidence_text(m.evidence.clone())))
                .child(
                    button(t, false)
                        .id("cephalon-next-item")
                        .child(choose("Где добыть", "Where to get"))
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.open_full_item(id.clone(), cx)),
                        ),
                );
        }
        p.child(hint(t,choose("Нет подтверждённого срочного действия по твоим целям. Выбери цель или посмотри активные события.","No verified urgent action for your goals. Pick a target or review active events."))).child(div().flex().gap_2().child(button(t,false).id("cephalon-next-goal").child(choose("Планировщик","Planner")).on_click(cx.listener(|this,_,_,cx|this.open_farm_routes(cx)))).child(button(t,false).id("cephalon-next-world").child(choose("Мир","World")).on_click(cx.listener(|this,_,_,cx|this.navigate(3,cx)))))
    }
    fn companion_builds(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let mut p=panel(t).gap_3().child(title(choose("Выбери конфигурации одного предмета","Select builds for the same item"))).child(hint(t,choose("Сравнение использует реальный расчёт конструктора. Разные варианты и режимы атаки не смешиваются.","Uses actual builder calculations; variants and attack modes are not mixed.")));
        for draft in self.editor.saved.iter().take(25) {
            let mut list = div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(format!(
                    "{} · {}",
                    draft.title,
                    crate::core_ui::name(&draft.item)
                ));
            for (index, c) in draft.configs.iter().enumerate() {
                let id = draft.id.clone();
                let key = Key::from_draft(draft, index);
                list = list.child(
                    button(t, self.editor.compare_selection.contains(&key))
                        .id(format!("cephalon-build-{id}-{index}"))
                        .child(c["label"].as_str().unwrap_or("—").to_owned())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.toggle_saved_comparison(&id, index, cx)
                        })),
                );
            }
            p = p.child(list);
        }
        if self.editor.saved.is_empty() {
            p = p.child(hint(
                t,
                choose(
                    "Сохрани хотя бы две конфигурации в конструкторе.",
                    "Save at least two configurations in the builder.",
                ),
            ));
        }
        if self.editor.saved.len() > 25 {
            p = p.child(hint(
                t,
                choose(
                    "Показано 25 билдов. Полный список в конструкторе.",
                    "Showing 25 builds. Full list in the builder.",
                ),
            ));
        }
        p.child(self.build_compare_panel(cx))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn supported_questions_route_locally() {
        assert!(question("Как получить Нова Прайм?") == (Mode::Acquire, "Нова Прайм".into()));
        assert!(question("Какую реликвию выгоднее открыть?").0 == Mode::Relics);
        assert!(question("Что делать сейчас?").0 == Mode::Now);
        assert!(question("Почему мой билд слабее?").0 == Mode::Build);
    }
}
