//! A manual planning ledger; never controls or consumes in-game inventory.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Material {
    pub id: String,
    pub name: String,
    pub quantity: u64,
    pub consumed: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Job {
    pub id: String,
    pub item_id: String,
    pub name: String,
    pub output: u64,
    pub seconds: u64,
    #[serde(default)]
    pub manual_duration: bool,
    pub materials: Vec<Material>,
    pub state: String,
    pub started_at: Option<i64>,
    pub ends_at: Option<i64>,
    pub finished_at: Option<i64>,
}
impl Job {
    pub fn ready(&self, now: i64) -> bool {
        self.state == "running" && self.ends_at.is_some_and(|t| t <= now)
    }
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.id.is_empty()
            || self.id.len() > 128
            || self.item_id.is_empty()
            || self.item_id.len() > 1024
            || self.name.len() > 4096
            || self.output == 0
            || self.output > 1_000_000
            || self.seconds == 0
            || self.seconds > 31_536_000
            || self.materials.is_empty()
            || self.materials.len() > 1000
        {
            return Err("Неверная запись кузницы");
        }
        if self.materials.iter().any(|m| {
            m.id.is_empty()
                || m.id.len() > 1024
                || m.name.len() > 4096
                || m.quantity == 0
                || m.quantity > 1_000_000_000_000
        }) {
            return Err("Неверные материалы кузницы");
        }
        let times = match self.state.as_str() {
            "planned" => {
                self.started_at.is_none() && self.ends_at.is_none() && self.finished_at.is_none()
            }
            "running" | "completed" => {
                self.started_at
                    .zip(self.ends_at)
                    .is_some_and(|(s, e)| s > 0 && e.checked_sub(s) == Some(self.seconds as i64))
                    && if self.state == "completed" {
                        self.finished_at
                            .zip(self.ends_at)
                            .is_some_and(|(f, e)| f >= e)
                    } else {
                        self.finished_at.is_none()
                    }
            }
            "cancelled" => {
                self.finished_at.is_some_and(|t| t > 0)
                    && match (self.started_at, self.ends_at) {
                        (None, None) => true,
                        (Some(s), Some(e)) => {
                            s > 0
                                && e.checked_sub(s) == Some(self.seconds as i64)
                                && self.finished_at.is_some_and(|f| f >= s)
                        }
                        _ => false,
                    }
            }
            _ => false,
        };
        if !times {
            return Err("Неверные состояние или время кузницы");
        }
        Ok(())
    }
    pub fn transition(&mut self, action: &str, now: i64) -> Result<(), &'static str> {
        self.validate()?;
        if now <= 0 {
            return Err("Неверное время");
        }
        match (self.state.as_str(), action) {
            ("planned", "start") => {
                self.started_at = Some(now);
                self.ends_at = Some(
                    now.checked_add(self.seconds as i64)
                        .ok_or("Переполнение времени")?,
                );
                self.state = "running".into();
            }
            ("running", "complete") if self.ready(now) => {
                self.state = "completed".into();
                self.finished_at = Some(now);
            }
            ("planned" | "running", "cancel") if self.started_at.is_none_or(|s| now >= s) => {
                self.state = "cancelled".into();
                self.finished_at = Some(now);
            }
            _ => return Err("Этот переход кузницы сейчас недоступен"),
        }
        Ok(())
    }
}
/// Only planned batches need future resources; reusable requirements use max, not sum.
pub fn requirements(jobs: &[Job]) -> BTreeMap<String, (String, u64)> {
    let mut consumed = BTreeMap::<String, (String, u64)>::new();
    let mut reusable = BTreeMap::<String, (String, u64)>::new();
    for j in jobs.iter().filter(|j| j.state == "planned") {
        for m in &j.materials {
            let map = if m.consumed {
                &mut consumed
            } else {
                &mut reusable
            };
            let entry = map.entry(m.id.clone()).or_insert((m.name.clone(), 0));
            entry.1 = if m.consumed {
                entry.1.saturating_add(m.quantity)
            } else {
                entry.1.max(m.quantity)
            };
        }
    }
    for (id, (name, q)) in reusable {
        let e = consumed.entry(id).or_insert((name, 0));
        e.1 = e.1.saturating_add(q);
    }
    consumed
}
pub fn utc(timestamp: i64) -> String {
    time::OffsetDateTime::from_unix_timestamp(timestamp)
        .ok()
        .and_then(|t| {
            t.format(&time::format_description::well_known::Rfc3339)
                .ok()
        })
        .unwrap_or_else(|| "Неверная дата".into())
}
#[cfg(test)]
mod tests {
    use super::*;
    pub fn job() -> Job {
        Job {
            id: "job".into(),
            item_id: "item".into(),
            name: "Item".into(),
            output: 10,
            seconds: 60,
            manual_duration: false,
            materials: vec![
                Material {
                    id: "ore".into(),
                    name: "Ore".into(),
                    quantity: 2,
                    consumed: true,
                },
                Material {
                    id: "bp".into(),
                    name: "Blueprint".into(),
                    quantity: 1,
                    consumed: false,
                },
            ],
            state: "planned".into(),
            started_at: None,
            ends_at: None,
            finished_at: None,
        }
    }
    #[test]
    fn timers_boundaries_and_transitions() {
        let mut j = job();
        assert!(j.transition("complete", 100).is_err());
        j.transition("start", 100).unwrap();
        assert!(!j.ready(159));
        assert!(j.ready(160));
        assert!(j.transition("complete", 159).is_err());
        assert!(j.transition("start", 160).is_err());
        let json = serde_json::to_string(&j).unwrap();
        let mut restored: Job = serde_json::from_str(&json).unwrap();
        assert!(restored.ready(999));
        restored.transition("complete", 999).unwrap();
        assert!(!restored.ready(1000));
        assert!(restored.transition("start", 1000).is_err());
        restored.validate().unwrap();
        let mut bad = job();
        bad.ends_at = Some(5);
        assert!(bad.validate().is_err());
    }
    #[test]
    fn batches_and_reusable_resources() {
        let a = job();
        let mut b = job();
        b.id = "other".into();
        let r = requirements(&[a.clone(), b.clone()]);
        assert_eq!(r["ore"].1, 4);
        assert_eq!(r["bp"].1, 1);
        b.transition("start", 10).unwrap();
        assert_eq!(requirements(&[a, b])["ore"].1, 2);
    }
}
