//! Bounded, partial projection of official DE Worldstate into Nexus event views.
//! Exact IDs and field meanings: WFCD/warframe-worldstate-parser 7ad785254d27332043ad119413b2bfe1d50b4137
//! (MIT; license in world_event_labels.json and world_cycles.rs). We deliberately omit
//! unconfirmed data (e.g. arbitration), never manufacture a full WarframeStat response.
use nexus_domain::live::iso_timestamp;
use serde_json::{Value, json};
use std::sync::OnceLock;

fn dictionary() -> &'static Value {
    static LABELS: OnceLock<Value> = OnceLock::new();
    LABELS.get_or_init(|| {
        serde_json::from_str(include_str!("world_event_labels.json")).expect("pinned event labels")
    })
}
fn exact(value: &Value, group: &str, field: &str) -> String {
    let Some(key) = value.as_str().filter(|s| !s.is_empty() && s.len() <= 512) else {
        return "—".into();
    };
    dictionary()[group][key][field]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or(key)
        .to_owned()
}
fn lang(value: &Value, field: &str) -> Option<String> {
    let key = value.as_str()?.to_ascii_lowercase();
    dictionary()["language"][key][field]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .map(str::to_owned)
}
fn date(value: &Value) -> Option<String> {
    let ms = value["$date"]["$numberLong"]
        .as_str()?
        .parse::<i64>()
        .ok()?;
    (ms > 0).then(|| iso_timestamp(ms / 1000)).flatten()
}
fn id(row: &Value) -> Option<&str> {
    row["_id"]["$oid"]
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= 64)
}
fn interval(row: &Value) -> Option<(String, String)> {
    let start = date(&row["Activation"])?;
    let end = date(&row["Expiry"])?;
    (start < end).then_some((start, end))
}
fn node(value: &Value) -> String {
    exact(value, "nodes", "value")
}
fn mission(value: &Value) -> String {
    exact(value, "mission", "value")
}
fn name_or_id(value: &Value) -> String {
    lang(value, "value").unwrap_or_else(|| value.as_str().unwrap_or("—").to_owned())
}
fn reward(raw: &Value) -> Value {
    let items = raw["countedItems"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let key = row["ItemType"]
                .as_str()
                .filter(|s| s.starts_with("/Lotus/") && s.len() <= 512)?;
            let count = row["ItemCount"].as_u64().filter(|n| *n > 0)?;
            Some(json!({"uniqueName":key,"type":key,"count":count}))
        })
        .collect::<Vec<_>>();
    json!({"countedItems":items,"credits":raw["credits"].as_u64()})
}
fn fissure(row: &Value, storm: bool) -> Option<Value> {
    let (activation, expiry) = interval(row)?;
    let key = row["Node"].as_str()?;
    let modifier = if storm {
        &row["ActiveMissionTier"]
    } else {
        &row["Modifier"]
    };
    let tier = exact(modifier, "tier", "value");
    let mode = if row["MissionType"].is_string() {
        mission(&row["MissionType"])
    } else {
        dictionary()["nodes"][key]["type"]
            .as_str()
            .unwrap_or("—")
            .to_owned()
    };
    Some(
        json!({"id":id(row)?,"node":node(&row["Node"]),"nodeKey":key,"missionType":mode,"tier":tier,"activation":activation,"expiry":expiry,"isStorm":storm,"isHard":row["Hard"]==true}),
    )
}
fn invasion(row: &Value) -> Option<Value> {
    let key = row["Node"].as_str()?;
    let completed = row["Completed"].as_bool()?;
    let attacker = row["Faction"]
        .as_str()
        .or_else(|| row["DefenderMissionInfo"]["faction"].as_str())?;
    let defender = row["DefenderFaction"]
        .as_str()
        .or_else(|| row["AttackerMissionInfo"]["faction"].as_str())?;
    // WFCD Invasion.ts: signed completed runs, attacker/defender ratio starts at 50%, or 100% for Infested.
    let progress = row["Count"]
        .as_f64()
        .zip(row["Goal"].as_f64())
        .and_then(|(count, goal)| {
            (goal > 0. && count.abs() <= goal)
                .then(|| {
                    (1. + count / goal)
                        * if attacker.eq_ignore_ascii_case("FC_INFESTATION") {
                            100.
                        } else {
                            50.
                        }
                })
                .filter(|n| (0. ..=100.).contains(n))
        });
    Some(
        json!({"id":id(row)?,"node":node(&row["Node"]),"nodeKey":key,"activation":date(&row["Activation"])?,"completed":completed,
        "desc":name_or_id(&row["LocTag"]),"completion":progress,"attacker":{"faction":exact(&json!(attacker),"faction","value"),"reward":reward(&row["AttackerReward"])},
        "defender":{"faction":exact(&json!(defender),"faction","value"),"reward":reward(&row["DefenderReward"])}}),
    )
}
fn sortie(row: &Value, hunt: bool) -> Option<Value> {
    let (activation, expiry) = interval(row)?;
    let missions = row[if hunt { "Missions" } else { "Variants" }].as_array()?;
    let variants = missions.iter().filter_map(|m| {
        let key=m["node"].as_str()?;
        let mut v=json!({"node":node(&m["node"]),"nodeKey":key,"missionType":mission(&m["missionType"])});
        if let Some(modifier)=m["modifierType"].as_str() { v["modifier"]=json!(dictionary()["modifier"][modifier].as_str().unwrap_or(modifier)); }
        Some(v)
    }).collect::<Vec<_>>();
    if variants.is_empty() {
        return None;
    }
    Some(
        json!({"id":id(row)?,"activation":activation,"expiry":expiry,"boss":exact(&row["Boss"],"boss","name"),"variants":variants}),
    )
}
fn alert(row: &Value) -> Option<Value> {
    let (activation, expiry) = interval(row)?;
    let info = &row["MissionInfo"];
    let key = info["location"].as_str()?;
    Some(
        json!({"id":id(row)?,"activation":activation,"expiry":expiry,"mission":{"node":node(&info["location"]),"nodeKey":key,"type":mission(&info["missionType"]),"description":name_or_id(&info["descText"]),"reward":reward(&info["missionReward"])}}),
    )
}
fn nightwave(row: &Value) -> Option<Value> {
    let (activation, expiry) = interval(row)?;
    let tasks = row["ActiveChallenges"].as_array()?;
    let tasks=tasks.iter().filter_map(|task| {
        let (activation,expiry)=interval(task)?;
        let path=task["Challenge"].as_str()?;
        let key=path.rsplit('/').next()?.to_ascii_lowercase();
        let title=lang(&task["Challenge"],"value").unwrap_or_else(||path.to_owned());
        let desc=if key=="seasonweeklybowoffense" {
            // Digital Extremes https://www.warframe.com/en/nightwave (2026-12-26): actual challenge, replacing old [PH].
            "Kill 150 enemies with a Primary Bow.".to_owned()
        } else { lang(&task["Challenge"],"desc").unwrap_or_else(||"[PH]".into()) };
        // Daily / weekly / elite values verified on official Nightwave page; do not infer for new categories.
        let rep=if path.contains("/Daily/") && task["Daily"]==true {Some(1000)} else if path.contains("/WeeklyHard/") {Some(7000)} else if path.contains("/Weekly/") {Some(4500)} else {None};
        Some(json!({"id":key,"activation":activation,"expiry":expiry,"title":title,"desc":desc,"reputation":rep}))
    }).collect::<Vec<_>>();
    Some(json!({"activation":activation,"expiry":expiry,"activeChallenges":tasks}))
}
fn news(row: &Value) -> Option<Value> {
    if row["MobileOnly"] == true {
        return None;
    }
    let messages = row["Messages"].as_array()?;
    let text = |locale| {
        messages
            .iter()
            .find(|m| m["LanguageCode"].as_str() == Some(locale))
            .and_then(|m| m["Message"].as_str())
            .filter(|s| !s.trim().is_empty())
    };
    let title = text("en").map(|s| lang(&json!(s), "value").unwrap_or_else(|| s.to_owned()))?;
    let russian = text("ru")
        .filter(|s| !s.starts_with("/Lotus/Language/"))
        .map(str::to_owned);
    let link = row["Prop"].as_str().filter(|s| !s.is_empty()).or_else(|| {
        row["Links"]
            .as_array()?
            .iter()
            .find(|r| r["LanguageCode"] == "en")?["Link"]
            .as_str()
    })?;
    if !(link.starts_with("https://www.warframe.com/")
        || link.starts_with("https://forums.warframe.com/"))
    {
        return None;
    }
    let image = row["ImageUrl"].as_str().filter(|s| {
        s.starts_with("https://www.warframe.com/")
            || s.starts_with("https://www-static.warframe.com/")
            || s.starts_with("https://cdn.playwarframe.com/")
    });
    Some(
        json!({"id":id(row)?,"message":title,"messageRu":russian,"link":link,"imageLink":image,"date":date(&row["Date"])}),
    )
}
fn list(raw: &Value, key: &str, convert: impl Fn(&Value) -> Option<Value>) -> Option<Vec<Value>> {
    let rows = raw[key].as_array()?;
    if rows.len() > 1024 {
        return None;
    }
    let converted = rows.iter().filter_map(convert).collect::<Vec<_>>();
    (rows.is_empty() || !converted.is_empty()).then_some(converted)
}
/// Exact projection, not a complete replacement for every WarframeStat feature.
/// A missing raw array is not equivalent to a known empty array.
pub fn derive(raw: &Value, source_at: i64) -> Option<Value> {
    let mut result = json!({"timestamp":iso_timestamp(source_at)?,"_nexus_source":"Digital Extremes","_nexus_partial":true});
    let active = list(raw, "ActiveMissions", |row| fissure(row, false));
    let storms = list(raw, "VoidStorms", |row| fissure(row, true));
    // The full fissure set is present only if both authoritative arrays are present.
    if let (Some(mut active), Some(storms)) = (active, storms) {
        active.extend(storms);
        result["fissures"] = json!(active)
    }
    if let Some(rows) = list(raw, "Invasions", invasion) {
        result["invasions"] = json!(rows)
    }
    if let Some(rows) = list(raw, "Alerts", alert) {
        result["alerts"] = json!(rows)
    }
    if let Some(rows) = list(raw, "Sorties", |row| sortie(row, false))
        && rows.len() == 1
    {
        result["sortie"] = rows[0].clone()
    }
    if let Some(rows) = list(raw, "LiteSorties", |row| sortie(row, true))
        && rows.len() == 1
    {
        result["archonHunt"] = rows[0].clone()
    }
    if let Some(n) = nightwave(&raw["SeasonInfo"]) {
        result["nightwave"] = n
    }
    if let Some(mut rows) = list(raw, "Events", news) {
        rows.sort_by_key(|r| std::cmp::Reverse(r["date"].as_str().unwrap_or("").to_owned()));
        result["news"] = json!(rows)
    }
    if let Some(rows) = list(raw, "VoidTraders", |row| {
        let (activation, expiry) = interval(row)?;
        let key = row["Node"].as_str()?;
        Some(
            json!({"id":id(row)?,"activation":activation,"expiry":expiry,"location":node(&row["Node"]),"nodeKey":key}),
        )
    }) && rows.len() == 1
    {
        result["voidTrader"] = rows[0].clone()
    }
    [
        "fissures",
        "invasions",
        "alerts",
        "sortie",
        "archonHunt",
        "nightwave",
        "news",
        "voidTrader",
    ]
    .iter()
    .any(|k| result.get(k).is_some())
    .then_some(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires NEXUS_DE_WORLD_AUDIT public official JSON snapshot"]
    fn current_official_event_catalogue_audit() {
        let file = std::env::var("NEXUS_DE_WORLD_AUDIT").expect("public snapshot path");
        let raw: Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
        let source_at = raw["Time"].as_i64().unwrap();
        let projected = derive(&raw, source_at).unwrap();
        let fissures = projected["fissures"].as_array().unwrap();
        assert_eq!(
            fissures.len(),
            raw["ActiveMissions"].as_array().unwrap().len()
                + raw["VoidStorms"].as_array().unwrap().len()
        );
        assert!(
            fissures
                .iter()
                .all(|r| r["nodeKey"].is_string() && r["tier"].is_string())
        );
        for (src, dst) in [("Invasions", "invasions"), ("Alerts", "alerts")] {
            assert_eq!(
                projected[dst].as_array().unwrap().len(),
                raw[src].as_array().unwrap().len()
            );
        }
        assert_eq!(
            projected["nightwave"]["activeChallenges"]
                .as_array()
                .unwrap()
                .len(),
            raw["SeasonInfo"]["ActiveChallenges"]
                .as_array()
                .unwrap()
                .len()
        );
        println!(
            "official_source_at={source_at} fissures={} storms={} invasions={} alerts={} nightwave={} news={} sortie={} archon_hunt={} trader={}",
            fissures.len(),
            fissures.iter().filter(|r| r["isStorm"] == true).count(),
            projected["invasions"].as_array().unwrap().len(),
            projected["alerts"].as_array().unwrap().len(),
            projected["nightwave"]["activeChallenges"]
                .as_array()
                .unwrap()
                .len(),
            projected["news"].as_array().map_or(0, Vec::len),
            projected["sortie"].is_object(),
            projected["archonHunt"].is_object(),
            projected["voidTrader"].is_object()
        );
    }
    #[test]
    fn direct_projection_preserves_identity_and_omits_unknown_fields() {
        let d = |t: i64| json!({"$date":{"$numberLong":(t*1000).to_string()}});
        let t = 1798268000;
        let raw = json!({"ActiveMissions":[{"_id":{"$oid":"a"},"Node":"SolNode1","MissionType":"MT_CAPTURE","Modifier":"VoidT3","Activation":d(t-20),"Expiry":d(t+600),"Hard":true}],"VoidStorms":[],"Invasions":[{"_id":{"$oid":"b"},"Node":"SolNode1","Faction":"FC_CORPUS","DefenderFaction":"FC_GRINEER","Count":50,"Goal":100,"Completed":false,"Activation":d(t-60),"LocTag":"/Lotus/Language/Menu/CorpusInvasionGeneric","AttackerReward":{"countedItems":[{"ItemType":"/Lotus/Test","ItemCount":2}]}}],"SeasonInfo":{"Activation":d(t-1000),"Expiry":d(t+2000),"ActiveChallenges":[{"Challenge":"/Lotus/Types/Challenges/Seasons/Daily/SeasonDailyKillEnemiesWithSecondary","Activation":d(t-100),"Expiry":d(t+200),"Daily":true}]},"Events":[{"_id":{"$oid":"c"},"Messages":[{"LanguageCode":"en","Message":"Official news"}],"Prop":"https://www.warframe.com/en/news/test","Date":d(t-1)},{"_id":{"$oid":"d"},"Messages":[{"LanguageCode":"en","Message":"External"}],"Prop":"https://example.com"}]});
        let p = derive(&raw, t).unwrap();
        assert_eq!(p["fissures"][0]["nodeKey"], "SolNode1");
        assert_eq!(p["fissures"][0]["tier"], "Neo");
        assert_eq!(p["fissures"][0]["isHard"], true);
        assert_eq!(p["invasions"][0]["completion"], 75.);
        assert_eq!(
            p["invasions"][0]["attacker"]["reward"]["countedItems"][0]["uniqueName"],
            "/Lotus/Test"
        );
        assert_eq!(p["nightwave"]["activeChallenges"][0]["reputation"], 1000);
        assert_eq!(p["news"].as_array().unwrap().len(), 1);
        assert!(p.get("arbitration").is_none());
        assert!(derive(&json!({}), t).is_none());
        let missing = derive(&json!({"ActiveMissions":[],"Invasions":[]}), t).unwrap();
        assert!(missing.get("fissures").is_none());
        assert_eq!(missing["invasions"], json!([]));
    }
}
