//! Os alarmes do painel: um cartão por aviso pendente, o resumo quando nada
//! pede atenção e o estado vazio quando o vault não tem nenhum.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::Button;
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_core::time::alarms::{Firing, Snooze};

use super::{TimersPanel, icon_text_button, section, text_button};
use crate::app::zoomed;
use crate::i18n::{t, tf};
use crate::theme::metrics::{
    EMPTY_ICON, RADIUS_LG, RADIUS_MD, SPACE_0P5, SPACE_1P5, SPACE_2, SPACE_2P5, TEXT_BODY,
    TEXT_CAPTION, TEXT_SMALL, TIMER_ALARM_BUTTON, TIMER_CARD_PADDING, TIMER_EMPTY_ICON,
};
use crate::views::alarms::{self, describe, name_of, when_label};
use crate::views::host;
use crate::workspace::chrome::dashed_outline;

use super::new_alarm_dialog;

const SNOOZES: [(&str, Snooze); 3] = [
    ("alarm.toast.snooze5", Snooze::Five),
    ("alarm.toast.snooze10", Snooze::Ten),
    ("alarm.toast.snooze15", Snooze::Fifteen),
];

impl TimersPanel {
    fn render_firing(&self, index: usize, firing: Firing, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme().clone();
        let missed = firing.missed;
        let action =
            |slot: usize, label: SharedString, snooze: Option<Snooze>, cx: &mut Context<Self>| {
                let key = firing.key.clone();
                // Só o alarme de agora tem "Dispensar" cheio; o perdido, contorno.
                let primary = snooze.is_none() && !missed;
                text_button(
                    ("alarm-action", index * 4 + slot),
                    label,
                    primary,
                    TIMER_ALARM_BUTTON,
                    cx,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    let key = key.clone();
                    this.services.alarms.update(cx, |alarms, cx| match snooze {
                        Some(snooze) => alarms.snooze(&key, snooze, cx),
                        None => alarms.dismiss(&key, cx),
                    });
                }))
            };
        let mut body = describe(&firing, &host::now(cx)).to_string();
        if firing.earlier_missed > 0 {
            body.push(' ');
            body.push_str(&tf(
                "alarm.earlier",
                &[("count", &firing.earlier_missed.to_string())],
            ));
        }
        let (icon, accent, border) = if missed {
            (IconName::Bell, theme.warning, theme.input)
        } else {
            (IconName::BellRing, theme.link, theme.ring)
        };
        let snoozes: Vec<Button> = SNOOZES
            .into_iter()
            .enumerate()
            .map(|(slot, (label, snooze))| action(slot, t(label), Some(snooze), cx))
            .collect();
        div()
            .v_flex()
            .debug_selector(move || format!("alarm-card-{index}"))
            .p(zoomed(cx, SPACE_2P5))
            .gap(zoomed(cx, SPACE_2))
            .rounded(px(RADIUS_MD))
            .bg(theme.popover)
            .border_1()
            .border_color(border)
            .child(
                div()
                    .h_flex()
                    .gap(zoomed(cx, SPACE_2))
                    .child(Icon::new(icon).size(zoomed(cx, 15.)).text_color(accent))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(zoomed(cx, TEXT_BODY))
                            .font_semibold()
                            .text_color(theme.foreground)
                            .child(name_of(&firing.key)),
                    ),
            )
            .child(
                div()
                    .text_size(zoomed(cx, TEXT_CAPTION))
                    .line_height(relative(1.45))
                    .text_color(if missed {
                        theme.warning
                    } else {
                        theme.secondary_foreground
                    })
                    .child(body),
            )
            .child(div().h_flex().gap(zoomed(cx, SPACE_1P5)).children(snoozes))
            .child(
                div()
                    .h_flex()
                    .justify_end()
                    .child(action(3, t("alarm.dismiss"), None, cx)),
            )
    }

    pub(super) fn render_alarms(&self, cx: &mut Context<Self>) -> Div {
        let now = host::now(cx);
        let alarms: &alarms::Alarms = self.services.alarms.read(cx);
        // O que toca agora vem antes do que se perdeu.
        let mut pending = alarms.pending(&now);
        pending.sort_by_key(|firing| firing.missed);
        let next = alarms
            .next(&now)
            .map(|at| when_label(at.to_zoned(now.time_zone().clone()).datetime(), &now));
        let count = pending.len();
        let aside = (count > 0).then(|| tf("alarm.attention", &[("count", &count.to_string())]));
        let cards: Vec<AnyElement> = pending
            .into_iter()
            .enumerate()
            .map(|(index, firing)| self.render_firing(index, firing, cx).into_any_element())
            .collect();
        let muted = cx.theme().muted_foreground;
        let line = |text: SharedString, cx: &App| {
            div()
                .px(zoomed(cx, SPACE_1P5))
                .py(px(SPACE_0P5))
                .text_size(zoomed(cx, TEXT_SMALL))
                .text_color(muted)
                .child(text)
        };
        let new_alarm = |cx: &App| {
            icon_text_button("alarm-new", IconName::Bell, t("alarm.new.title"), false, cx)
                .on_click(|_, window, cx| new_alarm_dialog(String::new(), None, window, cx))
        };
        let column = div().v_flex().child(section("alarm.section", aside, cx));
        // Sem nenhum alarme no vault, o painel explica de onde eles vêm.
        if count == 0 && next.is_none() {
            return column.child(empty_card(new_alarm(cx), cx));
        }
        column
            .when(count > 0, |column| {
                column.child(div().v_flex().gap(zoomed(cx, SPACE_2)).children(cards))
            })
            .when(count == 0, |column| {
                column.child(line(t("alarm.quiet"), cx))
            })
            .when_some(next.filter(|_| count == 0), |column, next| {
                column.child(line(tf("alarm.next", &[("when", &next)]), cx))
            })
            .child(div().h_flex().mt(zoomed(cx, SPACE_2)).child(new_alarm(cx)))
    }
}

/// O cartão tracejado de quando não há alarme nenhum.
fn empty_card(button: Button, cx: &App) -> Div {
    let theme = cx.theme();
    div()
        .relative()
        .v_flex()
        .debug_selector(|| "alarm-empty".to_owned())
        .p(zoomed(cx, TIMER_CARD_PADDING))
        .gap(zoomed(cx, SPACE_2))
        .child(dashed_outline(theme.input, px(RADIUS_LG)))
        .child(
            div()
                .h_flex()
                .justify_center()
                .size(zoomed(cx, TIMER_EMPTY_ICON))
                .rounded(px(RADIUS_LG))
                .bg(theme.popover)
                .border_1()
                .border_color(theme.border)
                .text_color(theme.secondary_foreground)
                .child(Icon::new(IconName::Bell).size(zoomed(cx, EMPTY_ICON - 2.))),
        )
        .child(
            div()
                .text_size(zoomed(cx, TEXT_BODY))
                .font_semibold()
                .text_color(theme.foreground)
                .child(t("alarm.empty.title")),
        )
        .child(
            div()
                .text_size(zoomed(cx, TEXT_SMALL))
                .line_height(relative(1.5))
                .text_color(theme.secondary_foreground)
                .child(t("alarm.empty.body")),
        )
        .child(div().h_flex().mt(px(SPACE_0P5)).child(button))
}
