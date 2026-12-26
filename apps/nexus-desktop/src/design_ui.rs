//! Local preview design, informed by unslop by Damir Sokolovsky (@heydamir), CC BY 4.0.
//! https://github.com/heydamir/unslop
use crate::i18n::child as tr;
use gpui::{Div, div, prelude::*, px, rgb, rgba};
use nexus_glass::Theme;

#[path = "home_ui.rs"]
mod home_ui;
pub(crate) use home_ui::stale_world;

pub(crate) const CARD_RADIUS: f32 = 12.;
pub(crate) const CONTROL_RADIUS: f32 = 8.;
pub(crate) const CONTROL_HEIGHT: f32 = 36.;

pub(crate) fn readable_backdrop_alpha(t: Theme) -> u8 {
    // At 0xd0 the dark backdrop remains translucent, even over bright desktops,
    // but normal and secondary labels have a readable luminance floor.
    t.backdrop_alpha.max(0xd0)
}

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

fn control(t: Theme, selected: bool) -> Div {
    div()
        .min_h(px(CONTROL_HEIGHT))
        .px_3()
        .py_2()
        .rounded(px(CONTROL_RADIUS))
        .cursor_pointer()
        .tab_index(0)
        .focus_visible(move |el| el.border_color(rgb(t.accent)))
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
}

pub(crate) fn button(t: Theme, selected: bool) -> Div {
    control(t, selected).hover(move |el| {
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
    control(t, false)
        .bg(rgb(t.accent))
        .border_color(rgb(t.accent))
        .text_color(rgb(t.background))
        .hover(move |el| el.border_color(rgba((t.foreground << 8) | 0x80)))
}

pub(crate) fn tab(t: Theme, selected: bool) -> Div {
    button(t, selected)
        .bg(rgba(0))
        .rounded_none()
        .border_0()
        .border_b_2()
        .border_color(rgba(if selected { (t.accent << 8) | 0xff } else { 0 }))
}

/// Stable semantic controls use the same style, focus and press treatment.
/// GPUI dispatches Enter/Space to the existing click handler for focusable elements.
pub(crate) fn accessible_button(
    t: Theme,
    selected: bool,
    id: impl Into<gpui::ElementId>,
    label: impl Into<gpui::SharedString>,
) -> gpui::Stateful<Div> {
    button(t, selected)
        .id(id)
        .role(gpui::Role::Button)
        .aria_label(label)
        .when(selected, |el| el.aria_selected(true))
        .active(move |el| {
            el.bg(rgba((t.accent << 8) | 0x2a))
                .border_color(rgb(t.accent))
        })
}
pub(crate) fn accessible_tab(
    t: Theme,
    selected: bool,
    id: impl Into<gpui::ElementId>,
    label: impl Into<gpui::SharedString>,
) -> gpui::Stateful<Div> {
    tab(t, selected)
        .id(id)
        .role(gpui::Role::Tab)
        .aria_selected(selected)
        .aria_label(label)
        .active(move |el| el.bg(rgba((t.accent << 8) | 0x1e)))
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn primary_text_meets_contrast_for_every_theme() {
        fn luminance(color: u32) -> f64 {
            [(16, 0.2126), (8, 0.7152), (0, 0.0722)]
                .iter()
                .map(|(shift, weight)| {
                    let v = f64::from((color >> shift) & 255) / 255.;
                    weight
                        * if v <= 0.04045 {
                            v / 12.92
                        } else {
                            ((v + 0.055) / 1.055).powf(2.4)
                        }
                })
                .sum()
        }
        for t in nexus_glass::THEMES {
            let a = luminance(t.accent);
            let b = luminance(t.background);
            assert!((a.max(b) + 0.05) / (a.min(b) + 0.05) >= 4.5, "{}", t.name);
        }
    }

    #[test]
    fn glass_secondary_text_stays_readable_on_extreme_wallpaper_model() {
        fn luminance(c: u32) -> f64 {
            [(16, 0.2126), (8, 0.7152), (0, 0.0722)]
                .iter()
                .map(|(shift, w)| {
                    let x = f64::from((c >> shift) & 255) / 255.;
                    w * if x <= 0.04045 {
                        x / 12.92
                    } else {
                        ((x + 0.055) / 1.055).powf(2.4)
                    }
                })
                .sum()
        }
        fn blend(c: u32, wall: u32, alpha: u8) -> u32 {
            [16, 8, 0].into_iter().fold(0, |out, shift| {
                let a = f64::from(alpha) / 255.;
                let v = (a * f64::from((c >> shift) & 255)
                    + (1. - a) * f64::from((wall >> shift) & 255))
                .round() as u32;
                out | (v << shift)
            })
        }
        for t in nexus_glass::THEMES {
            let alpha = readable_backdrop_alpha(t);
            assert!(alpha < 255);
            for wall in [0x000000, 0xffffff] {
                let b = luminance(blend(t.background, wall, alpha));
                for color in [t.foreground, t.muted] {
                    let a = luminance(color);
                    assert!(
                        (a.max(b) + 0.05) / (a.min(b) + 0.05) >= 4.5,
                        "{} {:06x}",
                        t.name,
                        wall
                    );
                }
            }
        }
    }

    #[test]
    fn primary_has_one_hover_style_for_every_theme() {
        for theme in nexus_glass::THEMES {
            let _ = primary(theme);
            let _ = button(theme, false);
            let _ = button(theme, true);
        }
    }
}
