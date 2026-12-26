//! Prime tracking uses the existing local favourites and world/catalog snapshots.
use crate::{
    Nexus,
    design_ui::{accessible_button, panel},
    i18n::{choose, local_datetime},
};
use gpui::{Context, Div, IntoElement, div, prelude::*, rgb, rgba};
use nexus_domain::{
    catalog::{CatalogItem, normalize},
    mastery::MasteryEntry,
    prime_vault::{
        self, Availability, Currency, MissionEvidence, Rotation, RotationSource, VaultAssessment,
        VaultBasis, VaultStatus,
    },
};
use nexus_glass::{THEMES, Theme};

fn label(status: Availability) -> &'static str {
    match status {
        Availability::Resurgence => choose("В продаже у Варзии", "At Varzia now"),
        Availability::Legends => choose(
            "Prime Legends · постоянный доступ",
            "Prime Legends · permanent access",
        ),
        Availability::Railjack => choose(
            "Рейлджек · постоянный доступ",
            "Railjack · permanent access",
        ),
        Availability::Evergreen => {
            choose("Постоянное предложение Варзии", "Permanent Varzia offer")
        }
        Availability::MissionRelics => {
            choose("Части в реликвиях миссий", "Parts in mission relics")
        }
        Availability::PartialMissionRelics => {
            choose("Часть компонентов в миссиях", "Some components in missions")
        }
        Availability::LastSeen => choose("В последнем снимке Варзии", "In last Varzia snapshot"),
        Availability::CatalogueActive => choose(
            "Обычная ротация · по каталогу",
            "Regular rotation · catalogue",
        ),
        Availability::Vaulted => choose("В хранилище · по каталогу", "Vaulted · catalogue"),
        Availability::Founders => choose("Набор основателей", "Founders exclusive"),
        Availability::Other => choose(
            "Особый источник · не ротация",
            "Special source · not a rotation",
        ),
        Availability::Unknown => choose("Ротация не подтверждена", "Rotation unconfirmed"),
    }
}
const GROUPS: [Availability; 12] = [
    Availability::Resurgence,
    Availability::Legends,
    Availability::Railjack,
    Availability::Evergreen,
    Availability::MissionRelics,
    Availability::PartialMissionRelics,
    Availability::LastSeen,
    Availability::CatalogueActive,
    Availability::Vaulted,
    Availability::Founders,
    Availability::Other,
    Availability::Unknown,
];
fn note(t: Theme, text: impl Into<gpui::SharedString>) -> Div {
    div().text_xs().text_color(rgb(t.muted)).child(text.into())
}
fn heading(t: Theme, text: impl Into<gpui::SharedString>) -> Div {
    div()
        .text_sm()
        .text_color(rgb(t.foreground))
        .child(text.into())
}
fn vault_label(status: VaultStatus) -> &'static str {
    match status {
        VaultStatus::Yes => choose("В Прайм-хранилище: Да", "In the Prime Vault: Yes"),
        VaultStatus::No => choose("В Прайм-хранилище: Нет", "In the Prime Vault: No"),
        VaultStatus::Unknown => choose(
            "В Прайм-хранилище: Неизвестно",
            "In the Prime Vault: Unknown",
        ),
        VaultStatus::NotApplicable => choose(
            "В Прайм-хранилище: Не применяется",
            "In the Prime Vault: Not applicable",
        ),
    }
}
fn vendor_source(source: RotationSource) -> &'static str {
    match source {
        RotationSource::DigitalExtremes => choose(
            "Digital Extremes · официальный Worldstate",
            "Digital Extremes · official Worldstate",
        ),
        RotationSource::WarframeStat => "WarframeStat.us",
    }
}
fn vault_basis(
    assessment: VaultAssessment,
    catalogue_value: Option<bool>,
    catalogue_at: Option<i64>,
    mission: MissionEvidence,
) -> String {
    let mut basis = match assessment.basis {
        VaultBasis::Founders => choose("Набор основателей не относится к обычной ротации Prime Vault.", "Founders equipment is outside the regular Prime Vault rotation.").to_owned(),
        VaultBasis::DependentOrSpecial => choose("Нет отдельного рецепта: снаряжение в комплекте или с особым источником, не самостоятельная ротация.", "No separate recipe: bundled or special-source equipment, not its own rotation.").to_owned(),
        VaultBasis::Legends => choose("Digital Extremes, Update 45: постоянный выход из хранилища через Prime Legends.", "Digital Extremes, Update 45: permanently unvaulted through Prime Legends.").to_owned(),
        VaultBasis::Railjack => choose("Digital Extremes, Update 29.10: постоянный выход из хранилища через реликвии Рейлджека.", "Digital Extremes, Update 29.10: permanently unvaulted through Railjack relics.").to_owned(),
        VaultBasis::MissionTable => format!("{} {}/{}. {}",choose("Таблицы DE подтверждают реликвии миссий для прямых частей рецепта:","DE tables confirm mission relics for direct recipe parts:"),mission.found,mission.total,choose("Это приоритетнее старой каталожной отметки.","This takes precedence over an old catalogue flag.")),
        VaultBasis::TemporaryRotation => choose("Временное возвращение ранее закрытого Prime через Варзию; это не постоянный вывод из хранилища.", "Temporary return of vaulted Prime through Varzia; not a permanent unvaulting.").to_owned(),
        VaultBasis::Catalogue => choose("Состояние по свежей отметке игрового каталога WFCD. Способы получения указаны отдельно.", "Status from a fresh WFCD game-catalogue flag. Acquisition routes are shown separately.").to_owned(),
        VaultBasis::Unknown => choose("Нет свежего подтверждения статуса. Отсутствие источника не доказывает закрытие хранилища.", "No fresh confirmation of the status. Missing sources do not prove vaulting.").to_owned(),
    };
    if let Some(at) = assessment.observed_at {
        basis.push_str(&format!(
            " · {} {}",
            choose("снимок:", "snapshot:"),
            local_datetime(at)
        ));
    }
    if assessment.basis != VaultBasis::Catalogue
        && let (Some(flag), Some(at)) = (catalogue_value, catalogue_at)
    {
        basis.push_str(&format!(
            " · {} {} ({})",
            choose("Отметка каталога:", "Catalogue flag:"),
            if flag {
                choose("Да", "Yes")
            } else {
                choose("Нет", "No")
            },
            local_datetime(at)
        ));
    }
    basis
}
fn status_hint(status: Availability, mission: MissionEvidence, rotation_fresh: bool) -> String {
    match status {
        Availability::Resurgence => choose("Реликвии этой ротации покупаются за Ая; готовые предметы за Королевскую Ая. Для конкретной части смотри состав реликвии.", "Rotation relics can be bought for Aya; finished gear for Regal Aya. Check the relic rewards for specific parts.").into(),
        Availability::Legends => choose("Постоянные реликвии Prime Legends: миссии Периты или Катулласт за репутацию. Готовые предметы доступны в наборах Варзии за Королевскую Ая.", "Permanent Prime Legends relics: Perita missions or Catulast for Standing. Finished gear is available in Varzia's Regal Aya packs.").into(),
        Availability::Railjack => choose("Реликвии постоянно доступны в заданиях Рейлджека; это не месячная ротация Варзии.", "Relics are permanently available in Railjack missions; this is not Varzia monthly rotation.").into(),
        Availability::Evergreen => choose("Постоянная покупка у Варзии за Королевскую Ая, отдельно от месячной ротации.", "Permanent purchase at Varzia for Regal Aya, separate from the monthly rotation.").into(),
        Availability::MissionRelics | Availability::PartialMissionRelics => format!("{} {}/{} · {}",choose("Подтверждённые части рецепта с реликвиями миссий:","Recipe parts with confirmed mission relics:"),mission.found,mission.total,choose("по снимку таблиц, не гарантия всех ресурсов", "table snapshot; not a guarantee of all ingredients")),
        Availability::LastSeen => choose("Сохранено в прежнем снимке Варзии. Текущая продажа не подтверждена.","Observed in a previous Varzia snapshot. Current sale is unconfirmed.").into(),
        Availability::Vaulted if rotation_fresh => choose("Каталог отмечает хранилище; в свежем списке Варзии отдельной продажи нет. Сохранившиеся реликвии можно открыть или обменять.", "Catalogue marks as vaulted; no individual listing in the fresh Varzia snapshot. Existing relics can still be opened or traded.").into(),
        Availability::Vaulted => choose("Каталог отмечает хранилище; свежего списка Варзии нет. Нельзя делать вывод о текущей продаже. Сохранившиеся реликвии можно открыть или обменять.","Catalogue marks as vaulted; no fresh Varzia list. Current sale is unknown. Existing relics can still be opened or traded.").into(),
        Availability::CatalogueActive => choose("Каталог не отмечает предмет в хранилище. Отдельно проверяй места добычи нужных частей.", "Catalogue does not mark this equipment vaulted. Check individual part drop locations.").into(),
        Availability::Founders => choose("Особое снаряжение Founders; не входит в обычные ротации Prime.", "Founders equipment is outside regular Prime rotations.").into(),
        Availability::Other => choose("Особый источник или снаряжение в комплекте. Отсутствие рецепта не означает недоступность.","Special source or bundled equipment. An absent recipe does not mean unobtainable.").into(),
        Availability::Unknown => choose("Доступных сведений недостаточно для точной оценки ротации.","Insufficient evidence to determine the rotation.").into(),
    }
}
impl Nexus {
    fn prime_watch_button(
        &self,
        id: &str,
        scope: &str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let t = THEMES[self.theme];
        let watched = self.core.favorites.contains(id);
        let enabled = self.core.shortcuts_ready && !self.core.favorite_busy;
        let subject = id.to_owned();
        let text = if watched {
            choose("Отслеживается", "Watching")
        } else {
            choose("Следить", "Watch")
        };
        accessible_button(
            t,
            watched,
            gpui::SharedString::from(format!("prime-watch-{scope}-{id}")),
            if watched {
                choose("Перестать отслеживать", "Stop watching")
            } else {
                choose("Отслеживать ротацию", "Watch rotation")
            },
        )
        .text_xs()
        .flex_shrink_0()
        .opacity(if enabled { 1. } else { 0.5 })
        .child(text)
        .on_click(cx.listener(move |this, _, _, cx| {
            if !this.core.shortcuts_ready || this.core.favorite_busy {
                return;
            }
            this.core.favorite_busy = true;
            this.core.error = None;
            if this
                .core
                .commands
                .send(nexus_data_sync::Command::LibraryFavorite {
                    id: subject.clone(),
                    favorite: !watched,
                })
                .is_err()
            {
                this.core.favorite_busy = false;
                this.core.error = Some(
                    choose(
                        "Сервис библиотеки недоступен",
                        "Library service unavailable",
                    )
                    .into(),
                );
            }
            cx.notify();
        }))
    }
    fn prime_rotation(&self) -> Option<Rotation> {
        Rotation::choose(
            self.live.world.as_ref().and_then(Rotation::from_snapshot),
            self.live
                .world_cycles
                .as_ref()
                .and_then(|s| s.data.prime_rotation.clone()),
            nexus_data_sync::live::now(),
        )
    }
    fn prime_row_status(
        &self,
        entry: &MasteryEntry,
        rotation: Option<&Rotation>,
        now: i64,
    ) -> Availability {
        let p = &entry.item;
        prime_vault::availability(
            &p.identity.id,
            prime_vault::current_catalogue_flag(p.vaulted, self.core.stats.last_sync, now),
            p.recipe,
            p.prime_mission,
            rotation,
            now,
        )
    }
    fn prime_equipment_row(
        &self,
        entry: &MasteryEntry,
        status: Availability,
        rotation: Option<&Rotation>,
        now: i64,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = THEMES[self.theme];
        let p = &entry.item;
        let id = p.identity.id.clone();
        let display = if crate::i18n::is_english() {
            p.name_en.clone()
        } else {
            p.identity.name.clone()
        };
        let mission = p.prime_mission;
        let assessment = prime_vault::vault_status(
            &id,
            p.vaulted,
            p.recipe,
            self.core.stats.last_sync,
            mission,
            rotation,
            now,
        );
        let mut detail = format!("{} · {}", vault_label(assessment.status), label(status));
        if let Some(offer) = rotation
            .filter(|r| r.current(now))
            .and_then(|r| r.offer(&id).or_else(|| r.evergreen_offer(&id)))
            && offer.currency == Currency::RegalAya
        {
            detail.push_str(&format!(
                " · {} {}",
                offer.cost,
                choose("Королевская Ая", "Regal Aya")
            ));
        }
        if mission.found > 0 {
            detail.push_str(&format!(
                " · {}/{} {}",
                mission.found,
                mission.total,
                choose("частей в таблицах", "parts in tables")
            ));
        }
        let show_image =
            status == Availability::Resurgence && rotation.is_some_and(|r| r.current(now));
        let action = accessible_button(
            t,
            false,
            gpui::SharedString::from(format!("prime-item-{id}")),
            display.clone(),
        )
        .flex_1()
        .min_w_0()
        .justify_start()
        .text_sm()
        .child(
            div()
                .flex()
                .gap_3()
                .items_center()
                .min_w_0()
                .when(show_image, |e| e.child(self.item_image(&id, 40.)))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .min_w_0()
                        .child(div().text_sm().line_clamp(1).child(display))
                        .child(note(t, detail)),
                ),
        )
        .on_click(cx.listener({
            let id = id.clone();
            move |this, _, _, cx| this.open_full_item(id.clone(), cx)
        }));
        div()
            .flex()
            .items_center()
            .gap_2()
            .flex_wrap()
            .py_2()
            .border_b_1()
            .border_color(rgba((t.foreground << 8) | 0x12))
            .child(action)
            .child(self.prime_watch_button(&id, "list", cx))
    }
    pub(crate) fn prime_vault_view(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let now = nexus_data_sync::live::now();
        let rotation = self.prime_rotation();
        let fresh = rotation.as_ref().is_some_and(|r| r.current(now));
        let mut header = panel(t)
            .gap_2()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .text_lg()
                            .child(choose("Ротация Варзии", "Varzia rotation")),
                    )
                    .child(
                        accessible_button(
                            t,
                            false,
                            "prime-refresh",
                            choose("Обновить ротацию", "Refresh rotation"),
                        )
                        .text_xs()
                        .opacity(if self.live.world_loading { 0.5 } else { 1. })
                        .child(if self.live.world_loading {
                            choose("Загрузка…", "Loading…")
                        } else {
                            choose("Обновить", "Refresh")
                        })
                        .on_click(cx.listener(|this, _, _, cx| this.refresh_world(true, cx))),
                    ),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(rgb(if fresh { t.accent } else { t.muted }))
                    .child(if fresh {
                        choose("Подтверждено свежим снимком", "Confirmed by fresh snapshot")
                    } else {
                        choose(
                            "Текущая ротация не подтверждена",
                            "Current rotation unconfirmed",
                        )
                    }),
            );
        if let Some(r) = &rotation {
            header = header.child(note(
                t,
                format!(
                    "{} · {} {} – {} · {} {}",
                    vendor_source(r.source),
                    choose("Период:", "Window:"),
                    local_datetime(r.activation),
                    local_datetime(r.expiry),
                    choose("Снимок:", "Snapshot:"),
                    local_datetime(r.source_at.unwrap_or(r.fetched_at))
                ),
            ));
            let mut rows = div().flex().flex_col().gap_1();
            let names = self
                .profile
                .view
                .as_ref()
                .map(|p| &p.mastery.prime_relic_names);
            for offer in r.offers.iter().filter(|o| o.currency == Currency::Aya) {
                let known = names.and_then(|m| m.get(&offer.id));
                let name = known.cloned().unwrap_or_else(|| offer.name.clone());
                let id = offer.id.clone();
                let line = div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .py_1()
                    .child(div().text_sm().min_w_0().child(name))
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(t.accent))
                            .flex_shrink_0()
                            .child(format!("{} {}", offer.cost, choose("Ая", "Aya"))),
                    );
                if known.is_some() {
                    rows = rows.child(
                        accessible_button(
                            t,
                            false,
                            gpui::SharedString::from(format!("prime-relic-{id}")),
                            choose("Открыть награды реликвии", "Open relic rewards"),
                        )
                        .w_full()
                        .child(line)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_relic_from_map(id.clone(), cx)
                        })),
                    );
                } else {
                    rows = rows.child(line);
                }
            }
            header = header
                .child(heading(
                    t,
                    if fresh {
                        choose("Реликвии за Ая", "Relics for Aya")
                    } else {
                        choose("Реликвии в последнем снимке", "Relics in last snapshot")
                    },
                ))
                .child(rows);
        } else {
            header=header.child(note(t,choose("Нет сохранённого списка Варзии. Отсутствие данных не означает, что реликвия сейчас недоступна.", "No saved Varzia list. Missing data does not imply a relic is unavailable.")));
        }
        header=header.child(note(t,choose("Архивные реликвии из инвентаря остаются пригодными для открытия; возможен обмен с другими игроками. Хранилище не делает уже имеющиеся вещи недоступными.","Archived relics in inventory remain usable and may be traded with other players. Vaulting does not remove existing gear.")))
            .child(div().flex().flex_wrap().gap_2()
                .child(accessible_button(t,false,"prime-source-resurgence",choose("Официальная ротация", "Official rotation")).text_xs().child(choose("Ротация DE ↗", "DE rotation ↗")).on_click(move |_,_,cx|cx.open_url(prime_vault::ROTATION_URL)))
                .child(accessible_button(t,false,"prime-source-legends","Prime Legends").text_xs().child("Prime Legends ↗").on_click(move |_,_,cx|cx.open_url(prime_vault::LEGENDS_URL)))
                .child(accessible_button(t,false,"prime-source-drops",choose("Таблицы выпадения", "Drop tables")).text_xs().child(choose("Таблицы DE ↗", "DE drop tables ↗")).on_click(move |_,_,cx|cx.open_url(prime_vault::DROP_TABLES_URL))));
        let mut content=div().flex().flex_col().gap_3().child(header)
            .child(panel(t).gap_2().child(heading(t,choose("Снаряжение Prime", "Prime equipment")))
                .child(note(t,choose("Следить = добавить в избранное библиотеки. Отслеживаемые предметы находятся выше списка; состояние обновляется с миром и каталогом.", "Watch adds a library favourite. Watched gear stays above the list; status follows world and catalogue refreshes.")))
                .child(self.relic_input.clone())
                .when_some(self.core.stats.last_sync,|e,at|e.child(note(t,format!("{} {}",choose("Каталог:","Catalogue:"),local_datetime(at))))));
        if let Some(error) = &self.core.error {
            content = content.child(note(t, error.clone()));
        }
        let Some(view) = &self.profile.view else {
            content = content.child(panel(t).child(note(
                t,
                choose(
                    "Локальный каталог прогружается…",
                    "Loading local catalogue…",
                ),
            )));
            return div().flex_1().min_h_0().child(
                div()
                    .id("prime-scroll")
                    .h_full()
                    .overflow_y_scroll()
                    .child(content),
            );
        };
        let query = normalize(&self.live.relic_query);
        let mut entries: Vec<_> = view
            .mastery
            .entries
            .iter()
            .filter(|e| e.item.prime && e.item.active)
            .filter(|e| {
                query.split_whitespace().all(|word| {
                    normalize(&e.item.name_en).contains(word)
                        || normalize(&e.item.identity.name).contains(word)
                })
            })
            .map(|e| (e, self.prime_row_status(e, rotation.as_ref(), now)))
            .collect();
        entries.sort_by(|(a, _), (b, _)| a.item.name_en.cmp(&b.item.name_en));
        let observed_at = entries
            .iter()
            .find_map(|(e, _)| e.item.prime_mission.snapshot_at);
        if let Some(at) = observed_at {
            content = content.child(note(
                t,
                format!(
                    "{} {}",
                    choose("Снимок таблиц выпадения:", "Drop-table snapshot:"),
                    local_datetime(at)
                ),
            ));
        }
        let watched: Vec<_> = entries
            .iter()
            .copied()
            .filter(|(e, _)| self.core.favorites.contains(&e.item.identity.id))
            .collect();
        let mut watch = panel(t).gap_1().child(heading(
            t,
            format!("{} · {}", choose("Отслеживаемые", "Watched"), watched.len()),
        ));
        if watched.is_empty() {
            watch=watch.child(note(t,choose("Нет отслеживаемых предметов в текущем поиске. Нажми «Следить» в строке снаряжения.", "No watched equipment matches this search. Select Watch on an equipment row.")));
        }
        for (entry, status) in watched {
            watch =
                watch.child(self.prime_equipment_row(entry, status, rotation.as_ref(), now, cx));
        }
        content = content.child(watch);
        for status in GROUPS {
            let group: Vec<_> = entries
                .iter()
                .copied()
                .filter(|(e, s)| *s == status && !self.core.favorites.contains(&e.item.identity.id))
                .collect();
            if group.is_empty() {
                continue;
            }
            let mut block = panel(t)
                .gap_1()
                .child(heading(t, format!("{} · {}", label(status), group.len())));
            if matches!(
                status,
                Availability::Vaulted
                    | Availability::LastSeen
                    | Availability::Evergreen
                    | Availability::Railjack
                    | Availability::Legends
                    | Availability::Other
            ) {
                block = block.child(note(
                    t,
                    status_hint(status, MissionEvidence::default(), fresh),
                ));
            }
            for (entry, s) in group {
                block = block.child(self.prime_equipment_row(entry, s, rotation.as_ref(), now, cx));
            }
            content = content.child(block);
        }
        if entries.is_empty() {
            content = content.child(panel(t).child(note(
                t,
                choose(
                    "Подходящее снаряжение Prime не найдено",
                    "No matching Prime equipment",
                ),
            )));
        }
        div().flex_1().min_h_0().child(
            div()
                .id("prime-scroll")
                .h_full()
                .w_full()
                .overflow_y_scroll()
                .child(content),
        )
    }

    pub(crate) fn prime_vault_item_panel(
        &self,
        item: &CatalogItem,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        if !prime_vault::is_prime_equipment(item) {
            return None;
        }
        let t = THEMES[self.theme];
        let now = nexus_data_sync::live::now();
        let rotation = self.prime_rotation();
        let mission = self
            .profile
            .view
            .as_ref()
            .and_then(|v| {
                v.mastery
                    .entries
                    .iter()
                    .find(|e| e.item.identity.id == item.id)
            })
            .map(|e| e.item.prime_mission)
            .unwrap_or_default();
        let vaulted = item.data["vaulted"].as_bool();
        let recipe = item.data["components"]
            .as_array()
            .is_some_and(|a| !a.is_empty());
        let assessment = prime_vault::vault_status(
            &item.id,
            vaulted,
            recipe,
            self.core.stats.last_sync,
            mission,
            rotation.as_ref(),
            now,
        );
        let status = prime_vault::availability(
            &item.id,
            prime_vault::current_catalogue_flag(vaulted, self.core.stats.last_sync, now),
            recipe,
            mission,
            rotation.as_ref(),
            now,
        );
        let mut box_ = panel(t)
            .gap_2()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(heading(t, choose("Прайм-хранилище", "Prime Vault")))
                    .child(self.prime_watch_button(&item.id, "detail", cx)),
            )
            .child(
                div()
                    .text_lg()
                    .text_color(rgb(if assessment.status == VaultStatus::Unknown {
                        t.muted
                    } else {
                        t.accent
                    }))
                    .child(vault_label(assessment.status)),
            )
            .child(note(
                t,
                vault_basis(assessment, vaulted, self.core.stats.last_sync, mission),
            ))
            .child(div().text_sm().text_color(rgb(t.foreground)).child(format!(
                "{} {}",
                choose("Получение:", "Acquisition:"),
                label(status)
            )))
            .child(note(
                t,
                status_hint(
                    status,
                    mission,
                    rotation.as_ref().is_some_and(|r| r.current(now)),
                ),
            ));
        let source_url = match assessment.basis {
            VaultBasis::Legends => Some(prime_vault::LEGENDS_URL),
            VaultBasis::Railjack => Some(prime_vault::RAILJACK_URL),
            VaultBasis::MissionTable => Some(prime_vault::DROP_TABLES_URL),
            VaultBasis::TemporaryRotation => Some(prime_vault::ROTATION_URL),
            _ => None,
        };
        if let Some(url) = source_url {
            box_ = box_.child(
                accessible_button(
                    t,
                    false,
                    "prime-status-source",
                    choose("Официальный источник DE", "Official DE source"),
                )
                .text_xs()
                .child(choose("Источник статуса DE ↗", "DE status source ↗"))
                .on_click(move |_, _, cx| cx.open_url(url)),
            );
        }
        if let Some(r) = &rotation {
            let current = r.current(now);
            let observed = local_datetime(r.source_at.unwrap_or(r.fetched_at));
            if let Some(offer) = r.offer(&item.id) {
                box_ = box_.child(note(
                    t,
                    format!(
                        "{} {} {} · {} {} · {}",
                        if current {
                            choose("Временная продажа Варзии:", "Temporary Varzia sale:")
                        } else {
                            choose(
                                "Последний снимок продажи (не подтверждено сейчас):",
                                "Last sale snapshot (not confirmed now):",
                            )
                        },
                        offer.cost,
                        choose("Королевская Ая", "Regal Aya"),
                        choose("до:", "ends:"),
                        local_datetime(r.expiry),
                        observed
                    ),
                ));
            } else if current {
                box_=box_.child(note(t,choose("В свежем списке месячной ротации Варзии нет отдельного предложения этого предмета.","No individual listing for this item in the fresh monthly Varzia rotation.")));
            }
            if let Some(offer) = r.evergreen_offer(&item.id) {
                box_ = box_.child(note(
                    t,
                    format!(
                        "{} {} {}",
                        if current {
                            choose(
                                "Постоянное предложение (вне ротации):",
                                "Evergreen offer (outside rotation):",
                            )
                        } else {
                            choose(
                                "Постоянное предложение в предыдущем снимке:",
                                "Evergreen offer in previous snapshot:",
                            )
                        },
                        offer.cost,
                        choose("Королевская Ая", "Regal Aya")
                    ),
                ));
            }
            box_ = box_.child(note(
                t,
                format!(
                    "{} {} · {} {}",
                    vendor_source(r.source),
                    observed,
                    choose("состояние:", "state:"),
                    if current {
                        choose("свежее", "fresh")
                    } else {
                        choose("устарело", "stale")
                    }
                ),
            ));
        } else {
            box_ = box_.child(note(
                t,
                choose(
                    "Текущая ротация Варзии не подтверждена источником.",
                    "Current Varzia rotation not confirmed by the source.",
                ),
            ));
        }
        if let Some(at) = mission.snapshot_at
            && mission.total > 0
        {
            box_ = box_.child(note(
                t,
                format!(
                    "{} {}/{} · {} {}{}",
                    choose(
                        "Прямые части из реликвий миссий:",
                        "Direct parts from mission relics:"
                    ),
                    mission.found,
                    mission.total,
                    choose("таблицы DE, снимок:", "DE table snapshot:"),
                    local_datetime(at),
                    if mission.fresh(now) {
                        ""
                    } else {
                        choose(" (устарел)", " (stale)")
                    }
                ),
            ));
        }
        box_ = box_.child(note(
            t,
            choose(
                "Уже имеющиеся архивные реликвии по-прежнему можно открыть и обменять.",
                "Existing archived relics remain usable and tradable.",
            ),
        ));
        Some(box_)
    }
}
