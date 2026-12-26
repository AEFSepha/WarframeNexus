//! Local question-led Cephalon.
use crate::{
    Nexus,
    design_ui::{accessible_button, button, heading, panel, primary},
    i18n::choose,
    planner_ui::planner_item_label,
};
use gpui::{Context, Div, div, prelude::*, px, rgb};
use nexus_data_sync::{
    Command,
    companion::{Answer, Query, Target, TargetRelics, compare_relics},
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
    RelicTarget,
    Now,
    Build,
}
#[derive(Default)]
pub(crate) struct State {
    mode: Mode,
    pub generation: u64,
    pub busy: bool,
    pub answer: Option<Result<Answer, String>>,
    request: Option<Query>,
    request_context: Option<(usize, bool, Option<i64>)>,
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
// Localized Warframe relic labels omit refinement. Keep the exact source
// quality visible on each result, so differently refined copies cannot look
// like identical recommendations. Do not invent a quality for unknown relics.
fn companion_relic_title(item: &nexus_domain::catalog::CatalogItem, english: bool) -> String {
    if english || item.name_ru.is_empty() {
        return item.name.clone();
    }
    let quality = nexus_domain::Refinement::ALL
        .into_iter()
        .find(|quality| item.name.ends_with(&format!(" {}", quality.label())));
    match quality {
        Some(quality) if !item.name_ru.ends_with(quality.label()) => {
            format!("{} · {}", item.name_ru, quality.label())
        }
        _ => item.name_ru.clone(),
    }
}

// Use only an exact identity + matching English reward label from the active
// catalogue when the reward snapshot lacks a localized display annotation.
// This cannot turn a crafted component/other variant into its blueprint.
fn companion_reward_title(
    reward: &nexus_domain::relic::Reward,
    english: bool,
    lookup: impl Fn(&str) -> Option<(String, String)>,
) -> String {
    if !english
        && reward.name_ru.as_ref().is_none_or(|name| name.is_empty())
        && let Some((ru, en)) = lookup(&reward.id)
        && en == reward.name
        && !ru.is_empty()
    {
        return ru;
    }
    reward.display_name(english)
}

fn question(text: &str) -> (Mode, String) {
    let text = text.trim().trim_end_matches(['?', '!', '.']).trim();
    let lower = text.to_lowercase();
    // A named relic target always takes precedence over personal goals.
    // Generic questions (no named target) keep the collection workflow.
    let relic_question = lower.contains("реликви") || lower.contains("relic");
    if relic_question {
        for prefix in [
            "из какой реликвии выпадает ",
            "из каких реликвий выпадает ",
            "в какой реликвии находится ",
            "в каких реликвиях находится ",
            "в каких реликвиях есть ",
            "which relics contain ",
            "which relic contains ",
            "what relics contain ",
            "what relic contains ",
            "which relic gives ",
            "which relics give ",
            "what relic gives ",
            "what relic drops ",
            "which relic drops ",
            "which relics drop ",
        ] {
            if lower.starts_with(prefix) {
                return (
                    Mode::RelicTarget,
                    text.get(prefix.len()..).unwrap_or("").trim().to_owned(),
                );
            }
        }
        let asks = [
            "какую реликви",
            "какие реликви",
            "какая реликви",
            "какой реликви",
            "каких реликви",
            "which relic",
            "what relic",
            "open relic",
            "из какой реликвии",
            "из каких реликвий",
            "в какой реликвии",
            "в каких реликвиях",
        ]
        .iter()
        .any(|prefix| lower.contains(prefix));
        if asks {
            for delimiter in [
                " для ",
                " чтобы получить ",
                " на ",
                " for ",
                " to get ",
                " to obtain ",
            ] {
                if let Some(at) = lower.find(delimiter) {
                    let term = text.get(at + delimiter.len()..).unwrap_or("").trim();
                    // These are goal-based generic formulations, not item names.
                    if matches!(
                        nexus_domain::catalog::normalize(term).as_str(),
                        "моей цели"
                            | "моей текущей цели"
                            | "моих целей"
                            | "текущей цели"
                            | "активной цели"
                            | "my goal"
                            | "my goals"
                            | "my current goal"
                            | "my active goal"
                    ) {
                        return (Mode::Relics, String::new());
                    }
                    return (Mode::RelicTarget, term.to_owned());
                }
            }
            if [" для", " for", " чтобы получить", " to get"]
                .iter()
                .any(|suffix| lower.ends_with(suffix))
            {
                return (Mode::RelicTarget, String::new());
            }
            // Bare "Какие реликвии Эквинокса?" and less common target
            // wording must not silently become the currently active goal.
            let words: Vec<_> = text.split_whitespace().collect();
            if let Some(at) = words.iter().position(|word| {
                let w = word.to_lowercase();
                w.starts_with("реликви") || w.starts_with("реликвий") || w.starts_with("relic")
            }) {
                let tail = words[at + 1..].join(" ");
                let normalized = nexus_domain::catalog::normalize(&tail);
                let generic = [
                    "",
                    "открыть",
                    "лучше открыть",
                    "выгоднее открыть",
                    "открыть выгоднее",
                    "открыть сейчас",
                    "лучше",
                    "выгоднее",
                    "из коллекции",
                    "открыть из коллекции",
                    "открыть из моей коллекции",
                    "открыть сегодня",
                    "should i open",
                    "should i open now",
                    "to open",
                    "to open now",
                    "are best",
                    "is best",
                    "should i open from my collection",
                    "are worth opening",
                ]
                .contains(&normalized.as_str());
                if !generic {
                    let mut term = tail.as_str();
                    for prefix in [
                        "содержит ",
                        "содержат ",
                        "выпадает ",
                        "дает ",
                        "даёт ",
                        "открыть ",
                        "contains ",
                        "contain ",
                        "drops ",
                        "drop ",
                        "gives ",
                        "give ",
                    ] {
                        if term.to_lowercase().starts_with(prefix) {
                            term = term.get(prefix.len()..).unwrap_or("").trim();
                            break;
                        }
                    }
                    return (Mode::RelicTarget, term.to_owned());
                }
                return (Mode::Relics, String::new());
            }
        }
    }
    for prefix in [
        "как получить ",
        "как добыть ",
        "где фармить ",
        "где купить ",
        "как собрать ",
        "где добыть ",
        "где найти ",
        "how to get ",
        "where to farm ",
        "where to get ",
        "how do i get ",
        "where can i get ",
        "where can i farm ",
    ] {
        if lower.starts_with(prefix) {
            let term = text[prefix.len()..].trim();
            let trimmed = [" сейчас", " now"]
                .iter()
                .find_map(|suffix| term.strip_suffix(suffix))
                .unwrap_or(term);
            return (Mode::Acquire, trimmed.trim().to_owned());
        }
    }
    if [
        "какую реликви",
        "какие реликви",
        "which relic",
        "what relic",
        "open relic",
    ]
    .iter()
    .any(|prefix| lower.contains(prefix))
        || matches!(lower.as_str(), "реликвии" | "relics")
    {
        return (Mode::Relics, String::new());
    }
    if lower.contains("билд") || lower.contains("конфигураци") || lower.contains("build")
    {
        return (Mode::Build, String::new());
    }
    if lower.contains("что делать")
        || matches!(
            lower.as_str(),
            "сейчас" | "что дальше" | "следующая цель" | "next goal"
        )
        || lower.contains("what now")
        || lower.contains("what should i do")
        || lower.contains("what to do")
    {
        return (Mode::Now, String::new());
    }
    (Mode::Acquire, text.to_owned())
}
fn answer_revision(answer: &Answer) -> Option<i64> {
    match answer {
        Answer::Target(a) => Some(a.view.profile.revision),
        Answer::Relics { revision, .. } => Some(*revision),
        Answer::Choices(_) | Answer::RelicChoices(_) => None,
        Answer::TargetRelics(answer) => Some(answer.revision),
    }
}
fn stale_reply(
    answer: &Answer,
    current_revision: Option<i64>,
    profile_busy: bool,
    request_context: Option<(usize, bool, Option<i64>)>,
    current_context: (usize, bool, Option<i64>),
) -> bool {
    let profile_dependent = answer_revision(answer).is_some();
    let revision_changed = answer_revision(answer)
        .zip(current_revision)
        .is_some_and(|(a, b)| a != b);
    let context_changed = request_context.is_some_and(|old| old != current_context);
    (profile_dependent && (revision_changed || profile_busy)) || context_changed
}
fn freshness(at: i64, ttl: i64) -> &'static str {
    if companion::fresh(at, now(), ttl) {
        choose("свежий снимок", "fresh snapshot")
    } else {
        choose(
            "устаревший снимок; проверь перед действием",
            "stale snapshot; verify before acting",
        )
    }
}
fn age(at: i64) -> String {
    format!(
        "{} {}",
        choose("Снимок:", "Snapshot:"),
        crate::live_ui::age(at)
    )
}
fn area_label(value: &str) -> &str {
    if crate::i18n::is_english() {
        value
    } else {
        crate::live_ui::world_ru_planet(value).unwrap_or(value)
    }
}
fn access_label(access: nexus_domain::farm::Access) -> &'static str {
    if access == nexus_domain::farm::Access::Open {
        choose("доступ открыт", "marked open")
    } else {
        choose("доступ не отмечен", "access unmarked")
    }
}
fn evidence_text(e: Evidence<'_>) -> String {
    match e {
        Evidence::Node { node, access } => format!(
            "{} · {} · {} · {}",
            node.node,
            area_label(&node.area),
            if crate::i18n::is_english() {
                node.mode.as_str()
            } else {
                crate::live_ui::world_ru_word(&node.mode).unwrap_or(&node.mode)
            },
            access_label(access)
        ),
        Evidence::Region { area, access } => format!(
            "{}: {} · {}",
            choose(
                "Регион по каталогу (не точная локация)",
                "Catalogue region (not exact mission)"
            ),
            area_label(area),
            access_label(access)
        ),
        Evidence::SteelPath => choose(
            "Для Стального пути источник не подтверждён.",
            "Steel Path source not verified.",
        )
        .into(),
        Evidence::Details => choose(
            "Проверь способы получения в карточке предмета.",
            "Check acquisition methods in item details.",
        )
        .into(),
    }
}
fn evidence_rows(t: Theme, options: Vec<Evidence<'_>>, at: Option<i64>) -> Div {
    let mut root = div().flex().flex_col().gap_1();
    if options.len() > 1 {
        root = root.child(hint(
            t,
            choose(
                "Сначала отмеченный доступ, затем предпочтительный режим; не по скорости фарма.",
                "Marked access first, then preferred mode; not farming speed.",
            ),
        ));
    }
    for (i, option) in options.into_iter().enumerate() {
        root = root.child(hint(
            t,
            format!(
                "{}: {}",
                if i == 0 {
                    choose("Источник", "Source")
                } else {
                    choose("Альтернатива", "Alternative")
                },
                evidence_text(option)
            ),
        ));
    }
    if let Some(at) = at {
        root = root.child(hint(
            t,
            format!(
                "{} · {} · {}",
                choose(
                    "Сохранённые таблицы наград DE / WFCD",
                    "Cached DE / WFCD reward tables"
                ),
                age(at),
                freshness(at, companion::TABLE_TTL)
            ),
        ));
    }
    root
}
impl Nexus {
    fn companion_mode(&mut self, mode: Mode, cx: &mut Context<Self>) {
        self.companion.generation += 1;
        self.companion.mode = mode;
        self.companion.answer = None;
        self.companion.request = None;
        self.companion.request_context = None;
        self.companion.busy = false;
        if mode == Mode::Relics {
            self.companion_request(Query::Relics, cx);
        }
        cx.notify();
    }
    fn companion_request(&mut self, query: Query, cx: &mut Context<Self>) {
        self.companion.generation += 1;
        if matches!(&query, Query::Target(_) | Query::Goal(_)) {
            self.companion.mode = Mode::Acquire;
        } else if matches!(&query, Query::RelicSearch(_) | Query::RelicTarget(_)) {
            self.companion.mode = Mode::RelicTarget;
        }
        self.companion.answer = None;
        self.companion.request = Some(query.clone());
        self.companion.request_context = Some((
            self.live.platform,
            self.live.crossplay,
            self.core.stats.last_sync,
        ));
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
            self.companion.answer = Some(Err("Local database unavailable".into()));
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
        } else if mode == Mode::RelicTarget {
            self.companion_request(Query::RelicSearch(term), cx);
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
                accessible_button(
                    t,
                    self.companion.mode == mode
                        || (mode == Mode::Relics && self.companion.mode == Mode::RelicTarget),
                    ("cephalon-mode", i),
                    label,
                )
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| this.companion_mode(mode, cx))),
            );
        }
        let mut root=div().w_full().flex().flex_col().gap_4()
            .child(heading(t,"Cephalon",choose("Локальный помощник Тэнно","Your local Tenno assistant")))
            .child(panel(t).gap_3().child(title(choose("Поиск по локальной базе","Search local data")))
            .child(div().flex().items_center().gap_2().child(div().flex_1().min_w_0().child(self.companion_query.clone()))
            .child(primary(t).id("cephalon-ask").role(gpui::Role::Button).aria_label(choose("Спросить","Ask")).child(choose("Спросить","Ask")).on_click(cx.listener(|this,_,_,cx|this.companion_submit(cx)))))
            .child(shortcuts)
            .child(hint(t,choose("Выбери один из четырёх сценариев. Ответы строятся по локальной коллекции и сохранённым данным; вопросы не отправляются в сеть.","Choose one of four workflows. Questions stay offline; answers use local collection and cached data."))));
        if self.companion.busy {
            return root.child(panel(t).child(hint(
                t,
                choose("Проверяю локальные данные…", "Checking local records…"),
            )));
        }
        if let Some(result) = &self.companion.answer {
            if let Ok(answer) = result
                && stale_reply(
                    answer,
                    self.profile.view.as_ref().map(|v| v.profile.revision),
                    self.profile.busy,
                    self.companion.request_context,
                    (
                        self.live.platform,
                        self.live.crossplay,
                        self.core.stats.last_sync,
                    ),
                )
            {
                return root.child(panel(t).gap_2().child(title(choose("Данные изменились","Data changed")))
                    .child(hint(t,choose("Профиль, каталог или параметры Market изменились после расчёта. Старые рекомендации скрыты; обнови ответ.","Profile, catalogue or Marketplace context changed after calculation. Old recommendations are hidden; refresh the answer.")))
                    .child(primary(t).id("cephalon-answer-refresh").child(choose("Пересчитать","Recalculate")).on_click(cx.listener(|this,_,_,cx|{if let Some(query)=this.companion.request.clone(){this.companion_request(query,cx);}}))));
            }
            root=root.child(match result {
                Err(e)=>panel(t).child(title(choose("Не удалось ответить","Could not answer"))).child(hint(t,if e == "Local database unavailable" { choose("Локальная база недоступна","Local database unavailable").to_owned() } else { e.clone() })),
                Ok(Answer::Choices(items)) | Ok(Answer::RelicChoices(items))=>{
                    let for_relics = matches!(result, Ok(Answer::RelicChoices(_)));
                    let mut p=panel(t).gap_2().child(title(if for_relics {choose("Для какого предмета нужна реликвия?","Which item is the relic for?")} else {choose("Уточни предмет","Choose the item")})).child(hint(t,choose("Точное совпадение выше, похожие названия ниже.","Exact matches first, similar names below.")));
                    if items.is_empty(){p=p.child(hint(t,choose("Нет совпадений. Попробуй точное название на русском или английском.","No matches. Try an exact Russian or English name.")));}
                    for item in items {
                        let id=item.item.id.clone();
                        p=p.child(accessible_button(t,false,gpui::SharedString::from(format!("cephalon-item-{id}")),item.label(crate::i18n::is_english()))
                            .justify_start().child(div().flex().flex_col().gap_1().min_w_0().child(div().text_sm().child(item.label(crate::i18n::is_english()))).child(hint(t,format!("{} · {}",crate::core_ui::category_name(&item.item.category),if item.exact {choose("Совпадение по названию","Name match")} else {choose("Похожий результат","Suggested match")}))))
                            .on_click(cx.listener(move|this,_,_,cx|this.companion_request(if for_relics {Query::RelicTarget(id.clone())} else {Query::Target(id.clone())},cx))));
                    } p
                },
                Ok(Answer::Target(a))=>self.companion_target(a,cx),
                Ok(Answer::TargetRelics(a))=>self.companion_target_relics(a,cx),
                Ok(answer @ Answer::Relics{..})=>self.companion_relic_list(answer,cx),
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
    fn companion_target(&self, a: &Target, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let view = &a.view;
        let id = a.item.id.clone();
        let mut p=panel(t).gap_3()
            .child(div().flex().items_center().gap_3().child(self.item_image(&id,72.)).child(div().flex().flex_col().gap_1().min_w_0().child(hint(t,choose("Выбранный предмет","Selected item"))).child(title(crate::core_ui::name(&a.item))).child(hint(t,format!("{} {}",choose("Профиль, ревизия:","Profile revision:"),view.profile.revision)))))
            .child(hint(t,if a.hypothetical {choose("Предварительный расчёт одного предмета после существующих целей. Ничего не добавлено в профиль.","One-item preview allocated after existing goals. Nothing is added to the profile.")} else {choose("Расчёт выбранной активной цели с учётом её количества и резервов более приоритетных целей.","Selected active goal, respecting its quantity and higher-priority reservations.")}));
        if let Some(goal) = view.plan.goals.iter().find(|g| g.goal.id == a.goal) {
            p = p.child(title(format!(
                "{} ×{}",
                choose("Требуется", "Required"),
                goal.goal.quantity
            )));
            let alternatives = view
                .plan
                .goals
                .iter()
                .filter(|g| {
                    g.goal.item_id == a.item.id
                        && g.goal.id != a.goal
                        && g.goal.active
                        && !g.goal.completed
                })
                .collect::<Vec<_>>();
            if !alternatives.is_empty() {
                let mut row = div().flex().flex_wrap().gap_2().items_center().child(hint(
                    t,
                    choose(
                        "Другие цели того же предмета:",
                        "Other goals for the same item:",
                    ),
                ));
                for g in alternatives {
                    let goal_id = g.goal.id;
                    row = row.child(
                        accessible_button(
                            t,
                            false,
                            gpui::SharedString::from(format!("cephalon-goal-{goal_id}")),
                            format!("{} #{goal_id}", choose("Цель", "Goal")),
                        )
                        .child(format!("#{} · ×{}", goal_id, g.goal.quantity))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.companion_request(Query::Goal(goal_id), cx)
                        })),
                    );
                }
                p = p.child(row);
            }
            if !goal.issues.is_empty() {
                p=p.child(title(choose("Рецепт не подтверждён полностью","Recipe not fully verified"))).child(hint(t,choose("Расчёт отсутствующих компонентов скрыт, чтобы не предложить неверный маршрут.","Missing components are withheld to avoid an incorrect route.")));
            } else {
                let missing = companion::goal_missing(goal);
                if missing.is_empty() {
                    p=p.child(title(choose("По локальному учёту требования покрыты","Recorded requirements are covered"))).child(hint(t,choose("Проверь фактическое наличие материалов и промежуточный крафт в игре.","Verify actual materials and any intermediate crafting in the game.")));
                }
                for (i, (part, quantity)) in missing.iter().take(12).enumerate() {
                    let part_id = (*part).to_owned();
                    let options = companion::evidence_options(
                        part,
                        &view.farm,
                        &self.farm.constraints,
                        self.farm.steel_path,
                    );
                    let primary = options.first().cloned().unwrap_or(Evidence::Details);
                    let source = if *part == nexus_database::profile::CREDITS {
                        choose(
                            "Кредиты — отдельное требование, не предмет для поиска на карте.",
                            "Credits are a separate requirement, not a chart item.",
                        )
                        .to_owned()
                    } else if matches!(primary, Evidence::Details) && !self.farm.steel_path {
                        if let Some(g) = view.planner_resource_guidance.get(*part) {
                            format!(
                                "{}: {}",
                                choose(
                                    "Справка каталога (проверь доступ)",
                                    "Catalogue guidance (check access)"
                                ),
                                crate::acquisition_ui::guidance_text(g)
                            )
                        } else if let Some(row) =
                            view.planner_sources.get(*part).and_then(|v| v.first())
                        {
                            let time = view.planner_source_times.get(*part);
                            let probability = row
                                .chance
                                .map(|v| {
                                    format!(
                                        " · {v:.2}% ({})",
                                        crate::acquisition_ui::source_scope(row)
                                    )
                                })
                                .unwrap_or_default();
                            let stamp = time
                                .map(|(at, legacy)| {
                                    format!(
                                        " · {} · {}{}",
                                        age(*at),
                                        freshness(*at, companion::TABLE_TTL),
                                        if *legacy {
                                            choose(" · прежняя таблица", " · legacy table")
                                        } else {
                                            ""
                                        }
                                    )
                                })
                                .unwrap_or_else(|| {
                                    choose(
                                        " · справка без текущего снимка",
                                        " · reference without current snapshot",
                                    )
                                    .into()
                                });
                            format!(
                                "{}: {} · {}{probability}{stamp}",
                                choose(
                                    "Источник для проверки, не маршрут",
                                    "Source to check, not a route"
                                ),
                                crate::acquisition_ui::source_location(row),
                                crate::acquisition_ui::source_detail(row)
                            )
                        } else {
                            evidence_text(primary)
                        }
                    } else {
                        evidence_text(primary)
                    };
                    p = p.child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .py_2()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(div().text_sm().child(format!(
                                        "{} ×{}",
                                        planner_item_label(view, part),
                                        quantity
                                    )))
                                    .child(hint(t, source))
                                    .when(
                                        i == 0
                                            && *part != nexus_database::profile::CREDITS
                                            && matches!(
                                                options.first(),
                                                Some(
                                                    Evidence::Node { .. } | Evidence::Region { .. }
                                                )
                                            ),
                                        |col| {
                                            col.child(evidence_rows(
                                                t,
                                                options,
                                                view.farm.fetched_at,
                                            ))
                                        },
                                    ),
                            )
                            .when(*part != nexus_database::profile::CREDITS, |row| {
                                row.child(
                                    button(t, false)
                                        .id(("cephalon-part", i))
                                        .child(choose("Источники", "Sources"))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.open_full_item(part_id.clone(), cx);
                                            this.core.detail_tab = 1;
                                        })),
                                )
                            }),
                    );
                }
                if missing.len() > 12 {
                    p = p.child(hint(
                        t,
                        format!(
                            "{} {}",
                            choose("Ещё требований:", "More requirements:"),
                            missing.len() - 12
                        ),
                    ));
                }
                if missing
                    .iter()
                    .any(|(id, _)| *id != nexus_database::profile::CREDITS)
                {
                    p = p.child(self.companion_routes(view, goal, cx));
                }
            }
        } else {
            p = p.child(hint(
                t,
                choose(
                    "Цель исчезла из расчёта. Обнови ответ.",
                    "Goal no longer in the calculation. Refresh the answer.",
                ),
            ));
        }
        if let Some((price, at)) = a.price {
            p = p.child(hint(
                t,
                format!(
                    "Market · {price:.1} Pt · {} · {} · {}",
                    choose(
                        "медиана цен продавцов в сохранённых ордерах",
                        "seller asking-price median in cached orders"
                    ),
                    age(at),
                    freshness(at, companion::MARKET_TTL)
                ),
            ));
        } else {
            p = p.child(hint(
                t,
                choose(
                    "Нет сохранённой цены покупки точного предмета. Можно проверить Market.",
                    "No cached purchase price for the exact item. Check Market.",
                ),
            ));
        }
        if let Some(vault) = self.prime_vault_item_panel(&a.item, cx) {
            p = p.child(vault);
        }
        let mut actions = div().flex().flex_wrap().gap_2().child(
            button(t, false)
                .id("cephalon-target-detail")
                .child(choose("Карточка предмета", "Item details"))
                .on_click(cx.listener(move |this, _, _, cx| this.open_full_item(id.clone(), cx))),
        );
        if !a.hypothetical {
            let goal = a.goal;
            actions = actions.child(
                button(t, false)
                    .id("cephalon-target-goal")
                    .child(choose("Открыть цель", "Open goal"))
                    .on_click(cx.listener(move |this, _, _, cx| this.open_planner_goal(goal, cx))),
            );
        }
        if let Some(market) = &a.market {
            let market = market.clone();
            actions = actions.child(
                button(t, false)
                    .id("cephalon-target-market")
                    .child("Market")
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.market_open(market.clone(), cx)),
                    ),
            );
        }
        p.child(actions).child(hint(
            t,
            choose(
                "Расчёт только для чтения. Заявки и содержимое коллекции не меняются.",
                "Read-only calculation. Goals and collection are unchanged.",
            ),
        ))
    }
    fn companion_target_relics(&self, answer: &TargetRelics, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let id = answer.item.id.clone();
        let name = crate::core_ui::name(&answer.item).to_owned();
        let mut p = panel(t)
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(self.item_image(&id, 56.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(title(format!(
                                "{}: {name}",
                                choose("Реликвии для предмета", "Relics for item")
                            )))
                            .child(hint(
                                t,
                                choose(
                                    "Только этот предмет и подтверждённые компоненты его рецепта.",
                                    "Only this item and its verified recipe components.",
                                ),
                            )),
                    ),
            )
            .child(hint(
                t,
                format!(
                    "{} {} · {} {}",
                    choose("Проверено реликвий:", "Relics checked:"),
                    answer.checked,
                    choose("Неполные таблицы:", "Incomplete tables:"),
                    answer.incomplete
                ),
            ));
        if answer.truncated {
            p = p.child(hint(
                t,
                choose(
                    "Каталог превышает лимит проверки; результаты могут быть неполными.",
                    "Catalogue exceeds the search limit; results may be incomplete.",
                ),
            ));
        }
        if answer.rows.is_empty() {
            p=p.child(title(choose("Подходящие реликвии не найдены","No matching relics")))
                .child(hint(t,choose("В проверенных таблицах нет наград для этого предмета или его собственных компонентов. Другую версию предмета не подставляю. Посмотри обычные способы добычи в карточке.","The checked tables have no verified reward for this item or its own components. No other variant was substituted. See normal acquisition in item details.")))
                .child(primary(t).id("cephalon-target-acquisition").child(choose("Где добыть предмет","Where to get item"))
                    .on_click(cx.listener(move |this,_,_,cx| {this.open_full_item(id.clone(),cx);this.core.detail_tab=1;cx.notify();})));
            return p;
        }
        p=p.child(hint(t,choose("Свободные реликвии из коллекции выше, затем шанс за один заход. Наличие в каталоге не означает, что реликвия сейчас добывается.","Free relics from your collection first, then chance per opening. Catalogue entries can be vaulted.")));
        for row in answer.rows.iter().take(12) {
            let relic_id = row.item.id.clone();
            let mut labels = div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_sm()
                        .child(companion_relic_title(&row.item, crate::i18n::is_english())),
                )
                .child(hint(
                    t,
                    format!(
                        "{} · {} {:.1}%",
                        if row.owned > 0 {
                            format!("{} ×{}", choose("Можно открыть", "Free to open"), row.owned)
                        } else {
                            choose("Нет свободных экземпляров", "No free copies").into()
                        },
                        choose("Шанс подходящей награды:", "Chance of matching reward:"),
                        row.chance * 100.
                    ),
                ));
            for (reward, blueprint) in &row.rewards {
                labels = labels.child(hint(
                    t,
                    format!(
                        "{} · {:.1}%{}",
                        companion_reward_title(
                            reward,
                            crate::i18n::is_english(),
                            crate::i18n::item_labels
                        ),
                        reward.chance * 100.,
                        if *blueprint {
                            choose(
                                " · затем изготовить компонент",
                                " · craft component afterward",
                            )
                        } else {
                            ""
                        }
                    ),
                ));
            }
            p = p.child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .items_center()
                    .py_2()
                    .child(self.item_image(&relic_id, 40.))
                    .child(div().flex_1().min_w_0().child(labels))
                    .child(
                        button(t, false)
                            .id(format!("cephalon-target-relic-{relic_id}"))
                            .text_xs()
                            .child(choose("Карточка реликвии", "Relic details"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_relic_from_map(relic_id.clone(), cx)
                            })),
                    ),
            );
        }
        if answer.rows.len() > 12 {
            p = p.child(hint(
                t,
                format!(
                    "{} 12/{}",
                    choose("Показано лучших вариантов:", "Top options shown:"),
                    answer.rows.len()
                ),
            ));
        }
        p.child(
            button(t, false)
                .id("cephalon-target-acquisition")
                .text_xs()
                .child(choose(
                    "Все способы получения предмета",
                    "All item acquisition methods",
                ))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.open_full_item(id.clone(), cx);
                    this.core.detail_tab = 1;
                    cx.notify();
                })),
        )
    }
    fn companion_relic_list(&self, answer: &Answer, cx: &mut Context<Self>) -> Div {
        let Answer::Relics {
            rows,
            considered,
            total,
            incomplete,
            revision,
            priority_goal: priority,
            excluded,
        } = answer
        else {
            return div();
        };
        let t = THEMES[self.theme];
        let mut p=panel(t).gap_3().child(title(choose("Реликвии из твоей коллекции","Relics from your collection")))
            .child(hint(t,format!("{} {considered}/{total} · {} {incomplete} · {} {excluded} · {} {revision}",choose("Проверено","Checked"),choose("неполных таблиц:","incomplete tables:"),choose("типов целиком занято резервом:","types fully reserved:"),choose("ревизия профиля:","profile revision:"))))
            .child(hint(t,choose("Один заход. Сначала шанс награды для приоритетной цели, затем для всех активных подтверждённых целей. Из цен учитывается только свежая полная оценка Pt, затем дукаты.","One opening. Priority-goal reward chance first, all verified active goals second. Prices rank only complete fresh Pt estimates, then ducats.")));
        if let Some((goal, id, name)) = priority.as_ref() {
            p = p.child(title(format!(
                "{}: {}",
                choose("Приоритетная цель", "Priority goal"),
                crate::i18n::item_label(id, name)
            )));
            let goal = *goal;
            p = p.child(
                button(t, false)
                    .id("cephalon-relic-priority")
                    .child(choose("Открыть расчёт цели", "Open goal calculation"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.companion_request(Query::Goal(goal), cx)
                    })),
            );
        } else {
            p=p.child(hint(t,choose("Нет подтверждённых недостающих предметов активной цели. Сравнение по доступным ценам/дукатам.","No verified missing item in an active goal. Comparison uses available prices and ducats.")));
        }
        if rows.is_empty() {
            p=p.child(hint(t,choose("Нет незаблокированных и незарезервированных реликвий с полной таблицей. Проверь коллекцию.","No unlocked, unreserved relics with complete rewards. Check collection.")));
        }
        let mut ordered = rows.iter().collect::<Vec<_>>();
        let current = now();
        ordered.sort_by(|a, b| compare_relics(a, b, current));
        for (i, r) in ordered.into_iter().take(12).enumerate() {
            let id = r.item.id.clone();
            let pt = r
                .platinum
                .map(|v| format!("{v:.1} Pt"))
                .unwrap_or_else(|| choose("Pt: неполные цены", "Pt: incomplete prices").into());
            let dc = r
                .ducats
                .map(|v| format!("{v:.1} {}", choose("дукатов", "ducats")))
                .unwrap_or_else(|| {
                    choose("дукаты: нет полной оценки", "ducats: incomplete").into()
                });
            let stamp = r
                .quote_at
                .filter(|_| r.platinum.is_some())
                .map(|at| format!(" · {} · {}", age(at), freshness(at, companion::MARKET_TTL)))
                .unwrap_or_default();
            let chance = if priority.is_some() {
                format!(
                    "{} {:.1}% · {} {:.1}%",
                    choose("Для приоритетной цели:", "Priority goal:"),
                    r.priority_chance * 100.,
                    choose("для всех целей:", "all goals:"),
                    r.goal_chance * 100.
                )
            } else {
                choose(
                    "Активной цели для сравнения нет",
                    "No active goal to compare",
                )
                .into()
            };
            let blueprint = (r.blueprint_chance > 0.).then(|| {
                format!(
                    "{} {:.1}%",
                    choose(
                        "В т. ч. чертёж компонента (ещё нужно изготовить):",
                        "Including component blueprint (must still craft):"
                    ),
                    r.blueprint_chance * 100.
                )
            });
            p = p.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_3()
                    .py_2()
                    .child(self.item_image(&id, 40.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_sm().child(format!(
                                "{} ×{}",
                                companion_relic_title(&r.item, crate::i18n::is_english()),
                                r.owned
                            )))
                            .child(hint(t, chance))
                            .child(hint(t, format!("{pt} · {dc}{stamp}")))
                            .when_some(blueprint, |col, text| col.child(hint(t, text))),
                    )
                    .child(
                        button(t, false)
                            .id(("cephalon-relic", i))
                            .child(choose("Открыть карточку", "Open card"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_relic_from_map(id.clone(), cx)
                            })),
                    ),
            );
        }
        if rows.len() > 12 {
            p = p.child(hint(
                t,
                format!(
                    "{} 12/{}",
                    choose(
                        "Показано лучших по описанным условиям:",
                        "Top rows under the stated criteria:"
                    ),
                    rows.len()
                ),
            ));
        }
        p.child(hint(t,choose("Pt — среднее по ценам продавцов при известных всех наградах, не гарантированный доход. Уже имеющиеся выведенные из ротации реликвии можно открыть.","Pt is an expected mean of seller asking prices only with complete reward values, not guaranteed profit. Already-owned vaulted relics remain usable.")))
    }

    /// One goal, distinct routes from the same verified farm engine as Planner.
    /// No ranking by time or by incomparable percentages.
    fn companion_routes(
        &self,
        view: &nexus_domain::profile::ProfileView,
        goal: &nexus_domain::profile::GoalPlan,
        cx: &mut Context<Self>,
    ) -> Div {
        use nexus_domain::farm::{MAX_STOPS, Reason};
        let t = THEMES[self.theme];
        let mut p = div().flex().flex_col().gap_2().child(
            div()
                .text_lg()
                .child(choose("Маршруты для цели", "Routes for this goal")),
        );
        let Some(suggestions) = companion::goal_routes(
            goal,
            &view.farm,
            &self.farm.constraints,
            self.farm.steel_path,
        ) else {
            return p.child(hint(
                t,
                choose(
                    "Маршрут не подтверждён для текущего режима или неполного рецепта.",
                    "No verified route for the current difficulty or incomplete recipe.",
                ),
            ));
        };
        p = p.child(hint(t, match view.farm.fetched_at {
            Some(at) => format!("{} · {} · {} · {}", choose("Таблицы DE / WFCD и каталог", "DE / WFCD tables and catalogue"), age(at), crate::i18n::local_datetime(at),freshness(at,companion::TABLE_TTL)),
            None => choose("Нет снимка таблиц; только подтверждённая справка каталога без точного шанса.", "No reward-table snapshot; verified catalogue guidance only, without exact drop rates.").to_owned(),
        }))
        .child(hint(t, choose(
            "Сравниваем число недостающих типов предметов, подтверждённые награды и отмеченный доступ. Это не рейтинг по времени или шансу добычи.",
            "Compares missing item types, verified rewards and marked access. Not a ranking of farming time or drop probability.",
        )));
        if suggestions.bounded {
            p = p.child(hint(t, choose("Выбор ограничен проверенными кандидатами; это не полный перебор всех миссий.", "Selection is bounded to verified candidates; not an exhaustive mission search.")));
        }
        if suggestions.routes.is_empty() {
            return p.child(hint(t, if suggestions.blocked > 0 {
                choose("Подтверждённые источники исключены текущими отметками доступа. Проверь доступность на карте.", "Verified sources are excluded by current access marks. Check access on the chart.")
            } else {
                choose("Нет маршрутных источников по сохранённой таблице. Проверь карточки компонентов.", "No route sources in the cached table. Check component acquisition cards.")
            }));
        }
        for (index, route) in suggestions.routes.iter().take(3).enumerate() {
            let why = match route.reason {
                Reason::Overlap => choose("Больше общих типов", "More shared item types"),
                Reason::ExactRewards => {
                    choose("Больше точных строк наград", "More exact reward rows")
                }
                Reason::PreferredMode => choose("Предпочитаемый режим", "Preferred mission mode"),
                Reason::Alternative => {
                    choose("Другой подтверждённый источник", "Distinct verified source")
                }
            };
            let mut row = panel(t)
                .p_2()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .justify_between()
                        .gap_1()
                        .child(
                            div()
                                .text_sm()
                                .text_color(rgb(t.accent))
                                .child(if index == 0 {
                                    choose("Основной маршрут", "Primary route")
                                } else {
                                    choose("Альтернатива", "Alternative")
                                }),
                        )
                        .child(div().text_xs().text_color(rgb(t.muted)).child(format!(
                            "{} {}/{}",
                            choose("Покрыто типов:", "Types covered:"),
                            route.covered.len(),
                            route.covered.len() + route.uncovered.len()
                        ))),
                )
                .child(hint(t, why));
            for (stop_index, stop) in route.stops.iter().take(MAX_STOPS).enumerate() {
                let key = index * MAX_STOPS + stop_index;
                let label = if let Some(node) = &stop.node {
                    evidence_text(Evidence::Node {
                        node,
                        access: stop.access(&self.farm.constraints),
                    })
                } else {
                    evidence_text(Evidence::Region {
                        area: &stop.area,
                        access: stop.access(&self.farm.constraints),
                    })
                };
                let names = stop
                    .ids()
                    .iter()
                    .take(3)
                    .map(|id| planner_item_label(view, id))
                    .collect::<Vec<_>>()
                    .join(" · ");
                let extra = stop.ids().len().saturating_sub(3);
                let items = if extra > 0 {
                    format!("{names} +{extra}")
                } else {
                    names
                };
                let mut line = div().flex().flex_wrap().items_center().gap_2().child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().text_sm().child(label))
                        .child(hint(t, items)),
                );
                if let Some(id) = stop.node.as_ref().and_then(|node| node.node_id.clone()) {
                    line = line.child(
                        button(t, false)
                            .id(("cephalon-route-node", key))
                            .tab_index(0)
                            .child(choose("Узел на карте", "Map node"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_star_chart_node(id.clone(), cx)
                            })),
                    );
                } else if let Some(id) = stop.regions.iter().next().cloned() {
                    line = line.child(
                        button(t, false)
                            .id(("cephalon-route-resource", key))
                            .tab_index(0)
                            .child(choose("Ресурс", "Resource"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_full_item(id.clone(), cx);
                                this.core.detail_tab = 1;
                            })),
                    );
                }
                row = row.child(line);
            }
            p = p.child(row);
        }
        p
    }

    fn companion_next(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let p = panel(t)
            .gap_3()
            .child(title(choose("Следующее действие", "Next action")));
        if self.profile.busy {
            return p.child(hint(
                t,
                choose(
                    "Профиль обновляется. Дождись актуального расчёта.",
                    "Profile is being updated. Wait for the current calculation.",
                ),
            ));
        }
        let Some(view) = self.profile.view.as_ref() else {
            return p.child(hint(
                t,
                choose("Дождись загрузки профиля.", "Wait for the local profile."),
            ));
        };
        let ready = companion::ready_jobs(view.profile.foundry.as_deref().unwrap_or(&[]), now());
        let mut p = p;
        if let Some(job) = ready.first() {
            p = p
                .child(title(crate::i18n::item_label(&job.item_id, &job.name)))
                .child(hint(
                    t,
                    format!(
                        "{} · {}",
                        choose("Завершено таймеров", "Elapsed timers"),
                        ready.len()
                    ),
                ))
                .child(hint(
                    t,
                    choose(
                        "Сначала проверь предмет в игре. Nexus не подтверждает получение.",
                        "Check in game first. Nexus does not confirm collection.",
                    ),
                ))
                .child(
                    primary(t)
                        .id("cephalon-ready")
                        .tab_index(0)
                        .child(choose("Проверить кузницу", "Check Foundry"))
                        .on_click(cx.listener(|this, _, _, cx| this.open_ready_foundry(cx))),
                );
        }
        let missing = companion::missing(
            &view.plan,
            &view.farm,
            &self.farm.constraints,
            self.farm.steel_path,
        );
        if let Some(m) = missing.first() {
            let id = m.id.to_owned();
            let goal_plan = view.plan.goals.iter().find(|g| g.goal.id == m.goal_id);
            let goal = goal_plan
                .map(|g| planner_item_label(view, &g.goal.item_id))
                .unwrap_or_else(|| "—".into());
            let goal_id = m.goal_id;
            p = p
                .child(title(if ready.is_empty() {
                    choose("Следующий компонент цели", "Next goal component")
                } else {
                    choose("После проверки кузницы", "After checking Foundry")
                }))
                .child(title(format!(
                    "{} ×{}",
                    planner_item_label(view, &id),
                    m.quantity
                )))
                .child(hint(
                    t,
                    format!(
                        "{}: {} · {}",
                        choose("Приоритетная цель", "Priority goal"),
                        goal,
                        choose("количество для этой цели", "quantity for this goal")
                    ),
                ))
                .child(evidence_rows(
                    t,
                    companion::evidence_options(
                        &id,
                        &view.farm,
                        &self.farm.constraints,
                        self.farm.steel_path,
                    ),
                    view.farm.fetched_at,
                ))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_2()
                        .child(
                            button(t, false)
                                .tab_index(0)
                                .id("cephalon-next-item")
                                .child(choose("Где добыть", "Where to get"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_full_item(id.clone(), cx);
                                    this.core.detail_tab = 1;
                                })),
                        )
                        .child(
                            button(t, false)
                                .tab_index(0)
                                .id("cephalon-next-plan")
                                .child(choose("Открыть цель", "Open goal"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_planner_goal(goal_id, cx)
                                })),
                        ),
                );
            if let Some(goal_plan) = goal_plan {
                p = p.child(self.companion_routes(view, goal_plan, cx));
            }
            if let Some(other) = missing.get(1) {
                let other_id = other.id.to_owned();
                p = p
                    .child(hint(
                        t,
                        format!(
                            "{}: {} ×{}",
                            choose("Другой компонент", "Another component"),
                            planner_item_label(view, &other_id),
                            other.quantity
                        ),
                    ))
                    .child(
                        button(t, false)
                            .id("cephalon-next-other")
                            .tab_index(0)
                            .child(choose("Проверить источник", "Check source"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_full_item(other_id.clone(), cx);
                                this.core.detail_tab = 1;
                            })),
                    );
            }
            return p;
        }
        if let Some(goal) = companion::active_goals(&view.plan).into_iter().find(|g| {
            g.issues.is_empty()
                && companion::goal_missing(g).is_empty()
                && g.needs.first().is_some_and(|n| n.missing > 0)
        }) {
            let id = goal.goal.id;
            return p.child(title(choose("План цели покрыт","Goal plan covered"))).child(hint(t,planner_item_label(view,&goal.goal.item_id))).child(hint(t,choose("По расчёту отсутствующих конечных материалов нет. Проверь промежуточный крафт и реальное состояние кузницы.","No missing leaf materials are recorded. Check intermediate crafting and actual Foundry state."))).child(button(t,false).id("cephalon-covered-goal").child(choose("Расчёт цели","Goal calculation")).on_click(cx.listener(move|this,_,_,cx|this.companion_request(Query::Goal(id),cx))));
        }
        let broken = companion::active_goals(&view.plan)
            .into_iter()
            .filter(|g| !g.issues.is_empty())
            .count();
        if broken > 0 {
            p = p.child(hint(
                t,
                format!(
                    "{} {broken}. {}",
                    choose(
                        "Целей с неполным рецептом:",
                        "Goals with incomplete recipes:"
                    ),
                    choose(
                        "Они исключены из рекомендаций.",
                        "They are excluded from recommendations."
                    )
                ),
            ));
        }
        if !ready.is_empty() {
            return p;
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
    fn exact_relic_refinement_and_verified_reward_translation_are_visible() {
        let item = |name: &str| nexus_domain::catalog::CatalogItem {
            id: "relic".into(),
            name: name.into(),
            name_ru: "Реликвия Лит C1".into(),
            category: "Relics".into(),
            description: String::new(),
            description_ru: String::new(),
            data: serde_json::json!({}),
        };
        assert_eq!(
            companion_relic_title(&item("Lith C1 Intact"), false),
            "Реликвия Лит C1 · Intact"
        );
        assert_eq!(
            companion_relic_title(&item("Lith C1 Radiant"), false),
            "Реликвия Лит C1 · Radiant"
        );
        assert_eq!(
            companion_relic_title(&item("Lith C1 Radiant"), true),
            "Lith C1 Radiant"
        );
        assert_eq!(
            companion_relic_title(&item("Unknown relic"), false),
            "Реликвия Лит C1"
        );
        let reward = nexus_domain::relic::Reward {
            id: "/NovaPrimeHelmetBlueprint".into(),
            name: "Nova Prime Neuroptics Blueprint".into(),
            name_ru: None,
            art_id: None,
            chance: 0.25,
            rarity: "Common".into(),
            market_id: None,
        };
        let lookup = |id: &str| {
            (id == "/NovaPrimeHelmetBlueprint").then(|| {
                (
                    "Нова Прайм — Нейрооптика (чертёж)".into(),
                    "Nova Prime Neuroptics Blueprint".into(),
                )
            })
        };
        assert_eq!(
            companion_reward_title(&reward, false, lookup),
            "Нова Прайм — Нейрооптика (чертёж)"
        );
        assert_eq!(companion_reward_title(&reward, true, lookup), reward.name);
        assert!(
            companion_reward_title(&reward, false, |_| Some((
                "Нейрооптика".into(),
                "Neuroptics".into()
            )))
            .contains("(ориг.)")
        );
    }
    #[test]
    fn supported_questions_route_locally() {
        assert!(question("Как получить Нова Прайм?") == (Mode::Acquire, "Нова Прайм".into()));
        assert!(
            question("Какую реликвию открыть для Эквинокса?")
                == (Mode::RelicTarget, "Эквинокса".into())
        );
        assert!(
            question("Какие реликвии нужны для Новы Прайм?")
                == (Mode::RelicTarget, "Новы Прайм".into())
        );
        assert!(
            question("Which relic should I open for Nova Prime?")
                == (Mode::RelicTarget, "Nova Prime".into())
        );
        assert!(question("Which relics contain Equinox?") == (Mode::RelicTarget, "Equinox".into()));
        assert!(question("Какую реликвию открыть для моей цели?").0 == Mode::Relics);
        assert!(question("Какую реликвию открыть для?") == (Mode::RelicTarget, String::new()));
        assert!(question("Какие реликвии Эквинокса?") == (Mode::RelicTarget, "Эквинокса".into()));
        assert!(
            question("Какая реликвия содержит Нову Прайм?")
                == (Mode::RelicTarget, "Нову Прайм".into())
        );
        assert!(question("Какая реликвия лучше?").0 == Mode::Relics);
        assert!(question("Какую реликвию выгоднее открыть?").0 == Mode::Relics);
        assert!(question("Что делать сейчас?").0 == Mode::Now);
        assert!(question("What should I do now?").0 == Mode::Now);
        assert!(question("Lith A1 Relic") == (Mode::Acquire, "Lith A1 Relic".into()));
        assert!(question("Почему мой билд слабее?").0 == Mode::Build);
        assert!(question("Где фармить Нова Прайм сейчас?") == (Mode::Acquire, "Нова Прайм".into()));
        assert!(question("How do I get Nova Prime now?") == (Mode::Acquire, "Nova Prime".into()));
    }
    #[test]
    fn old_reply_is_not_actionable_after_profile_or_context_change() {
        let a = Answer::Relics {
            rows: vec![],
            considered: 0,
            total: 0,
            incomplete: 0,
            revision: 7,
            priority_goal: None,
            excluded: 0,
        };
        let request = Some((0, false, Some(100)));
        let same = (0, false, Some(100));
        assert!(!stale_reply(&a, Some(7), false, request, same));
        assert!(stale_reply(&a, Some(8), false, request, same));
        assert!(stale_reply(&a, Some(7), true, request, same));
        assert!(stale_reply(
            &a,
            Some(7),
            false,
            request,
            (1, false, Some(100))
        ));
        assert!(stale_reply(
            &a,
            Some(7),
            false,
            request,
            (0, false, Some(101))
        ));
    }
}
