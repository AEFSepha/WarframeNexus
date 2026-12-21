use anyhow::{Context, Result};
use nexus_database::Database;
use std::path::Path;
#[tokio::main]
async fn main() -> Result<()> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let directory = args
        .first()
        .context("Usage: nexus-profile <data-dir> inspect|mastery|preview <file>|export <file>|export-csv <file>|import <file>")?;
    let db = Database::open(&Path::new(directory).join("nexus.sqlite3")).await?;
    let profile = db.profile().await?;
    match args.get(1).map(String::as_str).unwrap_or("inspect") {
        "export" => {
            let path = args.get(2).context("Укажите файл экспорта")?;
            use std::io::Write;
            let mut file = std::fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(path)?;
            file.write_all(serde_json::to_string_pretty(&profile)?.as_bytes())?;
            file.sync_all()?;
            println!("Exported revision {} to {path}", profile.revision);
        }
        "preview" => {
            let path = args.get(2).context("Укажите CSV или JSON")?;
            let p = nexus_data_sync::profile_transfer::prepare(&db, Path::new(path)).await?;
            println!(
                "Revision {}; new {}, changed {}, unchanged {}, untouched {}; new goals {}, duplicate goals {}",
                p.revision,
                p.added,
                p.changed,
                p.unchanged,
                p.untouched,
                p.new_goals,
                p.skipped_goals
            );
            for row in &p.rows {
                println!(
                    "{} rank {}: {:?} -> {}",
                    row.after.item_id,
                    row.after.rank,
                    row.before.as_ref().map(|b| b.quantity),
                    row.after.quantity
                );
            }
        }
        "import" => {
            let path = args.get(2).context("Укажите CSV или JSON")?;
            let preview = nexus_data_sync::profile_transfer::prepare(&db, Path::new(path)).await?;
            let (_, backup) =
                nexus_data_sync::profile_transfer::apply(&db, Path::new(directory), preview)
                    .await?;
            println!("Merged import; backup: {}", backup.display());
        }
        "export-csv" => {
            let path = args.get(2).context("Укажите CSV-файл экспорта")?;
            let csv = nexus_domain::profile_csv::export(&profile).map_err(anyhow::Error::msg)?;
            nexus_data_sync::profile_transfer::write_new(Path::new(path), csv.as_bytes())?;
            println!("Exported inventory CSV: {path}");
        }
        "mastery" => {
            let view = db.profile_view().await?;
            let m = view.profile.mastery.as_ref().unwrap();
            println!(
                "Mastery revision {}; {} items; earned {}, maximum {}, owned remaining {}; passed {}, extra XP {}",
                view.profile.revision,
                view.mastery.entries.len(),
                view.mastery.earned,
                view.mastery.maximum,
                view.mastery.owned_remaining,
                nexus_domain::mastery::rank_name(m.passed_rank),
                m.extra_xp
            );
            for (category, c) in &view.mastery.categories {
                println!(
                    "{category}: {}/{} mastered, {}/{} XP",
                    c.mastered, c.total, c.earned, c.maximum
                );
            }
            for e in view
                .mastery
                .entries
                .iter()
                .filter(|e| e.earned > 0 || e.manual)
            {
                println!(
                    "{}: rank {}/{}, {} XP, gilded {}, manual {}",
                    e.item.identity.name, e.rank, e.item.max_rank, e.earned, e.gilded, e.manual
                );
            }
            for warning in &view.mastery.warnings {
                println!("Warning: {warning}");
            }
        }
        "inspect" => {
            let view = db.profile_view().await?;
            println!(
                "Profile revision {}; {} inventory variants, {} goals; {} active plans",
                view.profile.revision,
                view.profile.inventory.len(),
                view.profile.goals.len(),
                view.plan.goals.len()
            );
            for goal in &view.plan.goals {
                println!(
                    "Goal {}: {} x{}; {} dependency rows; issues {:?}",
                    goal.goal.id,
                    goal.goal.item_id,
                    goal.goal.quantity,
                    goal.needs.len(),
                    goal.issues
                );
            }
            for (id, n) in &view.plan.missing {
                println!("Missing {id}: {n}");
            }
        }
        _ => anyhow::bail!("Unknown command"),
    }
    Ok(())
}
