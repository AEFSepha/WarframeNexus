// Layout polish informed by unslop, Damir Sokolovsky (@heydamir), CC BY 4.0.
// https://github.com/heydamir/unslop
use crate::library_ui::library_control;
use crate::{
    Nexus,
    core_ui::{category_name, clean, name},
    i18n::child as tr,
};
use gpui::{Context, Div, div, img, prelude::*, px, rgb, rgba};
use nexus_domain::catalog::CatalogItem;
use nexus_glass::THEMES;

fn section(t: nexus_glass::Theme, title: &'static str) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_3()
        .p_4()
        .rounded(px(12.))
        .bg(rgba((t.background << 8) | 0x48))
        .border_1()
        .border_color(rgba(t.border))
        .child(
            div()
                .text_size(px(18.))
                .text_color(rgb(t.foreground))
                .child(tr(title)),
        )
}

impl Nexus {
    pub(crate) fn item_page_hero(&self, item: &CatalogItem) -> Div {
        let t = THEMES[self.theme];
        let mut visual = div()
            .flex()
            .items_center()
            .justify_center()
            .w(px(if self.compact { 96. } else { 176. }))
            .h(px(if self.compact { 96. } else { 176. }))
            .flex_shrink_0();
        let path = self
            .core
            .image
            .as_ref()
            .or_else(|| self.core.thumbnails.get(&item.id));
        if let Some(path) = path {
            visual = visual.child(
                img(path.clone())
                    .size_full()
                    .object_fit(gpui::ObjectFit::Contain),
            );
        } else {
            visual = visual.child(div().text_3xl().text_color(rgb(t.muted)).child("◇"));
        }
        let description = if crate::i18n::is_english() || item.description_ru.is_empty() {
            &item.description
        } else {
            &item.description_ru
        };
        let mut identity = div()
            .flex()
            .flex_col()
            .gap_2()
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(t.muted))
                    .child(tr(category_name(&item.category).to_owned())),
            )
            .child(
                div()
                    .text_size(px(if self.compact { 26. } else { 32. }))
                    .line_height(px(38.))
                    .text_color(rgb(t.foreground))
                    .child(tr(name(item).to_owned())),
            )
            .when(name(item) != item.name, |el| {
                el.child(
                    div()
                        .text_sm()
                        .text_color(rgb(t.muted))
                        .child(item.name.clone()),
                )
            });
        if !self.compact && !description.is_empty() {
            identity = identity.child(
                div()
                    .text_size(px(15.))
                    .line_height(px(22.))
                    .line_clamp(3)
                    .child(tr(clean(description))),
            );
        }
        let owned = self
            .profile
            .view
            .as_ref()
            .and_then(|v| v.profile.inventory.iter().find(|o| o.item_id == item.id));
        let mut facts = div()
            .flex()
            .flex_wrap()
            .gap_4()
            .text_xs()
            .text_color(rgb(t.muted));
        if let Some(rank) = item.data["masteryReq"].as_u64() {
            facts = facts.child(tr(format!("Ранг мастерства · {rank}")));
        }
        if let Some(owned) = owned {
            facts = facts.child(tr(format!(
                "В коллекции · {}{}",
                owned.quantity,
                if owned.mastered {
                    " · освоено"
                } else {
                    ""
                }
            )));
        }
        if let Some(tradable) = item.data["tradable"].as_bool() {
            facts = facts.child(tr(if tradable {
                "Можно обменивать"
            } else {
                "Не обменивается"
            }));
        }
        identity = identity.child(facts);
        div()
            .flex()
            .items_center()
            .gap_6()
            .p_5()
            .rounded(px(16.))
            .border_1()
            .border_color(rgba(t.border))
            .bg(rgba(t.surface))
            .child(visual)
            .child(identity)
    }

    pub(crate) fn item_page_tabs(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        div()
            .flex()
            .flex_wrap()
            .gap_2()
            .border_b_1()
            .border_color(rgba(t.border))
            .children(
                [
                    "Характеристики",
                    "Где добыть",
                    "Рецепт",
                    "Билды",
                    "Источник",
                ]
                .into_iter()
                .enumerate()
                .map(|(tab, label)| {
                    library_control(t, self.core.detail_tab == tab)
                        .id(("item-tab", tab))
                        .rounded_none()
                        .border_0()
                        .border_b_2()
                        .bg(rgba(0))
                        .border_color(rgba(if self.core.detail_tab == tab {
                            (t.accent << 8) | 0xff
                        } else {
                            0
                        }))
                        .child(tr(label))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.core.detail_tab = tab;
                            this.core.full_scroll.set_offset(Default::default());
                            cx.notify();
                        }))
                }),
            )
    }

    pub(crate) fn item_overview(&self, item: &CatalogItem) -> Div {
        let t = THEMES[self.theme];
        let mut stats = section(t, "Характеристики")
            .flex_1()
            .min_w_0()
            .gap_0()
            .when(self.compact, |el| el.w_full());
        let mut count = 0;
        for (key, label) in [
            ("type", "Тип"),
            ("rarity", "Редкость"),
            ("baseDrain", "Базовая вместимость"),
            ("fusionLimit", "Максимальный ранг"),
            ("polarity", "Полярность"),
            ("masteryReq", "Ранг мастерства"),
            ("health", "Здоровье"),
            ("shield", "Щиты"),
            ("armor", "Броня"),
            ("power", "Энергия"),
            ("sprintSpeed", "Скорость бега"),
            ("criticalChance", "Критический шанс"),
            ("criticalMultiplier", "Критический множитель"),
            ("procChance", "Шанс статуса"),
            ("fireRate", "Скорострельность"),
            ("magazineSize", "Магазин"),
            ("reloadTime", "Перезарядка, с"),
            ("buildPrice", "Изготовление, кредиты"),
            ("buildTime", "Изготовление, с"),
            ("ducats", "Дукаты"),
        ] {
            if let Some(value) = item.data.get(key).filter(|v| !v.is_null()) {
                let value = if matches!(key, "criticalChance" | "procChance") && value.is_number() {
                    format!("{:.1}%", value.as_f64().unwrap_or_default() * 100.)
                } else {
                    value
                        .as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| value.to_string())
                };
                stats = stats.child(
                    div()
                        .flex()
                        .justify_between()
                        .items_center()
                        .gap_4()
                        .py_2()
                        .border_b_1()
                        .border_color(rgba((t.foreground << 8) | 0x0c))
                        .text_sm()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_color(rgb(t.muted))
                                .child(tr(label)),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_color(rgb(t.foreground))
                                .when(key == "polarity", |row| {
                                    row.child(crate::polarity_ui::labeled(
                                        Some(&value),
                                        t.foreground,
                                        18.,
                                    ))
                                })
                                .when(key != "polarity", |row| row.child(tr(value))),
                        ),
                );
                count += 1;
            }
        }
        if count == 0 {
            stats = stats.child(
                div()
                    .mt_3()
                    .text_sm()
                    .text_color(rgb(t.muted))
                    .child(tr("В каталоге нет числовых характеристик этого предмета")),
            );
        }
        let description = if crate::i18n::is_english() || item.description_ru.is_empty() {
            &item.description
        } else {
            &item.description_ru
        };
        let mut narrative = div()
            .flex()
            .flex_col()
            .gap_4()
            .flex_1()
            .min_w_0()
            .when(self.compact, |el| el.w_full());
        if !description.is_empty() {
            narrative = narrative.child(
                section(t, "Описание").child(
                    div()
                        .text_size(px(15.))
                        .line_height(px(24.))
                        .child(tr(clean(description))),
                ),
            );
        }
        let localized = if crate::i18n::is_english() {
            &item.data
        } else {
            &item.data["_ru"]
        };
        if let Some(passive) = localized["passiveDescription"]
            .as_str()
            .or_else(|| item.data["passiveDescription"].as_str())
        {
            narrative = narrative.child(
                section(t, "Пассивная способность").child(
                    div()
                        .text_sm()
                        .line_height(px(22.))
                        .child(tr(clean(passive))),
                ),
            );
        }
        if let Some(abilities) = item.data["abilities"].as_array().filter(|a| !a.is_empty()) {
            let mut list = section(t, "Способности");
            for ability in abilities {
                let translation = if crate::i18n::is_english() {
                    None
                } else {
                    item.data["_ru"]["abilities"].as_array().and_then(|list| {
                        list.iter()
                            .find(|ru| ru["abilityUniqueName"] == ability["uniqueName"])
                    })
                };
                let title = translation
                    .and_then(|ru| ru["abilityName"].as_str())
                    .or_else(|| ability["name"].as_str())
                    .unwrap_or("Способность");
                let description = translation
                    .and_then(|ru| ru["description"].as_str())
                    .or_else(|| ability["description"].as_str())
                    .unwrap_or_default();
                list = list.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .py_3()
                        .border_t_1()
                        .border_color(rgba(t.border))
                        .child(div().text_size(px(16.)).child(tr(title.to_owned())))
                        .child(
                            div()
                                .text_sm()
                                .line_height(px(22.))
                                .text_color(rgb(t.muted))
                                .child(tr(clean(description))),
                        ),
                );
            }
            narrative = narrative.child(list);
        }
        div()
            .flex()
            .gap_4()
            .when(self.compact, |el| el.flex_col())
            .items_start()
            .child(stats)
            .child(narrative)
    }
}
