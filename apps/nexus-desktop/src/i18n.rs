//! Presentation-only localization. Source data, identifiers and saved user text stay intact.
use gpui::{AnyElement, IntoElement, SharedString};
use serde::{Deserialize, Serialize};
use std::{
    any::Any,
    cell::RefCell,
    collections::HashMap,
    sync::{
        OnceLock, RwLock,
        atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering},
    },
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Language {
    Russian,
    English,
    #[default]
    #[serde(other)]
    System,
}

static ENGLISH: AtomicBool = AtomicBool::new(false);
static SELECTION: AtomicU8 = AtomicU8::new(0);
static NAMES_EPOCH: AtomicU64 = AtomicU64::new(0);

pub(crate) fn selection() -> Language {
    match SELECTION.load(Ordering::Relaxed) {
        1 => Language::Russian,
        2 => Language::English,
        _ => Language::System,
    }
}

pub(crate) fn is_english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

pub(crate) fn select(language: Language) {
    SELECTION.store(
        match language {
            Language::System => 0,
            Language::Russian => 1,
            Language::English => 2,
        },
        Ordering::Relaxed,
    );
    ENGLISH.store(
        match language {
            Language::System => system_is_english(),
            Language::Russian => false,
            Language::English => true,
        },
        Ordering::Relaxed,
    );
}

#[cfg(any(not(windows), test))]
fn language_tag_is_english(tag: &str) -> bool {
    !tag.split(['-', '_', '.'])
        .next()
        .is_some_and(|s| s.eq_ignore_ascii_case("ru"))
}

fn system_is_english() -> bool {
    #[cfg(windows)]
    {
        // Windows display language, rather than the region or keyboard layout.
        let id = unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() };
        id & 0x03ff != 0x0019
    }
    #[cfg(not(windows))]
    {
        ["LC_ALL", "LC_MESSAGES", "LANG"]
            .into_iter()
            .find_map(|key| std::env::var(key).ok().filter(|v| !v.is_empty()))
            .is_none_or(|tag| language_tag_is_english(&tag))
    }
}

pub(crate) fn choose<'a>(ru: &'a str, en: &'a str) -> &'a str {
    if is_english() { en } else { ru }
}

struct Template {
    parts: Vec<String>,
    english: Vec<String>,
    literal_length: usize,
    localize: Vec<bool>,
    opaque: bool,
}

fn item_names() -> &'static RwLock<HashMap<String, String>> {
    static NAMES: OnceLock<RwLock<HashMap<String, String>>> = OnceLock::new();
    NAMES.get_or_init(RwLock::default)
}
pub(crate) fn set_item_names(names: Vec<(String, String)>) {
    if let Ok(mut map) = item_names().write() {
        map.clear();
        for (ru, en) in names {
            map.insert(ru.to_uppercase(), en.to_uppercase());
            map.insert(ru, en);
        }
        NAMES_EPOCH.fetch_add(1, Ordering::Relaxed);
    }
}
fn item_name(value: &str) -> Option<String> {
    item_names().read().ok()?.get(value).cloned()
}

/// Static application labels inside formatted sentences can be translated before formatting.
pub(crate) fn label(value: &str) -> &str {
    if is_english() {
        catalog()
            .exact
            .get(value)
            .map(String::as_str)
            .unwrap_or(value)
    } else {
        value
    }
}

// Strings are authored in Russian. Templates retain already formatted values, so numbers,
// external names, file paths and user notes are never parsed and reformatted as numbers.
fn parts(template: &str) -> Vec<String> {
    let mut result = Vec::new();
    let mut current = String::new();
    let mut chars = template.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '{' && chars.peek() == Some(&'{') {
            chars.next();
            current.push('{');
        } else if c == '}' && chars.peek() == Some(&'}') {
            chars.next();
            current.push('}');
        } else if c == '{' {
            result.push(std::mem::take(&mut current));
            for c in chars.by_ref() {
                if c == '}' {
                    break;
                }
            }
        } else {
            current.push(c);
        }
    }
    result.push(current);
    result
}

struct Catalog {
    exact: HashMap<String, String>,
    templates: Vec<Template>,
}
fn catalog() -> &'static Catalog {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        let exact: HashMap<String, String> =
            serde_json::from_str(include_str!("../locales/en.json"))
                .expect("bundled English catalog must be valid JSON");
        let mut templates: Vec<_> = exact
            .iter()
            .filter_map(|(ru, en)| {
                let mut source = parts(ru);
                let mut english = parts(en);
                let opaque = ru.starts_with("Заметка:") || ru.starts_with("Прежняя заметка:");
                let mut localize: Vec<_> = ru
                    .split('{')
                    .skip(1)
                    .map(|p| {
                        let name = p.split(['}', ':']).next().unwrap_or("");
                        !opaque
                            && matches!(
                                name,
                                "" | "warning" | "label" | "e" | "error" | "line" | "state"
                            )
                    })
                    .collect();
                // Consecutive fields have no reliable split in formatted text. Preserve
                // their combined value as one capture when both languages keep adjacency.
                if source.len() == english.len() {
                    let mut i = 1;
                    while i + 1 < source.len() {
                        if source[i].is_empty() && english[i].is_empty() {
                            source.remove(i);
                            english.remove(i);
                            if i < localize.len() {
                                localize.remove(i);
                            }
                        } else {
                            i += 1;
                        }
                    }
                }
                (source.len() > 1 && source.len() == english.len()).then(|| Template {
                    literal_length: source.iter().map(String::len).sum(),
                    parts: source,
                    english,
                    localize,
                    opaque,
                })
            })
            .collect();
        templates.sort_by_key(|t| std::cmp::Reverse(t.literal_length));
        Catalog { exact, templates }
    })
}

fn captures<'a>(value: &'a str, parts: &[String]) -> Option<Vec<&'a str>> {
    let mut rest = value.strip_prefix(&parts[0])?;
    let mut values = Vec::with_capacity(parts.len() - 1);
    for (index, part) in parts.iter().enumerate().skip(1) {
        if index == parts.len() - 1 {
            values.push(rest.strip_suffix(part)?);
            return Some(values);
        }
        if part.is_empty() {
            // Adjacent formatted fields are ambiguous. Treat them as one capture instead
            // of guessing where a price/name ends; such templates are not selected below.
            return None;
        }
        let end = rest.find(part)?;
        values.push(&rest[..end]);
        rest = &rest[end + part.len()..];
    }
    None
}

pub(crate) fn text(value: &str) -> String {
    if !is_english() {
        return value.to_owned();
    }
    thread_local! {
        static CACHE: RefCell<(u64, HashMap<String, String>)> = RefCell::new((0, HashMap::new()));
    }
    CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        let epoch = NAMES_EPOCH.load(Ordering::Relaxed);
        if cache.0 != epoch || cache.1.len() >= 4096 {
            cache.0 = epoch;
            cache.1.clear();
        }
        if let Some(result) = cache.1.get(value) {
            return result.clone();
        }
        let result = translate(value, 0);
        cache.1.insert(value.to_owned(), result.clone());
        result
    })
}
fn translate(value: &str, depth: usize) -> String {
    if depth > 4
        || !value
            .chars()
            .any(|c| ('\u{0400}'..='\u{04ff}').contains(&c))
    {
        return value.to_owned();
    }
    let catalog = catalog();
    if let Some(en) = catalog.exact.get(value) {
        return en.clone();
    }
    if let Some(name) = item_name(value) {
        return name;
    }
    for template in &catalog.templates {
        if let Some(values) = captures(value, &template.parts) {
            let mut result = template.english[0].clone();
            for (index, value) in values.iter().enumerate() {
                if template.opaque {
                    result.push_str(value);
                } else if template.localize.get(index).copied().unwrap_or(false) {
                    result.push_str(&translate(value, depth + 1));
                } else {
                    // Names may come from the bilingual game catalog, but personal notes,
                    // paths and author text must not be interpreted as application labels.
                    result.push_str(&item_name(value).unwrap_or_else(|| (*value).to_owned()));
                }
                result.push_str(&template.english[index + 1]);
            }
            return result;
        }
    }
    if value.contains(" · ") {
        return value
            .split(" · ")
            .map(|part| translate(part, depth + 1))
            .collect::<Vec<_>>()
            .join(" · ");
    }
    value.to_owned()
}

/// Localize textual GPUI children at the presentation boundary. Non-text elements pass
/// through without an extra layout node. Input contents never go through this function.
pub(crate) fn child<T: IntoElement + Any>(element: T) -> AnyElement {
    if is_english() {
        let value = &element as &dyn Any;
        let string = value
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| value.downcast_ref::<SharedString>().map(|s| s.as_ref()))
            .or_else(|| value.downcast_ref::<&'static str>().copied());
        if let Some(string) = string {
            return text(string).into_any_element();
        }
    }
    element.into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn system_language_mapping() {
        assert!(!language_tag_is_english("ru-RU"));
        assert!(!language_tag_is_english("RU_ru.UTF-8"));
        for tag in ["en-US", "de-DE", "", "C"] {
            assert!(language_tag_is_english(tag));
        }
    }
    #[test]
    fn catalog_templates_preserve_values_and_field_counts() {
        for (ru, en) in &catalog().exact {
            assert_eq!(parts(ru).len(), parts(en).len(), "{ru}");
        }
        assert_eq!(translate("Страница 2 / 8", 0), "Page 2 / 8");
        assert_eq!(translate("Награда: Мой текст", 0), "Reward: Мой текст");
        assert_eq!(
            translate("Авторский текст без перевода", 0),
            "Авторский текст без перевода"
        );
        assert_eq!(translate("Настройки", 0), "Settings");
        assert_eq!(translate("Заметка: Настройки", 0), "Note: Настройки");
        assert_eq!(
            translate("Не учтено: Неизвестный мод", 0),
            "Not included: Unknown mod"
        );
        assert_eq!(translate("Количество: 1 → 5", 0), "Quantity: 1 → 5");
    }
}
