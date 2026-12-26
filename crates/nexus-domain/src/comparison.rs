//! Catalog snapshots only: missing values remain missing, never inferred as zero.
use crate::catalog::CatalogItem;
use serde_json::Value;

pub const LIMIT: usize = 4;

#[derive(Default)]
pub struct Selection {
    items: Vec<CatalogItem>,
}
#[derive(Debug, PartialEq, Eq)]
pub enum AddError {
    Full,
    DifferentCategory,
}
impl Selection {
    pub fn items(&self) -> &[CatalogItem] {
        &self.items
    }
    pub fn contains(&self, id: &str) -> bool {
        self.items.iter().any(|i| i.id == id)
    }
    pub fn add(&mut self, item: CatalogItem) -> Result<(), AddError> {
        // A second snapshot of the same identity replaces the old one without changing order.
        if let Some(old) = self.items.iter_mut().find(|i| i.id == item.id) {
            *old = item;
            return Ok(());
        }
        if self.items.len() >= LIMIT {
            return Err(AddError::Full);
        }
        if self
            .items
            .first()
            .is_some_and(|first| group(&first.category) != group(&item.category))
        {
            return Err(AddError::DifferentCategory);
        }
        self.items.push(item);
        Ok(())
    }
    pub fn remove(&mut self, id: &str) {
        self.items.retain(|i| i.id != id);
    }
    pub fn clear(&mut self) {
        self.items.clear();
    }
    pub fn baseline(&mut self, id: &str) {
        if let Some(index) = self.items.iter().position(|i| i.id == id) {
            let item = self.items.remove(index);
            self.items.insert(0, item);
        }
    }
}
fn group(category: &str) -> &str {
    match category {
        "Primary" | "Secondary" | "Melee" | "Arch-Gun" | "Arch-Melee" | "SentinelWeapons" => {
            "Weapons"
        }
        other => other,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    Number(f64, &'static str),
    Text(String),
    Missing,
}
impl Cell {
    pub fn display(&self) -> String {
        match self {
            Self::Number(n, unit) => format!("{}{unit}", decimal(*n)),
            Self::Text(text) => text.clone(),
            Self::Missing => "—".into(),
        }
    }
    pub fn delta(&self, baseline: &Self) -> Option<String> {
        match (self, baseline) {
            (Self::Number(n, unit), Self::Number(base, base_unit)) if unit == base_unit => {
                let delta = n - base;
                if delta.abs() < 0.000_001 {
                    Some("без разницы".into())
                } else {
                    // Differences between percentage values are percentage points.
                    let suffix = if *unit == "%" { " п.п." } else { unit };
                    Some(format!(
                        "{}{value}{suffix}",
                        if delta > 0. { "+" } else { "−" },
                        value = decimal(delta.abs())
                    ))
                }
            }
            _ => None,
        }
    }
}
fn decimal(n: f64) -> String {
    if n != 0. && n.abs() < 0.005 {
        return format!("{n:.2e}");
    }
    let s = format!("{n:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}
pub struct Row {
    pub label: &'static str,
    pub cells: Vec<Cell>,
}
fn number(value: &Value, scale: f64, unit: &'static str) -> Cell {
    value
        .as_f64()
        .filter(|n| n.is_finite() && *n >= 0.)
        .and_then(|n| {
            let n = n * scale;
            n.is_finite().then_some(Cell::Number(n, unit))
        })
        .unwrap_or(Cell::Missing)
}
fn scalar(value: &Value) -> Cell {
    match value {
        Value::String(s) if !s.trim().is_empty() => Cell::Text(s.clone()),
        Value::Bool(v) => Cell::Text(if *v { "Да" } else { "Нет" }.into()),
        Value::Array(values) => {
            let parts: Vec<_> = values.iter().filter_map(Value::as_str).collect();
            if parts.is_empty() {
                Cell::Missing
            } else {
                Cell::Text(parts.join(", "))
            }
        }
        _ => Cell::Missing,
    }
}
/// Union of supported fields. Rows absent from every snapshot are omitted.
/// Top-level WFCD values are compared as supplied, without mixing attack modes.
pub fn rows(items: &[CatalogItem], differences_only: bool) -> Vec<Row> {
    let mut result = Vec::new();
    let mut push = |label, cells: Vec<Cell>| {
        if cells.iter().all(|c| *c == Cell::Missing) {
            return;
        }
        if differences_only && cells.windows(2).all(|pair| pair[0] == pair[1]) {
            return;
        }
        result.push(Row { label, cells });
    };
    for (key, label) in [
        ("type", "Тип"),
        ("productCategory", "Класс"),
        ("trigger", "Спуск"),
        ("noise", "Шум"),
        ("rarity", "Редкость"),
        ("polarity", "Полярность"),
        ("polarities", "Полярности"),
        ("aura", "Аура"),
        ("stancePolarity", "Стойка"),
        ("vaulted", "В хранилище"),
    ] {
        push(label, items.iter().map(|i| scalar(&i.data[key])).collect());
    }
    // No Market manifest is available for this comparison snapshot. Distinguish
    // official trade rules from the fallible catalogue flag, not a categorical
    // yes/no that could contradict the item card after its Market link loads.
    use crate::live::{TradeEvidence, trade_evidence};
    push(
        "Обмен",
        items
            .iter()
            .map(|item| match trade_evidence(item, None) {
                TradeEvidence::Official(_) => Cell::Text("Официально разрешён".into()),
                TradeEvidence::CatalogAllows => Cell::Text("Каталог: да".into()),
                TradeEvidence::CatalogDisallows => Cell::Text("Каталог: нет".into()),
                _ => Cell::Missing,
            })
            .collect(),
    );
    for (key, label, scale, unit) in [
        ("masteryReq", "Ранг мастерства", 1., ""),
        ("health", "Здоровье", 1., ""),
        ("shield", "Щиты", 1., ""),
        ("armor", "Броня", 1., ""),
        ("power", "Энергия", 1., ""),
        ("sprintSpeed", "Скорость бега", 1., ""),
        ("totalDamage", "Базовый урон", 1., ""),
        ("criticalChance", "Критический шанс", 100., "%"),
        ("criticalMultiplier", "Критический множитель", 1., "×"),
        ("procChance", "Шанс статуса", 100., "%"),
        ("fireRate", "Темп стрельбы / атак", 1., " /с"),
        ("multishot", "Мультивыстрел", 1., ""),
        ("magazineSize", "Магазин", 1., ""),
        ("ammo", "Боезапас", 1., ""),
        ("reloadTime", "Перезарядка", 1., " с"),
        ("chargeAttack", "Заряженная атака", 1., ""),
        ("range", "Дальность", 1., " м"),
        ("followThrough", "Follow Through", 1., ""),
        ("blockingAngle", "Угол блока", 1., "°"),
        ("baseDrain", "Базовая стоимость мода", 1., ""),
        ("fusionLimit", "Максимальный ранг мода", 1., ""),
        ("buildPrice", "Изготовление", 1., " кр."),
        ("buildTime", "Время изготовления", 1., " с"),
        ("buildQuantity", "Количество в партии", 1., ""),
        ("ducats", "Дукаты", 1., ""),
    ] {
        push(
            label,
            items
                .iter()
                .map(|i| number(&i.data[key], scale, unit))
                .collect(),
        );
    }
    for (key, label) in [
        ("impact", "Удар"),
        ("puncture", "Пробивание"),
        ("slash", "Разрез"),
        ("heat", "Огонь"),
        ("cold", "Холод"),
        ("electricity", "Электричество"),
        ("toxin", "Токсин"),
        ("blast", "Взрыв"),
        ("radiation", "Радиация"),
        ("gas", "Газ"),
        ("magnetic", "Магнит"),
        ("viral", "Вирус"),
        ("corrosive", "Коррозия"),
        ("void", "Бездна"),
        ("true", "Истинный урон"),
    ] {
        push(
            label,
            items
                .iter()
                .map(|i| number(&i.data["damage"][key], 1., ""))
                .collect(),
        );
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn item(id: &str, category: &str, data: Value) -> CatalogItem {
        CatalogItem {
            id: id.into(),
            name: id.into(),
            name_ru: String::new(),
            category: category.into(),
            description: String::new(),
            description_ru: String::new(),
            data,
        }
    }
    #[test]
    fn selection_is_bounded_by_identity_and_keeps_baseline_order() {
        let mut s = Selection::default();
        for id in ["a", "b", "c", "d"] {
            s.add(item(id, "Primary", json!({}))).unwrap();
        }
        s.add(item("b", "Primary", json!({"totalDamage":42})))
            .unwrap();
        assert_eq!(s.items()[1].data["totalDamage"], 42);
        assert_eq!(s.add(item("e", "Primary", json!({}))), Err(AddError::Full));
        s.baseline("c");
        assert_eq!(
            s.items().iter().map(|i| i.id.as_str()).collect::<Vec<_>>(),
            ["c", "a", "b", "d"]
        );
        s.remove("c");
        assert_eq!(s.items()[0].id, "a");
        s.clear();
        assert!(s.items().is_empty());
    }
    #[test]
    fn weapons_can_mix_but_frames_and_mods_cannot() {
        let mut s = Selection::default();
        s.add(item("gun", "Primary", json!({}))).unwrap();
        s.add(item("sword", "Melee", json!({}))).unwrap();
        assert_eq!(
            s.add(item("frame", "Warframes", json!({}))),
            Err(AddError::DifferentCategory)
        );
        assert_eq!(
            s.add(item("mod", "Mods", json!({}))),
            Err(AddError::DifferentCategory)
        );
    }
    #[test]
    fn fractions_and_percentage_point_differences_are_not_confused() {
        let r = rows(
            &[
                item("a", "Primary", json!({"criticalChance":0.12})),
                item("b", "Primary", json!({"criticalChance":0.24})),
            ],
            false,
        );
        let cells = &r[0].cells;
        assert_eq!(cells[0].display(), "12%");
        assert_eq!(Cell::Number(0.001, "").display(), "1.00e-3");
        assert_eq!(cells[1].delta(&cells[0]).as_deref(), Some("+12 п.п."));
        assert_eq!(cells[0].delta(&cells[1]).as_deref(), Some("−12 п.п."));
    }
    #[test]
    fn absent_zero_and_invalid_values_remain_distinct() {
        let r = rows(
            &[
                item("a", "Warframes", json!({"shield":0,"armor":-1})),
                item("b", "Warframes", json!({"armor":"bad"})),
            ],
            false,
        );
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].label, "Щиты");
        assert_eq!(r[0].cells, [Cell::Number(0., ""), Cell::Missing]);
        assert_eq!(r[0].cells[1].delta(&r[0].cells[0]), None);
        assert_eq!(number(&json!(1e308), 100., "%"), Cell::Missing);
    }
    #[test]
    fn comparison_distinguishes_official_trade_rule_catalogue_and_unknown() {
        let r = rows(
            &[
                item(
                    "/Lotus/Types/Items/Gems/Eidolon/RareGemACutAItem",
                    "Resources",
                    json!({"type":"Gem","tradable":false}),
                ),
                item(
                    "/Lotus/Types/Items/Gems/Eidolon/RareGemAItem",
                    "Resources",
                    json!({"type":"Gem","tradable":false}),
                ),
                item("unknown", "Resources", json!({"type":"Gem"})),
            ],
            true,
        );
        let trade = r.iter().find(|row| row.label == "Обмен").unwrap();
        assert_eq!(
            trade.cells,
            [
                Cell::Text("Официально разрешён".into()),
                Cell::Text("Каталог: нет".into()),
                Cell::Missing
            ]
        );
    }
    #[test]
    fn differences_filter_keeps_missing_cells_and_damage_is_not_inferred() {
        let a = item(
            "a",
            "Primary",
            json!({"reloadTime":2,"damage":{"impact":0,"slash":12},
            "criticalChance":0.1,"attacks":[{"damage":{"toxin":999}}]}),
        );
        let b = item(
            "b",
            "Primary",
            json!({"reloadTime":2,"damage":{"impact":0,"slash":15}}),
        );
        let r = rows(&[a, b], true);
        assert_eq!(
            r.iter().map(|r| r.label).collect::<Vec<_>>(),
            ["Критический шанс", "Разрез"]
        );
        assert_eq!(r[1].cells[1].delta(&r[1].cells[0]).as_deref(), Some("+3"));
        assert!(rows(&[], true).is_empty());
    }
}
