use crate::Nexus;
use crate::design_ui::{accessible_button, button, panel};
use crate::i18n::child as tr;
use gpui::{Context, Div, ScrollHandle, div, prelude::*, px, rgb, rgba};
use nexus_domain::{
    catalog::CatalogItem,
    comparison::{self, AddError, Selection},
};
use nexus_glass::THEMES;

#[derive(Default)]
pub(crate) struct ComparisonState {
    pub selection: Selection,
    pub open: bool,
    pub differences_only: bool,
    pub message: Option<String>,
    pub outer_scroll: ScrollHandle,
    scroll: ScrollHandle,
}
fn compare_delta_color(
    label: &str,
    value: &comparison::Cell,
    base: &comparison::Cell,
    muted: u32,
) -> u32 {
    let (comparison::Cell::Number(n, unit), comparison::Cell::Number(b, base_unit)) = (value, base)
    else {
        return muted;
    };
    if unit != base_unit || (n - b).abs() < 0.000001 {
        return muted;
    }
    let lower_better = matches!(label, "Перезарядка" | "Изготовление" | "Время изготовления");
    let higher_better = matches!(
        label,
        "Здоровье"
            | "Щиты"
            | "Броня"
            | "Энергия"
            | "Скорость бега"
            | "Базовый урон"
            | "Критический шанс"
            | "Критический множитель"
            | "Шанс статуса"
            | "Темп стрельбы / атак"
            | "Мультивыстрел"
            | "Магазин"
            | "Боезапас"
    );
    if !lower_better && !higher_better {
        return muted;
    }
    if (n > b) != lower_better {
        0x8bc49a
    } else {
        0xee8877
    }
}
fn name(item: &CatalogItem) -> String {
    if crate::i18n::is_english() || item.name_ru.is_empty() {
        item.name.clone()
    } else {
        item.name_ru.clone()
    }
}
impl Nexus {
    pub(crate) fn toggle_compare(&mut self, item: CatalogItem, cx: &mut Context<Self>) {
        self.comparison.message = None;
        if self.comparison.selection.contains(&item.id) {
            self.comparison.selection.remove(&item.id);
        } else if let Err(error) = self.comparison.selection.add(item) {
            self.comparison.message = Some(match error {
                AddError::Full => "Уже выбрано четыре предмета. Убери один из сравнения.".into(),
                AddError::DifferentCategory => "Выбери предмет той же категории или очисти подборку. Разные категории оружия можно сравнивать вместе.".into(),
            });
        }
        cx.notify();
    }
    fn scroll_comparison(&mut self, step: f32, cx: &mut Context<Self>) {
        let mut offset = self.comparison.scroll.offset();
        offset.x = (offset.x + px(step))
            .max(-self.comparison.scroll.max_offset().x)
            .min(px(0.));
        self.comparison.scroll.set_offset(offset);
        cx.notify();
    }
    pub(crate) fn open_comparison(&mut self, cx: &mut Context<Self>) {
        self.remember_navigation();
        self.comparison.open = true;
        self.transition += 1;
        cx.notify();
    }
    pub(crate) fn close_comparison(&mut self, cx: &mut Context<Self>) {
        self.navigation_back(cx);
    }
    pub(crate) fn comparison_tray(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let items = self.comparison.selection.items();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .items_center()
                    .child(
                        button(t, !items.is_empty())
                            .id("comparison-open")
                            .text_xs()
                            .child(tr(format!(
                                "Сравнить · {}/{} →",
                                items.len(),
                                comparison::LIMIT
                            )))
                            .on_click(cx.listener(|this, _, _, cx| this.open_comparison(cx))),
                    )
                    .when(!items.is_empty(), |el| {
                        el.child(
                            button(t, false)
                                .id("comparison-clear")
                                .text_xs()
                                .child(tr("Очистить подборку"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.comparison.selection.clear();
                                    this.comparison.message = None;
                                    cx.notify();
                                })),
                        )
                    })
                    .children(items.iter().enumerate().map(|(index, item)| {
                        let item = item.clone();
                        button(t, false)
                            .id(("comparison-chip", index))
                            .text_xs()
                            .child(tr(format!("{} ×", name(&item))))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.toggle_compare(item.clone(), cx)
                            }))
                    })),
            )
            .when_some(self.comparison.message.clone(), |el, message| {
                el.child(div().text_sm().text_color(rgb(t.accent)).child(tr(message)))
            })
    }
    pub(crate) fn comparison_view(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let items = self.comparison.selection.items();
        let rows = comparison::rows(items, self.comparison.differences_only);
        let width = 200. + 200. * items.len() as f32;
        let cell = || div().w(px(200.)).flex_shrink_0().p_3().text_sm();
        let mut table = div().w(px(width)).flex().flex_col();
        table = table.child(
            div()
                .flex()
                .bg(rgba(t.surface))
                .border_b_1()
                .border_color(rgba(t.border))
                .child(tr(cell().child(tr("Характеристика"))))
                .children(items.iter().enumerate().map(|(index, item)| {
                    let baseline_id = item.id.clone();
                    let remove = item.clone();
                    let detail_id = item.id.clone();
                    cell()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(div().text_color(rgb(t.accent)).child(tr(name(item))))
                        .when(
                            !crate::i18n::is_english() && name(item) != item.name,
                            |el| {
                                el.child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(t.muted))
                                        .child(item.name.clone()),
                                )
                            },
                        )
                        .child(
                            button(t, index == 0)
                                .id(("comparison-base", index))
                                .px_2()
                                .py_1()
                                .text_xs()
                                .child(tr(if index == 0 {
                                    "База сравнения"
                                } else {
                                    "Сделать базой"
                                }))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.comparison.selection.baseline(&baseline_id);
                                    cx.notify();
                                })),
                        )
                        .child(
                            div()
                                .flex()
                                .gap_1()
                                .child(
                                    button(t, false)
                                        .id(("comparison-detail", index))
                                        .px_2()
                                        .py_1()
                                        .text_xs()
                                        .child(tr("Карточка →"))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.open_full_item(detail_id.clone(), cx)
                                        })),
                                )
                                .child(
                                    button(t, false)
                                        .id(("comparison-remove", index))
                                        .px_2()
                                        .py_1()
                                        .text_xs()
                                        .child(tr("Убрать"))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.toggle_compare(remove.clone(), cx)
                                        })),
                                ),
                        )
                })),
        );
        for row in rows.iter() {
            table = table.child(
                div()
                    .flex()
                    .border_b_1()
                    .border_color(rgba(t.border))
                    .child(tr(cell().text_color(rgb(t.muted)).child(tr(
                        match row.label {
                            "Обмен" => crate::i18n::choose("Обмен", "Trade"),
                            "Шум" => crate::i18n::choose("Шум", "Noise"),
                            _ => row.label,
                        },
                    ))))
                    .children(row.cells.iter().enumerate().map(|(index, value)| {
                        cell()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(tr(match (row.label, value) {
                                ("Шум", comparison::Cell::Text(raw)) => {
                                    crate::item_page_ui::item_stat_value(
                                        "noise",
                                        &serde_json::Value::String(raw.clone()),
                                    )
                                }
                                ("Обмен", comparison::Cell::Text(raw)) => match raw.as_str() {
                                    "Официально разрешён" => crate::i18n::choose(
                                        "Официально разрешён",
                                        "Official rule permits trade",
                                    )
                                    .into(),
                                    "Каталог: да" => {
                                        crate::i18n::choose("Каталог: да", "Catalogue: yes").into()
                                    }
                                    "Каталог: нет" => {
                                        crate::i18n::choose("Каталог: нет", "Catalogue: no").into()
                                    }
                                    _ => raw.clone(),
                                },
                                _ => value.display(),
                            }))
                            .when(index > 0, |el| {
                                el.when_some(value.delta(&row.cells[0]), |el, delta| {
                                    el.child(
                                        div()
                                            .text_xs()
                                            .text_color(rgb(compare_delta_color(
                                                row.label,
                                                value,
                                                &row.cells[0],
                                                t.muted,
                                            )))
                                            .child(tr(delta)),
                                    )
                                })
                            })
                    })),
            );
        }
        let mut body=panel(t).w_full().h_full().min_h(px(540.)).gap_3()
            .child(div().flex().flex_wrap().gap_2().items_center()
                .child(accessible_button(t,false,"comparison-back",crate::i18n::choose("Назад","Back")).child(tr("← Назад"))
                    .on_click(cx.listener(|this,_,_,cx|this.close_comparison(cx))))
                .child(div().text_2xl().line_height(gpui::px(32.)).child(tr("Сравнение предметов")))
                .child(accessible_button(t,self.comparison.differences_only,"comparison-differences",crate::i18n::choose("Только различия","Differences only"))
                    .child(tr(if self.comparison.differences_only {"Только различия · вкл."}else{"Только различия"}))
                    .on_click(cx.listener(|this,_,_,cx| {
                        this.comparison.differences_only= !this.comparison.differences_only;cx.notify();
                    })))
                .child(accessible_button(t,false,"comparison-left",crate::i18n::choose("Прокрутить влево","Scroll left")).px_3().py_1().child(tr("←"))
                    .on_click(cx.listener(|this,_,_,cx|this.scroll_comparison(200.,cx))))
                .child(accessible_button(t,false,"comparison-right",crate::i18n::choose("Прокрутить вправо","Scroll right")).px_3().py_1().child(tr("→"))
                    .on_click(cx.listener(|this,_,_,cx|this.scroll_comparison(-200.,cx)))))
            .child(div().text_sm().text_color(rgb(t.muted)).child(crate::i18n::choose(
                "Базовые поля каталога без модов. Разница относительно первой колонки; «—» — нет данных. Цвет обозначает обычное направление улучшения, а неоднозначные параметры нейтральны.",
                "Base catalogue fields without mods. Differences refer to the first column; — means unavailable. Color marks the usual direction of improvement; ambiguous values stay neutral.")))
            .child(self.comparison_tray(cx));
        if items.len() < 2 {
            body = body.child(div().text_sm().child(tr(
                "Добавь хотя бы два предмета кнопкой «+ Сравнить» в энциклопедии.",
            )));
        }
        if !items.is_empty() {
            body = body.child(
                div()
                    .id("comparison-scroll")
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .overflow_scroll()
                    .track_scroll(&self.comparison.scroll)
                    .child(tr(table)),
            );
            if rows.is_empty() {
                body = body.child(div().text_sm().child(tr(if self.comparison.differences_only {
                    "Различий в поддержанных полях нет. Отключи фильтр, чтобы увидеть все значения."
                } else {
                    "В этих карточках нет поддержанных параметров для таблицы."
                })));
            }
        }
        body.child(div().text_xs().text_color(rgb(t.muted)).child(tr(
            "← / → — прокрутка колонок. Снимки хранятся до закрытия приложения; после обновления каталога выбери предметы заново.")))
    }
}
