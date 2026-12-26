mod disk_cache;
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
    http: &Http,
    dir: &Path,
    request: &Request,
) -> Option<PathBuf> {
    if let Some(name) = ability_image_name(&request.0) {
        let path = dir.join("images").join(name);
        if http.images.validated(&path).await {
            return Some(path);
        }
    }
    if let Some(id) = &request.1 {
        if let Ok(item) = db.item(id).await
            && let Some(name) = catalog_item_name(id, &item.data)
        {
            let path = dir.join("images").join(name);
            if http.images.validated(&path).await {
                return Some(path);
            }
        }
        if let Some(url) = extra_remote(id) {
            let path = remote_path(dir, url);
            if http.images.validated(&path).await {
                return Some(path);
            }
        }
        let market = match db.market_for_item(id).await.ok().flatten() {
            Some(item) => Some(item),
            None => db.market_by_game_ref(id).await.ok().flatten(),
        };
        if let Some(url) = market.and_then(|m| m.image_url()) {
            let path = remote_path(dir, &url);
            if http.images.validated(&path).await {
                return Some(path);
            }
        }
    }
    let url = request.2.as_deref().filter(|url| image_url(url))?;
    let path = remote_path(dir, url);
    http.images.validated(&path).await.then_some(path)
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
/// A successful bounded decode is required once before any cache write.
struct ValidatedImage(Vec<u8>);
impl ValidatedImage {
    fn new(bytes: Vec<u8>) -> Result<Self> {
        ensure!(valid_image(&bytes), "Invalid image payload");
        Ok(Self(bytes))
    }
}
async fn download_image(http: &Http, url: &str) -> Result<ValidatedImage> {
    let bytes = http.get_image(url).await?;
    tokio::task::spawn_blocking(move || ValidatedImage::new(bytes)).await?
}

// A small, bounded metadata memo avoids decoding the same validated file for
// every catalogue/Market/Relic ID that points to it; changed files are rechecked.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct ImageStamp {
    size: u64,
    modified: std::time::SystemTime,
}
impl ImageStamp {
    fn read(path: &Path) -> Option<Self> {
        let meta = std::fs::metadata(path).ok()?;
        (meta.is_file() && meta.len() <= MAX_IMAGE_BYTES).then_some(Self {
            size: meta.len(),
            modified: meta.modified().ok()?,
        })
    }
}
#[derive(Default)]
struct ValidationMemo {
    files: std::collections::BTreeMap<PathBuf, (ImageStamp, std::time::Instant)>,
}
impl ValidationMemo {
    fn contains(&self, path: &Path, stamp: ImageStamp) -> bool {
        self.files.get(path).is_some_and(|(saved, checked)| {
            *saved == stamp && checked.elapsed() < std::time::Duration::from_secs(600)
        })
    }
    fn record(&mut self, path: PathBuf, stamp: ImageStamp) {
        if self.files.len() >= 4096
            && !self.files.contains_key(&path)
            && let Some(oldest) = self
                .files
                .iter()
                .min_by_key(|(_, (_, checked))| *checked)
                .map(|(key, _)| key.clone())
        {
            self.files.remove(&oldest);
        }
        self.files.insert(path, (stamp, std::time::Instant::now()));
    }
}

// Derived list art never replaces an original. At 384 physical pixels it
// covers 128-logical-pixel catalogue cards even at up to 250% DPI.
const THUMB_EDGE: u32 = 384;
const DETAIL_EDGE: u32 = 1024;
#[cfg(test)]
fn list_thumbnail(path: &Path) -> Option<PathBuf> {
    derived_thumbnail(path, THUMB_EDGE, &mut None)
}
fn derived_thumbnail(
    path: &Path,
    edge: u32,
    decoded: &mut Option<image::DynamicImage>,
) -> Option<PathBuf> {
    let stamp = ImageStamp::read(path)?;
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    path.hash(&mut hash);
    stamp.hash(&mut hash);
    let output = path
        .parent()?
        .join(if edge == THUMB_EDGE {
            "thumb-v1"
        } else {
            "detail-v1"
        })
        .join(format!("{:016x}.png", hash.finish()));
    // Existing derived art must still be readable; unlike originals it can
    // always be regenerated locally without another network request.
    if let Ok((w, h)) = image::image_dimensions(&output)
        && w > 0
        && h > 0
        && w <= edge
        && h <= edge
        && valid_cached(&output)
    {
        return Some(output);
    }
    let reader = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?;
    // Never hand animated containers to the renderer: it would decode every frame.
    let static_container = matches!(
        reader.format(),
        Some(image::ImageFormat::Png | image::ImageFormat::Jpeg)
    );
    let (w, h) = reader.into_dimensions().ok()?;
    if w <= edge && h <= edge && static_container {
        return None;
    }
    let mut reader = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(80 * 1024 * 1024);
    reader.limits(limits);
    // List and detail derivatives from the same source share a single decode.
    if decoded.is_none() {
        *decoded = Some(reader.decode().ok()?);
    }
    let image = decoded.as_ref()?;
    let small = if w <= edge && h <= edge {
        image.clone()
    } else {
        image.thumbnail(edge, edge)
    };
    // Refuse to associate a preview with a source that changed mid-read.
    if ImageStamp::read(path) != Some(stamp) {
        return None;
    }
    std::fs::create_dir_all(output.parent()?).ok()?;
    static NEXT_THUMB: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let temporary = output.with_extension(format!(
        "{}.{}.tmp",
        std::process::id(),
        NEXT_THUMB.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    if small
        .save_with_format(&temporary, image::ImageFormat::Png)
        .is_err()
    {
        let _ = std::fs::remove_file(&temporary);
        return None;
    }
    if output.is_file() && !valid_cached(&output) {
        let _ = std::fs::remove_file(&output);
    }
    if std::fs::rename(&temporary, &output).is_err() {
        let _ = std::fs::remove_file(&temporary);
        return valid_cached(&output).then_some(output);
    }
    Some(output)
}
/// Prepared display derivatives are shared by all aliases of the same original.
#[derive(Clone)]
struct PreparedImage {
    original: PathBuf,
    path: PathBuf,
    thumbnail: Option<PathBuf>,
}
struct PreparedStamp {
    source: ImageStamp,
    detail: ImageStamp,
    small: Option<ImageStamp>,
    image: PreparedImage,
    checked: std::time::Instant,
}
impl PreparedStamp {
    fn valid(&self, source: ImageStamp) -> bool {
        self.source == source
            && ImageStamp::read(&self.image.path) == Some(self.detail)
            && self.image.thumbnail.as_deref().and_then(ImageStamp::read) == self.small
            && self.checked.elapsed() < std::time::Duration::from_secs(600)
    }
}
async fn prepare_image(http: &Http, source: PathBuf) -> Option<PreparedImage> {
    // A cached image can be requested by dozens of different UI keys. Serialize
    // derivative creation by the source file, not by an individual tile.
    let _guard = http.images.acquire(&source).await;
    let prepared = http.images.prepared.clone();
    tokio::task::spawn_blocking(move || {
        let stamp = ImageStamp::read(&source)?;
        if let Ok(cache) = prepared.lock()
            && let Some(entry) = cache.get(&source)
            && entry.valid(stamp)
        {
            return Some(entry.image.clone());
        }
        let mut decoded = None;
        let thumbnail = derived_thumbnail(&source, THUMB_EDGE, &mut decoded);
        let path =
            derived_thumbnail(&source, DETAIL_EDGE, &mut decoded).unwrap_or_else(|| source.clone());
        let detail = ImageStamp::read(&path)?;
        let small = thumbnail.as_deref().and_then(ImageStamp::read);
        if ImageStamp::read(&source) != Some(stamp) {
            return None;
        }
        let image = PreparedImage {
            original: source.clone(),
            path,
            thumbnail,
        };
        if let Ok(mut cache) = prepared.lock() {
            if cache.len() >= 4096
                && !cache.contains_key(&source)
                && let Some(oldest) = cache
                    .iter()
                    .min_by_key(|(_, item)| item.checked)
                    .map(|(key, _)| key.clone())
            {
                cache.remove(&oldest);
            }
            cache.insert(
                source,
                PreparedStamp {
                    source: stamp,
                    detail,
                    small,
                    image: image.clone(),
                    checked: std::time::Instant::now(),
                },
            );
        }
        Some(image)
    })
    .await
    .ok()
    .flatten()
}
fn emit_image(
    events: &std::sync::mpsc::Sender<crate::Event>,
    request: Request,
    image: PreparedImage,
) {
    let (id, item, url) = request;
    let _ = events.send(crate::Event::Image {
        id,
        source: (item, url),
        path: image.path,
        thumbnail: image.thumbnail,
    });
}

// A lock belongs to the actual cache file, rather than a UI key. Relic refinements,
// Market, item detail and the editor can consequently share one download.
type ImageLock = std::sync::Arc<tokio::sync::Mutex<Option<std::time::Instant>>>;
#[derive(Default)]
pub(super) struct ImageLocks {
    entries: tokio::sync::Mutex<std::collections::BTreeMap<PathBuf, ImageLock>>,
    memo: std::sync::Arc<std::sync::Mutex<ValidationMemo>>,
    prepared: std::sync::Arc<std::sync::Mutex<std::collections::BTreeMap<PathBuf, PreparedStamp>>>,
}
impl ImageLocks {
    async fn validated(&self, path: &Path) -> bool {
        let path = path.to_owned();
        let memo = self.memo.clone();
        tokio::task::spawn_blocking(move || {
            let Some(stamp) = ImageStamp::read(&path) else {
                return false;
            };
            if memo.lock().is_ok_and(|cache| cache.contains(&path, stamp)) {
                return true;
            }
            if !valid_cached(&path) || ImageStamp::read(&path) != Some(stamp) {
                return false;
            }
            if let Ok(mut cache) = memo.lock() {
                cache.record(path, stamp);
            }
            true
        })
        .await
        .unwrap_or(false)
    }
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
    Fut: std::future::Future<Output = Result<ValidatedImage>>,
{
    if http.images.validated(&path).await {
        return Ok(path);
    }
    let mut failure = http.images.acquire(&path).await;
    if http.images.validated(&path).await {
        return Ok(path);
    }
    ensure!(
        failure.is_none_or(|t| t.elapsed() >= std::time::Duration::from_secs(60)),
        "Изображение временно недоступно"
    );
    let result = async {
        let bytes = download().await?;
        let path = path.clone();
        tokio::task::spawn_blocking(move || {
            std::fs::create_dir_all(path.parent().expect("image cache directory"))?;
            static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let temporary = path.with_extension(format!(
                "{}.{}.tmp",
                std::process::id(),
                NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            ));
            std::fs::write(&temporary, bytes.0)?;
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
            Ok(path)
        })
        .await?
    }
    .await;
    *failure = result.is_err().then(std::time::Instant::now);
    // The newly written bytes have already passed bounded decoding. Subsequent
    // keys can reuse that validation until metadata changes.
    if let Ok(path) = &result
        && let Some(stamp) = ImageStamp::read(path)
        && let Ok(mut memo) = http.images.memo.lock()
    {
        memo.record(path.clone(), stamp);
    }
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
const REQUEST_LIMIT: usize = 96;
const PROBE_SLOTS: usize = 4;
const DOWNLOAD_SLOTS: usize = 4;

#[derive(Default)]
struct Queue {
    desired: Vec<Request>,
    checking: std::collections::BTreeSet<Request>,
    missing: std::collections::BTreeSet<Request>,
    downloading: std::collections::BTreeSet<Request>,
    finished: std::collections::BTreeMap<Request, Option<std::time::Instant>>,
}
impl Queue {
    fn replace(&mut self, requests: Vec<Request>) {
        let mut keys = std::collections::BTreeSet::new();
        self.desired = requests
            .into_iter()
            .filter(|r| keys.insert(r.0.clone()))
            .take(REQUEST_LIMIT)
            .collect();
        self.missing.retain(|r| self.desired.contains(r));
        self.finished.retain(|r, failure| {
            self.desired.contains(r)
                && failure.is_none_or(|t| t.elapsed() < std::time::Duration::from_secs(60))
        });
        self.downloading.retain(|r| self.desired.contains(r));
    }
    fn next_probe(&mut self) -> Option<Request> {
        if self.checking.len() >= PROBE_SLOTS {
            return None;
        }
        let r = self
            .desired
            .iter()
            .find(|r| {
                !self.checking.contains(*r)
                    && !self.missing.contains(*r)
                    && !self.downloading.contains(*r)
                    && !self.finished.contains_key(*r)
            })?
            .clone();
        self.checking.insert(r.clone());
        Some(r)
    }
    fn finish_probe(&mut self, request: &Request, hit: bool) -> bool {
        self.checking.remove(request);
        if !self.desired.contains(request) {
            return false;
        }
        if hit {
            self.finished.insert(request.clone(), None);
        } else {
            self.missing.insert(request.clone());
        }
        true
    }
    fn next_download(&mut self) -> Option<Request> {
        if self.downloading.len() >= DOWNLOAD_SLOTS {
            return None;
        }
        let r = self
            .desired
            .iter()
            .find(|r| {
                self.missing.contains(*r)
                    && !self.downloading.contains(*r)
                    && !self.finished.contains_key(*r)
            })?
            .clone();
        self.missing.remove(&r);
        self.downloading.insert(r.clone());
        Some(r)
    }
    fn finish_download(&mut self, request: &Request, hit: bool) -> bool {
        self.downloading.remove(request);
        if !self.desired.contains(request) {
            return false;
        }
        self.finished
            .insert(request.clone(), (!hit).then(std::time::Instant::now));
        true
    }
}
async fn fetch_request(
    db: &nexus_database::Database,
    http: &Http,
    dir: &Path,
    request: &Request,
) -> Option<PathBuf> {
    let path = if let Some(name) = ability_image_name(&request.0) {
        cache_catalog(http, dir, name).await.ok()
    } else if let Some(id) = &request.1 {
        cache_item(db, http, dir, id).await
    } else {
        None
    };
    match (path, request.2.as_deref()) {
        (Some(path), _) => Some(path),
        (_, Some(url)) => cache_remote(http, dir, url).await.ok(),
        _ => None,
    }
}
#[derive(Default)]
pub(super) struct ImageBatch {
    pub items: Vec<Request>,
    pub protected: Vec<PathBuf>,
}
#[derive(Default)]
struct QueueMetrics {
    probes: u64,
    disk_hits: u64,
    downloads: u64,
    remote_hits: u64,
    cancelled: u64,
    probe_millis: std::collections::VecDeque<u64>,
    network_millis: std::collections::VecDeque<u64>,
}
impl QueueMetrics {
    fn record(samples: &mut std::collections::VecDeque<u64>, elapsed: std::time::Duration) {
        if samples.len() == 256 {
            samples.pop_front();
        }
        samples.push_back(elapsed.as_millis().min(u128::from(u64::MAX)) as u64);
    }
    fn percentile(samples: &std::collections::VecDeque<u64>, p: usize) -> u64 {
        let mut values: Vec<_> = samples.iter().copied().collect();
        values.sort_unstable();
        values
            .get(
                values
                    .len()
                    .saturating_mul(p)
                    .div_ceil(100)
                    .saturating_sub(1),
            )
            .copied()
            .unwrap_or(0)
    }
    fn log(&self, dir: &Path, report: disk_cache::SizeReport) {
        use std::io::Write;
        let path = dir.join("artwork-metrics.log");
        // Opt-in diagnostic only, never grow without bound or expose item IDs.
        if std::fs::metadata(&path).is_ok_and(|m| m.len() >= 256 * 1024) {
            return;
        }
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            let _ = writeln!(
                file,
                "artwork probes={} disk_hits={} downloads={} remote_hits={} cancelled={} probe_ms_p95={} probe_ms_p99={} download_ms_p95={} download_ms_p99={} managed_bytes={} unknown_derivative_bytes={} original_bytes={} reclaimed_bytes={}",
                self.probes,
                self.disk_hits,
                self.downloads,
                self.remote_hits,
                self.cancelled,
                Self::percentile(&self.probe_millis, 95),
                Self::percentile(&self.probe_millis, 99),
                Self::percentile(&self.network_millis, 95),
                Self::percentile(&self.network_millis, 99),
                report.managed_bytes,
                report.unknown_derivative_bytes,
                report.original_bytes,
                report.reclaimed_bytes
            );
        }
    }
}
pub(super) fn start_queue(
    db: nexus_database::Database,
    http: Http,
    dir: PathBuf,
    events: std::sync::mpsc::Sender<crate::Event>,
) -> tokio::sync::watch::Sender<ImageBatch> {
    let (sender, mut receiver) = tokio::sync::watch::channel(ImageBatch::default());
    tokio::spawn(async move {
        use std::sync::{
            Arc,
            atomic::{AtomicU64, Ordering},
        };
        use std::time::{Duration, Instant};
        let index_dir = dir.clone();
        let mut ledger = tokio::task::spawn_blocking(move || disk_cache::Ledger::open(&index_dir))
            .await
            .ok()
            .flatten();
        let metrics_enabled = std::env::var("NEXUS_ARTWORK_METRICS").is_ok_and(|v| v == "1");
        let mut metrics = QueueMetrics::default();
        let mut disk_report = disk_cache::SizeReport::default();
        let mut protected = Vec::new();
        let epoch = Arc::new(AtomicU64::new(0));
        let mut maintenance = tokio::task::JoinSet::new();
        let mut next_scan = Instant::now();
        let mut timer = tokio::time::interval_at(
            tokio::time::Instant::now() + Duration::from_secs(30),
            Duration::from_secs(60),
        );
        timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut queue = Queue::default();
        let mut probes = tokio::task::JoinSet::new();
        let mut probe_handles: std::collections::BTreeMap<Request, tokio::task::AbortHandle> =
            Default::default();
        let mut downloads = tokio::task::JoinSet::new();
        let mut handles: std::collections::BTreeMap<Request, tokio::task::AbortHandle> =
            Default::default();
        loop {
            // Disk maintenance runs only when the queue is idle and never on the
            // GUI thread. If the view changes, the sweep stops evicting and new
            // workers resume after maintenance returns.
            while maintenance.is_empty() {
                let Some(request) = queue.next_probe() else {
                    break;
                };
                let (db, http, dir) = (db.clone(), http.clone(), dir.clone());
                let key = request.clone();
                let handle = probes.spawn(async move {
                    let started = Instant::now();
                    let image = match cached_request(&db, &http, &dir, &request).await {
                        Some(path) => prepare_image(&http, path).await,
                        None => None,
                    };
                    (request, image, started.elapsed())
                });
                probe_handles.insert(key, handle);
            }
            while maintenance.is_empty() {
                let Some(request) = queue.next_download() else {
                    break;
                };
                let (db, http, dir) = (db.clone(), http.clone(), dir.clone());
                let key = request.clone();
                let handle = downloads.spawn(async move {
                    let started = Instant::now();
                    let image = match fetch_request(&db, &http, &dir, &request).await {
                        Some(path) => prepare_image(&http, path).await,
                        None => None,
                    };
                    (request, image, started.elapsed())
                });
                handles.insert(key, handle);
            }
            tokio::select! {
                biased;
                change=receiver.changed()=>{
                    if change.is_err() { break; }
                    let (items,paths) = {
                        let batch=receiver.borrow_and_update();
                        (batch.items.clone(),batch.protected.iter().take(512).cloned().collect::<Vec<_>>())
                    };
                    if protected != paths || queue.desired != items { epoch.fetch_add(1,Ordering::Relaxed); }
                    protected=paths;
                    if let Some(ledger)=&mut ledger { ledger.touch(&protected); }
                    queue.replace(items);
                    handles.retain(|request,task| {
                        if queue.desired.contains(request) { true }
                        else { task.abort(); if metrics_enabled { metrics.cancelled+=1; } false }
                    });
                }
                Some(result)=probes.join_next_with_id(),if !probes.is_empty()=>{
                    match result {
                        Ok((id,(request,image,elapsed))) if probe_handles.get(&request).is_some_and(|handle| handle.id()==id)=>{
                            probe_handles.remove(&request);
                            if metrics_enabled {
                                metrics.probes+=1;
                                metrics.disk_hits+=u64::from(image.is_some());
                                QueueMetrics::record(&mut metrics.probe_millis,elapsed);
                            }
                            if queue.finish_probe(&request,image.is_some()) && let Some(image)=image {
                                if let Some(ledger)=&mut ledger {
                                    ledger.observe(&image.path,&image.original);
                                    if let Some(path)=&image.thumbnail { ledger.observe(path,&image.original); }
                                }
                                emit_image(&events,request,image);
                            }
                        }
                        Err(error)=>{
                            if let Some(request)=probe_handles.iter().find(|(_,handle)| handle.id()==error.id()).map(|(r,_)| r.clone()) {
                                probe_handles.remove(&request);
                                queue.finish_probe(&request,false);
                            }
                        }
                        _=>{}
                    }
                }
                Some(result)=downloads.join_next_with_id(),if !downloads.is_empty()=>{
                    match result {
                        Ok((id,(request,image,elapsed))) if handles.get(&request).is_some_and(|handle| handle.id()==id)=>{
                            handles.remove(&request);
                            if metrics_enabled {
                                metrics.downloads+=1;
                                metrics.remote_hits+=u64::from(image.is_some());
                                QueueMetrics::record(&mut metrics.network_millis,elapsed);
                            }
                            if queue.finish_download(&request,image.is_some()) && let Some(image)=image {
                                if let Some(ledger)=&mut ledger {
                                    ledger.observe(&image.path,&image.original);
                                    if let Some(path)=&image.thumbnail { ledger.observe(path,&image.original); }
                                }
                                emit_image(&events,request,image);
                            }
                        }
                        Err(error)=>{
                            if let Some(request)=handles.iter().find(|(_,handle)| handle.id()==error.id()).map(|(r,_)| r.clone()) {
                                handles.remove(&request);
                                queue.finish_download(&request,false);
                            }
                        }
                        _=>{}
                    }
                }
                _=timer.tick()=>{
                    if metrics_enabled { metrics.log(&dir,disk_report); }
                    if probes.is_empty() && downloads.is_empty() && maintenance.is_empty()
                        && let Some(mut owned_ledger)=ledger.take()
                    {
                        let active=protected.clone();
                        let serial=epoch.clone();
                        let before=serial.load(Ordering::Relaxed);
                        let scan=Instant::now() >= next_scan;
                        if scan { next_scan=Instant::now()+Duration::from_secs(600); }
                        maintenance.spawn_blocking(move || {
                            owned_ledger.touch(&active);
                            let result=if scan { Some(owned_ledger.maintain(&active,||serial.load(Ordering::Relaxed)==before)) }
                            else { owned_ledger.flush(); None };
                            (owned_ledger,result)
                        });
                    }
                }
                Some(result)=maintenance.join_next(),if !maintenance.is_empty()=>{
                    if let Ok((mut owned_ledger,sweep))=result {
                        owned_ledger.touch(&protected);
                        ledger=Some(owned_ledger);
                        if let Some((report,paths))=sweep {
                            disk_report=report;
                            if !paths.is_empty() {
                                let _=events.send(crate::Event::ArtworkCachePruned { paths });
                            }
                            if metrics_enabled { metrics.log(&dir,disk_report); }
                        }
                    }
                }
            }
        }
        if let Some(mut ledger) = ledger {
            let _ = tokio::task::spawn_blocking(move || ledger.flush()).await;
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
        let old = q.next_probe().unwrap();
        assert_eq!(old.0, "old");
        assert!(q.finish_probe(&old, false));
        assert_eq!(q.next_download().unwrap(), old);
        q.replace(vec![
            req("selected"),
            req("selected"),
            req("new"),
            req("old"),
        ]);
        let selected = q.next_probe().unwrap();
        assert_eq!(selected.0, "selected");
        assert!(q.finish_probe(&selected, true));
        let next = q.next_probe().unwrap();
        assert_eq!(next.0, "new");
        assert!(q.finish_probe(&next, false));
        assert_eq!(q.next_download().unwrap().0, "new");
        assert_eq!(q.downloading.len(), 2);
        // Warm requests have independent slots even with all network slots occupied.
        q.replace((0..10).map(|i| req(&i.to_string())).collect());
        assert!(q.downloading.is_empty());
        for _ in 0..PROBE_SLOTS {
            assert!(q.next_probe().is_some());
        }
        assert!(q.next_probe().is_none());
        q.replace(Vec::new());
        assert!(q.desired.is_empty());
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
            ValidatedImage::new(test_png())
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
                cached_request(&db, &http, &folder, &request).await == Some(path.clone()),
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
    fn list_preview_keeps_original_and_is_reused() -> Result<()> {
        let folder = std::env::temp_dir().join(format!(
            "nexus-media-preview-{}-{}",
            std::process::id(),
            crate::live::now()
        ));
        std::fs::create_dir_all(&folder)?;
        let big = folder.join("original.png");
        image::DynamicImage::new_rgba8(768, 384).save(&big)?;
        let before = std::fs::read(&big)?;
        let thumb = list_thumbnail(&big).expect("derived art");
        assert_eq!(image::image_dimensions(&thumb)?, (384, 192));
        assert_eq!(list_thumbnail(&big), Some(thumb.clone()));
        assert_eq!(std::fs::read(&big)?, before);
        std::fs::write(&thumb, b"broken preview")?;
        assert_eq!(list_thumbnail(&big), Some(thumb.clone()));
        assert!(valid_cached(&thumb));
        let small = folder.join("small.png");
        std::fs::write(&small, test_png())?;
        assert!(list_thumbnail(&small).is_none());
        std::fs::remove_dir_all(folder)?;
        Ok(())
    }
    #[tokio::test]
    async fn alias_preview_reuses_bounded_derivatives_and_keeps_original() -> Result<()> {
        let folder = std::env::temp_dir().join(format!(
            "nexus-prepared-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        std::fs::create_dir_all(&folder)?;
        let original = folder.join("art.png");
        image::DynamicImage::new_rgba8(2048, 1024).save(&original)?;
        let before = std::fs::read(&original)?;
        let http = Http::new()?;
        let (a, b) = tokio::join!(
            prepare_image(&http, original.clone()),
            prepare_image(&http, original.clone())
        );
        let a = a.expect("first preview");
        let b = b.expect("alias preview");
        assert_eq!(a.path, b.path);
        assert_eq!(a.thumbnail, b.thumbnail);
        assert_eq!(image::image_dimensions(&a.path)?, (1024, 512));
        assert_eq!(
            image::image_dimensions(a.thumbnail.as_ref().unwrap())?,
            (384, 192)
        );
        assert_eq!(http.images.prepared.lock().unwrap().len(), 1);
        assert_eq!(std::fs::read(&original)?, before);
        // Even a small GIF is given a single static PNG derivative rather than
        // asking GPUI to decode arbitrary numbers of animation frames.
        let gif = folder.join("animated.gif");
        image::DynamicImage::new_rgba8(24, 16).save_with_format(&gif, image::ImageFormat::Gif)?;
        let art = prepare_image(&http, gif.clone()).await.expect("static art");
        assert_ne!(art.path, gif);
        assert_eq!(image::image_dimensions(&art.path)?, (24, 16));
        assert_eq!(
            image::guess_format(&std::fs::read(&art.path)?)?,
            image::ImageFormat::Png
        );
        std::fs::remove_dir_all(folder)?;
        Ok(())
    }
    #[test]
    fn disk_probe_progress_is_independent_of_all_occupied_download_slots() {
        let req = |id: usize| (id.to_string(), Some(id.to_string()), None);
        let mut q = Queue::default();
        q.replace((0..12).map(req).collect());
        for _ in 0..DOWNLOAD_SLOTS {
            let item = q.next_probe().unwrap();
            assert!(q.finish_probe(&item, false));
            assert_eq!(q.next_download().unwrap(), item);
        }
        assert_eq!(q.downloading.len(), DOWNLOAD_SLOTS);
        assert!(q.next_download().is_none());
        let warm = q.next_probe().unwrap();
        assert_eq!(warm.0, "4");
        assert!(q.finish_probe(&warm, true));
        assert!(q.finished.contains_key(&warm));
        assert_eq!(q.downloading.len(), DOWNLOAD_SLOTS);
        q.replace(vec![req(4), req(9)]);
        assert!(q.downloading.is_empty());
        assert_eq!(q.next_probe().unwrap().0, "9");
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
