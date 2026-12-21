//! Original Nexus emblem, rasterized from the same geometry for every theme.
use gpui::RenderImage;
use nexus_glass::Theme;
use std::sync::Arc;

fn distance(x: f32, y: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let dx = b.0 - a.0;
    let dy = b.1 - a.1;
    let t = (((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    ((x - a.0 - t * dx).powi(2) + (y - a.1 - t * dy).powi(2)).sqrt()
}
pub fn pixels(theme: Theme) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(64 * 64 * 4);
    let edges = [
        ((32., 8.), (56., 32.)),
        ((56., 32.), (32., 56.)),
        ((32., 56.), (8., 32.)),
        ((8., 32.), (32., 8.)),
        ((22., 42.), (22., 22.)),
        ((22., 22.), (42., 42.)),
        ((42., 42.), (42., 22.)),
    ];
    for y in 0..64 {
        for x in 0..64 {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let d = edges
                .iter()
                .map(|(a, b)| distance(px, py, *a, *b))
                .fold(f32::MAX, f32::min);
            let ink = (2.0 - d).clamp(0., 1.);
            let inside = (px - 32.).abs() + (py - 32.).abs() < 28.;
            let alpha = if inside { 255 } else { 0 };
            let blend = |shift: u32| {
                let a = ((theme.accent >> shift) & 255) as f32;
                let b = ((theme.background >> shift) & 255) as f32;
                (b + (a - b) * ink) as u8
            };
            bytes.extend([blend(16), blend(8), blend(0), alpha]);
        }
    }
    bytes
}
pub fn render(theme: Theme) -> Arc<RenderImage> {
    let mut bytes = pixels(theme);
    for pixel in bytes.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Arc::new(RenderImage::new(vec![image::Frame::new(
        image::RgbaImage::from_raw(64, 64, bytes).expect("fixed icon dimensions"),
    )]))
}

/// A DIB image suitable for CreateIconFromResourceEx and an .ico resource entry.
pub fn dib(theme: Theme) -> Vec<u8> {
    let pixels = pixels(theme);
    let mut bytes = Vec::new();
    for value in [40u32, 64, 128, 0x00200001, 0, 64 * 64 * 4, 0, 0, 0, 0] {
        bytes.extend(value.to_le_bytes());
    }
    for row in (0..64).rev() {
        for x in 0..64 {
            let p = &pixels[(row * 64 + x) * 4..][..4];
            bytes.extend([p[2], p[1], p[0], p[3]]);
        }
    }
    bytes.extend(vec![0u8; 64 * 64 / 8]);
    bytes
}

#[cfg(windows)]
pub struct WindowIcon(windows::Win32::UI::WindowsAndMessaging::HICON);
#[cfg(windows)]
impl WindowIcon {
    pub fn apply(window: &gpui::Window, theme: Theme) -> anyhow::Result<Self> {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use windows::Win32::{
            Foundation::{HWND, LPARAM, WPARAM},
            UI::WindowsAndMessaging::*,
        };
        let RawWindowHandle::Win32(handle) = HasWindowHandle::window_handle(window)
            .map_err(|error| anyhow::anyhow!("{error:?}"))?
            .as_raw()
        else {
            anyhow::bail!("Not a Win32 window")
        };
        let hwnd = HWND(handle.hwnd.get() as *mut _);
        // The icon is retained for the entire window/theme lifetime and destroyed on replacement.
        let icon = unsafe {
            CreateIconFromResourceEx(&dib(theme), true, 0x00030000, 64, 64, LR_DEFAULTCOLOR)?
        };
        unsafe {
            SendMessageW(
                hwnd,
                WM_SETICON,
                Some(WPARAM(ICON_BIG as usize)),
                Some(LPARAM(icon.0 as isize)),
            );
            SendMessageW(
                hwnd,
                WM_SETICON,
                Some(WPARAM(ICON_SMALL as usize)),
                Some(LPARAM(icon.0 as isize)),
            );
        }
        Ok(Self(icon))
    }
}
#[cfg(windows)]
impl Drop for WindowIcon {
    fn drop(&mut self) {
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::DestroyIcon(self.0);
        }
    }
}
