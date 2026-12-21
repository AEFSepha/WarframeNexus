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
