use crate::Http;
use anyhow::{Result, ensure};
use std::{
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
};

pub(super) async fn cache_item(
    db: &nexus_database::Database,
    http: &Http,
    dir: &Path,
    id: &str,
) -> Option<PathBuf> {
    if let Ok(item) = db.item(id).await
        && let Some(name) = item.data["imageName"].as_str()
        && let Ok(path) = crate::cache_image(http, dir, name).await
    {
        return Some(path);
    }
    let item = match db.market_for_item(id).await.ok().flatten() {
        Some(item) => Some(item),
        None => db.market_by_game_ref(id).await.ok().flatten(),
    }?;
    cache_remote(http, dir, &item.image_url()?).await.ok()
}
fn image_url(value: &str) -> bool {
    reqwest::Url::parse(value).ok().is_some_and(|url| {
        url.scheme() == "https"
            && url.username().is_empty()
            && url.password().is_none()
            && url.port().is_none_or(|p| p == 443)
            && matches!(
                url.host_str(),
                Some(
                    "cdn.warframestat.us"
                        | "warframe.market"
                        | "cdn.warframe.market"
                        | "cdn.playwarframe.com"
                        | "www-static.warframe.com"
                        | "www.warframe.com"
                )
            )
    })
}
pub(super) async fn cache_remote(http: &Http, dir: &Path, url: &str) -> Result<PathBuf> {
    ensure!(image_url(url), "Неподдерживаемый источник изображения");
    cache_file(http, remote_path(dir, url), || http.get_image(url)).await
}
fn remote_path(dir: &Path, url: &str) -> PathBuf {
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    url.hash(&mut hash);
    dir.join("images")
        .join(format!("remote-{:016x}.img", hash.finish()))
}
async fn cached_request(
    db: &nexus_database::Database,
    dir: &Path,
    request: &Request,
) -> Option<PathBuf> {
    if let Some(name) = ability_image_name(&request.0) {
        let path = dir.join("images").join(name);
        if path.is_file() {
            return Some(path);
        }
    }
    if let Some(id) = &request.1 {
        if let Ok(item) = db.item(id).await
            && let Some(name) = item.data["imageName"].as_str()
            && catalog_name(name)
        {
            let path = dir.join("images").join(name);
            if path.is_file() {
                return Some(path);
            }
        }
        let market = match db.market_for_item(id).await.ok().flatten() {
            Some(item) => Some(item),
            None => db.market_by_game_ref(id).await.ok().flatten(),
        };
        if let Some(url) = market.and_then(|m| m.image_url()) {
            let path = remote_path(dir, &url);
            if path.is_file() {
                return Some(path);
            }
        }
    }
    let path = remote_path(dir, request.2.as_deref()?);
    path.is_file().then_some(path)
}
fn catalog_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        && !name.starts_with('.')
}

/// Ability art follows exactly the same validated catalog filename and
/// fallback CDN route as ordinary item art, not a generic remote .img file.
fn ability_image_name(key: &str) -> Option<&str> {
    key.strip_prefix("ability:")
        .filter(|name| catalog_name(name) && name.ends_with(".png"))
}

// A lock belongs to the actual cache file, rather than a UI key. Relic refinements,
// Market, item detail and the editor can consequently share one download.
type ImageLock = std::sync::Arc<tokio::sync::Mutex<Option<std::time::Instant>>>;
#[derive(Default)]
pub(super) struct ImageLocks {
    entries: tokio::sync::Mutex<std::collections::BTreeMap<PathBuf, ImageLock>>,
}
impl ImageLocks {
    async fn acquire(
        &self,
        path: &Path,
    ) -> tokio::sync::OwnedMutexGuard<Option<std::time::Instant>> {
        let lock = {
            let mut entries = self.entries.lock().await;
            entries.retain(|_, entry| {
                std::sync::Arc::strong_count(entry) > 1
                    || entry.try_lock().map_or(true, |v| {
                        v.is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(60))
                    })
            });
            entries.entry(path.to_owned()).or_default().clone()
        };
        lock.lock_owned().await
    }
}
async fn cache_file<F, Fut>(http: &Http, path: PathBuf, download: F) -> Result<PathBuf>
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = Result<Vec<u8>>>,
{
    if path.is_file() {
        return Ok(path);
    }
    let mut failure = http.images.acquire(&path).await;
    if path.is_file() {
        return Ok(path);
    }
    ensure!(
        failure.is_none_or(|t| t.elapsed() >= std::time::Duration::from_secs(60)),
        "Изображение временно недоступно"
    );
    let result = async {
        let bytes = download().await?;
        ensure!(
            !bytes.is_empty() && bytes.len() <= 12 * 1024 * 1024,
            "Неверный размер изображения"
        );
        std::fs::create_dir_all(path.parent().expect("image cache directory"))?;
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let temporary = path.with_extension(format!(
            "{}.{}.tmp",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::write(&temporary, bytes)?;
        if let Err(error) = std::fs::rename(&temporary, &path) {
            let _ = std::fs::remove_file(&temporary);
            if !path.is_file() {
                return Err(error.into());
            }
        }
        Ok(path.clone())
    }
    .await;
    *failure = result.is_err().then(std::time::Instant::now);
    result
}
pub(super) async fn cache_catalog(http: &Http, dir: &Path, name: &str) -> Result<PathBuf> {
    ensure!(catalog_name(name), "Недопустимое имя изображения");
    cache_file(http, dir.join("images").join(name), || async {
        match http
            .get_image(&format!(
                "https://cdn.jsdelivr.net/gh/WFCD/warframe-items@master/data/img/{name}"
            ))
            .await
        {
            Ok(bytes) => Ok(bytes),
            Err(_) => {
                http.get_image(&format!("https://cdn.warframestat.us/img/{name}"))
                    .await
            }
        }
    })
    .await
}

pub(super) type Request = (String, Option<String>, Option<String>);
#[derive(Default)]
struct Queue {
    pending: std::collections::VecDeque<Request>,
    active: std::collections::BTreeSet<String>,
    finished: std::collections::BTreeMap<String, Option<std::time::Instant>>,
}
impl Queue {
    fn replace(&mut self, requests: Vec<Request>) {
        let mut seen = std::collections::BTreeSet::new();
        let requests: Vec<_> = requests
            .into_iter()
            .take(96)
            .filter(|r| seen.insert(r.0.clone()))
            .collect();
        self.finished.retain(|key, failure| {
            seen.contains(key)
                && failure.is_none_or(|t| t.elapsed() < std::time::Duration::from_secs(60))
        });
        self.pending = requests
            .into_iter()
            .filter(|r| !self.active.contains(&r.0) && !self.finished.contains_key(&r.0))
            .collect();
    }
    fn next(&mut self) -> Option<Request> {
        if self.active.len() >= 4 {
            return None;
        }
        let request = self.pending.pop_front()?;
        self.active.insert(request.0.clone());
        Some(request)
    }
    fn finish(&mut self, key: String, success: bool) {
        self.active.remove(&key);
        self.pending.retain(|r| r.0 != key);
        self.finished
            .insert(key, (!success).then(std::time::Instant::now));
    }
}
pub(super) fn start_queue(
    db: nexus_database::Database,
    http: Http,
    dir: PathBuf,
    events: std::sync::mpsc::Sender<crate::Event>,
) -> tokio::sync::watch::Sender<Vec<Request>> {
    let (sender, mut receiver) = tokio::sync::watch::channel(Vec::new());
    tokio::spawn(async move {
        let mut queue = Queue::default();
        let mut tasks = tokio::task::JoinSet::new();
        loop {
            while let Some((key, id, url)) = queue.next() {
                let (db, http, dir) = (db.clone(), http.clone(), dir.clone());
                tasks.spawn(async move {
                    let path = if let Some(name) = ability_image_name(&key) {
                        cache_catalog(&http, &dir, name).await.ok()
                    } else if let Some(id) = id {
                        cache_item(&db, &http, &dir, &id).await
                    } else {
                        None
                    };
                    let path = match (path, url) {
                        (Some(path), _) => Some(path),
                        (_, Some(url)) => cache_remote(&http, &dir, &url).await.ok(),
                        _ => None,
                    };
                    (key, path)
                });
            }
            tokio::select! {
                biased;
                change = receiver.changed() => {
                    if change.is_err() { break; }
                    let requests = receiver.borrow_and_update().clone();
                    // Disk hits bypass occupied network slots, including offline timeouts.
                    for request in requests.iter().take(96) {
                        if let Some(path) = cached_request(&db, &dir, request).await {
                            queue.finished.insert(request.0.clone(), None);
                            let _ = events.send(crate::Event::Image { id: request.0.clone(), path });
                        }
                    }
                    queue.replace(requests);
                }
                Some(result) = tasks.join_next(), if !tasks.is_empty() => {
                    if let Ok((id, path)) = result {
                        queue.finish(id.clone(), path.is_some());
                        if let Some(path) = path { let _ = events.send(crate::Event::Image { id, path }); }
                    }
                }
            }
        }
    });
    sender
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ability_art_uses_catalog_png_only() {
        assert_eq!(
            ability_image_name("ability:HelminthStrengthAbility.png"),
            Some("HelminthStrengthAbility.png")
        );
        for invalid in [
            "ability:../x.png",
            "ability:https://evil/x.png",
            "ability:.png",
            "ability:thing.svg",
            "item:valid.png",
        ] {
            assert_eq!(ability_image_name(invalid), None);
        }
    }
    #[test]
    fn queue_replaces_obsolete_requests_and_respects_priority_and_limit() {
        let req = |id: &str| (id.to_owned(), Some(id.to_owned()), None);
        let mut q = Queue::default();
        q.replace(vec![req("old"), req("stale")]);
        assert_eq!(q.next().unwrap().0, "old");
        q.replace(vec![
            req("selected"),
            req("selected"),
            req("new"),
            req("old"),
        ]);
        assert_eq!(q.next().unwrap().0, "selected");
        assert_eq!(q.next().unwrap().0, "new");
        assert!(q.next().is_none());
        q.finish("selected".into(), true);
        q.replace(vec![req("selected"), req("1"), req("2"), req("3")]);
        assert_eq!(q.next().unwrap().0, "1");
        assert_eq!(q.next().unwrap().0, "2");
        assert!(q.next().is_none());
        assert_eq!(q.active.len(), 4);
        q.replace(Vec::new());
        assert!(q.pending.is_empty());
    }
    #[tokio::test]
    async fn shared_cache_downloads_once_and_failures_back_off() -> Result<()> {
        let folder = std::env::temp_dir().join(format!(
            "nexus-media-test-{}-{}",
            std::process::id(),
            crate::live::now()
        ));
        let path = folder.join("same.png");
        let http = Http::new()?;
        let calls = std::sync::atomic::AtomicUsize::new(0);
        let download = || async {
            calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            Ok(vec![1, 2, 3])
        };
        let (a, b) = tokio::join!(
            cache_file(&http, path.clone(), download),
            cache_file(&http, path.clone(), download)
        );
        assert_eq!(a?, path);
        assert_eq!(b?, path);
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
        let missing = folder.join("missing.png");
        let fail = || async {
            calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            anyhow::bail!("offline")
        };
        assert!(cache_file(&http, missing.clone(), fail).await.is_err());
        assert!(cache_file(&http, missing, fail).await.is_err());
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 2);
        assert_eq!(std::fs::read(path)?, vec![1, 2, 3]);
        std::fs::remove_dir_all(folder)?;
        Ok(())
    }
    #[test]
    fn accepts_provider_images_only() {
        assert!(image_url("https://cdn.warframestat.us/img/fieldron.png"));
        assert!(image_url(
            "https://warframe.market/static/assets/items/images/en/test.png"
        ));
        for url in [
            "http://cdn.warframestat.us/a",
            "https://cdn.warframestat.us.evil.test/a",
            "file:///a",
            "https://user@cdn.playwarframe.com/a",
            "https://cdn.playwarframe.com:123/a",
        ] {
            assert!(!image_url(url));
        }
    }
}
