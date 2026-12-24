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
        let path = if size <= 128. {
            self.core.small_thumbnails.get(key)
        } else {
            None
        }
        .or_else(|| self.core.thumbnails.get(key));
        if let Some(path) = path {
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
                    // Prioritize rows near the current scroll position, then prefetch
                    // the bounded remainder. Using an estimate rather than clipping
                    // the page avoids losing images during animated window resizing.
                    let columns = if self.core.grid {
                        self.library_columns.max(1)
                    } else {
                        1
                    };
                    let stride = if self.core.grid { 272. } else { 88. };
                    let first = ((-f32::from(self.core.result_scroll.offset().y)).max(0.) / stride)
                        as usize;
                    let count = self.core.items.len().min(48);
                    let start = first.saturating_sub(1).saturating_mul(columns).min(count);
                    for item in self.core.items[..count]
                        .iter()
                        .skip(start)
                        .chain(self.core.items[..start].iter())
                    {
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
                let players = if self.relic_analysis_tab == 0 {
                    1
                } else {
                    self.players
                };
                for slot in self.live.relic_slots.iter().take(players) {
                    if let Some(item) = slot.item() {
                        for reward in nexus_domain::relic::rewards(item).unwrap_or_default() {
                            let art = reward.image_id().to_owned();
                            requests.push((art.clone(), Some(art), None));
                        }
                    }
                }
                for item in self.live.relic_items.iter().take(48) {
                    requests.push((item.id.clone(), Some(item.id.clone()), None));
                }
            }
            3 => {
                if let Some(world) = &self.live.world {
                    for news in world.data["news"].as_array().into_iter().flatten().take(16) {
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
                    let config = &detail.data.config;
                    let variant = config["variants"]
                        .as_array()
                        .and_then(|v| v.get(self.builds.variant))
                        .unwrap_or(config);
                    let shard_source = variant
                        .get("shards")
                        .or_else(|| {
                            variant["formIndex"]
                                .as_u64()
                                .and_then(|i| config["formShards"].get(i.to_string()))
                        })
                        .or_else(|| config.get("shards"));
                    for shard in shard_source
                        .filter(|_| detail.data.summary.category == "warframes")
                        .and_then(serde_json::Value::as_array)
                        .into_iter()
                        .flatten()
                        .take(5)
                    {
                        if let Some(key) = crate::builds_mods_ui::shard_icon_id(
                            shard["color"].as_str().unwrap_or(""),
                            shard["tauforged"].as_bool().unwrap_or(false),
                        ) {
                            requests.push((key.clone(), Some(key), None));
                        }
                    }
                    for ability in variant["helminth"]
                        .as_object()
                        .into_iter()
                        .flat_map(|m| m.values())
                        .take(8)
                    {
                        if let Some(image) = crate::builds_mods_ui::ability_image(
                            crate::helminth_ui::community_key(ability),
                        ) {
                            requests.push((format!("ability:{image}"), None, None));
                        }
                    }
                }
                for item in self.builds.items.iter().take(24) {
                    requests.push((item.id.clone(), Some(item.id.clone()), None));
                }
            }
            5 => {
                if let Some(view) = &self.profile.view {
                    let tokens = nexus_domain::catalog::normalize(&self.profile.query);
                    if let Some((identity, _)) = &self.profile.editing {
                        requests.push((identity.id.clone(), Some(identity.id.clone()), None));
                    }
                    if self.profile.collection_tab == 1 {
                        for id in view
                            .plan
                            .missing
                            .keys()
                            .filter(|id| {
                                let label =
                                    view.recipes.get(*id).map(|r| r.name.as_str()).unwrap_or(id);
                                let text =
                                    nexus_domain::catalog::normalize(&format!("{label} {id}"));
                                tokens.split_whitespace().all(|w| text.contains(w))
                            })
                            .skip(self.profile.offset)
                            .take(48)
                        {
                            requests.push((id.clone(), Some(id.clone()), None));
                        }
                    } else {
                        for owned in view
                            .profile
                            .inventory
                            .iter()
                            .filter(|o| {
                                self.profile.collection_tab != 2
                                    || view.plan.reserved.get(&o.item_id).copied().unwrap_or(0) > 0
                            })
                            .filter(|o| {
                                let name = view
                                    .profile
                                    .identities
                                    .iter()
                                    .find(|i| i.id == o.item_id)
                                    .map(|i| i.name.as_str())
                                    .unwrap_or(&o.item_id);
                                let text = nexus_domain::catalog::normalize(&format!(
                                    "{name} {}",
                                    o.item_id
                                ));
                                tokens.split_whitespace().all(|w| text.contains(w))
                            })
                            .skip(self.profile.offset)
                            .take(48)
                        {
                            requests.push((
                                owned.item_id.clone(),
                                Some(owned.item_id.clone()),
                                None,
                            ));
                        }
                    }
                }
            }
            6 => {
                if let Some(view) = &self.profile.view {
                    for id in view
                        .profile
                        .goals
                        .iter()
                        .map(|g| &g.item_id)
                        .take(48)
                        .chain(
                            view.plan
                                .missing
                                .keys()
                                .skip(crate::planner_ui::page_offset(
                                    view.plan.missing.len(),
                                    self.profile.planner_offset,
                                ))
                                .take(nexus_domain::planner_market::PAGE_SIZE),
                        )
                    {
                        requests.push((id.clone(), Some(id.clone()), None));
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
            8 => {
                if let Some(draft) = &self.editor.draft {
                    requests.push((draft.item.id.clone(), Some(draft.item.id.clone()), None));
                    if self.editor.boost_panel == 3
                        && nexus_domain::editor_upgrades::supports_shards(&draft.item)
                    {
                        for (color, _) in nexus_domain::editor_upgrades::COLORS {
                            for tau in [false, true] {
                                if let Some(key) = crate::builds_mods_ui::shard_icon_id(color, tau)
                                {
                                    requests.push((key.clone(), Some(key), None));
                                }
                            }
                        }
                    } else if self.editor.boost_panel == 4 {
                        if let Some(selected)=draft.configs.get(self.editor.index).and_then(|c|c[nexus_domain::editor_upgrades::helminth_key(&draft.item)]["ability"].as_str()).and_then(crate::builds_mods_ui::ability_image) {
                            requests.push((format!("ability:{selected}"),None,None));
                        }
                        let query = nexus_domain::catalog::normalize(&self.editor.helminth_query);
                        for (id, label) in nexus_domain::editor_upgrades::ABILITIES {
                            if crate::helminth_ui::matches_query(id, label, &query)
                                && let Some(image) = crate::builds_mods_ui::ability_image(id)
                            {
                                requests.push((format!("ability:{image}"), None, None));
                            }
                        }
                    }
                    let selected = self.editor.selected.as_deref().unwrap_or("normal-0");
                    let query = nexus_domain::catalog::normalize(&self.editor.query);
                    for item in self
                        .editor
                        .mods
                        .iter()
                        .filter(|item| {
                            nexus_domain::editor::compatible(&draft.item, &item.data, selected)
                                .is_ok()
                        })
                        .filter(|item| {
                            query.is_empty()
                                || nexus_domain::catalog::normalize(&format!(
                                    "{} {}",
                                    item.name, item.name_ru
                                ))
                                .contains(&query)
                        })
                        .take(48)
                    {
                        requests.push((item.id.clone(), Some(item.id.clone()), None));
                    }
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
