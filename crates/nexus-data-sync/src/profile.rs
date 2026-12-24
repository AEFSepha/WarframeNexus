use crate::{
    Database, Event,
    profile_transfer::{self, ImportPreview},
};
use nexus_database::profile::ProfileChange;
use nexus_domain::profile::{Identity, ProfileView};
use std::{path::Path, sync::mpsc};
pub enum ProfileCommand {
    FoundryMatches {
        generation: u64,
        names: Vec<String>,
    },
    PrepareImport {
        generation: u64,
        path: std::path::PathBuf,
    },
    ApplyImport {
        generation: u64,
        preview: Box<ImportPreview>,
    },
    ExportCsv {
        generation: u64,
    },
    Load {
        generation: u64,
    },
    Identity {
        generation: u64,
        id: String,
    },
    Change {
        generation: u64,
        revision: i64,
        change: Box<ProfileChange>,
    },
    Export {
        generation: u64,
    },
}
pub enum ProfileEvent {
    FoundryMatches {
        generation: u64,
        matches: Result<Vec<Identity>, String>,
    },
    Prepared {
        generation: u64,
        preview: Box<ImportPreview>,
    },
    Imported {
        generation: u64,
        view: Box<ProfileView>,
        backup: String,
    },
    View {
        generation: u64,
        view: Box<ProfileView>,
    },
    Identity {
        generation: u64,
        identity: Identity,
    },
    Exported {
        generation: u64,
        path: String,
    },
    Error {
        generation: u64,
        message: String,
    },
}
pub async fn handle(
    db: &Database,
    directory: &Path,
    command: ProfileCommand,
    events: mpsc::Sender<Event>,
) {
    let generation = match &command {
        ProfileCommand::FoundryMatches { generation, .. }
        | ProfileCommand::PrepareImport { generation, .. }
        | ProfileCommand::ApplyImport { generation, .. }
        | ProfileCommand::ExportCsv { generation }
        | ProfileCommand::Load { generation }
        | ProfileCommand::Identity { generation, .. }
        | ProfileCommand::Change { generation, .. }
        | ProfileCommand::Export { generation } => *generation,
    };
    let result = async {
        let event = match command {
            ProfileCommand::FoundryMatches { generation, names } => ProfileEvent::FoundryMatches {
                generation,
                matches: db.foundry_matches(&names).await.map_err(|e| e.to_string()),
            },
            ProfileCommand::PrepareImport { generation, path } => ProfileEvent::Prepared {
                generation,
                preview: Box::new(profile_transfer::prepare(db, &path).await?),
            },
            ProfileCommand::ApplyImport {
                generation,
                preview,
            } => {
                let (view, path) = profile_transfer::apply(db, directory, *preview).await?;
                ProfileEvent::Imported {
                    generation,
                    view: Box::new(view),
                    backup: path.display().to_string(),
                }
            }
            ProfileCommand::ExportCsv { generation } => {
                let profile = db.profile().await?;
                let path =
                    profile_transfer::output_path(&directory.join("exports"), "inventory", "csv")?;
                let csv =
                    nexus_domain::profile_csv::export(&profile).map_err(anyhow::Error::msg)?;
                profile_transfer::write_new(&path, csv.as_bytes())?;
                ProfileEvent::Exported {
                    generation,
                    path: path.display().to_string(),
                }
            }
            ProfileCommand::Identity { generation, id } => ProfileEvent::Identity {
                generation,
                identity: db.profile_identity(&id).await?,
            },
            ProfileCommand::Load { generation } => ProfileEvent::View {
                generation,
                view: Box::new(db.profile_view().await?),
            },
            ProfileCommand::Change {
                generation,
                revision,
                change,
            } => {
                db.change_profile(revision, *change).await?;
                ProfileEvent::View {
                    generation,
                    view: Box::new(db.profile_view().await?),
                }
            }
            ProfileCommand::Export { generation } => {
                let profile = db.profile().await?;
                let folder = directory.join("backups");
                std::fs::create_dir_all(&folder)?;
                let path = profile_transfer::output_path(&folder, "profile", "json")?;
                // create_new avoids overwriting a previous backup of the same revision.
                use std::io::Write;
                let mut file = std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&path)?;
                file.write_all(serde_json::to_string_pretty(&profile)?.as_bytes())?;
                file.sync_all()?;
                ProfileEvent::Exported {
                    generation,
                    path: path.display().to_string(),
                }
            }
        };
        let _ = events.send(Event::Profile(event));
        Ok::<_, anyhow::Error>(())
    }
    .await;
    if let Err(e) = result {
        let _ = events.send(Event::Profile(ProfileEvent::Error {
            generation,
            message: format!("{e:#}"),
        }));
    }
}
