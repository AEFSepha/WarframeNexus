use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Source {
    pub location: String,
    pub reward: String,
    /// Percent per stated roll, or per enemy after multiplying both tables.
    pub chance: Option<f64>,
    pub detail: String,
    #[serde(default)]
    pub scope: SourceScope,
}
pub type Index = BTreeMap<String, Vec<Source>>;
/// Separate the published chance scope from acquisition hints and from cached
/// catalogue rows whose original roll semantics are unavailable.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceScope {
    #[default]
    Catalogue,
    CatalogueReward,
    RewardRoll,
    SourceRoll,
    MultipleSourceRolls,
    Vendor,
}

pub const CACHE_KEY: &str = "acquisition-index-v3";
pub const LEGACY_CACHE_KEY: &str = "acquisition-index-v2";

/// A location/method explicitly described by the game catalogue; not a drop roll.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResourceGuidance {
    pub english: String,
    pub russian: Option<String>,
    /// Acquisition information concerns the blueprint, not a finished item.
    pub blueprint_vendor: bool,
    pub official_reference: Option<&'static str>,
}

pub fn is_resource(item: &crate::catalog::CatalogItem) -> bool {
    item.category == "Resources"
        || (item.category == "Misc"
            && (item.data["type"].as_str() == Some("Resource")
                || item.data["parentUniqueNames"].is_array()
                || item.id.starts_with("/Lotus/Types/Items/MiscItems/")))
}

/// Keep exact identity/name for real crafting resources, never reverse-resolve
/// generic Region Resource entries, tutorial copies or StoreItems alias variants.
pub fn resource_lookup_key(item: &crate::catalog::CatalogItem) -> Option<String> {
    (is_resource(item)
        && !item.id.contains("Tutorial")
        && !item.id.contains("/Beginner/")
        && !item.id.starts_with("/Lotus/StoreItems/")
        && !item.name.trim().is_empty()
        && key(&item.name) != "region resource")
        .then(|| key(&item.name))
}

fn guidance_line(description: &str, russian: bool) -> Option<(bool, String)> {
    let lines: Vec<_> = description.lines().collect();
    // Prefer a labelled source or location over narrative acquisition phrases.
    // Keep the remaining lines of that paragraph, e.g. the exact fish list
    // under "Source: Cut from the following ...:".
    let collect_paragraph = |index: usize, first: &str| {
        let mut text = first.trim().to_owned();
        for line in lines.iter().skip(index + 1).take(32) {
            let line = line.trim();
            if line.is_empty() || text.len().saturating_add(line.len() + 1) > 4096 {
                break;
            }
            text.push('\n');
            text.push_str(line);
        }
        text
    };
    for (index, line) in lines.iter().enumerate() {
        let line = line.trim();
        if line.len() > 4096 {
            continue;
        }
        let explicit = if russian {
            [
                "Местонахождение:",
                "Источник:",
                "Место получения:",
                "Местоположение:",
            ]
            .iter()
            .find_map(|prefix| line.strip_prefix(*prefix))
        } else {
            ["Location:", "Source:"]
                .iter()
                .find_map(|prefix| line.strip_prefix(*prefix))
        };
        if let Some(text) = explicit.map(str::trim).filter(|s| !s.is_empty()) {
            return Some((false, collect_paragraph(index, text)));
        }
    }
    for (index, line) in lines.iter().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.len() > 4096 {
            continue;
        }
        let blueprint = if russian {
            [
                "Чертёж можно купить ",
                "Чертеж можно купить ",
                "Чертёж продаёт ",
                "Чертеж продает ",
                "Чертёж продаётся ",
                "Чертеж продается ",
                "Чертёж приобретается ",
                "Чертеж приобретается ",
                "Чертёж можно получить ",
                "Чертеж можно получить ",
            ]
            .iter()
            .any(|prefix| line.starts_with(*prefix))
        } else {
            [
                "Blueprint sold by ",
                "Blueprint can be purchased ",
                "Blueprint available from ",
                "Blueprint can be obtained via ",
                "Blueprint can be obtained from ",
            ]
            .iter()
            .any(|prefix| line.starts_with(*prefix))
        };
        if blueprint {
            return Some((true, collect_paragraph(index, line)));
        }
    }
    for (index, line) in lines.iter().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.len() > 4096 {
            continue;
        }
        let explicit_method = if russian {
            [
                "Добывается ",
                "Получается ",
                "Получают ",
                "Можно получить ",
                "Можно добыть ",
                "Выпадает ",
                "Находится ",
            ]
            .iter()
            .any(|prefix| line.starts_with(*prefix))
        } else {
            [
                "Acquired from ",
                "Obtained from ",
                "Obtained by ",
                "Obtained via ",
                "Found from ",
                "Found in ",
                "Drops from ",
            ]
            .iter()
            .any(|prefix| line.starts_with(*prefix))
                || (line.starts_with("Earn ") && (line.contains(" by ") || line.contains(" from ")))
        };
        if explicit_method {
            return Some((false, collect_paragraph(index, line)));
        }
    }
    None
}

fn described_guidance(item: &crate::catalog::CatalogItem) -> Option<ResourceGuidance> {
    let (blueprint_vendor, english) = guidance_line(&item.description, false)?;
    let russian = guidance_line(&item.description_ru, true)
        .filter(|(vendor, _)| *vendor == blueprint_vendor)
        .map(|(_, text)| text);
    Some(ResourceGuidance {
        english,
        russian,
        blueprint_vendor,
        official_reference: None,
    })
}

/// All catalogue items can have an explicit acquisition description. This is
/// source wording, not a random-roll chance or current vendor/event availability.
pub fn item_guidance(item: &crate::catalog::CatalogItem) -> Option<ResourceGuidance> {
    if is_resource(item) {
        resource_guidance(item)
    } else {
        described_guidance(item)
    }
}

/// Use the in-game acquisition language via the existing WFCD localized
/// catalogue; keep an explicit original-language fallback instead of inventing
/// a planet, node, source or probability.
pub fn resource_guidance(item: &crate::catalog::CatalogItem) -> Option<ResourceGuidance> {
    if !is_resource(item) {
        return None;
    }
    // A small exact-ID supplement for acquisition methods described by the
    // game catalogue or by DE directly. Historical events are never presented
    // as active and no numerical chance is inferred from these methods.
    let direct = match item.id.as_str() {
        "/Lotus/Types/Gameplay/Eidolon/Resources/SentientShards/SentientShardCommonItem" => Some((
            "Plains of Eidolon (Earth), Sentients at night.",
            "Равнины Эйдолона (Земля): Владеющие Разумом ночью.",
        )),
        "/Lotus/Types/Items/MiscItems/PrimeBucks" => Some((
            "Exchange Prime relic rewards at Ducat kiosks in Relays (not a random drop).",
            "Обмен прайм-наград реликвий в киосках дукатов на реле (не случайное выпадение).",
        )),
        "/Lotus/Types/Items/Deimos/AnimalTagInfestedKdriveCommon" => Some((
            "Deimos: conservation, save a Purple Velocipod specimen.",
            "Деймос: охрана природы, спасение лилового велоципода.",
        )),
        "/Lotus/Types/Items/Deimos/AnimalTagInfestedPredatorCommon" => Some((
            "Deimos: conservation, save a Vizier Predasite specimen.",
            "Деймос: охрана природы, спасение придазита-визиря.",
        )),
        "/Lotus/Types/Items/RelayRebuild/PhaseThreeEarthEssence" => Some((
            "Historical Pyrus Project: enemies on Earth, Mercury, Ceres and Saturn during the relay reconstruction event. Current availability not confirmed.",
            "Исторический проект «Пайрас»: противники на Земле, Меркурии, Церере и Сатурне во время восстановления реле. Текущая доступность не подтверждена.",
        )),
        _ => None,
    };
    if let Some((en, ru)) = direct {
        return Some(ResourceGuidance {
            english: en.into(),
            russian: Some(ru.into()),
            blueprint_vendor: false,
            official_reference: match item.id.as_str() {
                "/Lotus/Types/Items/MiscItems/PrimeBucks" => {
                    Some("https://www.warframe.com/en/news/baro-kiteer")
                }
                "/Lotus/Types/Items/RelayRebuild/PhaseThreeEarthEssence" => {
                    Some("https://www.warframe.com/en/news/the-pyrus-project-1")
                }
                _ => None,
            },
        });
    }
    described_guidance(item)
}

/// Current DE tables explicitly give these sources multiple resource rolls.
/// Embedded catalogue drops flatten the gate; never display those flattened
/// values as a one-or-more probability while the parsed index is unavailable.
fn known_multiple_resource_rolls(location: &str) -> bool {
    matches!(
        location,
        "Tusk Thumper"
            | "Tusk Thumper Bull"
            | "Tusk Thumper Doma"
            | "Narmer Thumper"
            | "Narmer Thumper Bull"
            | "Narmer Thumper Doma"
            | "Uncommon Corpus Storage Container"
            | "Uncommon Grineer Storage Container"
            | "Rare Corpus Storage Container"
            | "Rare Grineer Storage Container"
            | "Reinforced Grineer Storage Container"
    )
}

/// WFCD's resourceByAvatar schema already multiplies the DE gate by the
/// conditional item chance, rounded to the source precision. A table total
/// over 100% (beyond accumulated rounding error) represents multiple rolls;
/// an expected count cannot be displayed as probability of >=1 drop.
fn resource_rewards(index: &mut Index, row: &Value) {
    let source = row["source"].as_str().unwrap_or("");
    let Some(entries) = row["items"].as_array() else {
        return;
    };
    let chances: Vec<_> = entries
        .iter()
        .filter_map(|entry| {
            entry["chance"]
                .as_f64()
                .filter(|n| n.is_finite() && *n >= 0.)
        })
        .collect();
    let sum: f64 = chances.iter().sum();
    let multiple = known_multiple_resource_rolls(source)
        || sum > 100. + (entries.len() as f64 * 0.005) + 1e-6
        || chances.iter().any(|chance| *chance > 100.);
    let complete = chances.len() == entries.len();
    for entry in entries {
        let Some(reward) = entry["item"]
            .as_str()
            .or_else(|| entry["itemName"].as_str())
        else {
            continue;
        };
        // A regional resource roll is not an explicit named resource drop.
        if key(reward) == "region resource" {
            continue;
        }
        let (scope, chance) = if multiple {
            (SourceScope::MultipleSourceRolls, None)
        } else {
            (
                SourceScope::SourceRoll,
                complete.then(|| number(&entry["chance"])).flatten(),
            )
        };
        add(index, source, reward, chance, String::new(), scope);
    }
}

/// Old v2 cache did not store scope. Preserve its locations and known reward
/// rotations/stages offline, but remove source-specific numeric values whose
/// single-roll semantics cannot be recovered from that old cache.
pub fn legacy_resource_row(mut row: Source) -> Source {
    if known_multiple_resource_rolls(&row.location) {
        row.scope = SourceScope::MultipleSourceRolls;
        row.chance = None;
    } else if row.location.contains(" · ротация ")
        || row.location.contains("Rotation ")
        || (row.location.contains('/') && row.location.contains('('))
        || row.detail.starts_with("Stage ")
        || row.detail.starts_with("Final Stage")
    {
        row.scope = SourceScope::CatalogueReward;
    } else {
        row.chance = None;
        row.scope = SourceScope::Catalogue;
    }
    row
}

/// Exact catalogue identity: a regular shard and its Tauforged variant have
/// different drop-table rewards and must never be treated as interchangeable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArchonShard {
    pub color: &'static str,
    pub tauforged: bool,
}
impl ArchonShard {
    pub fn from_id(id: &str) -> Option<Self> {
        let kind = id.strip_prefix("/Lotus/Types/Gameplay/NarmerSorties/ArchonCrystal")?;
        let (kind, tauforged) = kind
            .strip_suffix("Mythic")
            .map_or((kind, false), |k| (k, true));
        let color = match kind {
            "Amar" => "crimson",
            "Boreal" => "azure",
            "Nira" => "amber",
            "Violet" => "violet",
            "Orange" => "topaz",
            "Green" => "emerald",
            _ => return None,
        };
        Some(Self { color, tauforged })
    }
    pub fn hunt(self) -> Option<&'static str> {
        match self.color {
            "crimson" => Some("Amar"),
            "azure" => Some("Boreal"),
            "amber" => Some("Nira"),
            _ => None,
        }
    }
    /// Chance of this *quality* per successful hunt of its color, starting
    /// after a Tauforged reward and increasing the pity counter on normal.
    pub fn hunt_chances(self) -> Option<[u8; 5]> {
        self.hunt().map(|_| {
            if self.tauforged {
                [20, 40, 60, 80, 100]
            } else {
                [80, 60, 40, 20, 0]
            }
        })
    }
    pub fn coalescent_ingredients(self) -> Option<[&'static str; 2]> {
        match self.color {
            "violet" => Some(["crimson", "azure"]),
            "topaz" => Some(["crimson", "amber"]),
            "emerald" => Some(["amber", "azure"]),
            _ => None,
        }
    }
}

fn number(v: &Value) -> Option<f64> {
    let n = v.as_f64().or_else(|| v.as_str()?.parse().ok())?;
    (n.is_finite() && (0.0..=100.0).contains(&n)).then_some(n)
}
pub fn key(s: &str) -> String {
    let s = s.trim();
    let s = if let Some((count, rest)) = s.split_once(' ') {
        let count = count.trim_end_matches(['x', 'X']).replace(',', "");
        if count.parse::<u64>().is_ok() {
            rest
        } else {
            s
        }
    } else {
        s
    };
    s.to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
fn add(
    index: &mut Index,
    location: &str,
    reward: &str,
    chance: Option<f64>,
    detail: String,
    scope: SourceScope,
) {
    if location.is_empty() || reward.is_empty() {
        return;
    }
    index.entry(key(reward)).or_default().push(Source {
        location: location.to_owned(),
        reward: reward.to_owned(),
        chance,
        detail,
        scope,
    });
}
fn rewards(index: &mut Index, location: &str, v: &Value, scope: SourceScope) {
    if let Some(a) = v.as_array() {
        for r in a {
            if let Some(name) = r["itemName"].as_str().or_else(|| r["item"].as_str()) {
                let stage = r["stage"].as_str().unwrap_or("");
                let rotated = r["rotation"]
                    .as_str()
                    .map(|rotation| format!("{location} · ротация {rotation}"));
                add(
                    index,
                    rotated.as_deref().unwrap_or(location),
                    name,
                    number(&r["chance"]),
                    stage.into(),
                    scope,
                );
            }
        }
    } else if let Some(o) = v.as_object() {
        for (rotation, entries) in o {
            rewards(
                index,
                &format!("{location} · ротация {rotation}"),
                entries,
                scope,
            );
        }
    }
}
/// WFCD's structured mirror of DE's official tables. Do not treat a conditional
/// enemy-table weight as a per-kill probability, or merge similarly named mods.
pub fn parse(v: &Value) -> Option<Index> {
    let missions = v["missionRewards"].as_object()?;
    if missions.is_empty() {
        return None;
    }
    let mut index = Index::new();
    for (planet, nodes) in missions {
        for (node, m) in nodes.as_object()? {
            let mode = m["gameMode"].as_str().unwrap_or("");
            rewards(
                &mut index,
                &format!(
                    "{planet}/{node} ({mode}){}",
                    if m["isEvent"].as_bool() == Some(true) {
                        " · событие"
                    } else {
                        ""
                    }
                ),
                &m["rewards"],
                SourceScope::RewardRoll,
            );
        }
    }
    for (field, name, gate) in [
        ("modLocations", "modName", "enemyModDropChance"),
        ("blueprintLocations", "itemName", "enemyItemDropChance"),
    ] {
        for r in v[field].as_array().into_iter().flatten() {
            let Some(reward) = r[name].as_str() else {
                continue;
            };
            for e in r["enemies"].as_array().into_iter().flatten() {
                let table = number(&e[gate]);
                let weight = number(&e["chance"]);
                let chance = table.zip(weight).map(|(a, b)| a * b / 100.);
                let detail = match (table, weight) {
                    (Some(a), Some(b)) => {
                        format!("За противника: таблица {a}% × награда {b}% / 100. Без усилителей.")
                    }
                    _ => "Общий шанс за противника не указан источником.".into(),
                };
                add(
                    &mut index,
                    e["enemyName"].as_str().unwrap_or(""),
                    reward,
                    chance,
                    detail,
                    SourceScope::SourceRoll,
                );
            }
        }
    }
    for r in v["relics"].as_array().into_iter().flatten() {
        let name = format!(
            "{} {} · {}",
            r["tier"].as_str().unwrap_or(""),
            r["relicName"].as_str().unwrap_or(""),
            r["state"].as_str().unwrap_or("")
        );
        rewards(&mut index, &name, &r["rewards"], SourceScope::RewardRoll);
    }
    for field in [
        "transientRewards",
        "keyRewards",
        "cetusBountyRewards",
        "solarisBountyRewards",
        "deimosRewards",
        "zarimanRewards",
        "entratiLabRewards",
        "hexRewards",
    ] {
        for r in v[field].as_array().into_iter().flatten() {
            let name = ["objectiveName", "keyName", "bountyLevel"]
                .iter()
                .find_map(|k| r[*k].as_str())
                .unwrap_or(field);
            rewards(&mut index, name, &r["rewards"], SourceScope::RewardRoll);
        }
    }
    rewards(
        &mut index,
        "Вылазка · итоговая награда",
        &v["sortieRewards"],
        SourceScope::RewardRoll,
    );
    for entries in v["syndicates"]
        .as_object()
        .into_iter()
        .flat_map(|o| o.values())
    {
        for r in entries.as_array().into_iter().flatten() {
            if let Some(name) = r["item"].as_str() {
                add(
                    &mut index,
                    r["place"].as_str().unwrap_or("Синдикат"),
                    name,
                    None,
                    format!(
                        "Покупка · репутация: {}. Условия ранга указаны в источнике.",
                        r["standing"]
                    ),
                    SourceScope::Vendor,
                );
            }
        }
    }
    for row in v["resourceByAvatar"].as_array().into_iter().flatten() {
        resource_rewards(&mut index, row);
    }
    for field in ["sigilByAvatar", "additionalItemByAvatar"] {
        for r in v[field].as_array().into_iter().flatten() {
            rewards(
                &mut index,
                r["source"].as_str().unwrap_or(""),
                &r["items"],
                SourceScope::SourceRoll,
            );
        }
    }
    for sources in index.values_mut() {
        sort(sources);
        sources.dedup_by(|a, b| {
            a.location == b.location
                && a.reward == b.reward
                && a.chance == b.chance
                && a.detail == b.detail
                && a.scope == b.scope
        });
    }
    Some(index)
}
fn sort(sources: &mut [Source]) {
    sources.sort_by(|a, b| {
        b.chance
            .partial_cmp(&a.chance)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.location.cmp(&b.location))
            .then(a.detail.cmp(&b.detail))
    });
}
pub fn percent(p: Option<f64>) -> String {
    match p {
        Some(p) if p > 0. && p < 0.0001 => format!("{p:.8}%"),
        Some(p) => {
            format!("{p:.4}%")
                .trim_end_matches('%')
                .trim_end_matches('0')
                .trim_end_matches('.')
                .to_owned()
                + "%"
        }
        None => "—".into(),
    }
}
/// Official reward labels identify the exact refinement. A plain "Relic"
/// is an Intact reward, never a pre-refined drop.
pub fn relic_aliases(name: &str) -> Option<(String, String)> {
    if name == "Requiem Eterna Relic" {
        return Some((name.into(), name.into()));
    }
    let (base, quality) = name.rsplit_once(' ')?;
    if !matches!(
        base.split_whitespace().next()?,
        "Lith" | "Meso" | "Neo" | "Axi" | "Requiem" | "Vanguard"
    ) || base.split_whitespace().count() != 2
    {
        return None;
    }
    let intact = format!("{base} Relic");
    let exact = match quality {
        "Intact" => intact.clone(),
        "Exceptional" | "Flawless" | "Radiant" => format!("{intact} ({quality})"),
        _ => return None,
    };
    Some((exact, intact))
}

pub fn relic_index_sources(name: &str, index: &Index) -> Vec<Source> {
    let Some((exact, intact)) = relic_aliases(name) else {
        return Vec::new();
    };
    let mut rows = index.get(&key(&exact)).cloned().unwrap_or_default();
    sort(&mut rows);
    if exact != intact
        && let Some(base) = index.get(&key(&intact))
    {
        let mut base = base.clone();
        sort(&mut base);
        // Direct refined drops are more relevant than methods to obtain Intact.
        rows.extend(base);
    }
    rows
}

/// The game catalogue repeats the locations of the base relic on all refinement
/// records. Keep these as explicitly Intact rewards; do not infer direct refined drops.
fn relic_catalog_sources(data: &Value) -> Vec<Source> {
    let Some((exact, intact)) = data["name"].as_str().and_then(relic_aliases) else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    for field in ["drops", "locations"] {
        for r in data[field].as_array().into_iter().flatten() {
            let Some(location) = r["location"].as_str().filter(|s| !s.trim().is_empty()) else {
                continue;
            };
            let reward = r["type"].as_str().unwrap_or(&intact);
            let reward_key = key(reward);
            if reward_key != key(&exact) && reward_key != key(&intact) {
                continue;
            }
            let scope = if location.contains("Rotation ") || location.contains("Stage ") {
                SourceScope::CatalogueReward
            } else {
                SourceScope::Catalogue
            };
            // The value is from the embedded catalogue, not a confirmed live roll.
            let chance = number(&r["chance"]);
            if !rows.iter().any(|row: &Source| {
                row.location == location && key(&row.reward) == reward_key && row.chance == chance
            }) {
                rows.push(Source {
                    location: location.into(),
                    reward: reward.into(),
                    chance,
                    scope,
                    detail: String::new(),
                });
            }
        }
    }
    sort(&mut rows);
    if exact != intact {
        rows.sort_by_key(|row| key(&row.reward) != key(&exact));
    }
    rows
}

/// Embedded catalog fallback. Components have generic names (e.g. Neuroptics),
/// so retain their upstream parent-qualified rewards instead of name matching.
pub fn sources(data: &Value) -> Vec<Source> {
    let component_rows =
        serde_json::from_value::<Vec<Source>>(data["_catalogComponentSources"].clone())
            .unwrap_or_default();
    if let Ok(mut rows) = serde_json::from_value::<Vec<Source>>(data["_acquisition"].clone()) {
        // Authoritative current table rows take precedence for the same reward;
        // keep a cached catalogue part only when the index has no matching reward.
        if !component_rows.is_empty() {
            let known: std::collections::BTreeSet<_> =
                rows.iter().map(|r| key(&r.reward)).collect();
            rows.extend(
                component_rows
                    .into_iter()
                    .filter(|r| !known.contains(&key(&r.reward))),
            );
            sort(&mut rows);
        }
        return rows;
    }
    if data["uniqueName"]
        .as_str()
        .is_some_and(|s| s.contains("Beginner"))
    {
        return Vec::new();
    }
    if data["category"] == "Relics" {
        return relic_catalog_sources(data);
    }
    let name = data["name"].as_str().unwrap_or("");
    let resource = data["category"] == "Resources"
        || (data["category"] == "Misc"
            && (data["type"] == "Resource"
                || data["parentUniqueNames"].is_array()
                || data["uniqueName"]
                    .as_str()
                    .is_some_and(|id| id.starts_with("/Lotus/Types/Items/MiscItems/"))));
    let component = !resource && data["parentUniqueNames"].is_array();
    let mut rows: Vec<_> = data["drops"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let reward = r["type"].as_str().unwrap_or(name);
            let reward_key = key(reward.split(" (").next().unwrap_or(reward));
            let exact = key(name);
            let blueprint_for_recipe = data["components"].as_array().is_some_and(|v| !v.is_empty())
                && reward_key == key(&format!("{name} Blueprint"));
            if !component && key(reward) != exact && reward_key != exact && !blueprint_for_recipe {
                return None;
            }
            let location = r["location"].as_str()?;
            let scope = if resource && known_multiple_resource_rolls(location) {
                SourceScope::MultipleSourceRolls
            } else if resource && (location.contains("Rotation ") || location.contains("Stage ")) {
                SourceScope::CatalogueReward
            } else {
                SourceScope::Catalogue
            };
            Some(Source {
                location: location.into(),
                scope,
                reward: reward.into(),
                chance: if resource && scope != SourceScope::CatalogueReward {
                    None
                } else {
                    number(&r["chance"])
                },
                detail: "Справка каталога WFCD".into(),
            })
        })
        .collect();
    rows.extend(component_rows);
    sort(&mut rows);
    rows.dedup_by(|a, b| {
        a.location == b.location
            && a.reward == b.reward
            && a.chance == b.chance
            && a.detail == b.detail
            && a.scope == b.scope
    });
    rows
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn exact_recipe_blueprint_and_local_part_fallback_have_distinct_rewards() {
        let local = Source {
            location: "Cached node".into(),
            reward: "Test Chassis Blueprint".into(),
            chance: Some(12.),
            detail: "WFCD".into(),
            scope: SourceScope::Catalogue,
        };
        let mut data = json!({"name":"Test","category":"Warframes","components":[{"uniqueName":"/Part"}],
            "drops":[{"location":"Shop","type":"Test Blueprint","chance":100.},
                     {"location":"Other","type":"Different Blueprint","chance":100.}],
            "_catalogComponentSources":[local]});
        let rows = sources(&data);
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().any(|r| r.reward == "Test Blueprint"));
        data["_acquisition"] = json!([Source {
            location: "Official node".into(),
            reward: "Test Chassis Blueprint".into(),
            chance: Some(20.),
            detail: "Current".into(),
            scope: SourceScope::RewardRoll
        }]);
        let rows = sources(&data);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].location, "Official node");
    }

    #[test]
    fn relic_sources_distinguish_direct_refinement_and_base_locations() {
        let data = json!({"category":"Relics","name":"Meso Y2 Radiant","locations":[
            {"location":"Earth/Test (Defense), Rotation A","chance":12.5}
        ]});
        let rows = sources(&data);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].reward, "Meso Y2 Relic");
        assert_eq!(rows[0].chance, Some(12.5));
        assert_eq!(rows[0].scope, SourceScope::CatalogueReward);
        let index = parse(
            &json!({"missionRewards":{"Earth":{"Test":{"gameMode":"Defense","rewards":{"A":[
                {"itemName":"Meso Y2 Relic","chance":12.5},
                {"itemName":"Meso Y2 Relic (Radiant)","chance":3.0}
            ]}}}}}),
        )
        .unwrap();
        assert_eq!(relic_index_sources("Meso Y2 Intact", &index).len(), 1);
        let refined = relic_index_sources("Meso Y2 Radiant", &index);
        assert_eq!(refined.len(), 2);
        assert!(
            refined
                .iter()
                .any(|r| r.reward == "Meso Y2 Relic (Radiant)" && r.chance == Some(3.0))
        );
        assert!(
            refined
                .iter()
                .any(|r| r.reward == "Meso Y2 Relic" && r.chance == Some(12.5))
        );
        assert!(relic_index_sources("Void Relic", &index).is_empty());
        assert_eq!(
            relic_aliases("Vanguard C1 Radiant").unwrap().0,
            "Vanguard C1 Relic (Radiant)"
        );
        let eterna = sources(
            &json!({"category":"Relics","name":"Requiem Eterna Relic","vaulted":true,
            "drops":[{"location":"Kuva Flood","type":"Requiem Eterna Relic","chance":100}]}),
        );
        assert_eq!(eterna.len(), 1);
        assert_eq!(eterna[0].scope, SourceScope::Catalogue);
        assert_eq!(eterna[0].chance, Some(100.0));
        assert!(
            sources(&json!({"category":"Relics","name":"Axi Z99 Intact","vaulted":true}))
                .is_empty()
        );
    }
    #[test]
    fn resource_sources_keep_scope_and_reject_multiroll_probabilities() {
        let index = parse(&json!({
            "missionRewards":{"Earth":{"Test":{"gameMode":"Defense","rewards":{"A":[{"itemName":"200X Hexenon","chance":25.0}]}}}},
            "resourceByAvatar":[
                {"source":"Amalgam Moa","items":[{"item":"Hexenon","chance":7.19},{"item":"Region Resource","chance":2.43},{"item":"Orokin Cell","chance":0.38}]},
                {"source":"Vem Tabook","items":[{"item":"Neurodes","chance":50.0}]},
                {"source":"Tusk Thumper Doma","items":[{"item":"Pyrol","chance":33.36},{"item":"Iradite","chance":33.36}]},
                {"source":"Future multiple rolls","items":[{"item":"Hexenon","chance":65.0},{"item":"Other","chance":60.0}]}
            ]
        })).unwrap();
        assert!(!index.contains_key("region resource"));
        let hex = &index["hexenon"];
        assert!(hex.iter().any(|r| r.scope == SourceScope::RewardRoll
            && r.chance == Some(25.0)
            && r.location.contains("A")));
        assert!(
            hex.iter()
                .any(|r| r.scope == SourceScope::SourceRoll && r.chance == Some(7.19))
        );
        assert!(
            hex.iter()
                .any(|r| r.scope == SourceScope::MultipleSourceRolls && r.chance.is_none())
        );
        assert_eq!(index["orokin cell"][0].chance, Some(0.38));
        assert_eq!(index["neurodes"][0].chance, Some(50.0));
        assert_eq!(index["pyrol"][0].chance, None);
    }

    #[test]
    fn explicit_item_guidance_preserves_non_resource_blueprints_and_full_source_paragraph() {
        let mut item = crate::catalog::CatalogItem {
            id: "/Lotus/Types/Test".into(),
            name: "Test".into(),
            name_ru: String::new(),
            category: "Gear".into(),
            description: "Flavor.\n\nBlueprint can be obtained via the Orokin Lab in a Clan Dojo."
                .into(),
            description_ru: "Чертёж можно получить в лаборатории.".into(),
            data: json!({"type":"Gear"}),
        };
        assert!(resource_guidance(&item).is_none());
        let guide = item_guidance(&item).unwrap();
        assert!(guide.blueprint_vendor);
        assert!(guide.english.contains("Orokin Lab"));
        assert!(guide.russian.is_some());
        item.category = "Components".into();
        item.description = "Flavor.\n\nSource: Cut from fish via Daughter:\nOstimyr\nAquapulmo\n\nDifferent paragraph".into();
        assert_eq!(
            item_guidance(&item).unwrap().english,
            "Cut from fish via Daughter:\nOstimyr\nAquapulmo"
        );
        item.description =
            "Narrative.\n\nObtained by completing Isleweaver missions during Operation: Eight Claw"
                .into();
        item.description_ru = String::new();
        assert!(
            item_guidance(&item)
                .unwrap()
                .english
                .contains("Operation: Eight Claw")
        );
        item.description = "Obtain enlightenment with this massive hammer.".into();
        assert!(item_guidance(&item).is_none());
    }

    #[test]
    fn resource_guidance_uses_exact_localized_catalogue_without_probability() {
        let mut item = crate::catalog::CatalogItem {
            id: "/Lotus/Types/Items/MiscItems/OrokinCell".into(),
            name: "Orokin Cell".into(),
            name_ru: "Элемент Орокин".into(),
            category: "Misc".into(),
            description: "Ancient energy cell.\n\nLocation: Ceres, Saturn, and Deimos".into(),
            description_ru: "Древний элемент.\n\nМестонахождение: Церера, Сатурн и Деймос".into(),
            data: json!({"type":"Resource"}),
        };
        let guidance = resource_guidance(&item).unwrap();
        assert_eq!(guidance.english, "Ceres, Saturn, and Deimos");
        assert_eq!(guidance.russian.as_deref(), Some("Церера, Сатурн и Деймос"));
        assert!(!guidance.blueprint_vendor);
        item.description =
            "Refined ore.\n\nBlueprint sold by Otak in the Necralisk on Deimos.".into();
        item.description_ru = "Чертёж можно купить у Отака в Некралиске на Деймосе.".into();
        assert!(resource_guidance(&item).unwrap().blueprint_vendor);
        item.description = "Only a flavour description".into();
        assert!(resource_guidance(&item).is_none());
        item.id.push_str("Tutorial");
        assert!(resource_lookup_key(&item).is_none());
        item.id = "/Lotus/Types/Items/MiscItems/PrimeBucks".into();
        let ducats = resource_guidance(&item).unwrap();
        assert!(ducats.english.contains("Ducat kiosks"));
        item.id = "/Lotus/Types/Items/RelayRebuild/PhaseThreeEarthEssence".into();
        let historical = resource_guidance(&item).unwrap();
        assert!(
            historical
                .english
                .contains("Current availability not confirmed")
        );
    }

    #[test]
    fn offline_resource_catalogue_never_uses_flattened_multidraw_rate() {
        let data = json!({"name":"Pyrol","category":"Resources","drops":[
            {"type":"Pyrol","location":"Tusk Thumper Doma","chance":33.36},
            {"type":"Pyrol","location":"Earth/Test (Defense), Rotation A","chance":20.0},
            {"type":"Pyrol","location":"unscoped enemy","chance":33.0}
        ]});
        let rows = sources(&data);
        assert!(
            rows.iter()
                .any(|r| r.scope == SourceScope::CatalogueReward && r.chance == Some(20.0))
        );
        assert!(
            rows.iter()
                .any(|r| r.scope == SourceScope::MultipleSourceRolls && r.chance.is_none())
        );
        assert!(
            rows.iter()
                .any(|r| r.scope == SourceScope::Catalogue && r.chance.is_none())
        );
    }

    #[test]
    fn exact_shard_identity_separates_hunt_quality_and_fusion() {
        let prefix = "/Lotus/Types/Gameplay/NarmerSorties/ArchonCrystal";
        for color in ["Amar", "Boreal", "Nira", "Violet", "Orange", "Green"] {
            let base = ArchonShard::from_id(&format!("{prefix}{color}")).unwrap();
            let tau = ArchonShard::from_id(&format!("{prefix}{color}Mythic")).unwrap();
            assert_eq!(base.color, tau.color);
            assert!(!base.tauforged && tau.tauforged);
            if base.hunt().is_some() {
                let b = base.hunt_chances().unwrap();
                let t = tau.hunt_chances().unwrap();
                for i in 0..5 {
                    assert_eq!(b[i] + t[i], 100);
                }
                assert_eq!(t, [20, 40, 60, 80, 100]);
            } else {
                assert!(base.coalescent_ingredients().is_some());
                assert_eq!(base.hunt_chances(), None);
            }
        }
        assert!(ArchonShard::from_id(&format!("{prefix}NotAShard")).is_none());
        let d = json!({"name":"Crimson Archon Shard","drops":[
            {"type":"Crimson Archon Shard","location":"Netracell Coffer","chance":17.5},
            {"type":"Tauforged Crimson Archon Shard","location":"Netracell Coffer","chance":4.17}
        ]});
        let rows = sources(&d);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].chance, Some(17.5));
    }
    #[test]
    fn enemy_probabilities_are_unconditional_and_unknown_is_not_guaranteed() {
        let i = parse(&json!({"missionRewards":{"Venus":{}},"modLocations":[{"modName":"Serration","enemies":[{"enemyName":"Scorpion","enemyModDropChance":3,"chance":7.37},{"enemyName":"Unknown","chance":100}]}]})).unwrap();
        let rows = &i["serration"];
        assert!((rows[0].chance.unwrap() - 0.2211).abs() < 1e-10);
        assert_eq!(rows[1].chance, None);
        assert_eq!(percent(rows[0].chance), "0.2211%");
        assert_eq!(percent(Some(0.)), "0%");
        assert_eq!(percent(Some(100.)), "100%");
    }
    #[test]
    fn preserves_rotation_stage_quantity_and_does_not_match_variant_names() {
        let i = parse(&json!({"missionRewards":{"Earth":{"X":{"gameMode":"Spy","rewards":{"C":[{"itemName":"150X Rubedo","chance":12.18,"stage":"Stage 3"}]}}}}})).unwrap();
        assert!(i["rubedo"][0].location.contains("ротация C"));
        assert_eq!(i["rubedo"][0].detail, "Stage 3");
        let d = json!({"name":"Serration","drops":[{"type":"Spectral Serration","location":"wrong","chance":0.1},{"type":"Serration","location":"right","chance":0.22}]});
        assert_eq!(sources(&d).len(), 1);
        assert_eq!(sources(&d)[0].location, "right");
    }
    #[test]
    fn flat_rotations_relic_refinement_and_shops_keep_their_context() {
        let i=parse(&json!({"missionRewards":{"Venus":{}},"transientRewards":[{"objectiveName":"Nightmare Mode Rewards","rewards":[{"itemName":"Lethal Torrent","rotation":"C","chance":15.49}]}],"relics":[{"tier":"Lith","relicName":"A1","state":"Radiant","rewards":[{"itemName":"Part","chance":10}]}],"syndicates":{"New Loka":[{"item":"Augment (Lavos)","place":"New Loka, Flawless","standing":25000,"chance":100}]}})).unwrap();
        assert_eq!(
            i["lethal torrent"][0].location,
            "Nightmare Mode Rewards · ротация C"
        );
        assert_eq!(i["part"][0].location, "Lith A1 · Radiant");
        assert_eq!(i["augment (lavos)"][0].chance, None);
        assert!(i["augment (lavos)"][0].detail.contains("25000"));
    }
}
