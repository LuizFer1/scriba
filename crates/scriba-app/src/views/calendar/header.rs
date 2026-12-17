//! Cabeçalho do calendário: título, opções e chips; e o rodapé de atalhos.

use super::*;
use crate::keycaps::footer_hints;

/// Teclas do rodapé e o que fazem; no mês as setas andam também de semana.
const MONTH_HINTS: [(&[&str], &str); 6] = [
    (&["←", "→", "↑", "↓"], "calendar.key.day"),
    (&["N"], "calendar.key.new"),
    (&["Tab"], "calendar.key.next"),
    (&["Enter"], "calendar.key.edit"),
    (&["key.space"], "calendar.key.done"),
    (&["Alt", "←", "→"], "calendar.key.move"),
];
const HOUR_HINTS: [(&[&str], &str); 5] = [
    (&["←", "→"], "calendar.key.day"),
    (&["N"], "calendar.key.new"),
    (&["Tab"], "calendar.key.next"),
    (&["Enter"], "calendar.key.edit"),
    (&["Alt", "↑", "↓"], "calendar.key.move"),
];

impl CalendarView {
    pub fn title(&self) -> String {
        let cursor = self.cursor;
        match self.mode {
            Mode::Month => format!("{} {}", month_name(cursor), cursor.year()),
            Mode::Week => {
                let (from, to) = self.range();
                if from.month() == to.month() {
                    format!(
                        "{}–{} {} {}",
                        from.day(),
                        to.day(),
                        month_name(to),
                        to.year()
                    )
                } else {
                    format!(
                        "{} {} – {} {} {}",
                        from.day(),
                        month_name(from),
                        to.day(),
                        month_name(to),
                        to.year()
                    )
                }
            }
            Mode::Day => format!(
                "{}, {} {} {}",
                weekday_name(cursor),
                cursor.day(),
                month_name(cursor),
                cursor.year()
            ),
        }
    }

    pub(super) fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let modes = [
            (Mode::Month, "calendar.mode.month"),
            (Mode::Week, "calendar.mode.week"),
            (Mode::Day, "calendar.mode.day"),
        ];
        let wrap = |selector: &'static str, button: Button| {
            div()
                .debug_selector(move || selector.to_owned())
                .child(button)
        };
        h_flex()
            .gap_2()
            .px_3()
            .py_2()
            .flex_wrap()
            .child(wrap(
                "cal-previous",
                Button::new("cal-previous")
                    .xsmall()
                    .ghost()
                    .icon(IconName::ChevronLeft)
                    .tooltip(t("calendar.previous"))
                    .on_click(cx.listener(|this, _, _, cx| this.step_period(-1, cx))),
            ))
            .child(wrap(
                "cal-today",
                Button::new("cal-today")
                    .xsmall()
                    .outline()
                    .label(t("calendar.today"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        let today = host::today(cx);
                        this.select_day(today, cx);
                    })),
            ))
            .child(wrap(
                "cal-next",
                Button::new("cal-next")
                    .xsmall()
                    .ghost()
                    .icon(IconName::ChevronRight)
                    .tooltip(t("calendar.next"))
                    .on_click(cx.listener(|this, _, _, cx| this.step_period(1, cx))),
            ))
            .child(
                div()
                    .ml_1()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.title()),
            )
            .child(div().flex_1())
            .children(modes.map(|(mode, key)| {
                let button = Button::new(key)
                    .xsmall()
                    .ghost()
                    .label(t(key))
                    .selected(self.mode == mode)
                    .on_click(cx.listener(move |this, _, _, cx| this.set_mode(mode, cx)));
                wrap(key, button)
            }))
            .child(wrap(
                "cal-new",
                Button::new("cal-new")
                    .xsmall()
                    .primary()
                    .icon(IconName::Plus)
                    .label(t("calendar.new"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        let event = this.proposal(this.cursor);
                        this.create(event, window, cx);
                    })),
            ))
            .child(wrap(
                "cal-options",
                Button::new("cal-options")
                    .xsmall()
                    .ghost()
                    .icon(IconName::Settings2)
                    .tooltip(t("calendar.settings"))
                    .selected(self.options_open)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.options_open = !this.options_open;
                        cx.notify();
                    })),
            ))
    }

    pub(super) fn render_options(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let choice = |id: &'static str,
                      label: &str,
                      on: bool,
                      setting: &'static str,
                      value: &'static str| {
            div().debug_selector(move || id.to_owned()).child(
                Button::new(id)
                    .xsmall()
                    .outline()
                    .label(t(label))
                    .selected(on)
                    .on_click(move |_, _, cx| host::set_setting(cx, setting, value.into())),
            )
        };
        let monday = self.week_start == WeekStart::Monday;
        h_flex()
            .gap_2()
            .px_3()
            .pb_2()
            .flex_wrap()
            .text_caption()
            .child(div().text_color(muted).child(t("calendar.week_start")))
            .child(choice(
                "cal-monday",
                "calendar.week_start.monday",
                monday,
                "week_start",
                "monday",
            ))
            .child(choice(
                "cal-sunday",
                "calendar.week_start.sunday",
                !monday,
                "week_start",
                "sunday",
            ))
            .child(
                div()
                    .ml_3()
                    .text_color(muted)
                    .child(t("calendar.time_format")),
            )
            .child(choice(
                "cal-24h",
                "calendar.time_format.24",
                self.hour24,
                "time_format",
                "24h",
            ))
            .child(choice(
                "cal-12h",
                "calendar.time_format.12",
                !self.hour24,
                "time_format",
                "12h",
            ))
    }

    /// Um item como etiqueta (mês e faixa de dia inteiro).
    pub(super) fn render_chip(
        &self,
        date: Date,
        index: usize,
        item: &Item,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let selected = date == self.cursor && self.entry == Some(index);
        let done = item.kind == (EntryKind::Task { done: true });
        let overdue = item.overdue;
        let (background, icon) = match item.kind {
            EntryKind::Event => (theme.primary.opacity(0.18), None),
            EntryKind::Alarm => (theme.warning.opacity(0.2), Some(IconName::Bell)),
            EntryKind::Task { .. } => (theme.muted, None),
        };
        let time = item
            .start
            .filter(|_| !item.all_day)
            .map(|time| format_time(time, self.hour24));
        let source = item.source.clone();
        let task = match &item.source {
            Source::Task(key) => Some(key.clone()),
            Source::Event(_) => None,
        };
        let name = format!("cal-item-{date}-{index}");
        h_flex()
            .id(SharedString::from(name.clone()))
            .debug_selector(move || name)
            .gap_1()
            .items_center()
            .px_1()
            .h(px(20.))
            .flex_shrink_0()
            .overflow_hidden()
            .rounded(px(4.))
            .bg(background)
            .border_1()
            .border_color(if selected {
                theme.primary
            } else {
                transparent_black()
            })
            .text_caption()
            .cursor_pointer()
            .when(done, |chip| chip.text_color(theme.muted_foreground))
            .when(overdue, |chip| chip.text_color(theme.danger))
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
                    div()
                        .debug_selector(move || check)
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(
                            Checkbox::new(("cal-check", index))
                                .xsmall()
                                .checked(done)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.toggle_task(&key, window, cx);
                                })),
                        ),
                )
            })
            .when_some(icon, |chip, icon| chip.child(Icon::new(icon).xsmall()))
            .when_some(time, |chip, time| {
                chip.child(
                    div()
                        .flex_shrink_0()
                        .text_color(theme.muted_foreground)
                        .child(time),
                )
            })
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .when(done, |title| title.line_through())
                    .child(item.title.clone()),
            )
            .when(item.repeats, |chip| {
                chip.child(Icon::new(IconName::Repeat).xsmall())
            })
            .into_any_element()
    }

    pub(super) fn day_number(&self, date: Date, today: Date, cx: &App) -> Div {
        let theme = cx.theme();
        let faded = self.mode == Mode::Month && date.month() != self.cursor.month();
        div()
            .size(px(20.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .text_caption()
            .when(faded, |day| day.text_color(theme.muted_foreground))
            .when(date == today, |day| {
                day.bg(theme.primary).text_color(theme.primary_foreground)
            })
            .child(date.day().to_string())
    }

    /// Se o dia está dentro do intervalo sendo criado por arraste.
    pub(super) fn creating(&self, date: Date) -> bool {
        self.drag.as_ref().is_some_and(|drag| {
            drag.kind == DragKind::Create
                && date >= drag.from_day.min(drag.day)
                && date <= drag.from_day.max(drag.day)
        })
    }

    /// Atalhos do modo, desenhados como teclas.
    pub(super) fn render_hints(&self, cx: &App) -> Div {
        footer_hints(
            match self.mode {
                Mode::Month => &MONTH_HINTS,
                Mode::Week | Mode::Day => &HOUR_HINTS,
            },
            cx,
        )
    }
}
