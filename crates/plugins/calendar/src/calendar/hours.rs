//! Grade de horas (semana e dia).

use super::*;
use scriba_shell::app::zoomed;
use scriba_shell::theme::metrics::{
    CAL_ALL_DAY, CAL_COLUMN_HEAD, CAL_GUTTER, CAL_NOW_DOT, RADIUS_MD, SPACE_0P5, SPACE_1,
    SPACE_1P5, SPACE_2, SPACE_3, TEXT_BODY, TEXT_CAPTION, TEXT_SMALL,
};

/// Itens que cabem na faixa de dia inteiro antes do "+n".
const ALL_DAY_ITEMS: usize = 2;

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
        let (primary, secondary) = (theme.primary, theme.secondary_foreground);
        let background = theme.background;
        let (start, end) = span;
        // Um px de folga em cima e dois embaixo, para a linha da hora aparecer.
        let top = start as f32 / 60. * HOUR_HEIGHT + 1.;
        // Curto demais não daria para ler nem pegar.
        let height = ((end - start).max(24) as f32 / 60. * HOUR_HEIGHT - 3.).max(18.);
        let selected = date == self.cursor && self.entry == Some(index);
        let color = match item.kind {
            EntryKind::Alarm => theme.warning,
            _ => theme.info,
        };
        let time = |minute: i32| format_time(time_at(minute), self.hour24);
        let times = if item.kind == EntryKind::Alarm {
            time(start).into()
        } else {
            tf(
                "calendar.time_range",
                &[("from", &time(start)), ("to", &time(end))],
            )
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
        let radius = px(RADIUS_MD);
        let name = format!("cal-item-{date}-{index}");
        div()
            .id(SharedString::from(name.clone()))
            .debug_selector(move || name)
            .absolute()
            .top(px(top))
            .h(px(height))
            .left(relative(column as f32 / of as f32))
            .w(relative(1. / of as f32))
            .pl(zoomed(cx, SPACE_1))
            .pr(zoomed(cx, SPACE_2))
            // Fundo opaco por baixo da cor: a linha do agora e as das horas
            // passam por trás do bloco em vez de riscar o título.
            .child(
                div().size_full().rounded(radius).bg(background).child(
                    v_flex()
                        .size_full()
                        .overflow_hidden()
                        .px(zoomed(cx, SPACE_2))
                        .py(zoomed(cx, if height >= 34. { SPACE_1P5 } else { 1. }))
                        .rounded(radius)
                        .bg(color.opacity(0.16))
                        .border_1()
                        .border_color(if selected {
                            primary
                        } else {
                            color.opacity(0.4)
                        })
                        .child(
                            div()
                                .truncate()
                                .text_size(zoomed(cx, TEXT_SMALL))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(item.title.clone()),
                        )
                        // Em bloco curto só cabe o título.
                        .when(height >= 34., |block| {
                            block.child(
                                div()
                                    .truncate()
                                    .text_size(zoomed(cx, TEXT_CAPTION))
                                    .text_color(secondary)
                                    .child(times),
                            )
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

    /// O cabeçalho de uma coluna: "seg 14", hoje com o número em círculo.
    fn column_head(&self, date: Date, today: Date, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let color = match date == today || date == self.cursor {
            true => theme.foreground,
            false => theme.secondary_foreground,
        };
        h_flex()
            .id(SharedString::from(format!("cal-head-{date}")))
            .flex_1()
            .flex_basis(px(0.))
            .min_w_0()
            .gap(zoomed(cx, SPACE_2))
            .pl(zoomed(cx, SPACE_3))
            .border_r_1()
            .border_color(theme.border)
            .text_size(zoomed(cx, TEXT_BODY))
            .text_color(color)
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| this.select_day(date, cx)))
            .child(weekday_name(date))
            .child(self.day_number(date, today, cx))
    }

    /// A célula de dia inteiro: tarefas e eventos sem hora; o que não cabe vira "+n".
    fn all_day_cell(&self, date: Date, today: Date, cx: &mut Context<Self>) -> impl IntoElement {
        let items = self.items(date).to_vec();
        let shown: Vec<(usize, &Item)> = items
            .iter()
            .enumerate()
            .filter(|(_, item)| item.all_day)
            .collect();
        let take = match shown.len() > ALL_DAY_ITEMS {
            true => ALL_DAY_ITEMS - 1,
            false => shown.len(),
        };
        let hidden = shown.len() - take;
        let chips: Vec<AnyElement> = shown
            .iter()
            .take(take)
            .map(|(index, item)| self.render_chip(date, *index, item, cx))
            .collect();
        let theme = cx.theme();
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
            .border_color(theme.border)
            .when(date == today, |cell| cell.bg(theme.sidebar))
            .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                let in_row = this
                    .drag
                    .as_ref()
                    .is_some_and(|drag| drag.from_minute == 0 && drag.kind == DragKind::Move);
                if in_row && event.pressed_button == Some(MouseButton::Left) {
                    this.drag_to(date, 0, cx);
                }
            }))
            .children(chips)
            .when(hidden > 0, |cell| {
                let more = tf("calendar.more", &[("count", &hidden.to_string())]);
                cell.child(
                    div()
                        .id(SharedString::from(format!("cal-more-{date}")))
                        .flex_none()
                        .px(zoomed(cx, SPACE_1))
                        .text_size(zoomed(cx, TEXT_CAPTION))
                        .text_color(cx.theme().muted_foreground)
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.mode = Mode::Day;
                            this.select_day(date, cx);
                        }))
                        .child(more),
                )
            })
    }

    pub(super) fn render_hours(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let now = host::now(cx);
        let today = now.date();
        let theme = cx.theme();
        let (border, input, muted) = (theme.border, theme.input, theme.muted_foreground);
        let dates: Vec<Date> = self.days.iter().map(|(date, _)| *date).collect();
        let hour24 = self.hour24;
        let gutter_width = zoomed(cx, CAL_GUTTER);
        let gutter_cell = || {
            div()
                .w(gutter_width)
                .flex_none()
                .border_r_1()
                .border_color(border)
        };

        let mut head = h_flex()
            .flex_none()
            .h(zoomed(cx, CAL_COLUMN_HEAD))
            .items_stretch()
            .border_b_1()
            .border_color(border)
            .child(gutter_cell());
        let mut all_day = h_flex()
            .flex_none()
            .min_h(zoomed(cx, CAL_ALL_DAY))
            .items_stretch()
            .border_b_1()
            .border_color(input)
            .child(
                gutter_cell()
                    .pt(zoomed(cx, SPACE_2))
                    .pr(zoomed(cx, SPACE_2))
                    .text_right()
                    .text_size(zoomed(cx, TEXT_CAPTION))
                    .line_height(relative(1.3))
                    .text_color(muted)
                    .child(t("calendar.all_day.lines")),
            );
        for &date in &dates {
            head = head.child(self.column_head(date, today, cx));
            all_day = all_day.child(self.all_day_cell(date, today, cx));
        }

        // A hora colada no alto da rolagem ficaria cortada pela borda.
        let scrolled = -f32::from(self.scroll.offset().y);
        let gutter = gutter_cell().relative().h(px(24. * HOUR_HEIGHT)).children(
            (1..24i32)
                .filter(|&hour| hour as f32 * HOUR_HEIGHT - 8. >= scrolled)
                .map(|hour| {
                    div()
                        .absolute()
                        .top(px(hour as f32 * HOUR_HEIGHT - 8.))
                        .right(zoomed(cx, SPACE_2))
                        .text_size(zoomed(cx, TEXT_CAPTION))
                        .text_color(muted)
                        .child(format_time(time_at(hour * 60), hour24))
                }),
        );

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
            let (line, now_color) = (theme.ring, theme.primary);
            let dot = zoomed(cx, CAL_NOW_DOT);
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
                    .border_r_1()
                    .border_color(border)
                    .when(date == today, |column| column.bg(theme.sidebar))
                    .children((1..24u8).map(|hour| {
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .top(px(f32::from(hour) * HOUR_HEIGHT - 1.))
                            .h(px(1.))
                            .bg(border)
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
                                .bg(now_color.opacity(0.25)),
                        )
                    })
                    .children(blocks)
                    // A hora atual: linha de 2 px com um ponto no começo, por
                    // cima dos blocos.
                    .when(date == today, |column| {
                        let top = minute_of(now.time()) as f32 / 60. * HOUR_HEIGHT;
                        column.child(
                            div()
                                .absolute()
                                .left(px(-5.))
                                .right_0()
                                .top(px(top))
                                .h(px(2.))
                                .bg(line)
                                .child(
                                    div()
                                        .absolute()
                                        .left_0()
                                        .top(px(1.) - dot / 2.)
                                        .size(dot)
                                        .rounded_full()
                                        .bg(line),
                                ),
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
                    })),
            );
        }

        v_flex()
            .flex_1()
            .min_h_0()
            .child(head)
            .child(all_day)
            .child(
                div()
                    .id("cal-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    // As horas do alto dependem da rolagem.
                    .on_scroll(cx.listener(|_, _, _, cx| cx.notify()))
                    .child(h_flex().items_start().child(gutter).child(grid)),
            )
    }
}
