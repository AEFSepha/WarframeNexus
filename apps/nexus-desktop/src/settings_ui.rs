use crate::Nexus;
use crate::design_ui::{accessible_button, accessible_tab, panel};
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
    pub reduced_motion: bool,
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
            reduced_motion: false,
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
            reduced_motion: self.reduced_motion,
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
        use crate::i18n::{Language, child as tr, choose};
        let t = THEMES[self.theme];
        let tabs = [
            choose("Оформление", "Appearance"),
            choose("Поведение", "Behavior"),
            choose("Уведомления и оверлей", "Notifications & overlay"),
            choose("Данные и обновления", "Data & updates"),
        ];
        let header = div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .text_2xl()
                    .line_height(px(32.))
                    .child(choose("Настройки", "Settings")),
            )
            .child(
                div()
                    .id("settings-tablist")
                    .role(gpui::Role::TabList)
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .children(tabs.into_iter().enumerate().map(|(i, label)| {
                        accessible_tab(t, self.settings_tab == i, ("settings-tab", i), label)
                            .child(label)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.settings_tab = i;
                                this.section_scroll[10].set_offset(gpui::Point::default());
                                cx.notify();
                            }))
                    })),
            );
        let body=match self.settings_tab {
            0 => div().flex().flex_col().gap_3()
                .child(panel(t)
                    .child(div().text_lg().child(choose("Язык и шрифт","Language & font")))
                    .child(div().flex().flex_wrap().gap_2().children([
                        (Language::System,choose("Автоматически · язык Windows","Automatic · Windows language")),
                        (Language::Russian,"Русский"),(Language::English,"English")
                    ].into_iter().enumerate().map(|(i,(language,label))|
                        accessible_button(t,crate::i18n::selection()==language,("settings-language",i),label).child(label)
                            .on_click(cx.listener(move |this,_,_,cx|{
                                crate::i18n::select(language);
                                // Retain last successful world snapshot on a source outage.
                                this.refresh_world(false,cx);
                                this.save_preferences();cx.refresh_windows();cx.notify();
                            })))))
                    .child(self.interface_font_picker(cx))
                    .child(div().text_sm().text_color(rgb(t.muted)).child(choose("Изменения применяются сразу и сохраняются на этом ПК.","Changes apply immediately and are saved on this PC."))))
                .child(panel(t).child(div().text_lg().child(choose("Тема","Theme")))
                    .child(div().flex().flex_wrap().gap_3().children(THEMES.iter().copied().enumerate().map(|(i,theme)|{
                        let selected=self.theme==i;
                        accessible_button(t,selected,("settings-theme",i),theme.name).w(px(156.)).p_2().flex().flex_col().gap_2()
                            .child(theme_preview(theme))
                            .child(div().flex().justify_between().items_center().text_sm().child(theme.name).child(if selected{"✓"}else{""}))
                            .on_click(cx.listener(move |this,_,_,cx|{this.theme=i;this.save_preferences();cx.notify()}))
                    })))
                    .child(div().text_sm().text_color(rgb(t.muted)).child(if legacy_window_composition() {choose("Windows 10: совместимое оформление без размытия рабочего стола; тема и стеклянные панели сохраняются.","Windows 10: compatible backdrop without desktop blur; theme and glass panels stay.")} else {choose("Размытие и прозрачность включаются в сбалансированном режиме.","Blur and transparency are enabled in balanced mode.")}))
                    .child(div().flex().flex_wrap().gap_2()
                        .child(accessible_button(t,!self.performance,"balanced",choose("Сбалансированный · стекло","Balanced · glass")).child(choose("Сбалансированный · стекло","Balanced · glass"))
                            .on_click(cx.listener(|this,_,window,cx|{
                                this.performance=false;window.set_background_appearance(window_background(false));
                                this.apply_motion_preference(cx);this.save_preferences();cx.notify();
                            })))
                        .child(accessible_button(t,self.performance,"performance",choose("Производительность · непрозрачный","Performance · opaque")).child(choose("Производительность · непрозрачный","Performance · opaque"))
                            .on_click(cx.listener(|this,_,window,cx|{
                                this.performance=true;window.set_background_appearance(window_background(true));
                                this.apply_motion_preference(cx);this.save_preferences();cx.notify();
                            }))))),
            1 => div().flex().flex_col().gap_3()
                .child(panel(t).child(div().text_lg().child(choose("Движение","Motion")))
                    .child(accessible_button(t,self.reduced_motion,"reduced-motion",choose("Меньше анимаций","Reduced motion"))
                        .aria_description(if self.reduced_motion{choose("Включено","Enabled")}else{choose("Выключено","Disabled")})
                        .child(if self.reduced_motion {choose("Меньше анимаций · включено","Reduced motion · on")} else {choose("Меньше анимаций · выключено","Reduced motion · off")})
                        .on_click(cx.listener(|this,_,_,cx|{this.reduced_motion = !this.reduced_motion;this.apply_motion_preference(cx);this.save_preferences();cx.notify()})))
                    .child(div().text_sm().text_color(rgb(t.muted)).child(choose("Уменьшает необязательные анимации, не отключая стекло. Режим производительности и системное отключение анимации учитываются автоматически.","Reduces nonessential motion without disabling glass. Performance mode and system motion settings are respected."))))
                .child(panel(t).child(div().text_lg().child(choose("Окно и навигация","Window & navigation")))
                    .child(div().flex().flex_wrap().gap_2()
                        .child(accessible_button(t,self.sidebar_collapsed,"settings-sidebar",choose("Компактное меню в широком окне","Compact menu in wide windows")).child(choose("Компактное меню в широком окне","Compact menu in wide windows"))
                            .on_click(cx.listener(|this,_,_,cx|{if this.compact{this.sidebar_collapsed = !this.sidebar_collapsed;this.save_preferences();cx.notify()}else{this.toggle_sidebar(cx)}})))
                        .child(accessible_button(t,window.is_maximized(),"settings-maximize",choose("Развернуть / восстановить","Maximize / restore")).child(choose("Развернуть / восстановить","Maximize / restore"))
                            .on_click(|_,window,_|crate::shell_ui::toggle_maximize(window)))
                        .child(accessible_button(t,window.is_fullscreen(),"settings-fullscreen",choose("Полный экран · F11","Fullscreen · F11")).aria_keyshortcuts("F11").child(choose("Полный экран · F11","Fullscreen · F11"))
                            .on_click(|_,window,_|window.toggle_fullscreen())))
                    .child(div().flex().flex_wrap().gap_2()
                        .child(accessible_button(t,false,"settings-min-window","720 × 480").child("720 × 480").on_click(|_,window,_|resize_window(window,720.,480.)))
                        .child(accessible_button(t,false,"settings-small-window","800 × 600").child("800 × 600").on_click(|_,window,_|resize_window(window,800.,600.)))
                        .child(accessible_button(t,false,"settings-normal-window","1200 × 780").child("1200 × 780").on_click(|_,window,_|resize_window(window,1200.,780.))))
                    .child(div().text_sm().text_color(rgb(t.muted)).child(choose("В узком окне меню сворачивается временно; при расширении вернётся выбранное состояние.","Narrow windows temporarily collapse the menu; your wide-window preference is restored when resized.")))),
            2 => div().flex().flex_col().gap_3().child(self.tray_panel(cx)).child(self.overlay_settings(cx)),
            _ => div().flex().flex_col().gap_3()
                .child(panel(t).child(div().text_lg().child(choose("Источники данных","Data sources")))
                    .child(div().text_sm().text_color(rgb(t.muted)).child(tr(self.startup.status.clone())))
                    .child(accessible_button(t,false,"settings-sync",choose("Обновить каталог","Refresh catalogue")).child(if self.core.syncing{choose("Обновление каталога…","Updating catalogue…")}else{choose("Обновить каталог","Refresh catalogue")})
                        .on_click(cx.listener(|this,_,_,cx|this.sync_catalog(cx)))))
                .child(self.updates_view(cx)),
        };
        crate::design_ui::page(t)
            .w_full()
            .gap_3()
            .child(header)
            .child(body)
            .when_some(self.core.error.clone(), |el, error| {
                el.child(div().text_sm().text_color(rgb(t.accent)).child(tr(error)))
            })
    }
    pub(crate) fn apply_motion_preference(&self, cx: &mut Context<Self>) {
        cx.set_reduce_motion(self.performance || self.reduced_motion || system_reduced_motion());
    }
}

// Use the OS build, not the manifest-dependent Win32 version API. Windows 10
// acrylic blurs the full desktop behind the window and can exhibit costly
// recomposition during native movement. Keep glass panels inside an opaque
// themed client surface on Win10; the native resize/Snap frame stays intact.
#[cfg(any(windows, test))]
fn legacy_window_build(build: u32) -> bool {
    build < 22000
}
pub(crate) fn legacy_window_composition() -> bool {
    #[cfg(windows)]
    {
        static LEGACY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *LEGACY.get_or_init(|| {
            use windows::Win32::System::SystemInformation::OSVERSIONINFOW;
            let mut version = OSVERSIONINFOW {
                dwOSVersionInfoSize: std::mem::size_of::<OSVERSIONINFOW>() as u32,
                ..Default::default()
            };
            // SAFETY: RtlGetVersion fills an initialized, correctly sized local struct.
            let status =
                unsafe { windows::Wdk::System::SystemServices::RtlGetVersion(&mut version) };
            status.ok().is_err() || legacy_window_build(version.dwBuildNumber)
        })
    }
    #[cfg(not(windows))]
    {
        false
    }
}
pub(crate) fn opaque_window(performance: bool) -> bool {
    performance || legacy_window_composition()
}
pub(crate) fn window_background(performance: bool) -> WindowBackgroundAppearance {
    if opaque_window(performance) {
        WindowBackgroundAppearance::Opaque
    } else {
        WindowBackgroundAppearance::Blurred
    }
}

// Query Windows accessibility preference without modifying system settings.
pub(crate) fn system_reduced_motion() -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::UI::WindowsAndMessaging::{
            SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
        };
        let mut enabled = windows::core::BOOL(1);
        // SAFETY: SPI_GETCLIENTAREAANIMATION writes a BOOL to a valid local pointer.
        unsafe {
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                Some((&mut enabled as *mut windows::core::BOOL).cast()),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )
        }
        .is_ok()
            && !enabled.as_bool()
    }
    #[cfg(not(windows))]
    {
        false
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

#[cfg(test)]
#[test]
fn legacy_window_policy_keeps_acrylic_off_windows_10() {
    assert!(legacy_window_build(19041));
    assert!(legacy_window_build(19045));
    assert!(legacy_window_build(0));
    assert!(!legacy_window_build(22000));
    assert!(!legacy_window_build(26300));
}
