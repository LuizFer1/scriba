//! Grade do mês.

use super::*;
use scriba_shell::app::zoomed;
use scriba_shell::theme::metrics::{
    CAL_DAY_ROW, CAL_WEEKDAYS, SPACE_0P5, SPACE_1P5, SPACE_2, SPACE_3, TEXT_CAPTION, TEXT_SMALL,
};

/// O fundo dos fins de semana: só um sopro acima do fundo.
const WEEKEND_TINT: f32 = 0.012;

impl CalendarView {
    pub(super) fn render_month(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let today = host::today(cx);
        let theme = cx.theme();
        let (border, muted, foreground) = (theme.border, theme.muted_foreground, theme.foreground);
        let dates: Vec<Date> = self.days.iter().map(|(date, _)| *date).collect();
        let weeks: Vec<&[Date]> = dates.chunks(7).collect();
        let shows_today = dates.contains(&today);
        let header = h_flex()
            .flex_none()
            .h(zoomed(cx, CAL_WEEKDAYS))
            .border_b_1()
            .border_color(border)
            .children(
                weeks
                    .first()
                    .into_iter()
                    .flat_map(|week| week.iter())
                    .map(|date| {
                        let on = shows_today && date.weekday() == today.weekday();
                        div()
                            .flex_1()
                            .flex_basis(px(0.))
                            .pl(zoomed(cx, SPACE_3))
                            .text_size(zoomed(cx, TEXT_SMALL))
                            .map(|day| match on {
                                true => {
                                    day.text_color(foreground).font_weight(FontWeight::SEMIBOLD)
                                }
                                false => day.text_color(muted),
                            })
                            .child(weekday_name(*date))
                    }),
            );
        let mut grid = v_flex().flex_1().min_h_0();
        for week in weeks {
            let mut row = h_flex()
                .flex_1()
                .flex_basis(px(0.))
                .min_h(px(88.))
                .items_stretch();
            for &date in week {
                row = row.child(self.render_cell(date, today, cx));
            }
            grid = grid.child(row);
        }
        v_flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .child(header)
            .child(grid)
    }

    fn render_cell(&self, date: Date, today: Date, cx: &mut Context<Self>) -> Stateful<Div> {
        let items = self.items(date).to_vec();
        let hidden = items.len().saturating_sub(MONTH_ITEMS);
        let chips: Vec<AnyElement> = items
            .iter()
            .enumerate()
            .take(MONTH_ITEMS)
            .map(|(index, item)| self.render_chip(date, index, item, cx))
            .collect();
        let theme = cx.theme();
        let weekend = matches!(date.weekday(), Weekday::Saturday | Weekday::Sunday);
        let selected = date == self.cursor;
        let name = format!("cal-day-{date}");
        v_flex()
            .id(SharedString::from(name.clone()))
            .debug_selector(move || name)
            .flex_1()
            .flex_basis(px(0.))
            .min_w_0()
            .overflow_hidden()
            .gap(px(SPACE_0P5))
            .px(zoomed(cx, SPACE_2))
            .py(zoomed(cx, SPACE_1P5))
            .border_r_1()
            .border_b_1()
            .border_color(theme.border)
            .when(weekend, |cell| {
                cell.bg(theme.foreground.opacity(WEEKEND_TINT))
            })
            // O dia escolhido: um tom acima, com contorno.
            .when(selected, |cell| {
                cell.bg(theme.sidebar).border_1().border_color(theme.input)
            })
            .when(self.creating(date), |cell| {
                cell.bg(theme.primary.opacity(0.15))
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    this.start_drag(DragKind::Create, None, date, 0, cx);
                }),
            )
            .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                if event.pressed_button == Some(MouseButton::Left) {
                    this.drag_to(date, 0, cx);
                }
            }))
            .child(
                h_flex()
                    .flex_none()
                    .h(zoomed(cx, CAL_DAY_ROW))
                    .mb(px(SPACE_0P5))
                    .child(self.day_number(date, today, cx)),
            )
            .children(chips)
            .when(hidden > 0, |cell| {
                let more = tf("calendar.more", &[("count", &hidden.to_string())]);
                cell.child(
                    div()
                        .id(SharedString::from(format!("cal-more-{date}")))
                        .flex_none()
                        .px(zoomed(cx, 4.))
                        .text_size(zoomed(cx, TEXT_CAPTION))
                        .text_color(cx.theme().muted_foreground)
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.mode = Mode::Day;
                                this.select_day(date, cx);
                            }),
                        )
                        .child(more),
                )
            })
    }
}
