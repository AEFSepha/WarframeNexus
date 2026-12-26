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

#[derive(Default)]
struct ItemNames {
    exact: HashMap<String, (String, String)>,
    unique_ru: HashMap<String, String>,
}

fn item_names() -> &'static RwLock<ItemNames> {
    static NAMES: OnceLock<RwLock<ItemNames>> = OnceLock::new();
    NAMES.get_or_init(RwLock::default)
}

fn names_from_catalog(names: Vec<(String, String, String)>) -> ItemNames {
    let mut exact = HashMap::with_capacity(names.len());
    let mut unique: HashMap<String, Option<String>> = HashMap::new();
    for (id, ru, en) in names {
        if !ru.is_empty() && !en.is_empty() {
            let upper = ru.to_uppercase();
            let variants = [(ru.clone(), en.clone()), (upper.clone(), en.to_uppercase())];
            for (name, value) in variants.into_iter().take(if upper == ru { 1 } else { 2 }) {
                unique
                    .entry(name)
                    .and_modify(|previous| {
                        if previous.as_deref() != Some(value.as_str()) {
                            *previous = None;
                        }
                    })
                    .or_insert(Some(value));
            }
        }
        exact.insert(id, (ru, en));
    }
    ItemNames {
        exact,
        unique_ru: unique
            .into_iter()
            .filter_map(|(name, value)| Some((name, value?)))
            .collect(),
    }
}

pub(crate) fn set_item_names(names: Vec<(String, String, String)>) {
    if let Ok(mut map) = item_names().write() {
        *map = names_from_catalog(names);
        NAMES_EPOCH.fetch_add(1, Ordering::Relaxed);
    }
}
fn item_name(value: &str) -> Option<String> {
    item_names().read().ok()?.unique_ru.get(value).cloned()
}

fn exact_label(names: &ItemNames, id: &str, fallback: &str, english: bool) -> String {
    let Some((ru, en)) = names.exact.get(id) else {
        return fallback.to_owned();
    };
    if !english && !ru.is_empty() {
        ru.clone()
    } else if !en.is_empty() {
        en.clone()
    } else if !ru.is_empty() {
        ru.clone()
    } else {
        fallback.to_owned()
    }
}

/// Resolve a displayed item by its exact active catalogue ID. No textual or fuzzy
/// guess if the ID is unknown (e.g. an archived/imported item not in the catalogue).
pub(crate) fn item_label(id: &str, fallback: &str) -> String {
    item_names().read().ok().map_or_else(
        || fallback.to_owned(),
        |names| exact_label(&names, id, fallback, is_english()),
    )
}

/// Exact catalogue names, independent of the current UI language.
pub(crate) fn item_labels(id: &str) -> Option<(String, String)> {
    item_names().read().ok()?.exact.get(id).cloned()
}

fn formatted_datetime(value: time::OffsetDateTime, english: bool) -> String {
    let offset = value.offset().whole_seconds();
    let offset_magnitude = offset.unsigned_abs();
    let zone = if offset == 0 {
        "UTC".to_owned()
    } else {
        format!(
            "UTC{}{:02}:{:02}",
            if offset < 0 { '-' } else { '+' },
            offset_magnitude / 3600,
            offset_magnitude / 60 % 60
        )
    };
    let year = value.year();
    let month = u8::from(value.month());
    let day = value.day();
    let hour = value.hour();
    let minute = value.minute();
    if english {
        format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02} ({zone})")
    } else {
        format!("{day:02}.{month:02}.{year:04} {hour:02}:{minute:02} ({zone})")
    }
}

/// Local calendar date/time, including a numeric timezone. UTC is used explicitly
/// when the operating system cannot provide a local offset for this instant.
pub(crate) fn local_datetime(epoch_secs: i64) -> String {
    let Ok(utc) = time::OffsetDateTime::from_unix_timestamp(epoch_secs) else {
        return "—".into();
    };
    let local = time::UtcOffset::local_offset_at(utc)
        .ok()
        .and_then(|offset| utc.checked_to_offset(offset))
        .unwrap_or(utc);
    formatted_datetime(local, is_english())
}

fn formatted_duration(seconds: u64, english: bool) -> String {
    let labels = if english {
        ["d", "h", "min", "s"]
    } else {
        ["дн.", "ч", "мин", "с"]
    };
    let mut parts = Vec::with_capacity(4);
    for (value, label) in [
        seconds / 86400,
        seconds / 3600 % 24,
        seconds / 60 % 60,
        seconds % 60,
    ]
    .into_iter()
    .zip(labels)
    {
        if value > 0 {
            parts.push(format!("{value} {label}"));
        }
    }
    if parts.is_empty() {
        format!("0 {}", labels[3])
    } else {
        parts.join(" ")
    }
}

pub(crate) fn duration_seconds(seconds: u64) -> String {
    formatted_duration(seconds, is_english())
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
    fn exact_catalog_labels_distinguish_duplicates_and_preserve_unknown() {
        let names = names_from_catalog(vec![
            ("a".into(), "Общее имя".into(), "First".into()),
            ("b".into(), "Общее имя".into(), "Second".into()),
            ("c".into(), "".into(), "Untranslated".into()),
        ]);
        assert_eq!(exact_label(&names, "a", "fallback", true), "First");
        assert_eq!(exact_label(&names, "b", "fallback", true), "Second");
        assert_eq!(exact_label(&names, "b", "fallback", false), "Общее имя");
        assert_eq!(exact_label(&names, "c", "fallback", false), "Untranslated");
        assert_eq!(
            exact_label(&names, "unknown", "external text", false),
            "external text"
        );
        assert!(!names.unique_ru.contains_key("Общее имя"));
        assert!(!names.unique_ru.contains_key("ОБЩЕЕ ИМЯ"));
    }
    #[test]
    fn local_datetime_formats_the_actual_offset_and_unambiguous_fallback() {
        let utc = time::OffsetDateTime::UNIX_EPOCH;
        let local = utc.to_offset(time::UtcOffset::from_hms(-5, -30, 0).unwrap());
        assert_eq!(
            formatted_datetime(local, false),
            "31.12.1969 18:30 (UTC-05:30)"
        );
        assert_eq!(formatted_datetime(utc, true), "1970-01-01 00:00 (UTC)");
    }
    #[test]
    fn durations_use_days_without_losing_remaining_units() {
        assert_eq!(formatted_duration(259200, false), "3 дн.");
        assert_eq!(formatted_duration(90061, true), "1 d 1 h 1 min 1 s");
        assert_eq!(formatted_duration(0, false), "0 с");
    }
    #[test]
    fn audited_interface_labels_translate() {
        for (ru, en) in [
            ("Сетка", "Grid"),
            ("Список", "List"),
            ("Категории", "Categories"),
            ("Сравнить", "Compare"),
            ("Назад", "Back"),
            ("Подготавливаем разделы…", "Preparing sections…"),
            (
                "Подготавливаем разделы из полученных снимков и локальной базы",
                "Preparing sections from received snapshots and the local database",
            ),
            ("Новости", "News"),
            ("Фасс", "Fass"),
            ("Как получить Нова Прайм?", "How to get Nova Prime?"),
            ("Неполный расчёт эффектов", "Incomplete effect calculation"),
            ("Кузница: готово 3 →", "Foundry: 3 ready →"),
            (
                "Nexus · 10755 предметов · Ctrl+K",
                "Nexus · 10755 items · Ctrl+K",
            ),
            ("12 ордеров", "12 orders"),
            ("за 1 шт.", "per item"),
            ("есть гайд", "guide available"),
            ("Предложения Market", "Market offers"),
        ] {
            assert_eq!(translate(ru, 0), en, "{ru}");
        }
        assert_eq!(
            translate("Форм: 0 · голосов: 0 · просмотров: 23 · есть гайд", 0),
            "Forma: 0 · votes: 0 · views: 23 · guide available"
        );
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
