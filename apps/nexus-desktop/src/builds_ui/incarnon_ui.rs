//! Original GPUI layout inspired by the official Incarnon evolution screen:
//! https://www.warframe.com/en/patch-notes/pc/31-5-0. The game places the fixed
//! transmutation diamond above linked evolution circles. The artwork comes
//! from Nexus's existing exact-ID, cached equipment imagery, not screenshots.
use crate::{
    Nexus,
    design_ui::{button, panel},
    i18n::choose,
};
use gpui::{Context, Div, div, prelude::*, px, rgb, rgba, svg};
use nexus_domain::builds::incarnon::{self, Choice};
use nexus_glass::THEMES;
use serde_json::Value;

const RING4: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 208 176"><path d="M104 24 L176 72 L104 144 L32 72 Z" stroke="white" stroke-width="1.5" stroke-dasharray="3 3" fill="none"/></svg>"#;
const RING5: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 208 176"><path d="M104 24 L176 72 L148 144 L60 144 L32 72 Z" stroke="white" stroke-width="1.5" stroke-dasharray="3 3" fill="none"/></svg>"#;
const DIAMOND: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 40"><path d="M20 2 L38 20 L20 38 L2 20 Z M20 8 L32 20 L20 32 L8 20 Z" fill="white" fill-rule="evenodd"/></svg>"#;
const POS4: [(f32, f32); 4] = [(104., 24.), (176., 72.), (104., 144.), (32., 72.)];
const POS5: [(f32, f32); 5] = [
    (104., 24.),
    (176., 72.),
    (148., 144.),
    (60., 144.),
    (32., 72.),
];
fn roman(tier: u8) -> &'static str {
    match tier {
        1 => "I",
        2 => "II",
        3 => "III",
        4 => "IV",
        5 => "V",
        _ => "?",
    }
}

impl Nexus {
    pub(crate) fn incarnon_panel(
        &self,
        item_id: &str,
        item_name: &str,
        config: &Value,
        editable: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = THEMES[self.theme];
        let tree = incarnon::tree(item_id);
        let enabled = incarnon::enabled(config);
        let mut header = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .min_w_0()
                    .child(self.item_image(item_id, 48.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .min_w_0()
                            .child(div().text_lg().child(choose("Инкарнон", "Incarnon")))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(t.muted))
                                    .child(item_name.to_owned()),
                            ),
                    ),
            );
        if editable && tree.is_some() {
            header = header.child(
                button(t, enabled)
                    .id("incarnon-enable-local")
                    .tab_index(0)
                    .text_xs()
                    .child(if enabled {
                        choose("В конфигурации ✓", "Included in build ✓")
                    } else {
                        choose("Добавить в конфигурацию", "Include in build")
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.editor_change(
                            |item, c| {
                                if incarnon::tree(&item.id).is_none() {
                                    return Err("Unsupported Incarnon equipment".into());
                                }
                                c["incarnonEnabled"] = (!incarnon::enabled(c)).into();
                                Ok(())
                            },
                            cx,
                        )
                    })),
            );
        } else if enabled {
            header = header.child(
                div()
                    .text_xs()
                    .text_color(rgb(t.accent))
                    .child(if editable {
                        choose("Сохранённые выборы", "Saved choices")
                    } else {
                        choose("Выбор автора", "Author's choices")
                    }),
            );
        }
        let mut root = panel(t).gap_3().child(header);
        if !enabled {
            return root.child(div().text_xs().text_color(rgb(t.muted)).child(choose("Эволюции не включены в эту локальную конфигурацию. Ранее сохранённые выборы не удаляются.", "Evolutions are not included in this local build. Previously saved choices are retained.")));
        }
        let Some(tree) = tree else {
            let mut list = div().flex().flex_col().gap_2().child(div().text_sm().text_color(rgb(t.muted)).child(choose("Для этого ID нет проверенной таблицы эволюций. Показаны только сохранённые выборы.", "There is no verified evolution tree for this ID. Showing saved choices only.")));
            let count = config["incarnonPerks"].as_array().map_or(0, |v| v.len());
            for i in 1..=count.min(5) as u8 {
                let selected = match incarnon::choice(config, i) {
                    Choice::Named(s) => s.to_owned(),
                    Choice::Missing => choose("Не указано", "Not specified").to_owned(),
                    Choice::Unsupported => {
                        choose("Неподдерживаемый формат", "Unsupported format").to_owned()
                    }
                };
                list = list.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().w(px(40.)).text_color(rgb(t.accent)).child(roman(i)))
                        .child(selected),
                );
            }
            if count > 5 || incarnon::choice(config, 1) == Choice::Unsupported {
                list = list.child(div().text_xs().text_color(rgb(t.accent)).child(choose(
                    "В источнике есть дополнительные неподдерживаемые записи.",
                    "The source contains additional unsupported entries.",
                )));
            }
            return root
                .child(list)
                .child(div().text_xs().text_color(rgb(t.muted)).child(choose(
                    "Эволюции не входят в расчёт характеристик.",
                    "Evolutions are not included in stat calculations.",
                )));
        };
        let count = tree.evolution.tiers.len();
        let tier = self.builds.incarnon_focus.max(2).min(count as u8);
        let tier = if self.builds.incarnon_focus == 1 {
            1
        } else {
            tier
        };
        let points: &[(f32, f32)] = if count == 5 { &POS5 } else { &POS4 };
        let mut ring = div()
            .relative()
            .w(px(208.))
            .h(px(176.))
            .flex_shrink_0()
            .child(
                svg()
                    .data(if count == 5 { RING5 } else { RING4 })
                    .absolute()
                    .left(px(0.))
                    .top(px(0.))
                    .w(px(208.))
                    .h(px(176.))
                    .text_color(rgb(t.muted)),
            )
            .child(
                div()
                    .absolute()
                    .left(px(64.))
                    .top(px(76.))
                    .w(px(80.))
                    .h(px(48.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(self.item_image(item_id, 48.)),
            );
        for (index, &(x, y)) in points.iter().enumerate() {
            let level = (index + 1) as u8;
            let selected = match incarnon::choice(config, level) {
                Choice::Named(name) => tree
                    .tier(level)
                    .is_some_and(|r| r.perks.iter().any(|p| p.name == name)),
                _ => false,
            };
            let focused = tier == level;
            let color = if focused || selected || level == 1 {
                t.accent
            } else {
                t.muted
            };
            let name = match incarnon::choice(config, level) {
                Choice::Named(name) => name.to_owned(),
                Choice::Missing => if level == 1 {
                    choose("Форма Инкарнона", "Incarnon Form")
                } else {
                    choose("Не выбрано", "Not selected")
                }
                .to_owned(),
                Choice::Unsupported => {
                    choose("Неподдерживаемый формат", "Unsupported format").to_owned()
                }
            };
            let mut node = div()
                .id(("incarnon-tier-node", level as usize))
                .absolute()
                .left(px(x - 20.))
                .top(px(y - 20.))
                .size(px(40.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .tab_index(0)
                .aria_label(format!(
                    "{} {} · {name}",
                    choose("Эволюция", "Evolution"),
                    roman(level)
                ))
                .bg(rgb(t.background))
                .text_color(rgb(color))
                .text_sm()
                .focus_visible(move |el| el.border_1().border_color(rgb(t.accent)))
                .hover(move |el| el.bg(rgba((t.accent << 8) | 0x22)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.builds.incarnon_focus = level;
                    cx.notify();
                }));
            if level == 1 {
                node = node.child(
                    svg()
                        .data(DIAMOND)
                        .absolute()
                        .left(px(0.))
                        .top(px(0.))
                        .size_full()
                        .text_color(rgb(color)),
                );
            } else {
                node = node
                    .rounded_full()
                    .border_1()
                    .border_color(rgb(color))
                    .when(focused, |el| el.border_2())
                    .when(selected, |el| {
                        el.child(
                            div()
                                .absolute()
                                .right(px(2.))
                                .top(px(2.))
                                .size(px(8.))
                                .rounded_full()
                                .bg(rgb(t.accent)),
                        )
                    });
            }
            ring = ring.child(node.child(roman(level)));
        }
        let selected = incarnon::choice(config, tier);
        let Some(focused) = tree.tier(tier) else {
            return root;
        };
        let mut details = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(220.))
            .gap_2()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(div().text_sm().text_color(rgb(t.accent)).child(format!(
                        "{} {}",
                        choose("Эволюция", "Evolution"),
                        roman(tier)
                    )))
                    .child(div().text_xs().text_color(rgb(t.muted)).child(
                        if focused.perks.len() == 1 {
                            choose("Фиксированный этап", "Fixed stage")
                        } else if editable {
                            choose("Выбрать усиление", "Choose enhancement")
                        } else {
                            choose("Выбранное усиление автора", "Author's chosen enhancement")
                        },
                    )),
            );
        if let Choice::Named(name) = selected
            && !focused.perks.iter().any(|p| p.name == name)
        {
            details = details.child(div().text_xs().text_color(rgb(t.accent)).child(format!(
                "{}: {name}",
                choose(
                    "Сохранено, но отсутствует в справочнике",
                    "Saved but absent from reference"
                )
            )));
        }
        if selected == Choice::Unsupported {
            details = details.child(div().text_xs().text_color(rgb(t.accent)).child(choose(
                "Формат сохранённого выбора не поддерживается.",
                "Saved choice format is unsupported.",
            )));
        }
        for (index, perk) in focused.perks.iter().enumerate() {
            let active = selected == Choice::Named(perk.name.as_str());
            let fixed = focused.perks.len() == 1;
            let is_choice = !fixed && editable;
            let mark = if active { "●" } else { "○" };
            let title = div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .text_color(rgb(if active || fixed { t.accent } else { t.muted }))
                        .child(mark),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(rgb(if active || fixed {
                            t.accent
                        } else {
                            t.foreground
                        }))
                        .child(perk.name.clone()),
                );
            let content = div()
                .flex()
                .flex_col()
                .min_w_0()
                .gap_1()
                .child(title)
                .child(
                    div()
                        .text_xs()
                        .pl_4()
                        .text_color(rgb(t.muted))
                        .child(perk.description_for(tree.equipment_name).to_owned()),
                );
            if is_choice {
                let name = perk.name.clone();
                details = details.child(
                    button(t, active)
                        .id(("incarnon-option-local", index))
                        .tab_index(0)
                        .w_full()
                        .px_3()
                        .py_2()
                        .aria_label(format!(
                            "{} {} · {}",
                            choose("Выбрать", "Select"),
                            roman(tier),
                            perk.name
                        ))
                        .focus_visible(move |el| el.border_color(rgb(t.accent)))
                        .child(content)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.editor_change(
                                |item, c| incarnon::set_choice(&item.id, c, tier, Some(&name)),
                                cx,
                            );
                        })),
                );
            } else {
                details = details.child(
                    div()
                        .w_full()
                        .rounded(px(8.))
                        .border_1()
                        .border_color(rgba(if active || fixed {
                            (t.accent << 8) | 0x55
                        } else {
                            t.border
                        }))
                        .bg(rgba(if active || fixed {
                            (t.accent << 8) | 0x12
                        } else {
                            0x00000000
                        }))
                        .px_3()
                        .py_2()
                        .child(content),
                );
            }
        }
        if editable && focused.perks.len() > 1 && selected != Choice::Missing {
            details = details.child(
                button(t, false)
                    .id("incarnon-clear-local")
                    .tab_index(0)
                    .text_xs()
                    .child(choose("Снять выбор", "Clear choice"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.editor_change(
                            |item, c| incarnon::set_choice(&item.id, c, tier, None),
                            cx,
                        )
                    })),
            );
        }
        root = root.child(
            div()
                .flex()
                .flex_wrap()
                .items_start()
                .gap_4()
                .child(ring)
                .child(details),
        );
        root.child(div().text_xs().text_color(rgb(t.muted)).child(choose(
            "Эволюции · справочник Arsenyx (EN). Подтверждённые постоянные бонусы учитываются в характеристиках. Условные, особые эффекты и неподдержанные альтернативные формы требуют отдельного расчёта. Это не статус разблокировки в игре.",
            "Evolution choices · Arsenyx reference (EN). Verified permanent bonuses affect stats. Special, conditional and unsupported alternate-form effects require separate calculation. Not in-game unlock status.")))
    }
}
