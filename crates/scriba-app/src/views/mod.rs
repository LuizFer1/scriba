//! Vistas de funcionalidades (tarefas, tempo, relatórios, pomodoro, alarmes e
//! bandeja), registradas no shell por [`register`].
//!
//! Os serviços valem para o aplicativo inteiro e se ligam à janela principal
//! quando ela é criada, sem o shell precisar chamá-los.

pub mod alarms;
pub mod calendar;
pub mod calendar_model;
pub mod edit;
pub mod event_dialog;
pub mod graph;
pub mod graph_model;
pub mod graph_raster;
pub mod host;
pub mod report_view;
mod system;
pub mod task_panel;
pub mod timers;
pub mod timers_panel;
pub mod tracking;
pub mod vault_scan;

use std::path::PathBuf;
use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, WindowExt as _, h_flex};
use gpui_kit::*;
use scriba_core::tasks::parse_note;
use scriba_core::time::Stamp;
use scriba_core::time::alarms::Snooze;
use scriba_core::time::pomodoro::Status;
use scriba_core::time::timers::CountdownStatus;

use crate::app::{self, AppState};
use crate::commands::Command;
use crate::commands::shell::{self, Commands};
use crate::i18n::{t, tf};
use crate::workspace::Workspace;
use crate::workspace::index::VaultIndex;
use crate::workspace::panels::{Placement, VaultModel, ViewSpec, register_view};

use alarms::Alarms;
use edit::TaskKey;
use host::{StatusItem, TrayCommand, TrayItem, TrayModel};
use scriba_core::vault::VaultPath;
use timers::{Alert, Timers, phase_name};
use tracking::{Resume, Tracker};
use vault_scan::VaultScan;

pub const TASKS_VIEW: &str = "tasks";
pub const REPORT_VIEW: &str = "report";
pub const TIMERS_VIEW: &str = "pomodoro";
pub const CALENDAR_VIEW: &str = "calendar";
pub const GRAPH_VIEW: &str = "graph";

const TICK: Duration = Duration::from_secs(1);
/// De quantos em quantos segundos a sessão em andamento dá sinal de vida.
const HEARTBEAT: u32 = 30;

/// Os serviços das vistas.
#[derive(Clone)]
pub struct Services {
    pub scan: Entity<VaultScan>,
    pub tracker: Entity<Tracker>,
    pub timers: Entity<Timers>,
    pub alarms: Entity<Alarms>,
}

impl Global for Services {}

#[derive(Default)]
struct Runtime {
    root: Option<PathBuf>,
    ticker: Option<Task<()>>,
    tray: bool,
    autostart: bool,
    links: Vec<Subscription>,
    /// A última nota em foco: abrir uma vista tira o foco dela.
    last_note: Option<VaultPath>,
}

impl Global for Runtime {}

/// `h:mm:ss`.
pub fn clock(seconds: i64) -> String {
    let seconds = seconds.max(0);
    format!(
        "{}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}

/// `mm:ss`, com os minutos passando de 59.
pub fn countdown_clock(seconds: i64) -> String {
    let seconds = seconds.max(0);
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

/// `2h 05m`, para totais.
pub fn short_duration(seconds: i64) -> String {
    let minutes = seconds.max(0) / 60;
    if minutes >= 60 {
        format!("{}h {:02}m", minutes / 60, minutes % 60)
    } else {
        format!("{minutes}m")
    }
}

/// Um aviso discreto dentro da janela.
pub fn notice(window: &mut Window, cx: &mut App, key: &str) {
    window.push_notification(Notification::new().message(t(key)), cx);
}

/// A descrição de uma tarefa pelo `id`.
pub fn task_title(cx: &App, id: &str) -> Option<String> {
    cx.global::<Services>()
        .scan
        .read(cx)
        .tasks()
        .find(|task| task.fields.id.as_deref() == Some(id))
        .map(|task| task.description.clone())
}

/// Começa a contar na tarefa, dando a ela um `id` se ainda não tem.
pub fn start_tracking(
    workspace: &mut Workspace,
    key: &TaskKey,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    let tracker = cx.global::<Services>().tracker.clone();
    // Antes de mexer na nota: não dar `id` se não for contar.
    if tracker.read(cx).unfinished().is_some() {
        notice(window, cx, "time.error.unfinished");
        return;
    }
    match edit::ensure_id(workspace, key, window, cx) {
        Ok((id, key)) => {
            let now = host::now(cx);
            let note = Some(key.path.as_str().to_owned());
            if let Err(error) = tracker.update(cx, |tracker, cx| tracker.start(id, note, &now, cx))
            {
                notice(window, cx, error.key());
            }
        }
        Err(error) => notice(window, cx, error.key()),
    }
}

pub fn stop_tracking(window: &mut Window, cx: &mut App) {
    let tracker = cx.global::<Services>().tracker.clone();
    let now = host::now(cx);
    if let Err(error) = tracker.update(cx, |tracker, cx| tracker.stop(&now, cx)) {
        notice(window, cx, error.key());
    }
}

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
        _ => notice(window, cx, "time.error.no_task"),
    }
}

/// Mostra os avisos do sistema e toca o som.
pub fn announce(alerts: Vec<Alert>, cx: &mut App) {
    if alerts.is_empty() {
        return;
    }
    for alert in alerts {
        cx.show_system_notification(SystemNotification {
            tag: alert.tag.into(),
            title: alert.title.into(),
            body: alert.body.into(),
            actions: Vec::new(),
        });
    }
    if cx.global::<Services>().timers.read(cx).sound() {
        host::effects(cx).play_sound();
    }
}

fn show_view(cx: &mut App, id: &'static str) {
    host::show_main_window(cx);
    host::with_workspace(cx, |workspace, window, cx| {
        workspace.open_view(id, window, cx);
    });
}

fn show_alarms(cx: &mut App) {
    host::with_workspace(cx, |workspace, window, cx| {
        workspace.open_view(TIMERS_VIEW, window, cx);
    });
}

/// Bandeja e comandos: cronômetro da tarefa se há uma, senão o avulso.
fn toggle_timer(cx: &mut App) {
    let services = cx.global::<Services>().clone();
    if services.tracker.read(cx).running().is_some() {
        host::with_workspace(cx, |_, window, cx| stop_tracking(window, cx));
    } else {
        services
            .timers
            .update(cx, |timers, cx| timers.toggle_stopwatch(cx));
    }
}

fn toggle_pomodoro(cx: &mut App) {
    let timers = cx.global::<Services>().timers.clone();
    let alert = timers.update(cx, |timers, cx| {
        if timers.pomodoro().status() == Status::Running {
            timers.pause(cx)
        } else {
            timers.start(cx)
        }
    });
    announce(alert.into_iter().collect(), cx);
}

/// O que a bandeja mostra agora.
pub fn tray_model(cx: &App) -> TrayModel {
    let services = cx.global::<Services>();
    let tracker = services.tracker.read(cx);
    let timers = services.timers.read(cx);
    let pomodoro = timers.pomodoro();
    let now = host::now(cx);
    // Em minutos: o menu não pode ser remontado a cada segundo.
    let minutes = (pomodoro.remaining_seconds(&now) + 59) / 60;
    let phase = phase_name(pomodoro.phase());
    let state: SharedString = match pomodoro.status() {
        Status::Idle => t("pomodoro.tray.idle"),
        Status::Running => tf(
            "pomodoro.tray.running",
            &[("phase", &phase), ("minutes", &minutes.to_string())],
        ),
        Status::Paused => tf("pomodoro.tray.paused", &[("phase", &phase)]),
    };
    let timer = if let Some(task) = tracker.running_task() {
        let title = task_title(cx, task).unwrap_or_else(|| task.to_owned());
        tf("time.tray.stop_task", &[("task", &title)])
    } else if timers.stopwatch().is_running() {
        t("time.tray.pause_stopwatch")
    } else {
        t("time.tray.start_stopwatch")
    };
    let item = |command, label: SharedString, enabled| TrayItem {
        command,
        label: label.into(),
        enabled,
    };
    let tooltip = if pomodoro.status() == Status::Idle {
        "Scriba".to_owned()
    } else {
        format!("Scriba — {state}")
    };
    TrayModel {
        tooltip,
        items: vec![
            item(TrayCommand::Open, t("time.tray.open"), true),
            item(TrayCommand::ToggleTimer, timer, true),
            item(TrayCommand::Status, state, false),
            item(
                TrayCommand::TogglePomodoro,
                t(match pomodoro.status() {
                    Status::Idle => "pomodoro.start",
                    Status::Running => "pomodoro.pause",
                    Status::Paused => "pomodoro.resume",
                }),
                true,
            ),
            item(TrayCommand::Quit, t("time.tray.quit"), true),
        ],
    }
}

fn refresh_tray(cx: &mut App) {
    let model = tray_model(cx);
    let available = host::effects(cx).tray(&model, cx);
    cx.global_mut::<Runtime>().tray = available;
}

fn anything_running(cx: &App) -> bool {
    let services = cx.global::<Services>();
    services.timers.read(cx).anything_running() || services.tracker.read(cx).running().is_some()
}

/// Avança tudo o que depende da hora.
fn tick(cx: &mut App, heartbeat: bool) {
    let services = cx.global::<Services>().clone();
    let now = host::now(cx);
    let alerts = services
        .timers
        .update(cx, |timers, cx| timers.tick(&now, cx));
    announce(alerts, cx);
    services.tracker.update(cx, |tracker, cx| {
        if heartbeat {
            tracker.heartbeat(&now);
        }
        cx.notify();
    });
    if heartbeat {
        services.timers.read(cx).save(cx);
    }
}

/// Mantém um relógio de um segundo só enquanto algo corre.
fn ensure_ticking(cx: &mut App) {
    if cx.global::<Runtime>().ticker.is_some() || !anything_running(cx) {
        return;
    }
    let ticker = cx.spawn(async move |cx| {
        let mut seconds = 0u32;
        loop {
            cx.background_executor().timer(TICK).await;
            seconds = (seconds + 1) % HEARTBEAT;
            let go = cx.update(|cx| {
                tick(cx, seconds == 0);
                let go = anything_running(cx);
                if !go {
                    cx.global_mut::<Runtime>().ticker = None;
                }
                go
            });
            if !go {
                break;
            }
        }
    });
    cx.global_mut::<Runtime>().ticker = Some(ticker);
}

fn timing_changed(cx: &mut App) {
    ensure_ticking(cx);
    refresh_tray(cx);
}

fn last_note(cx: &App) -> Option<VaultPath> {
    cx.try_global::<Runtime>()?.last_note.clone()
}

fn switch_vault(vault: &Entity<VaultModel>, cx: &mut App) {
    let fs = vault.read(cx).fs.clone();
    let root = fs.as_ref().map(|fs| fs.root().to_owned());
    let active = vault.read(cx).active.clone();
    let runtime = cx.global_mut::<Runtime>();
    if runtime.root == root {
        if active.is_some() {
            runtime.last_note = active;
        }
        return;
    }
    runtime.root = root.clone();
    runtime.last_note = active;
    let services = cx.global::<Services>().clone();
    let now = host::now(cx);
    services.scan.update(cx, |scan, cx| scan.reset(fs, cx));
    services
        .alarms
        .update(cx, |alarms, cx| alarms.set_root(root.as_deref(), cx));
    services
        .timers
        .update(cx, |timers, cx| timers.set_root(root.clone(), cx));
    services
        .tracker
        .update(cx, |tracker, cx| tracker.set_root(root, &now, cx));
    if services.tracker.read(cx).unfinished().is_some() {
        cx.defer(ask_unfinished);
    }
}

fn sync_scan(index: &Entity<VaultIndex>, cx: &mut App) {
    let index = index.read(cx);
    // Uma lista parcial faria alarmes parecerem apagados.
    if !index.is_ready() || cx.global::<Runtime>().root.is_none() {
        return;
    }
    let notes = index
        .data()
        .files()
        .filter(|path| path.is_note())
        .cloned()
        .collect();
    let scan = cx.global::<Services>().scan.clone();
    scan.update(cx, |scan, cx| scan.sync(notes, cx));
}

/// Pergunta o que fazer com a sessão que ficou aberta (D16): nunca se encerra
/// no horário de agora sem perguntar.
pub fn ask_unfinished(cx: &mut App) {
    let tracker = cx.global::<Services>().tracker.clone();
    let Some(running) = tracker.read(cx).unfinished() else {
        return;
    };
    // Hora local do registro, sem o fuso: é para uma pessoa ler.
    let shown = |stamp: Stamp| stamp.datetime().strftime("%Y-%m-%d %H:%M").to_string();
    let since = shown(running.start);
    let alive = shown(running.last_alive);
    let body = tf(
        "time.unfinished.body",
        &[("start", &since), ("alive", &alive)],
    );
    host::with_workspace(cx, |_, window, cx| {
        let body = body.clone();
        window.open_dialog(cx, move |dialog, _, _| {
            let button = |id: &'static str, key: &str, choice: Resume| {
                Button::new(id)
                    .label(t(key))
                    .on_click(move |_, window, cx| {
                        resolve_unfinished(choice, window, cx);
                        window.close_dialog(cx);
                    })
            };
            let body = body.clone();
            dialog
                .title(t("time.unfinished.title"))
                .content(move |content, _, _| content.child(div().child(body.clone())))
                .footer(
                    h_flex()
                        .gap_2()
                        .justify_end()
                        .child(button(
                            "discard",
                            "time.unfinished.discard",
                            Resume::Discard,
                        ))
                        .child(button("close", "time.unfinished.close", Resume::Close))
                        .child(
                            button("continue", "time.unfinished.continue", Resume::Continue)
                                .primary(),
                        ),
                )
        });
    });
}

pub fn resolve_unfinished(choice: Resume, window: &mut Window, cx: &mut App) {
    let tracker = cx.global::<Services>().tracker.clone();
    let now = host::now(cx);
    if let Err(error) = tracker.update(cx, |tracker, cx| tracker.resolve(choice, &now, cx)) {
        notice(window, cx, error.key());
    }
}

/// Fechar a janela: esconde para a bandeja se pedido e possível, senão fecha.
fn should_close(workspace: &WeakEntity<Workspace>, window: &mut Window, cx: &mut App) -> bool {
    let keep = app::settings(cx).run_in_background && cx.global::<Runtime>().tray;
    workspace
        .update(cx, |workspace, cx| {
            if keep {
                if app::settings(cx).autosave {
                    for id in workspace.tab_ids() {
                        workspace.save_tab(id, window, cx);
                    }
                }
                if host::effects(cx).hide_window(window) {
                    return false;
                }
            }
            workspace.request_window_close(window, cx)
        })
        .unwrap_or(true)
}

fn connect(workspace: WeakEntity<Workspace>, window: AnyWindowHandle, cx: &mut App) {
    host::set_main_window(cx, workspace.clone(), window);
    let Some(workspace) = workspace.upgrade() else {
        return;
    };
    let services = cx.global::<Services>().clone();
    services.timers.update(cx, |timers, cx| timers.load(cx));
    let (vault, index) = {
        let workspace = workspace.read(cx);
        (workspace.vault().clone(), workspace.index().clone())
    };
    switch_vault(&vault, cx);
    sync_scan(&index, cx);
    let links = vec![
        cx.observe(&vault, |vault, cx| switch_vault(&vault, cx)),
        cx.observe(&index, |index, cx| sync_scan(&index, cx)),
    ];
    cx.global_mut::<Runtime>().links = links;
    // O que venceu com o app fechado (contagens) aparece já.
    tick(cx, false);
    timing_changed(cx);
}

fn settings_changed(cx: &mut App) {
    let wanted = app::settings(cx).start_with_system;
    if cx.global::<Runtime>().autostart != wanted {
        cx.global_mut::<Runtime>().autostart = wanted;
        if let Err(error) = host::effects(cx).set_autostart(wanted) {
            eprintln!("scriba: iniciar com o sistema: {error}");
        }
    }
    refresh_tray(cx);
}

fn register_commands(cx: &mut App) {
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
                let day = scriba_core::time::events::When::Date(host::today(cx));
                let event = scriba_core::time::events::Event::new(day);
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
    shell::rebind(cx);
}

/// Um indicador da barra de status: ícone, texto e um botão.
fn indicator(
    id: &'static str,
    icon: IconName,
    text: String,
    view: &'static str,
    cx: &mut App,
) -> Stateful<Div> {
    h_flex()
        .id(id)
        .gap_1p5()
        .items_center()
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .cursor_pointer()
        .on_click(move |_, _, cx| cx.defer(move |cx| show_view(cx, view)))
        .child(Icon::new(icon).xsmall())
        .child(div().max_w(px(260.)).truncate().child(text))
}

fn tracking_indicator(_: &mut Window, cx: &mut App) -> Option<AnyElement> {
    let tracker = cx.global::<Services>().tracker.read(cx);
    if tracker.unfinished().is_some() {
        return Some(
            Button::new("status-unfinished")
                .xsmall()
                .outline()
                .label(t("time.unfinished.title"))
                .on_click(|_, _, cx| cx.defer(ask_unfinished))
                .into_any_element(),
        );
    }
    let task = tracker.running_task()?.to_owned();
    let elapsed = clock(tracker.elapsed(&host::now(cx)));
    let title = task_title(cx, &task).unwrap_or(task);
    Some(
        h_flex()
            .gap_1()
            .items_center()
            .child(indicator(
                "status-tracking",
                IconName::Timer,
                format!("{elapsed}  {title}"),
                TASKS_VIEW,
                cx,
            ))
            .child(
                Button::new("status-stop")
                    .xsmall()
                    .ghost()
                    .icon(IconName::Square)
                    .tooltip(t("time.stop"))
                    .on_click(|_, window, cx| stop_tracking(window, cx)),
            )
            .into_any_element(),
    )
}

fn pomodoro_indicator(_: &mut Window, cx: &mut App) -> Option<AnyElement> {
    let now = host::now(cx);
    let timers = cx.global::<Services>().timers.read(cx);
    let pomodoro = timers.pomodoro();
    let status = pomodoro.status();
    if status == Status::Idle {
        return None;
    }
    let text = format!(
        "{}  {}",
        phase_name(pomodoro.phase()),
        countdown_clock(pomodoro.remaining_seconds(&now))
    );
    let running = status == Status::Running;
    Some(
        h_flex()
            .gap_1()
            .items_center()
            .child(indicator(
                "status-pomodoro",
                IconName::Clock,
                text,
                TIMERS_VIEW,
                cx,
            ))
            .child(
                Button::new("status-pomodoro-toggle")
                    .xsmall()
                    .ghost()
                    .icon(if running {
                        IconName::Pause
                    } else {
                        IconName::Play
                    })
                    .tooltip(t(if running {
                        "pomodoro.pause"
                    } else {
                        "pomodoro.resume"
                    }))
                    .on_click(|_, _, cx| cx.defer(toggle_pomodoro)),
            )
            .into_any_element(),
    )
}

fn countdown_indicator(_: &mut Window, cx: &mut App) -> Option<AnyElement> {
    let now = host::now(cx).timestamp();
    let remaining = cx
        .global::<Services>()
        .timers
        .read(cx)
        .countdowns()
        .iter()
        .filter(|countdown| countdown.status() == CountdownStatus::Running)
        .map(|countdown| countdown.remaining_seconds(now))
        .min()?;
    Some(
        indicator(
            "status-countdown",
            IconName::Hourglass,
            countdown_clock(remaining),
            TIMERS_VIEW,
            cx,
        )
        .into_any_element(),
    )
}

fn alarm_indicator(_: &mut Window, cx: &mut App) -> Option<AnyElement> {
    let now = host::now(cx);
    let count = cx.global::<Services>().alarms.read(cx).pending(&now).len();
    if count == 0 {
        return None;
    }
    Some(
        indicator(
            "status-alarms",
            IconName::Bell,
            count.to_string(),
            TIMERS_VIEW,
            cx,
        )
        .into_any_element(),
    )
}

fn handle_response(response: SystemNotificationResponse, cx: &mut App) {
    let alarms = cx.global::<Services>().alarms.clone();
    let Some(key) = alarms.read(cx).key_of(&response.tag) else {
        show_view(cx, TIMERS_VIEW);
        return;
    };
    let snooze = match response.action_id.as_deref() {
        Some("snooze5") => Some(Snooze::Five),
        Some("snooze10") => Some(Snooze::Ten),
        Some("snooze15") => Some(Snooze::Fifteen),
        Some("dismiss") => None,
        _ => {
            show_view(cx, TIMERS_VIEW);
            return;
        }
    };
    alarms.update(cx, |alarms, cx| match snooze {
        Some(snooze) => alarms.snooze(&key, snooze, cx),
        None => alarms.dismiss(&key, cx),
    });
}

fn register_view_specs(cx: &mut App) {
    register_view(
        cx,
        ViewSpec {
            id: TASKS_VIEW,
            title_key: "tasks.title",
            icon: IconName::ListChecks,
            placement: Placement::Main,
            build: |context, window, cx| {
                cx.new(|cx| task_panel::TaskPanel::new(context, window, cx))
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
            build: |context, window, cx| {
                cx.new(|cx| graph::GraphView::new(context, window, cx))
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
            build: |context, window, cx| {
                cx.new(|cx| calendar::CalendarView::new(context, window, cx))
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
            build: |context, window, cx| {
                cx.new(|cx| report_view::ReportView::new(context, window, cx))
                    .into()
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
            build: |context, window, cx| {
                cx.new(|cx| timers_panel::TimersPanel::new(context, window, cx))
                    .into()
            },
        },
    );
}

/// Registra as vistas de funcionalidades. Chamado na inicialização, depois das
/// vistas do próprio shell.
pub fn register(cx: &mut App) {
    host::init(cx);
    cx.set_global(Runtime::default());
    let services = Services {
        scan: cx.new(|_| VaultScan::default()),
        tracker: cx.new(|_| Tracker::default()),
        timers: cx.new(|_| Timers::default()),
        alarms: cx.new(|_| Alarms::default()),
    };
    cx.set_global(services.clone());
    register_view_specs(cx);
    task_panel::bind_keys(cx);
    calendar::bind_keys(cx);
    graph::bind_keys(cx);
    for (id, render) in [
        (
            "tracking",
            tracking_indicator as fn(&mut Window, &mut App) -> Option<AnyElement>,
        ),
        ("pomodoro", pomodoro_indicator),
        ("countdown", countdown_indicator),
        ("alarms", alarm_indicator),
    ] {
        host::register_status_item(cx, StatusItem { id, render });
    }

    cx.observe(&services.scan, |_, cx| {
        let alarms = cx.global::<Services>().alarms.clone();
        alarms.update(cx, |alarms, cx| alarms.refresh(cx));
        refresh_tray(cx);
    })
    .detach();
    cx.observe(&services.tracker, |_, cx| timing_changed(cx))
        .detach();
    cx.observe(&services.timers, |_, cx| timing_changed(cx))
        .detach();
    cx.observe_global::<AppState>(settings_changed).detach();
    cx.on_system_notification_response(handle_response);
    cx.on_system_wake(|cx| {
        tick(cx, false);
        let alarms = cx.global::<Services>().alarms.clone();
        alarms.update(cx, |alarms, cx| alarms.check(cx));
    })
    .detach();
    cx.on_app_quit(|cx| {
        let services = cx.global::<Services>().clone();
        let now = host::now(cx);
        services
            .tracker
            .update(cx, |tracker, _| tracker.heartbeat(&now));
        services.timers.read(cx).save(cx);
        async {}
    })
    .detach();

    // Adiados: a ação pode chegar com a janela já em atualização.
    cx.on_action(|_: &system::OpenApp, cx| cx.defer(host::show_main_window));
    cx.on_action(|_: &system::ToggleTimer, cx| cx.defer(toggle_timer));
    cx.on_action(|_: &system::TogglePomodoro, cx| cx.defer(toggle_pomodoro));
    cx.on_action(|_: &system::TrayStatus, _| {});
    cx.on_action(|_: &system::QuitApp, cx| cx.defer(host::quit));

    cx.observe_new::<Workspace>(|_, window, cx| {
        let Some(window) = window else {
            return;
        };
        // Substitui o do shell, que continua a ser chamado quando se fecha.
        let workspace = cx.weak_entity();
        window.on_window_should_close(cx, {
            let workspace = workspace.clone();
            move |window, cx| should_close(&workspace, window, cx)
        });
        let handle = window.window_handle();
        cx.defer(move |cx| connect(workspace, handle, cx));
    })
    .detach();

    // Os comandos do shell são registrados depois desta função.
    cx.defer(register_commands);
    cx.defer(|cx| {
        if app::settings(cx).start_with_system {
            settings_changed(cx);
        }
    });
}
