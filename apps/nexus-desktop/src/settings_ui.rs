use crate::Nexus;
use gpui::{Context, Div, Window, WindowBackgroundAppearance, div, prelude::*, px, rgb, size};
use nexus_glass::{THEMES, button, panel};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Preferences {
    pub theme: usize,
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
        let t = THEMES[self.theme];
        panel(t).w_full().gap_4().child(div().text_2xl().child("Настройки"))
            .child(self.updates_view(cx))
            .child(div().text_lg().child("Оформление"))
            .child(div().flex().flex_wrap().gap_2().children(THEMES.iter().enumerate().map(|(index,theme)|
                button(t,self.theme==index).id(("settings-theme",index)).child(theme.name)
                    .on_click(cx.listener(move |this,_,_,cx| {this.theme=index;this.save_preferences();cx.notify();})))))
            .child(div().flex().flex_wrap().gap_2()
                .child(button(t,!self.performance).id("balanced").child("Balanced · размытие")
                    .on_click(cx.listener(|this,_,window,cx| {
                        this.performance=false;window.set_background_appearance(WindowBackgroundAppearance::Blurred);
                        this.save_preferences();cx.notify();
                    })))
                .child(button(t,self.performance).id("performance").child("Performance · непрозрачный фон")
                    .on_click(cx.listener(|this,_,window,cx| {
                        this.performance=true;window.set_background_appearance(WindowBackgroundAppearance::Opaque);
                        this.save_preferences();cx.notify();
                    }))))
            .child(div().text_lg().child("Окно и навигация"))
            .child(div().flex().flex_wrap().gap_2()
                .child(button(t,self.sidebar_collapsed).id("settings-sidebar").child("Компактная боковая панель")
                    .on_click(cx.listener(|this,_,_,cx| {this.sidebar_collapsed= !this.sidebar_collapsed;this.save_preferences();cx.notify();})))
                .child(button(t,window.is_maximized()).id("settings-maximize").child("Развернуть / восстановить окно")
                    .on_click(|_,window,_|crate::shell_ui::toggle_maximize(window)))
                .child(button(t,window.is_fullscreen()).id("settings-fullscreen").child("Полный экран · F11")
                    .on_click(|_,window,_|window.toggle_fullscreen())))
            .child(div().flex().flex_wrap().gap_2()
                .child(button(t,false).id("settings-small-window").child("Компактное окно · 800 × 600")
                    .on_click(|_,window,_|resize_window(window,800.,600.)))
                .child(button(t,false).id("settings-normal-window").child("Обычное окно · 1200 × 780")
                    .on_click(|_,window,_|resize_window(window,1200.,780.))))
            .child(div().text_lg().child("Данные"))
            .child(div().text_sm().text_color(rgb(t.muted)).child(self.startup.status.clone()))
            .child(button(t,false).id("settings-sync").child(if self.core.syncing {"Обновление каталога…"}else{"Обновить каталог"})
                .on_click(cx.listener(|this,_,_,cx|this.sync_catalog(cx))))
            .when_some(self.core.error.clone(), |el,error|el.child(div().text_sm().text_color(rgb(t.accent)).child(error)))
            .child(div().text_sm().text_color(rgb(t.muted)).child("Тема, режим отрисовки и состояние меню сохраняются на этом устройстве. Esc выходит из полного экрана."))
    }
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
