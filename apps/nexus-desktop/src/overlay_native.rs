//! Only a registered Windows hotkey and a top-level window owned by Nexus.
//! No keyboard hooks, game input, process memory access or screenshot capture.
use super::OverlayKey;
use std::sync::mpsc::Receiver;

pub(crate) enum Event {
    Ready,
    Pressed(Option<usize>),
    Failed(String),
}
#[cfg(windows)]
mod platform {
    use super::*;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use std::{
        sync::{
            Arc,
            atomic::{AtomicBool, AtomicU32, Ordering},
            mpsc,
        },
        thread,
    };
    use windows::Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        System::Threading::{GetCurrentProcessId, GetCurrentThreadId},
        UI::{
            Input::KeyboardAndMouse::{
                MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey, VK_F7, VK_F8,
            },
            WindowsAndMessaging::*,
        },
    };
    pub(crate) struct Service {
        pub(crate) events: Receiver<Event>,
        stop: Arc<AtomicBool>,
        id: Arc<AtomicU32>,
    }
    impl Service {
        pub(crate) fn start(key: OverlayKey) -> Result<Self, String> {
            let (send, events) = mpsc::channel();
            let stop = Arc::new(AtomicBool::new(false));
            let id = Arc::new(AtomicU32::new(0));
            let s = stop.clone();
            let tid = id.clone();
            thread::Builder::new()
                .name("nexus-overlay-hotkey".into())
                .spawn(move || unsafe {
                    let mut msg = MSG::default();
                    let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
                    tid.store(GetCurrentThreadId(), Ordering::Release);
                    if s.load(Ordering::Acquire) {
                        tid.store(0, Ordering::Release);
                        return;
                    }
                    let vk = match key {
                        OverlayKey::F7 => VK_F7,
                        OverlayKey::F8 => VK_F8,
                    };
                    if RegisterHotKey(None, 89, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, vk.0 as u32)
                        .is_err()
                    {
                        let _ = send.send(Event::Failed(
                            "Hotkey unavailable or already registered".into(),
                        ));
                        tid.store(0, Ordering::Release);
                        return;
                    }
                    let _ = send.send(Event::Ready);
                    while !s.load(Ordering::Acquire) {
                        let result = GetMessageW(&mut msg, None, 0, 0);
                        if result.0 <= 0 || s.load(Ordering::Acquire) {
                            break;
                        }
                        if msg.message == WM_HOTKEY
                            && msg.wParam.0 == 89
                            && send
                                .send(Event::Pressed(crate::foundry_ocr::foreground_game_handle()))
                                .is_err()
                        {
                            break;
                        }
                    }
                    let _ = UnregisterHotKey(None, 89);
                    tid.store(0, Ordering::Release);
                })
                .map_err(|e| e.to_string())?;
            Ok(Self { events, stop, id })
        }
    }
    impl Drop for Service {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Release);
            let id = self.id.load(Ordering::Acquire);
            if id != 0 {
                let _ = unsafe { PostThreadMessageW(id, WM_QUIT, WPARAM(0), LPARAM(0)) };
            }
        }
    }
    pub(crate) fn hwnd(window: &gpui::Window) -> Option<usize> {
        let raw = HasWindowHandle::window_handle(window).ok()?.as_raw();
        let RawWindowHandle::Win32(handle) = raw else {
            return None;
        };
        Some(handle.hwnd.get() as usize)
    }
    pub(crate) fn topmost(window: &gpui::Window) -> bool {
        let Some(raw) = hwnd(window) else {
            return false;
        };
        unsafe {
            SetWindowPos(
                HWND(raw as *mut _),
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            )
            .is_ok()
        }
    }
    pub(crate) fn foreground_allowed(game: usize) -> bool {
        unsafe {
            let w = GetForegroundWindow();
            if w.0 as usize == game {
                return true;
            }
            if w.is_invalid() {
                return false;
            }
            let mut pid = 0;
            GetWindowThreadProcessId(w, Some(&mut pid));
            pid == GetCurrentProcessId()
        }
    }
    pub(crate) fn restore_main(raw: usize) {
        unsafe {
            let w = HWND(raw as *mut _);
            if !w.is_invalid() {
                let _ = ShowWindow(w, SW_RESTORE);
                let _ = SetForegroundWindow(w);
            }
        }
    }
}
#[cfg(not(windows))]
mod platform {
    use super::*;
    pub(crate) struct Service {
        pub(crate) events: Receiver<Event>,
    }
    impl Service {
        pub(crate) fn start(_: OverlayKey) -> Result<Self, String> {
            Err("Windows only".into())
        }
    }
    pub(crate) fn hwnd(_: &gpui::Window) -> Option<usize> {
        None
    }
    pub(crate) fn topmost(_: &gpui::Window) -> bool {
        false
    }
    pub(crate) fn foreground_allowed(_: usize) -> bool {
        false
    }
    pub(crate) fn restore_main(_: usize) {}
}
pub(super) use platform::{Service, foreground_allowed, hwnd, restore_main, topmost};
