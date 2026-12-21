use anyhow::{Context, Result, ensure};
use nexus_data_sync::{
    Event, Http,
    live::{LiveCommand, LiveEvent, Service, now},
};
use nexus_database::Database;
use nexus_domain::{
    at_least_one,
    relic::{PriceMethod, best_reward_ev, rewards},
};
use std::collections::HashMap;
#[tokio::main]
async fn main() -> Result<()> {
    let folder = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/release/data".into());
    let db = Database::open(&std::path::Path::new(&folder).join("nexus.sqlite3")).await?;
    let mut rows = Vec::new();
    for name in [
        "Lith A1 Intact",
        "Lith A1 Radiant",
        "Lith B1 Intact",
        "Lith B1 Radiant",
    ] {
        let item = db
            .search(name, "Relics", 0)
            .await?
            .into_iter()
            .find(|r| r.name == name)
            .context(format!("missing {name}"))?;
        rows.push(rewards(&item).map_err(anyhow::Error::msg)?);
    }
    let service = Service::new(db, Http::new()?);
    let (sender, receiver) = std::sync::mpsc::channel();
    service
        .handle(
            LiveCommand::RewardPrices {
                generation: 1,
                rewards: rows.iter().flatten().cloned().collect(),
                platform: "pc".into(),
                crossplay: false,
                method: PriceMethod::MedianSell,
                force: true,
            },
            sender,
        )
        .await;
    let mut quotes = HashMap::new();
    for event in receiver.try_iter() {
        if let Event::Live(LiveEvent::RewardPrice { quote, .. }) = event {
            quotes.insert(quote.id.clone(), quote);
        }
    }
    for q in quotes.values() {
        println!(
            "{}: {:?} platinum; {} orders; time {:?}; {:?}",
            q.id, q.platinum, q.count, q.fetched_at, q.error
        );
    }
    ensure!(
        quotes
            .values()
            .any(|q| q.platinum.is_some_and(|p| p > 0.)
                && q.fetched_at.is_some_and(|t| now() - t < 120)),
        "No real prices loaded"
    );
    for (ducats, label) in [(false, "platinum"), (true, "ducats")] {
        let distributions = rows
            .iter()
            .map(|row| {
                row.iter()
                    .map(|r| {
                        (
                            r.chance,
                            quotes
                                .get(&r.id)
                                .and_then(|q| if ducats { q.ducats } else { q.platinum }),
                        )
                    })
                    .collect()
            })
            .collect::<Vec<Vec<_>>>();
        println!(
            "Mixed squad EV {label}: {:?}",
            best_reward_ev(&distributions).map_err(anyhow::Error::msg)?
        );
    }
    let target = rows[0]
        .iter()
        .find(|r| r.name == "Akstiletto Prime Blueprint")
        .context("missing target")?;
    let p = rows
        .iter()
        .map(|r| {
            r.iter()
                .filter(|r| r.id == target.id)
                .map(|r| r.chance)
                .sum()
        })
        .collect::<Vec<_>>();
    ensure!(
        (at_least_one(&p).unwrap() - 0.118).abs() < 1e-10,
        "mixed target chance mismatch"
    );
    println!(
        "Mixed target {}: {:?} => 11.8%; live EV validation passed",
        target.name, p
    );
    Ok(())
}
