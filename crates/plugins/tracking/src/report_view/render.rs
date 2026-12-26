//! A tela do relatório: cabeçalho, resumo, gráfico, dias e quebras.

use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use jiff::civil::Date;
use scriba_features::time::reports::{Period, period_start};

use super::{PERIODS, ReportView, has_data, last_day};
use crate::report_sessions::{CONTEXT, CloseSessions};
use scriba_shell::app::zoomed;
use scriba_shell::i18n::{Lang, language, t, t_in, tf, tf_in};
use scriba_shell::theme::metrics::{
    ICON_BUTTON, REPORT_HEADER_BOTTOM, REPORT_STAT_GAP, REPORT_TOTAL, SPACE_0P5, SPACE_1P5,
    SPACE_2, SPACE_5, SPACE_8, TEXT_LARGE, TEXT_SMALL, TEXT_TITLE,
};
use scriba_shell::ui::time::short_duration;
use scriba_shell::views::header::{header, outline_button, text_button, title_row};
use scriba_shell::views::host;
use scriba_shell::workspace::chrome::{icon_button, segmented};

/// O período por extenso: "14 a 20 de dezembro de 2026", "dezembro de 2026";
/// sem o ano (`year` falso), "30 de novembro a 6 de dezembro".
pub fn range_title(lang: Lang, period: Period, start: Date, year: bool) -> SharedString {
    let month = |date: Date| t_in(lang, &format!("calendar.month.{}", date.month()));
    let suffix = if year { "" } else { ".short" };
    let dated = |date: Date, suffix: &str| {
        tf_in(
            lang,
            &format!("report.date{suffix}"),
            &[
                ("day", &date.day().to_string()),
                ("month", &month(date)),
                ("year", &date.year().to_string()),
            ],
        )
    };
    let day = |date: Date| dated(date, suffix);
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
            &format!("report.range.month{suffix}"),
            &[
                ("from", &start.day().to_string()),
                ("to", &end.day().to_string()),
                ("month", &month(end)),
                ("year", &end.year().to_string()),
            ],
        ),
        // O ano só no fim, salvo quando a semana vira o ano.
        Period::Week => {
            let from = match start.year() == end.year() {
                true => dated(start, ".short"),
                false => day(start),
            };
            tf_in(lang, "report.range", &[("from", &from), ("to", &day(end))])
        }
    }
}

/// Um número do resumo: o rótulo em cinza e o valor embaixo.
fn stat(label: SharedString, value: String, size: f32, cx: &App) -> Div {
    div()
        .v_flex()
        .gap(px(SPACE_0P5))
        .child(
            div()
                .text_size(zoomed(cx, TEXT_SMALL))
                .text_color(cx.theme().muted_foreground)
                .child(label),
        )
        .child(
            div()
                .text_size(zoomed(cx, size))
                .line_height(relative(1.2))
                .font_semibold()
                .child(value),
        )
}

impl ReportView {
    /// Título, período, setas, "Esta semana" e a exportação.
    fn render_header(&self, cx: &mut Context<Self>) -> Div {
        let periods = PERIODS
            .iter()
            .map(|(period, key)| (format!("report-period-{period:?}"), t(key)))
            .collect();
        let chosen = PERIODS
            .iter()
            .position(|(period, _)| *period == self.period);
        let view = cx.entity().downgrade();
        let pick = move |index: usize, _: &mut Window, cx: &mut App| {
            view.update(cx, |view, cx| view.set_period(PERIODS[index].0, cx))
                .ok();
        };
        // Um período futuro não tem registro: a seta para ele fica apagada.
        let latest = self.start == period_start(host::today(cx), self.period);
        let arrow = |id: &'static str, icon, tooltip: &str, steps: i64, cx: &mut Context<Self>| {
            let off = latest && steps > 0;
            icon_button(id, icon, ICON_BUTTON, 15., false, cx)
                .when(off, |arrow| {
                    arrow.disabled(true).text_color(cx.theme().input)
                })
                .tooltip(t(tooltip))
                .on_click(cx.listener(move |this, _, _, cx| this.step(steps, cx)))
        };
        let key = self.period_key();
        header(REPORT_HEADER_BOTTOM, cx).child(
            title_row(t("report.title"), None, cx)
                .child(div().w(zoomed(cx, SPACE_2)))
                .child(segmented("report-period", periods, chosen, pick, cx))
                .child(
                    div()
                        .h_flex()
                        .gap(px(SPACE_0P5))
                        .child(arrow(
                            "report-previous",
                            IconName::ChevronLeft,
                            "report.previous",
                            -1,
                            cx,
                        ))
                        .child(
                            div()
                                .px(zoomed(cx, SPACE_1P5))
                                .text_size(zoomed(cx, TEXT_LARGE))
                                .child(range_title(language(), self.period, self.start, true)),
                        )
                        .child(arrow(
                            "report-next",
                            IconName::ChevronRight,
                            "report.next",
                            1,
                            cx,
                        )),
                )
                .child(
                    text_button("report-current", t(&format!("report.current.{key}")), cx)
                        .on_click(cx.listener(|this, _, _, cx| this.current(cx))),
                )
                .child(div().flex_1())
                .child(
                    div().debug_selector(|| "report-export".to_owned()).child(
                        outline_button("report-export", IconName::Download, t("report.export"), cx)
                            .on_click(cx.listener(|this, _, window, cx| this.export(window, cx))),
                    ),
                ),
        )
    }

    /// Total, média por dia com registro, período anterior e sessões.
    fn summary_row(
        &self,
        seconds: i64,
        previous: i64,
        sessions: usize,
        days: usize,
        cx: &App,
    ) -> Div {
        let key = self.period_key();
        let today = host::today(cx);
        let open = self.start <= today && today <= last_day(self.period, self.start);
        let total = t(&format!("report.stat.total.{key}"));
        let total = match open {
            true => tf("report.stat.so_far", &[("label", &total)]),
            false => total,
        };
        div()
            .h_flex()
            .items_end()
            .gap(zoomed(cx, REPORT_STAT_GAP))
            .py(px(4.))
            .child(stat(total, short_duration(seconds), REPORT_TOTAL, cx))
            .when(self.period != Period::Day, |row| {
                row.child(stat(
                    t("report.stat.average"),
                    short_duration(seconds / days.max(1) as i64),
                    TEXT_TITLE,
                    cx,
                ))
            })
            .child(stat(
                t(&format!("report.stat.previous.{key}")),
                short_duration(previous),
                TEXT_TITLE,
                cx,
            ))
            .child(stat(
                t("report.stat.sessions"),
                sessions.to_string(),
                TEXT_TITLE,
                cx,
            ))
    }
}

impl Render for ReportView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tz = host::now(cx).time_zone().clone();
        let (seconds, tables) = self.summary(cx);
        let bars = self.bars(&tz);
        let previous = bars.iter().rev().nth(1).map_or(0., |bar| bar.hours);
        let previous = (previous * 3600.).round() as i64;
        let sessions = self.selected_sessions(&tz).len();
        let recorded = self
            .days(&tz)
            .iter()
            .filter(|(_, seconds)| *seconds > 0)
            .count();
        // Com histórico o gráfico fica, mesmo num período vazio: só as
        // tabelas dão lugar ao bloco vazio (notas do canvas).
        let charted = has_data(&bars);
        let week = self.period == Period::Week;
        let body = div()
            .v_flex()
            .px(zoomed(cx, SPACE_8))
            .pb(zoomed(cx, SPACE_8))
            .gap(zoomed(cx, SPACE_5))
            .when(seconds != 0, |body| {
                body.child(self.summary_row(seconds, previous, sessions, recorded, cx))
            })
            .when(charted, |body| {
                body.child(
                    div()
                        .flex()
                        .items_stretch()
                        .gap(zoomed(cx, SPACE_5))
                        .child(self.chart(bars.clone(), cx))
                        .when(week, |row| row.child(self.days_card(&tz, cx))),
                )
            })
            .when(self.failed, |body| {
                body.child(
                    div()
                        .text_color(cx.theme().danger)
                        .child(t("time.error.file")),
                )
            })
            .when(seconds == 0 && !self.failed, |body| {
                body.child(self.empty(&bars, cx))
            })
            .when(seconds != 0, |body| {
                body.child(self.tables(seconds, tables, cx))
            })
            .when(self.period == Period::Day, |body| {
                body.child(self.sessions_section(&tz, cx))
            });
        div()
            .v_flex()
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
            .line_height(relative(scriba_shell::theme::metrics::CANVAS_LINE_HEIGHT))
            .child(self.render_header(cx))
            .child(body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[core::prelude::v1::test]
    fn the_period_is_written_out_in_each_language() {
        scriba_shell::i18n::add(crate::LOCALES);
        let start = Date::constant(2026, 12, 14);
        let title = |lang, period, start| range_title(lang, period, start, true).to_string();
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
        assert_eq!(
            title(Lang::PtBr, Period::Week, Date::constant(2026, 11, 30)),
            "30 de novembro a 6 de dezembro de 2026"
        );
        assert_eq!(title(Lang::PtBr, Period::Month, start), "dezembro de 2026");
        assert_eq!(
            range_title(
                Lang::PtBr,
                Period::Week,
                Date::constant(2026, 11, 30),
                false
            ),
            "30 de novembro a 6 de dezembro"
        );
    }
}
