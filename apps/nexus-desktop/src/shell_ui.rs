use crate::{
    FocusSearch, GoBack, ICONS, NavigateBack, NavigateForward, Nexus, SECTIONS, ToggleFullscreen,
};
use gpui::{
    Animation, AnimationExt, Context, Div, Focusable, Window, div, img, prelude::*, px, rgb, rgba,
};
use nexus_glass::{THEMES, button, panel};

impl Nexus {
    pub(crate) fn shell(
        &self,
        content: Div,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl gpui::IntoElement {
        let t = THEMES[self.theme];
        let collapsed = self.sidebar_collapsed;
        let nav_button = |index: usize| {
            button(t, self.section == index)
                .id(("dock", index))
                .w_full()
                .h(px(42.))
                .px_3()
                .flex()
                .items_center()
                .gap_3()
                .when(collapsed, |el| el.justify_center())
                .child(
                    div()
                        .font_family("Segoe MDL2 Assets")
                        .text_size(px(21.))
                        .text_color(rgb(t.accent))
                        .child(ICONS[index]),
                )
                .when(!collapsed, |el| {
                    el.child(div().whitespace_nowrap().text_sm().child(if index == 3 {
                        "Мир"
                    } else {
                        SECTIONS[index]
                    }))
                })
                .tooltip(move |_, cx| cx.new(|_| NavTooltip(SECTIONS[index])).into())
                .on_click(cx.listener(move |this, _, _, cx| this.navigate(index, cx)))
        };
        let sidebar = panel(t)
            .w(px(if collapsed { 64. } else { 212. }))
            .h_full()
            .min_h_0()
            .flex_shrink_0()
            .p_2()
            .gap_2()
            .child(
                button(t, false)
                    .id("sidebar-toggle")
                    .h(px(42.))
                    .px_3()
                    .flex()
                    .items_center()
                    .gap_3()
                    .when(collapsed, |el| el.justify_center())
                    .child(
                        div()
                            .font_family("Segoe MDL2 Assets")
                            .text_size(px(21.))
                            .child("\u{e700}"),
                    )
                    .when(!collapsed, |el| el.child("Меню"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.sidebar_collapsed = !this.sidebar_collapsed;
                        this.save_preferences();
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .id("sidebar-sections")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .children((0..10).map(nav_button)),
            )
            .child(nav_button(10));
        let header = div()
            .flex()
            .items_center()
            .gap_2()
            .min_w_0()
            .child(
                div()
                    .id("window-drag")
                    .flex_1()
                    .min_w_0()
                    .h(px(48.))
                    .window_control_area(gpui::WindowControlArea::Drag)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .text_color(rgb(t.accent))
                            .child(img(self.icon.clone()).size(px(28.)))
                            .when(!self.compact, |el| el.child("WARFRAME NEXUS")),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(t.muted))
                            .child(SECTIONS[self.section]),
                    ),
            )
            .when(
                self.section != 1 || self.core.full_page || self.comparison.open,
                |el| {
                    el.child(
                        div()
                            .w(px(if self.compact { 225. } else { 320. }))
                            .min_w_0()
                            .rounded(px(12.))
                            .border_1()
                            .border_color(rgba(t.border))
                            .bg(rgba(t.surface))
                            .child(self.search.clone()),
                    )
                },
            )
            .child(
                button(t, false)
                    .id("minimize")
                    .px_3()
                    .child("—")
                    .on_click(|_, window, _| window.minimize_window()),
            )
            .child(
                button(t, false)
                    .id("maximize")
                    .px_3()
                    .child(if window.is_maximized() { "❐" } else { "□" })
                    .on_click(|_, window, _| toggle_maximize(window)),
            )
            .child(
                button(t, false)
                    .id("fullscreen")
                    .px_3()
                    .child(if window.is_fullscreen() { "↙" } else { "⛶" })
                    .on_click(|_, window, _| window.toggle_fullscreen()),
            )
            .child(
                button(t, false)
                    .id("close")
                    .px_3()
                    .child("×")
                    .on_click(|_, window, _| window.remove_window()),
            );
        let workspace =
            div()
                .flex_1()
                .min_w_0()
                .h_full()
                .flex()
                .flex_col()
                .gap_3()
                .child(header)
                .when(
                    self.section != 10 && self.updates.available.is_some(),
                    |el| {
                        el.child(
                            button(t, true)
                                .id("update-notice")
                                .child("Доступна новая версия Nexus · открыть обновления →")
                                .on_click(cx.listener(|this, _, _, cx| this.navigate(10, cx))),
                        )
                    },
                )
                .when(self.foundry_ready() > 0, |el| {
                    el.child(
                        button(t, true)
                            .id("foundry-notification")
                            .text_sm()
                            .child(format!(
                                "Кузница: готово {} · открыть →",
                                self.foundry_ready()
                            ))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.foundry.filter = 1;
                                this.open_foundry(cx);
                            })),
                    )
                })
                .child(
                    div()
                        .id("content")
                        .track_scroll(if self.comparison.open {
                            &self.comparison.outer_scroll
                        } else if self.core.full_page {
                            &self.core.full_outer_scroll
                        } else {
                            &self.section_scroll[self.section]
                        })
                        .flex_1()
                        .min_h_0()
                        .min_w_0()
                        .overflow_y_scroll()
                        .overflow_x_hidden()
                        .child(
                            content.with_animation(
                                ("section-enter", self.transition),
                                Animation::new(std::time::Duration::from_millis(
                                    if self.performance { 1 } else { 220 },
                                ))
                                .with_easing(gpui::ease_out_quint()),
                                |el, delta| el.opacity(delta).relative().top(px((1. - delta) * 8.)),
                            ),
                        ),
                )
                .child(div().text_xs().text_color(rgb(t.muted)).child(format!(
                    "NEXUS CORE · {} предметов · Ctrl+K — поиск · F11 — полный экран",
                    self.core.stats.count
                )));
        div()
            .id("nexus-root")
            .key_context("Nexus")
            .on_mouse_down(
                gpui::MouseButton::Navigate(gpui::NavigationDirection::Back),
                cx.listener(|this, _, _, cx| {
                    this.navigation_back(cx);
                    cx.stop_propagation();
                }),
            )
            .on_mouse_down(
                gpui::MouseButton::Navigate(gpui::NavigationDirection::Forward),
                cx.listener(|this, _, _, cx| {
                    this.navigation_forward(cx);
                    cx.stop_propagation();
                }),
            )
            .on_action(cx.listener(|this, _: &NavigateBack, _, cx| this.navigation_back(cx)))
            .on_action(cx.listener(|this, _: &NavigateForward, _, cx| this.navigation_forward(cx)))
            .on_action(cx.listener(|this, _: &FocusSearch, window, cx| {
                this.navigate(1, cx);
                window.focus(&this.search.focus_handle(cx), cx);
            }))
            .on_action(|_: &ToggleFullscreen, window, _| window.toggle_fullscreen())
            .on_action(cx.listener(|this, _: &GoBack, window, cx| {
                if window.is_fullscreen() {
                    window.toggle_fullscreen();
                } else if this.comparison.open {
                    this.close_comparison(cx);
                } else if this.core.full_page {
                    this.back_item(cx);
                } else if this.section == 8 && this.editor.active {
                    this.editor_library(cx);
                } else if this.section == 7 && this.builds.slug.is_some() {
                    this.build_back(cx);
                }
            }))
            .size_full()
            .flex()
            .gap_3()
            .p_3()
            .font_family("Segoe UI")
            .text_color(rgb(t.foreground))
            .bg(rgba(
                (t.background << 8)
                    | if self.performance {
                        0xff
                    } else {
                        u32::from(t.backdrop_alpha)
                    },
            ))
            .child(sidebar)
            .child(workspace)
    }
}

struct NavTooltip(&'static str);
impl gpui::Render for NavTooltip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
        div()
            .p_2()
            .rounded_md()
            .bg(rgb(0x202832))
            .text_color(rgb(0xf0f2f4))
            .text_sm()
            .child(self.0)
    }
}

// GPUI 0.3 on Windows only maximizes in zoom_window; restore via Win32.
pub(crate) fn toggle_maximize(window: &Window) {
    #[cfg(windows)]
    if window.is_maximized() && !window.is_fullscreen() {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use windows::Win32::{
            Foundation::HWND,
            UI::WindowsAndMessaging::{SW_RESTORE, ShowWindowAsync},
        };
        if let Ok(handle) = HasWindowHandle::window_handle(window)
            && let RawWindowHandle::Win32(handle) = handle.as_raw()
        {
            unsafe {
                let _ = ShowWindowAsync(HWND(handle.hwnd.get() as *mut _), SW_RESTORE);
            }
            return;
        }
    }
    if !window.is_fullscreen() {
        window.zoom_window();
    }
}
