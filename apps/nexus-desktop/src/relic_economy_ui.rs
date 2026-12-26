use crate::Nexus;
use crate::design_ui::{button, panel};
use crate::i18n::child as tr;
use gpui::{Context, Div, div, prelude::*, px, rgb, rgba};
use nexus_domain::{
    relic::{best_reward_ev, rewards},
    relic_economy::{parse_amount, project},
};
use nexus_glass::THEMES;
use std::collections::BTreeMap;

#[derive(Default)]
pub(crate) struct EconomyState {
    pub own_player: usize,
    pub expanded: bool,
    pub bound_relic: Option<String>,
    pub costs: BTreeMap<String, String>,
}
impl Nexus {
    pub(crate) fn sync_economy_field(&mut self, cx: &mut Context<Self>) {
        self.economy.own_player = self.economy.own_player.min(self.players.saturating_sub(1));
        let id = self.live.relic_slots[self.economy.own_player]
            .item()
            .map(|i| i.id.clone());
        if self.economy.bound_relic != id {
            let value = id
                .as_ref()
                .and_then(|id| self.economy.costs.get(id))
                .cloned()
                .unwrap_or_default();
            self.economy.bound_relic = id;
            self.relic_economy_fields[0].update(cx, |field, cx| field.set_text(value, cx));
        }
    }
    pub(crate) fn relic_economy_panel(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let own = self.economy.own_player;
        let slot = &self.live.relic_slots[own];
        let mut root=panel(t).w_full().gap_3()
            .child(div().text_lg().line_height(gpui::px(24.)).text_color(rgb(t.accent)).child(tr("Экономика · мои расходы")))
            .child(div().flex().flex_wrap().gap_2().items_center().child(tr("Реликвия:"))
                .children((0..self.players).map(|index|button(t,own==index)
                    .id(("economy-player",index)).text_xs().child(tr((index+1).to_string()))
                    .on_click(cx.listener(move |this,_,_,cx| {this.economy.own_player=index;cx.notify();})))))
            .child(div().text_sm().child(tr(format!("Расходуется: {} · {} следов за улучшение",
                slot.item().map(|i|i.name.as_str()).unwrap_or("Реликвия не выбрана"),slot.quality.traces()))))
            .child(div().flex().flex_wrap().gap_2().children(self.relic_economy_fields.iter().enumerate().map(|(index,field)|
                div().w(px(180.)).flex_shrink_0().flex().flex_col().gap_1()
                    .child(div().text_xs().text_color(rgb(t.muted)).child(tr([
                        "Одна реликвия · пл.","Прочие расходы / заход · пл.","Время / заход · минуты"][index])))
                    .child(div().rounded_md().border_1().border_color(rgba(t.border)).child(tr(field.clone()))))))
            .child(div().flex().flex_wrap().gap_2().items_center().child(tr("Прогноз открытий:"))
                .children([1usize,5,10,20,50].into_iter().map(|n|button(t,self.live.runs==n)
                    .id(("economy-runs",n)).text_xs().child(tr(n.to_string()))
                    .on_click(cx.listener(move |this,_,_,cx| {this.live.runs=n;cx.notify();})))))
            .child(div().text_xs().text_color(rgb(t.muted)).child(tr(
                "Стоимость вводится вручную для этой реликвии и улучшения. Пустое поле — неизвестная стоимость, 0 — явно без затрат. Время включает миссию, загрузки и выбор награды.")));
        let Some(ev) = slot
            .item()
            .and_then(|item| rewards(item).ok())
            .and_then(|rows| {
                let distribution = rows
                    .iter()
                    .map(|reward| {
                        (
                            reward.chance,
                            if reward.id == "/Lotus/Types/Recipes/Components/FormaBlueprint" {
                                Some(0.)
                            } else {
                                self.live
                                    .reward_quotes
                                    .get(&reward.id)
                                    .and_then(|q| q.platinum)
                            },
                        )
                    })
                    .collect::<Vec<_>>();
                best_reward_ev(&[distribution]).ok()
            })
        else {
            return root.child(tr("Выбери реликвию с полной таблицей наград."));
        };
        let mut values = [None; 3];
        for (index, field) in self.relic_economy_fields.iter().enumerate() {
            match parse_amount(field.read(cx).text(), index == 2) {
                Ok(value) => values[index] = value,
                Err(error) => {
                    return root.child(div().text_sm().text_color(rgb(t.accent)).child(tr(
                        format!(
                            "{}: {error}",
                            ["Реликвия", "Прочие расходы", "Время"][index]
                        ),
                    )));
                }
            }
        }
        match project(
            &ev,
            values[0],
            values[1],
            values[2],
            self.live.runs as u32,
            slot.quality.traces(),
        ) {
            Err(error) => {
                root = root.child(div().text_sm().text_color(rgb(t.accent)).child(tr(error)))
            }
            Ok(p) => {
                let prefix = if p.complete { "" } else { "≥" };
                root = root.child(div().text_sm().child(tr(format!(
                    "Ожидаемая ценность за {} заходов: {prefix}{:.2} пл.",
                    self.live.runs, p.gross_total
                ))));
                if let (Some(per_run), Some(total)) = (p.cost_per_run, p.cost_total) {
                    root = root.child(div().text_sm().child(tr(format!(
                        "Мои расходы: {per_run:.2} пл. / заход · {total:.2} пл. всего"
                    ))));
                }
                if let (Some(per_run), Some(total)) = (p.net_per_run, p.net_total) {
                    root=root.child(div().text_lg().line_height(gpui::px(24.)).text_color(rgb(t.accent)).child(tr(format!("После затрат: {prefix}{per_run:.2} пл. / заход · {prefix}{total:.2} пл. всего"))));
                } else {
                    root=root.child(div().text_sm().child(tr("Затраты пока неизвестны. Укажи стоимость реликвии и прочие расходы для расчёта результата после затрат.")));
                }
                if let Some(rate) = p.gross_per_hour {
                    root = root.child(
                        div()
                            .text_sm()
                            .child(tr(format!("Ценность за час: {prefix}{rate:.2} пл."))),
                    );
                }
                if let Some(rate) = p.net_per_hour {
                    root = root.child(
                        div()
                            .text_lg()
                            .line_height(gpui::px(24.))
                            .text_color(rgb(t.accent))
                            .child(tr(format!("После затрат за час: {prefix}{rate:.2} пл."))),
                    );
                }
                if p.minutes_total.is_none() {
                    root = root.child(div().text_xs().text_color(rgb(t.muted)).child(tr(
                        "Укажи длительность захода, чтобы оценить эффективность за час.",
                    )));
                }
                root = root.child(div().text_sm().child(tr(format!(
                        "Мои следы на улучшения: {} за заход / {} всего{}",
                        slot.quality.traces(),
                        p.traces_total,
                        p.minutes_total
                            .map(|m| format!(" · время: {m:.1} мин."))
                            .unwrap_or_default()
                    ))));
                if !p.complete {
                    root = root.child(div().text_sm().text_color(rgb(t.accent)).child(tr(
                        "Цены наград неполные: результаты — нижние оценки, полный EV неизвестен.",
                    )));
                }
            }
        }
        root.child(div().text_xs().text_color(rgb(t.muted)).child(tr(
            "Отдельный прогноз одинаковых открытий выбранной реликвии. Он не меняет сравнение выбранных реликвий. Следы нужны для улучшения из Intact; уже улучшенная реликвия их повторно не расходует. Время торговли не включено.")))
    }
}
