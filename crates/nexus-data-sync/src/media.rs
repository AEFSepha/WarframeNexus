use crate::Http;
use anyhow::{Result, ensure};
use std::{
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
};

/// Exact aliases from the reward-only store records, plus the game icon for Forma.
fn catalog_override(id: &str) -> Option<&'static str> {
    Some(match id {
        "/Lotus/Types/Items/MiscItems/Forma" | "/Lotus/StoreItems/Types/Items/MiscItems/Forma" => {
            "Forma.png"
        }
        "/Lotus/StoreItems/Types/Items/FusionTreasures/OroFusexF" => "OroFusexF.png",
        "/Lotus/StoreItems/Types/Items/MiscItems/Kuva" => "Kuva.png",
        "/Lotus/StoreItems/Types/Items/MiscItems/UtilityUnlocker" => "UtilityModule.png",
        "/Lotus/StoreItems/Types/Recipes/Components/OrokinCatalystBlueprint" => {
            "ComponentCatalyst.png"
        }
        "/Lotus/StoreItems/Types/Recipes/Components/OrokinReactorBlueprint" => {
            "ComponentReactor.png"
        }
        "/Lotus/StoreItems/Upgrades/Mods/FusionBundles/RareFusionBundle" => {
            "EndoIconRenderLarge.png"
        }
        "/Lotus/StoreItems/Upgrades/Mods/Randomized/RawMeleeRandomMod"
        | "/Lotus/StoreItems/Upgrades/Mods/Randomized/RawModularMeleeRandomMod"
        | "/Lotus/StoreItems/Upgrades/Mods/Randomized/RawModularPistolRandomMod"
        | "/Lotus/StoreItems/Upgrades/Mods/Randomized/RawPistolRandomMod"
        | "/Lotus/StoreItems/Upgrades/Mods/Randomized/RawRifleRandomMod"
        | "/Lotus/StoreItems/Upgrades/Mods/Randomized/RawShotgunRandomMod" => {
            "OmegaModIndistinctUnveiled.jpg"
        }
        // This is a feature record, not a playable Warframe. Its actual in-game feature icon.
        "/Lotus/Powersuits/PowersuitAbilities/Helminth" => "FeedHelminthResource.png",
        _ => return None,
    })
}

fn extra_remote(id: &str) -> Option<&'static str> {
    Some(match id {
        // Digital Extremes PublicExport/ExportManifest, three-day booster variants.
        "/Lotus/Types/StoreItems/Boosters/AffinityBoosterStoreItem" => {
            "https://content.warframe.com/PublicExport/Lotus/Interface/Icons/StoreIcons/Boosters/AffinityBoosterBronze.png!00_PMfRgOeg+yCKWxLKPquEuA"
        }
        "/Lotus/Types/StoreItems/Boosters/ModDropChanceBoosterStoreItem" => {
            "https://content.warframe.com/PublicExport/Lotus/Interface/Icons/StoreIcons/Boosters/ModDropChanceBoosterBronze.png!00_y8AcM+6xYn-2a+VrRtMhOQ"
        }
        "/Lotus/Types/StoreItems/Boosters/ResourceDropChanceBoosterStoreItem" => {
            "https://content.warframe.com/PublicExport/Lotus/Interface/Icons/StoreIcons/Boosters/ResourceBoosterBlueBronze.png!00_g5SdhIPlOLGXpc2hEFK3+g"
        }
        // Exact reward identity, verified against Market's legendary_fusion_core catalog entry.
        "/Lotus/StoreItems/Upgrades/Mods/Fusers/LegendaryModFuser" => {
            "https://warframe.market/static/assets/items/images/en/legendary_fusion_core.094c2850f995a3d365d934296517c0d5.webp"
        }
        _ => return None,
    })
}

fn catalog_item_name<'a>(id: &str, data: &'a serde_json::Value) -> Option<&'a str> {
    catalog_override(id)
        .or_else(|| data["imageName"].as_str())
        .filter(|name| catalog_name(name))
}

pub(super) async fn cache_item(
    db: &nexus_database::Database,
    http: &Http,
    dir: &Path,
    id: &str,
) -> Option<PathBuf> {
    if let Ok(item) = db.item(id).await
        && let Some(name) = catalog_item_name(id, &item.data)
        && let Ok(path) = crate::cache_image(http, dir, name).await
    {
        return Some(path);
    }
    if let Some(url) = extra_remote(id)
        && let Ok(path) = cache_remote(http, dir, url).await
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
            && (matches!(
                url.host_str(),
                Some(
                    "cdn.warframestat.us"
                        | "warframe.market"
                        | "cdn.warframe.market"
                        | "cdn.playwarframe.com"
                        | "www-static.warframe.com"
                        | "www.warframe.com"
                )
            ) || (url.host_str() == Some("content.warframe.com")
                && url
                    .path()
                    .starts_with("/PublicExport/Lotus/Interface/Icons/")
                && url.query().is_none()
                && url.fragment().is_none()))
    })
}
pub(super) async fn cache_remote(http: &Http, dir: &Path, url: &str) -> Result<PathBuf> {
    ensure!(image_url(url), "Неподдерживаемый источник изображения");
    cache_file(http, remote_path(dir, url), || download_image(http, url)).await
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
        if valid_cached(&path) {
            return Some(path);
        }
    }
    if let Some(id) = &request.1 {
        if let Ok(item) = db.item(id).await
            && let Some(name) = catalog_item_name(id, &item.data)
        {
            let path = dir.join("images").join(name);
            if valid_cached(&path) {
                return Some(path);
            }
        }
        if let Some(url) = extra_remote(id) {
            let path = remote_path(dir, url);
            if valid_cached(&path) {
                return Some(path);
            }
        }
        let market = match db.market_for_item(id).await.ok().flatten() {
            Some(item) => Some(item),
            None => db.market_by_game_ref(id).await.ok().flatten(),
        };
        if let Some(url) = market.and_then(|m| m.image_url()) {
            let path = remote_path(dir, &url);
            if valid_cached(&path) {
                return Some(path);
            }
        }
    }
    let path = remote_path(dir, request.2.as_deref()?);
    valid_cached(&path).then_some(path)
}
fn catalog_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 240
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '\''))
        && !name.starts_with('.')
        && !name.contains("..")
        && matches!(
            name.rsplit_once('.').map(|(_, ext)| ext),
            Some("png" | "jpg" | "jpeg" | "webp" | "gif")
        )
}

/// Ability art follows exactly the same validated catalog filename and
/// fallback CDN route as ordinary item art, not a generic remote .img file.
fn ability_image_name(key: &str) -> Option<&str> {
    key.strip_prefix("ability:")
        .filter(|name| catalog_name(name) && name.ends_with(".png"))
}

// Do not accept HTML error pages, truncated images, or huge decoded images into
// the cache. Existing invalid cached files are replaced under their image lock.
const MAX_IMAGE_BYTES: u64 = 12 * 1024 * 1024;
fn valid_image(bytes: &[u8]) -> bool {
    if bytes.is_empty() || bytes.len() as u64 > MAX_IMAGE_BYTES {
        return false;
    }
    let Ok(mut reader) = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format()
    else {
        return false;
    };
    if !matches!(
        reader.format(),
        Some(
            image::ImageFormat::Png
                | image::ImageFormat::Jpeg
                | image::ImageFormat::WebP
                | image::ImageFormat::Gif
        )
    ) {
        return false;
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(80 * 1024 * 1024);
    reader.limits(limits);
    reader.decode().is_ok()
}
fn valid_cached(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() <= MAX_IMAGE_BYTES)
        && std::fs::read(path).is_ok_and(|bytes| valid_image(&bytes))
}
async fn download_image(http: &Http, url: &str) -> Result<Vec<u8>> {
    let bytes = http.get_image(url).await?;
    ensure!(valid_image(&bytes), "Invalid image payload");
    Ok(bytes)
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
    if valid_cached(&path) {
        return Ok(path);
    }
    let mut failure = http.images.acquire(&path).await;
    if valid_cached(&path) {
        return Ok(path);
    }
    ensure!(
        failure.is_none_or(|t| t.elapsed() >= std::time::Duration::from_secs(60)),
        "Изображение временно недоступно"
    );
    let result = async {
        let bytes = download().await?;
        ensure!(valid_image(&bytes), "Неверный размер изображения");
        std::fs::create_dir_all(path.parent().expect("image cache directory"))?;
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let temporary = path.with_extension(format!(
            "{}.{}.tmp",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::write(&temporary, bytes)?;
        // An existing invalid cache file may prevent rename on Windows.
        if path.is_file()
            && !valid_cached(&path)
            && let Err(error) = std::fs::remove_file(&path)
        {
            let _ = std::fs::remove_file(&temporary);
            return Err(error.into());
        }
        if let Err(error) = std::fs::rename(&temporary, &path) {
            let _ = std::fs::remove_file(&temporary);
            if !valid_cached(&path) {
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
        // The raw GitHub repository is an independent mirror of the exact WFCD
        // asset. A CDN can reject some valid filenames or be regionally unavailable.
        for base in [
            "https://cdn.jsdelivr.net/gh/WFCD/warframe-items@master/data/img/",
            "https://raw.githubusercontent.com/WFCD/warframe-items/master/data/img/",
            "https://cdn.warframestat.us/img/",
        ] {
            let mut url = reqwest::Url::parse(base)?;
            url.path_segments_mut()
                .map_err(|_| anyhow::anyhow!("Invalid image source"))?
                .pop_if_empty()
                .push(name);
            if let Ok(bytes) = download_image(http, url.as_str()).await {
                return Ok(bytes);
            }
        }
        anyhow::bail!("All image sources unavailable")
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
    fn test_png() -> Vec<u8> {
        let image = image::DynamicImage::new_rgba8(2, 2);
        let mut bytes = std::io::Cursor::new(Vec::new());
        image.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        bytes.into_inner()
    }
    #[test]
    fn catalog_exact_aliases_and_safe_filename() {
        assert!(catalog_name("NewLokaAmaryn'sRetreat.png"));
        for name in [
            "../x.png",
            "a/b.png",
            "a\\b.png",
            "a.png?x",
            "a.png:stream",
            "a.exe",
        ] {
            assert!(!catalog_name(name));
        }
        assert_eq!(
            catalog_override("/Lotus/StoreItems/Types/Items/MiscItems/Kuva"),
            Some("Kuva.png")
        );
        assert_eq!(
            catalog_override("/Lotus/Types/Items/MiscItems/Forma"),
            Some("Forma.png")
        );
        assert!(catalog_override("/Lotus/Unrelated/Kuva").is_none());
        assert!(
            extra_remote("/Lotus/Types/StoreItems/Boosters/AffinityBoosterStoreItem")
                .is_some_and(image_url)
        );
        assert!(!image_url("https://content.warframe.com/private.png"));
        assert!(!valid_image(b"<html>not an image</html>"));
        assert!(valid_image(&test_png()));
        assert!(!valid_image(&test_png()[..20]));
    }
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
            Ok(test_png())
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
        assert_eq!(std::fs::read(&path)?, test_png());
        std::fs::write(&path, b"<html>not an image</html>")?;
        assert!(!valid_cached(&path));
        assert_eq!(cache_file(&http, path.clone(), download).await?, path);
        assert!(valid_cached(&path));
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 3);
        std::fs::remove_dir_all(folder)?;
        Ok(())
    }
    /// Opt-in real-network probe for all previously missing item art, against
    /// an isolated copy of the public catalog (never a user's profile).
    #[tokio::test]
    #[ignore = "requires NEXUS_ART_AUDIT_DIR with a copied public catalog and live network"]
    async fn public_catalog_art_smoke() -> Result<()> {
        let folder = PathBuf::from(std::env::var("NEXUS_ART_AUDIT_DIR")?);
        ensure!(
            folder.join("nexus.sqlite3").is_file(),
            "public fixture missing"
        );
        let db = nexus_database::Database::open(&folder.join("nexus.sqlite3")).await?;
        let http = Http::new()?;
        let ids = [
            "/Lotus/StoreItems/Types/Items/FusionTreasures/OroFusexF",
            "/Lotus/StoreItems/Types/Items/MiscItems/Forma",
            "/Lotus/StoreItems/Types/Items/MiscItems/Kuva",
            "/Lotus/StoreItems/Types/Items/MiscItems/UtilityUnlocker",
            "/Lotus/StoreItems/Types/Recipes/Components/OrokinCatalystBlueprint",
            "/Lotus/StoreItems/Types/Recipes/Components/OrokinReactorBlueprint",
            "/Lotus/StoreItems/Upgrades/Mods/FusionBundles/RareFusionBundle",
            "/Lotus/StoreItems/Upgrades/Mods/Randomized/RawMeleeRandomMod",
            "/Lotus/StoreItems/Upgrades/Mods/Randomized/RawModularMeleeRandomMod",
            "/Lotus/StoreItems/Upgrades/Mods/Randomized/RawModularPistolRandomMod",
            "/Lotus/StoreItems/Upgrades/Mods/Randomized/RawPistolRandomMod",
            "/Lotus/StoreItems/Upgrades/Mods/Randomized/RawRifleRandomMod",
            "/Lotus/StoreItems/Upgrades/Mods/Randomized/RawShotgunRandomMod",
            "/Lotus/StoreItems/Upgrades/Mods/Fusers/LegendaryModFuser",
            "/Lotus/Types/StoreItems/Boosters/AffinityBoosterStoreItem",
            "/Lotus/Types/StoreItems/Boosters/ModDropChanceBoosterStoreItem",
            "/Lotus/Types/StoreItems/Boosters/ResourceDropChanceBoosterStoreItem",
            "/Lotus/Powersuits/PowersuitAbilities/Helminth",
            "/Lotus/Types/Items/MiscItems/PhotoboothTileSyndicateNewLoka",
            "/Lotus/Types/Items/MiscItems/Forma",
        ];
        for id in ids {
            let path = cache_item(&db, &http, &folder, id)
                .await
                .ok_or_else(|| anyhow::anyhow!("No art for {id}"))?;
            ensure!(valid_cached(&path), "Unreadable art for {id}");
            let request = (id.to_owned(), Some(id.to_owned()), None);
            ensure!(
                cached_request(&db, &folder, &request).await == Some(path.clone()),
                "Cache key mismatch"
            );
            println!(
                "verified: {id} -> {}",
                path.file_name().unwrap().to_string_lossy()
            );
        }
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
