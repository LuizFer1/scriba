//! Cabeçalho do calendário (setas, "Hoje", título, modos e "Novo evento"), as
//! opções e o rodapé de atalhos.

use super::*;
use scriba_features::time::reports::Period;
use scriba_plugin_tracking::report_view::range_title;
use scriba_shell::app::zoomed;
use scriba_shell::i18n::language;
use scriba_shell::keycaps::footer_hints;
use scriba_shell::theme::metrics::{
    CAL_HEADER, CAL_TODAY_BUTTON, ICON_BUTTON, SPACE_2, SPACE_4, SPACE_5, TEXT_BODY, VIEW_TITLE,
};
use scriba_shell::views::header::primary_button;
use scriba_shell::workspace::chrome::{icon_button, segmented};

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

const MODES: [(Mode, &str); 3] = [
    (Mode::Month, "calendar.mode.month"),
    (Mode::Week, "calendar.mode.week"),
    (Mode::Day, "calendar.mode.day"),
];

impl CalendarView {
    /// O período por extenso: "dezembro de 2026", "14 a 20 de dezembro de 2026".
    pub fn title(&self) -> String {
        let lang = language();
        match self.mode {
            Mode::Month => range_title(lang, Period::Month, self.cursor, true).to_string(),
            Mode::Week => range_title(lang, Period::Week, self.range().0, true).to_string(),
            Mode::Day => tf(
                "calendar.title.day",
                &[
                    ("weekday", &weekday_name(self.cursor)),
                    ("date", &range_title(lang, Period::Day, self.cursor, true)),
                ],
            )
            .to_string(),
        }
    }

    pub(super) fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (popover, input, border) = (theme.popover, theme.input, theme.border);
        let wrap = |selector: &'static str, button: Button| {
            div()
                .debug_selector(move || selector.to_owned())
                .child(button)
        };
        let arrow = |id: &'static str, icon, tooltip: &str, steps: i64, cx: &mut Context<Self>| {
            wrap(
                id,
                icon_button(id, icon, ICON_BUTTON, 16., false, cx)
                    .tooltip(t(tooltip))
                    .on_click(cx.listener(move |this, _, _, cx| this.step_period(steps, cx))),
            )
        };
        let modes = MODES
            .iter()
            .map(|(_, key)| (key.to_string(), t(key)))
            .collect();
        let chosen = MODES.iter().position(|(mode, _)| *mode == self.mode);
        let view = cx.entity().downgrade();
        let pick = move |index: usize, _: &mut Window, cx: &mut App| {
            view.update(cx, |view, cx| view.set_mode(MODES[index].0, cx))
                .ok();
        };
        let today = Button::new("cal-today")
            .outline()
            .h(zoomed(cx, CAL_TODAY_BUTTON))
            .px(zoomed(cx, 14.))
            .text_size(zoomed(cx, TEXT_BODY))
            .bg(popover)
            .border_color(input)
            .child(t("calendar.today"))
            .on_click(cx.listener(|this, _, _, cx| {
                let today = host::today(cx);
                this.select_day(today, cx);
            }));
        let new = primary_button("cal-new", IconName::Plus, t("calendar.new"), cx).on_click(
            cx.listener(|this, _, window, cx| {
                let event = Self::proposal(this.cursor);
                this.create(event, window, cx);
            }),
        );
        let options = icon_button(
            "cal-options",
            IconName::CalendarCog,
            ICON_BUTTON,
            16.,
            self.options_open,
            cx,
        )
        .tooltip(t("calendar.settings"))
        .on_click(cx.listener(|this, _, _, cx| {
            this.options_open = !this.options_open;
            cx.notify();
        }));
        h_flex()
            .flex_none()
            .h(zoomed(cx, CAL_HEADER))
            .pl(zoomed(cx, SPACE_4))
            .pr(zoomed(cx, SPACE_5))
            .gap(zoomed(cx, SPACE_2))
            .border_b_1()
            .border_color(border)
            .child(arrow(
                "cal-previous",
                IconName::ChevronLeft,
                "calendar.previous",
                -1,
                cx,
            ))
            .child(arrow(
                "cal-next",
                IconName::ChevronRight,
                "calendar.next",
                1,
                cx,
            ))
            .child(wrap("cal-today", today))
            .child(div().w(zoomed(cx, SPACE_2)))
            .child(
                div()
                    .text_size(zoomed(cx, VIEW_TITLE))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.title()),
            )
            .child(div().flex_1())
            .child(segmented("cal-modes", modes, chosen, pick, cx))
            .child(wrap("cal-new", new))
            .child(wrap("cal-options", options))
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
