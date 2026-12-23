use crate::Nexus;
use crate::design_ui::button;
use crate::i18n::child as tr;
use gpui::{Context, Div, div, prelude::*, px, rgb, rgba};
use nexus_domain::{acquisition, catalog::CatalogItem};
use nexus_glass::THEMES;
impl Nexus {
    pub(crate) fn acquisition_panel(
        &self,
        item: &CatalogItem,
        full: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = THEMES[self.theme];
        let rows = acquisition::sources(&item.data);
        let mut panel = div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .border_1()
            .border_color(rgba((t.accent << 8) | 0x60))
            .rounded_lg()
            .child(
                div()
                    .text_lg()
                    .line_height(gpui::px(24.))
                    .text_color(rgb(t.accent))
                    .child(tr(format!("Где добыть · источников: {}", rows.len()))),
            );
        if let Some(warning) = item.data["_acquisitionWarning"].as_str() {
            panel = panel.child(
                div()
                    .text_xs()
                    .text_color(rgb(t.accent))
                    .child(tr(warning.to_owned())),
            );
        }
        if let Some(at) = item.data["_acquisitionAt"].as_i64() {
            panel = panel.child(div().text_xs().text_color(rgb(t.muted)).child(tr(format!(
                "Таблицы DE / WFCD · загружены {}",
                nexus_domain::foundry::utc(at)
            ))));
        } else {
            panel = panel.child(div().text_xs().text_color(rgb(t.muted)).child(tr(
                "Справка каталога WFCD. Полные таблицы загружаются при открытии карточки.",
            )));
        }
        if rows.is_empty() {
            panel = panel.child(div().text_sm().child(tr("В доступных таблицах нет точного источника. Это не означает, что предмет нельзя получить: он может продаваться, выдаваться за квест или создаваться из компонентов.")));
        } else {
            let mut list = div()
                .id("acquisition-sources")
                .flex()
                .flex_col()
                .gap_2()
                .max_h(px(if full { 300. } else { 200. }))
                .overflow_y_scroll();
            for row in rows.iter().take(if full { usize::MAX } else { 5 }) {
                let mut entry = div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .pb_2()
                    .border_b_1()
                    .border_color(rgba((t.muted << 8) | 0x30))
                    .child(
                        div()
                            .flex()
                            .gap_3()
                            .justify_between()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_sm()
                                    .child(tr(row.location.clone())),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_sm()
                                    .text_color(rgb(t.accent))
                                    .child(tr(acquisition::percent(row.chance))),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(t.muted))
                            .child(tr(format!("Награда: {}", row.reward))),
                    );
                if !row.detail.is_empty() {
                    entry = entry.child(
                        div()
                            .text_xs()
                            .text_color(rgb(t.muted))
                            .child(tr(row.detail.clone())),
                    );
                }
                list = list.child(tr(entry));
            }
            panel = panel.child(list);
            if !full && rows.len() > 5 {
                let id = item.id.clone();
                panel = panel.child(
                    button(t, false)
                        .id("all-acquisition")
                        .text_xs()
                        .child(tr(format!("Все источники ({}) →", rows.len())))
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.open_full_item(id.clone(), cx)),
                        ),
                );
            }
        }
        panel.child(div().text_xs().text_color(rgb(t.muted)).child(tr("Шанс относится к указанной награде, ротации или этапу, без усилителей. Реликвия в таблице не подтверждает её текущую доступность. «—» — покупка или неизвестный шанс.")))
            .child(button(t,false).id("official-drop-tables").text_xs().child(tr("Официальные таблицы выпадения ↗")).on_click(|_,_,cx|cx.open_url("https://www.warframe.com/droptables")))
    }
}
