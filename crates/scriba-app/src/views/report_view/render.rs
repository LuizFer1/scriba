//! A tela do relatório: resumo, período em linguagem natural, gráfico e quebras.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::chart::BarChart;
use gpui_kit::component::{ActiveTheme as _, Selectable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use jiff::civil::Date;
use scriba_core::time::reports::Period;

use super::{Bar, Entry, PERIODS, ReportView, has_data, last_day};
use crate::app::zoomed;
use crate::i18n::{Lang, language, t, t_in, tf_in};
use crate::theme::metrics::TextCaption as _;
use crate::views::report_sessions::{CONTEXT, CloseSessions};
use crate::views::{host, short_duration};
use crate::workspace::{command_button, empty_state};

/// O período por extenso: "14 a 20 de dezembro de 2026", "dezembro de 2026".
pub(super) fn range_title(lang: Lang, period: Period, start: Date) -> SharedString {
    let month = |date: Date| t_in(lang, &format!("calendar.month.{}", date.month()));
    let day = |date: Date| {
        tf_in(
            lang,
            "report.date",
            &[
                ("day", &date.day().to_string()),
                ("month", &month(date)),
                ("year", &date.year().to_string()),
            ],
        )
    };
    let end = last_day(period, start);
    match period {
        Period::Day => day(start),
        Period::Month => tf_in(
            lang,
            "report.month",
            &[
                ("month", &month(start)),
                ("year", &start.year().to_string()),
            ],
        ),
        Period::Week if start.month() == end.month() => tf_in(
            lang,
            "report.range.month",
            &[
                ("from", &start.day().to_string()),
                ("to", &end.day().to_string()),
                ("month", &month(end)),
                ("year", &end.year().to_string()),
            ],
        ),
        Period::Week => tf_in(
            lang,
            "report.range",
            &[("from", &day(start)), ("to", &day(end))],
        ),
    }
}

impl ReportView {
    /// Uma quebra, com a barra de proporção em relação ao total do período.
    fn table(&self, title: &str, entries: &[Entry], total: i64, cx: &App) -> impl IntoElement {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        v_flex()
            .flex_1()
            .min_w(zoomed(cx, 200.))
            .border_1()
            .border_color(theme.border)
            .rounded(theme.radius)
            .p_3()
            .gap_2()
            .child(
                div()
                    .text_caption()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(muted)
                    .child(t(title)),
            )
            .children(entries.iter().map(|entry| {
                let share = entry.seconds as f32 / total.max(1) as f32;
                v_flex()
                    .gap_1()
                    .child(
                        h_flex()
                            .gap_2()
                            .justify_between()
                            .child(div().min_w_0().truncate().child(entry.name.clone()))
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_color(muted)
                                    .child(short_duration(entry.seconds)),
                            ),
                    )
                    .child(
                        div()
                            .h(px(4.))
                            .w_full()
                            .rounded_full()
                            .bg(theme.muted)
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(share.clamp(0., 1.)))
                                    .rounded_full()
                                    .bg(theme.primary),
                            ),
                    )
            }))
    }

    fn chart(&self, bars: Vec<Bar>, cx: &App) -> impl IntoElement {
        let selected = cx.theme().primary;
        let neutral = cx.theme().muted_foreground.opacity(0.4);
        div()
            .debug_selector(|| "report-chart".to_owned())
            .h(zoomed(cx, 180.))
            .w_full()
            .child(
                BarChart::new(bars)
                    .band(|bar: &Bar| bar.label.clone())
                    .value(|bar: &Bar| bar.hours)
                    .fill(move |bar: &Bar, _, _, _| if bar.selected { selected } else { neutral })
                    .label(|bar: &Bar| -> SharedString {
                        if bar.selected {
                            short_duration((bar.hours * 3600.).round() as i64).into()
                        } else {
                            "".into()
                        }
                    })
                    .name(t("report.hours"))
                    .value_axis(true)
                    .value_tick_format(|hours| format!("{hours:.0}h"))
                    .tooltip_value(|bar: &Bar, _| {
                        short_duration((bar.hours * 3600.).round() as i64).into()
                    }),
            )
    }

    /// Sem tempo registrado: os três caminhos para registrar e os comandos deles.
    fn empty(&self, cx: &App) -> impl IntoElement {
        let button = |id: &'static str, command, label| {
            div().debug_selector(|| id.to_owned()).child(command_button(
                id,
                command,
                label,
                &self.workspace,
                cx,
            ))
        };
        empty_state(
            IconName::Clock,
            t("report.empty"),
            t("report.empty.paths"),
            None,
            cx,
        )
        .debug_selector(|| "report-empty".to_owned())
        .child(
            h_flex()
                .gap_2()
                .px_4()
                .flex_wrap()
                .child(button("report-empty-tasks", "tasks.open", "tasks.cmd.open"))
                .child(button(
                    "report-empty-toggle",
                    "time.toggle",
                    "time.cmd.toggle",
                ))
                .child(button(
                    "report-empty-pomodoro",
                    "pomodoro.toggle",
                    "pomodoro.cmd.toggle",
                )),
        )
    }
}

impl Render for ReportView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tz = host::now(cx).time_zone().clone();
        let (seconds, [by_task, by_note, by_tag]) = self.summary(cx);
        let bars = self.bars(&tz);
        let periods = PERIODS
            .iter()
            .enumerate()
            .map(|(index, (period, key))| {
                let period = *period;
                Button::new(("period", index))
                    .xsmall()
                    .ghost()
                    .label(t(key))
                    .selected(self.period == period)
                    .on_click(cx.listener(move |this, _, _, cx| this.set_period(period, cx)))
            })
            .collect::<Vec<_>>();
        let range = range_title(language(), self.period, self.start);
        let sessions = self.selected_sessions(&tz).len();
        let muted = cx.theme().muted_foreground;
        let charted = has_data(&bars);
        v_flex()
            .id("report")
            .key_context(CONTEXT)
            .on_action(cx.listener(|this, _: &CloseSessions, _, cx| {
                if this.editor.is_some() {
                    this.close_editor(cx);
                } else {
                    cx.propagate();
                }
            }))
            .size_full()
            .overflow_y_scroll()
            .text_sm()
            .p_3()
            .gap_3()
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t("report.title")),
            )
            .child(
                h_flex()
                    .gap_1()
                    .flex_wrap()
                    .items_center()
                    .children(periods)
                    .child(
                        Button::new("report-previous")
                            .xsmall()
                            .ghost()
                            .icon(IconName::ChevronLeft)
                            .tooltip(t("report.previous"))
                            .on_click(cx.listener(|this, _, _, cx| this.step(-1, cx))),
                    )
                    .child(div().child(range))
                    .child(
                        Button::new("report-next")
                            .xsmall()
                            .ghost()
                            .icon(IconName::ChevronRight)
                            .tooltip(t("report.next"))
                            .on_click(cx.listener(|this, _, _, cx| this.step(1, cx))),
                    )
                    .child(div().flex_1())
                    .child(
                        div().debug_selector(|| "report-export".to_owned()).child(
                            Button::new("report-export")
                                .xsmall()
                                .outline()
                                .icon(IconName::Download)
                                .label(t("report.export"))
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.export(window, cx)),
                                ),
                        ),
                    ),
            )
            .child(
                h_flex()
                    .gap_2()
                    .items_end()
                    .child(
                        div()
                            .text_2xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(short_duration(seconds)),
                    )
                    .child(
                        div()
                            .text_caption()
                            .pb_1()
                            .text_color(muted)
                            .child(t("report.total")),
                    )
                    .when(sessions > 0, |row| {
                        row.child(div().flex_1()).child(
                            div().text_caption().pb_1().text_color(muted).child(tf_in(
                                language(),
                                "report.sessions",
                                &[("count", &sessions.to_string())],
                            )),
                        )
                    }),
            )
            .when(charted, |view| view.child(self.chart(bars, cx)))
            .when(self.failed, |view| {
                view.child(
                    div()
                        .text_color(cx.theme().danger)
                        .child(t("time.error.file")),
                )
            })
            .when(seconds == 0 && !self.failed, |view| {
                view.child(self.empty(cx))
            })
            .when(self.period == Period::Day, |view| {
                view.child(self.sessions_section(&tz, cx))
            })
            .when(seconds != 0, |view| {
                view.child(
                    h_flex()
                        .gap_3()
                        .flex_wrap()
                        .items_start()
                        .child(self.table("report.by_task", &by_task, seconds, cx))
                        .child(self.table("report.by_note", &by_note, seconds, cx))
                        .child(self.table("report.by_tag", &by_tag, seconds, cx)),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[core::prelude::v1::test]
    fn the_period_is_written_out_in_each_language() {
        let start = Date::constant(2026, 12, 14);
        let title = |lang, period, start| range_title(lang, period, start).to_string();
        assert_eq!(
            title(Lang::PtBr, Period::Week, start),
            "14 a 20 de dezembro de 2026"
        );
        assert_eq!(
            title(Lang::En, Period::Week, start),
            "December 14 to 20, 2026"
        );
        assert_eq!(
            title(Lang::PtBr, Period::Week, Date::constant(2026, 12, 28)),
            "28 de dezembro de 2026 a 3 de janeiro de 2027"
        );
        assert_eq!(title(Lang::PtBr, Period::Month, start), "dezembro de 2026");
    }
}
