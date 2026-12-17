//! Grade de horas (semana e dia).

use super::*;

impl CalendarView {
    /// Um item com hora, posicionado na coluna do dia.
    pub(super) fn render_block(
        &self,
        date: Date,
        index: usize,
        item: &Item,
        span: (i32, i32),
        (column, of): (usize, usize),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let (primary, muted) = (theme.primary, theme.muted_foreground);
        let background = theme.background;
        let (start, end) = span;
        let top = start as f32 / 60. * HOUR_HEIGHT;
        // Curto demais não daria para ler nem pegar.
        let height = ((end - start).max(24) as f32 / 60. * HOUR_HEIGHT).max(18.);
        let selected = date == self.cursor && self.entry == Some(index);
        let color = match item.kind {
            EntryKind::Alarm => theme.warning,
            _ => primary,
        };
        let time = |minute: i32| format_time(time_at(minute), self.hour24);
        let times = if item.kind == EntryKind::Alarm {
            time(start)
        } else {
            format!("{} – {}", time(start), time(end))
        };
        let source = item.source.clone();
        let resizable = item.kind == EntryKind::Event;
        let handle = |edge: DragKind, cx: &mut Context<Self>| {
            let source = item.source.clone();
            let side = if edge == DragKind::ResizeStart {
                "start"
            } else {
                "end"
            };
            let name = format!("cal-resize-{side}-{date}-{index}");
            div()
                .debug_selector(move || name)
                .absolute()
                .left_0()
                .right_0()
                .h(px(5.))
                .when(edge == DragKind::ResizeStart, |handle| handle.top_0())
                .when(edge == DragKind::ResizeEnd, |handle| handle.bottom_0())
                .cursor_row_resize()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        let minute = this.minute_at(event.position);
                        this.start_drag(edge, Some(source.clone()), date, minute, cx);
                    }),
                )
        };
        let top_handle =
            (resizable && !item.continues_before).then(|| handle(DragKind::ResizeStart, cx));
        let bottom_handle =
            (resizable && !item.continues_after).then(|| handle(DragKind::ResizeEnd, cx));
        let name = format!("cal-item-{date}-{index}");
        div()
            .id(SharedString::from(name.clone()))
            .debug_selector(move || name)
            .absolute()
            .top(px(top))
            .h(px(height))
            .left(relative(column as f32 / of as f32))
            .w(relative(1. / of as f32))
            .px_px()
            // Fundo opaco por baixo da cor: a linha do agora e as das horas
            // passam por trás do bloco em vez de riscar o título.
            .child(
                div().size_full().rounded(px(4.)).bg(background).child(
                    v_flex()
                        .size_full()
                        .overflow_hidden()
                        .px_1()
                        .rounded(px(4.))
                        .bg(color.opacity(0.18))
                        .border_1()
                        .border_color(if selected {
                            primary
                        } else {
                            color.opacity(0.5)
                        })
                        .text_caption()
                        .child(div().truncate().child(item.title.clone()))
                        // Em bloco curto só cabe o título.
                        .when(height >= 34., |block| {
                            block.child(div().truncate().text_color(muted).child(times))
                        }),
                ),
            )
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    let minute = this.minute_at(event.position);
                    this.start_drag(DragKind::Move, Some(source.clone()), date, minute, cx);
                }),
            )
            .children(top_handle)
            .children(bottom_handle)
            .into_any_element()
    }

    pub(super) fn render_hours(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let now = host::now(cx);
        let today = now.date();
        let theme_border = cx.theme().border;
        let muted = cx.theme().muted_foreground;
        let dates: Vec<Date> = self.days.iter().map(|(date, _)| *date).collect();
        let hour24 = self.hour24;

        let mut head = h_flex()
            .items_stretch()
            .border_b_1()
            .border_color(theme_border)
            .child(div().w(px(GUTTER)).flex_shrink_0());
        let mut all_day = h_flex()
            .items_stretch()
            .border_b_1()
            .border_color(theme_border)
            .child(
                div()
                    .w(px(GUTTER))
                    .flex_shrink_0()
                    .px_1()
                    .py_1()
                    .text_caption()
                    .text_color(muted)
                    .child(t("calendar.all_day")),
            );
        for &date in &dates {
            let selected = date == self.cursor;
            head = head.child(
                h_flex()
                    .id(SharedString::from(format!("cal-head-{date}")))
                    .flex_1()
                    .flex_basis(px(0.))
                    .justify_center()
                    .gap_1()
                    .py_1()
                    .text_caption()
                    .cursor_pointer()
                    .when(selected, |head| head.bg(cx.theme().accent))
                    .on_click(cx.listener(move |this, _, _, cx| this.select_day(date, cx)))
                    .child(div().text_color(muted).child(weekday_name(date)))
                    .child(self.day_number(date, today, cx)),
            );
            let chips: Vec<AnyElement> = self
                .items(date)
                .to_vec()
                .iter()
                .enumerate()
                .filter(|(_, item)| item.all_day)
                .map(|(index, item)| self.render_chip(date, index, item, cx))
                .collect();
            let name = format!("cal-day-{date}");
            all_day = all_day.child(
                v_flex()
                    .id(SharedString::from(name.clone()))
                    .debug_selector(move || name)
                    .flex_1()
                    .flex_basis(px(0.))
                    .min_w_0()
                    .min_h(px(26.))
                    .gap_0p5()
                    .p_0p5()
                    .border_l_1()
                    .border_color(theme_border)
                    .when(date == today, |cell| {
                        cell.bg(cx.theme().accent.opacity(0.5))
                    })
                    .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                        let in_row = this.drag.as_ref().is_some_and(|drag| {
                            drag.from_minute == 0 && drag.kind == DragKind::Move
                        });
                        if in_row && event.pressed_button == Some(MouseButton::Left) {
                            this.drag_to(date, 0, cx);
                        }
                    }))
                    .children(chips),
            );
        }

        let gutter = div()
            .relative()
            .w(px(GUTTER))
            .flex_shrink_0()
            .h(px(24. * HOUR_HEIGHT))
            .children((1..24).map(|hour| {
                div()
                    .absolute()
                    .top(px(f32::from(hour as u8) * HOUR_HEIGHT - 8.))
                    .right_1()
                    .text_caption()
                    .text_color(muted)
                    .child(format_time(time_at(hour * 60), hour24))
            }));

        let grid_bounds = self.grid.clone();
        let mut grid = h_flex()
            .relative()
            .flex_1()
            .items_stretch()
            .h(px(24. * HOUR_HEIGHT))
            .child(
                canvas(move |bounds, _, _| grid_bounds.set(bounds), |_, _, _, _| {})
                    .absolute()
                    .size_full(),
            );
        for &date in &dates {
            let items = self.items(date).to_vec();
            let timed: Vec<(usize, (i32, i32))> = items
                .iter()
                .enumerate()
                .filter_map(|(index, item)| Some((index, item.span()?)))
                .collect();
            let spans: Vec<(i32, i32)> = timed
                .iter()
                // Itens curtos ocupam na tela mais do que duram.
                .map(|(_, (start, end))| (*start, (*end).max(*start + 24)))
                .collect();
            let layout = columns(&spans);
            let blocks: Vec<AnyElement> = timed
                .iter()
                .zip(layout)
                .map(|(&(index, span), place)| {
                    self.render_block(date, index, &items[index], span, place, cx)
                })
                .collect();
            let creating = self
                .drag
                .as_ref()
                .filter(|drag| drag.kind == DragKind::Create && drag.from_day == date)
                .filter(|drag| drag.minutes() != 0)
                .map(|drag| {
                    let from = snap(drag.from_minute.min(drag.minute));
                    let to = snap(drag.from_minute.max(drag.minute));
                    (from, to)
                });
            let theme = cx.theme();
            let name = format!("cal-column-{date}");
            grid = grid.child(
                div()
                    .id(SharedString::from(name.clone()))
                    .debug_selector(move || name)
                    .relative()
                    .flex_1()
                    .flex_basis(px(0.))
                    .min_w_0()
                    .h_full()
                    .border_l_1()
                    .border_color(theme_border)
                    .when(date == today, |column| column.bg(theme.accent.opacity(0.5)))
                    .children((1..24u8).map(|hour| {
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .top(px(f32::from(hour) * HOUR_HEIGHT))
                            .h(px(1.))
                            .bg(theme_border)
                    }))
                    .when_some(creating, |column, (from, to)| {
                        column.child(
                            div()
                                .absolute()
                                .left_0()
                                .right_0()
                                .top(px(from as f32 / 60. * HOUR_HEIGHT))
                                .h(px((to - from).max(15) as f32 / 60. * HOUR_HEIGHT))
                                .rounded(px(4.))
                                .bg(theme.primary.opacity(0.25)),
                        )
                    })
                    .when(date == today, |column| {
                        let minute = minute_of(now.time());
                        column.child(
                            div()
                                .absolute()
                                .left_0()
                                .right_0()
                                .top(px(minute as f32 / 60. * HOUR_HEIGHT))
                                .h(px(1.))
                                .bg(theme.primary),
                        )
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                            let minute = this.minute_at(event.position);
                            this.start_drag(DragKind::Create, None, date, minute, cx);
                        }),
                    )
                    .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                        if event.pressed_button == Some(MouseButton::Left) {
                            let minute = this.minute_at(event.position);
                            this.drag_to(date, minute, cx);
                        }
                    }))
                    .children(blocks),
            );
        }

        v_flex()
            .flex_1()
            .min_h_0()
            .border_t_1()
            .border_color(theme_border)
            .child(head)
            .child(all_day)
            .child(
                div()
                    .id("cal-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(h_flex().items_start().child(gutter).child(grid)),
            )
    }
}
