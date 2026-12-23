use crate::Nexus;
use crate::design_ui::button;
use crate::i18n::child as tr;
use gpui::{Context, Div, div, prelude::*, px, rgb, rgba};
use nexus_domain::{acquisition, catalog::CatalogItem};
use nexus_glass::THEMES;
impl Nexus {
    pub(crate) fn acquisition_panel(
        &self,
        item: &CatalogItem,
        full: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = THEMES[self.theme];
        let rows = acquisition::sources(&item.data);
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
                    .child(tr(format!("Где добыть · источников: {}", rows.len()))),
            );
        if let Some(warning) = item.data["_acquisitionWarning"].as_str() {
            panel = panel.child(
                div()
                    .text_xs()
                    .text_color(rgb(t.accent))
                    .child(tr(warning.to_owned())),
            );
        }
        if let Some(at) = item.data["_acquisitionAt"].as_i64() {
            panel = panel.child(div().text_xs().text_color(rgb(t.muted)).child(tr(format!(
                "Таблицы DE / WFCD · загружены {}",
                nexus_domain::foundry::utc(at)
            ))));
        } else {
            panel = panel.child(div().text_xs().text_color(rgb(t.muted)).child(tr(
                "Справка каталога WFCD. Полные таблицы загружаются при открытии карточки.",
            )));
        }
        if rows.is_empty() {
            panel = panel.child(div().text_sm().child(tr("В доступных таблицах нет точного источника. Это не означает, что предмет нельзя получить: он может продаваться, выдаваться за квест или создаваться из компонентов.")));
        } else {
            let mut list = div()
                .id("acquisition-sources")
                .flex()
                .flex_col()
                .gap_2()
                .max_h(px(if full { 300. } else { 200. }))
                .overflow_y_scroll();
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
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_sm()
                                    .child(tr(row.location.clone())),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_sm()
                                    .text_color(rgb(t.accent))
                                    .child(tr(acquisition::percent(row.chance))),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(t.muted))
                            .child(tr(format!("Награда: {}", row.reward))),
                    );
                if !row.detail.is_empty() {
                    entry = entry.child(
                        div()
                            .text_xs()
                            .text_color(rgb(t.muted))
                            .child(tr(row.detail.clone())),
                    );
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
