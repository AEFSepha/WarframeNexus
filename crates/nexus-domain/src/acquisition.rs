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
}
pub type Index = BTreeMap<String, Vec<Source>>;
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
fn add(index: &mut Index, location: &str, reward: &str, chance: Option<f64>, detail: String) {
    if location.is_empty() || reward.is_empty() {
        return;
    }
    index.entry(key(reward)).or_default().push(Source {
        location: location.to_owned(),
        reward: reward.to_owned(),
        chance,
        detail,
    });
}
fn rewards(index: &mut Index, location: &str, v: &Value) {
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
                );
            }
        }
    } else if let Some(o) = v.as_object() {
        for (rotation, entries) in o {
            rewards(index, &format!("{location} · ротация {rotation}"), entries);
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
        rewards(&mut index, &name, &r["rewards"]);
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
            rewards(&mut index, name, &r["rewards"]);
        }
    }
    rewards(
        &mut index,
        "Вылазка · итоговая награда",
        &v["sortieRewards"],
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
                );
            }
        }
    }
    for field in [
        "resourceByAvatar",
        "sigilByAvatar",
        "additionalItemByAvatar",
    ] {
        for r in v[field].as_array().into_iter().flatten() {
            rewards(&mut index, r["source"].as_str().unwrap_or(""), &r["items"]);
        }
    }
    for sources in index.values_mut() {
        sort(sources);
        sources.dedup_by(|a, b| {
            a.location == b.location
                && a.reward == b.reward
                && a.chance == b.chance
                && a.detail == b.detail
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
/// Embedded catalog fallback. Components have generic names (e.g. Neuroptics),
/// so retain their upstream parent-qualified rewards instead of name matching.
pub fn sources(data: &Value) -> Vec<Source> {
    if let Ok(rows) = serde_json::from_value::<Vec<Source>>(data["_acquisition"].clone()) {
        return rows;
    }
    if data["uniqueName"]
        .as_str()
        .is_some_and(|s| s.contains("Beginner"))
    {
        return Vec::new();
    }
    let name = data["name"].as_str().unwrap_or("");
    let component = data["parentUniqueNames"].is_array();
    let mut rows: Vec<_> = data["drops"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let reward = r["type"].as_str().unwrap_or(name);
            if !component
                && key(reward) != key(name)
                && key(reward.split(" (").next().unwrap_or(reward)) != key(name)
            {
                return None;
            }
            Some(Source {
                location: r["location"].as_str()?.into(),
                reward: reward.into(),
                chance: number(&r["chance"]),
                detail: "Справка каталога WFCD".into(),
            })
        })
        .collect();
    sort(&mut rows);
    rows
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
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
