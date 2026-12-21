use anyhow::Result;
use nexus_data_sync::{Http, synchronize};
use nexus_database::Database;

#[tokio::main]
async fn main() -> Result<()> {
    let folder = std::env::args()
        .nth(1)
        .unwrap_or_else(|| ".local/core-smoke".into());
    std::fs::create_dir_all(&folder)?;
    let db = Database::open(&std::path::Path::new(&folder).join("nexus.sqlite3")).await?;
    let stats = if std::env::args().any(|a| a == "--cached") {
        db.stats().await?
    } else {
        synchronize(&db, &Http::new()?, |s| println!("{s}")).await?
    };
    println!("Saved {} real items", stats.count);
    for query in ["excalibur", "экскалибур", "висп прайм", "orokin cell"] {
        let found = db.search(query, "", 0).await?;
        anyhow::ensure!(!found.is_empty(), "Search failed: {query}");
        println!("{query} -> {} ({})", found[0].name, found[0].name_ru);
    }
    Ok(())
}
