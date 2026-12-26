use crate::i18n::{child as tr, choose};
use crate::{Nexus, core_ui::category_name};
use gpui::{Context, Div, div, img, prelude::*, px, rgb, rgba};
use nexus_domain::catalog::CatalogItem;
use nexus_glass::THEMES;
use std::{collections::BTreeMap, ops::Range};

const GRID_TILE_HEIGHT: f32 = 240.;
const LIST_TILE_HEIGHT: f32 = 76.;
const TILE_GAP: f32 = 8.;
const PAGE_SIZE: usize = 48;
const ART_OVERSCAN_ROWS: usize = 2;

/// The catalogue provides exact parent catalog IDs transiently with names on each
/// search result; identity is never guessed from similar-looking components.
pub(crate) fn qualified_item_name(item: &CatalogItem) -> String {
    qualified_item_name_for(item, crate::i18n::is_english())
}

fn qualified_item_name_for(item: &CatalogItem, english: bool) -> String {
    if let Some(label) = nexus_domain::catalog::official_recipe_label(item, english) {
        return label.to_owned();
    }
    let own = if english || item.name_ru.is_empty() {
        &item.name
    } else {
        &item.name_ru
    };
    if item.category != "Components" {
        return own.clone();
    }
    let label = if !english && item.name_ru.is_empty() && item.name == "Blueprint" {
        "Чертёж".to_owned()
    } else {
        own.clone()
    };
    let normalized = nexus_domain::catalog::normalize(&label);
    let linked: Vec<_> = item.data["parentUniqueNames"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|value| value.as_str())
        .collect();
    let mut parents: Vec<&str> = item.data["_displayParents"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|value| value["id"].as_str().is_some_and(|id| linked.contains(&id)))
        .filter_map(|value| {
            if english {
                value["name"].as_str().filter(|name| !name.is_empty())
            } else {
                value["name_ru"]
                    .as_str()
                    .filter(|name| !name.is_empty())
                    .or_else(|| value["name"].as_str().filter(|name| !name.is_empty()))
            }
        })
        .filter(|name| {
            let parent = nexus_domain::catalog::normalize(name);
            !parent.is_empty()
                && normalized != parent
                && !normalized
                    .strip_prefix(&parent)
                    .is_some_and(|tail| tail.starts_with(' '))
        })
        .collect();
    parents.sort_unstable();
    parents.dedup();
    if parents.is_empty() {
        label
    } else {
        format!("{} · {label}", parents.join(" / "))
    }
}

/// Pixel range of real fixed-height rows inside GPUI's most recently laid out
/// result viewport. Two extra rows allow asynchronous image requests to catch up
/// with scrolling/resize. When a viewport has not yet been measured, use a
/// bounded first-page estimate (never demand all 10k catalogue images).
fn artwork_rows(
    item_count: usize,
    columns: usize,
    grid: bool,
    scroll_y: f32,
    viewport_height: f32,
) -> (Range<usize>, Range<usize>) {
    let columns = columns.max(1);
    let row_count = item_count.div_ceil(columns);
    let stride = if grid {
        GRID_TILE_HEIGHT
    } else {
        LIST_TILE_HEIGHT
    } + TILE_GAP;
    let height = if viewport_height > 0. {
        viewport_height
    } else {
        720.
    };
    let scroll = (-scroll_y).max(0.);
    let first = ((scroll / stride).floor() as usize).min(row_count.saturating_sub(1));
    let end = (((scroll + height) / stride).ceil() as usize)
        .max(first.saturating_add(1))
        .min(row_count);
    let visible = first..end;
    let overscan = first.saturating_sub(ART_OVERSCAN_ROWS)
        ..end.saturating_add(ART_OVERSCAN_ROWS).min(row_count);
    (visible, overscan)
}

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
        .tab_index(0)
        .focus_visible(move |style| style.border_color(rgb(theme.accent)))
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
                    (LibraryShelf::All, choose("Все", "All").to_owned()),
                    (
                        LibraryShelf::Favorites,
                        format!(
                            "{} · {}",
                            choose("Избранное", "Favorites"),
                            self.core.favorites.len()
                        ),
                    ),
                    (
                        LibraryShelf::Recent,
                        format!(
                            "{} · {}",
                            choose("Недавние", "Recent"),
                            self.core.recent_count
                        ),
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
                        .role(gpui::Role::Tab)
                        .aria_selected(self.core.shelf == shelf)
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
                            .role(gpui::Role::Button)
                            .text_xs()
                            .child(choose("Сбросить", "Reset"))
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
                    .role(gpui::Role::Button)
                    .child(library_icon("\u{e71c}"))
                    .child(tr(if self.core.category.is_empty() {
                        choose("Категории", "Categories").to_owned()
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
                    .role(gpui::Role::Button)
                    .child(tr("Все"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.core.filters_open = false;
                        this.core.category.clear();
                        this.core.offset = 0;
                        this.search_now(cx);
                    })),
            )
            .children(self.core.stats.categories.iter().map(|(category, count)| {
                let key = category.clone();
                library_control(t, self.core.category == *category)
                    .id(gpui::SharedString::from(format!("category-{category}")))
                    .child(tr(format!("{} · {count}", category_name(category))))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.core.filters_open = false;
                        this.core.category = key.clone();
                        this.core.offset = 0;
                        this.search_now(cx);
                    }))
            }))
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
            .role(gpui::Role::Button)
            .aria_selected(favorite)
            .when(compact, |el| el.w(px(32.)).h(px(32.)).p_0())
            .active(|style| style.opacity(0.72))
            .text_xs()
            .aria_label(if favorite {
                choose("Убрать из избранного", "Remove from favorites")
            } else {
                choose("В избранное", "Add to favorites")
            })
            .opacity(if !self.core.shortcuts_ready || self.core.favorite_busy {
                0.55
            } else {
                1.
            })
            .child(library_icon(if favorite { "\u{e735}" } else { "\u{e734}" }))
            .when(!compact, |el| {
                el.child(tr(if favorite {
                    choose("В избранном", "In favorites")
                } else {
                    choose("В избранное", "Add to favorites")
                }))
            })
            .tooltip(move |_, cx| {
                cx.new(|_| {
                    crate::shell_ui::ThemedTooltip(
                        if favorite {
                            choose("Убрать из избранного", "Remove from favorites")
                        } else {
                            choose("В избранное", "Add to favorites")
                        },
                        t,
                    )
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
                        [
                            (true, choose("Сетка", "Grid"), "\u{e80a}"),
                            (false, choose("Список", "List"), "\u{e8fd}"),
                        ]
                        .into_iter()
                        .map(|(grid, label, icon)| {
                            library_control(t, self.core.grid == grid)
                                .h(px(32.))
                                .id(if grid { "library-grid" } else { "library-list" })
                                .role(gpui::Role::Button)
                                .aria_selected(self.core.grid == grid)
                                .child(library_icon(icon))
                                .child(tr(label))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.core.grid = grid;
                                    this.core.result_scroll.set_offset(Default::default());
                                    cx.notify();
                                }))
                        }),
                    ),
            )
    }
    pub(crate) fn library_artwork_priority(&self) -> BTreeMap<String, usize> {
        if self.core.searching {
            return BTreeMap::new();
        }
        let count = self.core.items.len().min(PAGE_SIZE);
        let columns = if self.core.grid {
            self.library_columns.max(1)
        } else {
            1
        };
        let (visible, overscan) = artwork_rows(
            count,
            columns,
            self.core.grid,
            self.core.result_scroll.offset().y.into(),
            self.core.result_scroll.bounds().size.height.into(),
        );
        let mut priority = BTreeMap::new();
        // prioritize actual visible rows ahead of overscan neighbors and then
        // upcoming rows ahead of older ones. Only these rows demand artwork.
        let order = visible
            .clone()
            .chain(visible.end..overscan.end)
            .chain((overscan.start..visible.start).rev());
        let mut rank = 0;
        for row in order {
            for item in self
                .core
                .items
                .iter()
                .take(count)
                .skip(row * columns)
                .take(columns)
            {
                priority.insert(item.id.clone(), rank);
                rank += 1;
            }
        }
        priority
    }

    pub(crate) fn library_pending_results(&self) -> Div {
        let t = THEMES[self.theme];
        let grid = self.core.grid;
        let columns = if grid { self.library_columns.max(1) } else { 1 };
        let row_height = if grid {
            GRID_TILE_HEIGHT
        } else {
            LIST_TILE_HEIGHT
        };
        let viewport: f32 = self.core.result_scroll.bounds().size.height.into();
        let rows = ((viewport.max(240.) / (row_height + TILE_GAP)).ceil() as usize)
            .max(1)
            .min(PAGE_SIZE.div_ceil(columns));
        let placeholder = || {
            div()
                .flex_1()
                .min_w_0()
                .h(px(row_height))
                .rounded(px(10.))
                .border_1()
                .border_color(rgba(t.border))
                .bg(rgba((t.foreground << 8) | 0x04))
                .p_3()
                .flex()
                .when(grid, |el| el.flex_col())
                .items_center()
                .gap_3()
                .child(
                    div()
                        .rounded(px(7.))
                        .flex_shrink_0()
                        .bg(rgba((t.foreground << 8) | 0x09))
                        .when(grid, |el| el.w_full().h(px(92.)))
                        .when(!grid, |el| el.size(px(48.))),
                )
                .child(
                    div()
                        .flex_1()
                        .w_full()
                        .flex()
                        .flex_col()
                        .justify_center()
                        .gap_2()
                        .child(
                            div()
                                .h(px(12.))
                                .w(gpui::relative(0.65))
                                .rounded(px(4.))
                                .bg(rgba((t.foreground << 8) | 0x09)),
                        )
                        .child(
                            div()
                                .h(px(9.))
                                .w(gpui::relative(0.42))
                                .rounded(px(3.))
                                .bg(rgba((t.foreground << 8) | 0x06)),
                        ),
                )
        };
        div()
            .flex()
            .flex_col()
            .gap(px(TILE_GAP))
            .children((0..rows).map(|_| {
                div()
                    .flex()
                    .gap(px(TILE_GAP))
                    .h(px(row_height))
                    .flex_shrink_0()
                    .children((0..columns).map(|_| placeholder()))
            }))
    }
    pub(crate) fn library_results(&self, cx: &mut Context<Self>) -> Div {
        let items: Vec<_> = self.core.items.iter().take(PAGE_SIZE).collect();
        let artwork = self.library_artwork_priority();
        // Keep all bounded page controls accessible (including keyboard focus).
        // Artwork decode/demand is virtualized to measured visible+overscan rows;
        // every card keeps the exact same geometry whether the art is cached or not.
        let mut results = div().flex().flex_col().gap(px(TILE_GAP));
        if self.core.grid {
            let columns = self.library_columns.max(1);
            for chunk in items.chunks(columns) {
                let mut line = div()
                    .flex()
                    .gap(px(TILE_GAP))
                    .h(px(GRID_TILE_HEIGHT))
                    .flex_shrink_0();
                for item in chunk {
                    line = line.child(
                        self.library_tile(item, true, artwork.contains_key(&item.id), cx)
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
            for item in items {
                results = results.child(self.library_tile(
                    item,
                    false,
                    artwork.contains_key(&item.id),
                    cx,
                ));
            }
        }
        results
    }
    fn library_tile(
        &self,
        item: &CatalogItem,
        grid: bool,
        demand_art: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = THEMES[self.theme];
        let id = item.id.clone();
        let full = id.clone();
        let compare = item.clone();
        let qualified = qualified_item_name(item);
        let open_full = grid || self.compact;
        let item_key = gpui::SharedString::from(format!("library-item-{}", item.id));
        let open_key = gpui::SharedString::from(format!("library-open-{}", item.id));
        let compare_key = gpui::SharedString::from(format!("library-compare-{}", item.id));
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
            .when(grid, |el| el.w_full().h(px(92.)).flex_shrink_0())
            .when(!grid, |el| el.size(px(48.)).flex_shrink_0())
            .bg(rgba(0));
        if let Some(path) = demand_art
            .then(|| self.image_path(&item.id, false))
            .flatten()
        {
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
            .gap_1()
            .min_w_0()
            .flex_1()
            .when(grid, |el| el.w_full().h(px(80.)).flex_shrink_0())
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
                    .child(qualified.clone()),
            )
            .when_some(owned, |el, o| {
                el.child(div().text_xs().truncate().child(format!(
                    "{} · {}{}",
                    choose("В коллекции", "In collection"),
                    o.quantity,
                    if o.mastered {
                        choose(" · освоено", " · mastered")
                    } else {
                        ""
                    }
                )))
            });
        let selected = !grid && self.core.selected.as_ref().is_some_and(|s| s.id == item.id);
        let main = div()
            .cursor_pointer()
            .hover(move |style| style.bg(rgba((t.foreground << 8) | 0x08)))
            .bg(rgba(0))
            .border_1()
            .border_color(rgba(0))
            .p_2()
            .gap_2()
            .flex()
            .id(item_key)
            .tab_index(0)
            .aria_label(qualified)
            .focus_visible(move |el| el.border_color(rgb(t.accent)))
            .active(|style| style.opacity(0.72))
            .w_full()
            .min_w_0()
            .when(!grid, |el| el.flex_1())
            .when(grid, |el| el.flex_col().flex_1().gap_1())
            .when(!grid, |el| el.flex_row().items_center().gap_3())
            .child(tr(visual))
            .child(tr(title))
            .on_click(cx.listener(move |this, _, _, cx| {
                if open_full {
                    this.open_full_item(id.clone(), cx)
                } else {
                    this.select_item(id.clone(), cx)
                }
            }));
        div()
            .flex()
            .flex_col()
            .rounded(px(12.))
            .h(px(if grid {
                GRID_TILE_HEIGHT
            } else {
                LIST_TILE_HEIGHT
            }))
            .flex_shrink_0()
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
                    .gap_1()
                    .px_2()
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
                        format!("library-favorite-{}", item.id),
                        cx,
                    ))
                    .when(!open_full, |el| {
                        el.child(
                            library_control(t, false)
                                .id(open_key)
                                .role(gpui::Role::Button)
                                .aria_label(choose("Открыть полностью", "Open details"))
                                .aria_label(choose("Открыть полностью", "Open details"))
                                .w(px(32.))
                                .h(px(32.))
                                .p_0()
                                .active(|style| style.opacity(0.72))
                                .text_xs()
                                .child(library_icon("\u{e8a7}"))
                                .tooltip(move |_, cx| {
                                    cx.new(|_| {
                                        crate::shell_ui::ThemedTooltip(
                                            choose("Открыть полностью", "Open details"),
                                            t,
                                        )
                                    })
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
                            .id(compare_key)
                            .role(gpui::Role::Button)
                            .aria_selected(self.comparison.selection.contains(&item.id))
                            .aria_label(if self.comparison.selection.contains(&item.id) {
                                choose("Убрать из сравнения", "Remove from comparison")
                            } else {
                                choose("Сравнить", "Compare")
                            })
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
                                    choose("В сравнении", "Comparing")
                                } else {
                                    choose("Сравнить", "Compare")
                                }))
                            })
                            .tooltip(move |_, cx| {
                                cx.new(|_| {
                                    crate::shell_ui::ThemedTooltip(
                                        choose(
                                            "Добавить или убрать из сравнения",
                                            "Toggle comparison",
                                        ),
                                        t,
                                    )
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_parent_labels_keep_identity_and_locale() {
        let item = CatalogItem {
            id: "/component".into(),
            name: "Chassis".into(),
            name_ru: "Каркас".into(),
            category: "Components".into(),
            description: String::new(),
            description_ru: String::new(),
            data: serde_json::json!({"parentUniqueNames":["/nova"],"_displayParents":[
                {"id":"/nova","name":"Nova Prime","name_ru":"Нова Прайм"},
                {"id":"/wrong","name":"Rhino","name_ru":"Рино"}
            ]}),
        };
        assert_eq!(qualified_item_name_for(&item, true), "Nova Prime · Chassis");
        assert_eq!(qualified_item_name_for(&item, false), "Нова Прайм · Каркас");
        let mut already = item.clone();
        already.name = "Nova Prime Chassis".into();
        assert_eq!(
            qualified_item_name_for(&already, true),
            "Nova Prime Chassis"
        );
        let mut unknown = item.clone();
        unknown.data["_displayParents"] = serde_json::json!([]);
        assert_eq!(qualified_item_name_for(&unknown, true), "Chassis");
        assert_eq!(unknown.id, item.id);
        let mut blueprint = item.clone();
        blueprint.name = "Blueprint".into();
        blueprint.data["_recipeResultId"] = "/component".into();
        blueprint.data["_officialRecipeLabelEn"] = "Nova Prime Chassis Blueprint".into();
        blueprint.data["_officialRecipeLabelRu"] = "Нова Прайм — Каркас (чертёж)".into();
        assert_eq!(
            qualified_item_name_for(&blueprint, true),
            "Nova Prime Chassis Blueprint"
        );
        assert_eq!(
            qualified_item_name_for(&blueprint, false),
            "Нова Прайм — Каркас (чертёж)"
        );
    }

    #[test]
    fn visible_artwork_uses_exact_geometry_and_bounded_overscan() {
        assert_eq!(artwork_rows(48, 4, true, 0., 500.), (0..3, 0..5));
        assert_eq!(artwork_rows(48, 4, true, -992., 496.), (4..6, 2..8));
        assert_eq!(artwork_rows(48, 1, false, -252., 168.), (3..5, 1..7));
        assert_eq!(artwork_rows(0, 3, true, 0., 0.), (0..0, 0..0));
        assert_eq!(artwork_rows(2, 1, false, -10000., 168.), (1..2, 0..2));
    }
}
