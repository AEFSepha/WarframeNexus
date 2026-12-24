//! Opt-in session-only tray service. It never uses game input or background capture.
//! Windows shell notifications are best-effort and can be suppressed by OS policy.
use crate::{
    Nexus,
    design_ui::{button, panel},
    i18n::choose,
};
use gpui::{Context, Div, Window, div, prelude::*, rgb};
use nexus_data_sync::live::now;
use nexus_domain::live::timestamp;
use nexus_glass::THEMES;
use std::collections::BTreeSet;

#[derive(Default)]
pub(crate) struct TrayState {
    service: Option<native::Service>,
    error: Option<String>,
    baro: bool,
    alerts: bool,
    craft: bool,
    notified: BTreeSet<String>,
    attempted_at: i64,
}

fn active_key(entry: &serde_json::Value, prefix: &str, current: i64) -> Option<String> {
    let start = entry["activation"].as_str().and_then(timestamp)?;
    let end = entry["expiry"].as_str().and_then(timestamp)?;
    let id = entry["id"].as_str()?;
    (!id.is_empty() && id.len() <= 256 && start <= current && current < end)
        .then(|| format!("{prefix}:{id}:{start}:{end}"))
}

impl Nexus {
    fn toggle_tray(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.tray.service.take().is_none() {
            match native::Service::start(window, THEMES[self.theme]) {
                Ok(service) => {
                    self.tray.service = Some(service);
                    self.tray.error = None;
                    self.tray.craft = true;
                    self.tray.attempted_at = 0;
                    if self.profile.view.is_none() {
                        self.profile_load(cx);
                    }
                }
                Err(error) => self.tray.error = Some(error),
            }
        }
        cx.notify();
    }

    /// The shell's own close button must hide rather than remove the GPUI window.
    /// The native subclass also handles WM_CLOSE (Alt+F4).
    pub(crate) fn close_or_tray(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(service) = &self.tray.service {
            if service.hide() {
                return;
            }
            self.tray.service = None;
            self.tray.error = Some(
                choose(
                    "Значок трея недоступен. Режим выключен; нажми закрыть повторно.",
                    "Tray icon unavailable. Mode disabled; press close again.",
                )
                .into(),
            );
            cx.notify();
        } else {
            window.remove_window();
        }
    }

    pub(crate) fn tray_panel(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let active = self.tray.service.is_some();
        let mut card = panel(t).gap_2()
            .child(div().text_lg().child(choose("Фоновая работа и уведомления", "Tray and notifications")))
            .child(div().text_sm().text_color(rgb(t.muted)).child(choose(
                "Режим на текущий сеанс. Закрытие окна скрывает Nexus в трее; двойной щелчок возвращает его. Чтобы завершить приложение, выбери «Выход» в меню значка. Игру можно закрыть, но Nexus должен работать.",
                "Session-only mode. Closing hides Nexus in the tray; double-click to restore. Choose Quit from the tray menu to exit. You can close the game, but Nexus must keep running.",
            )))
            .child(button(t, active).id("tray-toggle").child(if active {
                choose("Выключить режим трея", "Disable tray mode")
            } else {
                choose("Оставлять Nexus в трее", "Keep Nexus in tray")
            }).on_click(cx.listener(|this, _, window, cx| this.toggle_tray(window, cx))));
        if active {
            card = card
                .child(div().flex().gap_2().flex_wrap()
                    .child(button(t, self.tray.craft).id("tray-craft").child(choose("Крафт готов", "Craft ready")).on_click(cx.listener(|this, _, _, cx| {
                        this.tray.craft = !this.tray.craft;
                        cx.notify();
                    })))
                    .child(button(t, self.tray.baro).id("tray-baro").child(choose("Прибытие Баро", "Baro arrives")).on_click(cx.listener(|this, _, _, cx| {
                        this.tray.baro = !this.tray.baro;
                        cx.notify();
                    })))
                    .child(button(t, self.tray.alerts).id("tray-alerts").child(choose("Оповещения мира", "World alerts")).on_click(cx.listener(|this, _, _, cx| {
                        this.tray.alerts = !this.tray.alerts;
                        cx.notify();
                    }))))
                .child(div().text_xs().text_color(rgb(t.muted)).child(choose(
                    "Уведомления Windows могут быть отключены или скрыты системным режимом «Не беспокоить». События мира: только актуальный проверенный снимок. После выхода Nexus уведомления не отправляются.",
                    "Windows can suppress notifications, including in Do Not Disturb. World events require fresh verified snapshots. No notifications after Nexus quits.",
                )));
        }
        if let Some(error) = &self.tray.error {
            card = card.child(
                div()
                    .text_xs()
                    .text_color(rgb(t.accent))
                    .child(error.clone()),
            );
        }
        card
    }

    pub(crate) fn tray_tick(&mut self, cx: &mut Context<Self>) {
        let current = now();
        if self.tray.service.is_none() || current.saturating_sub(self.tray.attempted_at) < 15 {
            return;
        }
        self.tray.attempted_at = current;
        let mut notices = Vec::new();
        if self.tray.craft {
            for job in self
                .profile
                .view
                .as_ref()
                .and_then(|v| v.profile.foundry.as_ref())
                .into_iter()
                .flatten()
            {
                if job.ready(current) {
                    notices.push((
                        format!("craft:{}", job.id),
                        format!(
                            "{} · {}",
                            choose("Готово по таймеру", "Timer finished"),
                            job.name
                        ),
                    ));
                }
            }
        }
        if self.live.world_error.is_none()
            && !self.live.world_cached
            && let Some(world) = &self.live.world
            && !world.stale(current, 900)
            && world.data["timestamp"]
                .as_str()
                .and_then(timestamp)
                .is_some_and(|time| time <= current && current.saturating_sub(time) < 900)
        {
            if self.tray.baro
                && let Some(key) = active_key(&world.data["voidTrader"], "baro", current)
            {
                notices.push((
                    key,
                    choose("Баро Ки’Тиир прибыл", "Baro Ki'Teer has arrived").into(),
                ));
            }
            if self.tray.alerts {
                for alert in world.data["alerts"].as_array().into_iter().flatten() {
                    if let Some(key) = active_key(alert, "alert", current) {
                        notices.push((
                            key,
                            choose("Новое оповещение мира", "Active world alert").into(),
                        ));
                    }
                }
            }
        }
        notices.retain(|(id, _)| !self.tray.notified.contains(id));
        if notices.is_empty() {
            return;
        }
        let count = notices.len();
        let mut message = notices
            .iter()
            .take(3)
            .map(|(_, text)| text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        if count > 3 {
            message.push_str(&format!("\n{} {}", choose("Ещё", "More:"), count - 3));
        }
        if self
            .tray
            .service
            .as_ref()
            .is_some_and(|s| s.notify(&message))
        {
            self.tray
                .notified
                .extend(notices.into_iter().map(|(key, _)| key));
        } else if self.tray.error.is_none() {
            self.tray.error = Some(
                choose(
                    "Windows не приняла уведомление. Проверь системные настройки.",
                    "Windows did not accept the notification. Check system settings.",
                )
                .into(),
            );
            cx.notify();
        }
    }
}

#[cfg(windows)]
mod native {
    use super::*;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::{
        Win32::{
            Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
            UI::{Shell::*, WindowsAndMessaging::*},
        },
        core::PCWSTR,
    };
    const ICON_ID: u32 = 0x4e58;
    const SUBCLASS_ID: usize = 0x4e455855;
    const TRAY_MESSAGE: u32 = WM_APP + 0x721;
    const OPEN: usize = 1;
    const QUIT: usize = 2;

    fn fill_wide(dst: &mut [u16], text: &str) {
        let max = dst.len().saturating_sub(1);
        for (i, code) in text.encode_utf16().take(max).enumerate() {
            dst[i] = code;
        }
        if max > 0 && (0xD800..=0xDBFF).contains(&dst[max - 1]) {
            dst[max - 1] = 0;
        }
    }
    fn base(hwnd: HWND) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: ICON_ID,
            ..Default::default()
        }
    }
    fn add_icon(hwnd: HWND, icon: HICON) -> bool {
        let mut data = base(hwnd);
        data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        data.uCallbackMessage = TRAY_MESSAGE;
        data.hIcon = icon;
        fill_wide(&mut data.szTip, "Warframe Nexus");
        unsafe { Shell_NotifyIconW(NIM_ADD, &data).as_bool() }
    }
    fn restore(hwnd: HWND) {
        unsafe {
            let _ = ShowWindow(hwnd, SW_RESTORE);
            let _ = SetForegroundWindow(hwnd);
        }
    }
    fn taskbar_created() -> u32 {
        static MSG_ID: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
        *MSG_ID
            .get_or_init(|| unsafe { RegisterWindowMessageW(windows::core::w!("TaskbarCreated")) })
    }
    fn remove(hwnd: HWND) {
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &base(hwnd));
            let _ = RemoveWindowSubclass(hwnd, Some(subclass), SUBCLASS_ID);
        }
    }

    unsafe extern "system" fn subclass(
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _id: usize,
        icon: usize,
    ) -> LRESULT {
        // All operations are on the owner window's UI thread. Refdata holds a retained icon handle.
        if message == WM_CLOSE {
            let mut probe = base(hwnd);
            probe.uFlags = NIF_TIP;
            fill_wide(&mut probe.szTip, "Warframe Nexus");
            if unsafe { Shell_NotifyIconW(NIM_MODIFY, &probe).as_bool() } {
                let _ = unsafe { ShowWindow(hwnd, SW_HIDE) };
                return LRESULT(0);
            }
            // Never strand a hidden window when Explorer's tray is unavailable.
            remove(hwnd);
        } else if message == WM_NCDESTROY {
            remove(hwnd);
        } else if message == TRAY_MESSAGE && wparam.0 == ICON_ID as usize {
            match lparam.0 as u32 {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => restore(hwnd),
                WM_RBUTTONUP => unsafe {
                    if let Ok(menu) = CreatePopupMenu() {
                        let open: Vec<u16> = choose("Открыть Nexus", "Open Nexus")
                            .encode_utf16()
                            .chain([0])
                            .collect();
                        let quit: Vec<u16> =
                            choose("Выход", "Quit").encode_utf16().chain([0]).collect();
                        let _ = AppendMenuW(menu, MF_STRING, OPEN, PCWSTR(open.as_ptr()));
                        let _ = AppendMenuW(menu, MF_STRING, QUIT, PCWSTR(quit.as_ptr()));
                        let mut pos = POINT::default();
                        if GetCursorPos(&mut pos).is_ok() {
                            let _ = SetForegroundWindow(hwnd);
                            let action = TrackPopupMenu(
                                menu,
                                TPM_RETURNCMD | TPM_NONOTIFY,
                                pos.x,
                                pos.y,
                                None,
                                hwnd,
                                None,
                            )
                            .0 as usize;
                            if action == OPEN {
                                restore(hwnd);
                            }
                            if action == QUIT {
                                // Explicit Quit bypasses the close-to-tray subclass.
                                remove(hwnd);
                                let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                            }
                            let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
                        }
                        let _ = DestroyMenu(menu);
                    }
                },
                _ => {}
            }
            return LRESULT(0);
        } else if message != 0 && message == taskbar_created() {
            if !add_icon(hwnd, HICON(icon as *mut _)) {
                restore(hwnd);
                remove(hwnd);
            }
        }
        unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
    }

    pub(super) struct Service {
        hwnd: HWND,
        icon: HICON,
    }
    impl Service {
        pub(super) fn start(window: &Window, theme: nexus_glass::Theme) -> Result<Self, String> {
            let RawWindowHandle::Win32(handle) = HasWindowHandle::window_handle(window)
                .map_err(|e| format!("{e:?}"))?
                .as_raw()
            else {
                return Err("Not a Win32 window".into());
            };
            let hwnd = HWND(handle.hwnd.get() as *mut _);
            let icon = unsafe {
                CreateIconFromResourceEx(
                    &crate::app_icon::dib(theme),
                    true,
                    0x00030000,
                    64,
                    64,
                    LR_DEFAULTCOLOR,
                )
            }
            .map_err(|e| e.to_string())?;
            if !add_icon(hwnd, icon) {
                let _ = unsafe { DestroyIcon(icon) };
                return Err(choose(
                    "Не удалось добавить значок в трей.",
                    "Could not add tray icon.",
                )
                .into());
            }
            let _ = taskbar_created();
            if !unsafe {
                SetWindowSubclass(hwnd, Some(subclass), SUBCLASS_ID, icon.0 as usize).as_bool()
            } {
                let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &base(hwnd)) };
                let _ = unsafe { DestroyIcon(icon) };
                return Err(choose(
                    "Не удалось включить режим трея.",
                    "Could not enable tray mode.",
                )
                .into());
            }
            Ok(Self { hwnd, icon })
        }
        pub(super) fn hide(&self) -> bool {
            let mut probe = base(self.hwnd);
            probe.uFlags = NIF_TIP;
            fill_wide(&mut probe.szTip, "Warframe Nexus");
            if !unsafe { Shell_NotifyIconW(NIM_MODIFY, &probe).as_bool() } {
                return false;
            }
            let _ = unsafe { ShowWindow(self.hwnd, SW_HIDE) };
            true
        }
        pub(super) fn notify(&self, text: &str) -> bool {
            let mut data = base(self.hwnd);
            data.uFlags = NIF_INFO;
            data.dwInfoFlags = NIIF_INFO | NIIF_RESPECT_QUIET_TIME;
            fill_wide(&mut data.szInfo, text);
            fill_wide(&mut data.szInfoTitle, "Warframe Nexus");
            unsafe { Shell_NotifyIconW(NIM_MODIFY, &data).as_bool() }
        }
    }
    impl Drop for Service {
        fn drop(&mut self) {
            unsafe {
                if IsWindow(Some(self.hwnd)).as_bool() {
                    remove(self.hwnd);
                }
                let _ = DestroyIcon(self.icon);
            }
        }
    }
}

#[cfg(not(windows))]
mod native {
    use super::*;
    pub(super) struct Service;
    impl Service {
        pub(super) fn start(_: &Window, _: nexus_glass::Theme) -> Result<Self, String> {
            Err(choose(
                "Режим трея доступен только на Windows.",
                "Tray mode is only available on Windows.",
            )
            .into())
        }
        pub(super) fn hide(&self) -> bool {
            false
        }
        pub(super) fn notify(&self, _: &str) -> bool {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_observed_active_events() {
        let event = serde_json::json!({"id":"baro","activation":"2026-01-01T00:00:00Z","expiry":"2026-01-02T00:00:00Z"});
        let start = nexus_domain::live::timestamp("2026-01-01T00:00:00Z").unwrap();
        assert!(super::active_key(&event, "baro", start).is_some());
        assert!(super::active_key(&event, "baro", start - 1).is_none());
        assert!(super::active_key(&event, "baro", start + 86400).is_none());
        assert!(super::active_key(&serde_json::Value::Null, "baro", start).is_none());
    }
}
