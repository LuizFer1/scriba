//! Vistas de funcionalidades (tarefas, tempo, relatórios, pomodoro, alarmes e
//! bandeja), registradas no shell por [`register`].
//!
//! Os serviços valem para o aplicativo inteiro e se ligam à janela principal
//! quando ela é criada, sem o shell precisar chamá-los.

pub mod alarm_notice;
pub mod alarms;
pub mod base;
pub mod calendar;
pub mod calendar_model;
mod commands;
pub mod edit;
pub mod event_dialog;
pub mod graph;
pub mod graph_model;
pub mod graph_raster;
pub(crate) mod header;
pub mod host;
pub(crate) mod indicators;
pub mod report_sessions;
pub mod report_view;
mod system;
pub mod task_panel;
pub mod timers;
pub mod timers_panel;
pub mod tracking;
mod tray;
mod unfinished;
pub mod vault_scan;

pub use system::park_offscreen;
pub use tray::tray_model;

use std::path::PathBuf;
use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme as _, Icon, WindowExt as _};
use gpui_kit::*;

use crate::app::{self, AppState};
use crate::i18n::t;
use crate::workspace::Workspace;
use crate::workspace::index::VaultIndex;
use crate::workspace::panels::VaultModel;
use crate::workspace::store::VaultStore;

use alarms::Alarms;
use commands::{register_commands, register_view_specs};
use edit::TaskKey;
use host::StatusItem;
use indicators::{alarm_indicator, countdown_indicator, pomodoro_indicator, tracking_indicator};
use scriba_core::vault::{ExcludedFolders, VaultPath};
use timers::{Alert, Timers};
use tracking::Tracker;
use tray::{anything_running, handle_response, refresh_tray, toggle_pomodoro, toggle_timer};
pub use unfinished::{ask_unfinished, resolve_unfinished};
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
    /// Raiz com rastreio e alarmes: `None` no modo avulso. Mudar só o modo também recarrega.
    persist_root: Option<PathBuf>,
    ticker: Option<Task<()>>,
    tray: bool,
    autostart: bool,
    links: Vec<Subscription>,
    /// A última nota em foco: abrir uma vista tira o foco dela.
    last_note: Option<VaultPath>,
}

impl Global for Runtime {}

/// `hh:mm:ss`.
pub fn clock(seconds: i64) -> String {
    let seconds = seconds.max(0);
    format!(
        "{:02}:{:02}:{:02}",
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
    format!("{}h {:02}m", minutes / 60, minutes % 60)
}

/// Um aviso discreto dentro da janela.
pub fn notice(window: &mut Window, cx: &mut App, key: &str) {
    window.push_notification(Notification::new().message(t(key)), cx);
}

/// Um aviso que pede uma ação, com o círculo de alerta.
pub fn warn(window: &mut Window, cx: &mut App, key: &str) {
    let color = cx.theme().warning;
    notice_with(IconName::CircleAlert, color, window, cx, key);
}

/// Um aviso de que deu certo, com o visto verde.
pub fn done(window: &mut Window, cx: &mut App, key: &str) {
    let color = cx.theme().success;
    notice_with(IconName::CircleCheck, color, window, cx, key);
}

fn notice_with(icon: IconName, color: Hsla, window: &mut Window, cx: &mut App, key: &str) {
    let icon = Icon::new(icon).text_color(color);
    window.push_notification(Notification::new().message(t(key)).icon(icon), cx);
}

/// A descrição de uma tarefa pelo `id`, sem as tags, como no relatório.
pub fn task_title(cx: &App, id: &str) -> Option<String> {
    cx.global::<Services>()
        .scan
        .read(cx)
        .tasks()
        .find(|task| task.fields.id.as_deref() == Some(id))
        .map(|task| task_panel::labels::split_tags(&task.description, &task.tags).0)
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

/// Mostra os avisos do sistema e toca o som.
pub fn announce(alerts: Vec<Alert>, cx: &mut App) {
    if alerts.is_empty() {
        return;
    }
    for alert in alerts {
        // Dentro do app o aviso diz também os focos do dia, como no desenho.
        if alert.tag == "pomodoro" {
            let title = alert.title.clone();
            let today = host::today(cx);
            let body = cx.global::<Services>().timers.read(cx).next_today(today);
            cx.defer(move |cx| alarm_notice::show_phase(title, body.to_string(), cx));
        }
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
    let model = vault.read(cx);
    let fs = model.fs.clone();
    let root = fs.as_ref().map(|fs| fs.root().to_owned());
    // Um arquivo avulso lê tarefas e eventos, mas não ganha rastreio, alarmes nem timers: nada grava na pasta.
    let persist_root = root.clone().filter(|_| !model.mode.is_standalone());
    let active = model.active.clone();
    let runtime = cx.global_mut::<Runtime>();
    if runtime.root == root && runtime.persist_root == persist_root {
        if active.is_some() {
            runtime.last_note = active;
        }
        return;
    }
    runtime.root = root;
    runtime.persist_root = persist_root.clone();
    runtime.last_note = active;
    let services = cx.global::<Services>().clone();
    let now = host::now(cx);
    services.scan.update(cx, |scan, cx| scan.reset(fs, cx));
    services.alarms.update(cx, |alarms, cx| {
        alarms.set_root(persist_root.as_deref(), cx)
    });
    services
        .timers
        .update(cx, |timers, cx| timers.set_root(persist_root.clone(), cx));
    services
        .tracker
        .update(cx, |tracker, cx| tracker.set_root(persist_root, &now, cx));
    if services.tracker.read(cx).unfinished().is_some() {
        cx.defer(ask_unfinished);
    }
}

fn sync_excluded(store: &Entity<VaultStore>, cx: &mut App) {
    let excluded = ExcludedFolders::new(&store.read(cx).config().excluded_folders);
    let scan = cx.global::<Services>().scan.clone();
    scan.update(cx, |scan, cx| scan.set_excluded(excluded, cx));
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
    let (vault, index, store) = {
        let workspace = workspace.read(cx);
        (
            workspace.vault().clone(),
            workspace.index().clone(),
            workspace.store().clone(),
        )
    };
    switch_vault(&vault, cx);
    sync_excluded(&store, cx);
    sync_scan(&index, cx);
    let links = vec![
        cx.observe(&vault, |vault, cx| switch_vault(&vault, cx)),
        cx.observe(&index, |index, cx| sync_scan(&index, cx)),
        cx.observe(&store, |store, cx| sync_excluded(&store, cx)),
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
    crate::editor::register_inline_fields(cx, task_panel::inline_fields::INLINE_FIELDS);
    task_panel::bind_keys(cx);
    calendar::bind_keys(cx);
    report_sessions::bind_keys(cx);
    crate::workspace::palette::bind_keys(cx);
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
