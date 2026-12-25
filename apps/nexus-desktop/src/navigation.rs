use crate::Nexus;
use crate::design_ui::panel;
use crate::i18n::child as tr;
use gpui::{Context, Div, Pixels, Point, ScrollHandle, div, prelude::*, rgb};
use nexus_domain::{catalog::CatalogItem, live::MarketItem};
use nexus_glass::THEMES;
use std::path::PathBuf;

// Session history only: navigating never restores inventory or edits to a build.
pub struct History<T> {
    back: Vec<T>,
    forward: Vec<T>,
}
impl<T> Default for History<T> {
    fn default() -> Self {
        Self {
            back: Vec::new(),
            forward: Vec::new(),
        }
    }
}
impl<T> History<T> {
    pub fn record(&mut self, current: T) {
        if self.back.len() == 64 {
            self.back.remove(0);
        }
        self.back.push(current);
        self.forward.clear();
    }
    fn back(&mut self, current: T) -> Option<T> {
        let previous = self.back.pop()?;
        self.forward.push(current);
        Some(previous)
    }
    fn forward(&mut self, current: T) -> Option<T> {
        let next = self.forward.pop()?;
        self.back.push(current);
        Some(next)
    }
}
#[derive(Default)]
pub struct Navigation {
    history: History<Route>,
    library_resume: Option<Route>,
    replaying: bool,
    pub editor_replay: bool,
    pub focus_pending: bool,
}
struct Route {
    section: usize,
    page: PageSnapshot,
    query: String,
    category: String,
    shelf: nexus_database::library::LibraryShelf,
    offset: usize,
    grid: bool,
    section_scroll: Point<Pixels>,
    build_query: nexus_domain::builds::Query,
    build_label: Option<String>,
    slug: Option<String>,
    variant: usize,
    build_list_scroll: Point<Pixels>,
    editor_active: bool,
    editor_draft: Option<nexus_domain::editor::Draft>,
}
pub struct PageSnapshot {
    selected: Option<CatalogItem>,
    pending: Option<String>,
    image: Option<PathBuf>,
    market_link: Option<MarketItem>,
    full: bool,
    raw: bool,
    tab: usize,
    scroll: Point<Pixels>,
    outer_scroll: Point<Pixels>,
    list_scroll: Point<Pixels>,
    preview_scroll: Point<Pixels>,
    comparison: bool,
    comparison_scroll: Point<Pixels>,
}
impl Nexus {
    fn route(&self) -> Route {
        Route {
            section: self.section,
            page: PageSnapshot {
                selected: self.core.selected.clone(),
                pending: self.core.pending_visit.as_ref().map(|(_, id)| id.clone()),
                image: self.core.image.clone(),
                market_link: self.core.market_link.clone(),
                full: self.core.full_page,
                raw: self.core.show_raw,
                tab: self.core.detail_tab,
                scroll: self.core.full_scroll.offset(),
                outer_scroll: self.core.full_outer_scroll.offset(),
                list_scroll: self.core.result_scroll.offset(),
                preview_scroll: self.core.preview_scroll.offset(),
                comparison: self.comparison.open,
                comparison_scroll: self.comparison.outer_scroll.offset(),
            },
            query: self.core.query.clone(),
            category: self.core.category.clone(),
            shelf: self.core.shelf,
            offset: self.core.offset,
            grid: self.core.grid,
            section_scroll: self.section_scroll[self.section].offset(),
            build_query: self.builds.query.clone(),
            build_label: self.builds.item_label.clone(),
            slug: self.builds.slug.clone(),
            variant: self.builds.variant,
            build_list_scroll: self.builds.list_offset,
            editor_active: self.editor.active,
            editor_draft: (self.section == 8 && self.editor.active)
                .then(|| self.editor.draft.clone())
                .flatten(),
        }
    }
    pub(crate) fn remember_navigation(&mut self) {
        self.navigation.focus_pending = true;
        if !self.navigation.replaying {
            self.editor.pending_open = None;
            self.navigation.editor_replay = false;
            self.navigation.history.record(self.route());
        }
    }
    pub(crate) fn navigation_back(&mut self, cx: &mut Context<Self>) {
        let current = self.route();
        if let Some(route) = self.navigation.history.back(current) {
            self.restore_route(route, cx);
        }
    }
    pub(crate) fn navigation_forward(&mut self, cx: &mut Context<Self>) {
        let current = self.route();
        if let Some(route) = self.navigation.history.forward(current) {
            self.restore_route(route, cx);
        }
    }
    fn restore_route(&mut self, route: Route, cx: &mut Context<Self>) {
        self.navigation.focus_pending = true;
        self.navigation.replaying = true;
        self.navigation.editor_replay = false;
        self.editor.pending_open = None;
        // Cancel a debounced query or an obsolete detail response before restoring its view.
        self.core.pending = None;
        self.core.pending_visit = None;
        self.core.detail_generation += 1;
        let changed = self.core.query != route.query
            || self.core.category != route.category
            || self.core.shelf != route.shelf
            || self.core.offset != route.offset;
        self.core.query = route.query;
        self.core.category = route.category;
        self.core.shelf = route.shelf;
        self.core.offset = route.offset;
        self.core.grid = route.grid;
        self.search
            .update(cx, |input, cx| input.set_text(self.core.query.clone(), cx));
        if changed {
            self.request_library_results(cx);
        }
        self.navigate(route.section, cx);
        if route.section == 7 {
            let changed = self.builds.query != route.build_query;
            self.builds.query = route.build_query;
            self.builds.item_label = route.build_label;
            self.builds_query.update(cx, |input, cx| {
                input.set_text(self.builds.query.search.clone(), cx)
            });
            if changed {
                self.builds_load(false, cx);
            }
            if let Some(slug) = route.slug {
                if self
                    .builds
                    .detail
                    .as_ref()
                    .is_none_or(|d| d.data.summary.slug != slug)
                {
                    self.build_open(slug, cx);
                } else {
                    self.builds.slug = Some(slug);
                }
                self.builds.variant = route.variant;
            } else {
                self.builds.slug = None;
                self.builds.detail_generation += 1;
                self.builds.detail_loading = false;
            }
            self.builds.list_offset = route.build_list_scroll;
        }
        if route.section == 8 {
            if route.editor_active {
                if let Some(draft) = route.editor_draft {
                    if self.editor.draft.as_ref().is_some_and(|d| d.id == draft.id) {
                        self.editor.active = true;
                        self.editor.library = false;
                    } else {
                        let latest = self
                            .editor
                            .saved
                            .iter()
                            .find(|d| d.id == draft.id)
                            .cloned()
                            .unwrap_or(draft);
                        self.editor_open(latest.item.id.clone(), None, Some(latest), cx);
                        self.navigation.editor_replay = self.editor.pending_open.is_some();
                    }
                }
            } else {
                self.editor_library(cx);
            }
        }
        let page = route.page;
        self.core.selected = page.selected;
        self.core.image = self
            .core
            .selected
            .as_ref()
            .and_then(|i| self.core.thumbnails.get(&i.id))
            .cloned()
            .or(page.image);
        self.core.market_link = page.market_link;
        self.core.full_page = page.full;
        self.core.show_raw = page.raw;
        self.core.detail_tab = page.tab;
        self.comparison.open = page.comparison;
        self.core.full_scroll = ScrollHandle::new();
        self.core.full_scroll.set_offset(page.scroll);
        self.core.full_outer_scroll.set_offset(page.outer_scroll);
        self.core.result_scroll.set_offset(page.list_scroll);
        self.core.preview_scroll.set_offset(page.preview_scroll);
        self.comparison
            .outer_scroll
            .set_offset(page.comparison_scroll);
        self.section_scroll[route.section].set_offset(route.section_scroll);
        if self.core.selected.is_none()
            && let Some(id) = page.pending
        {
            self.select_item(id, cx);
            self.core.preview_scroll.set_offset(page.preview_scroll);
        }
        self.navigation.replaying = false;
        self.transition += 1;
        cx.notify();
    }
    pub fn navigate_sidebar(&mut self, section: usize, cx: &mut Context<Self>) {
        if section == 1 {
            // Re-selecting Library is a resume, not an implicit back action.
            if self.section == 1 {
                return;
            }
            if let Some(route) = self.navigation.library_resume.take() {
                self.remember_navigation();
                self.restore_route(route, cx);
                return;
            }
        }
        self.navigate(section, cx);
    }

    pub fn navigate(&mut self, section: usize, cx: &mut Context<Self>) {
        if !self.navigation.replaying && self.section == 1 && section != 1 {
            self.navigation.library_resume = Some(self.route());
        }
        if self.section != section || self.core.full_page || self.comparison.open {
            self.remember_navigation();
        }
        self.leave_full();
        self.comparison.open = false;
        if self.section != section {
            self.section = section;
            self.transition += 1;
        }
        match section {
            5 | 6 | 9 | crate::FOUNDRY_SECTION => self.profile_load(cx),
            crate::STAR_CHART_SECTION => self.load_star_chart(false, cx),
            7 if !self.builds.loading
                && self
                    .builds
                    .snapshot
                    .as_ref()
                    .is_none_or(|s| s.stale(nexus_data_sync::live::now(), 120)) =>
            {
                self.builds_load(false, cx)
            }
            8 if !self.editor.active => self.editor_library(cx),
            2 => {
                if self.live.relic_items.is_empty() {
                    self.relic_search_now(cx);
                }
                self.refresh_reward_prices(false, cx);
            }
            3 => self.refresh_world(false, cx),
            4 if self.live.manifest_time.is_none() => self.refresh_manifest(false, cx),
            _ => {}
        }
        cx.notify();
    }
    pub fn open_full_item(&mut self, id: String, cx: &mut Context<Self>) {
        self.remember_navigation();
        self.comparison.open = false;
        self.core.full_page = true;
        self.core.show_raw = false;
        self.core.detail_tab = 0;
        self.core.full_scroll = ScrollHandle::new();
        self.core.full_outer_scroll.set_offset(Default::default());
        self.transition += 1;
        self.select_item(id, cx);
    }
    pub fn back_item(&mut self, cx: &mut Context<Self>) {
        self.navigation_back(cx);
    }
    pub fn leave_full(&mut self) {
        self.core.full_page = false;
    }
    pub fn full_item_view(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let mut root = div().flex().flex_col().h_full().min_h_0().gap_3().child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_3()
                .child(
                    crate::library_ui::library_control(t, false)
                        .id("item-back")
                        .child(crate::library_ui::library_icon("\u{e72b}"))
                        .child(tr("Назад"))
                        .on_click(cx.listener(|this, _, _, cx| this.back_item(cx))),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(t.muted))
                        .child(tr("Библиотека / Предмет")),
                ),
        );
        if let Some(item) = &self.core.selected {
            root = root.child(self.item_page_hero(item));
        }
        root = root.child(self.item_page_tabs(cx));
        let body = if let Some(item) = &self.core.selected {
            self.item_card(item, true, cx)
        } else {
            panel(t).w_full().child(tr("Загрузка полной карточки…"))
        };
        if let Some(error) = &self.core.error {
            root = root.child(
                div()
                    .text_sm()
                    .text_color(rgb(t.accent))
                    .child(tr(error.clone())),
            );
        }
        root.child(
            div()
                .id(("full-item-scroll", self.core.detail_generation as usize))
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(&self.core.full_scroll)
                .child(body),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::History;
    #[test]
    fn back_forward_restore_positions_and_new_branch_drops_forward() {
        let mut h = History::default();
        h.record(("library", 420));
        h.record(("item", 80));
        assert_eq!(h.back(("market", 200)), Some(("item", 80)));
        assert_eq!(h.back(("item", 120)), Some(("library", 420)));
        assert_eq!(h.forward(("library", 430)), Some(("item", 120)));
        h.record(("item", 120));
        assert_eq!(h.forward(("world", 0)), None);
        assert_eq!(h.back(("world", 0)), Some(("item", 120)));
    }
    #[test]
    fn history_is_bounded_and_empty_moves_do_nothing() {
        let mut h = History::default();
        assert_eq!(h.back(1), None);
        assert_eq!(h.forward(1), None);
        for n in 0..100 {
            h.record(n);
        }
        assert_eq!(h.back.len(), 64);
        for n in (36..100).rev() {
            assert_eq!(h.back(100), Some(n));
        }
        assert_eq!(h.back(100), None);
        for _ in 0..64 {
            assert!(h.forward(100).is_some());
        }
        assert_eq!(h.forward(100), None);
    }
}
