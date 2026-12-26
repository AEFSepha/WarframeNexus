use crate::design_ui::{button, panel};
use crate::i18n::child as tr;
use crate::{
    FocusSearch, GoBack, NavigateBack, NavigateForward, Nexus, SECTIONS, ToggleFullscreen,
};
use gpui::{Context, Div, Focusable, Window, div, img, prelude::*, px, rgb, rgba};
use nexus_glass::THEMES;

// Original monochrome Foundry mark: a diagonal hammer head with a short
// strike spark above an anvil. GPUI tints the SVG mask like the Segoe icons.
const FOUNDRY_ICON: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><g fill="none" stroke="white" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M4.5 6.5 7.4 3.6l5.8 5.8-2.9 2.9zM8.9 5.1l5-4 2.3 2.3-5 4"/><path d="M2.6 15.3h18.8l-3.7 3.2H14l-1.5 1.7v1.1h3.2M2.6 15.3l3.5 3.2H9l1.5 1.7v1.1H7.3M7.3 21.3h8.4"/><path d="M14.4 12.7l1.1-1.2M16.5 13.6l1.6-.4"/></g></svg>"#;

pub(crate) fn lucide_icon(name: &str, color: u32, size: f32) -> gpui::Svg {
    let source: &'static [u8] = match name {
        "house" => include_bytes!("../../../assets/icons/lucide/house.svg"),
        "library-big" => include_bytes!("../../../assets/icons/lucide/library-big.svg"),
        "star" => include_bytes!("../../../assets/icons/lucide/star.svg"),
        "globe" => include_bytes!("../../../assets/icons/lucide/globe.svg"),
        "shopping-bag" => include_bytes!("../../../assets/icons/lucide/shopping-bag.svg"),
        "package" => include_bytes!("../../../assets/icons/lucide/package.svg"),
        "calendar-days" => include_bytes!("../../../assets/icons/lucide/calendar-days.svg"),
        "pencil" => include_bytes!("../../../assets/icons/lucide/pencil.svg"),
        "wrench" => include_bytes!("../../../assets/icons/lucide/wrench.svg"),
        "messages-square" => include_bytes!("../../../assets/icons/lucide/messages-square.svg"),
        "settings" => include_bytes!("../../../assets/icons/lucide/settings.svg"),
        "map" => include_bytes!("../../../assets/icons/lucide/map.svg"),
        "menu" => include_bytes!("../../../assets/icons/lucide/menu.svg"),
        "search" => include_bytes!("../../../assets/icons/lucide/search.svg"),
        "x" => include_bytes!("../../../assets/icons/lucide/x.svg"),
        "minus" => include_bytes!("../../../assets/icons/lucide/minus.svg"),
        "maximize" => include_bytes!("../../../assets/icons/lucide/maximize.svg"),
        "maximize-2" => include_bytes!("../../../assets/icons/lucide/maximize-2.svg"),
        "minimize-2" => include_bytes!("../../../assets/icons/lucide/minimize-2.svg"),
        "copy" => include_bytes!("../../../assets/icons/lucide/copy.svg"),
        "chevron-up" => include_bytes!("../../../assets/icons/lucide/chevron-up.svg"),
        "chevron-down" => include_bytes!("../../../assets/icons/lucide/chevron-down.svg"),
        "arrow-right" => include_bytes!("../../../assets/icons/lucide/arrow-right.svg"),
        "panel-left-close" => include_bytes!("../../../assets/icons/lucide/panel-left-close.svg"),
        "panel-left-open" => include_bytes!("../../../assets/icons/lucide/panel-left-open.svg"),
        "layout-grid" => include_bytes!("../../../assets/icons/lucide/layout-grid.svg"),
        "list" => include_bytes!("../../../assets/icons/lucide/list.svg"),
        "funnel" => include_bytes!("../../../assets/icons/lucide/funnel.svg"),
        "arrow-left" => include_bytes!("../../../assets/icons/lucide/arrow-left.svg"),
        "arrow-left-right" => include_bytes!("../../../assets/icons/lucide/arrow-left-right.svg"),
        "external-link" => include_bytes!("../../../assets/icons/lucide/external-link.svg"),
        "refresh-cw" => include_bytes!("../../../assets/icons/lucide/refresh-cw.svg"),
        "filter" => include_bytes!("../../../assets/icons/lucide/funnel.svg"),
        _ => include_bytes!("../../../assets/icons/lucide/arrow-right.svg"),
    };
    gpui::svg()
        .data(source)
        .size(px(size))
        .flex_shrink_0()
        .text_color(rgb(color))
}
pub(crate) fn nav_icon(index: usize, color: u32, size: f32) -> gpui::Svg {
    if index == crate::FOUNDRY_SECTION {
        return gpui::svg()
            .data(FOUNDRY_ICON)
            .size(px(size))
            .text_color(rgb(color))
            .flex_shrink_0();
    }
    let names = [
        "house",
        "library-big",
        "star",
        "globe",
        "shopping-bag",
        "package",
        "calendar-days",
        "pencil",
        "wrench",
        "messages-square",
        "settings",
        "wrench",
        "map",
    ];
    lucide_icon(names.get(index).copied().unwrap_or("menu"), color, size)
}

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
                .role(gpui::Role::Button)
                .aria_label(crate::i18n::text(SECTIONS[index]))
                .aria_selected(self.section == index)
                .active(move |el| el.bg(rgba((t.accent << 8) | 0x2a)))
                .child(nav_icon(
                    index,
                    if self.section == index {
                        t.accent
                    } else {
                        t.muted
                    },
                    20.,
                ))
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
                .tooltip(move |_, cx| cx.new(|_| ThemedTooltip(SECTIONS[index], t)).into())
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
                    .tab_index(0)
                    .role(gpui::Role::Button)
                    .aria_label(crate::i18n::choose("Меню", "Navigation menu"))
                    .aria_expanded(!collapsed)
                    .child(lucide_icon(
                        if collapsed {
                            "panel-left-open"
                        } else {
                            "panel-left-close"
                        },
                        t.muted,
                        20.,
                    ))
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
            .child(
                crate::design_ui::button(t, false)
                    .id("open-quick-search")
                    .role(gpui::Role::Button)
                    .aria_keyshortcuts("Ctrl+K")
                    .aria_label(crate::i18n::choose(
                        "Глобальный поиск, Ctrl+K",
                        "Global search, Ctrl+K",
                    ))
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .child(lucide_icon("search", t.muted, 18.))
                    .when(!self.compact, |el| {
                        el.child(div().text_xs().text_color(rgb(t.muted)).child("Ctrl+K"))
                    })
                    .on_click(
                        cx.listener(|this, _, window, cx| this.open_quick_search(window, cx)),
                    ),
            )
            .child(
                crate::library_ui::library_control(t, false)
                    .id("minimize")
                    .role(gpui::Role::Button)
                    .tab_index(0)
                    .px_3()
                    .aria_label(crate::i18n::choose("Свернуть", "Minimize"))
                    .child(lucide_icon("minus", t.muted, 18.))
                    .on_click(|_, window, _| window.minimize_window()),
            )
            .child(
                crate::library_ui::library_control(t, false)
                    .id("maximize")
                    .role(gpui::Role::Button)
                    .tab_index(0)
                    .px_3()
                    .aria_label(crate::i18n::choose(
                        "Развернуть или восстановить",
                        "Maximize or restore",
                    ))
                    .child(lucide_icon(
                        if window.is_maximized() {
                            "copy"
                        } else {
                            "maximize"
                        },
                        t.muted,
                        18.,
                    ))
                    .on_click(|_, window, _| toggle_maximize(window)),
            )
            .child(
                crate::library_ui::library_control(t, false)
                    .id("fullscreen")
                    .role(gpui::Role::Button)
                    .tab_index(0)
                    .px_3()
                    .aria_label(crate::i18n::choose("Полный экран", "Fullscreen"))
                    .child(lucide_icon(
                        if window.is_fullscreen() {
                            "minimize-2"
                        } else {
                            "maximize-2"
                        },
                        t.muted,
                        18.,
                    ))
                    .on_click(|_, window, _| window.toggle_fullscreen()),
            )
            .child(
                crate::library_ui::library_control(t, false)
                    .id("close")
                    .role(gpui::Role::Button)
                    .tab_index(0)
                    .px_3()
                    .aria_label(crate::i18n::choose("Закрыть", "Close"))
                    .child(lucide_icon("x", t.muted, 18.))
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
                    .when(
                        (self.section == 8 && self.editor.active
                            || matches!(self.section, 1 | 2 | 4 | crate::STAR_CHART_SECTION)
                                && !self.core.full_page)
                            && !self.comparison.open,
                        |el| el.overflow_hidden(),
                    )
                    .when(
                        !((self.section == 8 && self.editor.active
                            || matches!(self.section, 1 | 2 | 4 | crate::STAR_CHART_SECTION)
                                && !self.core.full_page)
                            && !self.comparison.open),
                        |el| el.overflow_y_scroll(),
                    )
                    .overflow_x_hidden()
                    .child(tr(content)),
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
                            .child(if self.compact {
                                format!(
                                    "Nexus · {} {} · Ctrl+K",
                                    self.core.stats.count,
                                    crate::i18n::choose("предметов", "items")
                                )
                            } else {
                                format!(
                                    "Nexus · {} {} · Ctrl+K — {} · F11 — {}",
                                    self.core.stats.count,
                                    crate::i18n::choose("предметов", "items"),
                                    crate::i18n::choose("поиск", "search"),
                                    crate::i18n::choose("полный экран", "fullscreen")
                                )
                            }),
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
                                    .child(format!(
                                        "{} {} →",
                                        crate::i18n::choose("Кузница: готово", "Foundry: ready"),
                                        self.foundry_ready()
                                    ))
                                    .on_click(
                                        cx.listener(|this, _, _, cx| this.open_ready_foundry(cx)),
                                    ),
                            )
                        },
                    ),
            );
        div()
            .id("nexus-root")
            .role(gpui::Role::Main)
            .aria_label("Warframe Nexus")
            .key_context("Nexus")
            .track_focus(&self.root_focus)
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                let m = event.keystroke.modifiers;
                if this.quick_search.is_some()
                    && !m.control
                    && !m.alt
                    && !m.platform
                    && matches!(event.keystroke.key.as_str(), "up" | "down" | "tab")
                {
                    let delta = if event.keystroke.key == "up"
                        || (event.keystroke.key == "tab" && m.shift)
                    {
                        -1
                    } else {
                        1
                    };
                    this.quick_search_step(delta, cx);
                    window.focus(&this.quick_search_input.focus_handle(cx), cx);
                    cx.stop_propagation();
                    window.prevent_default();
                } else if event.keystroke.key == "tab" && !m.control && !m.alt && !m.platform {
                    if m.shift {
                        window.focus_prev(cx);
                    } else {
                        window.focus_next(cx);
                    }
                    cx.stop_propagation();
                    window.prevent_default();
                }
            }))
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    if this.quick_search.is_none() && window.focused(cx).is_none() {
                        window.focus(&this.root_focus, cx);
                    }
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
            .on_action(cx.listener(|this, _: &NavigateBack, _, cx| {
                if this.quick_search.is_some() {
                    this.close_quick_search(cx)
                } else {
                    this.navigation_back(cx)
                }
            }))
            .on_action(cx.listener(|this, _: &NavigateForward, _, cx| {
                if this.quick_search.is_some() {
                    this.close_quick_search(cx)
                } else {
                    this.navigation_forward(cx)
                }
            }))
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
            .relative()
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
                    | if crate::settings_ui::opaque_window(self.performance) {
                        0xff
                    } else {
                        u32::from(crate::design_ui::readable_backdrop_alpha(t))
                    },
            ))
            .child(sidebar)
            .child(workspace)
            .when(self.quick_search.is_some(), |root| {
                root.child(self.quick_search_overlay(window, cx))
            })
    }
}

pub(crate) struct ThemedTooltip(pub(crate) &'static str, pub(crate) nexus_glass::Theme);
impl gpui::Render for ThemedTooltip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
        div()
            .p_2()
            .rounded_md()
            .bg(rgb(self.1.surface >> 8))
            .text_color(rgb(self.1.foreground))
            .border_1()
            .border_color(rgba(self.1.border))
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
