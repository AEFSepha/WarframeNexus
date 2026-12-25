use crate::design_ui::{button, panel};
use crate::i18n::child as tr;
use crate::{
    FocusSearch, GoBack, ICONS, NavigateBack, NavigateForward, Nexus, SECTIONS, ToggleFullscreen,
};
use gpui::{Animation, AnimationExt, Context, Div, Window, div, img, prelude::*, px, rgb, rgba};
use nexus_glass::THEMES;

// Original monochrome Foundry mark: a diagonal hammer head with a short
// strike spark above an anvil. GPUI tints the SVG mask like the Segoe icons.
const FOUNDRY_ICON: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><g fill="none" stroke="white" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M4.5 6.5 7.4 3.6l5.8 5.8-2.9 2.9zM8.9 5.1l5-4 2.3 2.3-5 4"/><path d="M2.6 15.3h18.8l-3.7 3.2H14l-1.5 1.7v1.1h3.2M2.6 15.3l3.5 3.2H9l1.5 1.7v1.1H7.3M7.3 21.3h8.4"/><path d="M14.4 12.7l1.1-1.2M16.5 13.6l1.6-.4"/></g></svg>"#;

impl Nexus {
    pub(crate) fn shell(
        &self,
        content: Div,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl gpui::IntoElement {
        let t = THEMES[self.theme];
        let collapsed = self.sidebar_width < 100.;
        let label_opacity = ((self.sidebar_width - 100.) / 56.).clamp(0., 1.);
        let nav_button = |index: usize| {
            crate::library_ui::library_control(t, self.section == index)
                .id(("dock", index))
                .tab_index(0)
                .focus_visible(move |el| el.border_color(rgb(t.accent)))
                .justify_start()
                .w_full()
                .h(px(crate::design_ui::CONTROL_HEIGHT))
                .px_3()
                .flex()
                .items_center()
                .gap_3()
                .when(collapsed, |el| el.justify_center())
                .child(if index == crate::FOUNDRY_SECTION {
                    gpui::svg()
                        .data(FOUNDRY_ICON)
                        .size(px(20.))
                        .flex_shrink_0()
                        .text_color(rgb(if self.section == index {
                            t.accent
                        } else {
                            t.muted
                        }))
                        .into_any_element()
                } else {
                    div()
                        .font_family("Segoe MDL2 Assets")
                        .w(px(20.))
                        .flex_shrink_0()
                        .text_size(px(18.))
                        .text_color(rgb(if self.section == index {
                            t.accent
                        } else {
                            t.muted
                        }))
                        .child(tr(ICONS[index]))
                        .into_any_element()
                })
                .when(!collapsed, |el| {
                    el.child(
                        div()
                            .whitespace_nowrap()
                            .min_w_0()
                            .truncate()
                            .text_sm()
                            .opacity(label_opacity)
                            .child(tr(if index == 3 {
                                "Мир"
                            } else if index == crate::FOUNDRY_SECTION {
                                crate::i18n::choose("Кузница", "Foundry")
                            } else {
                                SECTIONS[index]
                            })),
                    )
                })
                .tooltip(move |_, cx| cx.new(|_| NavTooltip(SECTIONS[index])).into())
                .on_key_down(cx.listener(move |this, event: &gpui::KeyDownEvent, _, cx| {
                    if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                        this.close_quick_search(cx);
                        this.navigate_sidebar(index, cx);
                        cx.stop_propagation();
                    }
                }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.close_quick_search(cx);
                    this.navigate_sidebar(index, cx);
                }))
        };
        let sidebar = panel(t)
            .w(px(self.sidebar_width))
            .overflow_hidden()
            .h_full()
            .min_h_0()
            .flex_shrink_0()
            .p_2()
            .gap_2()
            .child(
                crate::library_ui::library_control(t, false)
                    .id("sidebar-toggle")
                    .justify_start()
                    .h(px(crate::design_ui::CONTROL_HEIGHT))
                    .px_3()
                    .flex()
                    .items_center()
                    .gap_3()
                    .when(collapsed, |el| el.justify_center())
                    .child(
                        div()
                            .font_family("Segoe MDL2 Assets")
                            .text_size(px(18.))
                            .child(tr("\u{e700}")),
                    )
                    .when(!collapsed, |el| {
                        el.child(div().opacity(label_opacity).child(tr("Меню")))
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.toggle_sidebar(cx);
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
                    .children(
                        (0..4)
                            .chain(std::iter::once(crate::STAR_CHART_SECTION))
                            .chain(4..7)
                            .chain(std::iter::once(crate::FOUNDRY_SECTION))
                            .chain(7..10)
                            .map(nav_button),
                    ),
            )
            .child(tr(nav_button(10)));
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
                            .when(!self.compact, |el| el.child(tr("WARFRAME NEXUS"))),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(t.muted))
                            .child(tr(SECTIONS[self.section])),
                    ),
            )
            .when(
                self.quick_search.is_none() && (self.core.full_page || self.comparison.open),
                |el| {
                    el.child(
                        div()
                            .w(px(if self.compact { 225. } else { 320. }))
                            .min_w_0()
                            .rounded(px(12.))
                            .border_1()
                            .border_color(rgba(t.border))
                            .bg(rgba(t.surface))
                            .child(tr(self.search.clone())),
                    )
                },
            )
            .child(
                crate::library_ui::library_control(t, false)
                    .id("minimize")
                    .px_3()
                    .child(crate::library_ui::library_icon("\u{e921}"))
                    .on_click(|_, window, _| window.minimize_window()),
            )
            .child(
                crate::library_ui::library_control(t, false)
                    .id("maximize")
                    .px_3()
                    .child(crate::library_ui::library_icon(if window.is_maximized() {
                        "\u{e923}"
                    } else {
                        "\u{e922}"
                    }))
                    .on_click(|_, window, _| toggle_maximize(window)),
            )
            .child(
                crate::library_ui::library_control(t, false)
                    .id("fullscreen")
                    .px_3()
                    .child(crate::library_ui::library_icon(if window.is_fullscreen() {
                        "\u{e73f}"
                    } else {
                        "\u{e740}"
                    }))
                    .on_click(|_, window, _| window.toggle_fullscreen()),
            )
            .child(
                crate::library_ui::library_control(t, false)
                    .id("close")
                    .px_3()
                    .child(crate::library_ui::library_icon("\u{e8bb}"))
                    .on_click(cx.listener(|this, _, window, cx| this.close_or_tray(window, cx))),
            );
        let workspace = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .gap_3()
            .child(header)
            .when(self.quick_search.is_some(), |el| {
                let mut results = panel(t)
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(tr(crate::i18n::choose("Быстрый поиск", "Quick search")))
                            .child(
                                button(t, false)
                                    .id("close-quick-search")
                                    .child("×")
                                    .on_click(
                                        cx.listener(|this, _, _, cx| this.close_quick_search(cx)),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .rounded(px(8.))
                            .border_1()
                            .border_color(rgba(t.border))
                            .bg(rgba(t.surface))
                            .child(tr(self.search.clone())),
                    );
                if self.core.searching {
                    results = results.child(
                        div()
                            .text_sm()
                            .text_color(rgb(t.muted))
                            .child(tr(crate::i18n::choose("Поиск…", "Searching…"))),
                    );
                } else if self.core.query.trim().is_empty() {
                    results = results.child(div().text_sm().text_color(rgb(t.muted)).child(tr(
                        crate::i18n::choose("Введите название предмета", "Enter an item name"),
                    )));
                } else if self.core.items.is_empty() {
                    results = results.child(
                        div()
                            .text_sm()
                            .text_color(rgb(t.muted))
                            .child(tr(crate::i18n::choose("Ничего не найдено", "No results"))),
                    );
                } else {
                    results = results.child(
                        div().flex().flex_col().gap_1().children(
                            self.core
                                .items
                                .iter()
                                .take(5)
                                .enumerate()
                                .map(|(index, item)| {
                                    let item_id = item.id.clone();
                                    button(t, false)
                                        .id(("quick-search-result", index))
                                        .justify_start()
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .child(tr(crate::core_ui::name(item).to_owned())),
                                        )
                                        .child(crate::library_ui::library_icon("\u{e72a}"))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.close_quick_search(cx);
                                            this.navigate(1, cx);
                                            this.open_full_item(item_id.clone(), cx);
                                        }))
                                }),
                        ),
                    );
                }
                el.child(results)
            })
            .when(
                self.section != 10 && self.updates.available.is_some(),
                |el| {
                    el.child(
                        button(t, true)
                            .id("update-notice")
                            .child(tr("Доступна новая версия Nexus · открыть обновления →"))
                            .on_click(cx.listener(|this, _, _, cx| this.navigate(10, cx))),
                    )
                },
            )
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
                    .child(tr(content.with_animation(
                        ("section-enter", self.transition),
                        Animation::new(std::time::Duration::from_millis(if self.performance {
                            1
                        } else {
                            220
                        }))
                        .with_easing(gpui::ease_out_quint()),
                        |el, delta| el.opacity(delta),
                    ))),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .text_xs()
                            .text_color(rgb(t.muted))
                            .child(tr(if self.compact {
                                format!("Nexus · {} предметов · Ctrl+K", self.core.stats.count)
                            } else {
                                format!(
                                    "Nexus · {} предметов · Ctrl+K — поиск · F11 — полный экран",
                                    self.core.stats.count
                                )
                            })),
                    )
                    .when(
                        self.section != 0
                            && self.section != crate::FOUNDRY_SECTION
                            && (self.section != 9 || self.core.full_page)
                            && self.foundry_ready() > 0,
                        |footer| {
                            footer.child(
                                button(t, true)
                                    .id("foundry-notification")
                                    .min_h(px(28.))
                                    .px_2()
                                    .py_1()
                                    .text_xs()
                                    .tab_index(0)
                                    .focus_visible(move |el| el.border_color(rgb(t.accent)))
                                    .child(tr(format!(
                                        "Кузница: готово {} →",
                                        self.foundry_ready()
                                    )))
                                    .on_click(
                                        cx.listener(|this, _, _, cx| this.open_ready_foundry(cx)),
                                    ),
                            )
                        },
                    ),
            );
        div()
            .id("nexus-root")
            .key_context("Nexus")
            .track_focus(&self.root_focus)
            .on_key_down(|event, window, cx| {
                let m = event.keystroke.modifiers;
                if event.keystroke.key == "tab" && !m.control && !m.alt && !m.platform {
                    if m.shift {
                        window.focus_prev(cx);
                    } else {
                        window.focus_next(cx);
                    }
                    cx.stop_propagation();
                    window.prevent_default();
                }
            })
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    window.focus(&this.root_focus, cx);
                }),
            )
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
                this.open_quick_search(window, cx);
            }))
            .on_action(|_: &ToggleFullscreen, window, _| window.toggle_fullscreen())
            .on_action(cx.listener(|this, _: &GoBack, window, cx| {
                if this.quick_search.is_some() {
                    this.close_quick_search(cx);
                } else if window.is_fullscreen() {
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
            .font_family(self.preview_font_family())
            .text_size(px(14.))
            .line_height(px(20.))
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

pub(crate) struct NavTooltip(pub(crate) &'static str);
impl gpui::Render for NavTooltip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
        div()
            .p_2()
            .rounded_md()
            .bg(rgb(0x202832))
            .text_color(rgb(0xf0f2f4))
            .text_sm()
            .child(tr(self.0))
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
