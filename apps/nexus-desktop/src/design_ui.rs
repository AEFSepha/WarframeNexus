//! Local preview design, informed by unslop by Damir Sokolovsky (@heydamir), CC BY 4.0.
//! https://github.com/heydamir/unslop
use crate::{Nexus, i18n::child as tr};
use gpui::{Context, Div, div, img, prelude::*, px, rgb, rgba};
use nexus_glass::{THEMES, Theme};

pub(crate) fn panel(t: Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_3()
        .p_4()
        .rounded(px(12.))
        .bg(rgba((t.background << 8) | 0x48))
        .border_1()
        .border_color(rgba((t.foreground << 8) | 0x14))
}

pub(crate) fn page(t: Theme) -> Div {
    panel(t)
        .w_full()
        .p_5()
        .gap_4()
        .rounded(px(16.))
        .bg(rgba(t.surface))
}

pub(crate) fn button(t: Theme, selected: bool) -> Div {
    div()
        .min_h(px(36.))
        .px_3()
        .py_2()
        .rounded(px(8.))
        .cursor_pointer()
        .text_sm()
        .line_height(px(20.))
        .border_1()
        .border_color(rgba(if selected {
            (t.accent << 8) | 0x48
        } else {
            (t.foreground << 8) | 0x14
        }))
        .bg(rgba(if selected {
            (t.accent << 8) | 0x18
        } else {
            (t.foreground << 8) | 0x04
        }))
        .text_color(rgb(if selected { t.accent } else { t.foreground }))
        .hover(move |el| {
            el.bg(rgba((t.foreground << 8) | 0x0c))
                .border_color(rgba((t.foreground << 8) | 0x28))
        })
}

pub(crate) fn primary(t: Theme) -> Div {
    button(t, false)
        .bg(rgb(t.accent))
        .border_color(rgb(t.accent))
        .text_color(rgb(t.background))
        .hover(move |el| el.bg(rgba((t.accent << 8) | 0xdd)))
}

pub(crate) fn tab(t: Theme, selected: bool) -> Div {
    button(t, selected)
        .bg(rgba(0))
        .rounded_none()
        .border_0()
        .border_b_2()
        .border_color(rgba(if selected { (t.accent << 8) | 0xff } else { 0 }))
}

pub(crate) fn heading(t: Theme, title: &str, description: &str) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .min_w_0()
        .child(
            div()
                .text_size(px(24.))
                .line_height(px(32.))
                .text_color(rgb(t.foreground))
                .child(tr(title.to_owned())),
        )
        .when(!description.is_empty(), |el| {
            el.child(
                div()
                    .text_sm()
                    .line_height(px(20.))
                    .text_color(rgb(t.muted))
                    .child(tr(description.to_owned())),
            )
        })
}

pub(crate) fn metric(t: Theme, label: &str, value: String) -> Div {
    panel(t)
        .flex_1()
        .min_w(px(140.))
        .gap_2()
        .child(
            div()
                .text_xs()
                .text_color(rgb(t.muted))
                .child(tr(label.to_owned())),
        )
        .child(
            div()
                .text_size(px(28.))
                .line_height(px(32.))
                .child(tr(value)),
        )
}

impl Nexus {
    pub(crate) fn home_view(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let profile = self.profile.view.as_ref().map(|view| &view.profile);
        let inventory = profile.map(|p| p.inventory.len()).unwrap_or_default();
        let goals = profile
            .map(|p| p.goals.iter().filter(|g| g.active && !g.completed).count())
            .unwrap_or_default();
        let mut root = page(t)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_5()
                    .child(img(self.icon.clone()).size(px(64.)).flex_shrink_0())
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_4()
                            .child(heading(
                                t,
                                "Арсенал и планы",
                                "Предметы, реликвии и билды — рядом с твоей коллекцией",
                            ))
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .gap_2()
                                    .child(
                                        primary(t)
                                            .id("open-encyclopedia")
                                            .child(tr("Открыть библиотеку"))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.navigate(1, cx);
                                                this.search_now(cx);
                                            })),
                                    )
                                    .child(
                                        button(t, false)
                                            .id("home-sync")
                                            .child(tr(if self.core.syncing {
                                                "Обновление…"
                                            } else {
                                                "Обновить каталог"
                                            }))
                                            .on_click(
                                                cx.listener(|this, _, _, cx| this.sync_catalog(cx)),
                                            ),
                                    ),
                            ),
                    ),
            )
            .child(
                div()
                    .grid()
                    .grid_cols(if self.compact { 2 } else { 4 })
                    .gap_3()
                    .child(metric(
                        t,
                        "Предметов в каталоге",
                        self.core.stats.count.to_string(),
                    ))
                    .child(metric(t, "Записей в коллекции", inventory.to_string()))
                    .child(metric(t, "Активных целей", goals.to_string()))
                    .child(metric(
                        t,
                        "Сохранённых билдов",
                        self.editor.saved.len().to_string(),
                    )),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(t.muted))
                    .child(tr(self.startup.status.clone())),
            )
            .child(div().text_size(px(18.)).child(tr("Быстрый переход")));
        let mut links = div().grid().grid_cols(2).gap_3();
        for (index, title, description) in [
            (2, "Реликвии", "Награды, цены и смешанный отряд"),
            (3, "Состояние мира", "Циклы, разломы и события"),
            (6, "Планировщик", "Цели, ресурсы и кузница"),
            (8, "Конструктор", "Моды и характеристики снаряжения"),
        ] {
            links = links.child(
                button(t, false)
                    .id(("home-link", index))
                    .flex_1()
                    .min_w(px(220.))
                    .p_4()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(crate::library_ui::library_icon(crate::ICONS[index]))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .flex_1()
                            .min_w_0()
                            .child(tr(title))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(t.muted))
                                    .child(tr(description)),
                            ),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.navigate(index, cx))),
            );
        }
        root = root.child(links);
        if let Some(error) = &self.core.error {
            root = root.child(
                div()
                    .text_sm()
                    .text_color(rgb(t.accent))
                    .child(tr(error.clone())),
            );
        }
        root
    }

    pub(crate) fn companion_preview(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        page(t).child(heading(t, "Cephalon", "Локальный помощник с проверяемыми источниками"))
            .child(panel(t).gap_4()
                .child(div().text_size(px(18.)).child(tr("Раздел в разработке")))
                .child(div().text_sm().text_color(rgb(t.muted)).child(tr("Помощник ещё не подключён. Каталог предметов и планирование доступны в своих разделах.")))
                .child(div().flex().flex_wrap().gap_2()
                    .child(button(t, false).id("companion-library").child(tr("Библиотека"))
                        .on_click(cx.listener(|this, _, _, cx| this.navigate(1, cx))))
                    .child(button(t, false).id("companion-planner").child(tr("Планировщик"))
                        .on_click(cx.listener(|this, _, _, cx| this.navigate(6, cx))))))
    }
}
