//! Independent cycle and Varzia fallback from the public Digital Extremes worldstate.
//! Timing rules follow the MIT-licensed WFCD worldstate parser (see license below).
//! Partial official event projection remains source-labelled and omits unconfirmed fields.
use super::{Http, now};
use anyhow::{Context, Result, ensure};
use nexus_domain::{live::timestamp, prime_vault::Rotation};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::BTreeMap, time::Duration};

pub const URL: &str = "https://api.warframe.com/cdn/worldState.php";
pub const CACHE_KEY: &str = "world:cycles:de";
pub const KEYS: [&str; 6] = [
    "earthCycle",
    "cetusCycle",
    "vallisCycle",
    "cambionCycle",
    "zarimanCycle",
    "duviriCycle",
];
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Cycle {
    pub state: String,
    pub expires_at: i64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CycleSnapshot {
    pub source_at: i64,
    pub cycles: BTreeMap<String, Cycle>,
    #[serde(default)]
    pub prime_rotation: Option<Rotation>,
    #[serde(default)]
    pub world_events: Option<Value>,
}
impl CycleSnapshot {
    pub fn fresh(&self, current: i64) -> bool {
        current >= self.source_at.saturating_sub(60)
            && current.saturating_sub(self.source_at) <= 660
    }
}
/// Use primary data if its snapshot is timely and its phase has not ended.
pub fn usable_primary(data: &Value, key: &str, fetched_at: i64, current: i64) -> bool {
    data["timestamp"]
        .as_str()
        .and_then(timestamp)
        .is_some_and(|t| {
            fetched_at.saturating_sub(t) <= 180
                && t <= fetched_at.saturating_add(60)
                && t <= current.saturating_add(60)
                && fetched_at <= current.saturating_add(60)
                && current.saturating_sub(t) <= 660
                && current.saturating_sub(fetched_at) <= 660
        })
        && data[key]["state"].as_str().is_some_and(|s| !s.is_empty())
        && data[key]["expiry"]
            .as_str()
            .and_then(timestamp)
            .is_some_and(|e| e > current)
}
pub fn needs_fallback(data: &Value, fetched_at: i64, current: i64) -> bool {
    KEYS.iter()
        .any(|key| !usable_primary(data, key, fetched_at, current))
        || !Rotation::from_wfcd(data, fetched_at).is_some_and(|r| r.current(current))
}

fn bounty_end_ms(raw: &Value, tag: &str) -> Option<i64> {
    let rows = raw["SyndicateMissions"].as_array()?;
    let mut matching = rows.iter().filter(|v| v["Tag"].as_str() == Some(tag));
    let row = matching.next()?;
    if matching.next().is_some() {
        return None;
    }
    let end = row["Expiry"]["$date"]["$numberLong"]
        .as_str()?
        .parse::<i64>()
        .ok()?;
    let start = row["Activation"]["$date"]["$numberLong"]
        .as_str()?
        .parse::<i64>()
        .ok()?;
    (end > start && end.saturating_sub(start) <= 9_100_000).then_some(end)
}

/// The DE server timestamp bounds use of schedule calculations. Missing/invalid
/// bounties omit affected cycles; known UTC schedules are calculated from UTC.
pub fn derive(raw: &Value, current: i64) -> Result<CycleSnapshot> {
    let source_at = raw["Time"].as_i64().context("missing DE Worldstate Time")?;
    ensure!(
        (current.saturating_sub(180)..=current.saturating_add(60)).contains(&source_at),
        "DE Worldstate timestamp is stale or in the future"
    );
    let prime_rotation = Rotation::from_de_worldstate(raw, current);
    let world_events = super::world_events::derive(raw, source_at);
    ensure!(
        raw["BuildLabel"].is_string()
            && (raw["SyndicateMissions"].is_array()
                || prime_rotation.is_some()
                || world_events.is_some()),
        "invalid DE Worldstate shape"
    );
    // Use the time at which this response was obtained, bounded by the game server clock above.
    let t = current;
    let mut cycles = BTreeMap::new();
    let mut insert = |key: &str, state: &str, expires_at: i64| {
        if expires_at > t {
            cycles.insert(
                key.to_owned(),
                Cycle {
                    state: state.into(),
                    expires_at,
                },
            );
        }
    };
    let earth = t.rem_euclid(28_800);
    insert(
        "earthCycle",
        if earth < 14_400 { "day" } else { "night" },
        t + 14_400 - earth.rem_euclid(14_400),
    );
    // WFCD VallisCycle currently anchors the 26m40s loop at 2026-02-04 19:46:48 UTC.
    let vallis_anchor = timestamp("2026-02-04T19:46:48Z").expect("valid UTC anchor");
    let vallis = (t - vallis_anchor).rem_euclid(1_600);
    if vallis < 400 {
        insert("vallisCycle", "warm", t + 400 - vallis);
    } else {
        insert("vallisCycle", "cold", t + 1_600 - vallis);
    }
    // WFCD DuviriCycle: five consecutive two-hour phases with 52-second epoch offset.
    let duviri = (t - 52).rem_euclid(36_000);
    let phase = ["sorrow", "fear", "joy", "anger", "envy"][(duviri / 7_200) as usize];
    insert("duviriCycle", phase, t + 7_200 - duviri.rem_euclid(7_200));
    // WFCD takes Cetus bounty expiry as the common Cetus/Cambion/Zariman anchor.
    // Keep DE's actual second (rather than rounding away up to a minute).
    if let Some(end_ms) = bounty_end_ms(raw, "CetusSyndicate") {
        let end = end_ms / 1000;
        let remaining = end.saturating_sub(t);
        if (1..=9_000).contains(&remaining) {
            let day = remaining > 3_000;
            let phase_end = if day { end - 3_000 } else { end };
            insert("cetusCycle", if day { "day" } else { "night" }, phase_end);
            insert("cambionCycle", if day { "fass" } else { "vome" }, phase_end);
            let phase_delta =
                (end_ms.saturating_sub(5_000) - 1_655_182_800_000).rem_euclid(18_000_000);
            insert(
                "zarimanCycle",
                if 18_000_000 - phase_delta > 9_000_000 {
                    "corpus"
                } else {
                    "grineer"
                },
                end,
            );
        }
    }
    Ok(CycleSnapshot {
        source_at,
        cycles,
        prime_rotation,
        world_events,
    })
}

pub async fn fetch(http: &Http, url: &str) -> Result<CycleSnapshot> {
    tokio::time::timeout(Duration::from_secs(8), async {
        let mut response = http
            .client
            .get(url)
            .header("Accept", "application/json")
            .send()
            .await?
            .error_for_status()?;
        const MAX: usize = 8 * 1024 * 1024;
        ensure!(
            response.content_length().unwrap_or(0) <= MAX as u64,
            "DE Worldstate response too large"
        );
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await? {
            ensure!(
                bytes.len() + chunk.len() <= MAX,
                "DE Worldstate response too large"
            );
            bytes.extend_from_slice(&chunk);
        }
        derive(&serde_json::from_slice(&bytes)?, now())
    })
    .await
    .context("DE Worldstate cycle request timed out")?
}

// Source: https://github.com/WFCD/warframe-worldstate-parser/tree/master/lib/models
// MIT License, Copyright (c) 2016 Matej Voboril.
// Permission is hereby granted, free of charge, to any person obtaining a copy
// of this software and associated documentation files (the "Software"), to deal
// in the Software without restriction, including without limitation the rights
// to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
// copies of the Software, and to permit persons to whom the Software is
// furnished to do so, subject to the following conditions:
// The above copyright notice and this permission notice shall be included in all
// copies or substantial portions of the Software.
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
// IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
// FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
// AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
// LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
// OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
// SOFTWARE.

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn actual_de_shape_and_cycle_values_match_schedule() {
        let t = 1_798_013_285; // 2026-12-23 08:08:05 UTC
        let raw = serde_json::json!({"Time":1798013276,"BuildLabel":"test","SyndicateMissions":[{"Tag":"CetusSyndicate","Activation":{"$date":{"$numberLong":"1798012881964"}},"Expiry":{"$date":{"$numberLong":"1798021880838"}}}]});
        let snap = derive(&raw, t).unwrap();
        assert_eq!(snap.cycles["earthCycle"].state, "day");
        assert_eq!(snap.cycles["earthCycle"].expires_at, 1798027200);
        assert_eq!(snap.cycles["cetusCycle"].state, "day");
        assert_eq!(snap.cycles["cetusCycle"].expires_at, 1798018880);
        assert_eq!(snap.cycles["cambionCycle"].state, "fass");
        assert_eq!(snap.cycles["zarimanCycle"].state, "grineer");
        assert_eq!(snap.cycles["zarimanCycle"].expires_at, 1798021880);
        assert_eq!(snap.cycles["vallisCycle"].state, "cold");
        assert!(derive(&raw, t + 500).is_err());
        let mut no_bounty = raw;
        no_bounty["SyndicateMissions"] = serde_json::json!([]);
        assert!(
            !derive(&no_bounty, t)
                .unwrap()
                .cycles
                .contains_key("cetusCycle")
        );
    }
    #[test]
    fn valid_varzia_survives_missing_cycle_anchors_and_old_cache_decodes() {
        let t = 1_798_267_200_i64;
        let date = |s: i64| serde_json::json!({"$date":{"$numberLong":(s*1000).to_string()}});
        let raw = serde_json::json!({"Time":t,"BuildLabel":"test","PrimeVaultTraders":[{"Node":"TradeHUB1","Activation":date(t-60),"Expiry":date(t+3600),"Manifest":[{"ItemType":"/Lotus/StoreItems/Powersuits/Wraith/SevagothPrime","PrimePrice":3}]}]});
        let snapshot = derive(&raw, t).unwrap();
        assert!(snapshot.prime_rotation.as_ref().unwrap().current(t));
        assert!(!snapshot.cycles.contains_key("cetusCycle"));
        let old: CycleSnapshot =
            serde_json::from_value(serde_json::json!({"source_at":t,"cycles":{}})).unwrap();
        assert!(old.prime_rotation.is_none());
        assert!(derive(&raw, t + 500).is_err());
    }
    #[test]
    fn primary_requires_fresh_source_and_live_expiry() {
        let t = timestamp("2026-12-23T08:08:05Z").unwrap();
        let raw = serde_json::json!({"timestamp":"2026-12-23T08:08:00Z","earthCycle":{"state":"day","expiry":"2026-12-23T12:00:00Z"}});
        assert!(usable_primary(&raw, "earthCycle", t, t));
        assert!(!usable_primary(&raw, "earthCycle", t + 200, t + 200));
        assert!(needs_fallback(&raw, t, t));
    }
}
