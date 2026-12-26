use crate::Nexus;
use crate::design_ui::button;
use crate::i18n::child as tr;
use gpui::{Context, Div, div, prelude::*, px, rgb};
use nexus_domain::{editor, editor_effects as fx};
use nexus_glass::THEMES;
use serde_json::{Value, json};
#[derive(Clone)]
pub struct RivenForm {
    pub menu: Option<usize>,
    pub slot: String,
    pub keys: [usize; 4],
    pub polarity: String,
    pub draft_id: String,
    pub index: usize,
    pub epoch: u64,
}
impl Nexus {
    pub(crate) fn editor_riven_begin(&mut self, cx: &mut Context<Self>) {
        let Some(d) = &self.editor.draft else {
            return;
        };
        let slot = self.editor.selected.clone().unwrap_or("normal-0".into());
        let p = &d.configs[self.editor.index]["slots"][&slot];
        let mut keys = [0, 2, 3, 16];
        let mut values = ["100".to_owned(), "100".into(), String::new(), String::new()];
        if let Some(rows) = p["mod"]["nexusRiven"]["stats"].as_array() {
            values = std::array::from_fn(|_| String::new());
            let mut positive = 0;
            for row in rows {
                let n = row["value"].as_f64().unwrap_or(0.);
                let index = if n < 0. {
                    3
                } else {
                    let i = positive;
                    positive += 1;
                    i
                };
                if index < 4 {
                    keys[index] = fx::RIVEN_STATS
                        .iter()
                        .position(|k| Some(*k) == row["stat"].as_str())
                        .unwrap_or(0);
                    values[index] = n.to_string();
                }
            }
        }
        for (i, v) in values.into_iter().enumerate() {
            self.editor_riven_fields[i].update(cx, |field, cx| field.set_text(v, cx));
        }
        self.editor.riven_form = Some(RivenForm {
            menu: None,
            slot,
            keys,
            polarity: p["mod"]["polarity"]
                .as_str()
                .filter(|s| ["madurai", "vazarin", "naramon"].contains(s))
                .unwrap_or("madurai")
                .into(),
            draft_id: d.id.clone(),
            index: self.editor.index,
            epoch: self.editor.epoch,
        });
        cx.notify();
    }
    fn editor_riven_apply(&mut self, cx: &mut Context<Self>) {
        let Some(form) = self.editor.riven_form.clone() else {
            return;
        };
        if self
            .editor
            .draft
            .as_ref()
            .is_none_or(|d| d.id != form.draft_id)
            || self.editor.index != form.index
            || self.editor.epoch != form.epoch
        {
            self.editor.error = Some("Билд изменился: заново открой настройки Riven".into());
            cx.notify();
            return;
        }
        let mut rows = Vec::new();
        for (i, field) in self.editor_riven_fields.iter().enumerate() {
            let text = field.read(cx).text().trim().replace(',', ".");
            let n = if text.is_empty() {
                0.
            } else {
                match text.parse::<f64>() {
                    Ok(n) if n.is_finite() => n,
                    _ => {
                        self.editor.error = Some(
                            "Riven: введи конечное число; дробная часть через точку или запятую"
                                .into(),
                        );
                        cx.notify();
                        return;
                    }
                }
            };
            if i < 3 && n < 0. || i == 3 && n > 0. {
                self.editor.error =
                    Some("Первые три строки — бонусы; последняя — отрицательный штраф".into());
                cx.notify();
                return;
            }
            if n != 0. {
                rows.push((fx::RIVEN_STATS[form.keys[i]].to_owned(), n));
            }
        }
        self.editor_change(
            move |item, c| {
                let p = fx::riven(item, rows, &form.polarity)?;
                editor::place(item, c, None, &form.slot, p)
            },
            cx,
        );
        if self.editor.error.is_none() {
            self.editor.riven_form = None;
        }
    }
    pub(crate) fn editor_riven_view(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let Some(form) = &self.editor.riven_form else {
            return div();
        };
        let mut root=div().flex().flex_col().gap_2().p_3().border_1().border_color(rgb(t.accent)).child(tr("Riven · параметры на максимальном ранге 8")).child(div().text_xs().child(tr("Введи фактические проценты для этого оружия: 2–3 бонуса, до одного штрафа. Значения не домножаются на диспозицию. Пустая строка = нет свойства.")));
        for i in 0..4 {
            root = root.child(
                div()
                    .flex()
                    .gap_2()
                    .items_center()
                    .child(tr(if i == 3 { "Штраф" } else { "Бонус" }))
                    .child(
                        button(t, false)
                            .id(("riven-key", i))
                            .text_xs()
                            .child(tr(format!("{} ▾", fx::RIVEN_STATS[form.keys[i]])))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(f) = &mut this.editor.riven_form {
                                    f.menu = Some(i);
                                }
                                cx.notify();
                            })),
                    )
                    .child(
                        div()
                            .w(px(150.))
                            .border_1()
                            .border_color(rgb(t.muted))
                            .child(tr(self.editor_riven_fields[i].clone())),
                    )
                    .child(tr("%")),
            );
        }
        if let Some(row) = form.menu {
            let mut menu = div().flex().flex_wrap().gap_1();
            for (index, key) in fx::RIVEN_STATS.iter().enumerate() {
                menu = menu.child(
                    button(t, form.keys[row] == index)
                        .id(("riven-property", index))
                        .text_xs()
                        .child(tr(*key))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(f) = &mut this.editor.riven_form {
                                f.keys[row] = index;
                                f.menu = None;
                            }
                            cx.notify();
                        })),
                );
            }
            root = root.child(tr(menu));
        }
        root.child(
            div()
                .flex()
                .gap_2()
                .child(
                    button(t, false)
                        .id("riven-polarity")
                        .text_xs()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(tr("Полярность мода:"))
                        .child(crate::polarity_ui::labeled(
                            Some(&form.polarity),
                            t.foreground,
                            16.,
                        ))
                        .child("↻")
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(f) = &mut this.editor.riven_form {
                                f.polarity = match f.polarity.as_str() {
                                    "madurai" => "vazarin",
                                    "vazarin" => "naramon",
                                    _ => "madurai",
                                }
                                .into();
                            }
                            cx.notify();
                        })),
                )
                .child(
                    button(t, true)
                        .id("riven-apply")
                        .text_xs()
                        .child(tr("Применить Riven"))
                        .on_click(cx.listener(|this, _, _, cx| this.editor_riven_apply(cx))),
                )
                .child(
                    button(t, false)
                        .id("riven-cancel")
                        .text_xs()
                        .child(tr("Закрыть"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.editor.riven_form = None;
                            cx.notify();
                        })),
                ),
        )
    }
    pub(crate) fn editor_boosts_view(&self, c: &Value, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let Some(d) = &self.editor.draft else {
            return div();
        };
        let mut root = div().flex().flex_col().gap_2().child(
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .child(
                    button(t, self.editor.boost_panel == 1)
                        .id("boost-arcanes")
                        .text_xs()
                        .child(tr("Мистификаторы"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.editor.boost_panel =
                                if this.editor.boost_panel == 1 { 0 } else { 1 };
                            cx.notify();
                        })),
                )
                .child(
                    button(t, self.editor.boost_panel == 2)
                        .id("boost-conditions")
                        .text_xs()
                        .child(tr("Условия и стаки"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.editor.boost_panel =
                                if this.editor.boost_panel == 2 { 0 } else { 2 };
                            cx.notify();
                        })),
                ),
        );
        let supports_shards = nexus_domain::editor_upgrades::supports_shards(&d.item);
        let mut tabs = div().flex().flex_wrap().gap_2();
        for (panel, label) in [(3, "Осколки Архонта"), (4, "Гельминт")] {
            if panel == 3 && !supports_shards {
                continue;
            }
            tabs = tabs.child(
                button(t, self.editor.boost_panel == panel)
                    .id(format!("boost-upgrade-{panel}"))
                    .text_xs()
                    .child(tr(label))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.editor.boost_panel = if this.editor.boost_panel == panel {
                            0
                        } else {
                            panel
                        };
                        cx.notify();
                    })),
            );
        }
        root = root.child(tr(tabs));
        if self.editor.boost_panel == 3 {
            return if supports_shards {
                root.child(self.editor_shards_view(c, cx))
            } else {
                root
            };
        }
        if self.editor.boost_panel == 4 {
            return root.child(self.editor_helminth_view(c, cx));
        }
        if self.editor.boost_panel == 0 {
            return root;
        }
        if self.editor.boost_panel == 2 {
            root=root.child(div().text_xs().child(tr("Сценарий задаётся вручную: активное усиление считается с выбранными стаками. Шанс срабатывания и длительность не превращаются в постоянный средний бонус.")));
            let mut toggles = div().flex().flex_wrap().gap_2();
            for (key, label) in [
                ("aiming", "Прицеливание"),
                ("shields", "Щиты активны"),
                ("overshields", "Сверхщиты"),
                ("invisible", "Невидимость"),
                ("wallLatch", "Зацеп за стену"),
                ("airborne", "В воздухе"),
                ("crouching", "Приседание"),
                ("sliding", "Скольжение"),
                ("aimGliding", "Планирование"),
                ("bleedout", "Кровотечение"),
                ("targetLifted", "Цель поднята"),
            ] {
                toggles = toggles.child(
                    button(t, c["scenario"][key] == true)
                        .id(format!("scenario-{key}"))
                        .text_xs()
                        .child(tr(label))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.editor_change(
                                |_, c| {
                                    c["scenario"][key] =
                                        (!c["scenario"][key].as_bool().unwrap_or(false)).into();
                                    Ok(())
                                },
                                cx,
                            )
                        })),
                );
            }
            root = root.child(tr(toggles));
            for (key, label, min, max) in [
                ("combo", "Множитель комбо", 1, 12),
                ("statusTypes", "Разных статусов на цели", 0, 16),
            ] {
                let mut row = div()
                    .flex()
                    .gap_2()
                    .items_center()
                    .text_xs()
                    .child(tr(format!(
                        "{label}: {}",
                        c["scenario"][key].as_i64().unwrap_or(min)
                    )));
                for delta in [-1, 1] {
                    row = row.child(
                        button(t, false)
                            .id(format!("scenario-{key}-{delta}"))
                            .text_xs()
                            .child(tr(if delta < 0 { "−" } else { "+" }))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.editor_change(
                                    |_, c| {
                                        let v = c["scenario"][key].as_i64().unwrap_or(min);
                                        c["scenario"][key] = (v + delta).clamp(min, max).into();
                                        Ok(())
                                    },
                                    cx,
                                )
                            })),
                    );
                }
                root = root.child(row);
            }
            let conditions = fx::all_conditions(c);
            let mut seen = std::collections::BTreeSet::new();
            for (i, fx) in conditions
                .iter()
                .enumerate()
                .filter(|(_, f)| seen.insert(f.key.clone()))
            {
                let automatic = matches!(fx.mode, fx::Mode::Combo | fx::Mode::StatusTypes);
                let current = c["conditions"][&fx.key]["stacks"]
                    .as_u64()
                    .unwrap_or(0)
                    .min(fx.max as u64);
                let stats = conditions
                    .iter()
                    .filter(|f| f.key == fx.key)
                    .map(|f| f.stat.as_str())
                    .collect::<Vec<_>>()
                    .join(" + ");
                let mut row = div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .items_center()
                    .text_xs()
                    .child(tr(format!(
                        "{} · {} · {} · {}{}",
                        fx.source,
                        fx.trigger,
                        stats,
                        if automatic {
                            "по состоянию комбо/цели".into()
                        } else {
                            format!("{current}/{}", fx.max)
                        },
                        if fx::condition_gate(c, fx) {
                            ""
                        } else {
                            " · условие не выполнено"
                        }
                    )));
                if !automatic {
                    for (label, value) in [
                        ("Выкл.", 0),
                        ("−", current.saturating_sub(1)),
                        ("+", (current + 1).min(fx.max as u64)),
                        ("Макс.", fx.max as u64),
                    ] {
                        let key = fx.key.clone();
                        row = row.child(
                            button(t, current == value)
                                .id(format!("condition-{i}-{label}"))
                                .text_xs()
                                .child(tr(label))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let key = key.clone();
                                    this.editor_change(
                                        |_, c| {
                                            c["conditions"][key]["stacks"] = value.into();
                                            Ok(())
                                        },
                                        cx,
                                    )
                                })),
                        );
                    }
                }
                root = root.child(row);
            }
            if conditions.iter().any(|f| f.mode == fx::Mode::GunCo) {
                let mut row = div()
                    .flex()
                    .gap_2()
                    .text_xs()
                    .child(tr("GunCO · модель прямого урона:"));
                for (key, label) in [
                    ("off", "Не учитывать"),
                    ("additive", "Аддитивная"),
                    ("multiplicative", "Мультипликативная"),
                ] {
                    row = row.child(
                        button(
                            t,
                            c["scenario"]["gunCoMode"].as_str().unwrap_or("off") == key,
                        )
                        .id(format!("gunco-{key}"))
                        .text_xs()
                        .child(tr(label))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.editor_change(
                                |_, c| {
                                    c["scenario"]["gunCoMode"] = key.into();
                                    Ok(())
                                },
                                cx,
                            )
                        })),
                    );
                }
                root=root.child(row).child(div().text_xs().child(tr("Модель зависит от оружия. Выбирай по проверенной механике; AoE исключается автоматически. Это явно заданное допущение сценария.")));
            }
            if conditions.is_empty() {
                root = root.child(tr("Установи мод или мистификатор с поддержанным условием."));
            }
            return root.child(
                button(t, false)
                    .id("conditions-reset")
                    .text_xs()
                    .child(tr("Сбросить условия"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.editor_change(
                            |_, c| {
                                c["conditions"] = json!({});
                                c["scenario"] = json!({});
                                Ok(())
                            },
                            cx,
                        )
                    })),
            );
        }
        let own = fx::arcane_slots(&d.item);
        let external = matches!(
            d.category.as_str(),
            "primary" | "secondary" | "melee" | "archgun" | "companion-weapons"
        );
        for (is_external, count) in [(false, own), (true, if external { 2 } else { 0 })] {
            if count == 0 {
                continue;
            }
            root = root.child(div().text_xs().child(tr(if is_external {
                "Мистификаторы варфрейма · внешние усиления оружия"
            } else {
                "Слоты мистификаторов снаряжения"
            })));
            let key = if is_external {
                "externalArcanes"
            } else {
                "arcanes"
            };
            for i in 0..count {
                let p = &c[key][i];
                let a = &p["arcane"];
                let name = a["name"].as_str().unwrap_or("Пустой слот");
                let rank = p["rank"].as_u64().unwrap_or(0);
                let mut row = div().flex().flex_wrap().gap_2().items_center().child(
                    button(t, self.editor.arcane_target == (is_external, i))
                        .id(format!("arcane-target-{key}-{i}"))
                        .text_xs()
                        .child(tr(format!("{} · {name} · ранг {rank}", i + 1)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.editor.arcane_target = (is_external, i);
                            cx.notify();
                        })),
                );
                for delta in [-1, 1] {
                    row = row.child(
                        button(t, false)
                            .id(format!("arcane-rank-{key}-{i}-{delta}"))
                            .text_xs()
                            .child(tr(if delta < 0 {
                                "Ранг −"
                            } else {
                                "Ранг +"
                            }))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.editor_change(
                                    |_, c| {
                                        if let Some(p) = c[key].get_mut(i) {
                                            let max = p["arcane"]["levelStats"]
                                                .as_array()
                                                .map(|a| a.len().saturating_sub(1))
                                                .unwrap_or(0)
                                                as i64;
                                            let n = p["rank"].as_i64().unwrap_or(0);
                                            p["rank"] = (n + delta).clamp(0, max).into();
                                        }
                                        Ok(())
                                    },
                                    cx,
                                )
                            })),
                    );
                }
                row = row.child(
                    button(t, false)
                        .id(format!("arcane-remove-{key}-{i}"))
                        .text_xs()
                        .child(tr("Снять"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.editor_change(
                                |_, c| {
                                    if let Some(p) = c[key].get_mut(i) {
                                        *p = json!({});
                                    }
                                    let prefix = format!("{key}:{i}:");
                                    if let Some(o) = c["conditions"].as_object_mut() {
                                        o.retain(|k, _| !k.starts_with(&prefix));
                                    }
                                    Ok(())
                                },
                                cx,
                            )
                        })),
                );
                root = root.child(row);
                let mut seen = std::collections::BTreeSet::new();
                for description in fx::lines(a, rank as usize) {
                    for line in description.lines().map(str::trim).filter(|s| !s.is_empty()) {
                        if seen.insert(line.to_owned()) {
                            root = root.child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(t.muted))
                                    .child(tr(line.to_owned())),
                            );
                        }
                    }
                }
            }
        }
        let (is_external, index) = self.editor.arcane_target;
        root = root.child(tr(self.editor_arcane_query.clone()));
        let q = nexus_domain::catalog::normalize(&self.editor.arcane_query);
        let mut list = div()
            .id("arcane-search-results")
            .max_h(px(180.))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_1();
        let mut count = 0;
        for (i, a) in self
            .editor
            .arcanes
            .iter()
            .enumerate()
            .filter(|(_, a)| fx::arcane_compatible(&d.item, &a.data, is_external))
            .filter(|(_, a)| {
                q.is_empty()
                    || nexus_domain::catalog::normalize(&format!("{} {}", a.name, a.name_ru))
                        .contains(&q)
            })
            .take(60)
        {
            count += 1;
            let data = a.data.clone();
            list = list.child(
                button(t, false)
                    .id(("arcane-option", i))
                    .text_xs()
                    .child(tr(crate::core_ui::name(a).to_owned()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let data = data.clone();
                        this.editor_change(
                            |item, c| {
                                fx::equip_arcane(item, c, index, data, is_external)?;
                                let prefix = format!(
                                    "{}:{index}:",
                                    if is_external {
                                        "externalArcanes"
                                    } else {
                                        "arcanes"
                                    }
                                );
                                if let Some(o) = c["conditions"].as_object_mut() {
                                    o.retain(|k, _| !k.starts_with(&prefix));
                                }
                                Ok(())
                            },
                            cx,
                        )
                    })),
            );
        }
        root.child(list).child(div().text_xs().child(tr(format!("Показано: {count} · выбери слот, затем мистификатор. После установки открой «Условия и стаки»."))))
    }
}
