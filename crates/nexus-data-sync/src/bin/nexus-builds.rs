use anyhow::Result;
use nexus_data_sync::{Http, builds::Service};
use nexus_database::Database;
use nexus_domain::builds::Query;
#[tokio::main]
async fn main() -> Result<()> {
    let dir = std::env::args().nth(1).expect("nexus-builds <data-dir>");
    let db = Database::open(&std::path::Path::new(&dir).join("nexus.sqlite3")).await?;
    let s = Service::new(db, Http::new()?);
    let query = Query {
        search: std::env::args().nth(2).unwrap_or_default(),
        ..Default::default()
    };
    let p = s.list(&query, false).await?;
    println!(
        "Arsenyx: {} total; page {}; fetched {}",
        p.data.total, p.data.page, p.fetched_at
    );
    for b in p.data.builds {
        println!(
            "{} | {} | {} | {} | {}",
            b.created, b.updated, b.item_name, b.title, b.slug
        );
    }
    Ok(())
}
