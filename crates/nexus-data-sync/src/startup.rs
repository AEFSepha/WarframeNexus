//! Bounded launch refresh. Cached snapshots are published before checking sources.
use crate::{Database, Event, Http, acquisition, builds, live, synchronize_progress};
use anyhow::{Result, bail};
use nexus_domain::live::Snapshot;
use serde_json::Value;
use std::{
    future::Future,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

#[derive(Debug)]
pub enum StartupEvent {
    Network(bool),
    PreparingViews {
        offline: bool,
    },
    CatalogProgress {
        completed: usize,
        total: usize,
    },
    Step {
        label: &'static str,
        success: bool,
    },
    CachedStep {
        label: &'static str,
        fetched_at: i64,
    },
    Finished {
        offline: bool,
        failures: usize,
    },
}
// Only reuse complete static source snapshots on quick relaunch. Active World
// events and community build listing are still requested on every online start.
const QUICK_RELAUNCH_TTL: i64 = 15 * 60;
fn recent_time(fetched_at: i64, current: i64) -> bool {
    fetched_at > 0
        && current.saturating_sub(fetched_at) >= 0
        && current.saturating_sub(fetched_at) < QUICK_RELAUNCH_TTL
}
fn recent_catalog(stats: &nexus_domain::catalog::CatalogStats, current: i64) -> bool {
    stats.last_sync.is_some_and(|at| recent_time(at, current))
        && stats.count > 0
        && stats.categories.iter().map(|(_, n)| *n).sum::<i64>() == stats.count
        && crate::CATEGORIES.iter().all(|category| {
            stats
                .categories
                .iter()
                .any(|(name, n)| name == category && *n > 0)
        })
}
fn cached_step(events: &mpsc::Sender<Event>, label: &'static str, fetched_at: i64) -> bool {
    let _ = events.send(Event::Startup(StartupEvent::CachedStep {
        label,
        fetched_at,
    }));
    true
}
const SOURCES: &[&str] = &[
    "https://raw.githubusercontent.com/WFCD/warframe-items/master/data/json/Warframes.json",
    "https://cdn.jsdelivr.net/gh/WFCD/warframe-items@master/data/json/Warframes.json",
    "https://api.warframe.market/v2/items",
    "https://api.warframestat.us/pc?language=ru",
    "https://api.warframe.com/cdn/worldState.php",
    "https://api.arsenyx.com/builds?sort=newest&page=1&limit=1",
];
impl Http {
    async fn probe(&self, url: &str, timeout: Duration) -> bool {
        self.client
            // Some APIs reject HEAD (Market returns 405) while GET works.
            // Receiving headers is enough; do not download the probe body.
            .get(url)
            .timeout(timeout)
            .send()
            .await
            .is_ok_and(|r| r.status().is_success())
    }
}
async fn sources_available(http: &Http, urls: &[&str], timeout: Duration) -> bool {
    let mut tasks = tokio::task::JoinSet::new();
    for url in urls {
        let http = http.clone();
        let url = (*url).to_owned();
        tasks.spawn(async move { http.probe(&url, timeout).await });
    }
    while let Some(result) = tasks.join_next().await {
        if result.unwrap_or(false) {
            tasks.abort_all();
            return true;
        }
    }
    false
}
async fn bounded(
    label: &'static str,
    limit: Duration,
    job: impl Future<Output = Result<()>>,
    events: &mpsc::Sender<Event>,
) -> bool {
    let success = match tokio::time::timeout(limit, job).await {
        Ok(Ok(())) => true,
        Ok(Err(error)) => {
            eprintln!("Обновление при запуске · {label}: {error:#}");
            false
        }
        Err(_) => {
            eprintln!("Обновление при запуске · {label}: превышено время ожидания");
            false
        }
    };
    let _ = events.send(Event::Startup(StartupEvent::Step { label, success }));
    success
}
async fn refresh_live(
    service: &live::Service,
    command: live::LiveCommand,
    events: &mpsc::Sender<Event>,
) -> Result<()> {
    let (sender, receiver) = mpsc::channel();
    forward_live_job(service.handle(command, sender), receiver, events).await
}
async fn forward_live_job(
    job: impl Future<Output = ()>,
    receiver: mpsc::Receiver<Event>,
    events: &mpsc::Sender<Event>,
) -> Result<()> {
    tokio::pin!(job);
    let mut failed = false;
    loop {
        let done = tokio::select! {
            _ = &mut job => true,
            _ = tokio::time::sleep(Duration::from_millis(25)) => false,
        };
        for event in receiver.try_iter() {
            failed |= matches!(event, Event::Live(live::LiveEvent::Error { .. }));
            let _ = events.send(event);
        }
        if done {
            break;
        }
    }
    if failed {
        bail!("Источник не обновился");
    }
    Ok(())
}
// Materialize the initial sections *after* all source updates have settled.
// Generation zero is reserved for startup; interactive commands start at one.
// No orders for an arbitrary Market item or full community-build corpus are loaded.
async fn prepare_views(
    db: &Database,
    live: &live::Service,
    events: &mpsc::Sender<Event>,
) -> Result<()> {
    let library = async {
        let (items, shortcuts, names) = tokio::join!(
            db.search_library(nexus_database::library::LibraryShelf::All, "", "", 0),
            db.library_shortcuts(),
            db.display_labels(),
        );
        let _ = events.send(Event::Results {
            generation: 0,
            items: items?,
        });
        let _ = events.send(Event::Library {
            state: shortcuts?,
            favorite_finished: false,
        });
        let _ = events.send(Event::DisplayNames(names?));
        Ok::<(), anyhow::Error>(())
    };
    let profile = async {
        match db.profile_view().await {
            Ok(view) => {
                let _ = events.send(Event::Profile(crate::profile::ProfileEvent::View {
                    generation: 0,
                    view: Box::new(view),
                }));
                Ok(())
            }
            Err(error) => {
                let _ = events.send(Event::Profile(crate::profile::ProfileEvent::Error {
                    generation: 0,
                    message: format!("{error:#}"),
                }));
                Err(error)
            }
        }
    };
    let editor = async {
        match db.local_builds().await {
            Ok(builds) => {
                let _ = events.send(Event::Editor(crate::editor::EditorEvent::List {
                    generation: 0,
                    builds,
                }));
                Ok(())
            }
            Err(error) => {
                let _ = events.send(Event::Editor(crate::editor::EditorEvent::Error {
                    generation: 0,
                    operation: "list",
                    message: format!("{error:#}"),
                }));
                Err(error)
            }
        }
    };
    let chart = async {
        let result = db.star_chart_data().await.map_err(|e| format!("{e:#}"));
        let error = result.as_ref().err().cloned();
        let _ = events.send(Event::StarChart {
            generation: 0,
            result,
        });
        if let Some(error) = error {
            bail!("{error}");
        }
        Ok(())
    };
    let relics = refresh_live(
        live,
        live::LiveCommand::RelicSearch {
            generation: 0,
            query: String::new(),
            offset: 0,
        },
        events,
    );
    let market = refresh_live(
        live,
        live::LiveCommand::MarketSearch {
            generation: 0,
            query: String::new(),
            offset: 0,
        },
        events,
    );
    let (a, b, c, d, e, f) = tokio::join!(library, profile, editor, chart, relics, market);
    for result in [a, b, c, d, e, f] {
        result?;
    }
    Ok(())
}
// Guards also release on cancellation, so manual refresh cannot remain permanently locked.
struct SyncGuard(Arc<AtomicBool>);
impl Drop for SyncGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}
#[allow(clippy::too_many_arguments)]
pub(crate) async fn run(
    db: Database,
    http: Http,
    live: live::Service,
    acquisition: acquisition::Service,
    builds: builds::Service,
    events: mpsc::Sender<Event>,
    syncing: Arc<AtomicBool>,
    offline_override: bool,
    language: &'static str,
) {
    let _guard = SyncGuard(syncing);
    if let Ok(Some(snapshot)) = db.cached::<Value>(live::world_cache_key(language)).await {
        let _ = events.send(Event::Live(live::LiveEvent::World {
            language,
            snapshot,
            cached: true,
            refreshing: false,
        }));
    }
    if let Ok(Some(snapshot)) = db
        .cached::<live::world_cycles::CycleSnapshot>(live::world_cycles::CACHE_KEY)
        .await
    {
        let _ = events.send(Event::Live(live::LiveEvent::WorldCycles {
            snapshot: Some(snapshot),
            error: None,
        }));
    }
    if let Ok(Some(Snapshot { fetched_at, .. })) = db.cached::<Value>("market-manifest").await {
        let _ = events.send(Event::Live(live::LiveEvent::Manifest {
            i64_time: fetched_at,
            cached: true,
            refreshing: false,
        }));
    }
    if let Err(error) = builds.startup_cache(&events).await {
        eprintln!("Сохранённый снимок билдов недоступен: {error:#}");
    }
    // A probe is advisory, never a global gate: DE may still be reachable
    // when the community APIs are blocked. Only explicit test-offline skips HTTP.
    let online_hint =
        !offline_override && sources_available(&http, SOURCES, Duration::from_secs(5)).await;
    let _ = events.send(Event::Startup(StartupEvent::Network(online_hint)));
    if offline_override {
        acquisition.defer_refresh().await;
        let _ = events.send(Event::Startup(StartupEvent::PreparingViews {
            offline: true,
        }));
        let views = bounded(
            "Разделы приложения",
            Duration::from_secs(45),
            prepare_views(&db, &live, &events),
            &events,
        )
        .await;
        let _ = events.send(Event::Startup(StartupEvent::Finished {
            offline: true,
            failures: usize::from(!views),
        }));
        return;
    }
    let cached_catalog = db
        .stats()
        .await
        .ok()
        .filter(|s| recent_catalog(s, live::now()))
        .and_then(|s| s.last_sync);
    let cached_manifest = match db.cached::<Value>("market-manifest").await {
        Ok(Some(s)) if recent_time(s.fetched_at, live::now()) => db
            .market_search("", 0)
            .await
            .ok()
            .filter(|items| !items.is_empty())
            .map(|_| s.fetched_at),
        _ => None,
    };
    let catalog = async {
        let stats = synchronize_progress(
            &db,
            &http,
            |s| {
                let _ = events.send(Event::Progress(s));
            },
            |completed, total| {
                let _ = events.send(Event::Startup(StartupEvent::CatalogProgress {
                    completed,
                    total,
                }));
            },
        )
        .await?;
        let _ = events.send(Event::Synced(stats));
        Ok(())
    };
    let results = tokio::join!(
        async {
            match cached_catalog {
                Some(at) => cached_step(&events, "Каталог и переводы", at),
                None => {
                    bounded(
                        "Каталог и переводы",
                        Duration::from_secs(if online_hint { 75 } else { 35 }),
                        catalog,
                        &events,
                    )
                    .await
                }
            }
        },
        async {
            match cached_manifest {
                Some(at) => cached_step(&events, "Каталог Market", at),
                None => {
                    bounded(
                        "Каталог Market",
                        Duration::from_secs(25),
                        refresh_live(&live, live::LiveCommand::Manifest { force: true }, &events),
                        &events,
                    )
                    .await
                }
            }
        },
        bounded(
            "Состояние мира",
            Duration::from_secs(45),
            refresh_live(
                &live,
                live::LiveCommand::World {
                    force: true,
                    language
                },
                &events
            ),
            &events
        ),
        async {
            if let Some(at) = acquisition.reuse_recent(QUICK_RELAUNCH_TTL).await {
                (cached_step(&events, "Таблицы добычи", at), true)
            } else {
                (
                    bounded(
                        "Таблицы добычи",
                        Duration::from_secs(45),
                        acquisition.refresh(),
                        &events,
                    )
                    .await,
                    false,
                )
            }
        },
        bounded(
            "Билды сообщества",
            Duration::from_secs(20),
            builds.refresh_startup(&events),
            &events
        )
    );
    let source_failures = [results.0, results.1, results.2, results.3.0, results.4]
        .into_iter()
        .filter(|ok| !*ok)
        .count();
    if !results.0 {
        let _ = events.send(Event::Error {
            operation: "sync",
            generation: None,
            message: "Каталог не обновился при запуске.".into(),
        });
    }
    // A cached result does not prove the network was reachable.
    let network_success = (cached_catalog.is_none() && results.0)
        || (cached_manifest.is_none() && results.1)
        || results.2
        || (!results.3.1 && results.3.0)
        || results.4;
    let offline = !online_hint && !network_success;
    let _ = events.send(Event::Startup(StartupEvent::PreparingViews { offline }));
    let views = bounded(
        "Разделы приложения",
        Duration::from_secs(45),
        prepare_views(&db, &live, &events),
        &events,
    )
    .await;
    let _ = events.send(Event::Startup(StartupEvent::Finished {
        offline,
        failures: source_failures + usize::from(!views),
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn warm_catalog_requires_complete_recent_category_coverage() {
        let mut stats = nexus_domain::catalog::CatalogStats {
            count: crate::CATEGORIES.len() as i64,
            last_sync: Some(1000),
            categories: crate::CATEGORIES
                .iter()
                .map(|name| (name.to_string(), 1))
                .collect(),
        };
        assert!(recent_catalog(&stats, 1000 + QUICK_RELAUNCH_TTL - 1));
        assert!(!recent_catalog(&stats, 1000 + QUICK_RELAUNCH_TTL));
        assert!(!recent_catalog(&stats, 999));
        stats.categories.pop();
        stats.count -= 1;
        assert!(!recent_catalog(&stats, 1001));
        stats.last_sync = None;
        assert!(!recent_catalog(&stats, 1001));
    }
    #[tokio::test]
    async fn live_snapshot_forwarded_before_slow_optional_work_finishes() {
        let (sender, receiver) = mpsc::channel();
        let (events, output) = mpsc::channel();
        let (finish, wait) = tokio::sync::oneshot::channel();
        let forwarding = tokio::spawn(async move {
            forward_live_job(async move {
                sender.send(Event::Live(live::LiveEvent::World {
                    language: "ru", snapshot: Snapshot { fetched_at: 1, data: serde_json::json!({"timestamp":"2026-12-23T06:00:00Z","fissures":[]}) }, cached: false, refreshing: true,
                })).unwrap();
                // Simulate optional cache/localization waiting on a busy database.
                let _ = wait.await;
            }, receiver, &events).await.unwrap();
        });
        tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                if let Ok(event) = output.try_recv() {
                    assert!(matches!(
                        event,
                        Event::Live(live::LiveEvent::World {
                            refreshing: true,
                            ..
                        })
                    ));
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        assert!(!forwarding.is_finished());
        finish.send(()).unwrap();
        forwarding.await.unwrap();
    }
    #[tokio::test]
    async fn probe_failure_is_bounded_and_does_not_claim_connectivity() {
        let http = Http::new().unwrap();
        assert!(
            !sources_available(&http, &["http://127.0.0.1:1"], Duration::from_millis(80)).await
        );
    }
    #[tokio::test]
    async fn failed_and_timed_out_jobs_report_failure_without_aborting_other_jobs() {
        let (sender, receiver) = mpsc::channel();
        assert!(
            !bounded(
                "timeout",
                Duration::from_millis(5),
                std::future::pending::<Result<()>>(),
                &sender
            )
            .await
        );
        assert!(
            !bounded(
                "error",
                Duration::from_secs(1),
                async { bail!("unavailable") },
                &sender
            )
            .await
        );
        assert!(bounded("ok", Duration::from_secs(1), async { Ok(()) }, &sender).await);
        assert_eq!(receiver.try_iter().count(), 3);
    }
    #[test]
    fn cancelling_sync_releases_the_manual_refresh_gate() {
        let flag = Arc::new(AtomicBool::new(true));
        {
            let _guard = SyncGuard(flag.clone());
        }
        assert!(!flag.load(Ordering::SeqCst));
    }
    #[tokio::test]
    async fn offline_start_publishes_old_snapshots_and_preserves_catalog_and_drop_cache()
    -> Result<()> {
        use serde_json::json;
        let folder = std::env::temp_dir().join(format!(
            "nexus-startup-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        std::fs::create_dir_all(&folder)?;
        let db = Database::open(&folder.join("test.sqlite3")).await?;
        let mut item = serde_json::from_str::<Vec<nexus_domain::catalog::CatalogItem>>(
            include_str!("../../nexus-domain/tests/fixtures/editor-effects.json"),
        )?
        .into_iter()
        .find(|i| i.name == "Excalibur")
        .unwrap();
        db.replace_catalog(&[item.clone()], 123).await?;
        let world = Snapshot {
            data: json!({"timestamp":"2000-01-01T00:00:00Z","fissures":[]}),
            fetched_at: 1,
        };
        db.cache("world:pc", &world).await?;
        db.cache(
            "market-manifest",
            &Snapshot {
                data: json!({}),
                fetched_at: 1,
            },
        )
        .await?;
        let data=nexus_domain::acquisition::parse(&json!({"missionRewards":{"Earth":{"Test":{"gameMode":"Test","rewards":[{"itemName":"Excalibur","chance":10.0}]}}}})).unwrap();
        db.cache(
            nexus_domain::acquisition::CACHE_KEY,
            &Snapshot {
                data,
                fetched_at: 1,
            },
        )
        .await?;
        let query = nexus_domain::builds::Query::default();
        let key = format!("community-builds-v1:{}", builds::list_url(&query)?);
        db.cache(
            &key,
            &Snapshot {
                data: nexus_domain::builds::Page {
                    builds: vec![],
                    total: 0,
                    page: 1,
                    limit: 24,
                },
                fetched_at: live::now(),
            },
        )
        .await?;
        let http = Http::new()?;
        let acq = acquisition::Service::new(db.clone(), http.clone());
        let flag = Arc::new(AtomicBool::new(true));
        let (events, receiver) = mpsc::channel();
        tokio::time::timeout(
            Duration::from_secs(2),
            run(
                db.clone(),
                http.clone(),
                live::Service::new(db.clone(), http.clone()),
                acq.clone(),
                builds::Service::new(db.clone(), http),
                events,
                flag.clone(),
                true,
                "ru",
            ),
        )
        .await?;
        assert!(!flag.load(Ordering::SeqCst));
        let events = receiver.try_iter().collect::<Vec<_>>();
        assert!(matches!(
            events[0],
            Event::Live(live::LiveEvent::World { .. })
        ));
        assert!(events.iter().any(|e| matches!(
            e,
            Event::Startup(StartupEvent::Finished { offline: true, .. })
        )));
        let finish = events
            .iter()
            .position(|e| matches!(e, Event::Startup(StartupEvent::Finished { .. })))
            .unwrap();
        let initial = &events[..finish];
        assert!(initial.iter().any(|e| matches!(
            e,
            Event::Profile(crate::profile::ProfileEvent::View { generation: 0, .. })
        )));
        assert!(initial.iter().any(|e| matches!(
            e,
            Event::Editor(crate::editor::EditorEvent::List { generation: 0, .. })
        )));
        assert!(
            initial
                .iter()
                .any(|e| matches!(e, Event::Results { generation: 0, .. }))
        );
        assert!(initial.iter().any(|e| matches!(e, Event::Library { .. })));
        assert!(initial.iter().any(|e| matches!(
            e,
            Event::StarChart {
                generation: 0,
                result: Ok(_)
            }
        )));
        assert!(initial.iter().any(|e| matches!(
            e,
            Event::Live(live::LiveEvent::RelicResults { generation: 0, .. })
        )));
        assert!(initial.iter().any(|e| matches!(
            e,
            Event::Live(live::LiveEvent::MarketResults { generation: 0, .. })
        )));
        assert!(initial.iter().any(|e| matches!(
            e,
            Event::Builds(crate::builds::BuildEvent::List { generation: 0, .. })
        )));
        assert!(!events.iter().any(|e| matches!(e, Event::Synced(_))));
        assert_eq!(db.stats().await?.last_sync, Some(123));
        assert_eq!(db.stats().await?.count, 1);
        assert_eq!(db.cached::<Value>("world:pc").await?.unwrap().fetched_at, 1);
        tokio::time::timeout(Duration::from_secs(1), acq.enrich(&mut item)).await??;
        assert_eq!(
            nexus_domain::acquisition::sources(&item.data)[0].chance,
            Some(10.)
        );
        drop(acq);
        drop(db);
        tokio::time::sleep(Duration::from_millis(100)).await;
        std::fs::remove_dir_all(folder)?;
        Ok(())
    }
    #[tokio::test]
    async fn slow_get_source_is_not_mistaken_for_offline() -> Result<()> {
        use tokio::{
            io::{AsyncReadExt, AsyncWriteExt},
            net::TcpListener,
        };
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let url = format!("http://{}", listener.local_addr()?);
        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut buffer = [0; 1024];
            let count = stream.read(&mut buffer).await.unwrap();
            assert!(
                std::str::from_utf8(&buffer[..count])
                    .unwrap()
                    .starts_with("GET ")
            );
            tokio::time::sleep(Duration::from_millis(1550)).await;
            stream
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 1000000\r\nConnection: close\r\n\r\n",
                )
                .await
                .unwrap();
            // Headers establish availability; no response body is necessary.
        });
        assert!(sources_available(&Http::new()?, &[&url], Duration::from_secs(5)).await);
        server.await?;
        Ok(())
    }
    #[tokio::test]
    async fn reachable_source_wins_without_waiting_for_other_probes() -> Result<()> {
        use tokio::{
            io::{AsyncReadExt, AsyncWriteExt},
            net::TcpListener,
        };
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let url = format!("http://{}", listener.local_addr()?);
        let server = tokio::spawn(async move {
            let (mut s, _) = listener.accept().await.unwrap();
            let mut b = [0; 1024];
            let count = s.read(&mut b).await.unwrap();
            assert!(
                std::str::from_utf8(&b[..count])
                    .unwrap()
                    .starts_with("GET ")
            );
            s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .await
                .unwrap();
        });
        assert!(
            sources_available(
                &Http::new()?,
                &["http://127.0.0.1:1", &url],
                Duration::from_secs(1)
            )
            .await
        );
        server.await?;
        Ok(())
    }
}
