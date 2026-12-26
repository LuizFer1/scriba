//! O cronômetro por tarefa na barra de status, ou o aviso de sessão inacabada.

use gpui_kit::assets::IconName;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;

use crate::tracking::{self, stop_tracking, task_title};
use crate::unfinished::ask_unfinished;
use scriba_plugin_tasks::task_panel::TASKS_VIEW;
use scriba_shell::app::zoomed;
use scriba_shell::i18n::t;
use scriba_shell::plugins::Registrar;
use scriba_shell::theme::metrics::TEXT_CAPTION;
use scriba_shell::ui::time::clock;
use scriba_shell::views::host::{self, StatusItem};
use scriba_shell::views::indicators::{chip, indicator, indicator_button, time_text};

pub(super) fn register(cx: &mut Registrar) {
    host::register_status_item(
        cx,
        StatusItem {
            id: "tracking",
            order: 10,
            render,
        },
    );
}

fn render(_: &mut Window, cx: &mut App) -> Option<AnyElement> {
    let tracker = tracking::shared(cx);
    let tracker = tracker.read(cx);
    if tracker.unfinished().is_some() {
        let warning = cx.theme().warning;
        return Some(
            chip(
                "status-unfinished",
                IconName::TriangleAlert,
                t("time.unfinished.title"),
                cx,
            )
            .border_1()
            .border_color(warning)
            .text_color(warning)
            .text_size(zoomed(cx, TEXT_CAPTION))
            .on_click(|_, _, cx| cx.defer(ask_unfinished))
            .into_any_element(),
        );
    }
    let task = tracker.running_task()?.to_owned();
    let elapsed = clock(tracker.elapsed(&host::now(cx)));
    let title = task_title(cx, &task).unwrap_or(task);
    Some(
        indicator("status-tracking", IconName::Timer, true, TASKS_VIEW, cx)
            .child(time_text(elapsed, cx))
            .child(div().max_w(px(260.)).truncate().child(title))
            .child(
                indicator_button("status-stop", IconName::Square, "time.stop", cx)
                    .on_click(|_, window, cx| stop_tracking(window, cx)),
            )
            .into_any_element(),
    )
}
