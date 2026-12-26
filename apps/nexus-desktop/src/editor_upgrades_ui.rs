use crate::Nexus;
use crate::design_ui::button;
use crate::i18n::child as tr;
use gpui::{Context, Div, div, prelude::*, px};
use nexus_domain::{editor, editor_upgrades as upgrades};
use nexus_glass::THEMES;
use serde_json::{Value, json};

impl Nexus {
    pub(crate) fn editor_shards_view(&self, c: &Value, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let Some(d) = &self.editor.draft else {
            return div();
        };
        if !upgrades::supports_shards(&d.item) {
            return div();
        }
        let key = "shards";
        let slot = self.editor.shard_slot.min(4);
        let imported = &c[key][slot];
        let normalized = upgrades::normalized_shard(imported);
        let current = normalized.as_ref().unwrap_or(imported);
        let color = upgrades::COLORS[self.editor.shard_color.min(5)].0;
        let mut root = div().flex().flex_col().gap_2().text_xs().child(crate::i18n::choose("Пять осколков варфрейма. Числа показывают эффект выбранного качества; плоские прибавки применяются после модов.", "Five Warframe shards. Values reflect the selected quality; flat bonuses apply after mods."));
        let mut slots = div().flex().flex_wrap().gap_2();
        for i in 0..5 {
            let v = &c[key][i];
            slots = slots.child(
                button(t, slot == i)
                    .id(format!("shard-slot-{i}"))
                    .w(px(112.))
                    .min_w_0()
                    .p_2()
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(self.shard_visual(v, i, 60.))
                    .child(self.shard_source_button(
                        v["color"].as_str().unwrap_or(""),
                        v["tauforged"].as_bool().unwrap_or(false),
                        format!("editor-installed-shard-source-{i}"),
                        crate::i18n::choose("Где добыть →", "Where to get →"),
                        cx,
                    ))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.editor.shard_slot = i;
                        if let Some(index) = upgrades::COLORS.iter().position(|(id, _)| {
                            v_color(
                                &this.editor.draft.as_ref().unwrap().configs[this.editor.index],
                                key,
                                i,
                            ) == *id
                        }) {
                            this.editor.shard_color = index;
                        }
                        cx.notify();
                    })),
            );
        }
        root = root.child(tr(slots));
        let mut colors = div().flex().flex_wrap().gap_2();
        for (i, (color, label)) in upgrades::COLORS.iter().enumerate() {
            let visual = crate::builds_mods_ui::shard_icon_id(color, false);
            colors = colors.child(
                button(t, self.editor.shard_color == i)
                    .id(format!("shard-color-{i}"))
                    .text_xs()
                    .flex()
                    .items_center()
                    .gap_1()
                    .when_some(visual, |button, key| {
                        button.child(self.item_image(&key, 24.))
                    })
                    .child(tr(*label))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.editor.shard_color = i;
                        cx.notify();
                    })),
            );
        }
        root = root.child(tr(colors));
        root = root.child(
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .child(self.shard_source_button(
                    color,
                    false,
                    "editor-shard-source-normal".into(),
                    crate::i18n::choose("Обычный · где добыть →", "Normal · where to get →"),
                    cx,
                ))
                .child(self.shard_source_button(
                    color,
                    true,
                    "editor-shard-source-tau".into(),
                    crate::i18n::choose("Тау-кованый · где добыть →", "Tauforged · where to get →"),
                    cx,
                )),
        );
        let mut effects = div().flex().flex_col().gap_2();
        for (_, id, label) in upgrades::EFFECTS.iter().filter(|(col, _, _)| *col == color) {
            let mut candidate = upgrades::shard(color, id);
            candidate["tauforged"] = (current["tauforged"] == true).into();
            let label = upgrades::shard_bonus_label(&candidate, crate::i18n::is_english())
                .unwrap_or_else(|| (*label).into());
            effects = effects.child(
                button(t, current["effect"] == *id && current["color"] == color)
                    .id(format!("shard-effect-{id}"))
                    .text_xs()
                    .child(tr(label))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.editor_change(
                            |item, c| {
                                if !upgrades::supports_shards(item) {
                                    return Err(
                                        "Осколки Архонта устанавливаются только на варфреймы"
                                            .into(),
                                    );
                                }
                                let mut rows = c[key].as_array().cloned().unwrap_or_default();
                                rows.resize(5, Value::Null);
                                let tau = rows[slot]["tauforged"] == true;
                                rows[slot] = upgrades::shard(color, id);
                                rows[slot]["tauforged"] = tau.into();
                                c[key] = rows.into();
                                Ok(())
                            },
                            cx,
                        );
                    })),
            );
        }
        root = root.child(tr(effects));
        let mut controls = div().flex().flex_wrap().gap_2();
        if current["nexusShard"] == true {
            for (tau, label) in [(false, "Обычный"), (true, "Тау-кованый")] {
                controls = controls.child(
                    button(t, current["tauforged"] == tau)
                        .id(format!("shard-quality-{tau}"))
                        .text_xs()
                        .child(if tau {
                            crate::i18n::choose("Тау-кованый", "Tauforged")
                        } else {
                            crate::i18n::choose(label, "Normal")
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.editor_change(
                                |_, c| {
                                    if let Some(mut shard) =
                                        upgrades::normalized_shard(&c[key][slot])
                                    {
                                        shard["tauforged"] = tau.into();
                                        c[key][slot] = shard;
                                    }
                                    Ok(())
                                },
                                cx,
                            );
                        })),
                );
            }
        }
        controls = controls.child(
            button(t, false)
                .id("shard-clear")
                .text_xs()
                .child(tr("Убрать осколок"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.editor_change(
                        |_, c| {
                            if let Some(rows) = c[key].as_array_mut()
                                && slot < rows.len()
                            {
                                rows[slot] = Value::Null;
                            }
                            Ok(())
                        },
                        cx,
                    );
                })),
        );
        root = root.child(controls);
        if matches!(
            current["effect"].as_str(),
            Some("blast_health" | "heat_crit")
        ) {
            root = root.child(self.upgrade_counter(
                c,
                key,
                Some(slot),
                "progress",
                "Накоплено, % от предела (состояние вручную)",
                0,
                100,
                10,
                cx,
            ));
        }
        let mut targets = div().flex().flex_wrap().gap_2();
        for (flag, label) in [
            ("targetElectricity", "На цели Электричество"),
            ("targetRadiation", "На цели Радиация"),
            ("targetCorrosive", "На цели Коррозия"),
        ] {
            targets = targets.child(
                button(t, c["scenario"][flag] == true)
                    .id(format!("shard-{flag}"))
                    .text_xs()
                    .child(tr(label))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.editor_change(
                            |_, c| {
                                c["scenario"][flag] =
                                    (!c["scenario"][flag].as_bool().unwrap_or(false)).into();
                                Ok(())
                            },
                            cx,
                        );
                    })),
            );
        }
        root.child(tr(targets)).child(tr("Восстановление за события, тики, урон способностей и предел Коррозии показаны отдельно; эти события не добавляются к burst DPS."))
    }
    #[allow(clippy::too_many_arguments)]
    fn upgrade_counter(
        &self,
        c: &Value,
        key: &'static str,
        slot: Option<usize>,
        field: &'static str,
        label: &str,
        min: i64,
        max: i64,
        step: i64,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = THEMES[self.theme];
        let value = if let Some(slot) = slot {
            &c[key][slot][field]
        } else {
            &c[key][field]
        };
        let default = if field == "strength" || field == "duration" {
            100
        } else {
            0
        };
        let mut row = div()
            .flex()
            .flex_wrap()
            .gap_2()
            .items_center()
            .text_xs()
            .child(tr(format!(
                "{label}: {}",
                value.as_f64().unwrap_or(default as f64)
            )));
        for delta in [-step, -1, 1, step] {
            row = row.child(
                button(t, false)
                    .id(format!("upgrade-{key}-{field}-{delta}"))
                    .text_xs()
                    .child(tr(format!("{delta:+}")))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.editor_change(
                            |_, c| {
                                let v = if let Some(slot) = slot {
                                    &mut c[key][slot][field]
                                } else {
                                    &mut c[key][field]
                                };
                                *v = (v.as_i64().unwrap_or(default) + delta)
                                    .clamp(min, max)
                                    .into();
                                Ok(())
                            },
                            cx,
                        );
                    })),
            );
        }
        row
    }
    pub(crate) fn editor_helminth_view(&self, c: &Value, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let Some(d) = &self.editor.draft else {
            return div();
        };
        if !upgrades::supported(&d.item) {
            return div().text_xs().child(tr("Гельминт доступен для варфреймов и внешних усилений основного, вторичного и ближнего оружия."));
        }
        let key = upgrades::helminth_key(&d.item);
        let v = &c[key];
        let frame = editor::category(&d.item) == "warframes";
        let mut root=div().flex().flex_col().gap_2().text_xs().child(tr(if frame {"Одна перенесённая способность на конфигурацию. Сила и длительность берутся из этого билда, включая осколки. Исходные способности автоматически не симулируются."}else{"Внешнее усиление варфрейма: сила и длительность источника задаются вручную. Моды оружия на них не влияют."}));
        root=root.child(tr(format!("{} способностей · ранг 3. Эффекты по цели и события показаны отдельно от прямого DPS.",upgrades::ABILITIES.len())))
            .child(tr(self.editor_helminth_query.clone()));
        let query = nexus_domain::catalog::normalize(&self.editor.helminth_query);
        let selected = upgrades::ABILITIES
            .iter()
            .find(|(id, _)| v["ability"] == *id);
        if let Some((id, _)) = selected {
            root =
                root.child(
                    crate::design_ui::panel(t)
                        .p_2()
                        .flex_row()
                        .items_start()
                        .child(self.ability_icon(id, 64.))
                        .child(
                            div()
                                .min_w_0()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .text_sm()
                                        .child(crate::builds_mods_ui::ability_title(id)),
                                )
                                .child(div().text_xs().text_color(gpui::rgb(t.muted)).child(
                                    format!(
                                        "{}: {}",
                                        crate::i18n::choose("Источник", "Source"),
                                        crate::helminth_ui::source(id, "Helminth")
                                    ),
                                ))
                                .child(
                                    div()
                                        .text_xs()
                                        .child(crate::helminth_ui::overview(id).unwrap_or("")),
                                )
                                .child(tr(nexus_domain::editor_helminth::note(id))),
                        ),
                );
        }
        let mut abilities = div().flex().flex_wrap().gap_2();
        for (id, label) in upgrades::ABILITIES {
            if !crate::helminth_ui::matches_query(id, label, &query) {
                continue;
            }
            if frame
                && nexus_domain::editor_helminth::source(id).is_some_and(|source| {
                    source == d.item.name.trim_end_matches(" Prime")
                        || (source == "Excalibur" && d.item.name == "Excalibur Umbra")
                })
            {
                continue;
            }
            abilities = abilities.child(
                button(t, v["ability"] == *id)
                    .id(format!("helminth-{id}"))
                    .text_xs()
                    .flex()
                    .items_center()
                    .gap_2()
                    .min_w(px(144.))
                    .child(self.ability_icon(id, 36.))
                    .child(
                        div()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(crate::builds_mods_ui::ability_title(id))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(gpui::rgb(t.muted))
                                    .child(crate::helminth_ui::source(id, "Helminth")),
                            ),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.editor_change(
                            |item, c| {
                                let mut h = upgrades::helminth(id);
                                let name = item.name.trim_end_matches(" Prime");
                                if matches!(*id, "roar" | "eclipse") {
                                    h["slot"] = match name {
                                        "Rhino" | "Mirage" | "Chroma" => json!(2),
                                        "Octavia" => json!(3),
                                        _ => json!(0),
                                    };
                                }
                                c[key] = h;
                                Ok(())
                            },
                            cx,
                        );
                    })),
            );
        }
        root = root.child(
            div()
                .id("helminth-choices")
                .max_h(px(190.))
                .overflow_y_scroll()
                .child(tr(abilities)),
        );
        if v["nexusHelminth"] == true {
            let mut row = div().flex().flex_wrap().gap_2();
            row = row.child(
                button(t, v["active"] == true)
                    .id("helminth-active")
                    .text_xs()
                    .child(tr(if v["active"] == true {
                        "Усиление активно"
                    } else {
                        "Усиление выключено"
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.editor_change(
                            |_, c| {
                                c[key]["active"] =
                                    (!c[key]["active"].as_bool().unwrap_or(false)).into();
                                Ok(())
                            },
                            cx,
                        );
                    })),
            );
            if frame {
                for slot in 0..4 {
                    row = row.child(
                        button(t, v["slot"] == slot)
                            .id(format!("helminth-slot-{slot}"))
                            .text_xs()
                            .child(tr(format!("Заменить способность {}", slot + 1)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.editor_change(
                                    |_, c| {
                                        c[key]["slot"] = slot.into();
                                        Ok(())
                                    },
                                    cx,
                                );
                            })),
                    );
                }
            }
            root = root.child(row);
            let modes: &[(&str, &str)] = match v["ability"].as_str().unwrap_or("") {
                "eclipse" => &[
                    ("default", "Свет · урон оружия"),
                    ("lunar", "Тьма · защита"),
                ],
                "elemental_ward" => &[
                    ("default", "Огонь · здоровье"),
                    ("electricity", "Электричество · щиты"),
                    ("cold", "Холод · броня"),
                ],
                "rest_rage" => &[
                    ("default", "Покой · сон"),
                    ("rage", "Ярость · уязвимость цели"),
                ],
                _ => &[],
            };
            let mut mode_row = div().flex().flex_wrap().gap_2();
            for (mode, label) in modes {
                mode_row = mode_row.child(
                    button(t, v["mode"].as_str().unwrap_or("default") == *mode)
                        .id(format!("helminth-mode-{mode}"))
                        .text_xs()
                        .child(tr(*label))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.editor_change(
                                |_, c| {
                                    c[key]["mode"] = (*mode).into();
                                    Ok(())
                                },
                                cx,
                            );
                        })),
                );
            }
            root = root.child(tr(mode_row));
            if v["ability"] == "defy" {
                root = root.child(self.upgrade_counter(
                    c,
                    key,
                    None,
                    "armor",
                    &crate::helminth_ui::effect_label("Defy · фактически накопленная броня"),
                    0,
                    750,
                    100,
                    cx,
                ));
            }
            for (ability, field, label, max, step) in [
                ("gloom", "enemies", "Gloom · врагов в ауре", 10, 1),
                (
                    "null_star",
                    "particles",
                    "Null Star · частиц осталось",
                    1000,
                    1,
                ),
            ] {
                if v["ability"] == ability {
                    root = root.child(self.upgrade_counter(
                        c,
                        key,
                        None,
                        field,
                        &crate::helminth_ui::effect_label(label),
                        0,
                        max,
                        step,
                        cx,
                    ));
                }
            }
            if v["ability"] == "empower" {
                root=root.child(crate::i18n::choose("Потенцирование добавляет 50 п.п. силы только следующему применению. Включай его для расчёта именно этого применения.", "Empower adds 50 percentage points of strength to the next cast only. Enable it when calculating that cast."));
            }
            if !frame {
                for (field, label) in [
                    ("range", "Радиус источника, %"),
                    ("efficiency", "Эффективность источника, %"),
                ] {
                    root = root
                        .child(self.upgrade_counter(c, key, None, field, label, 0, 10000, 10, cx));
                }
                root = root
                    .child(self.upgrade_counter(
                        c,
                        key,
                        None,
                        "strength",
                        "Сила источника, %",
                        0,
                        10000,
                        10,
                        cx,
                    ))
                    .child(self.upgrade_counter(
                        c,
                        key,
                        None,
                        "duration",
                        "Длительность источника, %",
                        0,
                        10000,
                        10,
                        cx,
                    ));
            }
        }
        root.child(
            button(t, false)
                .id("helminth-clear")
                .text_xs()
                .child(tr("Убрать Гельминт"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.editor_change(
                        |_, c| {
                            c[key] = Value::Null;
                            Ok(())
                        },
                        cx,
                    );
                })),
        )
    }
}
fn v_color<'a>(c: &'a Value, key: &str, i: usize) -> &'a str {
    c[key][i]["color"].as_str().unwrap_or("")
}
