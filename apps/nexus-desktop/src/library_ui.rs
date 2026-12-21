use crate::i18n::child as tr;
use crate::{
    Nexus,
    core_ui::{category_name, name},
};
use gpui::{Context, Div, div, img, prelude::*, px, rgb, rgba};
use nexus_domain::catalog::CatalogItem;
use nexus_glass::{THEMES, button, panel};

pub(crate) fn library_action(theme: nexus_glass::Theme, selected: bool) -> Div {
    button(theme, selected)
        .px_2()
        .py_1()
        .rounded_md()
        .border_0()
        .bg(if selected {
            rgba((theme.accent << 8) | 0x28)
        } else {
            rgba(0)
        })
}

impl Nexus {
    pub(crate) fn library_shelves(&self, cx: &mut Context<Self>) -> Div {
        use nexus_database::library::LibraryShelf;
        let t = THEMES[self.theme];
        div()
            .flex()
            .flex_wrap()
            .gap_2()
            .items_center()
            .children(
                [
                    (LibraryShelf::All, "Все".to_owned()),
                    (
                        LibraryShelf::Favorites,
                        format!("★ Избранное · {}", self.core.favorites.len()),
                    ),
                    (
                        LibraryShelf::Recent,
                        format!("Недавние · {}", self.core.recent_count),
                    ),
                ]
                .into_iter()
                .enumerate()
                .map(|(index, (shelf, label))| {
                    button(t, self.core.shelf == shelf)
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
                        button(t, false)
                            .id("library-clear-filters")
                            .text_xs()
                            .child(tr("Сбросить поиск и категорию"))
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
        library_action(t, favorite)
            .id(gpui::SharedString::from(key))
            .active(|style| style.opacity(0.72))
            .text_xs()
            .opacity(if !self.core.shortcuts_ready || self.core.favorite_busy {
                0.55
            } else {
                1.
            })
            .child(tr(if compact {
                if favorite { "★" } else { "☆" }
            } else if favorite {
                "★ В избранном"
            } else {
                "☆ В избранное"
            }))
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
                    .flex_1()
                    .min_w(px(180.))
                    .rounded_lg()
                    .border_1()
                    .border_color(rgba(t.border))
                    .child(tr(self.search.clone())),
            )
            .children(
                [(true, "▦ Сетка"), (false, "☷ Список")]
                    .into_iter()
                    .map(|(grid, label)| {
                        button(t, self.core.grid == grid)
                            .id(if grid { "library-grid" } else { "library-list" })
                            .child(tr(label))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.core.grid = grid;
                                cx.notify();
                            }))
                    }),
            )
    }
    pub(crate) fn library_results(&self, cx: &mut Context<Self>) -> Div {
        let items: Vec<_> = self.core.items.iter().take(48).collect();
        let mut results = div().flex().flex_col().gap_3();
        if self.core.grid {
            let columns = if self.compact { 3 } else { 4 };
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
            .when(grid, |el| el.w_full().h(px(110.)))
            .when(!grid, |el| el.size(px(54.)).flex_shrink_0());
        if let Some(path) = self.core.thumbnails.get(&item.id) {
            visual = visual.child(
                img(path.clone())
                    .w_full()
                    .h_full()
                    .object_fit(gpui::ObjectFit::Contain),
            );
        } else {
            visual = visual.child(div().text_2xl().text_color(rgb(t.muted)).child(tr("◇")));
        }
        let title = div()
            .flex()
            .flex_col()
            .gap_1()
            .min_w_0()
            .child(
                div()
                    .text_sm()
                    .text_color(rgb(t.accent))
                    .child(tr(name(item).to_owned())),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(t.muted))
                    .child(tr(category_name(&item.category).to_owned())),
            )
            .when_some(owned, |el, o| {
                el.child(div().text_xs().child(tr(format!(
                    "В коллекции · {}{}",
                    o.quantity,
                    if o.mastered { " · освоено" } else { "" }
                ))))
            });
        let main = button(
            t,
            !grid && self.core.selected.as_ref().is_some_and(|s| s.id == item.id),
        )
        .bg(rgba(0))
        .border_0()
        .p_2()
        .flex()
        .id(("library-item", index))
        .active(|style| style.opacity(0.72))
        .w_full()
        .min_w_0()
        .when(!grid, |el| el.flex_1())
        .when(grid, |el| el.flex_col().flex_1())
        .when(!grid, |el| el.flex_row().items_center().gap_3())
        .child(tr(visual))
        .child(tr(title))
        .on_click(cx.listener(move |this, _, _, cx| {
            if grid {
                this.open_full_item(id.clone(), cx)
            } else {
                this.select_item(id.clone(), cx)
            }
        }));
        panel(t)
            .p_0()
            .gap_0()
            .overflow_hidden()
            .when(
                !grid && self.core.selected.as_ref().is_some_and(|s| s.id == item.id),
                |el| el.border_color(rgb(t.accent)),
            )
            .when(!grid, |el| el.flex_row().items_center())
            .child(tr(main))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .p_2()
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
                    .child(
                        library_action(t, false)
                            .id(("library-open", index))
                            .active(|style| style.opacity(0.72))
                            .text_xs()
                            .child(tr("Открыть →"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_full_item(full.clone(), cx)
                            })),
                    )
                    .child(
                        library_action(t, self.comparison.selection.contains(&item.id))
                            .id(("library-compare", index))
                            .active(|style| style.opacity(0.72))
                            .text_xs()
                            .child(tr(if self.comparison.selection.contains(&item.id) {
                                "✓ Сравнение"
                            } else {
                                "⇄ Сравнить"
                            }))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.toggle_compare(compare.clone(), cx)
                            })),
                    ),
            )
    }
}
