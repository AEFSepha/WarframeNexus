use crate::Nexus;
use crate::design_ui::button;
use crate::i18n::child as tr;
use gpui::{Context, Div, div, prelude::*, px, rgb, rgba};
use nexus_domain::{acquisition, catalog::CatalogItem};
use nexus_glass::THEMES;
/// UI localization for factual acquisition rows. Original node and enemy names
/// are not guessed; only known planet/mission labels and roll context are localized.
pub(crate) fn source_location(row: &acquisition::Source) -> String {
    use crate::i18n::is_english;
    if is_english() {
        return row
            .location
            .replace(" · ротация ", " · rotation ")
            .replace(" · событие", " · event");
    }
    let mut location = row.location.clone();
    if let Some((planet, rest)) = row.location.split_once('/')
        && let Some(local) = crate::live_ui::world_ru_planet(planet)
    {
        location = format!("{local}/{rest}");
    }
    if let Some(start) = location.find(" (")
        && let Some(end) = location[start + 2..].find(')')
    {
        let from = start + 2;
        let to = from + end;
        if let Some(local) = crate::live_ui::world_ru_word(&location[from..to]) {
            location.replace_range(from..to, local);
        }
    }
    location
        .replace("Level ", "Уровень ")
        .replace("Orb Vallis Bounty", "заказ Долины Сфер")
        .replace("Cetus Bounty", "заказ Цетуса")
        .replace("Cambion Drift Bounty", "заказ Камбионского Дрейфа")
        .replace("Rotation ", "ротация ")
}

pub(crate) fn source_detail(row: &acquisition::Source) -> String {
    if !crate::i18n::is_english()
        && (row.detail.starts_with("Stage ") || row.detail.starts_with("Final Stage"))
    {
        return row
            .detail
            .replace("Final Stage", "Финальный этап")
            .replace("Stage ", "Этап ")
            .replace(" of ", " из ")
            .replace(" and ", " и ");
    }
    crate::i18n::text(&row.detail)
}

pub(crate) fn source_scope(row: &acquisition::Source) -> &'static str {
    use crate::i18n::choose;
    use acquisition::SourceScope::*;
    match row.scope {
        RewardRoll => choose(
            "Шанс награды в указанной ротации/этапе",
            "Reward chance for the stated rotation/stage",
        ),
        SourceRoll => choose(
            "Шанс из указанного источника (не шанс его появления)",
            "Chance from this source, not its spawn chance",
        ),
        MultipleSourceRolls => choose(
            "Несколько выпадений; шанс хотя бы одного не опубликован",
            "Multiple rolls; probability of at least one drop not published",
        ),
        CatalogueReward => choose(
            "Сохранённая таблица: ротация/этап",
            "Cached catalogue: rotation/stage",
        ),
        Vendor => choose(
            "Покупка, не случайное выпадение",
            "Purchase, not a random drop",
        ),
        Catalogue => choose(
            "Справка каталога; актуальность и тип выпадения отдельно не подтверждены",
            "Catalogue reference; availability and roll type not independently confirmed",
        ),
    }
}

pub(crate) fn resource_chance(row: &acquisition::Source) -> String {
    use crate::i18n::choose;
    if let Some(chance) = row.chance {
        if row.scope == acquisition::SourceScope::SourceRoll && chance > 0. && chance < 100. {
            // WFCD's source-table percentages are rounded; do not imply
            // extra significant digits beyond the downloaded source.
            return format!("≈ {}", acquisition::percent(Some(chance)));
        }
        acquisition::percent(Some(chance))
    } else {
        choose("Не указан", "Not stated").into()
    }
}

pub(crate) fn guidance_text(guidance: &acquisition::ResourceGuidance) -> String {
    if crate::i18n::is_english() {
        guidance.english.clone()
    } else if let Some(ru) = &guidance.russian {
        ru.clone()
    } else {
        format!("{} · EN (ориг.)", guidance.english)
    }
}
/// Reward rows may only contain a source label. Bind a localized label to
/// a unique recipe child of this exact item (or its verified parent links),
/// never to global fuzzy matches on similarly named components.
fn exact_reward_label(
    item: &CatalogItem,
    reward: &str,
    labels: impl Fn(&str) -> Option<(String, String)>,
) -> Option<String> {
    let normalize = nexus_domain::catalog::normalize;
    let key = normalize(reward);
    // An official exact recipe/blueprint label outranks synthetic parent/part
    // strings. Crafted aliases must not create a second conflicting candidate.
    if let (Some(en), Some(ru)) = (
        item.data["_officialRecipeLabelEn"].as_str(),
        item.data["_officialRecipeLabelRu"].as_str(),
    ) && key == normalize(en)
        && !ru.is_empty()
    {
        return Some(ru.to_owned());
    }
    let mut exact = std::collections::BTreeMap::<String, String>::new();
    let mut add = |id: &str, en: &str, ru: &str| {
        if !ru.is_empty() && key == normalize(en) {
            exact.entry(id.to_owned()).or_insert_with(|| ru.to_owned());
        }
    };
    if let Some(id) = item.data["_recipeBlueprintId"].as_str()
        && let Some((ru, en)) = labels(id)
    {
        add(id, &en, &ru);
    }
    for child in item.data["components"].as_array().into_iter().flatten() {
        if let Some(id) = child["uniqueName"].as_str()
            && (child["_recipeBlueprint"] == true || child["_officialRecipeLabelEn"].is_string())
        {
            if let (Some(en), Some(ru)) = (
                child["_officialRecipeLabelEn"].as_str(),
                child["_officialRecipeLabelRu"].as_str(),
            ) {
                add(id, en, ru);
            }
            if let Some((ru, en)) = labels(id) {
                add(id, &en, &ru);
            }
        }
        if let (Some(id), Some(en), Some(ru)) = (
            child["_recipeBlueprintId"].as_str(),
            child["_recipeBlueprintLabelEn"].as_str(),
            child["_recipeBlueprintLabelRu"].as_str(),
        ) {
            add(id, en, ru);
        }
    }
    if exact.len() == 1 {
        return exact.into_values().next();
    }
    if exact.len() > 1 {
        return None;
    }
    if key == normalize(&item.name) && !item.name_ru.is_empty() {
        return Some(item.name_ru.clone());
    }
    let mut matched = Vec::new();
    let mut test = |id: &str, parent_en: &str, parent_ru: &str, part_en: &str, part_ru: &str| {
        if part_en.is_empty() || parent_en.is_empty() || parent_ru.is_empty() {
            return;
        }
        let direct = if normalize(part_en).starts_with(&normalize(parent_en)) {
            part_en.to_owned()
        } else {
            format!("{parent_en} {part_en}")
        };
        let translated_part = if part_ru.is_empty() && part_en == "Blueprint" {
            "Чертёж"
        } else {
            part_ru
        };
        if translated_part.is_empty() {
            return;
        }
        let base = format!("{parent_ru} · {translated_part}");
        if key == normalize(&direct) {
            matched.push((id.to_owned(), base));
        } else if part_en != "Blueprint" && key == normalize(&format!("{direct} Blueprint")) {
            matched.push((id.to_owned(), format!("{base} · чертёж")));
        }
    };
    if let Some(components) = item.data["components"].as_array() {
        for child in components {
            if let Some(id) = child["uniqueName"].as_str()
                && let Some((ru, en)) = labels(id)
            {
                test(id, &item.name, &item.name_ru, &en, &ru);
            }
        }
    }
    // A component page uses the catalogue-provided exact parent relationship.
    if let Some(parents) = item.data["parentUniqueNames"].as_array() {
        for parent in parents.iter().filter_map(|value| value.as_str()) {
            if let Some((ru, en)) = labels(parent) {
                test(&item.id, &en, &ru, &item.name, &item.name_ru);
            }
        }
    }
    matched.sort_unstable();
    matched.dedup();
    (matched.len() == 1).then(|| matched.remove(0).1)
}

fn acquisition_reward_label(item: &CatalogItem, reward: &str) -> String {
    if crate::i18n::is_english() || item.category == "Relics" {
        return reward.into();
    }
    exact_reward_label(item, reward, crate::i18n::item_labels).unwrap_or_else(|| {
        if reward.chars().any(|c| matches!(c, 'А'..='я' | 'Ё' | 'ё')) {
            reward.into()
        } else {
            format!("{reward} · EN (ориг.)")
        }
    })
}

/// Keep the actual reward and chance context together. Never merge unrelated
/// rolls or infer that a recorded source is currently available in the game.
fn grouped_sources(rows: &[acquisition::Source]) -> Vec<Vec<&acquisition::Source>> {
    let mut groups: Vec<Vec<&acquisition::Source>> = Vec::new();
    for row in rows {
        if let Some(group) = groups
            .iter_mut()
            .find(|group| group[0].reward == row.reward && group[0].scope == row.scope)
        {
            group.push(row);
        } else {
            groups.push(vec![row]);
        }
    }
    groups
}
const SOURCE_PAGE_SIZE: usize = 45;

fn source_page(total: usize, requested: usize, full: bool) -> (usize, usize, usize, usize) {
    let size = if full { SOURCE_PAGE_SIZE } else { 5 };
    let pages = total.div_ceil(size).max(1);
    let page = requested.min(pages - 1);
    let start = page * size;
    (page, pages, start, (start + size).min(total))
}

impl Nexus {
    fn acquisition_pager(
        &self,
        item: &CatalogItem,
        page: usize,
        pages: usize,
        bottom: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        use crate::i18n::choose;
        let t = THEMES[self.theme];
        let mut row = div().flex().flex_wrap().gap_2().items_center();
        let id = item.id.clone();
        let before = page.saturating_sub(1);
        let after = (page + 1).min(pages - 1);
        row = row.child(if page > 0 {
            button(t, false)
                .id(("source-prev", bottom as usize))
                .text_xs()
                .child(choose("← Предыдущие", "← Previous"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.core.acquisition_page = Some((id.clone(), before));
                    this.core.full_scroll.set_offset(Default::default());
                    cx.notify();
                }))
        } else {
            button(t, false)
                .id(("source-prev", bottom as usize))
                .opacity(0.42)
                .tab_stop(false)
                .text_xs()
                .child(choose("← Предыдущие", "← Previous"))
        });
        row = row.child(div().text_xs().text_color(rgb(t.muted)).child(format!(
            "{} / {}",
            page + 1,
            pages
        )));
        let id = item.id.clone();
        row.child(if page + 1 < pages {
            button(t, false)
                .id(("source-next", bottom as usize))
                .text_xs()
                .child(choose("Следующие →", "Next →"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.core.acquisition_page = Some((id.clone(), after));
                    this.core.full_scroll.set_offset(Default::default());
                    cx.notify();
                }))
        } else {
            button(t, false)
                .id(("source-next", bottom as usize))
                .opacity(0.42)
                .tab_stop(false)
                .text_xs()
                .child(choose("Следующие →", "Next →"))
        })
    }

    pub(crate) fn acquisition_panel(
        &self,
        item: &CatalogItem,
        full: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = THEMES[self.theme];
        let mut rows = acquisition::sources(&item.data);
        let is_relic = item.category == "Relics";
        if is_relic
            && let Some((exact, intact)) = acquisition::relic_aliases(&item.name)
            && exact != intact
        {
            // Keep this priority even for a separately enriched Library card.
            let exact = acquisition::key(&exact);
            rows.sort_by_key(|row| acquisition::key(&row.reward) != exact);
        }
        let guidance = acquisition::item_guidance(item);
        let mut panel = div()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .border_1()
            .border_color(rgba(t.border))
            .rounded_lg()
            .child(
                div()
                    .text_lg()
                    .line_height(gpui::px(24.))
                    .text_color(rgb(t.accent))
                    .child(crate::i18n::choose("Где добыть", "Where to get")),
            );
        if is_relic {
            use crate::i18n::choose;
            if let Some((exact, intact)) = acquisition::relic_aliases(&item.name) {
                if exact != intact {
                    let cost = if item.name.ends_with("Exceptional") {
                        25
                    } else if item.name.ends_with("Flawless") {
                        50
                    } else {
                        100
                    };
                    panel = panel.child(div().text_sm().child(format!("{} {cost}. {}", choose(
                        "Можно получить базовую реликвию Intact и улучшить её за Отголоски Бездны:",
                        "You can obtain the base Intact relic and refine it for Void Traces:"
                    ), choose("Шансы базовой реликвии не являются шансами прямого выпадения улучшенной.", "Base relic chances are not direct refined drop chances."))));
                }
                if item.data["vaulted"] == true {
                    panel = panel.child(div().text_sm().text_color(rgb(t.accent)).child(choose(
                        "В каталоге отмечена как выведенная из ротации. Строки источника не гарантируют доступность сейчас.",
                        "Marked vaulted in the catalogue. Listed sources do not guarantee current availability."
                    )));
                    if item.data["tradable"] == true {
                        panel =
                            panel.child(div().text_xs().text_color(rgb(t.muted)).child(choose(
                                "Возможен обмен с игроками, у которых она сохранилась.",
                                "Trading with players who own it may be possible.",
                            )));
                    }
                }
            } else {
                panel = panel.child(div().text_sm().child(choose(
                    "Это общая запись. Выбери конкретную серию и степень улучшения реликвии.",
                    "This is a generic record. Select a specific relic series and refinement.",
                )));
            }
        }
        if let Some(guidance) = &guidance {
            use crate::i18n::choose;
            let source = if let Some(url) = guidance.official_reference {
                url.to_owned()
            } else {
                // Use the exact catalogue class, not an unrelated resource page.
                let category = match item.category.as_str() {
                    "Arcanes" | "Arch-Gun" | "Arch-Melee" | "Archwing" | "Components" | "Fish"
                    | "Gear" | "Melee" | "Misc" | "Mods" | "Node" | "Pets" | "Primary"
                    | "Quests" | "Relics" | "Resources" | "Secondary" | "SentinelWeapons"
                    | "Sentinels" | "Warframes" => item.category.as_str(),
                    _ => "Misc",
                };
                format!(
                    "https://github.com/WFCD/warframe-items/blob/master/data/json/{category}.json"
                )
            };
            panel = panel.child(div().flex().flex_col().gap_1().pb_2().border_b_1().border_color(rgba((t.muted << 8)|0x30))
                .child(div().text_sm().text_color(rgb(t.accent)).child(if guidance.blueprint_vendor {
                    choose("Как получить чертёж", "Blueprint acquisition")
                } else {
                    choose("Локации и способы добычи", "Locations and acquisition methods")
                }))
                .child(div().text_sm().child(guidance_text(guidance)))
                .child(div().text_xs().text_color(rgb(t.muted)).child(choose(
                    "Справка из каталога, не подтверждение текущей доступности торговца или события. Точный шанс не указан.",
                    "Catalogue guidance, not confirmation of current vendor or event availability. No exact drop chance is stated.",
                )))
                .child(button(t,false).id("resource-guidance-origin").text_xs()
                    .child(if guidance.official_reference.is_some() { choose("Источник Digital Extremes ↗", "Digital Extremes source ↗") } else { choose("Игровой каталог WFCD ↗","WFCD game catalogue ↗") })
                    .on_click(move |_,_,cx| cx.open_url(&source))));
        }
        if let Some(warning) = item.data["_acquisitionWarning"].as_str() {
            panel = panel.child(
                div()
                    .text_xs()
                    .text_color(rgb(t.accent))
                    .child(tr(warning.to_owned())),
            );
        }
        if item.data["_acquisitionLegacy"] == true {
            panel = panel.child(div().text_xs().text_color(rgb(t.muted)).child(
                crate::i18n::choose(
                    "Прежняя сохранённая таблица · часть шансов не подтверждена",
                    "Previous saved table · some chances unconfirmed",
                ),
            ));
        }
        if let Some(at) = item.data["_acquisitionAt"].as_i64() {
            panel = panel.child(div().text_xs().text_color(rgb(t.muted)).child(format!(
                "{} · {}",
                crate::i18n::choose("Индекс таблиц DE / WFCD", "DE / WFCD table index"),
                crate::i18n::local_datetime(at)
            )));
            if item.data["_acquisition"].is_null() {
                panel = panel.child(div().text_xs().text_color(rgb(t.muted)).child(
                    crate::i18n::choose("В индексе нет точных строк для этого предмета; ниже сохранённая справка каталога, если она есть.",
                    "The index contains no exact rows for this item; saved catalogue rows appear below if present.")
                ));
            }
        } else if item.data["_acquisitionWarning"].is_null() {
            panel = panel.child(div().text_xs().text_color(rgb(t.muted)).child(if is_relic {
                crate::i18n::choose(
                    "Справка каталога WFCD · не подтверждение текущей ротации",
                    "WFCD catalogue reference · not confirmation of current rotation",
                )
                .to_owned()
            } else {
                crate::i18n::choose(
                    "Сохранённая справка WFCD · проверка полных таблиц при открытии",
                    "Saved WFCD catalogue · checking full tables on opening",
                )
                .to_owned()
            }));
        }
        if rows.is_empty() {
            panel = panel.child(div().text_sm().child(if is_relic {
                crate::i18n::choose("Подтверждённых мест выпадения в доступных таблицах нет. Nexus не подставляет локации и шансы других реликвий.", "No confirmed drop locations in the available tables. Nexus does not substitute other relics' locations or chances.").to_owned()
            } else if guidance.is_some() {
                crate::i18n::choose("Нет отдельной строки в опубликованных таблицах. Способы получения выше остаются справкой.", "No separate published drop row. The acquisition methods above remain catalogue guidance.").to_owned()
            } else if crate::item_page_ui::item_has_recipe(item) {
                crate::i18n::choose("Точный источник готового предмета не указан; известные компоненты и время находятся во вкладке «Рецепт».", "No confirmed source for the finished item; its known ingredients and time are in Recipe.").to_owned()
            } else {
                crate::i18n::choose(
                    "В доступных таблицах нет точного источника. Это не означает, что предмет нельзя получить: он может продаваться, выдаваться за квест или создаваться из компонентов.",
                    "No exact source has been found in the available tables. This is not proof that the item is unobtainable: it may be sold, granted by a quest or crafted.",
                ).to_owned()
            }));
        } else {
            let mut list = div()
                .id("acquisition-sources")
                .flex()
                .flex_col()
                .gap_2()
                // The full page already scrolls. A nested 300px scroll trap
                // conceals long source lists and interrupts mouse-wheel flow.
                .when(!full, |el| el.max_h(px(200.)).overflow_y_scroll());
            let requested = self
                .core
                .acquisition_page
                .as_ref()
                .filter(|(id, _)| full && *id == item.id)
                .map(|(_, page)| *page)
                .unwrap_or(0);
            let (page, pages, start, end) = source_page(rows.len(), requested, full);
            panel = panel.child(div().text_sm().text_color(rgb(t.foreground)).child(format!(
                "{} · {}–{} / {}",
                crate::i18n::choose("Источники", "Sources"),
                start + 1,
                end,
                rows.len()
            )));
            if full && pages > 1 {
                panel = panel.child(self.acquisition_pager(item, page, pages, false, cx));
            }
            let displayed = &rows[start..end];
            for group in grouped_sources(displayed) {
                let first = group[0];
                let reward = if first.reward.trim().is_empty() {
                    crate::i18n::choose("Награда не указана", "Reward not stated").to_owned()
                } else {
                    acquisition_reward_label(item, &first.reward)
                };
                let base_label = if is_relic {
                    acquisition::relic_aliases(&item.name).and_then(|(exact, intact)| {
                        (exact != intact).then(|| {
                            if acquisition::key(&first.reward) == acquisition::key(&intact) {
                                crate::i18n::choose(
                                    "Базовая Intact · улучшить после добычи",
                                    "Base Intact · refine after obtaining",
                                )
                            } else {
                                crate::i18n::choose("Прямое выпадение", "Direct drop")
                            }
                        })
                    })
                } else {
                    None
                };
                let mut section = div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .pb_2()
                    .border_b_1()
                    .border_color(rgba((t.muted << 8) | 0x30))
                    .child(div().text_sm().text_color(rgb(t.accent)).child(reward))
                    .when_some(base_label, |el, label| {
                        el.child(div().text_xs().text_color(rgb(t.muted)).child(label))
                    })
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(t.muted))
                            .child(source_scope(first)),
                    );
                for row in group {
                    section = section.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .py_1()
                            .child(
                                div()
                                    .flex()
                                    .gap_3()
                                    .justify_between()
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .text_sm()
                                            .child(source_location(row)),
                                    )
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .text_sm()
                                            .text_color(rgb(if row.chance.is_some() {
                                                t.accent
                                            } else {
                                                t.muted
                                            }))
                                            .child(resource_chance(row)),
                                    ),
                            )
                            .when(!row.detail.is_empty(), |el| {
                                el.child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(t.muted))
                                        .child(source_detail(row)),
                                )
                            }),
                    );
                }
                list = list.child(section);
            }
            panel = panel.child(list);
            if full && pages > 1 {
                panel = panel.child(self.acquisition_pager(item, page, pages, true, cx));
            }
            if !full && rows.len() > 5 {
                let id = item.id.clone();
                panel = panel.child(
                    button(t, false)
                        .id("all-acquisition")
                        .text_xs()
                        .child(tr(format!("Все источники ({}) →", rows.len())))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_full_item(id.clone(), cx);
                            this.core.detail_tab = 1;
                        })),
                );
            }
        }
        if self.core.full_page && crate::item_page_ui::item_has_recipe(item) {
            panel = panel.child(
                div().flex().flex_col().gap_1().pt_2()
                    .child(div().text_sm().child(crate::i18n::choose(
                        "Изготовление из компонентов", "Craft from components"
                    )))
                    .child(div().text_xs().text_color(rgb(t.muted)).child(crate::i18n::choose(
                        "Рецепт известен в каталоге, даже если точные места добычи всех частей не указаны.",
                        "A catalogue recipe is known even if every component's acquisition source is not published."
                    )))
                    .child(button(t,false).id("acquisition-recipe").text_sm()
                        .child(crate::i18n::choose("Открыть рецепт →", "Open recipe →"))
                        .on_click(cx.listener(|this,_,_,cx| {
                            this.core.detail_tab = 2;
                            this.core.full_scroll.set_offset(Default::default());
                            cx.notify();
                        })))
            );
        }
        if let Some(shard) = acquisition::ArchonShard::from_id(&item.id) {
            panel = panel.child(self.archon_shard_acquisition(shard, cx));
        }
        panel.child(div().text_xs().text_color(rgb(t.muted)).child(crate::i18n::choose("Шанс относится к указанной награде, ротации или этапу, без усилителей. Таблица не подтверждает текущую доступность источника. Покупки и неподтверждённые шансы отделены.", "Chance refers to the stated reward, rotation or stage without boosters. A listed source does not establish current availability. Purchases and unknown chances are separate.")))
            .child(button(t,false).id("official-drop-tables").text_xs().child(tr("Официальные таблицы выпадения ↗")).on_click(|_,_,cx|cx.open_url("https://www.warframe.com/droptables")))
    }
    fn archon_shard_acquisition(
        &self,
        shard: acquisition::ArchonShard,
        _cx: &mut Context<Self>,
    ) -> Div {
        use crate::i18n::choose;
        let t = THEMES[self.theme];
        let mut section = div()
            .flex()
            .flex_col()
            .gap_2()
            .pt_2()
            .border_t_1()
            .border_color(rgba((t.muted << 8) | 0x40))
            .child(div().text_base().text_color(rgb(t.accent)).child(choose(
                "Дополнительные способы получения",
                "Additional acquisition methods",
            )));
        if let (Some(hunt), Some(chances)) = (shard.hunt(), shard.hunt_chances()) {
            let boss = match hunt {
                "Amar" => choose("Амар · Марс", "Amar · Mars"),
                "Boreal" => choose("Бореаль · Земля", "Boreal · Earth"),
                _ => choose("Нира · Юпитер", "Nira · Jupiter"),
            };
            let rates = chances.map(|n| format!("{n}%")).join(" / ");
            section = section.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(div().text_sm().child(format!("{} — {boss}", choose("Охота на Архонта", "Archon Hunt"))))
                    .child(div().text_sm().text_color(rgb(t.accent)).child(rates))
                    .child(div().text_xs().text_color(rgb(t.muted)).child(choose(
                        "Один осколок нужного цвета гарантирован за все три миссии недельной охоты. Указаны шансы именно этой разновидности при последовательных успешных охотах на этот цвет. Шанс Тау растёт на 20 п.п. после обычного и сбрасывается до 20% после Тау. Текущий персональный шанс смотрите в игре.",
                        "The weekly hunt's three missions guarantee one shard of this color. The chances above are for this exact quality at successive pity stages for this color. Tau chance increases by 20 points after a normal shard and resets to 20% after Tau. Check your personal chance in-game.",
                    )))
                    .child(button(t, false).id("shard-hunt-rules").text_xs().child(choose("Правила шанса · DE 32.3", "Chance rules · DE 32.3"))
                        .on_click(|_,_,cx| cx.open_url("https://www.warframe.com/en/patch-notes/pc/32-3-0"))),
            );
            if !shard.tauforged {
                section = section.child(
                    div().flex().flex_col().gap_1()
                        .child(div().text_sm().child(choose("Птица 3 · Анатомический Санктум", "Bird3 · Sanctum Anatomica")))
                        .child(div().text_xs().text_color(rgb(t.muted)).child(choose(
                            "Недельное предложение меняется; покупка, не случайное выпадение. Ранг 5 Кавия, 30 000 репутации согласно DE 35.5; проверьте актуальный ассортимент в игре.",
                            "Weekly rotating offer; purchase, not a random drop. Rank 5 Cavia, 30,000 Standing per DE 35.5; check the current stock in-game.",
                        ))),
                );
            }
        }
        if let Some([a, b]) = shard.coalescent_ingredients() {
            let name = |color| match color {
                "crimson" => choose("Багровый", "Crimson"),
                "azure" => choose("Лазурный", "Azure"),
                _ => choose("Янтарный", "Amber"),
            };
            section = section.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(div().text_sm().child(choose(
                        "Слияние осколков · Гельминт",
                        "Coalescent Fusion · Helminth",
                    )))
                    .child(div().text_sm().text_color(rgb(t.accent)).child(format!(
                        "{} + {} + 50 {} · {}",
                        name(a),
                        name(b),
                        choose("Стел", "Stela"),
                        if shard.tauforged {
                            choose("оба Тау-кованые", "both Tauforged")
                        } else {
                            choose("оба обычные", "both normal")
                        }
                    )))
                    .child(div().text_xs().text_color(rgb(t.muted)).child(choose(
                        "Гарантированное создание при наличии сегмента слияния; это не выпадение.",
                        "Guaranteed crafting with the Coalescent Segment; not a random drop.",
                    )))
                    .child(
                        button(t, false)
                            .id("shard-fusion-rules")
                            .text_xs()
                            .child(choose(
                                "Рецепты слияния · DE 35.0",
                                "Fusion recipes · DE 35.0",
                            ))
                            .on_click(|_, _, cx| {
                                cx.open_url("https://www.warframe.com/en/patch-notes/pc/35-0-0")
                            }),
                    ),
            );
        }
        if shard.tauforged {
            section = section.child(
                div().flex().flex_col().gap_1()
                    .child(div().text_sm().child(choose("Усиленное слияние · Гельминт", "Ascent Fusion · Helminth")))
                    .child(div().text_sm().text_color(rgb(t.accent)).child(choose("3 обычных осколка этого цвета + 100 Стел", "3 normal shards of this color + 100 Stela")))
                    .child(div().text_xs().text_color(rgb(t.muted)).child(choose("Гарантированно один Тау-кованый осколок того же цвета; нужен сегмент слияния.", "Guaranteed one Tauforged shard of the same color; requires Coalescent Segment."))),
            );
        }
        section.child(
            button(t, false)
                .id("shard-bird3-ascent-rules")
                .text_xs()
                .child(choose(
                    "Магазин и усиление · DE 35.5",
                    "Shop and Ascent Fusion · DE 35.5",
                ))
                .on_click(|_, _, cx| {
                    cx.open_url("https://www.warframe.com/en/patch-notes/pc/35-5-0")
                }),
        )
    }
}

#[cfg(test)]
mod grouping_tests {
    #[test]
    fn acquisition_page_covers_long_lists_and_clamps_after_refresh() {
        assert_eq!(super::source_page(2431, 0, true), (0, 55, 0, 45));
        assert_eq!(
            super::source_page(2431, usize::MAX, true),
            (54, 55, 2430, 2431)
        );
        assert_eq!(super::source_page(16, 54, true), (0, 1, 0, 16));
        assert_eq!(super::source_page(0, 54, true), (0, 1, 0, 0));
        assert_eq!(super::source_page(100, 0, false), (0, 20, 0, 5));
    }

    use super::*;
    #[test]
    fn exact_recipe_reward_labels_preserve_blueprint_identity() {
        let mut item = CatalogItem {
            id: "/NovaPrime".into(),
            name: "Nova Prime".into(),
            name_ru: "Нова Прайм".into(),
            category: "Warframes".into(),
            description: String::new(),
            description_ru: String::new(),
            data: serde_json::json!({"components":[{"uniqueName":"/NovaPrimeSystems"},{"uniqueName":"/NovaPrimeChassis"}]}),
        };
        let labels = |id: &str| match id {
            "/NovaPrimeSystems" => Some(("Система".into(), "Systems".into())),
            "/NovaPrimeChassis" => Some(("Каркас".into(), "Chassis".into())),
            "/NovaPrimeOtherSystems" => Some(("Система".into(), "Systems".into())),
            _ => None,
        };
        assert_eq!(
            exact_reward_label(&item, "Nova Prime Systems Blueprint", labels).as_deref(),
            Some("Нова Прайм · Система · чертёж")
        );
        assert_eq!(
            exact_reward_label(&item, "Rhino Prime Systems Blueprint", labels),
            None
        );
        item.data["components"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({"uniqueName":"/NovaPrimeOtherSystems"}));
        assert_eq!(
            exact_reward_label(&item, "Nova Prime Systems Blueprint", labels),
            None
        );
    }
    #[test]
    fn verified_equinox_blueprint_translation_precedes_crafted_aliases() {
        let mut item = CatalogItem {
            id: "/AnimaHelmetComponent".into(),
            name: "Equinox Night Neuroptics".into(),
            name_ru: "Эквинокс ночи: Нейрооптика".into(),
            category: "Components".into(),
            description: String::new(),
            description_ru: String::new(),
            data: serde_json::json!({"_recipeBlueprintId":"/AnimaHelmetBlueprint","parentUniqueNames":["/Equinox"],"components":[{"uniqueName":"/AnimaHelmetBlueprint","_recipeBlueprint":true}]}),
        };
        let labels = |id: &str| match id {
            "/AnimaHelmetBlueprint" => Some((
                "Эквинокс ночи: Нейрооптика (чертёж)".into(),
                "Equinox Night Neuroptics Blueprint".into(),
            )),
            "/Equinox" => Some(("Эквинокс".into(), "Equinox".into())),
            _ => None,
        };
        assert_eq!(
            exact_reward_label(&item, "Equinox Night Neuroptics Blueprint", labels).as_deref(),
            Some("Эквинокс ночи: Нейрооптика (чертёж)")
        );
        assert_eq!(
            exact_reward_label(&item, "Equinox Day Neuroptics Blueprint", labels),
            None
        );
        item.id = "/AnimaComponent".into();
        item.name = "Equinox Night Aspect".into();
        item.name_ru = "Эквинокс ночи".into();
        item.data = serde_json::json!({"components":[{"uniqueName":"/AnimaHelmetComponent","_recipeBlueprintId":"/AnimaHelmetBlueprint","_recipeBlueprintLabelEn":"Equinox Night Neuroptics Blueprint","_recipeBlueprintLabelRu":"Эквинокс ночи: Нейрооптика (чертёж)"}]});
        assert_eq!(
            exact_reward_label(&item, "Equinox Night Neuroptics Blueprint", labels).as_deref(),
            Some("Эквинокс ночи: Нейрооптика (чертёж)")
        );
    }
    #[test]
    fn acquisition_groups_preserve_exact_scope_and_every_row() {
        use acquisition::SourceScope::{RewardRoll, SourceRoll};
        let row = |reward: &str, scope, chance| acquisition::Source {
            reward: reward.into(),
            location: "Test".into(),
            detail: String::new(),
            chance: Some(chance),
            scope,
        };
        let rows = [
            row("Component A", RewardRoll, 10.),
            row("Component B", RewardRoll, 20.),
            row("Component A", SourceRoll, 30.),
            row("Component A", RewardRoll, 40.),
        ];
        let groups = grouped_sources(&rows);
        assert_eq!(groups.len(), 3);
        assert_eq!(groups[0].len(), 2);
        assert_eq!(groups[0][1].chance, Some(40.));
        assert_eq!(groups[2][0].scope, SourceRoll);
        assert_eq!(groups.iter().map(Vec::len).sum::<usize>(), rows.len());
    }
}
