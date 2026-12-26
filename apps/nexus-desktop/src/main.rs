#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod acquisition_ui;
mod app_icon;
mod builds_mods_ui;
mod builds_ui;
mod chart_rewards_ui;
mod chart_world_events;
mod companion_ui;
mod comparison_ui;
mod core_ui;
mod design_ui;
mod diagnostics;
mod editor_boosts_ui;
mod editor_ui;
mod editor_upgrades_ui;
mod farm_ui;
mod foundry_ocr;
mod foundry_ui;
mod helminth_ui;
mod i18n;
mod import_ui;
mod item_page_ui;
mod library_ui;
mod live_ui;
mod market_ui;
mod mastery_ui;
mod media_ui;
mod navigation;
mod overlay_ui;
mod planner_ui;
mod polarity_ui;
mod preview_fonts;
mod prime_vault_ui;
mod profile_ui;
mod quick_search;
mod relic_economy_ui;
mod relic_ui;
mod search_input;
mod settings_ui;
mod shell_ui;
mod star_chart_access;
mod star_chart_ui;
mod startup_ui;
mod tray_ui;
mod updates;
mod updates_ui;

use core_ui::CoreState;
use gpui::{
    App, Bounds, Context, Entity, Focusable, IntoElement, KeyBinding, QuitMode, Render,
    Subscription, TitlebarOptions, Window, WindowBounds, WindowKind, WindowOptions, actions,
    prelude::*, px, size,
};
use nexus_glass::THEMES;
actions!(
    nexus,
    [
        FocusSearch,
        GoBack,
        NavigateBack,
        NavigateForward,
        ToggleFullscreen
    ]
);

const FOUNDRY_SECTION: usize = 11;
const STAR_CHART_SECTION: usize = 12;
const SECTIONS: [&str; 13] = [
    "Главная",
    "Библиотека",
    "Реликвии",
    "Состояние мира",
    "Маркет",
    "Коллекция",
    "Планировщик",
    "Билды",
    "Конструктор",
    "Cephalon",
    "Настройки",
    "Виртуальная кузница",
    "Звёздная карта",
];

struct Nexus {
    preview_font: usize,
    build_filters_open: bool,
    relic_analysis_tab: usize,
    market_filters_open: bool,
    editor_inspector_tab: usize,
    world_tab: usize,
    world_tier: usize,
    world_mode: usize,
    library_columns: usize,
    updates: updates_ui::UpdatesState,
    update_source_input: Entity<search_input::TextInput>,
    startup: startup_ui::StartupState,
    navigation: navigation::Navigation,
    section: usize,
    theme: usize,
    players: usize,
    performance: bool,
    sidebar_collapsed: bool,
    sidebar_compact_expanded: bool,
    sidebar_width: f32,
    sidebar_motion: Option<(std::time::Instant, f32, f32)>,
    root_focus: gpui::FocusHandle,
    quick_search: Option<quick_search::QuickSearchState>,
    quick_search_focus_pending: bool,
    quick_search_restore_focus: Option<gpui::FocusHandle>,
    quick_search_generation: u64,
    quick_search_input: Entity<search_input::TextInput>,
    reduced_motion: bool,
    settings_tab: usize,
    relic_workspace_ui: relic_ui::RelicWorkspaceState,
    compact: bool,
    core: CoreState,
    art_cache: Entity<media_ui::ArtworkCache>,
    comparison: comparison_ui::ComparisonState,
    builds: builds_ui::BuildsState,
    editor: editor_ui::EditorState,
    editor_item_query: Entity<search_input::TextInput>,
    editor_mod_query: Entity<search_input::TextInput>,
    editor_title: Entity<search_input::TextInput>,
    editor_arcane_query: Entity<search_input::TextInput>,
    editor_helminth_query: Entity<search_input::TextInput>,
    editor_riven_fields: Vec<Entity<search_input::TextInput>>,
    builds_query: Entity<search_input::TextInput>,
    companion_query: Entity<search_input::TextInput>,
    companion: companion_ui::State,
    live: live_ui::LiveState,
    profile: profile_ui::ProfileState,
    profile_query: Entity<search_input::TextInput>,
    profile_fields: Vec<Entity<search_input::TextInput>>,
    farm: farm_ui::FarmState,
    star_chart: star_chart_ui::StarChartState,
    star_chart_query: Entity<search_input::TextInput>,
    foundry: foundry_ui::FoundryState,
    tray: tray_ui::TrayState,
    overlay: overlay_ui::OverlayState,
    foundry_duration: Entity<search_input::TextInput>,
    mastery: mastery_ui::MasteryState,
    mastery_fields: Vec<Entity<search_input::TextInput>>,
    mastery_query: Entity<search_input::TextInput>,
    transition: usize,
    section_scroll: Vec<gpui::ScrollHandle>,
    market_input: Entity<search_input::TextInput>,
    relic_input: Entity<search_input::TextInput>,
    economy: relic_economy_ui::EconomyState,
    relic_economy_fields: Vec<Entity<search_input::TextInput>>,
    market_filters: Vec<Entity<search_input::TextInput>>,
    _live_subscriptions: Vec<Subscription>,
    search: Entity<search_input::TextInput>,
    _search_subscription: Subscription,
    icon: std::sync::Arc<gpui::RenderImage>,
    icon_theme: Option<usize>,
    window_icon: Option<app_icon::WindowIcon>,
}

impl Nexus {
    fn new(cx: &mut Context<Self>) -> Self {
        let preferences = settings_ui::Preferences::load();
        i18n::select(preferences.language);
        cx.set_reduce_motion(
            preferences.reduced_motion
                || preferences.performance
                || settings_ui::system_reduced_motion(),
        );
        let search = cx.new(|cx| {
            let mut input = search_input::TextInput::new(cx);
            input.clearable = true;
            input
        });
        let market_input = cx.new(|cx| {
            let mut input = search_input::TextInput::new(cx);
            input.placeholder = "Поиск предметов Market · RU / EN".into();
            input.clearable = true;
            input
        });
        let relic_input = cx.new(|cx| {
            let mut input = search_input::TextInput::new(cx);
            input.placeholder = "Реликвия или награда · RU / EN".into();
            input.clearable = true;
            input
        });
        let mut live_subscriptions = vec![
            cx.subscribe(
                &market_input,
                |this, _, event: &search_input::Changed, cx| {
                    this.market_query_changed(event.0.clone(), cx)
                },
            ),
            cx.subscribe(
                &relic_input,
                |this, _, event: &search_input::Changed, cx| {
                    this.relic_query_changed(event.0.clone(), cx)
                },
            ),
        ];
        let star_chart_query = cx.new(|cx| {
            let mut input = search_input::TextInput::new(cx);
            input.placeholder = "Найти локацию или ресурс · RU / EN".into();
            input.clearable = true;
            input.prominent = true;
            input
        });
        live_subscriptions.push(cx.subscribe(
            &star_chart_query,
            |this, _, event: &search_input::Changed, cx| {
                this.star_chart_query_changed(event.0.clone(), cx);
            },
        ));
        let companion_query = cx.new(|cx| {
            let mut input = search_input::TextInput::new(cx);
            input.placeholder = "Как получить Нова Прайм?".into();
            input.clearable = true;
            input.prominent = true;
            input
        });
        live_subscriptions.push(cx.subscribe(
            &companion_query,
            |this, _, _: &search_input::Submitted, cx| this.companion_submit(cx),
        ));
        let builds_query = cx.new(|cx| {
            let mut input = search_input::TextInput::new(cx);
            input.placeholder = "Поиск билдов · название, предмет, описание (RU / EN)".into();
            input.clearable = true;
            input
        });
        live_subscriptions.push(cx.subscribe(
            &builds_query,
            |this, _, event: &search_input::Changed, cx| {
                this.builds_search_changed(event.0.clone(), cx);
                if event.0.trim().is_empty() && !this.builds.query.search.is_empty() {
                    this.builds_submit(cx);
                }
            },
        ));
        live_subscriptions.push(
            cx.subscribe(&builds_query, |this, _, _: &search_input::Submitted, cx| {
                this.builds_submit(cx)
            }),
        );
        let editor_item_query = cx.new(|cx| {
            let mut input = search_input::TextInput::new(cx);
            input.placeholder = "Новый билд · найти снаряжение RU / EN".into();
            input.clearable = true;
            input
        });
        live_subscriptions.push(cx.subscribe(
            &editor_item_query,
            |this, _, event: &search_input::Changed, cx| {
                this.editor_search_items(event.0.clone(), cx)
            },
        ));
        let editor_mod_query = cx.new(|cx| {
            let mut i = search_input::TextInput::new(cx);
            i.placeholder = "Поиск модов · RU / EN".into();
            i.clearable = true;
            i.prominent = true;
            i
        });
        live_subscriptions.push(cx.subscribe(
            &editor_mod_query,
            |this, _, event: &search_input::Changed, cx| {
                this.editor.query = event.0.clone();
                this.editor.reset_mod_page();
                cx.notify();
            },
        ));
        let editor_arcane_query = cx.new(|cx| {
            let mut i = search_input::TextInput::new(cx);
            i.placeholder = "Поиск мистификаторов · RU / EN".into();
            i.clearable = true;
            i
        });
        live_subscriptions.push(cx.subscribe(
            &editor_arcane_query,
            |this, _, e: &search_input::Changed, cx| {
                this.editor.arcane_query = e.0.clone();
                cx.notify();
            },
        ));
        let editor_helminth_query = cx.new(|cx| {
            let mut input = search_input::TextInput::new(cx);
            input.placeholder = "Найти способность Гельминта · RU / EN / варфрейм".into();
            input.clearable = true;
            input
        });
        live_subscriptions.push(cx.subscribe(
            &editor_helminth_query,
            |this, _, event: &search_input::Changed, cx| {
                this.editor.helminth_query = event.0.clone();
                cx.notify();
            },
        ));
        let editor_riven_fields = (0..4)
            .map(|_| {
                cx.new(|cx| {
                    let mut field = search_input::TextInput::new(cx);
                    field.placeholder = "Значение".into();
                    field
                })
            })
            .collect();
        let editor_title = cx.new(|cx| {
            let mut i = search_input::TextInput::new(cx);
            i.placeholder = "Название моего билда".into();
            i
        });
        live_subscriptions.push(cx.subscribe(
            &editor_title,
            |this, _, event: &search_input::Changed, cx| {
                if let Some(d) = &mut this.editor.draft
                    && d.title != event.0
                {
                    d.title = event.0.chars().take(160).collect();
                    this.editor.dirty = true;
                    this.editor.epoch += 1;
                }
                cx.notify();
            },
        ));
        let profile_query = cx.new(|cx| {
            let mut input = search_input::TextInput::new(cx);
            input.placeholder = "Поиск по своей коллекции".into();
            input.clearable = true;
            input
        });
        let profile_fields = (0..3)
            .map(|i| {
                cx.new(|cx| {
                    let mut input = search_input::TextInput::new(cx);
                    input.placeholder =
                        ["Количество · 0", "Ранг · 0", "Необязательная заметка"][i].into();
                    input
                })
            })
            .collect::<Vec<_>>();
        live_subscriptions.push(cx.subscribe(
            &profile_query,
            |this, _, event: &search_input::Changed, cx| {
                this.profile.query = event.0.clone();
                this.profile.offset = 0;
                cx.notify();
            },
        ));
        let mastery_fields = (0..3)
            .map(|i| {
                cx.new(|cx| {
                    let mut input = search_input::TextInput::new(cx);
                    input.placeholder = [
                        "Пройденный MR · 31 = Л1",
                        "XP вне каталога · 0",
                        "Высший достигнутый ранг",
                    ][i]
                        .into();
                    input
                })
            })
            .collect();
        let foundry_duration = cx.new(|cx| {
            let mut i = search_input::TextInput::new(cx);
            i.placeholder = "Длительность одной партии, секунды".into();
            i
        });
        let mastery_query = cx.new(|cx| {
            let mut input = search_input::TextInput::new(cx);
            input.placeholder = "Поиск мастерства · RU / EN".into();
            input.clearable = true;
            input
        });
        live_subscriptions.push(cx.subscribe(
            &mastery_query,
            |this, _, event: &search_input::Changed, cx| {
                this.mastery.query = event.0.clone();
                this.mastery.offset = 0;
                this.mastery.clear_selection();
                cx.notify();
            },
        ));
        let relic_economy_fields: Vec<_> = (0..3)
            .map(|index| {
                let input = cx.new(|cx| {
                    let mut input = search_input::TextInput::new(cx);
                    input.placeholder = ["Укажи стоимость", "0", "Укажи время"][index].into();
                    input.clearable = true;
                    if index == 1 {
                        input.set_text("0".into(), cx);
                    }
                    input
                });
                live_subscriptions.push(cx.subscribe(
                    &input,
                    move |this, _, event: &search_input::Changed, cx| {
                        if index == 0
                            && let Some(id) = &this.economy.bound_relic
                        {
                            this.economy.costs.insert(id.clone(), event.0.clone());
                        }
                        cx.notify();
                    },
                ));
                input
            })
            .collect();
        let market_filters: Vec<_> = (0..4)
            .map(|i| {
                let input = cx.new(|cx| {
                    let mut input = search_input::TextInput::new(cx);
                    input.placeholder = ["0", "Любая", "1", "Любой"][i].into();
                    input
                });
                live_subscriptions.push(cx.subscribe(
                    &input,
                    move |this, _, event: &search_input::Changed, cx| {
                        this.live.filter_values[i] = event.0.clone();
                        cx.notify();
                    },
                ));
                input
            })
            .collect();
        let quick_search_input = cx.new(|cx| {
            let mut field = search_input::TextInput::new(cx);
            field.clearable = true;
            field.prominent = true;
            field
        });
        live_subscriptions.push(cx.subscribe(
            &quick_search_input,
            |this, _, event: &search_input::Changed, cx| {
                this.quick_query_changed(event.0.clone(), cx)
            },
        ));
        live_subscriptions.push(cx.subscribe(
            &quick_search_input,
            |this, _, _: &search_input::Submitted, cx| this.quick_search_submit(cx),
        ));
        let subscription = cx.subscribe(&search, |this, _, event: &search_input::Changed, cx| {
            this.query_changed(event.0.clone(), cx)
        });
        let update_source_input = cx.new(|cx| {
            let mut input = search_input::TextInput::new(cx);
            input.placeholder = "Репозиторий GitHub · автор/Nexus".into();
            input.clearable = true;
            input.set_text(preferences.update_repository.clone(), cx);
            input
        });
        let mut this = Self {
            updates: updates_ui::UpdatesState::new(
                preferences.update_repository.clone(),
                preferences.auto_check_updates,
            ),
            update_source_input,
            startup: startup_ui::StartupState::default(),
            navigation: Default::default(),
            section: 0,
            library_columns: 4,
            preview_font: preferences.interface_font,
            build_filters_open: false,
            relic_analysis_tab: 0,
            market_filters_open: false,
            editor_inspector_tab: 0,
            world_tab: 0,
            world_tier: 0,
            world_mode: 0,
            theme: preferences.theme,
            players: 2,
            performance: preferences.performance,
            sidebar_collapsed: preferences.sidebar_collapsed,
            sidebar_compact_expanded: false,
            sidebar_width: if preferences.sidebar_collapsed {
                64.
            } else {
                212.
            },
            sidebar_motion: None,
            root_focus: cx.focus_handle(),
            quick_search: None,
            quick_search_focus_pending: false,
            quick_search_restore_focus: None,
            quick_search_generation: quick_search::QUICK_SEARCH_GENERATION,
            quick_search_input,
            reduced_motion: preferences.reduced_motion,
            settings_tab: 0,
            relic_workspace_ui: relic_ui::RelicWorkspaceState::default(),
            compact: false,
            core: CoreState::new(),
            art_cache: media_ui::ArtworkCache::new(cx),
            comparison: comparison_ui::ComparisonState::default(),
            builds: builds_ui::BuildsState::default(),
            editor: editor_ui::EditorState::default(),
            editor_item_query,
            editor_mod_query,
            editor_title,
            editor_arcane_query,
            editor_helminth_query,
            editor_riven_fields,
            builds_query,
            companion_query,
            companion: Default::default(),
            live: live_ui::LiveState::default(),
            profile: profile_ui::ProfileState::default(),
            profile_query,
            profile_fields,
            farm: farm_ui::FarmState::default(),
            star_chart: star_chart_ui::StarChartState::default(),
            star_chart_query,
            foundry: foundry_ui::FoundryState::default(),
            tray: tray_ui::TrayState::default(),
            overlay: overlay_ui::OverlayState::new(preferences.overlay.clone()),
            foundry_duration,
            mastery: mastery_ui::MasteryState::default(),
            mastery_fields,
            mastery_query,
            transition: 0,
            section_scroll: (0..SECTIONS.len())
                .map(|_| gpui::ScrollHandle::new())
                .collect(),
            market_input,
            relic_input,
            economy: relic_economy_ui::EconomyState::default(),
            relic_economy_fields,
            market_filters,
            _live_subscriptions: live_subscriptions,
            search,
            _search_subscription: subscription,
            icon: app_icon::render(THEMES[0]),
            icon_theme: None,
            window_icon: None,
        };
        this.farm.load_access();
        this.start_core(cx);
        this.overlay_apply(cx);
        this
    }

    fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        let target = if self.compact {
            self.sidebar_compact_expanded = !self.sidebar_compact_expanded;
            if self.sidebar_compact_expanded {
                212.
            } else {
                64.
            }
        } else {
            self.sidebar_collapsed = !self.sidebar_collapsed;
            self.save_preferences();
            if self.sidebar_collapsed { 64. } else { 212. }
        };
        if self.performance || cx.reduce_motion() {
            self.sidebar_width = target;
            self.sidebar_motion = None;
        } else {
            self.sidebar_motion = Some((std::time::Instant::now(), self.sidebar_width, target));
        }
        cx.notify();
    }
}

impl Render for Nexus {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let compact = window.viewport_size().width < px(1100.);
        if compact != self.compact {
            self.sidebar_compact_expanded = false;
            self.sidebar_width = if compact || self.sidebar_collapsed {
                64.
            } else {
                212.
            };
            self.sidebar_motion = None;
        }
        self.compact = compact;
        if cx.reduce_motion()
            && let Some((_, _, target)) = self.sidebar_motion.take()
        {
            self.sidebar_width = target;
        }
        if let Some((started, from, to)) = self.sidebar_motion {
            let progress = (started.elapsed().as_secs_f32() / 0.18).clamp(0., 1.);
            let eased = 1. - (1. - progress).powi(3);
            self.sidebar_width = from + (to - from) * eased;
            if progress < 1. {
                window.request_animation_frame();
            } else {
                self.sidebar_motion = None;
                self.sidebar_width = to;
            }
        }
        let sidebar_width = self
            .sidebar_motion
            .map_or(self.sidebar_width, |(_, from, to)| from.max(to));
        let library_width = f32::from(window.viewport_size().width) - sidebar_width - 88.;
        self.library_columns = ((library_width + 12.) / 212.).floor().clamp(1., 6.) as usize;
        if self.navigation.focus_pending {
            self.navigation.focus_pending = false;
            self.quick_search_restore_focus = None;
            // A route may hide the focused picker. Keep shortcuts on a live focus path.
            window.focus(&self.root_focus, cx);
        }
        if self.quick_search_focus_pending {
            self.quick_search_focus_pending = false;
            window.focus(&self.quick_search_input.focus_handle(cx), cx);
        } else if let Some(focus) = self.quick_search_restore_focus.take() {
            window.focus(&focus, cx);
        }
        self.sync_economy_field(cx);
        self.begin_image_frame();
        self.art_cache.update(cx, |cache, _| cache.advance());
        let theme = THEMES[self.theme];
        if self.icon_theme != Some(self.theme) {
            match app_icon::WindowIcon::apply(window, theme) {
                Ok(icon) => self.window_icon = Some(icon),
                Err(error) => self.core.error = Some(format!("Иконка окна: {error:#}")),
            }
            self.icon = app_icon::render(theme);
            self.icon_theme = Some(self.theme);
            self.search.update(cx, |input, cx| {
                input.theme = theme;
                cx.notify();
            });
            for input in std::iter::once(&self.quick_search_input)
                .chain(std::iter::once(&self.market_input))
                .chain(std::iter::once(&self.relic_input))
                .chain(self.relic_economy_fields.iter())
                .chain(self.market_filters.iter())
                .chain(std::iter::once(&self.profile_query))
                .chain(self.profile_fields.iter())
                .chain(self.mastery_fields.iter())
                .chain(std::iter::once(&self.builds_query))
                .chain(std::iter::once(&self.companion_query))
                .chain(std::iter::once(&self.update_source_input))
                .chain(std::iter::once(&self.editor_item_query))
                .chain(std::iter::once(&self.editor_mod_query))
                .chain(std::iter::once(&self.editor_title))
                .chain(std::iter::once(&self.editor_arcane_query))
                .chain(std::iter::once(&self.editor_helminth_query))
                .chain(self.editor_riven_fields.iter())
                .chain(std::iter::once(&self.foundry_duration))
                .chain(std::iter::once(&self.mastery_query))
                .chain(std::iter::once(&self.star_chart_query))
            {
                input.update(cx, |input, cx| {
                    input.theme = theme;
                    cx.notify();
                });
            }
        }
        if self.updates.preparing {
            self.request_visible_images();
            return self.update_preparation_view().into_any_element();
        }
        if self.startup.visible() {
            self.request_visible_images();
            return self.startup_view(window, cx).into_any_element();
        }
        let content = if self.comparison.open {
            self.comparison_view(cx)
        } else if self.core.full_page {
            self.full_item_view(cx)
        } else {
            match self.section {
                0 => self.home_view(cx),
                1 => self.catalogue(cx),
                2 => self.relic_view(cx),
                3 => self.world_view(cx),
                4 => self.market_view(cx),
                5 => self.collection_view(cx),
                6 => self.planner_view(cx),
                7 => self.builds_view(cx),
                8 => {
                    if self.editor.active {
                        self.editor_view(cx)
                    } else {
                        self.editor_library_view(cx)
                    }
                }
                10 => self.settings_view(window, cx),
                FOUNDRY_SECTION => self.foundry_view(cx),
                STAR_CHART_SECTION => self.star_chart_view(cx),
                _ => self.companion_preview(cx),
            }
        };
        let main = self.shell(content, window, cx).into_any_element();
        self.request_visible_images();
        self.reveal_main(main, window, cx)
    }
}

fn open_window(cx: &mut App, secondary: bool) {
    let viewport = cx
        .primary_display()
        .map(|d| d.visible_bounds().size)
        .unwrap_or(size(px(1200.), px(800.)));
    let desired = size(
        px(1200.).min((viewport.width - px(32.)).max(px(640.))),
        px(780.).min((viewport.height - px(32.)).max(px(420.))),
    );
    let bounds = Bounds::centered(None, desired, cx);
    diagnostics::note("Creating main window");
    let opening = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(720.0), px(480.0))),
            titlebar: Some(TitlebarOptions {
                title: Some(
                    if secondary {
                        "Nexus · второе окно"
                    } else {
                        "Warframe Nexus"
                    }
                    .into(),
                ),
                appears_transparent: true,
                ..Default::default()
            }),
            window_background: settings_ui::window_background(false),
            kind: if secondary {
                WindowKind::PopUp
            } else {
                WindowKind::Normal
            },
            ..Default::default()
        },
        |window, cx| {
            let view = cx.new(Nexus::new);
            view.update(cx, |nexus, _| nexus.overlay_attach_main_window(window));
            window.set_background_appearance(settings_ui::window_background(
                view.read(cx).performance,
            ));
            window.focus(&view.read(cx).root_focus.clone(), cx);
            view
        },
    );
    cx.spawn(async move |cx| match opening.await {
        Ok(handle) => {
            diagnostics::note("Window created and first frame drawn");
            let _ = handle.update(cx, |_, window, _| window.activate_window());
        }
        Err(error) => {
            diagnostics::fatal(&format!("Ошибка создания окна: {error:#}"));
            if !secondary {
                cx.update(|cx| cx.quit());
            }
        }
    })
    .detach();
}

fn main() {
    diagnostics::init();
    let result = std::panic::catch_unwind(run_application);
    if result.is_err() {
        diagnostics::fatal("Ошибка инициализации приложения. Подробности записаны в журнал.");
        std::process::exit(1);
    }
    diagnostics::note("Application exited normally");
}
fn run_application() {
    gpui_platform::application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(|cx: &mut App| {
            preview_fonts::load(cx);
            search_input::bind_keys(cx);
            cx.bind_keys([
                KeyBinding::new("f11", ToggleFullscreen, Some("Nexus")),
                KeyBinding::new("ctrl-k", FocusSearch, Some("Nexus")),
                KeyBinding::new("alt-left", NavigateBack, Some("Nexus")),
                KeyBinding::new("alt-right", NavigateForward, Some("Nexus")),
                KeyBinding::new("escape", GoBack, Some("Nexus")),
            ]);
            cx.on_app_quit(|_| async {
                diagnostics::note("Application quit requested");
            })
            .detach();
            open_window(cx, false);
        });
}
