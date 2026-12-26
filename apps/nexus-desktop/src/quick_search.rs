use crate::{Nexus, i18n::choose};
use gpui::{Context, Div, FocusHandle, ScrollHandle, Task, Window, div, prelude::*, px, rgb, rgba};
use nexus_data_sync::Command;
use nexus_domain::catalog::CatalogItem;

// Distinct generation namespace on the shared local search service.
// Library requests never use the high bit; closing the palette cannot
// overwrite the library's query, selection, pending request or scroll.
pub(crate) const QUICK_SEARCH_GENERATION: u64 = 1 << 63;
const LIMIT: usize = 6;

#[derive(Default)]
pub(crate) struct QuickSearchState {
    pub(crate) query: String,
    generation: u64,
    pub(crate) items: Vec<CatalogItem>,
    loading: bool,
    failed: bool,
    selected: usize,
    results_scroll: ScrollHandle,
    pending: Option<Task<()>>,
    previous_focus: Option<FocusHandle>,
}
impl QuickSearchState {
    fn begin(&mut self, generation: u64, query: String) {
        self.pending = None;
        self.generation = generation;
        self.query = query;
        self.items.clear();
        self.results_scroll.set_offset(gpui::Point::default());
        self.selected = 0;
        self.failed = false;
        self.loading = !self.query.trim().is_empty();
    }
    fn accept(&mut self, generation: u64, mut items: Vec<CatalogItem>) -> bool {
        if generation != self.generation || !self.loading {
            return false;
        }
        items.truncate(LIMIT);
        self.items = items;
        self.loading = false;
        self.selected = 0;
        true
    }
    fn fail(&mut self, generation: u64) {
        if generation == self.generation && self.loading {
            self.loading = false;
            self.failed = true;
        }
    }
    fn move_selection(&mut self, delta: i32) {
        if !self.loading && !self.items.is_empty() {
            self.selected =
                (self.selected as i32 + delta).rem_euclid(self.items.len() as i32) as usize;
            self.results_scroll.scroll_to_item(self.selected);
        }
    }
    fn can_open(&self, generation: u64, id: &str) -> bool {
        !self.loading
            && !self.failed
            && generation == self.generation
            && self.items.iter().any(|item| item.id == id)
    }
}

impl Nexus {
    pub(crate) fn open_quick_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.quick_search.is_none() {
            self.quick_search = Some(QuickSearchState {
                previous_focus: window.focused(cx),
                ..Default::default()
            });
            self.quick_search_input
                .update(cx, |input, cx| input.set_text(String::new(), cx));
        }
        self.navigation.focus_pending = false;
        self.quick_search_restore_focus = None;
        self.quick_search_focus_pending = true;
        cx.notify();
    }
    pub(crate) fn close_quick_search(&mut self, cx: &mut Context<Self>) {
        if let Some(state) = self.quick_search.take() {
            self.quick_search_restore_focus = state
                .previous_focus
                .or_else(|| Some(self.root_focus.clone()));
            self.quick_search_focus_pending = false;
            cx.notify();
        }
    }
    pub(crate) fn quick_query_changed(&mut self, query: String, cx: &mut Context<Self>) {
        if self.quick_search.is_none() {
            return;
        }
        self.quick_search_generation = QUICK_SEARCH_GENERATION
            | (self.quick_search_generation.wrapping_add(1) & !QUICK_SEARCH_GENERATION);
        let generation = self.quick_search_generation;
        let state = self.quick_search.as_mut().expect("palette is open");
        state.begin(generation, query);
        if state.loading {
            state.pending = Some(cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(120))
                    .await;
                let _ = this.update(cx, |this, cx| this.quick_search_send(generation, cx));
            }));
        }
        cx.notify();
    }
    fn quick_search_send(&mut self, generation: u64, cx: &mut Context<Self>) {
        let Some(state) = self
            .quick_search
            .as_mut()
            .filter(|s| s.generation == generation && s.loading)
        else {
            return;
        };
        if self
            .core
            .commands
            .send(Command::Search {
                shelf: nexus_database::library::LibraryShelf::All,
                generation,
                query: state.query.clone(),
                category: String::new(),
                offset: 0,
            })
            .is_err()
        {
            state.fail(generation);
            cx.notify();
        }
    }
    pub(crate) fn quick_search_results(&mut self, generation: u64, items: Vec<CatalogItem>) {
        if let Some(state) = self.quick_search.as_mut() {
            state.accept(generation, items);
        }
    }
    pub(crate) fn quick_search_error(&mut self, generation: u64) {
        if let Some(state) = self.quick_search.as_mut() {
            state.fail(generation);
        }
    }
    pub(crate) fn quick_search_step(&mut self, direction: i32, cx: &mut Context<Self>) {
        if let Some(state) = self.quick_search.as_mut() {
            state.move_selection(direction);
            cx.notify();
        }
    }
    pub(crate) fn quick_search_submit(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.quick_search.as_ref() else {
            return;
        };
        if let Some(item) = state.items.get(state.selected) {
            self.quick_search_open_item(state.generation, item.id.clone(), cx);
        }
    }
    fn quick_search_open_item(&mut self, generation: u64, id: String, cx: &mut Context<Self>) {
        if !self
            .quick_search
            .as_ref()
            .is_some_and(|s| s.can_open(generation, &id))
        {
            return;
        }
        self.close_quick_search(cx);
        self.quick_search_restore_focus = None;
        self.navigate(1, cx);
        self.open_full_item(id, cx);
    }

    pub(crate) fn quick_search_overlay(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        use crate::design_ui::{button, panel};
        let t = nexus_glass::THEMES[self.theme];
        let state = self
            .quick_search
            .as_ref()
            .expect("palette is rendered only while open");
        let width = (f32::from(window.viewport_size().width) - 40.).clamp(280., 600.);
        let height = (f32::from(window.viewport_size().height) - 100.).clamp(230., 456.);
        let rows_height = (height - 126.).max(96.);
        let mut list = div()
            .id("quick-search-results")
            .track_scroll(&state.results_scroll)
            .min_h_0()
            .flex_1()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_1();
        if state.loading || state.failed || state.query.trim().is_empty() || state.items.is_empty()
        {
            let label = if state.loading {
                choose("Поиск в локальном каталоге…", "Searching local catalogue…")
            } else if state.failed {
                choose(
                    "Поиск недоступен. Измени запрос и попробуй снова.",
                    "Search is unavailable. Edit the query to retry.",
                )
            } else if state.query.trim().is_empty() {
                choose(
                    "Введи название предмета, например Нова Прайм",
                    "Enter an item name, e.g. Nova Prime",
                )
            } else {
                choose("Ничего не найдено", "No matches")
            };
            list = list.child(div().p_3().text_sm().text_color(rgb(t.muted)).child(label));
        } else {
            for (index, item) in state.items.iter().enumerate() {
                let generation = state.generation;
                let id = item.id.clone();
                let label = crate::library_ui::qualified_item_name(item);
                let category = crate::core_ui::category_name(&item.category).to_owned();
                list = list.child(
                    button(t, state.selected == index)
                        .id(format!("quick-match:{}", item.id))
                        .tab_stop(false)
                        .role(gpui::Role::Button)
                        .aria_selected(state.selected == index)
                        .aria_label(label.clone())
                        .h(px(48.))
                        .flex_shrink_0()
                        .px_3()
                        .py_1()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .child(div().min_w_0().truncate().child(label))
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(t.muted))
                                        .truncate()
                                        .child(category),
                                ),
                        )
                        .child(crate::shell_ui::lucide_icon("arrow-right", t.muted, 16.))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.quick_search_open_item(generation, id.clone(), cx)
                        })),
                );
            }
        }
        div()
            .absolute()
            .inset_0()
            .flex()
            .justify_center()
            .items_start()
            .pt(px(52.))
            .child(
                div()
                    .id("quick-search-backdrop")
                    .absolute()
                    .inset_0()
                    .bg(rgba(0x00000070))
                    .occlude()
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.close_quick_search(cx);
                            cx.stop_propagation();
                        }),
                    ),
            )
            .child(
                panel(t)
                    .id("quick-search-dialog")
                    .role(gpui::Role::Dialog)
                    .aria_label(choose("Быстрый поиск", "Quick search"))
                    .w(px(width))
                    .h(px(height))
                    .min_h_0()
                    .p_3()
                    .gap_2()
                    .occlude()
                    .bg(rgb(t.surface >> 8))
                    .border_color(rgba(t.border))
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_lg()
                                    .child(choose("Быстрый поиск", "Quick search")),
                            )
                            .child(
                                button(t, false)
                                    .id("close-quick-search")
                                    .role(gpui::Role::Button)
                                    .tab_stop(false)
                                    .aria_label(choose("Закрыть поиск", "Close search"))
                                    .p_1()
                                    .min_h(px(28.))
                                    .child(crate::shell_ui::lucide_icon("x", t.muted, 16.))
                                    .on_click(
                                        cx.listener(|this, _, _, cx| this.close_quick_search(cx)),
                                    ),
                            ),
                    )
                    .child(self.quick_search_input.clone())
                    .child(list.max_h(px(rows_height)))
                    .child(div().text_xs().text_color(rgb(t.muted)).child(choose(
                        "↑ ↓  Выбор   ·   Enter  Открыть   ·   Esc  Закрыть",
                        "↑ ↓  Select   ·   Enter  Open   ·   Esc  Close",
                    ))),
            )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn item(id: &str) -> CatalogItem {
        CatalogItem {
            id: id.into(),
            name: id.into(),
            name_ru: id.into(),
            category: "Warframes".into(),
            description: String::new(),
            description_ru: String::new(),
            data: serde_json::json!({}),
        }
    }
    #[test]
    fn current_generation_is_the_only_clickable_snapshot_and_selection_wraps() {
        let mut s = QuickSearchState::default();
        let g = QUICK_SEARCH_GENERATION + 10;
        s.begin(g, "Nova".into());
        assert!(s.accept(g, vec![item("nova"), item("nova-prime")]));
        assert!(s.can_open(g, "nova"));
        s.move_selection(-1);
        assert_eq!(s.items[s.selected].id, "nova-prime");
        s.move_selection(1);
        assert_eq!(s.items[s.selected].id, "nova");
        s.begin(g + 1, "Rhino".into());
        assert!(!s.can_open(g, "nova"));
        assert!(!s.accept(g, vec![item("nova")]));
        assert!(s.accept(g + 1, vec![item("rhino")]));
        assert!(!s.can_open(g + 1, "nova"));
        assert!(s.can_open(g + 1, "rhino"));
    }
    #[test]
    fn new_query_never_exposes_previous_results() {
        let mut s = QuickSearchState::default();
        s.begin(QUICK_SEARCH_GENERATION + 1, "Nova".into());
        assert!(s.loading);
        s.begin(QUICK_SEARCH_GENERATION + 2, "Nova Prime".into());
        assert!(s.items.is_empty() && s.loading);
        assert!(!s.accept(QUICK_SEARCH_GENERATION + 1, Vec::new()));
        assert!(s.loading);
        s.fail(QUICK_SEARCH_GENERATION + 1);
        assert!(s.loading && !s.failed);
        assert!(s.accept(QUICK_SEARCH_GENERATION + 2, Vec::new()));
        assert!(!s.loading && !s.can_open(QUICK_SEARCH_GENERATION + 1, "old"));
        s.begin(QUICK_SEARCH_GENERATION + 3, String::new());
        assert!(!s.loading && s.items.is_empty());
    }
}
