//! Local preview design, informed by unslop by Damir Sokolovsky (@heydamir), CC BY 4.0.
//! https://github.com/heydamir/unslop
use crate::{Nexus, i18n::child as tr};
use gpui::{Context, Div, div, prelude::*, px, rgb, rgba};
use nexus_glass::{THEMES, Theme};

#[path = "home_ui.rs"]
mod home_ui;

pub(crate) const CARD_RADIUS: f32 = 12.;
pub(crate) const CONTROL_RADIUS: f32 = 8.;
pub(crate) const CONTROL_HEIGHT: f32 = 36.;

pub(crate) fn panel(t: Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_3()
        .p_4()
        .rounded(px(CARD_RADIUS))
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
        .min_h(px(CONTROL_HEIGHT))
        .px_3()
        .py_2()
        .rounded(px(CONTROL_RADIUS))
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
            el.bg(rgba(if selected {
                (t.accent << 8) | 0x24
            } else {
                (t.foreground << 8) | 0x0c
            }))
            .border_color(rgba(if selected {
                (t.accent << 8) | 0x68
            } else {
                (t.foreground << 8) | 0x28
            }))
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
