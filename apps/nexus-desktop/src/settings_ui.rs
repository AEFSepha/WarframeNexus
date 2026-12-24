use crate::Nexus;
use crate::design_ui::{button, panel};
use gpui::{Context, Div, Window, WindowBackgroundAppearance, div, prelude::*, px, rgb, size};
use nexus_glass::THEMES;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Preferences {
    pub theme: usize,
    pub overlay: crate::overlay_ui::OverlayPreferences,
    pub interface_font: usize,
    pub language: crate::i18n::Language,
    pub performance: bool,
    pub sidebar_collapsed: bool,
    pub update_repository: String,
    pub update_source_configured: bool,
    #[serde(default = "default_auto_check")]
    pub auto_check_updates: bool,
}
fn default_auto_check() -> bool {
    true
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            theme: 0,
            overlay: Default::default(),
            interface_font: crate::preview_fonts::DEFAULT_FONT,
            language: crate::i18n::Language::System,
            performance: false,
            sidebar_collapsed: false,
            update_repository: crate::updates::DEFAULT_REPOSITORY.into(),
            update_source_configured: false,
            auto_check_updates: true,
        }
    }
}

pub(crate) fn path() -> PathBuf {
    std::env::var_os("NEXUS_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|p| p.join("data")))
                .unwrap_or_else(|| PathBuf::from("data"))
        })
        .join("preferences.json")
}
impl Preferences {
    pub fn load() -> Self {
        let mut p: Self = std::fs::read(path())
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        p.normalize();
        p
    }
    fn normalize(&mut self) {
        self.theme = self.theme.min(THEMES.len() - 1);
        if self.interface_font >= crate::preview_fonts::FAMILIES.len() {
            self.interface_font = crate::preview_fonts::DEFAULT_FONT;
        }
        if !self.update_source_configured && self.update_repository.is_empty() {
            self.update_repository = crate::updates::DEFAULT_REPOSITORY.into();
        }
    }
}
impl Nexus {
    pub(crate) fn save_preferences(&mut self) {
        if let Err(e) = self.persist_preferences() {
            self.core.error = Some(format!("Не удалось сохранить настройки: {e}"));
        }
    }
    pub(crate) fn persist_preferences(&self) -> anyhow::Result<()> {
        let p = Preferences {
            theme: self.theme,
            overlay: self.overlay.prefs.clone(),
            interface_font: self.preview_font,
            language: crate::i18n::selection(),
            performance: self.performance,
            sidebar_collapsed: self.sidebar_collapsed,
            update_repository: self.updates.repository.clone(),
            update_source_configured: true,
            auto_check_updates: self.updates.auto_check,
        };
        (|| -> anyhow::Result<()> {
            let path = path();
            std::fs::create_dir_all(path.parent().unwrap())?;
            let temporary = path.with_extension("json.tmp");
            std::fs::write(&temporary, serde_json::to_vec_pretty(&p)?)?;
            std::fs::rename(temporary, path)?;
            Ok(())
        })()
    }
    pub(crate) fn settings_view(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        use crate::i18n::{Language, child as tr};
        let t = THEMES[self.theme];
        crate::design_ui::page(t).w_full().gap_4()
            .child(div().text_2xl().line_height(gpui::px(32.)).child(tr("Настройки")))
            .child(self.tray_panel(cx))
            .child(self.overlay_settings(cx))
            .child(panel(t).gap_3()
            .child(div().text_lg().line_height(gpui::px(24.)).child(tr("Язык интерфейса")))
            .child(div().flex().flex_wrap().gap_2().children([
                (Language::System, crate::i18n::choose("Автоматически · язык Windows", "Automatic · Windows language")),
                (Language::Russian, "Русский"),
                (Language::English, "English"),
            ].into_iter().enumerate().map(|(index, (language, label))| {
                button(t, crate::i18n::selection() == language).id(("settings-language", index))
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        crate::i18n::select(language);
                        this.live.world = None;
                        this.refresh_world(false, cx);
                        this.save_preferences();
                        cx.refresh_windows();
                        cx.notify();
                    }))
            })))
            .child(div().text_sm().text_color(rgb(t.muted)).child(tr("Автоматически: русский для Windows на русском, английский для остальных языков. Выбор сохраняется и применяется сразу.")))
            .child(div().text_lg().line_height(gpui::px(24.)).child(tr("Шрифт интерфейса")))
            .child(self.interface_font_picker(cx))
            .child(div().text_sm().text_color(rgb(t.muted)).child(tr("Применяется сразу и сохраняется на этом устройстве.")))
)
            .child(panel(t).gap_3()
            .child(div().text_lg().line_height(gpui::px(24.)).child(tr("Оформление")))
            .child(div().flex().flex_wrap().gap_3().children(THEMES.iter().copied().enumerate().map(|(index, theme)| {
                let selected = self.theme == index;
                button(t, selected).id(("settings-theme", index)).w(px(164.)).p_2()
                    .flex().flex_col().gap_2()
                    .child(theme_preview(theme))
                    .child(div().flex().justify_between().items_center().text_sm()
                        .child(theme.name).child(if selected { "✓" } else { "" }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.theme = index; this.save_preferences(); cx.notify();
                    }))
            })))
            .child(div().text_sm().text_color(rgb(t.muted)).child(tr("Превью показывает фон, панели и акцент темы. Прозрачность зависит от выбранного режима отрисовки.")))
            .child(div().flex().flex_wrap().gap_2()
                .child(button(t, !self.performance).id("balanced").child(tr("Balanced · размытие"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.performance = false; window.set_background_appearance(WindowBackgroundAppearance::Blurred);
                        this.save_preferences(); cx.notify();
                    })))
                .child(button(t, self.performance).id("performance").child(tr("Performance · непрозрачный фон"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.performance = true; window.set_background_appearance(WindowBackgroundAppearance::Opaque);
                        this.save_preferences(); cx.notify();
                    }))))
)
            .child(panel(t).gap_3()
            .child(div().text_lg().line_height(gpui::px(24.)).child(tr("Окно и навигация")))
            .child(div().flex().flex_wrap().gap_2()
                .child(button(t, self.sidebar_collapsed).id("settings-sidebar").child(tr("Компактная боковая панель"))
                    .on_click(cx.listener(|this, _, _, cx| { this.toggle_sidebar(cx); })))
                .child(button(t, window.is_maximized()).id("settings-maximize").child(tr("Развернуть / восстановить окно"))
                    .on_click(|_, window, _| crate::shell_ui::toggle_maximize(window)))
                .child(button(t, window.is_fullscreen()).id("settings-fullscreen").child(tr("Полный экран · F11"))
                    .on_click(|_, window, _| window.toggle_fullscreen())))
            .child(div().flex().flex_wrap().gap_2()
                .child(button(t, false).id("settings-small-window").child(tr("Компактное окно · 800 × 600"))
                    .on_click(|_, window, _| resize_window(window, 800., 600.)))
                .child(button(t, false).id("settings-normal-window").child(tr("Обычное окно · 1200 × 780"))
                    .on_click(|_, window, _| resize_window(window, 1200., 780.))))
)
            .child(self.updates_view(cx))
            .child(div().text_lg().line_height(gpui::px(24.)).child(tr("Данные")))
            .child(div().text_sm().text_color(rgb(t.muted)).child(tr(self.startup.status.clone())))
            .child(button(t, false).id("settings-sync").child(tr(if self.core.syncing { "Обновление каталога…" } else { "Обновить каталог" }))
                .on_click(cx.listener(|this, _, _, cx| this.sync_catalog(cx))))
            .when_some(self.core.error.clone(), |el, error| el.child(div().text_sm().text_color(rgb(t.accent)).child(tr(error))))
            .child(div().text_sm().text_color(rgb(t.muted)).child(tr("Тема, режим отрисовки и состояние меню сохраняются на этом устройстве. Esc выходит из полного экрана.")))
    }
}

fn theme_preview(theme: nexus_glass::Theme) -> Div {
    use gpui::rgba;
    div()
        .h(px(76.))
        .w_full()
        .rounded_lg()
        .overflow_hidden()
        .bg(rgb(theme.background))
        .border_1()
        .border_color(rgba(theme.border))
        .flex()
        .gap_2()
        .p_2()
        .child(
            div()
                .w(px(21.))
                .h_full()
                .rounded_md()
                .bg(rgba(theme.surface))
                .flex()
                .flex_col()
                .gap_2()
                .p_1()
                .children((0..3).map(|i| {
                    div().h(px(5.)).w_full().rounded_sm().bg(if i == 0 {
                        rgb(theme.accent)
                    } else {
                        rgb(theme.muted)
                    })
                })),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .w(px(55.))
                        .h(px(5.))
                        .rounded_sm()
                        .bg(rgb(theme.foreground)),
                )
                .child(
                    div()
                        .flex_1()
                        .rounded_md()
                        .bg(rgba(theme.surface))
                        .p_2()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(div().h(px(4.)).w(px(37.)).rounded_sm().bg(rgb(theme.muted)))
                        .child(
                            div()
                                .h(px(8.))
                                .w(px(30.))
                                .rounded_sm()
                                .bg(rgb(theme.accent)),
                        ),
                ),
        )
}

fn resize_window(window: &mut Window, width: f32, height: f32) {
    if window.is_fullscreen() {
        window.toggle_fullscreen();
    }
    if window.is_maximized() {
        crate::shell_ui::toggle_maximize(window);
    }
    window.resize(size(px(width), px(height)));
}

#[cfg(test)]
mod preference_tests {
    use super::*;
    #[test]
    fn language_migration_and_manual_override_preserve_appearance() {
        use crate::i18n::Language;
        let mut old: Preferences =
            serde_json::from_str(r#"{"theme":2,"performance":false}"#).unwrap();
        assert_eq!(old.language, Language::System);
        assert_eq!(old.interface_font, crate::preview_fonts::DEFAULT_FONT);
        old.interface_font = 2;
        old.language = Language::English;
        let restored: Preferences =
            serde_json::from_slice(&serde_json::to_vec(&old).unwrap()).unwrap();
        assert_eq!(restored.language, Language::English);
        assert_eq!(restored.interface_font, 2);
        assert_eq!(restored.theme, 2);
        assert!(!restored.performance);
        let future: Preferences =
            serde_json::from_str(r#"{"theme":1,"language":"future_locale"}"#).unwrap();
        assert_eq!(future.language, Language::System);
        assert_eq!(future.theme, 1);
        assert_eq!(Preferences::default().theme, 0);
        assert!(!Preferences::default().performance);
    }
    #[test]
    fn old_preferences_keep_their_values_and_get_update_defaults() {
        let mut prefs: Preferences =
            serde_json::from_str(r#"{"theme":3,"performance":true,"sidebar_collapsed":true}"#)
                .unwrap();
        assert_eq!(prefs.theme, 3);
        assert!(prefs.performance && prefs.sidebar_collapsed && prefs.auto_check_updates);
        assert_eq!(prefs.update_repository, crate::updates::DEFAULT_REPOSITORY);
        prefs.update_repository = "author/Nexus".into();
        prefs.auto_check_updates = false;
        let restored: Preferences =
            serde_json::from_slice(&serde_json::to_vec(&prefs).unwrap()).unwrap();
        assert_eq!(restored.update_repository, "author/Nexus");
        assert!(!restored.auto_check_updates);
        assert_eq!(restored.theme, 3);
    }
    #[test]
    fn official_source_migrates_old_empty_value_but_respects_explicit_opt_out() {
        let mut old: Preferences = serde_json::from_str(
            r#"{"theme":3,"update_repository":"","auto_check_updates":false}"#,
        )
        .unwrap();
        old.normalize();
        assert_eq!(old.update_repository, crate::updates::DEFAULT_REPOSITORY);
        assert!(!old.auto_check_updates);
        assert_eq!(old.theme, 3);
        let mut disabled: Preferences =
            serde_json::from_str(r#"{"update_repository":"","update_source_configured":true}"#)
                .unwrap();
        disabled.normalize();
        assert!(disabled.update_repository.is_empty());
    }
}
