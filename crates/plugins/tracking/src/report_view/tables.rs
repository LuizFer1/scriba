//! As quebras por tarefa, nota e tag, e o bloco do perÃ­odo sem registro.

use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::chart::{card, card_title};
use super::render::range_title;
use super::{Bar, Entry, ReportView, has_data};
use scriba_shell::app::zoomed;
use scriba_shell::commands::shell::Commands;
use scriba_shell::i18n::{language, t};
use scriba_shell::keycaps::keys;
use scriba_shell::theme::metrics::{
    EMPTY_ACTION_ROW, EMPTY_COLUMN_WIDTH, RADIUS_MD, RECENT_ROW, REPORT_EMPTY_TOP, SHARE_BAR,
    SPACE_1, SPACE_1P5, SPACE_2P5, SPACE_3, SPACE_5, SPACE_6, TEXT_BODY, TEXT_CAPTION, TEXT_LARGE,
    TEXT_SMALL, TEXT_TITLE,
};
use scriba_shell::ui::time::short_duration;
use scriba_shell::workspace::run_command;

/// As colunas das quebras: nome, barra, tempo e parte, como no canvas.
const COLUMNS: [f32; 4] = [0.46, 0.26, 0.17, 0.11];

impl ReportView {
    /// As trÃªs quebras lado a lado.
    pub(super) fn tables(&self, total: i64, tables: [Vec<Entry>; 3], cx: &App) -> Div {
        let [by_task, by_note, by_tag] = tables;
        div()
            .flex()
            .items_start()
            .gap(zoomed(cx, SPACE_5))
            .child(self.table("task", &by_task, total, cx))
            .child(self.table("note", &by_note, total, cx))
            .child(self.table("tag", &by_tag, total, cx))
    }

    /// Uma quebra: tÃ­tulo, cabeÃ§alho e uma linha por item, com a barra de
    /// proporÃ§Ã£o cinza, o tempo e a parte do total.
    fn table(&self, kind: &str, entries: &[Entry], total: i64, cx: &App) -> Div {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let cell = |column: usize| div().w(relative(COLUMNS[column])).flex_none();
        let heading = |column: usize, key: &str| {
            cell(column)
                .text_size(zoomed(cx, TEXT_CAPTION))
                .text_color(muted)
                .when(column > 1, |cell| cell.text_right())
                .child(t(key))
        };
        let rows = entries.iter().map(|entry| {
            let share = entry.seconds as f32 / total.max(1) as f32;
            div()
                .flex()
                .items_center()
                .py(zoomed(cx, 9.))
                .border_t_1()
                .border_color(theme.border)
                .child(
                    cell(0)
                        .truncate()
                        .text_size(zoomed(cx, TEXT_BODY))
                        .when(entry.missing, |name| name.text_color(muted))
                        .child(entry.name.clone()),
                )
                .child(
                    cell(1).px(zoomed(cx, SPACE_3)).child(
                        div()
                            .h(zoomed(cx, SHARE_BAR))
                            .rounded(px(3.))
                            .bg(theme.accent)
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(share.clamp(0., 1.)))
                                    .rounded(px(3.))
                                    .bg(muted.opacity(0.45)),
                            ),
                    ),
                )
                .child(
                    cell(2)
                        .text_right()
                        .text_size(zoomed(cx, TEXT_BODY))
                        .child(short_duration(entry.seconds)),
                )
                .child(
                    cell(3)
                        .text_right()
                        .text_size(zoomed(cx, TEXT_SMALL))
                        .text_color(muted)
                        .child(format!("{}%", (share * 100.).round())),
                )
        });
        card(cx)
            .flex_1()
            .min_w_0()
            .pt(zoomed(cx, 18.))
            .px(zoomed(cx, SPACE_6))
            .pb(zoomed(cx, SPACE_3))
            .gap(zoomed(cx, SPACE_2P5))
            .child(card_title(t(&format!("report.by_{kind}")), cx))
            .child(
                div()
                    .v_flex()
                    .child(
                        div()
                            .flex()
                            .pb(zoomed(cx, SPACE_3))
                            .child(heading(0, &format!("report.col.{kind}")))
                            .child(cell(1))
                            .child(heading(2, "report.col.time"))
                            .child(heading(3, "report.col.share")),
                    )
                    .children(rows),
            )
    }

    /// Sem registro no perÃ­odo: como o tempo entra no relatÃ³rio, os trÃªs
    /// caminhos e, havendo histÃ³rico, o Ãºltimo perÃ­odo com registro.
    pub(super) fn empty(&self, bars: &[Bar], cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = cx.theme();
        let (muted, secondary, hover) = (
            theme.muted_foreground,
            theme.secondary_foreground,
            theme.accent,
        );
        let key = self.period_key();
        let path = |id: &'static str, icon, label: &str, hint: &str, key: Option<&str>| {
            div()
                .id(id)
                .debug_selector(move || id.to_owned())
                .h_flex()
                .h(zoomed(cx, EMPTY_ACTION_ROW))
                .w_full()
                .px(zoomed(cx, SPACE_3))
                .gap(zoomed(cx, SPACE_3))
                .rounded(px(RADIUS_MD))
                .text_size(zoomed(cx, TEXT_LARGE))
                .cursor_pointer()
                .hover(move |style| style.bg(hover))
                .child(Icon::new(icon).size(zoomed(cx, 15.)).text_color(muted))
                .child(div().flex_1().child(t(label)))
                .child(
                    div()
                        .text_size(zoomed(cx, TEXT_SMALL))
                        .text_color(muted)
                        .child(t(hint)),
                )
                .children(key.map(|key| keys([key], cx)))
        };
        let last = bars
            .iter()
            .rev()
            .filter(|bar| !bar.selected && bar.hours > 0.)
            .map(|bar| (bar.start, (bar.hours * 3600.).round() as i64))
            .next();
        let commands = &cx.global::<Commands>().registry;
        let pomodoro = commands.get("pomodoro.toggle").is_some();
        div()
            .id("report-empty")
            .debug_selector(|| "report-empty".to_owned())
            .v_flex()
            .w(zoomed(cx, EMPTY_COLUMN_WIDTH))
            .mx_auto()
            // Com histÃ³rico o grÃ¡fico fica acima, e o bloco sobe.
            .when(!has_data(bars), |block| {
                block.pt(zoomed(cx, REPORT_EMPTY_TOP))
            })
            .gap(zoomed(cx, SPACE_1P5))
            .child(
                div()
                    .text_size(zoomed(cx, TEXT_TITLE))
                    .font_semibold()
                    .child(t(&format!("report.empty.{key}"))),
            )
            .child(
                div()
                    .mb(zoomed(cx, 18.))
                    .text_size(zoomed(cx, TEXT_LARGE))
                    .text_color(secondary)
                    .child(t("report.empty.text")),
            )
            .child(
                path(
                    "report-empty-tasks",
                    IconName::ListChecks,
                    "report.empty.list",
                    "report.empty.list.hint",
                    Some("S"),
                )
                .on_click(run_command("tasks.open", &self.workspace)),
            )
            .child(
                path(
                    "report-empty-toggle",
                    IconName::Clock,
                    "report.empty.cursor",
                    "report.empty.cursor.hint",
                    None,
                )
                .on_click(run_command("time.toggle", &self.workspace)),
            )
            // O pomodoro é do plugin Timers, que pode estar desligado.
            .when(pomodoro, |block| {
                block.child(
                    path(
                        "report-empty-pomodoro",
                        IconName::Timer,
                        "report.empty.pomodoro",
                        "report.empty.pomodoro.hint",
                        None,
                    )
                    .on_click(run_command("pomodoro.toggle", &self.workspace)),
                )
            })
            .when_some(last, |block, (start, seconds)| {
                block
                    .child(
                        div()
                            .pt(zoomed(cx, 22.))
                            .px(zoomed(cx, SPACE_3))
                            .pb(zoomed(cx, SPACE_1))
                            .text_size(zoomed(cx, TEXT_CAPTION))
                            .text_color(muted)
                            .child(t(&format!("report.empty.last.{key}"))),
                    )
                    .child(
                        div()
                            .id("report-empty-last")
                            .h_flex()
                            .h(zoomed(cx, RECENT_ROW))
                            .px(zoomed(cx, SPACE_3))
                            .gap(zoomed(cx, SPACE_2P5))
                            .rounded(px(RADIUS_MD))
                            .text_size(zoomed(cx, TEXT_BODY))
                            .cursor_pointer()
                            .hover(move |style| style.bg(hover))
                            .child(
                                Icon::new(IconName::ChartColumn)
                                    .size(zoomed(cx, 15.))
                                    .text_color(muted),
                            )
                            .child(div().flex_1().child(range_title(
                                language(),
                                self.period,
                                start,
                                false,
                            )))
                            .child(
                                div()
                                    .text_size(zoomed(cx, TEXT_SMALL))
                                    .text_color(muted)
                                    .child(short_duration(seconds)),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| this.jump(start, cx))),
                    )
            })
    }
}
