//! Comandos da paleta e registro das vistas de funcionalidades.

use crate::ui::notice::warn;
use gpui_kit::assets::IconName;
use gpui_kit::*;
use scriba_features::tasks::parse_note;

use super::alarm_notice::{self, Act};
use super::edit::TaskKey;
use super::*;
use crate::commands::Command;
use crate::commands::shell::{self, Commands};
use crate::workspace::Workspace;
use crate::workspace::panels::{Placement, ViewSpec, register_view};
use scriba_features::time::alarms::Snooze;

/// Liga ou desliga o cronômetro na tarefa da linha do cursor.
fn toggle_at_cursor(workspace: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    let found = workspace.active_path().and_then(|path| {
        let editor = workspace.active_editor(cx)?;
        let editor = editor.read(cx);
        let text = editor.text();
        let cursor = editor.cursor().min(text.len());
        let line = text.as_bytes()[..cursor]
            .iter()
            .filter(|byte| **byte == b'\n')
            .count()
            + 1;
        let task = parse_note(std::path::Path::new(path.as_str()), text)
            .into_iter()
            .find(|task| task.line == line)?;
        Some((
            TaskKey {
                path,
                line,
                raw: task.raw,
            },
            task.fields.id,
        ))
    });
    let running = cx
        .global::<Services>()
        .tracker
        .read(cx)
        .running_task()
        .map(str::to_owned);
    match found {
        Some((key, id)) if running.is_none() || id != running => {
            start_tracking(workspace, &key, window, cx);
        }
        _ if running.is_some() => stop_tracking(window, cx),
        _ => warn(window, cx, "time.error.no_task"),
    }
}

pub(super) fn register_commands(cx: &mut App) {
    if !cx.has_global::<Commands>() {
        return;
    }
    let registry = &mut cx.global_mut::<Commands>().registry;
    registry.register(Command {
        id: "tasks.open",
        title_key: "tasks.cmd.open",
        default_keys: &["ctrl-shift-t"],
        run: |workspace, window, cx| workspace.open_view(TASKS_VIEW, window, cx),
    });
    registry.register(Command {
        id: "time.toggle",
        title_key: "time.cmd.toggle",
        default_keys: &["ctrl-shift-s"],
        run: toggle_at_cursor,
    });
    registry.register(Command {
        id: "calendar.open",
        title_key: "calendar.cmd.open",
        default_keys: &[],
        run: |workspace, window, cx| workspace.open_view(CALENDAR_VIEW, window, cx),
    });
    registry.register(Command {
        id: "graph.open",
        title_key: "graph.cmd.open",
        default_keys: &["ctrl-shift-g"],
        run: |workspace, window, cx| workspace.open_view(GRAPH_VIEW, window, cx),
    });
    registry.register(Command {
        id: "calendar.new",
        title_key: "calendar.cmd.new",
        default_keys: &[],
        run: |_, window, cx| {
            // O diálogo lê a janela, que agora está em atualização.
            window.defer(cx, |window, cx| {
                let day = scriba_core::dates::When::Date(host::today(cx));
                let event = scriba_features::time::events::Event::new(day);
                event_dialog::open_event_dialog(event_dialog::Target::New(event), window, cx);
            });
        },
    });
    registry.register(Command {
        id: "report.open",
        title_key: "report.cmd.open",
        default_keys: &[],
        run: |workspace, window, cx| workspace.open_view(REPORT_VIEW, window, cx),
    });
    registry.register(Command {
        id: "report.session_add",
        title_key: "report.cmd.session_add",
        default_keys: &[],
        run: |workspace, window, cx| {
            workspace.open_view(REPORT_VIEW, window, cx);
            window.defer(cx, report_sessions::add_in_current);
        },
    });
    registry.register(Command {
        id: "report.session_close",
        title_key: "report.cmd.session_close",
        default_keys: &[],
        run: |_, _, cx| report_sessions::close_in_current(cx),
    });
    registry.register(Command {
        id: "pomodoro.open",
        title_key: "pomodoro.cmd.open",
        default_keys: &[],
        run: |workspace, window, cx| workspace.open_view(TIMERS_VIEW, window, cx),
    });
    registry.register(Command {
        id: "pomodoro.toggle",
        title_key: "pomodoro.cmd.toggle",
        default_keys: &[],
        run: |_, _, cx| cx.defer(toggle_pomodoro),
    });
    registry.register(Command {
        id: "alarm.new",
        title_key: "alarm.cmd.new",
        default_keys: &[],
        run: |_, window, cx| timers_panel::new_alarm_dialog(String::new(), None, window, cx),
    });
    let notice: [(&str, shell::Handler); 4] = [
        ("alarm.snooze5", |_, _, cx| {
            alarm_notice::act_on_first(Act::Snooze(Snooze::Five), cx)
        }),
        ("alarm.snooze10", |_, _, cx| {
            alarm_notice::act_on_first(Act::Snooze(Snooze::Ten), cx)
        }),
        ("alarm.snooze15", |_, _, cx| {
            alarm_notice::act_on_first(Act::Snooze(Snooze::Fifteen), cx)
        }),
        ("alarm.dismiss", |_, _, cx| {
            alarm_notice::act_on_first(Act::Dismiss, cx)
        }),
    ];
    for (id, run) in notice {
        registry.register(Command {
            id,
            title_key: id,
            default_keys: &[],
            run,
        });
    }
    registry.register(Command {
        id: "alarm.close_notice",
        title_key: "alarm.cmd.close_notice",
        default_keys: &["escape"],
        run: |_, window, cx| alarm_notice::close_all(window, cx),
    });
    shell::rebind(cx);
}

pub(super) fn register_view_specs(cx: &mut App) {
    register_view(
        cx,
        ViewSpec {
            id: TASKS_VIEW,
            title_key: "tasks.title",
            icon: IconName::ListChecks,
            placement: Placement::Main,
            rail: false,
            build: |context, window, cx| {
                cx.new(|cx| task_panel::TaskPanel::new(context, window, cx))
                    .into()
            },
        },
    );
    register_view(
        cx,
        ViewSpec {
            id: CALENDAR_VIEW,
            title_key: "calendar.title",
            icon: IconName::CalendarDays,
            placement: Placement::Main,
            rail: false,
            build: |context, window, cx| {
                cx.new(|cx| calendar::CalendarView::new(context, window, cx))
                    .into()
            },
        },
    );
    register_view(
        cx,
        ViewSpec {
            id: GRAPH_VIEW,
            title_key: "graph.title",
            icon: IconName::Network,
            placement: Placement::Main,
            rail: false,
            build: |context, window, cx| {
                cx.new(|cx| graph::GraphView::new(context, window, cx))
                    .into()
            },
        },
    );
    register_view(
        cx,
        ViewSpec {
            id: REPORT_VIEW,
            title_key: "report.title",
            icon: IconName::ChartColumn,
            placement: Placement::Main,
            rail: false,
            build: |context, window, cx| {
                let view = cx.new(|cx| report_view::ReportView::new(context, window, cx));
                report_sessions::remember(&view, cx);
                view.into()
            },
        },
    );
    register_view(
        cx,
        ViewSpec {
            id: TIMERS_VIEW,
            title_key: "pomodoro.title",
            icon: IconName::Timer,
            placement: Placement::Right,
            rail: true,
            build: |context, window, cx| {
                cx.new(|cx| timers_panel::TimersPanel::new(context, window, cx))
                    .into()
            },
        },
    );
}
