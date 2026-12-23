use crate::{Database, Event, live::now};
use nexus_domain::{catalog::CatalogItem, editor::Draft};
use std::sync::mpsc;
pub enum EditorCommand {
    Items {
        generation: u64,
        query: String,
        category: String,
    },
    Image {
        generation: u64,
        id: String,
        name: String,
    },
    Open {
        generation: u64,
        item_id: String,
    },
    List {
        generation: u64,
    },
    Save {
        generation: u64,
        epoch: u64,
        draft: Box<Draft>,
    },
    Delete {
        generation: u64,
        id: String,
        revision: u64,
    },
}
pub enum EditorEvent {
    Items {
        generation: u64,
        items: Vec<CatalogItem>,
    },
    Image {
        generation: u64,
        id: String,
        path: std::path::PathBuf,
    },
    Open {
        generation: u64,
        item: Box<CatalogItem>,
        mods: Vec<CatalogItem>,
    },
    List {
        generation: u64,
        builds: Vec<Draft>,
    },
    Saved {
        generation: u64,
        epoch: u64,
        draft: Box<Draft>,
    },
    Deleted {
        generation: u64,
        id: String,
    },
    Error {
        generation: u64,
        operation: &'static str,
        message: String,
    },
}
pub async fn handle(db: &Database, command: EditorCommand, events: mpsc::Sender<Event>) {
    let (generation, operation) = match &command {
        EditorCommand::Items { generation, .. } => (*generation, "items"),
        EditorCommand::Image { .. } => return,
        EditorCommand::Open { generation, .. } => (*generation, "open"),
        EditorCommand::List { generation } => (*generation, "list"),
        EditorCommand::Save { generation, .. } => (*generation, "save"),
        EditorCommand::Delete { generation, .. } => (*generation, "delete"),
    };
    let result = async {
        Ok::<_, anyhow::Error>(match command {
            EditorCommand::Items {
                generation,
                query,
                category,
            } => EditorEvent::Items {
                generation,
                items: if query.trim().is_empty() && category.is_empty() {
                    Vec::new()
                } else {
                    db.search(&query, &category, 0)
                        .await?
                        .into_iter()
                        .filter(|i| nexus_domain::editor::category(i) != "unsupported")
                        .take(48)
                        .collect()
                },
            },
            EditorCommand::Image { .. } => unreachable!(),
            EditorCommand::Open {
                generation,
                item_id,
            } => EditorEvent::Open {
                generation,
                item: Box::new(db.item(&item_id).await?),
                mods: db.editor_mods().await?,
            },
            EditorCommand::List { generation } => EditorEvent::List {
                generation,
                builds: db.local_builds().await?,
            },
            EditorCommand::Save {
                generation,
                epoch,
                draft,
            } => EditorEvent::Saved {
                generation,
                epoch,
                draft: Box::new(db.save_build(&draft, now()).await?),
            },
            EditorCommand::Delete {
                generation,
                id,
                revision,
            } => {
                db.delete_build(&id, revision).await?;
                EditorEvent::Deleted { generation, id }
            }
        })
    }
    .await;
    let event = result.unwrap_or_else(|e| EditorEvent::Error {
        generation,
        operation,
        message: format!("{e:#}"),
    });
    let _ = events.send(Event::Editor(event));
}
