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
    sync::Arc,
};

pub(crate) type ImageRequest = (String, Option<String>, Option<String>);
pub(crate) type ImageDemand = (ImageRequest, bool);
const PATH_LIMIT: usize = 1024;
const IMAGE_CACHE_LIMIT: usize = 256;
const IMAGE_BYTES_LIMIT: usize = 96 * 1024 * 1024;

// GPUI's default image cache retains every decoded image. Use an owned cache
// with limits on both decoded bytes and entry count, and release atlas entries
// when images leave the recent working set. All artwork widgets share this.
#[derive(Default)]
pub(crate) struct ArtworkCache {
    entries: HashMap<Resource, CachedArt>,
    bytes: usize,
    frame: u64,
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
    }
    fn image_bytes(image: &RenderImage) -> usize {
        (0..image.frame_count())
            .filter_map(|index| image.as_bytes(index))
            .map(<[u8]>::len)
            .sum()
    }
    fn prune(&mut self, window: &mut Window, cx: &mut App) {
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
                break;
            };
            if let Some(entry) = self.entries.remove(&key) {
                self.bytes = self.bytes.saturating_sub(entry.bytes);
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
fn order_demands(
    mut demands: Vec<ImageDemand>,
    priority: &BTreeMap<String, usize>,
) -> Vec<ImageRequest> {
    // Primary portraits and selected items come first. In the catalogue, visible
    // rows precede the rest of the bounded page; elsewhere preserve render order.
    demands
        .sort_by_key(|(r, detail)| (!*detail, priority.get(&r.0).copied().unwrap_or(usize::MAX)));
    let mut seen = BTreeSet::new();
    demands
        .into_iter()
        .map(|(r, _)| r)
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
        let request = self.image_request(key)?;
        let current = self
            .core
            .image_sources
            .get(key)
            .is_some_and(|(id, url)| id == &request.1 && url == &request.2);
        self.core.image_demand.borrow_mut().push((request, detail));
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
        let t = THEMES[self.theme];
        let mut visual = div()
            .flex()
            .items_center()
            .justify_center()
            .size(px(size))
            .flex_shrink_0()
            .rounded_lg()
            .bg(rgba(t.surface));
        if let Some(path) = self.image_path(key, size > 128.) {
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
        let mut priority = BTreeMap::new();
        if self.section == 1 && !self.core.full_page && !self.comparison.open {
            let columns = if self.core.grid {
                self.library_columns.max(1)
            } else {
                1
            };
            let stride = if self.core.grid { 272. } else { 88. };
            let first =
                ((-f32::from(self.core.result_scroll.offset().y)).max(0.) / stride) as usize;
            let count = self.core.items.len().min(48);
            let start = first.saturating_sub(1).saturating_mul(columns).min(count);
            for (index, item) in self.core.items[..count]
                .iter()
                .skip(start)
                .chain(self.core.items[..start].iter())
                .enumerate()
            {
                priority.insert(item.id.clone(), index);
            }
        }
        let demands = std::mem::take(self.core.image_demand.get_mut());
        let mut requests = order_demands(demands, &priority);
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
        if self.core.image_batch != requests
            || (!requests.is_empty()
                && self.core.image_batch_time.elapsed() >= std::time::Duration::from_secs(60))
        {
            self.core.image_batch = requests.clone();
            self.core.image_batch_time = std::time::Instant::now();
            let _ = self
                .core
                .commands
                .send(nexus_data_sync::Command::ItemImages { items: requests });
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_demands_prioritize_detail_and_visible_rows_without_duplicate_keys() {
        let req = |id: &str, detail| ((id.to_owned(), Some(id.to_owned()), None), detail);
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
