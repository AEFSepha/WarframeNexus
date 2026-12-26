use crate::{Database, Event, Http, live::now};
use anyhow::{Result, ensure};
use nexus_domain::{
    builds::{self, Detail, Page, Query},
    catalog::CatalogItem,
    live::Snapshot,
};
use serde::{Serialize, de::DeserializeOwned};
use std::{
    path::PathBuf,
    sync::{Arc, mpsc},
    time::Duration,
};
use tokio::sync::Mutex;
pub enum BuildCommand {
    List {
        generation: u64,
        query: Query,
        force: bool,
    },
    Detail {
        generation: u64,
        slug: String,
        force: bool,
    },
    Items {
        generation: u64,
        query: String,
    },
}
pub enum BuildEvent {
    CatalogComplete {
        generation: u64,
        slug: String,
        item: Option<Box<CatalogItem>>,
    },
    Asset {
        generation: u64,
        slug: String,
        id: String,
        name: String,
        path: Option<PathBuf>,
        data: serde_json::Value,
    },
    List {
        generation: u64,
        query: Query,
        snapshot: Snapshot<Page>,
        warning: Option<String>,
    },
    Detail {
        generation: u64,
        snapshot: Box<Snapshot<Detail>>,
        warning: Option<String>,
    },
    Items {
        generation: u64,
        items: Vec<CatalogItem>,
    },
    Error {
        generation: u64,
        operation: &'static str,
        message: String,
    },
}
#[derive(Clone)]
pub struct Service {
    db: Database,
    http: Http,
    next: Arc<Mutex<tokio::time::Instant>>,
    image_directory: Option<PathBuf>,
}
pub fn list_url(query: &Query) -> Result<String> {
    ensure!(query.validate(), "Неверные фильтры билдов");
    let mut u = reqwest::Url::parse("https://api.arsenyx.com/builds")?;
    {
        let mut p = u.query_pairs_mut();
        p.append_pair("sort", query.sort.key())
            .append_pair("page", &query.page.to_string())
            .append_pair("limit", "24");
        if !query.search.is_empty() {
            p.append_pair("q", &query.search);
        }
        if !query.category.is_empty() {
            p.append_pair("category", &query.category);
        }
        if let Some(id) = &query.item {
            p.append_pair("item", id);
        }
        if query.guide {
            p.append_pair("hasGuide", "true");
        }
    }
    Ok(u.into())
}
impl Service {
    async fn listing(
        &self,
        query: &Query,
        force: bool,
    ) -> Result<(Snapshot<Page>, Option<String>)> {
        ensure!(query.validate(), "Неверные фильтры билдов");
        if query.search.is_empty() {
            let url = list_url(query)?;
            return self
                .fetch(&url, force, false, |b| builds::parse_page(b, query))
                .await;
        }
        // Arsenyx ranks text matches before the requested sort. Collect every
        // matching page before sorting/paginating, never just reorder one page.
        let mut source = query.clone();
        if builds::needs_localized_search(&query.search) {
            // Search local RU/EN catalogue aliases; the domain resolver accepts
            // only a complete unique equipment name, never a partial/typo hit.
            // Keep the original query for the UI and all explicit filters.
            // A missing/unavailable localization falls back to original text.
            if let Ok(items) = self.db.search(&query.search, "", 0).await
                && let Some(localized) = builds::localized_equipment_search(&query.search, &items)
            {
                source.search = localized.to_owned();
            }
        }
        source.page = 1;
        source.sort = builds::Sort::Newest;
        let key = format!("community-build-search-v1:{}", list_url(&source)?);
        let cached = self.db.cached::<Page>(&key).await?;
        let (mut full, warning) = if !force && cached.as_ref().is_some_and(|s| !s.stale(now(), 120))
        {
            (cached.unwrap(), None)
        } else {
            let result = async {
                let url = list_url(&source)?;
                let (mut full, mut warning) = self
                    .fetch(&url, force, false, |b| builds::parse_page(b, &source))
                    .await?;
                let pages = full.data.total.div_ceil(24);
                ensure!(pages <= 500, "Слишком много совпадений; уточни запрос");
                for page in 2..=pages {
                    source.page = page;
                    let url = list_url(&source)?;
                    let (next, w) = self
                        .fetch(&url, force, false, |b| builds::parse_page(b, &source))
                        .await?;
                    ensure!(
                        next.data.total == full.data.total,
                        "Выдача изменилась во время поиска; повтори поиск"
                    );
                    full.fetched_at = full.fetched_at.min(next.fetched_at);
                    full.data.builds.extend(next.data.builds);
                    warning = warning.or(w);
                }
                let ids: std::collections::BTreeSet<_> =
                    full.data.builds.iter().map(|b| &b.id).collect();
                ensure!(
                    ids.len() == full.data.total && ids.len() == full.data.builds.len(),
                    "Выдача изменилась во время поиска; повтори поиск"
                );
                self.db.cache(&key, &full).await?;
                Ok::<_, anyhow::Error>((full, warning))
            }
            .await;
            match result {
                Ok(result) => result,
                Err(e) => {
                    self.db.remove_cache(&key).await?;
                    return Err(e);
                }
            }
        };
        full.data = builds::search_page(full.data.builds, query).map_err(anyhow::Error::msg)?;
        Ok((full, warning))
    }
    pub fn new(db: Database, http: Http) -> Self {
        Self {
            db,
            http,
            next: Arc::new(Mutex::new(tokio::time::Instant::now())),
            image_directory: None,
        }
    }
    pub fn with_images(mut self, directory: PathBuf) -> Self {
        self.image_directory = Some(directory);
        self
    }
    async fn fetch<T: Serialize + DeserializeOwned>(
        &self,
        url: &str,
        force: bool,
        invalidate_inaccessible: bool,
        parse: impl FnOnce(&[u8]) -> Result<T, String>,
    ) -> Result<(Snapshot<T>, Option<String>)> {
        let key = format!("community-builds-v1:{url}");
        let cache = self.db.cached::<T>(&key).await?;
        if !force && cache.as_ref().is_some_and(|s| !s.stale(now(), 120)) {
            return Ok((cache.unwrap(), None));
        }
        let result = async {
            let mut next = self.next.lock().await;
            tokio::time::sleep_until(*next).await;
            *next = tokio::time::Instant::now() + Duration::from_millis(750);
            let bytes = self.http.get(url).await?;
            drop(next);
            let data = parse(&bytes).map_err(anyhow::Error::msg)?;
            let snapshot = Snapshot {
                fetched_at: now(),
                data,
            };
            self.db.cache(&key, &snapshot).await?;
            Ok::<_, anyhow::Error>(snapshot)
        }
        .await;
        match result {
            Ok(s) => Ok((s, None)),
            Err(e) => {
                let inaccessible = e
                    .chain()
                    .filter_map(|cause| cause.downcast_ref::<reqwest::Error>())
                    .filter_map(|e| e.status())
                    .any(|s| matches!(s.as_u16(), 403 | 404 | 410));
                if inaccessible && invalidate_inaccessible {
                    self.db.remove_cache(&key).await?;
                    return Err(e);
                }
                if let Some(cache) = cache.filter(|s| !s.stale(now(), 86400)) {
                    Ok((
                        cache,
                        Some(format!(
                            "Не удалось обновить; показан сохранённый снимок: {e:#}"
                        )),
                    ))
                } else {
                    Err(e)
                }
            }
        }
    }
    pub async fn handle(&self, command: BuildCommand, events: mpsc::Sender<Event>) {
        let (generation, operation) = match &command {
            BuildCommand::List { generation, .. } => (*generation, "list"),
            BuildCommand::Detail { generation, .. } => (*generation, "detail"),
            BuildCommand::Items { generation, .. } => (*generation, "items"),
        };
        let result = async {
            let mut artwork = None;
            let event = match command {
                BuildCommand::List {
                    generation,
                    query,
                    force,
                } => {
                    let (snapshot, warning) = self.listing(&query, force).await?;
                    BuildEvent::List {
                        generation,
                        query,
                        snapshot,
                        warning,
                    }
                }
                BuildCommand::Detail {
                    generation,
                    slug,
                    force,
                } => {
                    ensure!(builds::valid_slug(&slug), "Неверный адрес билда");
                    let url = format!("https://api.arsenyx.com/builds/{slug}?view=0");
                    let (snapshot, warning) = self
                        .fetch(&url, force, true, |b| builds::parse_detail(b, &slug))
                        .await?;
                    artwork = Some((
                        generation,
                        slug,
                        std::iter::once(snapshot.data.summary.item_id.clone())
                            .chain(builds::artwork_ids(&snapshot.data))
                            .collect::<Vec<_>>(),
                    ));
                    BuildEvent::Detail {
                        generation,
                        snapshot: Box::new(snapshot),
                        warning,
                    }
                }
                BuildCommand::Items { generation, query } => {
                    ensure!(query.chars().count() <= 200, "Слишком длинный запрос");
                    let items = if query.trim().is_empty() {
                        Vec::new()
                    } else {
                        self.db
                            .search(&query, "", 0)
                            .await?
                            .into_iter()
                            .filter(|i| {
                                matches!(
                                    i.category.as_str(),
                                    "Warframes"
                                        | "Primary"
                                        | "Secondary"
                                        | "Melee"
                                        | "Sentinels"
                                        | "Pets"
                                        | "Archwing"
                                        | "Arch-Gun"
                                        | "Arch-Melee"
                                        | "SentinelWeapons"
                                )
                            })
                            .take(16)
                            .collect()
                    };
                    BuildEvent::Items { generation, items }
                }
            };
            let _ = events.send(Event::Builds(event));
            if let (Some((generation, slug, ids)), Some(_directory)) =
                (artwork, &self.image_directory)
            {
                let mut equipment = None;
                for (index, id) in ids.into_iter().enumerate() {
                    if let Ok(item) = self.db.item(&id).await {
                        if index == 0 {
                            equipment = Some(Box::new(item.clone()));
                        }
                        // Publish mod identity and localized metadata immediately.
                        // Actual artwork follows the visible-item queue, not a blocking
                        // per-build network loop.
                        let path = None;
                        let name = if item.name_ru.is_empty() {
                            item.name
                        } else {
                            item.name_ru
                        };
                        if events
                            .send(Event::Builds(BuildEvent::Asset {
                                generation,
                                slug: slug.clone(),
                                id,
                                name,
                                path,
                                data: item.data,
                            }))
                            .is_err()
                        {
                            break;
                        }
                    }
                }
                let _ = events.send(Event::Builds(BuildEvent::CatalogComplete {
                    generation,
                    slug,
                    item: equipment,
                }));
            }
            Ok::<_, anyhow::Error>(())
        }
        .await;
        if let Err(e) = result {
            let _ = events.send(Event::Builds(BuildEvent::Error {
                generation,
                operation,
                message: format!("{e:#}"),
            }));
        }
    }
    /// Publish the default list from the previously saved snapshot without any HTTP.
    pub(crate) async fn startup_cache(&self, events: &mpsc::Sender<Event>) -> Result<()> {
        let query = Query::default();
        let key = format!("community-builds-v1:{}", list_url(&query)?);
        if let Some(snapshot) = self
            .db
            .cached::<Page>(&key)
            .await?
            .filter(|s| !s.stale(now(), 86400))
        {
            let _ = events.send(Event::Builds(BuildEvent::List {
                generation: 0,
                query,
                snapshot,
                warning: Some("Сохранённый снимок билдов".into()),
            }));
        }
        Ok(())
    }

    /// The start screen waits for this default page, not just for writing the DB.
    pub(crate) async fn refresh_startup(&self, events: &mpsc::Sender<Event>) -> Result<()> {
        let query = Query::default();
        let (snapshot, warning) = self.listing(&query, true).await?;
        let _ = events.send(Event::Builds(BuildEvent::List {
            generation: 0,
            query,
            snapshot,
            warning: warning.clone(),
        }));
        if let Some(warning) = warning {
            anyhow::bail!("{warning}");
        }
        Ok(())
    }
    pub async fn list(&self, query: &Query, force: bool) -> Result<Snapshot<Page>> {
        Ok(self.listing(query, force).await?.0)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn query_encodes_exact_item_and_optional_text_search() {
        let mut q = Query {
            item: Some("/Lotus/Frame/A & B".into()),
            ..Default::default()
        };
        let url = list_url(&q).unwrap();
        let u = reqwest::Url::parse(&url).unwrap();
        let pairs: std::collections::BTreeMap<_, _> = u.query_pairs().collect();
        assert_eq!(pairs["sort"], "newest");
        assert_eq!(pairs["item"], "/Lotus/Frame/A & B");
        assert!(!pairs.contains_key("q"));
        q.search = "heat & viral".into();
        let u = reqwest::Url::parse(&list_url(&q).unwrap()).unwrap();
        assert_eq!(
            u.query_pairs().find(|(k, _)| k == "q").unwrap().1,
            "heat & viral"
        );
    }
}

#[cfg(test)]
mod cache_tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpListener,
    };
    #[tokio::test]
    async fn cache_reuses_pages_but_404_invalidates_public_content() -> Result<()> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let url = format!("http://{}/builds", listener.local_addr()?);
        let worker = std::thread::spawn(move || {
            for status in [200, 404] {
                let (mut socket, _) = listener.accept().unwrap();
                let mut b = [0; 4096];
                let _ = socket.read(&mut b);
                let body = if status == 200 {
                    r#"{"builds":[],"total":0,"page":1,"limit":24}"#
                } else {
                    "{}"
                };
                write!(
                    socket,
                    "HTTP/1.1 {} OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    status,
                    body.len(),
                    body
                )
                .unwrap();
            }
        });
        let dir = std::env::temp_dir().join(format!(
            "nexus-builds-cache-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir)?;
        let db = Database::open(&dir.join("cache.sqlite3")).await?;
        let service = Service::new(db.clone(), Http::new()?);
        let q = Query::default();
        let (snapshot, warning) = service
            .fetch(&url, false, true, |b| builds::parse_page(b, &q))
            .await?;
        assert!(warning.is_none());
        assert_eq!(snapshot.data.total, 0);
        let (cached, _) = service
            .fetch(&url, false, true, |_| {
                panic!("Fresh cache must not parse another response")
            })
            .await?;
        let cached: Snapshot<Page> = cached;
        assert_eq!(cached.fetched_at, snapshot.fetched_at);
        assert!(
            service
                .fetch::<Page>(&url, true, true, |b| builds::parse_page(b, &q))
                .await
                .is_err()
        );
        assert!(
            db.cached::<Page>(&format!("community-builds-v1:{url}"))
                .await?
                .is_none()
        );
        worker.join().unwrap();
        drop(service);
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }
    #[tokio::test]
    async fn list_cache_survives_provider_access_error() -> Result<()> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let url = format!("http://{}/builds", listener.local_addr()?);
        let worker = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let mut b = [0; 4096];
            let _ = socket.read(&mut b);
            socket
                .write_all(
                    b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                )
                .unwrap();
        });
        let dir = std::env::temp_dir().join(format!(
            "nexus-build-list-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir)?;
        let db = Database::open(&dir.join("test.sqlite3")).await?;
        let key = format!("community-builds-v1:{url}");
        let snapshot = Snapshot {
            fetched_at: now(),
            data: Page {
                builds: vec![],
                total: 0,
                page: 1,
                limit: 24,
            },
        };
        db.cache(&key, &snapshot).await?;
        let service = Service::new(db.clone(), Http::new()?);
        let (actual, warning) = service
            .fetch(&url, true, false, |b| {
                builds::parse_page(b, &Query::default())
            })
            .await?;
        assert_eq!(actual.fetched_at, snapshot.fetched_at);
        assert!(warning.is_some());
        assert!(db.cached::<Page>(&key).await?.is_some());
        worker.join().unwrap();
        drop(service);
        drop(db);
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }
}
