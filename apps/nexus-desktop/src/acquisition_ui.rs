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
            "Справка каталога; точный шанс не подтверждён",
            "Catalogue reference; exact chance not confirmed",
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
impl Nexus {
    pub(crate) fn acquisition_panel(
        &self,
        item: &CatalogItem,
        full: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = THEMES[self.theme];
        let mut rows = acquisition::sources(&item.data);
        let is_resource = acquisition::is_resource(item);
        let is_relic = item.category == "Relics";
        if is_relic
            && let Some((exact, intact)) = acquisition::relic_aliases(&item.name)
            && exact != intact
        {
            // Keep this priority even for a separately enriched Library card.
            let exact = acquisition::key(&exact);
            rows.sort_by_key(|row| acquisition::key(&row.reward) != exact);
        }
        let guidance = acquisition::resource_guidance(item);
        let mut panel = div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .border_1()
            .border_color(rgba((t.accent << 8) | 0x60))
            .rounded_lg()
            .child(
                div()
                    .text_lg()
                    .line_height(gpui::px(24.))
                    .text_color(rgb(t.accent))
                    .child(if is_resource {
                        crate::i18n::choose("Где добыть", "Where to get").to_owned()
                    } else {
                        crate::i18n::text(&format!("Где добыть · источников: {}", rows.len()))
                    }),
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
                url
            } else if item.category == "Resources" {
                "https://github.com/WFCD/warframe-items/blob/master/data/json/Resources.json"
            } else {
                "https://github.com/WFCD/warframe-items/blob/master/data/json/Misc.json"
            };
            panel = panel.child(div().flex().flex_col().gap_1().pb_2().border_b_1().border_color(rgba((t.muted << 8)|0x30))
                .child(div().text_sm().text_color(rgb(t.accent)).child(if guidance.blueprint_vendor {
                    choose("Где купить чертёж", "Blueprint vendor")
                } else {
                    choose("Локации и способы добычи", "Locations and acquisition methods")
                }))
                .child(div().text_sm().child(guidance_text(guidance)))
                .child(div().text_xs().text_color(rgb(t.muted)).child(choose(
                    "Для этого способа точный шанс не указан; не путай с опубликованными таблицами ниже.",
                    "No exact drop chance stated for this method; see published tables separately below.",
                )))
                .child(button(t,false).id("resource-guidance-origin").text_xs()
                    .child(if guidance.official_reference.is_some() { choose("Источник Digital Extremes ↗", "Digital Extremes source ↗") } else { choose("Игровой каталог WFCD ↗","WFCD game catalogue ↗") })
                    .on_click(move |_,_,cx| cx.open_url(source))));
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
            panel = panel.child(div().text_xs().text_color(rgb(t.muted)).child(tr(format!(
                "Таблицы DE / WFCD · загружены {}",
                nexus_domain::foundry::utc(at)
            ))));
        } else {
            panel = panel.child(div().text_xs().text_color(rgb(t.muted)).child(if is_relic {
                crate::i18n::choose(
                    "Справка каталога WFCD · не подтверждение текущей ротации",
                    "WFCD catalogue reference · not confirmation of current rotation",
                )
                .to_owned()
            } else {
                crate::i18n::text(
                    "Справка каталога WFCD. Полные таблицы загружаются при открытии карточки.",
                )
            }));
        }
        if rows.is_empty() {
            panel = panel.child(div().text_sm().child(if is_relic {
                crate::i18n::choose("Подтверждённых мест выпадения в доступных таблицах нет. Nexus не подставляет локации и шансы других реликвий.", "No confirmed drop locations in the available tables. Nexus does not substitute other relics' locations or chances.").to_owned()
            } else if guidance.is_some() {
                crate::i18n::choose("Нет отдельной опубликованной таблицы для этого ресурса. Места и способы выше остаются справкой.", "No separate published drop row for this resource. The methods above remain catalogue guidance.").to_owned()
            } else {
                crate::i18n::text("В доступных таблицах нет точного источника. Это не означает, что предмет нельзя получить: он может продаваться, выдаваться за квест или создаваться из компонентов.")
            }));
        } else {
            let mut list = div()
                .id("acquisition-sources")
                .flex()
                .flex_col()
                .gap_2()
                .max_h(px(if full { 300. } else { 200. }))
                .overflow_y_scroll();
            if is_resource {
                panel = panel.child(div().text_sm().text_color(rgb(t.foreground)).child(format!(
                    "{} · {}",
                    crate::i18n::choose("Таблицы выпадения", "Drop tables"),
                    rows.len()
                )));
            }
            for row in rows.iter().take(if full { usize::MAX } else { 5 }) {
                let mut entry = div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .pb_2()
                    .border_b_1()
                    .border_color(rgba((t.muted << 8) | 0x30))
                    .child(
                        div()
                            .flex()
                            .gap_3()
                            .justify_between()
                            .child(div().flex_1().min_w_0().text_sm().child(
                                if is_resource || is_relic {
                                    source_location(row)
                                } else {
                                    crate::i18n::text(&row.location)
                                },
                            ))
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_sm()
                                    .text_color(rgb(if row.chance.is_some() {
                                        t.accent
                                    } else {
                                        t.muted
                                    }))
                                    .child(if is_resource || is_relic {
                                        resource_chance(row)
                                    } else {
                                        acquisition::percent(row.chance)
                                    }),
                            ),
                    )
                    .child(div().text_xs().text_color(rgb(t.muted)).child(if is_relic {
                        let label =
                            acquisition::relic_aliases(&item.name).and_then(|(exact, intact)| {
                                (exact != intact).then(|| {
                                    if acquisition::key(&row.reward) == acquisition::key(&intact) {
                                        crate::i18n::choose(
                                            "Базовая Intact · улучшить после добычи",
                                            "Base Intact · refine after obtaining",
                                        )
                                    } else {
                                        crate::i18n::choose("Прямое выпадение", "Direct drop")
                                    }
                                })
                            });
                        if let Some(label) = label {
                            format!("{label} · {}", row.reward)
                        } else {
                            crate::i18n::text(&format!("Награда: {}", row.reward))
                        }
                    } else {
                        crate::i18n::text(&format!("Награда: {}", row.reward))
                    }));
                if is_resource || is_relic {
                    entry = entry.child(
                        div()
                            .text_xs()
                            .text_color(rgb(t.muted))
                            .child(source_scope(row)),
                    );
                }
                if !row.detail.is_empty() {
                    entry = entry.child(div().text_xs().text_color(rgb(t.muted)).child(
                        if is_resource || is_relic {
                            source_detail(row)
                        } else {
                            crate::i18n::text(&row.detail)
                        },
                    ));
                }
                list = list.child(tr(entry));
            }
            panel = panel.child(list);
            if !full && rows.len() > 5 {
                let id = item.id.clone();
                panel = panel.child(
                    button(t, false)
                        .id("all-acquisition")
                        .text_xs()
                        .child(tr(format!("Все источники ({}) →", rows.len())))
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.open_full_item(id.clone(), cx)),
                        ),
                );
            }
        }
        if let Some(shard) = acquisition::ArchonShard::from_id(&item.id) {
            panel = panel.child(self.archon_shard_acquisition(shard, cx));
        }
        panel.child(div().text_xs().text_color(rgb(t.muted)).child(tr("Шанс относится к указанной награде, ротации или этапу, без усилителей. Реликвия в таблице не подтверждает её текущую доступность. «—» — покупка или неизвестный шанс.")))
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
