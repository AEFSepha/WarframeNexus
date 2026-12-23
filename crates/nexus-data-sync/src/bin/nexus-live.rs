use anyhow::{Context, Result, ensure};
use nexus_data_sync::{
    Event, Http,
    live::{LiveCommand, LiveEvent, Service},
};
use nexus_database::Database;
use nexus_domain::{
    at_least_one,
    live::{MarketItem, Order, Snapshot, summarize},
    relic::rewards,
};
use serde_json::Value;

#[tokio::main]
async fn main() -> Result<()> {
    let folder = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/release/data".into());
    let db = Database::open(&std::path::Path::new(&folder).join("nexus.sqlite3")).await?;
    if std::env::args().any(|a| a == "--cycles-only") {
        let source = nexus_data_sync::live::world_cycles::fetch(
            &Http::new()?,
            nexus_data_sync::live::world_cycles::URL,
        )
        .await?;
        println!(
            "DE cycle source {}; {} cycles",
            source.source_at,
            source.cycles.len()
        );
        for (key, cycle) in &source.cycles {
            println!("{key}: {} until {}", cycle.state, cycle.expires_at);
        }
        return Ok(());
    }
    if std::env::args().any(|a| a == "--world-only") {
        let language = if std::env::args().any(|a| a == "--english") {
            "en"
        } else {
            "ru"
        };
        let service = Service::new(db, Http::new()?);
        let (sender, receiver) = std::sync::mpsc::channel();
        service
            .handle(
                LiveCommand::World {
                    force: true,
                    language,
                },
                sender,
            )
            .await;
        let mut world = None;
        for event in receiver.try_iter() {
            match event {
                Event::Live(LiveEvent::WorldCycles { snapshot, error }) => {
                    if let Some(snapshot) = snapshot {
                        println!(
                            "DE cycle source {}; {} cycles",
                            snapshot.data.source_at,
                            snapshot.data.cycles.len()
                        );
                        for (key, cycle) in &snapshot.data.cycles {
                            println!("{key}: {} until {}", cycle.state, cycle.expires_at);
                        }
                    }
                    if let Some(error) = error {
                        eprintln!("DE cycle fallback: {error}");
                    }
                }
                Event::Live(LiveEvent::Error { message, .. }) => anyhow::bail!(message),
                Event::Live(LiveEvent::World { snapshot, .. }) => world = Some(snapshot),
                _ => {}
            }
        }
        let world = world.context("Worldstate was not loaded")?;
        println!(
            "Worldstate {language}: source {}, {} fissures; fetched {}",
            world.data["timestamp"],
            world.data["fissures"]
                .as_array()
                .context("missing fissures")?
                .len(),
            world.fetched_at
        );
        return Ok(());
    }
    if !std::env::args().any(|a| a == "--cached") {
        let service = Service::new(db.clone(), Http::new()?);
        let (sender, receiver) = std::sync::mpsc::channel();
        service
            .handle(LiveCommand::Manifest { force: true }, sender.clone())
            .await;
        service
            .handle(
                LiveCommand::World {
                    force: true,
                    language: "ru",
                },
                sender.clone(),
            )
            .await;
        let item = db
            .market_search("wisp prime set", 0)
            .await?
            .into_iter()
            .find(|i| i.slug == "wisp_prime_set")
            .context("Wisp Prime Set not found")?;
        service
            .handle(
                LiveCommand::Orders {
                    generation: 1,
                    item: Box::new(item),
                    platform: "pc".into(),
                    crossplay: false,
                    force: true,
                },
                sender,
            )
            .await;
        for event in receiver.try_iter() {
            if let Event::Live(LiveEvent::Error { message, .. }) = event {
                anyhow::bail!(message);
            }
        }
    }
    let items = db.market_search("wisp prime set", 0).await?;
    let item: &MarketItem = items
        .iter()
        .find(|i| i.slug == "wisp_prime_set")
        .context("missing manifest")?;
    let mapping = db
        .market_for_item("/Lotus/Powersuits/Wisp/WispPrime")
        .await?
        .context("missing WFCD link")?;
    ensure!(mapping.id == item.id, "wrong gameRef mapping");
    let orders: Snapshot<Vec<Order>> = db
        .cached(&format!("orders:{}:pc:false", item.id))
        .await?
        .context("missing orders cache")?;
    let online: Vec<_> = orders
        .data
        .iter()
        .filter(|o| o.visible && matches!(o.user.status.as_str(), "online" | "ingame"))
        .collect();
    println!(
        "Market manifest and WFCD gameRef: OK; {} orders, {} online; {:?}",
        orders.data.len(),
        online.len(),
        summarize(&online)
    );
    let world: Snapshot<Value> = db
        .cached("world:pc")
        .await?
        .context("missing world cache")?;
    println!(
        "World source time {}; {} fissures in source",
        world.data["timestamp"],
        world.data["fissures"]
            .as_array()
            .context("missing fissures")?
            .len()
    );
    let relic = db
        .search("Lith A1 Intact", "Relics", 0)
        .await?
        .into_iter()
        .find(|i| i.name == "Lith A1 Intact")
        .context("missing relic")?;
    let family = db.relic_family(&relic.id).await?;
    for (quality, p) in [("Intact", 0.02), ("Radiant", 0.1)] {
        let item = family
            .iter()
            .find(|i| i.name.ends_with(quality))
            .context("missing refinement")?;
        let reward = rewards(item)
            .map_err(anyhow::Error::msg)?
            .into_iter()
            .find(|r| r.name == "Akstiletto Prime Blueprint")
            .context("missing reward")?;
        ensure!(
            (reward.chance - p).abs() < 1e-10,
            "wrong real reward probability"
        );
        println!(
            "{}: {} => {:.4}% for four players",
            item.name,
            reward.name,
            at_least_one(&[reward.chance; 4]).unwrap() * 100.
        );
    }
    println!(
        "Live Core validation passed{}.",
        if std::env::args().any(|a| a == "--cached") {
            " without HTTP"
        } else {
            ""
        }
    );
    Ok(())
}
