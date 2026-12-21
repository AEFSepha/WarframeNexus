use crate::Nexus;
use crate::i18n::child as tr;
use gpui::{Div, div, img, prelude::*, px, rgb, rgba};
use nexus_domain::live::MarketItem;
use nexus_glass::THEMES;

pub(crate) fn market_image_key(item: &MarketItem) -> String {
    format!("market:{}", item.id)
}
pub(crate) fn world_reward_key(reward: &serde_json::Value) -> &str {
    reward["countedItems"][0]["uniqueName"]
        .as_str()
        .or_else(|| reward["thumbnail"].as_str())
        .unwrap_or("")
}
impl Nexus {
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
        if let Some(path) = self.core.thumbnails.get(key) {
            visual = visual.child(
                img(path.clone())
                    .w_full()
                    .h_full()
                    .object_fit(gpui::ObjectFit::Contain),
            );
        } else {
            visual = visual.child(div().text_xs().text_color(rgb(t.muted)).child(tr("◇")));
        }
        visual
    }
    pub(crate) fn request_visible_images(&mut self) {
        let mut requests = Vec::new();
        if let Some(item) = &self.core.selected
            && (self.core.full_page || self.section == 1)
        {
            requests.push((item.id.clone(), Some(item.id.clone()), None));
        }
        match if self.core.full_page || self.comparison.open {
            usize::MAX
        } else {
            self.section
        } {
            1 => {
                if !self.core.full_page {
                    for item in self.core.items.iter().take(48) {
                        requests.push((item.id.clone(), Some(item.id.clone()), None));
                    }
                }
            }
            2 => {
                for item in self
                    .live
                    .relic_slots
                    .iter()
                    .take(self.players)
                    .filter_map(|s| s.item())
                {
                    requests.push((item.id.clone(), Some(item.id.clone()), None));
                }
                for slot in self.live.relic_slots.iter().take(self.players) {
                    if let Some(item) = slot.item() {
                        for reward in nexus_domain::relic::rewards(item).unwrap_or_default() {
                            requests.push((reward.id.clone(), Some(reward.id), None));
                        }
                    }
                }
                for item in self.live.relic_items.iter().take(48) {
                    requests.push((item.id.clone(), Some(item.id.clone()), None));
                }
            }
            3 => {
                if let Some(world) = &self.live.world {
                    for news in world.data["news"].as_array().into_iter().flatten().take(5) {
                        if let Some(url) = news["imageLink"].as_str() {
                            requests.push((url.into(), None, Some(url.into())));
                        }
                    }
                    for invasion in world.data["invasions"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter(|v| v["completed"].as_bool() != Some(true))
                        .take(24)
                    {
                        for side in ["attacker", "defender"] {
                            let reward = &invasion[side]["reward"];
                            let key = world_reward_key(reward);
                            if !key.is_empty() {
                                requests.push((
                                    key.into(),
                                    key.starts_with("/Lotus/").then(|| key.to_owned()),
                                    reward["thumbnail"].as_str().map(str::to_owned),
                                ));
                            }
                        }
                    }
                    for alert in world.data["alerts"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .take(12)
                    {
                        for reward in alert["mission"]["reward"]["countedItems"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .take(6)
                        {
                            if let Some(id) = reward["uniqueName"].as_str() {
                                requests.push((id.into(), Some(id.into()), None));
                            }
                        }
                    }
                }
            }
            4 => {
                for item in self
                    .live
                    .market_item
                    .iter()
                    .chain(self.live.market_items.iter().take(48))
                {
                    requests.push((
                        market_image_key(item),
                        item.game_ref
                            .starts_with("/Lotus/")
                            .then(|| item.game_ref.clone()),
                        item.image_url(),
                    ));
                }
            }
            7 => {
                if self.builds.slug.is_none()
                    && let Some(page) = &self.builds.snapshot
                {
                    for build in page.data.builds.iter().take(48) {
                        requests.push((build.item_id.clone(), Some(build.item_id.clone()), None));
                    }
                }
                if let Some(detail) = &self.builds.detail {
                    let id = &detail.data.summary.item_id;
                    requests.push((id.clone(), Some(id.clone()), None));
                }
                for item in self.builds.items.iter().take(24) {
                    requests.push((item.id.clone(), Some(item.id.clone()), None));
                }
            }
            5 => {
                if let Some(view) = &self.profile.view {
                    let tokens = nexus_domain::catalog::normalize(&self.profile.query);
                    for owned in view
                        .profile
                        .inventory
                        .iter()
                        .filter(|o| {
                            let name = view
                                .profile
                                .identities
                                .iter()
                                .find(|i| i.id == o.item_id)
                                .map(|i| i.name.as_str())
                                .unwrap_or(&o.item_id);
                            let text =
                                nexus_domain::catalog::normalize(&format!("{name} {}", o.item_id));
                            tokens.split_whitespace().all(|w| text.contains(w))
                        })
                        .skip(self.profile.offset)
                        .take(48)
                    {
                        requests.push((owned.item_id.clone(), Some(owned.item_id.clone()), None));
                    }
                }
            }
            8 if !self.editor.active => {
                for saved in self.editor.saved.iter().take(24) {
                    let id = &saved.item.id;
                    requests.push((id.clone(), Some(id.clone()), None));
                }
                for item in self.editor.items.iter().take(48) {
                    requests.push((item.id.clone(), Some(item.id.clone()), None));
                }
            }
            _ => {}
        }
        // A whole current-page batch replaces queued work from the previous view.
        let mut seen = std::collections::BTreeSet::new();
        requests.retain(|(key, _, _)| {
            !self.core.thumbnails.contains_key(key) && seen.insert(key.clone())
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
