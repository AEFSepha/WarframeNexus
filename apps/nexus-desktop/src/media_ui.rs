use crate::Nexus;
use crate::i18n::child as tr;
use gpui::{
    App, AppContext, Div, Entity, ImageCache, ImageCacheError, ImageCacheItem, RenderImage,
    Resource, Window, div, img, prelude::*, px, rgb, rgba,
};
use nexus_domain::live::MarketItem;
use nexus_glass::THEMES;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    path::PathBuf,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicU64, AtomicUsize, Ordering},
    },
    time::Instant,
};

pub(crate) type ImageRequest = (String, Option<String>, Option<String>);
/// Exact artwork demand, detail-quality flag, and optional viewport rank.
/// None rank means an immediate non-catalogue image (selected detail, equipped mod etc.).
pub(crate) type ImageDemand = (ImageRequest, bool, Option<usize>);
const PATH_LIMIT: usize = 1024;
const IMAGE_CACHE_LIMIT: usize = 256;
const IMAGE_BYTES_LIMIT: usize = 96 * 1024 * 1024;

// Opt-in aggregate diagnostics, intentionally excluding item IDs and URLs.
static METRICS_ENABLED: OnceLock<bool> = OnceLock::new();
static DECODED_BYTES: AtomicUsize = AtomicUsize::new(0);
static DECODED_ENTRIES: AtomicUsize = AtomicUsize::new(0);
static DECODED_EVICTIONS: AtomicU64 = AtomicU64::new(0);
static UI_METRICS: OnceLock<Mutex<UiMetrics>> = OnceLock::new();
fn metrics_enabled() -> bool {
    *METRICS_ENABLED
        .get_or_init(|| std::env::var("NEXUS_ARTWORK_METRICS").is_ok_and(|value| value == "1"))
}
#[derive(Default)]
struct UiMetrics {
    prepare_micros: Vec<u64>,
    demanded: usize,
    missing: usize,
    batches: u32,
}
fn percentile(values: &mut [u64], p: usize) -> u64 {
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
fn record_ui_metrics(start: Instant, demand: usize, missing: usize, sent: bool) {
    let micros = start.elapsed().as_micros().min(u128::from(u64::MAX)) as u64;
    if let Ok(mut metrics) = UI_METRICS
        .get_or_init(|| Mutex::new(UiMetrics::default()))
        .lock()
    {
        metrics.prepare_micros.push(micros);
        metrics.demanded += demand;
        metrics.missing += missing;
        metrics.batches += u32::from(sent);
        if metrics.prepare_micros.len() >= 120 {
            let mut sample = std::mem::take(&mut *metrics);
            let count = sample.prepare_micros.len();
            let p95 = percentile(&mut sample.prepare_micros, 95);
            let p99 = percentile(&mut sample.prepare_micros, 99);
            let text = format!(
                "Artwork UI samples={count} prepare_us_p95={p95} prepare_us_p99={p99} demanded={} missing={} queue_batches={} decoded_entries={} decoded_bytes={} evictions={}",
                sample.demanded,
                sample.missing,
                sample.batches,
                DECODED_ENTRIES.load(Ordering::Relaxed),
                DECODED_BYTES.load(Ordering::Relaxed),
                DECODED_EVICTIONS.load(Ordering::Relaxed)
            );
            // Logging is not included in the sample and does not block the UI.
            std::thread::spawn(move || crate::diagnostics::note(&text));
        }
    }
}

// GPUI's default image cache retains every decoded image. Use an owned cache
// with limits on both decoded bytes and entry count, and release atlas entries
// when images leave the recent working set. All artwork widgets share this.
#[derive(Default)]
pub(crate) struct ArtworkCache {
    entries: HashMap<Resource, CachedArt>,
    bytes: usize,
    frame: u64,
    /// A frame with no evictable entries cannot gain any older entries until
    /// advance(). Avoid rescanning the entire cache for every visible image.
    prune_exhausted_frame: Option<u64>,
}
struct CachedArt {
    item: ImageCacheItem,
    bytes: usize,
    used: u64,
}
impl ArtworkCache {
    pub(crate) fn new(cx: &mut App) -> Entity<Self> {
        let entity = cx.new(|_| Self::default());
        cx.observe_release(&entity, |cache, cx| {
            for (_, entry) in std::mem::take(&mut cache.entries) {
                if let Some(Ok(image)) = entry.item.get() {
                    cx.drop_image(image, None);
                }
            }
        })
        .detach();
        entity
    }
    pub(crate) fn advance(&mut self) {
        self.frame = self.frame.wrapping_add(1);
        self.prune_exhausted_frame = None;
        if metrics_enabled() {
            DECODED_BYTES.store(self.bytes, Ordering::Relaxed);
            DECODED_ENTRIES.store(self.entries.len(), Ordering::Relaxed);
        }
    }
    fn image_bytes(image: &RenderImage) -> usize {
        (0..image.frame_count())
            .filter_map(|index| image.as_bytes(index))
            .map(<[u8]>::len)
            .sum()
    }
    fn prune(&mut self, window: &mut Window, cx: &mut App) {
        if self.prune_exhausted_frame == Some(self.frame) {
            return;
        }
        while self.entries.len() > IMAGE_CACHE_LIMIT || self.bytes > IMAGE_BYTES_LIMIT {
            // Do not evict an image while the current/previous frame is using it.
            // Budgets are soft for one unusually large page; old pages are evicted.
            let Some(key) = self
                .entries
                .iter()
                .filter(|(_, entry)| self.frame.saturating_sub(entry.used) > 1)
                .min_by_key(|(_, entry)| entry.used)
                .map(|(key, _)| key.clone())
            else {
                self.prune_exhausted_frame = Some(self.frame);
                break;
            };
            if let Some(entry) = self.entries.remove(&key) {
                self.bytes = self.bytes.saturating_sub(entry.bytes);
                if metrics_enabled() {
                    DECODED_EVICTIONS.fetch_add(1, Ordering::Relaxed);
                }
                if let Some(Ok(image)) = entry.item.get() {
                    cx.drop_image(image, Some(window));
                }
            }
        }
    }
}
impl ImageCache for ArtworkCache {
    fn load(
        &mut self,
        resource: &Resource,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Result<Arc<RenderImage>, ImageCacheError>> {
        let entry = self
            .entries
            .entry(resource.clone())
            .or_insert_with(|| CachedArt {
                item: ImageCacheItem::new(resource, cx),
                bytes: 0,
                used: self.frame,
            });
        entry.used = self.frame;
        let result = entry.item.use_image(window);
        if entry.bytes == 0
            && let Some(Ok(image)) = &result
        {
            entry.bytes = Self::image_bytes(image);
            self.bytes = self.bytes.saturating_add(entry.bytes);
        }
        self.prune(window, cx);
        result
    }
}
pub(crate) fn market_image_key(item: &MarketItem) -> String {
    format!("market:{}", item.id)
}
pub(crate) fn world_reward_key(reward: &serde_json::Value) -> &str {
    reward["countedItems"][0]["uniqueName"]
        .as_str()
        .or_else(|| reward["thumbnail"].as_str())
        .unwrap_or("")
}
/// A bounded fixed-row viewport plus two adjacent rows. Every UI control
/// remains in the element tree; only image demand/decoding is virtualized.
#[derive(Clone, Debug)]
pub(crate) struct ArtworkWindow {
    item_count: usize,
    columns: usize,
    visible: std::ops::Range<usize>,
    overscan: std::ops::Range<usize>,
}
impl ArtworkWindow {
    const OVERSCAN_ROWS: usize = 2;
    fn with_visible(item_count: usize, columns: usize, first: usize, end: usize) -> Self {
        let columns = columns.max(1);
        let row_count = item_count.div_ceil(columns);
        let first = first.min(row_count);
        let end = end.max(first).min(row_count);
        Self {
            item_count,
            columns,
            visible: first..end,
            overscan: first.saturating_sub(Self::OVERSCAN_ROWS)
                ..end.saturating_add(Self::OVERSCAN_ROWS).min(row_count),
        }
    }
    fn from_geometry(
        item_count: usize,
        columns: usize,
        stride: f32,
        scroll_y: f32,
        height: f32,
    ) -> Self {
        let columns = columns.max(1);
        let rows = item_count.div_ceil(columns);
        if rows == 0 {
            return Self::with_visible(item_count, columns, 0, 0);
        }
        let stride = if stride.is_finite() && stride > 0. {
            stride
        } else {
            80.
        };
        let scroll = if scroll_y.is_finite() {
            (-scroll_y).max(0.)
        } else {
            0.
        };
        let height = if height.is_finite() && height > 0. {
            height
        } else {
            320.
        };
        let first = ((scroll / stride).floor() as usize).min(rows - 1);
        let end = (((scroll + height) / stride).ceil() as usize)
            .max(first + 1)
            .min(rows);
        Self::with_visible(item_count, columns, first, end)
    }
    pub(crate) fn for_scroll(
        item_count: usize,
        columns: usize,
        row_height: f32,
        gap: f32,
        handle: &gpui::ScrollHandle,
        initial_height: f32,
    ) -> Self {
        let columns = columns.max(1);
        let rows = item_count.div_ceil(columns);
        let bounds = handle.bounds();
        let height: f32 = bounds.size.height.into();
        let offset = handle.offset().y;
        // If the scroll container has direct children for items or rows, use
        // *actual* measured child geometry (handles arbitrary translated text).
        // Grid/nested wrapper layouts fall back to their specified fixed stride.
        let children = handle.children_count();
        if item_count > 0
            && height > 0.
            && (children == rows || children == item_count)
            && children <= 512
        {
            let mut first = None::<usize>;
            let mut last = None::<usize>;
            for index in 0..children {
                if let Some(item) = handle.bounds_for_item(index)
                    && item.bottom() + offset > bounds.top()
                    && item.top() + offset < bounds.bottom()
                {
                    let row = if children == item_count {
                        index / columns
                    } else {
                        index
                    };
                    first = Some(first.map_or(row, |old| old.min(row)));
                    last = Some(last.map_or(row, |old| old.max(row)));
                }
            }
            if let (Some(first), Some(last)) = (first, last) {
                return Self::with_visible(item_count, columns, first, last.saturating_add(1));
            }
        }
        Self::from_geometry(
            item_count,
            columns,
            row_height + gap,
            offset.into(),
            if height > 0. { height } else { initial_height },
        )
    }
    /// Visible rows precede forward overscan, then the nearest preceding rows.
    /// Offscreen rows never request or decode artwork and keep fixed placeholders.
    pub(crate) fn rank(&self, index: usize) -> Option<usize> {
        if index >= self.item_count {
            return None;
        }
        let row = index / self.columns;
        let col = index % self.columns;
        if !self.overscan.contains(&row) {
            return None;
        }
        let row_rank = if row >= self.visible.start {
            row - self.visible.start
        } else {
            self.overscan.end - self.visible.start + self.visible.start - row - 1
        };
        Some(row_rank.saturating_mul(self.columns).saturating_add(col))
    }
}
fn order_demands(
    mut demands: Vec<ImageDemand>,
    priority: &BTreeMap<String, usize>,
) -> Vec<ImageRequest> {
    // Primary portraits and selected items come first. In the catalogue, visible
    // rows precede the rest of the bounded page; elsewhere preserve render order.
    demands.sort_by_key(|(request, detail, rank)| {
        let rank = rank.or_else(|| priority.get(&request.0).copied());
        (!*detail, rank.is_some(), rank.unwrap_or_default())
    });
    let mut seen = BTreeSet::new();
    demands
        .into_iter()
        .map(|(r, _, _)| r)
        .filter(|r| seen.insert(r.0.clone()))
        .collect()
}
impl Nexus {
    fn image_request(&self, key: &str) -> Option<ImageRequest> {
        if key.is_empty() {
            return None;
        }
        if let Some(id) = key.strip_prefix("market:") {
            let item = self
                .live
                .market_item
                .iter()
                .chain(self.live.market_items.iter())
                .find(|item| item.id == id)?;
            return Some((
                key.into(),
                item.game_ref
                    .starts_with("/Lotus/")
                    .then(|| item.game_ref.clone()),
                item.image_url(),
            ));
        }
        if key.starts_with("ability:") {
            return Some((key.into(), None, None));
        }
        if key.starts_with("https://") {
            return Some((key.into(), None, Some(key.into())));
        }
        let fallback = if self.section == 3 {
            self.live.world.as_ref().and_then(|world| {
                world.data["invasions"]
                    .as_array()?
                    .iter()
                    .flat_map(|invasion| {
                        ["attacker", "defender"].map(|side| &invasion[side]["reward"])
                    })
                    .find(|reward| world_reward_key(reward) == key)
                    .and_then(|reward| reward["thumbnail"].as_str())
                    .map(str::to_owned)
            })
        } else {
            None
        };
        Some((key.into(), Some(key.into()), fallback))
    }
    /// Every widget records the exact key it actually renders, so filters,
    /// pagination, variants, inventory searches and modal details cannot diverge
    /// from a separate hand-maintained prefetch list.
    pub(crate) fn image_path(&self, key: &str, detail: bool) -> Option<PathBuf> {
        self.image_path_ranked(key, detail, None)
    }
    fn image_path_ranked(&self, key: &str, detail: bool, rank: Option<usize>) -> Option<PathBuf> {
        let request = self.image_request(key)?;
        let current = self
            .core
            .image_sources
            .get(key)
            .is_some_and(|(id, url)| id == &request.1 && url == &request.2);
        self.core
            .image_demand
            .borrow_mut()
            .push((request, detail, rank));
        if !current {
            return None;
        }
        if detail {
            self.core.thumbnails.get(key)
        } else {
            self.core.small_thumbnails.get(key)
        }
        .or_else(|| self.core.thumbnails.get(key))
        .cloned()
    }
    pub(crate) fn item_image(&self, key: &str, size: f32) -> Div {
        self.artwork_box(size, self.image_path(key, size > 128.))
    }
    pub(crate) fn item_image_if_visible(&self, key: &str, size: f32, rank: Option<usize>) -> Div {
        let path = rank.and_then(|rank| self.image_path_ranked(key, size > 128., Some(rank)));
        self.artwork_box(size, path)
    }
    fn artwork_box(&self, size: f32, path: Option<PathBuf>) -> Div {
        let t = THEMES[self.theme];
        let mut visual = div()
            .flex()
            .items_center()
            .justify_center()
            .size(px(size))
            .flex_shrink_0()
            .rounded_lg()
            .bg(rgba(t.surface));
        if let Some(path) = path {
            visual = visual.child(
                img(path)
                    .image_cache(&self.art_cache)
                    .w_full()
                    .h_full()
                    .object_fit(gpui::ObjectFit::Contain),
            );
        } else {
            visual = visual.child(div().text_xs().text_color(rgb(t.muted)).child(tr("?")));
        }
        visual
    }
    pub(crate) fn begin_image_frame(&mut self) {
        self.core.image_demand.get_mut().clear();
    }
    pub(crate) fn request_visible_images(&mut self) {
        let started = metrics_enabled().then(Instant::now);
        let priority = if self.section == 1 && !self.core.full_page && !self.comparison.open {
            self.library_artwork_priority()
        } else {
            BTreeMap::new()
        };
        let demands = std::mem::take(self.core.image_demand.get_mut());
        let mut requests = order_demands(demands, &priority);
        let demand_count = requests.len();
        // Both displayed sizes of an active item are protected. Dedup identical
        // files used by different IDs or reward aliases.
        let protected: Vec<_> = requests
            .iter()
            .filter(|(key, id, url)| {
                self.core
                    .image_sources
                    .get(key)
                    .is_some_and(|(old_id, old_url)| old_id == id && old_url == url)
            })
            .flat_map(|(key, _, _)| {
                self.core
                    .thumbnails
                    .get(key)
                    .into_iter()
                    .chain(self.core.small_thumbnails.get(key))
            })
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        self.core.image_clock = self.core.image_clock.wrapping_add(1);
        for (key, _, _) in &requests {
            self.core
                .image_recency
                .insert(key.clone(), self.core.image_clock);
        }
        // Keep path metadata bounded too, without removing cached files from disk.
        // Never evict images requested by the current view.
        if self.core.image_recency.len() > PATH_LIMIT {
            let mut older: Vec<_> = self
                .core
                .image_recency
                .iter()
                .filter(|(_, used)| **used != self.core.image_clock)
                .map(|(key, used)| (key.clone(), *used))
                .collect();
            older.sort_by_key(|(_, used)| *used);
            let remove = self.core.image_recency.len() - PATH_LIMIT;
            for (key, _) in older.into_iter().take(remove) {
                self.core.image_recency.remove(&key);
                self.core.image_sources.remove(&key);
                self.core.thumbnails.remove(&key);
                self.core.small_thumbnails.remove(&key);
            }
        }
        requests.retain(|(key, id, url)| {
            !(self.core.thumbnails.contains_key(key)
                && self
                    .core
                    .image_sources
                    .get(key)
                    .is_some_and(|(old_id, old_url)| old_id == id && old_url == url))
        });
        let missing_count = requests.len();
        let mut sent = false;
        if self.core.image_batch != requests
            || self.core.image_protected != protected
            || ((!requests.is_empty() || !protected.is_empty())
                && self.core.image_batch_time.elapsed() >= std::time::Duration::from_secs(60))
        {
            self.core.image_batch = requests.clone();
            self.core.image_protected = protected.clone();
            self.core.image_batch_time = std::time::Instant::now();
            sent = self
                .core
                .commands
                .send(nexus_data_sync::Command::ItemImages {
                    items: requests,
                    protected,
                })
                .is_ok();
        }
        if let Some(start) = started {
            record_ui_metrics(start, demand_count, missing_count, sent);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn advancing_cache_frame_allows_eviction_candidates_to_be_reconsidered() {
        let mut cache = ArtworkCache {
            prune_exhausted_frame: Some(0),
            ..Default::default()
        };
        cache.advance();
        assert_eq!(cache.frame, 1);
        assert_eq!(cache.prune_exhausted_frame, None);
    }

    #[test]
    fn diagnostic_percentiles_use_nearest_rank_and_handle_empty_samples() {
        let mut values: Vec<_> = (1..=100).rev().collect();
        assert_eq!(percentile(&mut values, 95), 95);
        assert_eq!(percentile(&mut values, 99), 99);
        assert_eq!(percentile(&mut [], 95), 0);
    }
    #[test]
    fn viewport_rank_stays_bounded_at_top_middle_and_end() {
        let top = ArtworkWindow::from_geometry(48, 1, 80., 0., 240.);
        assert_eq!(top.visible, 0..3);
        assert_eq!(top.overscan, 0..5);
        assert_eq!(top.rank(4), Some(4));
        assert_eq!(top.rank(5), None);
        let mid = ArtworkWindow::from_geometry(48, 2, 80., -800., 240.);
        assert_eq!(mid.visible, 10..13);
        assert_eq!(mid.overscan, 8..15);
        assert_eq!(mid.rank(20), Some(0));
        assert!(mid.rank(26) < mid.rank(18));
        assert_eq!(mid.rank(15), None);
        assert_eq!(mid.rank(30), None);
        let end = ArtworkWindow::from_geometry(48, 1, 80., -99999., 320.);
        assert_eq!(end.visible, 47..48);
        assert_eq!(end.rank(47), Some(0));
        assert_eq!(end.rank(0), None);
        assert_eq!(
            ArtworkWindow::from_geometry(0, 0, 80., f32::NAN, 0.).rank(0),
            None
        );
    }
    #[test]
    fn selected_details_precede_visible_rank_and_overscan() {
        let req = |id: &str, rank| ((id.to_owned(), Some(id.to_owned()), None), false, rank);
        let requests = order_demands(
            vec![
                req("before", Some(8)),
                req("visible", Some(0)),
                req("detail", None),
                req("detail", Some(1)),
            ],
            &BTreeMap::new(),
        );
        assert_eq!(
            requests.into_iter().map(|r| r.0).collect::<Vec<_>>(),
            ["detail", "visible", "before"]
        );
    }
    #[test]
    fn exact_demands_prioritize_detail_and_visible_rows_without_duplicate_keys() {
        let req = |id: &str, detail| ((id.to_owned(), Some(id.to_owned()), None), detail, None);
        let demands = vec![
            req("offscreen", false),
            req("next-row", false),
            req("selected", true),
            req("next-row", false),
        ];
        let priority = BTreeMap::from([("next-row".into(), 0), ("offscreen".into(), 1)]);
        let ordered = order_demands(demands, &priority);
        assert_eq!(
            ordered.into_iter().map(|r| r.0).collect::<Vec<_>>(),
            ["selected", "next-row", "offscreen"]
        );
    }
}
