mod media;
use anyhow::{Context, Result, bail, ensure};
mod acquisition;
pub mod builds;
pub mod companion;
pub mod editor;
pub mod live;
mod official_recipes;
mod planner_prices;
pub mod profile;
pub mod profile_transfer;
mod reward_prices;
pub mod startup;
use nexus_database::Database;
use nexus_domain::catalog::{CatalogItem, CatalogStats};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::sync::Mutex;

const BASE: &str = "https://raw.githubusercontent.com/WFCD/warframe-items/master/data/json/";
pub const CATEGORIES: &[&str] = &[
    "Warframes",
    "Primary",
    "Secondary",
    "Melee",
    "Mods",
    "Resources",
    "Relics",
    "Arcanes",
    "Sentinels",
    "Pets",
    "Archwing",
    "Arch-Gun",
    "Arch-Melee",
    "SentinelWeapons",
    "Gear",
    "Misc",
    "Node",
    "Quests",
    "Fish",
    "Components",
];

pub enum Command {
    PrepareUpdate {
        backup: PathBuf,
        reply: mpsc::Sender<std::result::Result<(), String>>,
    },
    Companion {
        generation: u64,
        query: companion::Query,
        platform: usize,
        crossplay: bool,
    },
    Editor(editor::EditorCommand),
    Builds(builds::BuildCommand),
    Profile(profile::ProfileCommand),
    StarChart {
        generation: u64,
    },
    Live(live::LiveCommand),
    Sync,
    LibraryLoad,
    LibraryFavorite {
        id: String,
        favorite: bool,
    },
    LibraryVisit {
        id: String,
    },
    ItemImages {
        items: Vec<(String, Option<String>, Option<String>)>,
        protected: Vec<PathBuf>,
    },
    Search {
        shelf: nexus_database::library::LibraryShelf,
        generation: u64,
        query: String,
        category: String,
        offset: usize,
    },
    Detail {
        generation: u64,
        id: String,
    },
}
pub enum Event {
    Companion {
        generation: u64,
        result: std::result::Result<companion::Answer, String>,
    },
    DisplayNames(Vec<(String, String, String)>),
    Library {
        state: nexus_database::library::LibraryShortcuts,
        favorite_finished: bool,
    },
    Startup(startup::StartupEvent),
    Editor(editor::EditorEvent),
    Builds(builds::BuildEvent),
    Profile(profile::ProfileEvent),
    StarChart {
        generation: u64,
        result: std::result::Result<nexus_domain::star_chart::ChartData, String>,
    },
    Live(live::LiveEvent),
    Ready(CatalogStats),
    Progress(String),
    Synced(CatalogStats),
    Results {
        generation: u64,
        items: Vec<CatalogItem>,
    },
    Detail {
        generation: u64,
        item: Box<CatalogItem>,
    },
    Image {
        id: String,
        source: (Option<String>, Option<String>),
        path: PathBuf,
        thumbnail: Option<PathBuf>,
    },
    ArtworkCachePruned {
        paths: Vec<PathBuf>,
    },
    Error {
        operation: &'static str,
        generation: Option<u64>,
        message: String,
    },
}

#[derive(Clone)]
pub struct Http {
    client: reqwest::Client,
    next_request: Arc<Mutex<tokio::time::Instant>>,
    next_image_request: Arc<Mutex<tokio::time::Instant>>,
    images: Arc<media::ImageLocks>,
}
impl Http {
    pub fn new() -> Result<Self> {
        Ok(Self {
            client: reqwest::Client::builder()
                .user_agent(concat!(
                    "WarframeNexus/",
                    env!("CARGO_PKG_VERSION"),
                    " (community desktop catalog)"
                ))
                .connect_timeout(Duration::from_secs(12))
                .timeout(Duration::from_secs(60))
                .build()?,
            next_request: Arc::new(Mutex::new(tokio::time::Instant::now())),
            next_image_request: Arc::new(Mutex::new(tokio::time::Instant::now())),
            images: Default::default(),
        })
    }
    pub async fn get(&self, url: &str) -> Result<Vec<u8>> {
        self.get_with_headers(url, &[]).await
    }
    pub(crate) async fn get_image(&self, url: &str) -> Result<Vec<u8>> {
        {
            // Thumbnail downloads use CDN infrastructure and must not queue data
            // synchronisation (catalogue/Market/World) behind scrolling.
            let mut next = self.next_image_request.lock().await;
            tokio::time::sleep_until(*next).await;
            *next = tokio::time::Instant::now() + Duration::from_millis(350);
        }
        let mut response = self
            .client
            .get(url)
            .timeout(Duration::from_secs(12))
            .send()
            .await?
            .error_for_status()?;
        const MAX: usize = 12 * 1024 * 1024;
        ensure!(
            response.content_length().unwrap_or(0) <= MAX as u64,
            "Изображение слишком большое"
        );
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await? {
            ensure!(
                bytes.len() + chunk.len() <= MAX,
                "Изображение слишком большое"
            );
            bytes.extend_from_slice(&chunk);
        }
        ensure!(!bytes.is_empty(), "Пустое изображение");
        Ok(bytes)
    }
    pub async fn get_with_headers(&self, url: &str, headers: &[(&str, &str)]) -> Result<Vec<u8>> {
        for attempt in 0..3 {
            {
                let mut next = self.next_request.lock().await;
                tokio::time::sleep_until(*next).await;
                *next = tokio::time::Instant::now() + Duration::from_millis(350);
            }
            let mut request = self.client.get(url);
            for (name, value) in headers {
                request = request.header(*name, *value);
            }
            let response = match request.send().await {
                Ok(response) => response,
                Err(error) if attempt < 2 && (error.is_timeout() || error.is_connect()) => {
                    tokio::time::sleep(Duration::from_secs(1 << attempt)).await;
                    continue;
                }
                Err(error) => {
                    return Err(error).with_context(|| format!("Не удалось загрузить {url}"));
                }
            };
            let status = response.status();
            if status.as_u16() == 429 || status.is_server_error() {
                let wait = response
                    .headers()
                    .get(reqwest::header::RETRY_AFTER)
                    .and_then(|h| h.to_str().ok())
                    .and_then(|s| {
                        s.parse::<u64>().ok().map(Duration::from_secs).or_else(|| {
                            httpdate::parse_http_date(s).ok().map(|date| {
                                date.duration_since(SystemTime::now()).unwrap_or_default()
                            })
                        })
                    })
                    .unwrap_or(Duration::from_secs(1 << attempt));
                if attempt == 2 || wait > Duration::from_secs(30) {
                    bail!(
                        "{url}: HTTP {status}; повторите не ранее чем через {} с",
                        wait.as_secs()
                    );
                }
                tokio::time::sleep(wait).await;
                continue;
            }
            let mut response = response
                .error_for_status()
                .with_context(|| format!("HTTP: {url}"))?;
            const MAX: usize = 64 * 1024 * 1024;
            ensure!(
                response.content_length().unwrap_or(0) <= MAX as u64,
                "Ответ источника слишком большой: {url}"
            );
            let mut bytes = Vec::new();
            while let Some(chunk) = response.chunk().await? {
                ensure!(
                    bytes.len() + chunk.len() <= MAX,
                    "Ответ источника превысил лимит: {url}"
                );
                bytes.extend_from_slice(&chunk);
            }
            return Ok(bytes);
        }
        unreachable!("bounded retry loop always returns")
    }
}

const CATALOG_MIRROR: &str = "https://cdn.jsdelivr.net/gh/WFCD/warframe-items@master/data/json/";

// Select a working copy of the same WFCD repository before fetching categories.
// A blocked GitHub host must not consume the entire launch refresh deadline.
async fn catalog_translations(
    http: &Http,
    bases: &[&str],
    timeout: Duration,
) -> Result<(String, Value)> {
    let mut tasks = tokio::task::JoinSet::new();
    for base in bases {
        let http = http.clone();
        let base = (*base).to_owned();
        tasks.spawn(async move {
            let bytes = tokio::time::timeout(timeout, http.get(&format!("{base}i18n/ru.json")))
                .await
                .context("Источник каталога не ответил вовремя")??;
            let ru: Value = serde_json::from_slice(&bytes)?;
            ensure!(
                ru.as_object().is_some_and(|o| !o.is_empty()),
                "Неверный словарь переводов: {base}"
            );
            Ok::<_, anyhow::Error>((base, ru))
        });
    }
    let mut errors = Vec::new();
    while let Some(result) = tasks.join_next().await {
        match result {
            Ok(Ok(source)) => {
                tasks.abort_all();
                return Ok(source);
            }
            Ok(Err(error)) => errors.push(format!("{error:#}")),
            Err(error) => errors.push(error.to_string()),
        }
    }
    bail!("Нет доступной копии каталога WFCD: {}", errors.join("; "))
}

pub fn parse_category(bytes: &[u8], category: &str, ru: &Value) -> Result<Vec<CatalogItem>> {
    let rows: Vec<Value> =
        serde_json::from_slice(bytes).with_context(|| format!("Неверный JSON: {category}"))?;
    ensure!(!rows.is_empty(), "Пустой каталог {category}");
    rows.into_iter()
        .map(|mut data| {
            let id = data["uniqueName"]
                .as_str()
                .filter(|s| !s.is_empty())
                .context("Нет uniqueName")?
                .to_owned();
            let name = data["name"]
                .as_str()
                .filter(|s| !s.is_empty())
                .context("Нет имени")?
                .to_owned();
            let translation = &ru[&id];
            let item = CatalogItem {
                id,
                name,
                name_ru: translation["name"].as_str().unwrap_or_default().into(),
                category: category.into(),
                description: data["description"].as_str().unwrap_or_default().into(),
                description_ru: translation["description"]
                    .as_str()
                    .unwrap_or_default()
                    .into(),
                data: Value::Null,
            };
            ensure!(data.is_object(), "Неверная запись предмета");
            data["_ru"] = translation.clone();
            Ok(CatalogItem { data, ..item })
        })
        .collect()
}

pub async fn synchronize(
    db: &Database,
    http: &Http,
    progress: impl Fn(String),
) -> Result<CatalogStats> {
    synchronize_progress(db, http, progress, |_, _| {}).await
}
async fn synchronize_progress(
    db: &Database,
    http: &Http,
    progress: impl Fn(String),
    completed: impl Fn(usize, usize),
) -> Result<CatalogStats> {
    progress("Загрузка русских переводов…".into());
    let (base, ru) =
        catalog_translations(http, &[BASE, CATALOG_MIRROR], Duration::from_secs(20)).await?;
    completed(1, CATEGORIES.len() + 2);
    let mut items = BTreeMap::new();
    // Bound the in-flight categories; Http still spaces request starts. Merge
    // in the fixed original category order (same unique-ID precedence as before).
    // No DB write until every category parses successfully.
    let ru = Arc::new(ru);
    let mut done = 1;
    for batch in CATEGORIES.chunks(4) {
        let mut tasks = tokio::task::JoinSet::new();
        for (index, category) in batch.iter().copied().enumerate() {
            let url = format!("{base}{category}.json");
            let http = http.clone();
            let ru = ru.clone();
            tasks.spawn(async move {
                let bytes = http.get(&url).await?;
                let parsed = parse_category(&bytes, category, &ru)?;
                ensure!(!parsed.is_empty(), "Пустая категория {category}");
                Ok::<_, anyhow::Error>((index, parsed))
            });
        }
        let mut ordered = BTreeMap::new();
        while let Some(result) = tasks.join_next().await {
            let (index, parsed) = result??;
            ordered.insert(index, parsed);
            done += 1;
            progress(format!(
                "Загрузка каталога · {}/{}",
                done - 1,
                CATEGORIES.len()
            ));
            completed(done, CATEGORIES.len() + 2);
        }
        for parsed in ordered.into_values() {
            for item in parsed {
                items.entry(item.id.clone()).or_insert(item);
            }
        }
    }
    progress(format!(
        "Сохранение {} предметов и поискового индекса…",
        items.len()
    ));
    official_recipes::apply(&mut items)?;
    let timestamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs() as i64;
    db.replace_catalog(&items.into_values().collect::<Vec<_>>(), timestamp)
        .await?;
    completed(CATEGORIES.len() + 2, CATEGORIES.len() + 2);
    db.stats().await
}

pub fn start(
    data_dir: PathBuf,
) -> (
    tokio::sync::mpsc::UnboundedSender<Command>,
    mpsc::Receiver<Event>,
) {
    start_with_language(data_dir, "ru")
}

pub fn start_with_language(
    data_dir: PathBuf,
    language: &'static str,
) -> (
    tokio::sync::mpsc::UnboundedSender<Command>,
    mpsc::Receiver<Event>,
) {
    let (commands, mut receiver) = tokio::sync::mpsc::unbounded_channel();
    let (events, output) = mpsc::channel();
    std::thread::Builder::new()
        .name("nexus-core".into())
        .spawn(move || {
            let result = (|| -> Result<()> {
                std::fs::create_dir_all(&data_dir)?;
                let runtime = tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .enable_all()
                    .build()?;
                runtime.block_on(async {
                    let db = Database::open(&data_dir.join("nexus.sqlite3")).await?;
                    let http = Http::new()?;
                    if let Err(error) = official_recipes::apply_cached(&db).await {
                        eprintln!("Recipe supplementation deferred: {error:#}");
                    }
                    let acquisition = acquisition::Service::new(db.clone(), http.clone());
                    let live = live::Service::new(db.clone(), http.clone());
                    let builds = builds::Service::new(db.clone(), http.clone())
                        .with_images(data_dir.clone());
                    let stats = db.stats().await?;
                    let _ = events.send(Event::Ready(stats));
                    // Initial display labels are published once with prepared views;
                    // the splash itself does not render catalogue labels.
                    let syncing = Arc::new(AtomicBool::new(true));
                    tokio::spawn(startup::run(
                        db.clone(),
                        http.clone(),
                        live.clone(),
                        acquisition.clone(),
                        builds.clone(),
                        events.clone(),
                        syncing.clone(),
                        std::env::var("NEXUS_STARTUP_OFFLINE").as_deref() == Ok("1"),
                        language,
                    ));
                    let thumbnails = media::start_queue(
                        db.clone(),
                        http.clone(),
                        data_dir.clone(),
                        events.clone(),
                    );
                    while let Some(command) = receiver.recv().await {
                        let db = db.clone();
                        let http = http.clone();
                        let events = events.clone();
                        let dir = data_dir.clone();
                        match command {
                            Command::PrepareUpdate { backup, reply } => {
                                let result = db
                                    .backup_for_update(&backup)
                                    .await
                                    .map_err(|e| e.to_string());
                                let _ = reply.send(result);
                            }
                            Command::ItemImages { items, protected } => {
                                let _ = thumbnails.send(media::ImageBatch { items, protected });
                            }
                            Command::Editor(editor::EditorCommand::Image {
                                generation,
                                id,
                                name,
                            }) => {
                                tokio::spawn(async move {
                                    if let Ok(path) = cache_image(&http, &dir, &name).await {
                                        let _ = events.send(Event::Editor(
                                            editor::EditorEvent::Image {
                                                generation,
                                                id,
                                                path,
                                            },
                                        ));
                                    }
                                });
                            }
                            Command::Editor(command) => editor::handle(&db, command, events).await,
                            Command::Builds(command) => {
                                let service = builds.clone();
                                tokio::spawn(async move {
                                    service.handle(command, events).await;
                                });
                            }
                            Command::Profile(command) => {
                                // Ordered profile operations do not race each other within one window.
                                profile::handle(&db, &dir, command, events).await;
                            }
                            Command::StarChart { generation } => {
                                tokio::spawn(async move {
                                    let result = db
                                        .star_chart_data()
                                        .await
                                        .map_err(|error| format!("{error:#}"));
                                    let _ = events.send(Event::StarChart { generation, result });
                                });
                            }
                            Command::Live(command) => {
                                let service = live.clone();
                                tokio::spawn(async move {
                                    service.handle(command, events).await;
                                });
                            }
                            Command::LibraryLoad
                            | Command::LibraryFavorite { .. }
                            | Command::LibraryVisit { .. } => {
                                let favorite_finished =
                                    matches!(&command, Command::LibraryFavorite { .. });
                                let result = match command {
                                    Command::LibraryFavorite { id, favorite } => {
                                        db.set_library_favorite(&id, favorite).await
                                    }
                                    Command::LibraryVisit { id } => {
                                        db.visit_library_item(&id).await
                                    }
                                    _ => Ok(()),
                                };
                                if let Err(e) = result {
                                    let _ = events.send(Event::Error {
                                        operation: "library",
                                        generation: None,
                                        message: format!(
                                            "Не удалось сохранить списки библиотеки: {e:#}"
                                        ),
                                    });
                                }
                                match db.library_shortcuts().await {
                                    Ok(state) => {
                                        let _ = events.send(Event::Library {
                                            state,
                                            favorite_finished,
                                        });
                                    }
                                    Err(e) => {
                                        let _ = events.send(Event::Error {
                                            operation: "library",
                                            generation: None,
                                            message: format!(
                                                "Не удалось открыть списки библиотеки: {e:#}"
                                            ),
                                        });
                                    }
                                }
                            }
                            Command::Sync => spawn_sync(db, http, events, syncing.clone()),
                            Command::Companion {
                                generation,
                                query,
                                platform,
                                crossplay,
                            } => {
                                tokio::spawn(async move {
                                    let result = companion::answer(&db, query, platform, crossplay)
                                        .await
                                        .map_err(|e| format!("{e:#}"));
                                    let _ = events.send(Event::Companion { generation, result });
                                });
                            }
                            Command::Search {
                                shelf,
                                generation,
                                query,
                                category,
                                offset,
                            } => {
                                tokio::spawn(async move {
                                    match db.search_library(shelf, &query, &category, offset).await
                                    {
                                        Ok(items) => {
                                            let _ =
                                                events.send(Event::Results { generation, items });
                                        }
                                        Err(e) => {
                                            let _ = events.send(Event::Error {
                                                operation: "search",
                                                generation: Some(generation),
                                                message: format!("{e:#}"),
                                            });
                                        }
                                    }
                                });
                            }
                            Command::Detail { generation, id } => {
                                let acquisition = acquisition.clone();
                                tokio::spawn(async move {
                                    match db.library_item(&id).await {
                                        Ok(mut item) => {
                                            // Resolve recipe identities locally, without more HTTP requests.
                                            if let Some(components) =
                                                item.data["components"].as_array_mut()
                                            {
                                                for component in components {
                                                    if let Some(id) =
                                                        component["uniqueName"].as_str()
                                                        && let Ok(child) = db.item(id).await
                                                    {
                                                        // Preserve original English identity and
                                                        // attach Russian separately; the frontend
                                                        // chooses the user's current locale.
                                                        component["name"] =
                                                            Value::String(child.name);
                                                        component["_nameRu"] =
                                                            Value::String(child.name_ru);
                                                        component["_catalogPresent"] = true.into();
                                                        // Preserve exact official blueprint labels for acquisition display;
                                                        // the crafted part's generic name is not a second reward identity.
                                                        if let (Some(en), Some(ru)) = (
                                                            child.data["_officialRecipeLabelEn"]
                                                                .as_str(),
                                                            child.data["_officialRecipeLabelRu"]
                                                                .as_str(),
                                                        ) {
                                                            component["_officialRecipeLabelEn"] =
                                                                en.into();
                                                            component["_officialRecipeLabelRu"] =
                                                                ru.into();
                                                        }
                                                        if let Some(bp_id) =
                                                            child.data["_recipeBlueprintId"]
                                                                .as_str()
                                                            && let Ok(bp) = db.item(bp_id).await
                                                            && bp.data["_recipeResultId"].as_str()
                                                                == Some(child.id.as_str())
                                                            && let (Some(en), Some(ru)) = (
                                                                bp.data["_officialRecipeLabelEn"]
                                                                    .as_str(),
                                                                bp.data["_officialRecipeLabelRu"]
                                                                    .as_str(),
                                                            )
                                                        {
                                                            component["_recipeBlueprintId"] =
                                                                bp_id.into();
                                                            component["_recipeBlueprintLabelEn"] =
                                                                en.into();
                                                            component["_recipeBlueprintLabelRu"] =
                                                                ru.into();
                                                        }
                                                    }
                                                }
                                            }
                                            let _ = events.send(Event::Detail {
                                                generation,
                                                item: Box::new(item.clone()),
                                            });
                                            if let Err(e) = acquisition.enrich(&mut item).await {
                                                item.data["_acquisitionWarning"] =
                                                    format!("Таблицы добычи недоступны: {e:#}")
                                                        .into();
                                            }
                                            let _ = events.send(Event::Detail {
                                                generation,
                                                item: Box::new(item),
                                            });
                                        }
                                        Err(e) => {
                                            let _ = events.send(Event::Error {
                                                operation: "detail",
                                                generation: Some(generation),
                                                message: format!("{e:#}"),
                                            });
                                        }
                                    }
                                });
                            }
                        }
                    }
                    Ok::<_, anyhow::Error>(())
                })
            })();
            if let Err(e) = result {
                let _ = events.send(Event::Error {
                    operation: "init",
                    generation: None,
                    message: format!("{e:#}"),
                });
            }
        })
        .expect("Cannot create Nexus background thread");
    (commands, output)
}

fn spawn_sync(db: Database, http: Http, events: mpsc::Sender<Event>, syncing: Arc<AtomicBool>) {
    if syncing.swap(true, Ordering::SeqCst) {
        return;
    }
    tokio::spawn(async move {
        let result = synchronize(&db, &http, |s| {
            let _ = events.send(Event::Progress(s));
        })
        .await;
        syncing.store(false, Ordering::SeqCst);
        match result {
            Ok(stats) => {
                let _ = events.send(Event::Synced(stats));
                if let Ok(names) = db.display_labels().await {
                    let _ = events.send(Event::DisplayNames(names));
                }
            }
            Err(e) => {
                let _ = events.send(Event::Error {
                    operation: "sync",
                    generation: None,
                    message: format!("Обновление не завершено. Сохранён предыдущий каталог. {e:#}"),
                });
            }
        }
    });
}

async fn cache_image(http: &Http, dir: &Path, name: &str) -> Result<PathBuf> {
    media::cache_catalog(http, dir, name).await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn catalog_selects_valid_mirror_when_primary_returns_invalid_data() -> Result<()> {
        use tokio::{
            io::{AsyncReadExt, AsyncWriteExt},
            net::TcpListener,
        };
        let primary = TcpListener::bind("127.0.0.1:0").await?;
        let mirror = TcpListener::bind("127.0.0.1:0").await?;
        let primary_url = format!("http://{}/", primary.local_addr()?);
        let mirror_url = format!("http://{}/", mirror.local_addr()?);
        let serve = |listener: TcpListener, body: &'static str| {
            tokio::spawn(async move {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut buffer = [0; 1024];
                let count = stream.read(&mut buffer).await.unwrap();
                assert!(
                    std::str::from_utf8(&buffer[..count])
                        .unwrap()
                        .starts_with("GET /i18n/ru.json ")
                );
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                stream.write_all(response.as_bytes()).await.unwrap();
            })
        };
        let first = serve(primary, "[]");
        let second = serve(mirror, r#"{"test":{"name":"Frame"}}"#);
        let (base, ru) = catalog_translations(
            &Http::new()?,
            &[&primary_url, &mirror_url],
            Duration::from_secs(2),
        )
        .await?;
        assert_eq!(base, mirror_url);
        assert_eq!(ru["test"]["name"], "Frame");
        first.await?;
        second.await?;
        Ok(())
    }
    #[test]
    fn parser_maps_stable_ids_and_rejects_bad_snapshot() {
        let rows = br#"[{"uniqueName":"/Lotus/Test","name":"Frame","health":270}]"#;
        let ru = serde_json::json!({"/Lotus/Test":{"name":"Варфрейм"}});
        let result = parse_category(rows, "Warframes", &ru).unwrap();
        assert_eq!(result[0].name_ru, "Варфрейм");
        assert_eq!(result[0].data["health"], 270);
        assert!(parse_category(b"[]", "Mods", &ru).is_err());
        assert!(parse_category(br#"[{"name":"No id"}]"#, "Mods", &ru).is_err());
    }

    #[tokio::test]
    async fn http_retries_rate_limit_and_keeps_permanent_errors() -> Result<()> {
        use tokio::{
            io::{AsyncReadExt, AsyncWriteExt},
            net::TcpListener,
        };
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let url = format!("http://{}", listener.local_addr()?);
        let server = tokio::spawn(async move {
            for response in [
                "HTTP/1.1 429 Too Many Requests\r\nRetry-After: 0\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n[]",
                "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            ] {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut request = [0; 2048];
                assert!(stream.read(&mut request).await.unwrap() > 0);
                stream.write_all(response.as_bytes()).await.unwrap();
            }
        });
        let http = Http::new()?;
        assert_eq!(http.get(&url).await?, b"[]");
        assert!(
            http.get(&url)
                .await
                .unwrap_err()
                .to_string()
                .contains("HTTP")
        );
        server.await?;
        Ok(())
    }
}
