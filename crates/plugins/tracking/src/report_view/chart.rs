//! O cartão do gráfico (horas por período, com a barra sob o ponteiro e a
//! escolhida) e o cartão dos dias da semana.

use gpui_kit::component::{ActiveTheme as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use jiff::civil::Date;
use jiff::tz::TimeZone;

use super::render::range_title;
use super::{Bar, ReportView};
use scriba_shell::app::zoomed;
use scriba_shell::i18n::{language, t, t_in, tf};
use scriba_shell::theme::metrics::{
    CHART_AXIS, CHART_BAR, CHART_HEIGHT, CHART_TOOLTIP, DAY_BAR, DAY_LABEL, DAY_ROW, DAY_TIME,
    DAYS_CARD, RADIUS_MD, SPACE_1P5, SPACE_2, SPACE_2P5, SPACE_3, SPACE_4, SPACE_5, SPACE_6,
    TEXT_BODY, TEXT_CAPTION, TEXT_LARGE, TEXT_SMALL,
};
use scriba_shell::ui::time::short_duration;
use scriba_shell::views::host;

/// O passo do eixo, em horas, para que o topo (múltiplo do passo) tenha no
/// máximo quatro faixas acima de `max`.
pub(super) fn axis_step(max: f64) -> f64 {
    let steps = [1., 2., 5., 10., 20., 50., 100., 200., 500.];
    steps
        .into_iter()
        .find(|step| (max / step).ceil() <= 4.)
        .unwrap_or(1000.)
}

/// O cartão dos relatórios: fundo da barra lateral, borda e canto de 8 px.
pub(super) fn card(cx: &App) -> Div {
    let theme = cx.theme();
    div()
        .v_flex()
        .rounded(px(scriba_shell::theme::metrics::RADIUS_LG))
        .bg(theme.sidebar)
        .border_1()
        .border_color(theme.border)
}

/// O título de um cartão (15 px, negrito).
pub(super) fn card_title(text: SharedString, cx: &App) -> Div {
    div()
        .text_size(zoomed(cx, TEXT_LARGE))
        .font_semibold()
        .child(text)
}

/// As barras neutras; a sob o ponteiro, mais clara.
fn neutral(hovered: bool, cx: &App) -> Hsla {
    let alpha = if hovered { 0.65 } else { 0.45 };
    cx.theme().muted_foreground.opacity(alpha)
}

impl ReportView {
    /// O nome do período, para as chaves que mudam com ele.
    pub(super) fn period_key(&self) -> &'static str {
        match self.period {
            scriba_features::time::reports::Period::Day => "day",
            scriba_features::time::reports::Period::Week => "week",
            scriba_features::time::reports::Period::Month => "month",
        }
    }

    pub(super) fn chart(&self, bars: Vec<Bar>, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (muted, ring, secondary) = (
            theme.muted_foreground,
            theme.ring,
            theme.secondary_foreground,
        );
        let (input, border) = (theme.input, theme.border);
        let key = self.period_key();
        let max = bars.iter().map(|bar| bar.hours).fold(0., f64::max);
        let step = axis_step(max);
        let top = step * (max / step).ceil().max(1.);
        let height = CHART_HEIGHT;
        let lines = (0..=(top / step) as usize).map(|index| {
            let at = (index as f64 * step / top) as f32 * height;
            let color = if index == 0 { input } else { border };
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(zoomed(cx, at))
                .h(px(1.))
                .bg(color)
                .child(
                    div()
                        .absolute()
                        .left(zoomed(cx, -CHART_AXIS))
                        .w(zoomed(cx, CHART_AXIS - SPACE_2))
                        .top(zoomed(cx, -8.))
                        .text_right()
                        .text_size(zoomed(cx, TEXT_CAPTION))
                        .text_color(muted)
                        .child(format!("{}h", index as f64 * step)),
                )
        });
        let lines: Vec<_> = lines.collect();
        let columns = bars.iter().enumerate().map(|(index, bar)| {
            let hovered = self.hovered == Some(index);
            let length = (bar.hours / top) as f32 * height;
            let color = if bar.selected {
                ring
            } else {
                neutral(hovered, cx)
            };
            let seconds = (bar.hours * 3600.).round() as i64;
            div()
                .id(("report-bar", index))
                .relative()
                .flex_1()
                .v_flex()
                .items_center()
                .justify_end()
                .h_full()
                .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                    let hovered = over.then_some(index);
                    if this.hovered != hovered && (*over || this.hovered == Some(index)) {
                        this.hovered = hovered;
                        cx.notify();
                    }
                }))
                .when(bar.selected, |column| {
                    column.child(
                        div()
                            .mb(zoomed(cx, SPACE_1P5))
                            .text_size(zoomed(cx, TEXT_SMALL))
                            .font_semibold()
                            .child(short_duration(seconds)),
                    )
                })
                .when(hovered && !bar.selected, |column| {
                    // Adiado: pinta por cima das colunas vizinhas.
                    column.child(deferred(self.tooltip(bar, seconds, length, cx)))
                })
                .child(
                    div()
                        .w(zoomed(cx, CHART_BAR))
                        .h(zoomed(cx, length))
                        .rounded_t(px(4.))
                        .bg(color),
                )
        });
        let columns: Vec<_> = columns.collect();
        let labels = bars.iter().map(|bar| {
            div()
                .flex_1()
                .text_center()
                .text_size(zoomed(cx, TEXT_CAPTION))
                .map(|label| match bar.selected {
                    true => label.font_semibold(),
                    false => label.text_color(muted),
                })
                .child(bar.label.clone())
        });
        card(cx)
            .debug_selector(|| "report-chart".to_owned())
            .flex_1()
            .min_w_0()
            .pt(zoomed(cx, SPACE_5))
            .px(zoomed(cx, SPACE_6))
            .pb(zoomed(cx, SPACE_4))
            .gap(zoomed(cx, 14.))
            .child(
                div()
                    .h_flex()
                    .gap(zoomed(cx, SPACE_2P5))
                    .child(card_title(t(&format!("report.chart.title.{key}")), cx))
                    .child(
                        div()
                            .text_size(zoomed(cx, TEXT_SMALL))
                            .text_color(muted)
                            .child(t(&format!("report.chart.subtitle.{key}"))),
                    )
                    .child(div().flex_1())
                    .child(
                        div()
                            .h_flex()
                            .gap(zoomed(cx, SPACE_1P5))
                            .text_size(zoomed(cx, TEXT_SMALL))
                            .text_color(secondary)
                            .child(div().size(zoomed(cx, 10.)).rounded(px(2.)).bg(ring))
                            .child(t(&format!("report.chart.legend.{key}"))),
                    ),
            )
            .child(
                div()
                    .relative()
                    .h(zoomed(cx, height))
                    .mt(zoomed(cx, SPACE_2))
                    .ml(zoomed(cx, CHART_AXIS))
                    .flex()
                    .gap(px(2.))
                    .children(lines)
                    .children(columns),
            )
            .child(
                div()
                    .flex()
                    .gap(px(2.))
                    .ml(zoomed(cx, CHART_AXIS))
                    .children(labels),
            )
    }

    /// O período e o total da barra sob o ponteiro, logo acima dela.
    fn tooltip(&self, bar: &Bar, seconds: i64, length: f32, cx: &App) -> Div {
        let theme = cx.theme();
        div()
            .absolute()
            // Dentro do gráfico, mesmo sobre a barra mais alta.
            .bottom(zoomed(
                cx,
                (length + SPACE_2P5).min(CHART_HEIGHT - CHART_TOOLTIP),
            ))
            .px(zoomed(cx, SPACE_2P5))
            .py(zoomed(cx, SPACE_2))
            .rounded(px(RADIUS_MD))
            .bg(theme.accent)
            .border_1()
            .border_color(theme.input)
            .whitespace_nowrap()
            .child(
                div()
                    .text_size(zoomed(cx, TEXT_CAPTION))
                    .text_color(theme.secondary_foreground)
                    .child(range_title(language(), self.period, bar.start, false)),
            )
            .child(
                div()
                    .text_size(zoomed(cx, TEXT_BODY))
                    .font_semibold()
                    .child(short_duration(seconds)),
            )
    }

    /// Um dia por linha, com barra e tempo; hoje em destaque.
    pub(super) fn days_card(&self, tz: &TimeZone, cx: &App) -> Div {
        let theme = cx.theme();
        let today = host::today(cx);
        let days = self.days(tz);
        let max = days.iter().map(|(_, seconds)| *seconds).max().unwrap_or(0);
        let lang = language();
        let rows = days.into_iter().map(|(day, seconds): (Date, i64)| {
            let current = day == today;
            let label = tf(
                "report.day_label",
                &[
                    (
                        "weekday",
                        &t_in(
                            lang,
                            &format!("calendar.weekday.{}", day.weekday().to_monday_one_offset()),
                        ),
                    ),
                    ("day", &day.day().to_string()),
                ],
            );
            let share = seconds as f32 / max.max(1) as f32;
            div()
                .h_flex()
                .h(zoomed(cx, DAY_ROW))
                .gap(zoomed(cx, SPACE_3))
                .text_size(zoomed(cx, TEXT_BODY))
                .child(
                    div()
                        .w(zoomed(cx, DAY_LABEL))
                        .flex_none()
                        .map(|label| match current {
                            true => label.font_semibold(),
                            false => label.text_color(theme.secondary_foreground),
                        })
                        .child(label),
                )
                .child(
                    div()
                        .flex_1()
                        .h(zoomed(cx, DAY_BAR))
                        .rounded(px(3.))
                        .bg(theme.accent)
                        .when(seconds > 0, |track| {
                            track.child(div().h_full().w(relative(share)).rounded(px(3.)).bg(
                                if current {
                                    theme.ring
                                } else {
                                    neutral(false, cx)
                                },
                            ))
                        }),
                )
                .child(
                    div().w(zoomed(cx, DAY_TIME)).flex_none().text_right().map(
                        |time| match seconds {
                            0 => time.text_color(theme.muted_foreground).child("—"),
                            _ => time.child(short_duration(seconds)),
                        },
                    ),
                )
        });
        card(cx)
            .w(zoomed(cx, DAYS_CARD))
            .flex_none()
            .py(zoomed(cx, SPACE_5))
            .px(zoomed(cx, SPACE_6))
            .gap(zoomed(cx, SPACE_1P5))
            .child(card_title(t("report.days"), cx).mb(zoomed(cx, SPACE_2)))
            .children(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[core::prelude::v1::test]
    fn the_axis_has_at_most_four_readable_steps() {
        assert_eq!(axis_step(31.), 10.);
        assert_eq!(axis_step(4.25), 2.);
        assert_eq!(axis_step(0.5), 1.);
        assert_eq!(axis_step(40.), 10.);
    }
}
