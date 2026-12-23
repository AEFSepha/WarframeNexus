//! Scalable, original polarity glyphs based on the Warframe upgrade UI.
//! Visual references: official Warframe upgrade screenshots (Update 35.5),
//! https://forums.warframe.com/topic/1388638-pc-update-355-dante-unbound/,
//! and the named icons at https://wikiwiki.jp/warframe/icon.
//! Warframe and its game iconography belong to Digital Extremes.
//! The identifiers below are presentation aliases only, never capacity rules.
use gpui::{Div, div, prelude::*, px, rgb, svg};

macro_rules! glyph {
    ($path:literal) => {
        concat!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\"><path fill=\"white\" fill-rule=\"evenodd\" d=\"", $path, "\"/></svg>").as_bytes()
    };
}

const MADURAI: &[u8] = glyph!(
    "M5 22 5.5 7C4.5 5.9 3.2 5 2 4.7L10 1.8 10.1 11.6 18 4.7C20.8 4 22.2 6.8 22.5 7.5 14.2 10.3 8.9 15.5 5 22Z"
);
const VAZARIN: &[u8] = glyph!(
    "M2 3.5 18 3 19.2 1.8C25 12 20 20 18 22 16.8 14.5 11 8.6 2 3.5ZM12.3 8.8 17.8 14.7C19.2 12.6 19.4 10.7 19 8.2Z"
);
const NARAMON: &[u8] = glyph!("M1 9.5 19 9 19.5 5.8 23 14.5 5.5 14.7 4.8 18Z");
const ZENURIK: &[u8] = glyph!(
    "M1 4C10 2.8 15 5.8 16.8 7.8 10 6.7 6.5 7.1 5 10 2.8 8 1.5 6.2 1 4ZM6.5 13C14.3 11 20.5 14.3 23 17.7 16 15.6 12 16 10.5 19.3 8.5 17.4 7 15.2 6.5 13Z"
);
const UNAIRU: &[u8] = glyph!(
    "M22 12.5C17 8.8 8.6 10.2 13.5 6.9L17 4.5 17.5 2C8.6 3.1 3.5 7.4 3.5 14.2 3.5 18.4 5.3 21.3 7 21.5 8.2 20.7 5.1 15.2 8.7 13.2 12.7 11 17.5 12 22 12.5Z"
);
const PENJAGA: &[u8] =
    glyph!("M7 1.5 7.2 18.8 10.5 18.8 3 22.5 2.8 5.5 1 5.1ZM13.5 9.6 19.5 6.8 19.8 13.2 13.2 16Z");
const UMBRA: &[u8] = glyph!(
    "M3 1.5C1 7 2 12.5 5.5 15.4 7.6 17.1 10.2 17.6 12 22.5 13.8 17.6 16.4 17.1 18.5 15.4 22 12.5 23 7 21 1.5 19 7.4 18.5 12.3 15.4 12.1L13.5 8 12 6.7 10.5 8 8.6 12.1C5.5 12.3 5 7.4 3 1.5Z"
);
const UNIVERSAL: &[u8] = glyph!(
    "M13.5 1C6 1 2 6.6 2 12.4 2 16.5 4.1 19.3 7 20.2 4.7 15 5.9 5.4 13.5 1ZM17 3.8C19.3 9 18.1 18.6 10.5 23 18 23 22 17.4 22 11.6 22 7.5 19.9 4.7 17 3.8Z"
);
const KONEKSI: &[u8] = glyph!(
    "M5.2 1 8 4 17 4 18.8 1C22 6.4 22 16.7 18.8 23L16 20 7 20 5.2 23C2 17 2 7 5.2 1ZM8.1 8C6.5 10.5 6.7 14 8.1 16L15.6 16.7C17.3 14.5 17.7 11.8 16.6 8.1Z"
);

fn symbol(p: Option<&str>) -> Option<&'static [u8]> {
    Some(match p? {
        "madurai" => MADURAI,
        "vazarin" => VAZARIN,
        "naramon" => NARAMON,
        "zenurik" => ZENURIK,
        "unairu" => UNAIRU,
        "penjaga" => PENJAGA,
        "umbra" => UMBRA,
        "any" | "aura" | "universal" => UNIVERSAL,
        "koneksi" => KONEKSI,
        _ => return None,
    })
}

fn name_for(p: Option<&str>, english: bool) -> &'static str {
    let (ru, en) = match p {
        Some("madurai") => ("Мадурай", "Madurai"),
        Some("vazarin") => ("Вазарин", "Vazarin"),
        Some("naramon") => ("Нарамон", "Naramon"),
        Some("zenurik") => ("Зенурик", "Zenurik"),
        Some("unairu") => ("Унайру", "Unairu"),
        Some("penjaga") => ("Пенджага", "Penjaga"),
        Some("umbra") => ("Умбра", "Umbra"),
        Some("any" | "aura" | "universal") => ("Универсальная", "Universal"),
        Some("koneksi") => ("Конекси", "Koneksi"),
        Some("") => ("Без полярности", "No polarity"),
        _ => ("Неизвестная", "Unknown"),
    };
    if english { en } else { ru }
}

pub(crate) fn name(p: Option<&str>) -> &'static str {
    name_for(p, crate::i18n::is_english())
}

/// Empty polarity is visually blank, as in the game. Unknown source values
/// receive an explicit question mark instead of being mistaken for no polarity.
pub(crate) fn icon(p: Option<&str>, color: u32, size: f32) -> Div {
    let element = div()
        .size(px(size))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .text_color(rgb(color));
    if let Some(data) = symbol(p) {
        element.child(svg().data(data).size_full().text_color(rgb(color)))
    } else if p == Some("") {
        element
    } else {
        element.text_size(px(size * 0.8)).child("?")
    }
}

pub(crate) fn labeled(p: Option<&str>, color: u32, size: f32) -> Div {
    div()
        .flex()
        .items_center()
        .gap_1()
        .child(icon(p, color, size))
        .child(name(p))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn editor_polarities_have_distinct_glyphs_and_localized_names() {
        let mut glyphs = std::collections::BTreeSet::new();
        for p in nexus_domain::editor::POLARITIES
            .iter()
            .copied()
            .filter(|p| !p.is_empty())
        {
            let bytes = symbol(Some(p)).expect("every supported polarity has an icon");
            assert!(glyphs.insert(bytes));
            assert_ne!(name_for(Some(p), false), name_for(None, false));
            assert_ne!(name_for(Some(p), true), name_for(None, true));
        }
        assert_eq!(glyphs.len(), 8);
        assert!(symbol(Some("")).is_none());
        assert_ne!(name_for(Some(""), false), name_for(None, false));
        assert!(symbol(Some("future")).is_none());
    }
    #[test]
    fn catalog_universal_and_aura_alias_the_editor_universal_glyph() {
        for p in ["aura", "universal"] {
            assert_eq!(symbol(Some(p)), symbol(Some("any")));
            assert_eq!(name_for(Some(p), true), "Universal");
        }
    }
}
