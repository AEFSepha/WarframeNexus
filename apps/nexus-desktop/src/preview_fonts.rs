//! Bundled interface typography. Fonts are bundled, never installed into Windows.
use crate::design_ui::accessible_button;
use gpui::{Context, Div, div, prelude::*, px};
use nexus_glass::THEMES;
use std::{
    borrow::Cow,
    sync::atomic::{AtomicBool, Ordering},
};

pub(crate) const FAMILIES: [&str; 3] = ["Exo 2", "IBM Plex Sans", "Manrope"];
pub(crate) const DEFAULT_FONT: usize = 1;
static READY: AtomicBool = AtomicBool::new(false);

pub(crate) fn load(cx: &gpui::App) {
    let fonts: Vec<Cow<'static, [u8]>> = vec![
        Cow::Borrowed(include_bytes!("../../../assets/fonts/exo2/Exo2[wght].ttf")),
        Cow::Borrowed(include_bytes!(
            "../../../assets/fonts/ibmplexsans/IBMPlexSans[wdth,wght].ttf"
        )),
        Cow::Borrowed(include_bytes!(
            "../../../assets/fonts/manrope/Manrope[wght].ttf"
        )),
    ];
    match cx.text_system().add_fonts(fonts) {
        Ok(()) => READY.store(true, Ordering::Relaxed),
        Err(error) => crate::diagnostics::note(&format!("Interface fonts unavailable: {error:#}")),
    }
}

impl crate::Nexus {
    pub(crate) fn interface_font_picker(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        div().flex().items_center().gap_1().flex_wrap().children(
            crate::preview_fonts::FAMILIES
                .into_iter()
                .enumerate()
                .map(|(index, family)| {
                    accessible_button(
                        t,
                        self.preview_font == index,
                        ("preview-font", index),
                        family,
                    )
                    .h(px(36.))
                    .px_2()
                    .text_sm()
                    .font_family(family)
                    .child(family)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.preview_font = index;
                        this.save_preferences();
                        cx.notify();
                    }))
                }),
        )
    }

    pub(crate) fn preview_font_family(&self) -> &'static str {
        if READY.load(Ordering::Relaxed) {
            FAMILIES[self.preview_font.min(FAMILIES.len() - 1)]
        } else {
            "Segoe UI"
        }
    }
}
