//! Shared surface tokens for the native feasibility prototype.
use gpui::{Div, div, prelude::*, px, rgb, rgba};

#[derive(Clone, Copy)]
pub struct Theme {
    pub name: &'static str,
    pub background: u32,
    pub surface: u32,
    pub foreground: u32,
    pub muted: u32,
    pub accent: u32,
    pub border: u32,
    pub backdrop_alpha: u8,
}

pub const THEMES: [Theme; 5] = [
    Theme {
        name: "Umbra Glass",
        backdrop_alpha: 0x85,
        background: 0x10151c,
        surface: 0x202832dc,
        foreground: 0xf0f2f4,
        muted: 0xa5aebc,
        accent: 0xe7c887,
        border: 0xd8e5ff28,
    },
    Theme {
        name: "Orokin Glass",
        backdrop_alpha: 0xeb,
        background: 0xe7e6e1,
        surface: 0xffffffdf,
        foreground: 0x292a30,
        muted: 0x565964,
        accent: 0x866018,
        border: 0x5c503845,
    },
    Theme {
        name: "Corpus Glass",
        backdrop_alpha: 0x85,
        background: 0x0b1c2a,
        surface: 0x16394cda,
        foreground: 0xe2f7ff,
        muted: 0x9abdcf,
        accent: 0x7edbff,
        border: 0x8ddfff38,
    },
    Theme {
        name: "Void Glass",
        backdrop_alpha: 0x85,
        background: 0x171327,
        surface: 0x302a48dc,
        foreground: 0xf1ebff,
        muted: 0xb9acd2,
        accent: 0xc3acff,
        border: 0xc3acff38,
    },
    Theme {
        name: "Grineer Glass",
        backdrop_alpha: 0x85,
        background: 0x1b201b,
        surface: 0x32382bdd,
        foreground: 0xf0efdc,
        muted: 0xb4bba3,
        accent: 0xf1ac68,
        border: 0xf1ac6838,
    },
];

pub fn panel(theme: Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_3()
        .p_5()
        .rounded(px(20.0))
        .bg(rgba(theme.surface))
        .border_1()
        .border_color(rgba(theme.border))
        .shadow_lg()
}

pub fn button(theme: Theme, active: bool) -> Div {
    div()
        .px_4()
        .py_2()
        .rounded(px(12.0))
        .cursor_pointer()
        .bg(if active {
            rgba((theme.accent << 8) | 0x28)
        } else {
            rgba(theme.surface)
        })
        .border_1()
        .border_color(rgba(theme.border))
        .text_color(rgb(if active {
            theme.accent
        } else {
            theme.foreground
        }))
        .hover(move |style| {
            style
                .bg(rgba((theme.accent << 8) | 0x38))
                .border_color(rgb(theme.accent))
        })
}
