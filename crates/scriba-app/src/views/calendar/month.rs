//! Grade do mês.

use super::*;

impl CalendarView {
    pub(super) fn render_month(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let today = host::today(cx);
        let border = cx.theme().border;
        let dates: Vec<Date> = self.days.iter().map(|(date, _)| *date).collect();
        let weeks: Vec<&[Date]> = dates.chunks(7).collect();
        let header = h_flex().border_b_1().border_color(border).children(
            weeks
                .first()
                .into_iter()
                .flat_map(|week| week.iter())
                .map(|date| {
                    div()
                        .flex_1()
                        .px_2()
                        .py_1()
                        .text_caption()
                        .text_color(cx.theme().muted_foreground)
                        .child(weekday_name(*date))
                }),
        );
        let mut grid = v_flex().flex_1().min_h_0();
        for week in weeks {
            let mut row = h_flex().flex_1().min_h(px(88.)).items_stretch();
            for &date in week {
                let items = self.items(date).to_vec();
                let hidden = items.len().saturating_sub(MONTH_ITEMS);
                let selected = date == self.cursor;
                let chips: Vec<AnyElement> = items
                    .iter()
                    .enumerate()
                    .take(MONTH_ITEMS)
                    .map(|(index, item)| self.render_chip(date, index, item, cx))
                    .collect();
                let theme = cx.theme();
                let weekend = matches!(date.weekday(), Weekday::Saturday | Weekday::Sunday);
                let other_month = date.month() != self.cursor.month();
                let name = format!("cal-day-{date}");
                row = row.child(
                    v_flex()
                        .id(SharedString::from(name.clone()))
                        .debug_selector(move || name)
                        .flex_1()
                        .flex_basis(px(0.))
                        .min_w_0()
                        .overflow_hidden()
                        .gap_0p5()
                        .p_1()
                        .border_r_1()
                        .border_b_1()
                        .border_color(border)
                        .when(weekend || other_month, |cell| {
                            cell.bg(theme.muted.opacity(0.4))
                        })
                        .when(selected, |cell| cell.bg(theme.accent))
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
                        .child(self.day_number(date, today, cx))
                        .children(chips)
                        .when(hidden > 0, |cell| {
                            let more = tf("calendar.more", &[("count", &hidden.to_string())]);
                            cell.child(
                                div()
                                    .id(SharedString::from(format!("cal-more-{date}")))
                                    .px_1()
                                    .text_caption()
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
                        }),
                );
            }
            grid = grid.child(row);
        }
        v_flex()
            .flex_1()
            .min_h_0()
            .border_t_1()
            .border_color(border)
            .child(header)
            .child(grid)
    }
}
