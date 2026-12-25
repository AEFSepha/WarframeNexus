use crate::i18n::child as tr;
use crate::{
    Nexus,
    core_ui::{category_name, name},
};
use gpui::{Context, Div, div, img, prelude::*, px, rgb, rgba};
use nexus_domain::catalog::CatalogItem;
use nexus_glass::THEMES;

// Library polish informed by unslop, Damir Sokolovsky (@heydamir), CC BY 4.0.
// https://github.com/heydamir/unslop — Umbra and transparency remain Nexus branding.
pub(crate) fn library_control(theme: nexus_glass::Theme, selected: bool) -> Div {
    div()
        .flex()
        .items_center()
        .justify_center()
        .gap_2()
        .h(px(crate::design_ui::CONTROL_HEIGHT))
        .px_3()
        .rounded(px(crate::design_ui::CONTROL_RADIUS))
        .cursor_pointer()
        .text_sm()
        .border_1()
        .border_color(rgba(0))
        .bg(if selected {
            rgba((theme.accent << 8) | 0x18)
        } else {
            rgba(0)
        })
        .text_color(rgb(if selected { theme.accent } else { theme.muted }))
        .hover(move |style| {
            style
                .bg(rgba(if selected {
                    (theme.accent << 8) | 0x24
                } else {
                    (theme.foreground << 8) | 0x0c
                }))
                .text_color(rgb(if selected {
                    theme.accent
                } else {
                    theme.foreground
                }))
        })
}

pub(crate) fn library_icon(glyph: &'static str) -> Div {
    div()
        .font_family("Segoe MDL2 Assets")
        .text_size(px(16.))
        .child(glyph)
}

impl Nexus {
    pub(crate) fn library_shelves(&self, cx: &mut Context<Self>) -> Div {
        use nexus_database::library::LibraryShelf;
        let t = THEMES[self.theme];
        div()
            .flex()
            .flex_wrap()
            .gap_3()
            .items_center()
            .children(
                [
                    (LibraryShelf::All, "Все".to_owned()),
                    (
                        LibraryShelf::Favorites,
                        format!("Избранное · {}", self.core.favorites.len()),
                    ),
                    (
                        LibraryShelf::Recent,
                        format!("Недавние · {}", self.core.recent_count),
                    ),
                ]
                .into_iter()
                .enumerate()
                .map(|(index, (shelf, label))| {
                    library_control(t, self.core.shelf == shelf)
                        .rounded_none()
                        .border_0()
                        .border_b_2()
                        .border_color(if self.core.shelf == shelf {
                            rgba((t.accent << 8) | 0xff)
                        } else {
                            rgba(0)
                        })
                        .bg(rgba(0))
                        .id(("library-shelf", index))
                        .child(tr(label))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.core.shelf != shelf {
                                this.core.pending = None;
                                this.core.shelf = shelf;
                                this.core.offset = 0;
                                this.core.selected = None;
                                this.core.image = None;
                                this.search_now(cx);
                            }
                        }))
                }),
            )
            .when(
                !self.core.query.is_empty() || !self.core.category.is_empty(),
                |el| {
                    el.child(
                        library_control(t, false)
                            .id("library-clear-filters")
                            .text_xs()
                            .child(tr("Сбросить"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.core.query.clear();
                                this.core.category.clear();
                                this.core.offset = 0;
                                this.core.pending = None;
                                this.search
                                    .update(cx, |field, cx| field.set_text(String::new(), cx));
                                this.search_now(cx);
                            })),
                    )
                },
            )
            .child(div().flex_1())
            .child(
                library_control(t, self.core.filters_open || !self.core.category.is_empty())
                    .id("library-filters")
                    .child(library_icon("\u{e71c}"))
                    .child(tr(if self.core.category.is_empty() {
                        "Категории".to_owned()
                    } else {
                        category_name(&self.core.category).to_owned()
                    }))
                    .child(library_icon(if self.core.filters_open {
                        "\u{e70e}"
                    } else {
                        "\u{e70d}"
                    }))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.core.filters_open = !this.core.filters_open;
                        cx.notify();
                    })),
            )
    }

    pub(crate) fn library_categories(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        div()
            .flex()
            .flex_wrap()
            .gap_2()
            .p_3()
            .rounded(px(12.))
            .bg(rgba((t.background << 8) | 0x50))
            .child(
                library_control(t, self.core.category.is_empty())
                    .id("all-categories")
                    .child(tr("Все"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.core.filters_open = false;
                        this.core.category.clear();
                        this.core.offset = 0;
                        this.search_now(cx);
                    })),
            )
            .children(self.core.stats.categories.iter().enumerate().map(
                |(index, (category, count))| {
                    let key = category.clone();
                    library_control(t, self.core.category == *category)
                        .id(("category", index))
                        .child(tr(format!("{} · {count}", category_name(category))))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.core.filters_open = false;
                            this.core.category = key.clone();
                            this.core.offset = 0;
                            this.search_now(cx);
                        }))
                },
            ))
    }
    pub(crate) fn library_favorite_button(
        &self,
        item: &CatalogItem,
        key: String,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let t = THEMES[self.theme];
        let id = item.id.clone();
        let favorite = self.core.favorites.contains(&id);
        let compact = key.starts_with("library-favorite-");
        library_control(t, favorite)
            .id(gpui::SharedString::from(key))
            .when(compact, |el| el.w(px(32.)).h(px(32.)).p_0())
            .active(|style| style.opacity(0.72))
            .text_xs()
            .opacity(if !self.core.shortcuts_ready || self.core.favorite_busy {
                0.55
            } else {
                1.
            })
            .child(library_icon(if favorite { "\u{e735}" } else { "\u{e734}" }))
            .when(!compact, |el| {
                el.child(tr(if favorite {
                    "В избранном"
                } else {
                    "В избранное"
                }))
            })
            .tooltip(move |_, cx| {
                cx.new(|_| {
                    crate::shell_ui::NavTooltip(if favorite {
                        "Убрать из избранного"
                    } else {
                        "В избранное"
                    })
                })
                .into()
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.core.shortcuts_ready || this.core.favorite_busy {
                    return;
                }
                this.core.favorite_busy = true;
                this.core.error = None;
                if this
                    .core
                    .commands
                    .send(nexus_data_sync::Command::LibraryFavorite {
                        id: id.clone(),
                        favorite: !favorite,
                    })
                    .is_err()
                {
                    this.core.favorite_busy = false;
                    this.core.error = Some("Сервис библиотеки недоступен".into());
                }
                cx.notify();
            }))
    }

    pub(crate) fn library_toolbar(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        div()
            .flex()
            .flex_wrap()
            .gap_2()
            .items_center()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .pl_3()
                    .flex_1()
                    .min_w(px(180.))
                    .rounded_lg()
                    .border_1()
                    .border_color(rgba(t.border))
                    .bg(rgba((t.background << 8) | 0x40))
                    .child(library_icon("\u{e721}"))
                    .child(div().flex_1().min_w_0().child(tr(self.search.clone()))),
            )
            .child(
                div()
                    .flex()
                    .p_1()
                    .gap_1()
                    .rounded(px(10.))
                    .border_1()
                    .border_color(rgba(t.border))
                    .children(
                        [(true, "Сетка", "\u{e80a}"), (false, "Список", "\u{e8fd}")]
                            .into_iter()
                            .map(|(grid, label, icon)| {
                                library_control(t, self.core.grid == grid)
                                    .h(px(32.))
                                    .id(if grid { "library-grid" } else { "library-list" })
                                    .child(library_icon(icon))
                                    .child(tr(label))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.core.grid = grid;
                                        cx.notify();
                                    }))
                            }),
                    ),
            )
    }
    pub(crate) fn library_results(&self, cx: &mut Context<Self>) -> Div {
        let items: Vec<_> = self.core.items.iter().take(48).collect();
        let mut results = div().flex().flex_col().gap_3();
        if self.core.grid {
            let columns = self.library_columns;
            for (row, chunk) in items.chunks(columns).enumerate() {
                let mut line = div().flex().gap_3();
                for (column, item) in chunk.iter().enumerate() {
                    line = line.child(
                        self.library_tile(item, row * columns + column, true, cx)
                            .flex_1()
                            .min_w_0(),
                    );
                }
                for _ in chunk.len()..columns {
                    line = line.child(div().flex_1().min_w_0());
                }
                results = results.child(tr(line));
            }
        } else {
            for (index, item) in items.into_iter().enumerate() {
                results = results.child(self.library_tile(item, index, false, cx));
            }
        }
        results
    }
    fn library_tile(
        &self,
        item: &CatalogItem,
        index: usize,
        grid: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = THEMES[self.theme];
        let id = item.id.clone();
        let full = id.clone();
        let keyboard_id = id.clone();
        let compare = item.clone();
        let owned = self
            .profile
            .view
            .as_ref()
            .and_then(|v| v.profile.inventory.iter().find(|o| o.item_id == item.id));
        let mut visual = div()
            .flex()
            .items_center()
            .justify_center()
            .rounded_lg()
            .bg(rgba(t.surface))
            .when(grid, |el| el.w_full().h(px(128.)))
            .when(!grid, |el| el.size(px(56.)).flex_shrink_0())
            .bg(rgba(0));
        if let Some(path) = self.image_path(&item.id, false) {
            visual = visual.child(
                img(path)
                    .image_cache(&self.art_cache)
                    .w_full()
                    .h_full()
                    .object_fit(gpui::ObjectFit::Contain),
            );
        } else {
            visual = visual.child(
                div()
                    .text_2xl()
                    .line_height(gpui::px(32.))
                    .text_color(rgb(t.muted))
                    .child(tr("◇")),
            );
        }
        let title = div()
            .flex()
            .flex_col()
            .gap_2()
            .min_w_0()
            .flex_1()
            .when(grid, |el| el.w_full().h(px(80.)).gap_1().flex_shrink_0())
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(t.muted))
                    .truncate()
                    .child(tr(category_name(&item.category).to_owned())),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(rgb(t.foreground))
                    .line_clamp(if grid { 2 } else { 1 })
                    .child(tr(name(item).to_owned())),
            )
            .when_some(owned, |el, o| {
                el.child(div().text_xs().child(tr(format!(
                    "В коллекции · {}{}",
                    o.quantity,
                    if o.mastered { " · освоено" } else { "" }
                ))))
            });
        let selected = !grid && self.core.selected.as_ref().is_some_and(|s| s.id == item.id);
        let main = div()
            .cursor_pointer()
            .hover(move |style| style.bg(rgba((t.foreground << 8) | 0x08)))
            .bg(rgba(0))
            .border_0()
            .p_3()
            .gap_2()
            .flex()
            .id(("library-item", index))
            .tab_index(0)
            .focus_visible(move |el| el.border_1().border_color(rgb(t.accent)))
            .active(|style| style.opacity(0.72))
            .w_full()
            .min_w_0()
            .when(!grid, |el| el.flex_1())
            .when(grid, |el| el.flex_col().flex_1())
            .when(!grid, |el| el.flex_row().items_center().gap_3())
            .child(tr(visual))
            .child(tr(title))
            .on_key_down(cx.listener(move |this, event: &gpui::KeyDownEvent, _, cx| {
                if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                    if grid {
                        this.open_full_item(keyboard_id.clone(), cx);
                    } else {
                        this.select_item(keyboard_id.clone(), cx);
                    }
                    cx.stop_propagation();
                }
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                if grid {
                    this.open_full_item(id.clone(), cx)
                } else {
                    this.select_item(id.clone(), cx)
                }
            }));
        div()
            .flex()
            .flex_col()
            .rounded(px(12.))
            .bg(rgba((t.background << 8) | 0x38))
            .border_1()
            .border_color(rgba(t.border))
            .p_0()
            .gap_0()
            .overflow_hidden()
            .when(selected, |el| {
                el.border_color(rgba((t.accent << 8) | 0x88))
                    .bg(rgba((t.accent << 8) | 0x0c))
            })
            .when(!grid, |el| el.flex_row().items_center())
            .child(tr(main))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .py_1()
                    .flex_shrink_0()
                    .when(grid, |el| {
                        el.border_t_1().border_color(rgba(t.border)).w_full()
                    })
                    .when(!grid, |el| {
                        el.border_l_1().border_color(rgba(t.border)).flex_shrink_0()
                    })
                    .child(self.library_favorite_button(
                        item,
                        format!("library-favorite-{index}"),
                        cx,
                    ))
                    .when(!grid, |el| {
                        el.child(
                            library_control(t, false)
                                .id(("library-open", index))
                                .w(px(32.))
                                .h(px(32.))
                                .p_0()
                                .active(|style| style.opacity(0.72))
                                .text_xs()
                                .child(library_icon("\u{e8a7}"))
                                .tooltip(|_, cx| {
                                    cx.new(|_| crate::shell_ui::NavTooltip("Открыть полностью"))
                                        .into()
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_full_item(full.clone(), cx)
                                })),
                        )
                    })
                    .when(grid, |el| el.child(div().flex_1()))
                    .child(
                        library_control(t, self.comparison.selection.contains(&item.id))
                            .id(("library-compare", index))
                            .active(|style| style.opacity(0.72))
                            .text_xs()
                            .h(px(32.))
                            .when(!grid, |el| el.w(px(32.)).p_0())
                            .child(library_icon(
                                if self.comparison.selection.contains(&item.id) {
                                    "\u{e73e}"
                                } else {
                                    "\u{e8ab}"
                                },
                            ))
                            .when(grid, |el| {
                                el.child(tr(if self.comparison.selection.contains(&item.id) {
                                    "В сравнении"
                                } else {
                                    "Сравнить"
                                }))
                            })
                            .tooltip(|_, cx| {
                                cx.new(|_| {
                                    crate::shell_ui::NavTooltip("Добавить или убрать из сравнения")
                                })
                                .into()
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.toggle_compare(compare.clone(), cx)
                            })),
                    ),
            )
    }
}
