//! As vistas com um plugin que elas usam desligado (GP4).

use super::*;
use scriba_app::i18n::t;
use scriba_app::plugins::{is_on, question, turn_off, turn_on};
use scriba_app::settings_page::SettingsView;
use scriba_app::views::host::RunTray;
use scriba_app::views::runtime;
use scriba_features::tasks::Status as TaskStatus;
use scriba_features::time::alarms::Firing;
use scriba_features::time::pomodoro::Status;
use scriba_features::time::timelog::{RunningSession, load_running, save_running};
use scriba_features::time::timers::Stopwatch;
use scriba_plugin_graph::graph::Mode as GraphMode;
use scriba_plugin_tasks::task_facts;
use scriba_plugin_timers::alarms::create_alarm;

/// Liga ou desliga um plugin com a janela aberta.
fn turn(h: &mut Harness, id: &str, on: bool) {
    h.cx.update(|_, cx| {
        if on {
            turn_on(cx, id);
        } else {
            turn_off(cx, id);
        }
    });
    settle(h.cx);
}

#[gpui_kit::test]
fn the_graph_without_tasks_has_no_task_mode(cx: &mut TestAppContext) {
    let mut h = open(cx, &[("a.md", "- [ ] um\n")]);
    let graph = h.graph();
    let mode = |h: &mut Harness| h.cx.read(|cx| graph.read(cx).mode());
    h.click("graph-tasks");
    assert_eq!(mode(&mut h), GraphMode::Tasks);
    assert_eq!(h.nodes(), ["um"]);

    turn(&mut h, "tasks", false);
    assert_eq!(mode(&mut h), GraphMode::Notes);
    assert_eq!(h.nodes(), ["a"]);
    assert!(h.cx.debug_bounds("graph-tasks").is_none());
    h.keys("t");
    assert_eq!(mode(&mut h), GraphMode::Notes);

    turn(&mut h, "tasks", true);
    h.click("graph-tasks");
    assert_eq!(mode(&mut h), GraphMode::Tasks);
    assert_eq!(h.nodes(), ["um"]);
}

fn counting(h: &Harness) -> bool {
    load_running(h.vault.path()).unwrap().is_some()
}

#[gpui_kit::test]
fn turning_tracking_off_closes_the_session(cx: &mut TestAppContext) {
    let mut h = open(cx, &[("a.md", "- [ ] um\n")]);
    let asks = |h: &mut Harness, id: &str| h.cx.update(|_, cx| question(cx, id).is_some());
    h.panel();
    // Desligar o próprio plugin ou aquele de que ele precisa.
    for (done, id) in [(1, "tracking"), (2, "tasks")] {
        assert!(!asks(&mut h, id), "{id} parado");
        h.view(TASKS_VIEW);
        h.keys("down s");
        h.wait(90);
        assert!(asks(&mut h, id), "{id} correndo");

        turn(&mut h, id, false);
        let sessions = h.sessions();
        assert_eq!(sessions.len(), done, "{id}");
        assert_eq!(
            sessions[done - 1]
                .end
                .seconds_since(sessions[done - 1].start),
            90
        );
        assert!(!counting(&h), "{id}");

        turn(&mut h, id, true);
        turn(&mut h, "tracking", true);
    }
}

#[gpui_kit::test]
fn an_unfinished_session_waits_for_tracking_to_come_back(cx: &mut TestAppContext) {
    let mut h = open(cx, &[("a.md", "- [ ] um\n")]);
    turn(&mut h, "tracking", false);
    let old = RunningSession::start(Stamp::from_zoned(&start_time()), Some("t1".into()));
    save_running(h.vault.path(), &old).unwrap();

    turn(&mut h, "tracking", true);
    assert!(h.cx.update(|window, cx| window.has_active_dialog(cx)));
    turn(&mut h, "tracking", false);
    assert!(counting(&h));
    assert!(h.sessions().is_empty());
}

#[gpui_kit::test]
fn the_task_list_without_tracking_has_no_timer(cx: &mut TestAppContext) {
    let note = "- [ ] um [id:: t1]\n";
    let mut h = open(cx, &[("a.md", note)]);
    let hour = Stamp::from_zoned(&start_time());
    let mut session = Session::new(hour, hour);
    session.task = Some("t1".into());
    append_session(h.vault.path(), &session).unwrap();
    h.panel();
    // As ações só se desenham na linha escolhida.
    h.keys("down");
    let shown = |h: &mut Harness| {
        let button = h.cx.debug_bounds("task-action-track-1").is_some();
        let time = h.cx.debug_bounds("task-time-1").is_some();
        (button, time)
    };
    assert_eq!(shown(&mut h), (true, true));

    turn(&mut h, "tracking", false);
    assert_eq!(shown(&mut h), (false, false));
    h.keys("s");
    assert!(!counting(&h));
    assert_eq!(h.read("a.md"), note);

    turn(&mut h, "tracking", true);
    assert_eq!(shown(&mut h), (true, true));
    h.keys("s");
    assert!(counting(&h));
}

/// Um alarme às 10:01; o relógio dos testes começa às 10:00.
const ALARM: (&str, &str) = (
    "Eventos/Um.md",
    "---\ntype: alarm\nstart: 2026-03-12 10:01\n---\n",
);

fn has(h: &mut Harness, selector: &'static str) -> bool {
    h.cx.debug_bounds(selector).is_some()
}

/// Uma janela que já abre com os plugins `off` desligados.
fn open_without<'a>(
    cx: &'a mut TestAppContext,
    off: &[&str],
    notes: &[(&str, &str)],
    state: TempDir,
) -> Harness<'a> {
    let vault = tempfile::tempdir().unwrap();
    write_notes(vault.path(), notes);
    let plugins = off.iter().map(|id| ((*id).to_owned(), false)).collect();
    let settings = Settings {
        plugins,
        ..Settings::default()
    };
    open_in(cx, vault, state, settings)
}

fn pending(h: &mut Harness) -> Vec<Firing> {
    let alarms = h.services().alarms;
    let now = h.now.borrow().clone();
    h.cx.read(|cx| alarms.read(cx).pending(&now))
}

/// O item da bandeja, se está no menu.
fn tray_label(h: &Harness, id: &str) -> Option<String> {
    let tray = h.fake.tray.borrow();
    let item = tray.items.iter().find(|item| item.id == id)?;
    Some(item.label.clone())
}

#[gpui_kit::test]
fn the_calendar_without_tasks_shows_only_events(cx: &mut TestAppContext) {
    let event = "---\ntype: event\nstart: 2026-03-12 14:00\n---\n";
    let task = "- [ ] prazo [due:: 2026-03-12]\n";
    let mut h = open(cx, &[("a.md", task), ("Eventos/Reunião.md", event)]);
    assert_eq!(h.titles(12).len(), 2);

    turn(&mut h, "tasks", false);
    assert_eq!(h.titles(12), ["Reunião"]);

    turn(&mut h, "tasks", true);
    assert_eq!(h.titles(12).len(), 2);
}

#[gpui_kit::test]
fn the_empty_task_list_without_daily_notes_offers_only_a_new_note(cx: &mut TestAppContext) {
    let mut h = open(cx, &[("a.md", "x\n")]);
    h.panel();
    assert!(has(&mut h, "tasks-empty-daily"));

    turn(&mut h, "daily", false);
    assert!(!has(&mut h, "tasks-empty-daily"));
    assert!(has(&mut h, "tasks-empty-new"));

    turn(&mut h, "daily", true);
    assert!(has(&mut h, "tasks-empty-daily"));
}

#[gpui_kit::test]
fn the_calendar_without_daily_notes_has_no_note_section(cx: &mut TestAppContext) {
    let mut h = open(cx, &[("2026-03-12.md", "x\n")]);
    h.calendar();
    assert!(has(&mut h, "cal-panel-note"));

    turn(&mut h, "daily", false);
    assert!(!has(&mut h, "cal-panel-note"));

    turn(&mut h, "daily", true);
    assert!(has(&mut h, "cal-panel-note"));
}

#[gpui_kit::test]
fn the_calendar_without_tracking_has_no_sessions(cx: &mut TestAppContext) {
    let mut h = open(cx, &[("a.md", "x\n")]);
    let start = start_time();
    let end = start.checked_add(1.hour()).unwrap();
    let session = Session::new(Stamp::from_zoned(&start), Stamp::from_zoned(&end));
    append_session(h.vault.path(), &session).unwrap();
    h.calendar();
    assert!(has(&mut h, "cal-panel-time"));

    // O cursor não sai do dia: o painel se refaz pela preferência.
    turn(&mut h, "tracking", false);
    assert!(!has(&mut h, "cal-panel-time"));

    turn(&mut h, "tracking", true);
    assert!(has(&mut h, "cal-panel-time"));
}

#[gpui_kit::test]
fn timers_without_the_calendar_keep_their_alarms(cx: &mut TestAppContext) {
    let state = tempfile::tempdir().unwrap();
    let mut h = open_without(cx, &["calendar"], &[ALARM], state);
    h.wait(65);
    h.click("alarm-notice-snooze5");
    assert!(pending(&mut h).is_empty());
    h.wait(5 * 60);
    h.click("alarm-notice-dismiss");
    assert!(pending(&mut h).is_empty());

    let at = date(2026, 3, 12).at(10, 8, 0, 0);
    let shell = h.shell.clone();
    h.cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            create_alarm(shell, "Água", at, window, cx).unwrap()
        });
    });
    settle(h.cx);
    h.wait(3 * 60);
    assert_eq!(pending(&mut h).len(), 1);
}

#[gpui_kit::test]
fn timers_without_tasks_show_no_task(cx: &mut TestAppContext) {
    let mut h = open(cx, &[("a.md", "- [ ] Focar [id:: f1]\n")]);
    let timers = h.services().timers;
    let link = |h: &mut Harness, task: Option<&str>| {
        let task = task.map(str::to_owned);
        h.cx.update(|_, cx| {
            timers.update(cx, |timers, cx| timers.set_task(task, None, cx));
        });
        settle(h.cx);
    };
    link(&mut h, Some("f1"));
    h.view(TIMERS_VIEW);
    assert!(has(&mut h, "pomodoro-task"));

    turn(&mut h, "tasks", false);
    assert!(!has(&mut h, "pomodoro-task"));
    // A ligação fica guardada.
    assert!(h.cx.read(|cx| timers.read(cx).pomodoro().task().is_some()));
    // Um foco feito assim não conta para a tarefa que não se vê.
    h.cx.update(|_, cx| timers.update(cx, |timers, cx| timers.start(cx)));
    h.wait(90);
    h.cx.update(|_, cx| timers.update(cx, |timers, cx| timers.pause(cx)));
    settle(h.cx);
    let sessions = h.sessions();
    assert_eq!((sessions.len(), sessions[0].task.as_deref()), (1, None));
    // Sem tarefa ligada, também não se oferece ligar uma.
    link(&mut h, None);
    assert!(!has(&mut h, "pomodoro-task"));

    turn(&mut h, "tasks", true);
    assert!(has(&mut h, "pomodoro-task"));
}

#[gpui_kit::test]
fn the_tray_timer_without_tracking_is_the_stopwatch(cx: &mut TestAppContext) {
    let mut h = open(cx, &[("a.md", "- [ ] um\n")]);
    h.view(TASKS_VIEW);
    h.keys("down s");
    // Um item só: a tarefa que corre ou o cronômetro avulso.
    assert!(tray_label(&h, "time.stop_task").is_some());
    assert_eq!(tray_label(&h, "timer.toggle"), None);

    turn(&mut h, "tracking", false);
    assert_eq!(tray_label(&h, "time.stop_task"), None);
    assert_eq!(
        tray_label(&h, "timer.toggle").as_deref(),
        Some(t("time.tray.start_stopwatch").as_ref())
    );
    h.cx.dispatch_action(RunTray {
        id: "timer.toggle".into(),
    });
    settle(h.cx);
    let services = h.services();
    assert!(h.cx.read(|cx| services.timers.read(cx).stopwatch().is_running()));
    assert!(!counting(&h));
}

#[gpui_kit::test]
fn the_tray_stops_a_task_without_timers(cx: &mut TestAppContext) {
    let mut h = open(cx, &[("a.md", "- [ ] um\n")]);
    turn(&mut h, "timers", false);
    assert_eq!(tray_label(&h, "time.stop_task"), None);
    h.view(TASKS_VIEW);
    h.keys("down s");
    assert!(tray_label(&h, "time.stop_task").is_some_and(|label| label.contains("um")));

    h.cx.dispatch_action(RunTray {
        id: "time.stop_task".into(),
    });
    settle(h.cx);
    assert!(!counting(&h));
    assert_eq!(h.sessions().len(), 1);
}

#[gpui_kit::test]
fn a_focus_not_yet_logged_waits_for_timers_to_come_back(cx: &mut TestAppContext) {
    let mut h = open(cx, &[("a.md", "")]);
    let timers = h.services().timers;
    // Sem vault onde gravar, a sessão espera.
    h.cx.update(|_, cx| {
        timers.update(cx, |timers, cx| {
            timers.set_root(None, cx);
            timers.start(cx);
        });
    });
    h.wait(90);
    turn(&mut h, "timers", false);
    assert!(h.sessions().is_empty());

    turn(&mut h, "timers", true);
    let sessions = h.sessions();
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].end.seconds_since(sessions[0].start), 90);
}

#[gpui_kit::test]
fn a_reader_that_leaves_keeps_what_is_not_saved(cx: &mut TestAppContext) {
    let settings = Settings {
        autosave: false,
        ..Settings::default()
    };
    let vault = tempfile::tempdir().unwrap();
    write_notes(vault.path(), &[("a.md", "nota\n- [ ] um\n")]);
    let mut h = open_in(cx, vault, tempfile::tempdir().unwrap(), settings);
    let (shell, path) = (h.shell.clone(), VaultPath::new("a.md").unwrap());
    h.cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.open_note(&path, false, window, cx));
    });
    settle(h.cx);
    // Com algo digitado, a tarefa concluída também espera para ser gravada.
    h.type_text("Uma ");
    h.view(TASKS_VIEW);
    let scan = h.services().scan;
    let done = |h: &mut Harness| {
        h.cx.read(|cx| task_facts::tasks(scan.read(cx)).any(|task| task.status == TaskStatus::Done))
    };
    h.keys("down space");
    assert!(done(&mut h));
    assert_eq!(h.read("a.md"), "nota\n- [ ] um\n");

    // Os dois donos do leitor de eventos saem, e as notas são relidas.
    turn(&mut h, "calendar", false);
    turn(&mut h, "timers", false);
    assert!(done(&mut h));
}

#[gpui_kit::test]
fn turning_timers_off_is_like_closing_the_app(cx: &mut TestAppContext) {
    let mut h = open(cx, &[ALARM]);
    let timers = h.services().timers;
    h.cx.update(|_, cx| {
        timers.update(cx, |timers, cx| {
            timers.start(cx);
            timers.add_countdown(600, None, cx);
        });
    });
    settle(h.cx);
    h.wait(90);
    assert!(has(&mut h, "alarm-notice"));

    turn(&mut h, "timers", false);
    let sessions = h.sessions();
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].end.seconds_since(sessions[0].start), 90);
    assert_eq!(h.cx.read(|cx| timers.read(cx).countdowns().len()), 0);
    // O clique num aviso do sistema que ficou não traz a janela.
    let click_notice = |h: &mut Harness, tag: &'static str| {
        h.cx.cx
            .simulate_system_notification_response(SystemNotificationResponse {
                tag: tag.into(),
                action_id: None,
            });
        settle(h.cx);
        h.fake.shown.get()
    };
    assert_eq!(click_notice(&mut h, "alarm:0"), 0);

    turn(&mut h, "timers", true);
    assert!(!has(&mut h, "alarm-notice"));
    let (status, countdowns) = h.cx.read(|cx| {
        let timers = timers.read(cx);
        (timers.pomodoro().status(), timers.countdowns().len())
    });
    assert_eq!((status, countdowns), (Status::Paused, 1));
    assert_eq!(h.sessions().len(), 1);
    // Nem o clique no aviso de outro plugin.
    assert_eq!(click_notice(&mut h, "outro:0"), 0);
    assert_eq!(click_notice(&mut h, "alarm:0"), 1);
}

#[gpui_kit::test]
fn an_alarm_missed_while_off_shows_when_it_comes_back(cx: &mut TestAppContext) {
    let later = (
        "Eventos/Dois.md",
        "---\ntype: alarm\nstart: 2026-03-12 10:10\n---\n",
    );
    let mut h = open(cx, &[ALARM, later]);
    let timers = h.services().timers;
    h.cx.update(|_, cx| {
        timers.update(cx, |timers, cx| {
            let config = timers.pomodoro().config();
            timers.configure(config, false, cx);
        });
    });
    settle(h.cx);
    // Com o Calendário ligado a leitura não muda; sem ele, é refeita.
    for (calendar, seconds) in [(true, 5 * 60), (false, 9 * 60)] {
        turn(&mut h, "calendar", calendar);
        turn(&mut h, "timers", false);
        h.wait(seconds);
        assert!(!has(&mut h, "alarm-notice"), "{calendar}");

        turn(&mut h, "timers", true);
        let firing = pending(&mut h);
        assert_eq!(firing.len(), 1, "{calendar}");
        assert!(firing[0].missed, "{calendar}");
        h.click("alarm-notice-dismiss");
    }
    // O som desligado vale também na conferência de quando voltam.
    assert_eq!(h.fake.sounds.get(), 0);
}

#[gpui_kit::test]
fn with_the_five_off_nothing_is_read_and_no_clock_runs(cx: &mut TestAppContext) {
    let state = tempfile::tempdir().unwrap();
    let mut stopwatch = Stopwatch::default();
    stopwatch.start(start_time().timestamp());
    let saved = serde_json::json!({ "stopwatch": stopwatch.to_text() }).to_string();
    std::fs::write(state.path().join("timers.json"), &saved).unwrap();
    let off = ["tasks", "graph", "tracking", "calendar", "timers"];
    let mut h = open_without(cx, &off, &[("a.md", "- [ ] um\n"), ALARM], state);
    h.wait(65);
    let scan = h.services().scan;
    let now = |h: &mut Harness| {
        h.cx.read(|cx| (scan.read(cx).files_read(), runtime::is_ticking(cx)))
    };
    assert_eq!(now(&mut h), (0, false));
    assert!(h.notifications().is_empty());
    let tray: Vec<&str> = h
        .fake
        .tray
        .borrow()
        .items
        .iter()
        .map(|item| item.id)
        .collect();
    assert_eq!(tray, ["app.open", "app.quit"]);
    let file = std::fs::read_to_string(h.state.path().join("timers.json")).unwrap();
    assert_eq!(file, saved);

    // O cronômetro gravado corre assim que os Timers voltam.
    turn(&mut h, "timers", true);
    let (read, ticking) = now(&mut h);
    assert!(read > 0 && ticking);
}

#[gpui_kit::test]
fn switching_off_with_the_timer_running_asks_first(cx: &mut TestAppContext) {
    let mut h = open(cx, &[("a.md", "- [ ] um\n")]);
    // Parar o cronômetro, seja de quem for o interruptor.
    for (done, id) in [(1, "tracking"), (2, "tasks")] {
        h.view(TASKS_VIEW);
        h.keys("down s");
        open_plugins_page(&mut h);
        let switch: &'static str = format!("plugin-switch-{id}").leak();

        h.click(switch);
        h.click("plugin-ask-cancel");
        assert!(counting(&h), "{id}");
        assert!(h.cx.update(|_, cx| is_on(cx, id) && is_on(cx, "tracking")));

        h.click(switch);
        h.click("plugin-ask-ok");
        assert!(!counting(&h), "{id}");
        assert_eq!(h.sessions().len(), done, "{id}");
        assert!(h.cx.update(|_, cx| !is_on(cx, id)));

        turn(&mut h, id, true);
        turn(&mut h, "tracking", true);
    }
}

#[gpui_kit::test]
fn switching_tracking_on_says_that_tasks_came_along(cx: &mut TestAppContext) {
    let mut h = open(cx, &[("a.md", "um\n")]);
    turn(&mut h, "tasks", false);
    open_plugins_page(&mut h);
    assert!(h.cx.debug_bounds("plugin-joined").is_none());

    h.click("plugin-switch-tracking");
    assert!(h.cx.update(|_, cx| is_on(cx, "tasks") && is_on(cx, "tracking")));
    assert!(h.cx.debug_bounds("plugin-joined").is_some());
}

fn open_plugins_page(h: &mut Harness) {
    const PLUGINS_PAGE: usize = 5;
    let shell = h.shell.clone();
    h.cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            scriba_app::commands::shell::run(shell, "settings.open", window, cx);
            let view = shell.view("settings", window, cx).unwrap();
            let settings = view.downcast::<SettingsView>().ok().unwrap();
            settings.update(cx, |settings, cx| settings.select(PLUGINS_PAGE, cx));
        });
    });
    settle(h.cx);
}

#[gpui_kit::test]
fn the_empty_report_without_timers_offers_no_pomodoro(cx: &mut TestAppContext) {
    let mut h = open(cx, &[("a.md", "- [ ] um\n")]);
    h.view(REPORT_VIEW);
    assert!(has(&mut h, "report-empty-pomodoro"));

    turn(&mut h, "timers", false);
    assert!(!has(&mut h, "report-empty-pomodoro"));
    assert!(has(&mut h, "report-empty-toggle"));

    turn(&mut h, "timers", true);
    assert!(has(&mut h, "report-empty-pomodoro"));
}
