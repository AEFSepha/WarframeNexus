use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CatalogItem {
    pub id: String,
    pub name: String,
    pub name_ru: String,
    pub category: String,
    pub description: String,
    pub description_ru: String,
    pub data: Value,
}

/// Public Export groups some modular ingredients with complete equipment.
/// Treat the explicit type/product category as stronger evidence than the broad
/// display category. Positive mastery alone does not mean a part is equipable.
pub fn is_modular_ingredient(item: &CatalogItem) -> bool {
    matches!(
        item.data["type"].as_str(),
        Some(
            "Zaw Component"
                | "Kitgun Component"
                | "Pet Parts"
                | "Pet Resource"
                | "K-Drive Component"
        )
    ) || (item.category == "Pets" && item.data["productCategory"] == "Pistols")
}

/// Only equipment for which the current editor models an actual configuration.
/// Archived configurations remain readable; this predicate controls new entry.
pub fn supports_build_editor(item: &CatalogItem) -> bool {
    matches!(
        item.category.as_str(),
        "Warframes"
            | "Primary"
            | "Secondary"
            | "Melee"
            | "Sentinels"
            | "Pets"
            | "Archwing"
            | "Arch-Gun"
            | "Arch-Melee"
            | "SentinelWeapons"
    ) && !is_modular_ingredient(item)
        && item.data["productCategory"] != "OperatorAmps"
        && item.data["type"] != "Necramech"
        && item.id != "/Lotus/Powersuits/PowersuitAbilities/Helminth"
}

/// Catalogue templates are never presented as independently obtainable relics.
pub fn is_generic_relic(item: &CatalogItem) -> bool {
    item.category == "Relics"
        && item.data["excludeFromCodex"] == true
        && item.data["rewards"]
            .as_array()
            .is_none_or(|rows| rows.is_empty())
}

/// Exalted weapons and innate companions belong to another equipment's
/// ability, unlike the independent Arch-Gun Mausolon.
pub fn is_attached_equipment(item: &CatalogItem) -> bool {
    item.data["type"] == "Exalted Weapon"
        || (item.data["type"] == "Warframe" && matches!(item.category.as_str(), "Misc" | "Pets"))
}

pub fn is_inventory_record(item: &CatalogItem) -> bool {
    item.category != "Node"
        && !matches!(
            item.data["type"].as_str(),
            Some("Nightwave Challenge" | "Focus Way")
        )
        && !is_generic_relic(item)
        && !is_attached_equipment(item)
        && item.id != "/Lotus/Powersuits/PowersuitAbilities/Helminth"
        && (item.category != "Quests"
            || item.data["components"]
                .as_array()
                .is_some_and(|rows| !rows.is_empty())
            || item.data["drops"]
                .as_array()
                .is_some_and(|rows| !rows.is_empty()))
}

#[derive(Clone, Debug, Default)]
pub struct CatalogStats {
    pub count: i64,
    pub last_sync: Option<i64>,
    pub categories: Vec<(String, i64)>,
}

/// Safe text used for FTS tokens and literal fallback searches, never SQL syntax.
pub fn normalize(text: &str) -> String {
    text.to_lowercase()
        .replace('ё', "е")
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn aliases(text: &str) -> String {
    normalize(text)
        .split_whitespace()
        .map(|word| {
            match word {
                "прайм" | "праймовая" | "праймовый" => "prime",
                "висп" => "wisp",
                "экскалибур" => "excalibur",
                "некрос" => "nekros",
                "орокин" => "orokin",
                "элемент" => "cell",
                "форма" => "forma",
                _ => word,
            }
            .to_owned()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Bounded edit distance for typo fallback. Operates on Unicode scalar values.
/// Display-only verified relationship label: generic source names and IDs remain unchanged.
pub fn official_recipe_label(item: &CatalogItem, english: bool) -> Option<&str> {
    item.data["_recipeResultId"].as_str()?;
    if !english
        && let Some(label) = item.data["_officialRecipeLabelRu"]
            .as_str()
            .filter(|s| !s.is_empty())
    {
        return Some(label);
    }
    item.data["_officialRecipeLabelEn"]
        .as_str()
        .filter(|s| !s.is_empty())
}

pub fn near(a: &str, b: &str) -> bool {
    let a: Vec<_> = a.chars().collect();
    let b: Vec<_> = b.chars().collect();
    if a.len().abs_diff(b.len()) > 1 {
        return false;
    }
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut row = vec![i + 1; b.len() + 1];
        for (j, cb) in b.iter().enumerate() {
            row[j + 1] = (row[j] + 1)
                .min(previous[j + 1] + 1)
                .min(previous[j] + usize::from(ca != cb));
        }
        previous = row;
    }
    previous[b.len()] <= 1
}

#[cfg(test)]
mod classification_tests {
    use super::*;
    use serde_json::json;
    fn item(category: &str, data: Value) -> CatalogItem {
        CatalogItem {
            id: "/Lotus/Test".into(),
            name: "Test".into(),
            name_ru: String::new(),
            category: category.into(),
            description: String::new(),
            description_ru: String::new(),
            data,
        }
    }
    #[test]
    fn modular_parts_and_innate_pets_are_not_phantom_equipment_or_inventory() {
        let zaw = item(
            "Melee",
            json!({"type":"Zaw Component","masterable":true,"productCategory":"Pistols"}),
        );
        assert!(is_modular_ingredient(&zaw));
        assert!(!supports_build_editor(&zaw));
        assert!(is_inventory_record(&zaw));
        let moa_head = item(
            "Pets",
            json!({"type":"Pets","masterable":true,"productCategory":"Pistols"}),
        );
        assert!(!supports_build_editor(&moa_head));
        let amp = item(
            "Primary",
            json!({"productCategory":"OperatorAmps","type":"Pistol"}),
        );
        assert!(!supports_build_editor(&amp));
        assert!(!supports_build_editor(&item(
            "Warframes",
            json!({"type":"Necramech"})
        )));
        let venari = item(
            "Pets",
            json!({"type":"Warframe","productCategory":"SpecialItems"}),
        );
        assert!(supports_build_editor(&venari));
        assert!(is_attached_equipment(&venari));
        assert!(!is_inventory_record(&venari));
        assert!(supports_build_editor(&item(
            "SentinelWeapons",
            json!({"type":"Companion Weapon"})
        )));
        assert!(is_inventory_record(&item(
            "Arch-Gun",
            json!({"type":"Arch-Gun"})
        )));
    }
    #[test]
    fn catalogue_templates_and_gameplay_records_have_no_inventory_actions() {
        assert!(!is_inventory_record(&item("Node", json!({"type":"Node"}))));
        assert!(!is_inventory_record(&item(
            "Misc",
            json!({"type":"Nightwave Challenge"})
        )));
        assert!(!is_inventory_record(&item(
            "Mods",
            json!({"type":"Focus Way"})
        )));
        let generic = item("Relics", json!({"excludeFromCodex":true,"rewards":[]}));
        assert!(is_generic_relic(&generic));
        assert!(!is_inventory_record(&generic));
        let real = item("Relics", json!({"excludeFromCodex":false,"rewards":[]}));
        assert!(!is_generic_relic(&real));
        assert!(is_inventory_record(&real));
        assert!(is_inventory_record(&item(
            "Quests",
            json!({"components":[{"uniqueName":"/Lotus/Recipe"}]})
        )));
    }
}
