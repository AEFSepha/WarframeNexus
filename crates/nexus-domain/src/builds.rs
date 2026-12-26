//! Public community build metadata. Publication and modification are distinct.
pub mod incarnon;
use crate::catalog::{CatalogItem, aliases, normalize};
use serde::{Deserialize, Serialize};
use serde_json::Value;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sort {
    #[default]
    Newest,
    Updated,
    Popular,
    FormaLow,
    FormaHigh,
    Viewed,
    Name,
}
impl Sort {
    pub const ALL: [Self; 7] = [
        Self::Newest,
        Self::Updated,
        Self::Popular,
        Self::FormaLow,
        Self::FormaHigh,
        Self::Viewed,
        Self::Name,
    ];
    pub fn key(self) -> &'static str {
        match self {
            Self::Newest => "newest",
            Self::Updated => "updated",
            Self::Popular => "top",
            Self::FormaLow => "forma-asc",
            Self::FormaHigh => "forma-desc",
            Self::Viewed => "viewed",
            Self::Name => "name-asc",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Newest => "Дата публикации: новые → старые",
            Self::Updated => "Недавно обновлённые",
            Self::Popular => "Больше голосов",
            Self::FormaLow => "Меньше Форм",
            Self::FormaHigh => "Больше Форм",
            Self::Viewed => "Больше просмотров",
            Self::Name => "Название: A → Z",
        }
    }
}
pub const CATEGORIES: [(&str, &str); 11] = [
    ("", "Все"),
    ("warframes", "Варфреймы"),
    ("primary", "Основное"),
    ("secondary", "Вторичное"),
    ("melee", "Ближний бой"),
    ("companions", "Компаньоны"),
    ("companion-weapons", "Оружие компаньонов"),
    ("exalted-weapons", "Возвышенное оружие"),
    ("archwing", "Арчвинг"),
    ("necramechs", "Некрамехи"),
    ("railjack", "Рэйлджек"),
];
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Query {
    #[serde(default)]
    pub search: String,
    pub sort: Sort,
    pub category: String,
    pub item: Option<String>,
    pub guide: bool,
    pub page: usize,
}
impl Default for Query {
    fn default() -> Self {
        Self {
            search: String::new(),
            sort: Sort::Newest,
            category: String::new(),
            item: None,
            guide: false,
            page: 1,
        }
    }
}
impl Query {
    pub fn validate(&self) -> bool {
        self.search.chars().count() <= 200
            && (1..=500).contains(&self.page)
            && CATEGORIES.iter().any(|(key, _)| *key == self.category)
            && self
                .item
                .as_ref()
                .is_none_or(|id| id.starts_with("/Lotus/") && id.len() <= 1024)
    }
}
/// Only map a complete, unambiguous Russian equipment name from the local
/// catalogue. The free-text search remains a free-text query: do not infer a
/// specific item filter or rewrite arbitrary user-authored title/guide text.
pub fn needs_localized_search(search: &str) -> bool {
    search.chars().any(|c| matches!(c, '\u{0400}'..='\u{052f}'))
}
pub fn localized_equipment_search<'a>(search: &str, items: &'a [CatalogItem]) -> Option<&'a str> {
    if !needs_localized_search(search) {
        return None;
    }
    let normalized = normalize(search);
    let alias = aliases(search);
    let names = items
        .iter()
        .filter(|item| crate::editor::category(item) != "unsupported")
        .filter(|item| {
            item.id.starts_with("/Lotus/") && !item.name.is_empty() && !item.name_ru.is_empty()
        })
        .filter(|item| {
            let ru = normalize(&item.name_ru);
            let ru_alias = aliases(&item.name_ru);
            normalized == ru || alias == ru_alias
        })
        .map(|item| item.name.as_str())
        .collect::<std::collections::BTreeSet<_>>();
    if names.len() == 1 {
        names.into_iter().next()
    } else {
        None
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Summary {
    pub id: String,
    pub slug: String,
    pub title: String,
    pub item_id: String,
    pub item_name: String,
    pub category: String,
    pub author: String,
    pub organization: Option<String>,
    pub created: String,
    pub updated: String,
    pub created_ms: i64,
    pub updated_ms: i64,
    pub likes: u64,
    #[serde(default)]
    views: Option<u64>,
    // v1 cached rows converted missing viewCount to zero. A legacy zero cannot
    // be trusted; new rows retain whether the upstream field was present.
    #[serde(default)]
    views_reported: bool,
    pub forma: u64,
    pub guide: bool,
    pub shards: bool,
}
impl Summary {
    pub fn view_count(&self) -> Option<u64> {
        self.views.filter(|&n| n > 0 || self.views_reported)
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Page {
    pub builds: Vec<Summary>,
    pub total: usize,
    pub page: usize,
    pub limit: usize,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Detail {
    pub summary: Summary,
    pub config: Value,
}
/// Slot order belongs to the loadout, never to alphabetical mod names.
pub fn mod_rows(category: &str, config: &Value) -> Vec<Vec<String>> {
    let slots = config["slots"].as_object();
    let base = match category {
        "companions" => 10,
        "necramechs" => 12,
        "railjack" => 14,
        "operators" => 5,
        _ => 8,
    };
    let observed = slots
        .into_iter()
        .flat_map(|s| s.keys())
        .filter_map(|s| s.strip_prefix("normal-")?.parse::<usize>().ok())
        .filter(|i| *i < 40)
        .max()
        .map_or(0, |i| i + 1);
    let count = base.max(observed);
    let mut special = Vec::new();
    let aura_count = slots
        .into_iter()
        .flat_map(|s| s.keys())
        .filter_map(|s| s.strip_prefix("aura-")?.parse::<usize>().ok())
        .filter(|i| *i < 4)
        .max()
        .map_or(
            usize::from(matches!(category, "warframes" | "railjack")),
            |i| i + 1,
        );
    for i in 0..aura_count {
        special.push(format!("aura-{i}"));
    }
    if category == "melee" || slots.is_some_and(|s| s.contains_key("stance")) {
        special.push("stance".into());
    }
    if matches!(category, "warframes" | "primary" | "secondary" | "melee")
        || slots.is_some_and(|s| s.contains_key("exilus"))
    {
        special.push("exilus".into());
    }
    let mut rows = Vec::new();
    if !special.is_empty() {
        rows.push(special);
    }
    let columns = if matches!(category, "companions" | "operators") {
        5
    } else {
        4
    };
    let normal = (0..count)
        .map(|i| format!("normal-{i}"))
        .collect::<Vec<_>>();
    if category == "railjack" {
        rows.extend(normal[..8].chunks(4).map(|r| r.to_vec()));
        rows.push(normal[8..11].to_vec());
        rows.push(normal[11..14].to_vec());
        rows.extend(normal[14..].chunks(4).map(|r| r.to_vec()));
    } else {
        rows.extend(normal.chunks(columns).map(|r| r.to_vec()));
    }
    // Unknown future slot IDs stay visible instead of disappearing.
    let extras = slots
        .into_iter()
        .flat_map(|s| s.keys())
        .filter(|key| !rows.iter().flatten().any(|id| id == *key))
        .cloned()
        .collect::<Vec<_>>();
    rows.extend(extras.chunks(columns).map(|r| r.to_vec()));
    rows
}
pub fn artwork_ids(detail: &Detail) -> Vec<String> {
    let mut ids = std::collections::BTreeSet::new();
    for config in std::iter::once(&detail.config)
        .chain(detail.config["variants"].as_array().into_iter().flatten())
    {
        for placed in config["slots"]
            .as_object()
            .into_iter()
            .flat_map(|s| s.values())
        {
            if let Some(id) = placed["mod"]["uniqueName"]
                .as_str()
                .filter(|s| s.starts_with("/Lotus/") && s.len() <= 1024)
            {
                ids.insert(id.to_owned());
            }
        }
        for placed in config["arcanes"].as_array().into_iter().flatten() {
            if let Some(id) = placed["arcane"]["uniqueName"]
                .as_str()
                .filter(|s| s.starts_with("/Lotus/") && s.len() <= 1024)
            {
                ids.insert(id.to_owned());
            }
        }
    }
    ids.into_iter().take(96).collect()
}
pub fn valid_slug(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
}
pub fn url(slug: &str) -> Option<String> {
    valid_slug(slug).then(|| format!("https://www.arsenyx.com/builds/{slug}"))
}
fn text(v: &Value, key: &str, max: usize) -> Result<String, &'static str> {
    v[key]
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= max)
        .map(str::to_owned)
        .ok_or("Неверные поля билда")
}
fn date(s: &str) -> Result<i64, &'static str> {
    time::OffsetDateTime::parse(s, &time::format_description::well_known::Rfc3339)
        .map(|d| (d.unix_timestamp_nanos() / 1_000_000) as i64)
        .map_err(|_| "Нет корректной даты публикации/изменения билда")
}
pub fn summary(v: &Value) -> Result<Summary, &'static str> {
    if v["visibility"] != "PUBLIC" {
        return Err("Билд не является публичным");
    }
    let slug = text(v, "slug", 128)?;
    if !valid_slug(&slug) {
        return Err("Неверный адрес билда");
    }
    let created = text(v, "createdAt", 64)?;
    let updated = text(v, "updatedAt", 64)?;
    let author = if v["hideAuthor"].as_bool() == Some(true) {
        "Автор скрыт".into()
    } else {
        ["displayUsername", "username", "name"]
            .iter()
            .find_map(|k| {
                v["user"][*k]
                    .as_str()
                    .filter(|s| !s.is_empty() && s.len() <= 512)
            })
            .unwrap_or("Автор не указан")
            .into()
    };
    Ok(Summary {
        id: text(v, "id", 256)?,
        slug,
        title: text(v, "name", 4096)?,
        item_id: text(&v["item"], "uniqueName", 1024)?,
        item_name: text(&v["item"], "name", 4096)?,
        category: text(&v["item"], "category", 128)?,
        author,
        organization: v["organization"]["name"]
            .as_str()
            .map(|s| s.chars().take(512).collect()),
        created_ms: date(&created)?,
        updated_ms: date(&updated)?,
        created,
        updated,
        likes: v["likeCount"].as_u64().ok_or("Нет числа голосов")?,
        views: v["viewCount"].as_u64(),
        views_reported: v["viewCount"].as_u64().is_some(),
        forma: v["formaCount"].as_u64().ok_or("Нет числа Форм")?,
        guide: v["hasGuide"].as_bool().unwrap_or(false),
        shards: v["hasShards"].as_bool().unwrap_or(false),
    })
}
pub fn order(items: &mut [Summary], sort: Sort) {
    items.sort_by(|a, b| {
        let main = match sort {
            Sort::Newest => b.created_ms.cmp(&a.created_ms),
            Sort::Updated => b.updated_ms.cmp(&a.updated_ms),
            Sort::Popular => b.likes.cmp(&a.likes),
            Sort::FormaLow => a.forma.cmp(&b.forma),
            Sort::FormaHigh => b.forma.cmp(&a.forma),
            Sort::Viewed => b.view_count().cmp(&a.view_count()),
            Sort::Name => a.title.cmp(&b.title),
        };
        main.then(b.created_ms.cmp(&a.created_ms))
            .then(a.id.cmp(&b.id))
    });
}
pub fn parse_page(bytes: &[u8], query: &Query) -> Result<Page, String> {
    let v: Value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    let array = v["builds"]
        .as_array()
        .ok_or("Нет списка публичных билдов")?;
    let page = v["page"].as_u64().ok_or("Нет номера страницы")? as usize;
    let total = v["total"].as_u64().ok_or("Нет количества билдов")? as usize;
    let limit = v["limit"].as_u64().ok_or("Нет размера страницы")? as usize;
    if !query.validate()
        || page != query.page
        || limit != 24
        || array.len() > limit
        || array.len() > total
    {
        return Err("Неверная страница билдов".into());
    }
    let mut builds = array
        .iter()
        .map(summary)
        .collect::<Result<Vec<_>, _>>()
        .map_err(str::to_owned)?;
    let mut ids = std::collections::BTreeSet::new();
    if builds.iter().any(|b| {
        !ids.insert(&b.id)
            || query.item.as_ref().is_some_and(|id| *id != b.item_id)
            || (!query.category.is_empty() && query.category != b.category)
            || (query.guide && !b.guide)
    }) {
        return Err("Источник вернул билды вне выбранного фильтра".into());
    }
    order(&mut builds, query.sort);
    Ok(Page {
        builds,
        total,
        page,
        limit,
    })
}
/// Input must contain the complete matched set, independent of source relevance.
pub fn search_page(mut items: Vec<Summary>, query: &Query) -> Result<Page, String> {
    if !query.validate() {
        return Err("Неверные фильтры билдов".into());
    }
    order(&mut items, query.sort);
    let total = items.len();
    let builds = items
        .into_iter()
        .skip((query.page - 1) * 24)
        .take(24)
        .collect();
    Ok(Page {
        builds,
        total,
        page: query.page,
        limit: 24,
    })
}
/// Keep structured configuration only; author guide prose is opened at its source.
pub fn parse_detail(bytes: &[u8], slug: &str) -> Result<Detail, String> {
    let v: Value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    let summary = summary(&v).map_err(str::to_owned)?;
    if summary.slug != slug || !v["buildData"].is_object() {
        return Err("Неверная конфигурация билда".into());
    }
    fn clean(v: &Value) -> Value {
        let mut map = serde_json::Map::new();
        for key in [
            "slots",
            "arcanes",
            "shards",
            "formShards",
            "formaPolarities",
            "helminth",
            "incarnonEnabled",
            "incarnonPerks",
            "deploymentContext",
            "operatorAmp",
            "focusSchool",
            "formIndex",
            "hasReactor",
            "attack",
            "equipmentRank",
            "zawComponents",
            "kitgunComponents",
            "lichBonusElement",
            "version",
            "variantMode",
            "label",
        ] {
            if let Some(value) = v.get(key) {
                map.insert(key.into(), value.clone());
            }
        }
        Value::Object(map)
    }
    let mut config = clean(&v["buildData"]);
    if let Some(variants) = v["buildData"]["variants"].as_array() {
        if variants.len() > 64 {
            return Err("Слишком много конфигураций".into());
        }
        config["variants"] = Value::Array(variants.iter().map(clean).collect());
    }
    Ok(Detail { summary, config })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn arsenal_rows_preserve_slot_order_and_category_shapes() {
        let frame = mod_rows("warframes", &serde_json::json!({"slots": {}}));
        assert_eq!(frame[0], ["aura-0", "exilus"]);
        assert_eq!(frame[1], ["normal-0", "normal-1", "normal-2", "normal-3"]);
        assert_eq!(frame[2], ["normal-4", "normal-5", "normal-6", "normal-7"]);
        assert_eq!(mod_rows("melee", &Value::Null)[0], ["stance", "exilus"]);
        let companions = mod_rows("companions", &Value::Null);
        assert_eq!(companions.iter().map(Vec::len).collect::<Vec<_>>(), [5, 5]);
        let mech = mod_rows("necramechs", &Value::Null);
        assert_eq!(mech.len(), 3);
        assert_eq!(mech[2][2], "normal-10");
        let railjack = mod_rows("railjack", &Value::Null);
        assert_eq!(railjack[3], ["normal-8", "normal-9", "normal-10"]);
        assert_eq!(railjack[4], ["normal-11", "normal-12", "normal-13"]);
        let future = mod_rows(
            "warframes",
            &serde_json::json!({"slots":{"aura-1":{},"future-slot":{}}}),
        );
        assert_eq!(future[0], ["aura-0", "aura-1", "exilus"]);
        assert!(future.iter().flatten().any(|id| id == "future-slot"));
    }
    #[test]
    fn artwork_uses_unique_catalog_ids_across_variants() {
        let d = Detail {
            summary: summary(&row("test", "2026-01-01T00:00:00Z", "2026-01-01T00:00:00Z")).unwrap(),
            config: serde_json::json!({"slots":{"normal-0":{"mod":{"uniqueName":"/Lotus/Mod"}}},"variants":[{"slots":{"normal-0":{"mod":{"uniqueName":"/Lotus/Mod"}},"normal-1":{"mod":{"uniqueName":"https://untrusted/image"}}},"arcanes":[{"arcane":{"uniqueName":"/Lotus/Arcane"}}]}]}),
        };
        assert_eq!(artwork_ids(&d), ["/Lotus/Arcane", "/Lotus/Mod"]);
    }
    #[test]
    fn text_results_are_sorted_globally_before_pagination() {
        let rows = (1..=25)
            .map(|day| {
                summary(&row(
                    &format!("build{day}"),
                    &format!("2026-01-{day:02}T00:00:00Z"),
                    "2026-02-01T00:00:00Z",
                ))
                .unwrap()
            })
            .collect::<Vec<_>>();
        let mut query = Query {
            search: "heat".into(),
            ..Default::default()
        };
        let first = search_page(rows.clone(), &query).unwrap();
        assert_eq!(first.total, 25);
        assert_eq!(first.builds.len(), 24);
        assert_eq!(first.builds[0].id, "build25");
        assert_eq!(first.builds[23].id, "build2");
        query.page = 2;
        assert_eq!(search_page(rows, &query).unwrap().builds[0].id, "build1");
    }
    fn row(id: &str, c: &str, u: &str) -> Value {
        serde_json::json!({"id":id,"slug":id,"name":id,"visibility":"PUBLIC","item":{"uniqueName":"/Lotus/Test","name":"Frame","category":"warframes"},"createdAt":c,"updatedAt":u,"likeCount":1,"formaCount":2,"user":{"name":"Author"}})
    }
    #[test]
    fn views_distinguish_missing_known_zero_and_legacy_cache() {
        let stamp = "2026-01-01T10:00:00Z";
        let mut source = row("one", stamp, stamp);
        assert_eq!(summary(&source).unwrap().view_count(), None);
        source["viewCount"] = 0.into();
        let explicit = summary(&source).unwrap();
        assert_eq!(explicit.view_count(), Some(0));
        let data = serde_json::to_value(&explicit).unwrap();
        let decoded: Summary = serde_json::from_value(data.clone()).unwrap();
        assert_eq!(decoded.view_count(), Some(0));
        // Pre-0.7.0 omitted viewCount was indistinguishable from zero in caches.
        let mut legacy = data;
        legacy.as_object_mut().unwrap().remove("views_reported");
        let unknown: Summary = serde_json::from_value(legacy.clone()).unwrap();
        assert_eq!(unknown.view_count(), None);
        legacy["views"] = 23.into();
        let known: Summary = serde_json::from_value(legacy).unwrap();
        assert_eq!(known.view_count(), Some(23));
        let mut ordered = vec![unknown, explicit, known];
        order(&mut ordered, Sort::Viewed);
        assert_eq!(
            ordered.iter().map(Summary::view_count).collect::<Vec<_>>(),
            [Some(23), Some(0), None]
        );
    }
    #[test]
    fn publication_is_not_modification_and_offsets_sort_correctly() {
        let old = row("old", "2026-01-01T10:00:00Z", "2026-12-17T10:00:00Z");
        let new = row("new", "2026-01-02T10:00:00+02:00", "2026-01-02T10:00:00Z");
        let mut rows = vec![summary(&old).unwrap(), summary(&new).unwrap()];
        order(&mut rows, Sort::Newest);
        assert_eq!(rows[0].id, "new");
        order(&mut rows, Sort::Updated);
        assert_eq!(rows[0].id, "old");
        assert_eq!(Query::default().sort, Sort::Newest);
    }
    #[test]
    fn malformed_dates_private_and_unsafe_links_are_rejected() {
        let mut r = row("ok", "2026-01-01T10:00:00Z", "2026-01-01T10:00:00Z");
        r["createdAt"] = "unknown".into();
        assert!(summary(&r).is_err());
        r["createdAt"] = "2026-01-01T10:00:00Z".into();
        r["visibility"] = "PRIVATE".into();
        assert!(summary(&r).is_err());
        assert!(url("../../account").is_none());
        let q = Query {
            page: 501,
            ..Default::default()
        };
        assert!(!q.validate());
    }
    #[test]
    fn page_filters_variants_and_guide_stripping() {
        let r = row("ok", "2026-01-01T10:00:00Z", "2026-01-01T10:00:00Z");
        let p = serde_json::json!({"builds":[r.clone()],"page":1,"limit":24,"total":1});
        assert_eq!(
            parse_page(&serde_json::to_vec(&p).unwrap(), &Query::default())
                .unwrap()
                .builds
                .len(),
            1
        );
        assert!(
            parse_page(
                &serde_json::to_vec(&p).unwrap(),
                &Query {
                    guide: true,
                    ..Default::default()
                }
            )
            .is_err()
        );
        let mut d = r;
        d["guide"] = serde_json::json!({"description":"Do not cache guide"});
        d["buildData"] = serde_json::json!({"slots":{},"variants":[{"label":"B","slots":{},"guideDescription":"Not cached"}]});
        let detail = parse_detail(&serde_json::to_vec(&d).unwrap(), "ok").unwrap();
        assert_eq!(detail.config["variants"][0]["label"], "B");
        assert!(
            detail.config["variants"][0]
                .get("guideDescription")
                .is_none()
        );
        assert!(
            !serde_json::to_string(&detail)
                .unwrap()
                .contains("Not cached")
        );
    }
}

#[cfg(test)]
mod localized_search_tests {
    use super::*;
    fn equipment(id: &str, name: &str, name_ru: &str, category: &str) -> CatalogItem {
        CatalogItem {
            id: id.into(),
            name: name.into(),
            name_ru: name_ru.into(),
            category: category.into(),
            description: String::new(),
            description_ru: String::new(),
            data: serde_json::json!({}),
        }
    }
    #[test]
    fn russian_equipment_text_search_preserves_exact_variants_and_rejects_non_names() {
        let items = [
            equipment(
                "/Lotus/Powersuits/AntiMatter/Anti",
                "Nova",
                "Нова",
                "Warframes",
            ),
            equipment(
                "/Lotus/Powersuits/AntiMatter/NovaPrime",
                "Nova Prime",
                "Нова Прайм",
                "Warframes",
            ),
            equipment(
                "/Lotus/Types/Items/Chassis",
                "Chassis",
                "Каркас",
                "Components",
            ),
        ];
        assert_eq!(localized_equipment_search("Нова", &items), Some("Nova"));
        assert_eq!(
            localized_equipment_search("НОВА прайм", &items),
            Some("Nova Prime")
        );
        assert_eq!(
            localized_equipment_search("Нова Prime", &items),
            Some("Nova Prime")
        );
        assert_eq!(localized_equipment_search("Nova", &items), None);
        assert_eq!(localized_equipment_search("Нова урон", &items), None);
        assert_eq!(localized_equipment_search("Новаа", &items), None);
        assert_eq!(localized_equipment_search("Каркас", &items), None);
        assert_eq!(localized_equipment_search("Нова", &[]), None);
        let ambiguous = [
            items[0].clone(),
            equipment("/Lotus/Weapons/Other", "Other", "Нова", "Primary"),
        ];
        assert_eq!(localized_equipment_search("Нова", &ambiguous), None);
    }
}
