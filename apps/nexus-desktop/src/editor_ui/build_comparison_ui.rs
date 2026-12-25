//! Saved builds: same-equipment, same-attack, read-only calculations.
use crate::{
    Nexus,
    design_ui::{button, panel},
    i18n::{child as tr, choose},
};
use gpui::{Context, Div, div, prelude::*, px, rgb, rgba};
use nexus_domain::{
    editor::{self, Draft},
    editor_comparison::{self, AddError, Key},
};
use nexus_glass::THEMES;

fn error_message(error: AddError) -> &'static str {
    match error {
        AddError::Full => choose(
            "Выбраны три конфигурации. Убери одну из таблицы.",
            "Three configurations selected. Remove one first.",
        ),
        AddError::NotSaved => choose(
            "Выбери сохранённую конфигурацию.",
            "Choose a saved configuration.",
        ),
        AddError::Unsupported => choose(
            "Категория или режим атаки не поддерживаются.",
            "This category or attack mode is unsupported.",
        ),
        AddError::DifferentItem => choose(
            "Выбери конфигурации точно того же снаряжения (включая вариант).",
            "Choose configurations of the exact same equipment (including variant).",
        ),
        AddError::DifferentAttack => choose(
            "Выбери тот же режим атаки, чтобы сравнить одинаковые условия.",
            "Choose the same attack mode for a like-for-like comparison.",
        ),
        AddError::DifferentSource => choose(
            "Базовые снимки снаряжения различаются. Сравни эти конфигурации отдельно.",
            "Equipment catalogue snapshots differ. Compare these configurations separately.",
        ),
    }
}

fn number(value: Option<f64>, unit: &str) -> String {
    let unit = match unit {
        "/с" => choose("/с", "/s"),
        "с" => choose(" с", " s"),
        _ => unit,
    };
    value.map_or_else(|| "—".to_owned(), |value| format!("{value:.2}{unit}"))
}

fn delta(
    value: Option<f64>,
    reference: Option<f64>,
    unit: &str,
    name: &str,
    muted: u32,
) -> Option<(String, u32)> {
    let difference = value? - reference?;
    if !difference.is_finite() {
        return None;
    }
    let unit = match unit {
        "%" => choose(" п.п.", " pp"),
        "/с" => choose("/с", "/s"),
        "с" => choose(" с", " s"),
        _ => unit,
    };
    let color = if difference.abs() < 0.0001 || name == "Бонус приближения" {
        muted
    } else if (difference > 0.) != matches!(name, "Перезарядка" | "Бонус отдачи")
    {
        0x8bc49a
    } else {
        0xee8877
    };
    Some((format!("{difference:+.2}{unit}"), color))
}

impl Nexus {
    pub(crate) fn toggle_saved_comparison(
        &mut self,
        id: &str,
        index: usize,
        cx: &mut Context<Self>,
    ) {
        let Some(draft) = self.editor.saved.iter().find(|d| d.id == id) else {
            return;
        };
        self.editor.compare_error = self.editor.compare_selection.toggle(draft, index).err();
        cx.notify();
    }

    pub(super) fn build_compare_choices(&self, draft: &Draft, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let mut choices = div().flex().flex_wrap().gap_1().items_center().child(
            div()
                .text_xs()
                .text_color(rgb(t.muted))
                .child(choose("Добавить в сравнение:", "Add to comparison:")),
        );
        for (index, c) in draft.configs.iter().enumerate() {
            let key = Key::from_draft(draft, index);
            let id = draft.id.clone();
            let selected = self.editor.compare_selection.contains(&key);
            let name = c["label"]
                .as_str()
                .filter(|label| !label.is_empty())
                .unwrap_or("—");
            let label = crate::i18n::label(name);
            choices = choices.child(
                button(t, selected)
                    .id(format!("compare-build-{}-{index}", draft.id))
                    .tab_index(0)
                    .aria_label(format!(
                        "{} {} · {}",
                        choose("Сравнить", "Compare"),
                        draft.title,
                        label
                    ))
                    .focus_visible(move |st| st.border_color(rgb(t.accent)))
                    .min_h(px(28.))
                    .px_2()
                    .py_1()
                    .text_xs()
                    .child(format!("{} {label}", if selected { "✓" } else { "+" }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.toggle_saved_comparison(&id, index, cx);
                    })),
            );
        }
        choices
    }

    fn scroll_build_comparison(&mut self, step: f32, cx: &mut Context<Self>) {
        let mut offset = self.editor.compare_scroll.offset();
        offset.x = (offset.x + px(step))
            .max(-self.editor.compare_scroll.max_offset().x)
            .min(px(0.));
        self.editor.compare_scroll.set_offset(offset);
        cx.notify();
    }

    pub(crate) fn build_compare_panel(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let items = self.editor.compare_selection.items();
        let mut root = panel(t).gap_3().child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(18.))
                                .child(choose("Сравнение готовых билдов", "Compare saved builds")),
                        )
                        .child(div().text_xs().text_color(rgb(t.muted)).child(format!(
                            "{} {}/{}",
                            choose("Выбрано", "Selected"),
                            items.len(),
                            editor_comparison::LIMIT
                        ))),
                )
                .when(!items.is_empty(), |row| {
                    row.child(
                        button(t, false)
                            .id("build-compare-clear")
                            .text_xs()
                            .child(choose("Очистить", "Clear"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.editor.compare_selection.clear();
                                this.editor.compare_error = None;
                                cx.notify();
                            })),
                    )
                }),
        );
        if let Some(error) = self.editor.compare_error {
            root = root.child(
                div()
                    .text_sm()
                    .text_color(rgb(t.accent))
                    .child(error_message(error)),
            );
        }
        if items.len() < 2 {
            root = root.child(div().text_sm().text_color(rgb(t.muted)).child(choose(
                "Выбери 2–3 сохранённые конфигурации одного снаряжения и одного режима атаки в карточках ниже.",
                "Choose 2–3 saved configurations of the same equipment and attack mode from the cards below.")));
        }
        let Some(first) = items.first() else {
            return root;
        };
        let attack = usize::try_from(first.attack)
            .ok()
            .and_then(|i| first.item.data["attacks"].get(i))
            .and_then(|a| a["name"].as_str());
        let mut equipment = div()
            .flex()
            .items_center()
            .gap_2()
            .child(self.item_image(&first.item.id, 36.))
            .child(
                div()
                    .text_sm()
                    .child(crate::core_ui::name(&first.item).to_owned()),
            );
        if let Some(attack) = attack {
            equipment = equipment.child(
                div()
                    .text_xs()
                    .text_color(rgb(t.muted))
                    .child(attack.to_owned()),
            );
        }
        root = root.child(equipment);
        root = root.child(div().flex().flex_wrap().items_center().gap_1().children(
            items.iter().enumerate().map(|(index, item)| {
                let key = item.key.clone();
                button(t, true)
                    .id(("build-compare-chip", index))
                    .px_2()
                    .py_1()
                    .text_xs()
                    .child(format!(
                        "{} · {} ×",
                        item.title,
                        crate::i18n::label(&item.label)
                    ))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.editor.compare_selection.remove(&key);
                        this.editor.compare_error = None;
                        cx.notify();
                    }))
            }),
        ));
        if items.len() < 2 {
            return root;
        }
        root = root.child(div().text_xs().text_color(rgb(t.muted)).child(choose(
            "База без модов, затем итоговые значения в сохранённых сценариях. Δ к базе — изменение относительно снаряжения без усилений; Δ к эталону — относительно первой конфигурации только при одинаковых условиях. Цвет показывает направление изменения, а не победителя.",
            "Unmodded baseline, then results in the saved scenarios. Δ base is the change from unmodified equipment; Δ ref is relative to the first configuration only when conditions match. Color marks direction, not a winner.")));
        if items.iter().any(|item| !item.same_conditions(first)) {
            root = root.child(div().text_xs().text_color(rgb(t.accent)).child(choose(
                "Ручные условия, стаки или активные усиления различаются. Итоги показаны, но прямые Δ между такими билдами скрыты.",
                "Manual conditions, stacks or active upgrades differ. Results are shown, but direct build-to-build deltas for these configurations are hidden.")));
        }
        root = root.child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(
                    button(t, self.editor.compare_differences)
                        .id("build-compare-differences")
                        .text_xs()
                        .child(choose("Только различия", "Differences only"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.editor.compare_differences = !this.editor.compare_differences;
                            cx.notify();
                        })),
                )
                .child(
                    button(t, false)
                        .id("build-compare-left")
                        .px_2()
                        .py_1()
                        .text_xs()
                        .child("←")
                        .aria_label(choose("Прокрутить влево", "Scroll left"))
                        .on_click(
                            cx.listener(|this, _, _, cx| this.scroll_build_comparison(180., cx)),
                        ),
                )
                .child(
                    button(t, false)
                        .id("build-compare-right")
                        .px_2()
                        .py_1()
                        .text_xs()
                        .child("→")
                        .aria_label(choose("Прокрутить вправо", "Scroll right"))
                        .on_click(
                            cx.listener(|this, _, _, cx| this.scroll_build_comparison(-180., cx)),
                        ),
                ),
        );
        let cell = || div().w(px(180.)).flex_shrink_0().p_2().text_sm();
        let label_cell = || div().w(px(170.)).flex_shrink_0().p_2().text_sm();
        let base_cell = || div().w(px(110.)).flex_shrink_0().p_2().text_sm();
        let width = 280. + 180. * items.len() as f32;
        let mut table = div().w(px(width)).flex().flex_col().child(
            div()
                .flex()
                .bg(rgba(t.surface))
                .border_b_1()
                .border_color(rgba(t.border))
                .child(
                    label_cell()
                        .text_color(rgb(t.muted))
                        .child(choose("Характеристика", "Statistic")),
                )
                .child(
                    base_cell()
                        .text_color(rgb(t.muted))
                        .child(choose("Без модов", "Unmodded")),
                )
                .children(items.iter().enumerate().map(|(index, item)| {
                    let key = item.key.clone();
                    cell()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(div().text_color(rgb(t.accent)).child(item.title.clone()))
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(t.muted))
                                .child(crate::i18n::label(&item.label).to_owned()),
                        )
                        .child(
                            button(t, index == 0)
                                .id(("build-compare-reference", index))
                                .px_2()
                                .py_1()
                                .text_xs()
                                .child(if index == 0 {
                                    choose("Эталон", "Reference")
                                } else {
                                    choose("Сделать эталоном", "Set reference")
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.editor.compare_selection.baseline(&key);
                                    cx.notify();
                                })),
                        )
                })),
        );
        let rows = editor_comparison::rows(items, self.editor.compare_differences);
        for row in &rows {
            table = table.child(
                div()
                    .flex()
                    .border_b_1()
                    .border_color(rgba(t.border))
                    .child(
                        label_cell()
                            .text_color(rgb(t.muted))
                            .child(choose(row.label, row.english)),
                    )
                    .child(
                        base_cell()
                            .text_color(rgb(t.muted))
                            .child(number(row.baseline, row.unit)),
                    )
                    .children(row.values.iter().enumerate().map(|(index, value)| {
                        let mut col = cell()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(number(*value, row.unit));
                        if let Some((text, color)) =
                            delta(*value, row.baseline, row.unit, row.label, t.muted)
                        {
                            col = col.child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(color))
                                    .child(format!("{} {text}", choose("Δ база", "Δ base"))),
                            );
                        }
                        if index > 0
                            && items[index].same_conditions(first)
                            && let Some((text, color)) =
                                delta(*value, row.values[0], row.unit, row.label, t.muted)
                        {
                            col = col.child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(color))
                                    .child(format!("{} {text}", choose("Δ эталон", "Δ ref"))),
                            );
                        }
                        col
                    })),
            );
        }
        root = root.child(
            div()
                .id("build-compare-table")
                .w_full()
                .min_w_0()
                .max_h(px(480.))
                .overflow_scroll()
                .track_scroll(&self.editor.compare_scroll)
                .child(table),
        );
        if rows.is_empty() {
            root = root.child(div().text_sm().text_color(rgb(t.muted)).child(
                if self.editor.compare_differences {
                    choose(
                        "Нет различий в доступных основных характеристиках.",
                        "No differences in the available core statistics.",
                    )
                } else {
                    choose(
                        "Нет доступных основных характеристик.",
                        "No supported core statistics available.",
                    )
                },
            ));
        }
        root = root.child(div().text_xs().text_color(rgb(t.muted)).child(choose(
            "— означает отсутствие данных, не нулевое значение. Характеристики на базовом ранге каталога. Условный burst DPS не включает броню, сопротивления, урон статусов и перезарядку; это не оценка реального боя.",
            "— means unavailable, not zero. Stats use base catalogue rank. Conditional burst DPS excludes armor, resistances, status damage and reload; it is not real combat DPS.")));
        root = root.child(div().text_sm().child(choose(
            "Проверка расчётов по конфигурациям",
            "Calculation coverage by configuration",
        )));
        for item in items {
            let mut section = div()
                .flex()
                .flex_col()
                .gap_1()
                .border_b_1()
                .border_color(rgba(t.border))
                .pb_2()
                .child(div().text_sm().child(format!(
                    "{} · {}",
                    item.title,
                    crate::i18n::label(&item.label)
                )))
                .child(div().text_xs().text_color(rgb(t.muted)).child(format!(
                    "{} {}/{}",
                    choose("Вместимость:", "Capacity:"),
                    item.capacity.used,
                    item.capacity.available
                )));
            if item.rules != editor::RULES {
                section = section.child(div().text_xs().text_color(rgb(t.accent)).child(choose(
                    "Сохранено с прежней версией правил; вычислено текущим движком.",
                    "Saved under older rules; recalculated with the current engine.",
                )));
            }
            for error in &item.capacity.errors {
                section = section.child(
                    div()
                        .text_xs()
                        .text_color(rgb(0xee8877))
                        .child(tr(error.clone())),
                );
            }
            if item.capacity.used > item.capacity.available {
                section = section.child(div().text_xs().text_color(rgb(0xee8877)).child(choose(
                    "Превышена вместимость; билд может быть недопустимым в игре.",
                    "Capacity exceeded; the build may be invalid in-game.",
                )));
            }
            if item.result.applied.is_empty() && item.result.warnings.is_empty() {
                section = section.child(div().text_xs().text_color(rgb(t.muted)).child(choose(
                    "Движок не сообщил отдельных условных усилений или предупреждений.",
                    "The engine reported no separate conditional effects or warnings.",
                )));
            }
            for applied in &item.result.applied {
                section = section.child(
                    div()
                        .text_xs()
                        .text_color(rgb(t.muted))
                        .child(tr(format!("{} {applied}", choose("Учтено:", "Applied:")))),
                );
            }
            for warning in &item.result.warnings {
                section =
                    section.child(div().text_xs().text_color(rgb(t.accent)).child(tr(format!(
                        "{} {warning}",
                        choose("Не учтено / ограничение:", "Not included / limitation:")
                    ))));
            }
            root = root.child(section);
        }
        root
    }
}
