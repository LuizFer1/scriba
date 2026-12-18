//! Os itens de um dia como linhas curtas (célula do mês e faixa de dia
//! inteiro), a caixa de tarefa e o número do dia.

use super::*;
use crate::app::zoomed;
use crate::theme::metrics::{
    CAL_CHECK, CAL_DOT, CAL_ITEM, CAL_TODAY, RADIUS_SM, SPACE_1, SPACE_1P5, TEXT_BODY, TEXT_SMALL,
};

/// O quanto uma faixa de vários dias entra na célula vizinha: o recuo da
/// célula e a borda entre as duas.
const BAND_BLEED: f32 = 9.;

/// A caixa de marcar de uma tarefa, de `size` px; vencida fica na cor de perigo.
pub(crate) fn check_box(size: f32, done: bool, overdue: bool, cx: &App) -> Div {
    let theme = cx.theme();
    let edge = if overdue {
        theme.danger
    } else {
        theme.muted_foreground
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(zoomed(cx, size))
        .rounded(px(size / 4.))
        .border(px(1.5))
        .map(|check| match done {
            true => check
                .bg(theme.primary)
                .border_color(theme.primary)
                .text_color(theme.primary_foreground)
                .child(Icon::new(IconName::Check).size(zoomed(cx, size - 3.))),
            false => check.border_color(edge),
        })
}

impl CalendarView {
    /// Um item numa linha de 22 px: evento com ponto e hora, tarefa com caixa,
    /// e o que dura vários dias como faixa que atravessa as células.
    pub(super) fn render_chip(
        &self,
        date: Date,
        index: usize,
        item: &Item,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let (foreground, muted, danger, info) = (
            theme.foreground,
            theme.muted_foreground,
            theme.danger,
            theme.info,
        );
        let selected = date == self.cursor && self.entry == Some(index);
        let done = item.kind == (EntryKind::Task { done: true });
        let is_task = matches!(item.kind, EntryKind::Task { .. });
        let band = item.all_day && !is_task;
        let time = item
            .start
            .filter(|_| !item.all_day)
            .map(|time| format_time(time, self.hour24));
        let source = item.source.clone();
        let task = match &item.source {
            Source::Task(key) => Some(key.clone()),
            Source::Event(_) => None,
        };
        // Numa faixa que continua, o nome só no começo dela ou da semana.
        let row_start = week_days(date, self.week_start)[0] == date;
        let titled = !band || !item.continues_before || row_start;
        let bleed = zoomed(cx, -BAND_BLEED);
        let radius = px(RADIUS_SM);
        let name = format!("cal-item-{date}-{index}");
        let title_color = if item.overdue {
            danger
        } else if done {
            muted
        } else {
            foreground
        };
        h_flex()
            .id(SharedString::from(name.clone()))
            .debug_selector(move || name)
            .flex_none()
            .h(zoomed(cx, CAL_ITEM))
            .gap(zoomed(cx, SPACE_1P5))
            .px(zoomed(cx, if band { SPACE_1P5 } else { SPACE_1 }))
            .min_w_0()
            .overflow_hidden()
            .rounded(radius)
            .border_1()
            .border_color(if selected {
                theme.primary
            } else {
                transparent_black()
            })
            .text_size(zoomed(cx, TEXT_SMALL))
            .cursor_pointer()
            .when(band, |chip| {
                chip.bg(info.opacity(0.16))
                    .when(item.continues_before, |chip| {
                        chip.ml(bleed).rounded_l(px(0.))
                    })
                    .when(item.continues_after, |chip| {
                        chip.mr(bleed).rounded_r(px(0.))
                    })
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.start_drag(DragKind::Move, Some(source.clone()), date, 0, cx);
                }),
            )
            .when_some(task, |chip, key| {
                let check = format!("cal-check-{date}-{index}");
                chip.child(
                    check_box(CAL_CHECK, done, item.overdue, cx)
                        .id(SharedString::from(check.clone()))
                        .debug_selector(move || check)
                        .cursor_pointer()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.toggle_task(&key, window, cx);
                        })),
                )
            })
            .when(!is_task && !band, |chip| {
                let dot = match item.kind {
                    EntryKind::Alarm => cx.theme().warning,
                    _ => info,
                };
                chip.child(
                    div()
                        .flex_none()
                        .size(zoomed(cx, CAL_DOT))
                        .rounded_full()
                        .bg(dot),
                )
            })
            .when_some(time, |chip, time| {
                chip.child(div().flex_none().text_color(muted).child(time))
            })
            .when(titled, |chip| {
                chip.child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_color(title_color)
                        .when(done, |title| title.line_through())
                        .child(item.title.clone()),
                )
            })
            .into_any_element()
    }

    /// O número do dia: hoje em círculo na cor de destaque; no mês, os dias de
    /// outro mês apagados.
    pub(super) fn day_number(&self, date: Date, today: Date, cx: &App) -> Div {
        let theme = cx.theme();
        let faded = self.mode == Mode::Month && date.month() != self.cursor.month();
        let text = zoomed(cx, TEXT_BODY);
        if date == today {
            return div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .h(zoomed(cx, CAL_TODAY))
                .min_w(zoomed(cx, CAL_TODAY))
                .px(zoomed(cx, SPACE_1P5))
                .rounded_full()
                .bg(theme.primary)
                .text_color(theme.primary_foreground)
                .text_size(text)
                .font_weight(FontWeight::SEMIBOLD)
                .child(date.day().to_string());
        }
        div()
            .flex_none()
            .text_size(text)
            .map(|day| match (faded, self.mode) {
                (true, _) => day.text_color(theme.muted_foreground.opacity(0.6)),
                (false, Mode::Month) => day.pl(zoomed(cx, SPACE_1)),
                (false, _) => day.font_weight(FontWeight::SEMIBOLD),
            })
            .when(faded, |day| day.pl(zoomed(cx, SPACE_1)))
            .child(date.day().to_string())
    }
}
