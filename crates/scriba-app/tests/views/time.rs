use super::*;

#[gpui_kit::test]
fn a_pomodoro_focus_notifies_logs_and_survives_restart(cx: &mut TestAppContext) {
    let mut h = open(cx, &[("a.md", "- [ ] Focar [id:: f1]\n")]);
    h.view(TIMERS_VIEW);
    let services = h.services();
    h.cx.update(|_, cx| {
        services.timers.update(cx, |timers, cx| {
            let mut config = timers.pomodoro().config();
            config.focus_minutes = 2;
            timers.configure(config, true, cx);
            timers.set_task(Some("f1".into()), Some("a.md".into()), cx);
            timers.start(cx);
        });
    });
    settle(h.cx);
    h.wait(121);
    assert!(h.notifications().iter().any(|(tag, _)| tag == "pomodoro"));
    assert_eq!(h.fake.sounds.get(), 1);
    // O aviso dentro do app conta o foco do dia, no singular.
    let today = h.now.borrow().date();
    let next = scriba_app::i18n::tf(
        "pomodoro.next_today.one",
        &[
            ("phase", &scriba_app::i18n::t("pomodoro.phase.short_break")),
            ("count", "1"),
        ],
    );
    assert_eq!(
        h.cx.read(|cx| services.timers.read(cx).next_today(today)),
        next
    );
    let sessions = h.sessions();
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].task.as_deref(), Some("f1"));
    assert_eq!(sessions[0].end.seconds_since(sessions[0].start), 120);
    // O foco entra no total da tarefa sem reabrir o vault.
    assert_eq!(h.cx.read(|cx| services.tracker.read(cx).total("f1")), 120);
    // A configuração foi para as configurações do app.
    let saved =
        h.cx.update(|_, cx| app::settings(cx).unknown.get("pomodoro").cloned());
    assert_eq!(saved.unwrap()["focus"], 2);
    let state = std::fs::read_to_string(h.state.path().join("timers.json")).unwrap();
    assert!(state.contains("pomodoro"));
}

#[gpui_kit::test]
fn countdowns_fire_once_and_the_stopwatch_is_kept(cx: &mut TestAppContext) {
    let mut h = open(cx, &[]);
    h.view(TIMERS_VIEW);
    let services = h.services();
    h.cx.update(|_, cx| {
        services.timers.update(cx, |timers, cx| {
            timers.add_countdown(5, Some("chá".into()), cx);
            timers.toggle_stopwatch(cx);
        });
    });
    settle(h.cx);
    h.wait(12);
    let fired = h
        .notifications()
        .into_iter()
        .filter(|(tag, _)| tag.starts_with("countdown:"))
        .count();
    assert_eq!(fired, 1);
    h.cx.update(|_, cx| {
        services.timers.update(cx, |timers, cx| timers.load(cx));
    });
    let now = h.now.borrow().timestamp();
    let (countdowns, stopwatch) = h.cx.read(|cx| {
        let timers = services.timers.read(cx);
        (
            timers.countdowns().len(),
            timers.stopwatch().elapsed_seconds(now),
        )
    });
    assert_eq!((countdowns, stopwatch), (1, 12));
}

fn alarm_note(at: &str) -> String {
    format!("---\ntype: alarm\nstart: {at}\n---\n")
}

#[gpui_kit::test]
fn an_alarm_notifies_with_snooze_actions(cx: &mut TestAppContext) {
    let note = alarm_note("2026-03-12 10:01");
    let mut h = open(cx, &[("Eventos/Remédio.md", &note)]);
    assert!(h.notifications().is_empty());
    h.wait(65);
    assert_eq!(
        h.notifications(),
        [("alarm:0".to_owned(), "Remédio".to_owned())]
    );
    assert_eq!(h.fake.sounds.get(), 1);
    let actions: Vec<String> = h.cx.cx.shown_system_notifications()[0]
        .actions
        .iter()
        .map(|action| action.id.to_string())
        .collect();
    assert_eq!(actions, ["snooze5", "snooze10", "snooze15", "dismiss"]);

    h.cx.cx
        .simulate_system_notification_response(SystemNotificationResponse {
            tag: "alarm:0".into(),
            action_id: Some("snooze5".into()),
        });
    settle(h.cx);
    let services = h.services();
    let now = h.now.borrow().clone();
    assert!(h.cx.read(|cx| services.alarms.read(cx).pending(&now).is_empty()));

    h.wait(5 * 60 + 5);
    assert_eq!(h.notifications().len(), 2);
    h.cx.cx
        .simulate_system_notification_response(SystemNotificationResponse {
            tag: "alarm:0".into(),
            action_id: Some("dismiss".into()),
        });
    settle(h.cx);
    let now = h.now.borrow().clone();
    assert!(h.cx.read(|cx| services.alarms.read(cx).pending(&now).is_empty()));
}

#[gpui_kit::test]
fn alarms_missed_while_closed_are_shown_on_open(cx: &mut TestAppContext) {
    // Primeira abertura: só grava até onde conferiu.
    let vault = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    write_notes(
        vault.path(),
        &[("Eventos/Reunião.md", &alarm_note("2026-03-12 11:00"))],
    );
    let h = open_in(cx, vault, state, Settings::default());
    let (vault, state) = (h.vault, h.state);
    let file = std::fs::read_dir(state.path())
        .unwrap()
        .flatten()
        .find(|entry| entry.file_name().to_string_lossy().starts_with("alarms-"));
    assert!(file.is_some(), "o estado é gravado mesmo sem disparo");

    // Segunda abertura, depois da hora do alarme.
    let mut again = cx.new_app();
    let mut h = open_late(&mut again, vault, state);
    let services = h.services();
    let now = h.now.borrow().clone();
    let pending = h.cx.read(|cx| services.alarms.read(cx).pending(&now));
    assert_eq!(pending.len(), 1);
    assert!(pending[0].missed);
    assert_eq!(h.notifications().len(), 1);
}

#[gpui_kit::test]
fn an_alarm_that_arrives_by_sync_after_its_time_is_shown_as_missed(cx: &mut TestAppContext) {
    let mut h = open(
        cx,
        &[(
            "a.md", "nada
",
        )],
    );
    h.wait(5);
    assert!(h.notifications().is_empty());

    // Chega de outro aparelho com a hora já passada.
    let note = alarm_note("2026-03-11 09:00");
    write_notes(h.vault.path(), &[("Eventos/Consulta.md", &note)]);
    let shell = h.shell.clone();
    h.cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.refresh_from_disk(window, cx));
    });
    settle(h.cx);
    let services = h.services();
    let now = h.now.borrow().clone();
    let pending = h.cx.read(|cx| services.alarms.read(cx).pending(&now));
    assert_eq!(pending.len(), 1);
    assert!(pending[0].missed);
    assert_eq!(h.notifications().len(), 1);

    h.wait(120);
    assert_eq!(h.notifications().len(), 1, "uma vez só");
}

fn open_late<'a>(cx: &'a mut TestAppContext, vault: TempDir, state: TempDir) -> Harness<'a> {
    cx.executor().allow_parking();
    let fake = Rc::new(Fake::default());
    let late = start_time()
        .checked_add(jiff::SignedDuration::from_hours(3))
        .unwrap();
    let now = Rc::new(RefCell::new(late));
    cx.update(|cx| {
        gpui_kit::init(cx);
        scriba_app::init(cx, scriba_shell::testing::pt_br_settings(), None);
        let clock = now.clone();
        host::set_clock(cx, move || clock.borrow().clone());
        host::set_effects(cx, fake.clone());
        host::set_state_dir(cx, Some(state.path().to_owned()));
    });
    let slot: Rc<RefCell<Option<Entity<Workspace>>>> = Rc::default();
    let out = slot.clone();
    let (_, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *out.borrow_mut() = Some(workspace.clone());
        gpui_kit::base::Root::new(workspace, window, cx)
    });
    let shell = slot.borrow().clone().unwrap();
    let folder = vault.path().to_owned();
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.open_external(&folder, window, cx));
    });
    settle(cx);
    Harness {
        cx,
        shell,
        fake,
        now,
        tasks: Rc::default(),
        calendar: Rc::default(),
        graph: Rc::default(),
        vault,
        state,
    }
}

#[gpui_kit::test]
fn a_new_alarm_is_a_note_in_the_events_folder(cx: &mut TestAppContext) {
    let mut h = open(cx, &[("Eventos/Tomar água.md", "não sobrescrever\n")]);
    let shell = h.shell.clone();
    let at = date(2026, 3, 13).at(8, 30, 0, 0);
    let path = h.cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            scriba_plugin_timers::alarms::create_alarm(shell, "Tomar água", at, window, cx).unwrap()
        })
    });
    settle(h.cx);
    assert_eq!(path.as_str(), "Eventos/Tomar água 2.md");
    assert_eq!(h.read("Eventos/Tomar água.md"), "não sobrescrever\n");
    let event = scriba_features::time::events::Event::from_note(&h.read(path.as_str()))
        .unwrap()
        .unwrap();
    assert_eq!(event.start.to_string(), "2026-03-13T08:30");
    h.view(TIMERS_VIEW);
    let services = h.services();
    let now = h.now.borrow().clone();
    assert!(h.cx.read(|cx| services.alarms.read(cx).next(&now).is_some()));
}

#[gpui_kit::test]
fn the_new_alarm_dialog_creates_the_note(cx: &mut TestAppContext) {
    let mut h = open(cx, &[]);
    h.cx.update(|window, cx| {
        scriba_plugin_timers::timers_panel::new_alarm_dialog(
            String::new(),
            Some(date(2026, 3, 20)),
            window,
            cx,
        );
    });
    settle(h.cx);
    h.type_text("Ligar para a mãe: urgente?");
    h.keys("enter");
    let text = h.read("Eventos/Ligar para a mãe- urgente-.md");
    assert!(text.contains("type: alarm"), "{text}");
    // A próxima hora cheia.
    assert!(text.contains("start: 2026-03-20T11:00"), "{text}");
}

#[gpui_kit::test]
fn closing_hides_to_the_tray_only_when_asked(cx: &mut TestAppContext) {
    let settings = Settings {
        run_in_background: true,
        ..Settings::default()
    };
    let vault = tempfile::tempdir().unwrap();
    let h = open_in(cx, vault, tempfile::tempdir().unwrap(), settings);
    assert!(!h.cx.simulate_close());
    assert_eq!(h.fake.hidden.get(), 1);
    assert_eq!(h.fake.autostart.get(), None);

    h.cx.update(|_, cx| {
        app::update_settings(cx, |settings| {
            settings.run_in_background = false;
            settings.start_with_system = true;
        });
    });
    settle(h.cx);
    assert_eq!(h.fake.autostart.get(), Some(true));
    assert!(h.cx.simulate_close());
    assert_eq!(h.fake.hidden.get(), 1);
}

#[gpui_kit::test]
fn the_csv_of_the_period_is_exported(cx: &mut TestAppContext) {
    let mut h = open(cx, &[("a.md", "- [ ] Medir [id:: m1]\n")]);
    h.view(TASKS_VIEW);
    h.keys("down s");
    h.wait(60);
    h.keys("s");
    let slot: Rc<RefCell<Option<Entity<scriba_plugin_tracking::report_view::ReportView>>>> =
        Rc::default();
    let out = slot.clone();
    h.cx.update(|_, cx| {
        cx.observe_new::<scriba_plugin_tracking::report_view::ReportView>(move |_, _, cx| {
            *out.borrow_mut() = Some(cx.entity());
        })
        .detach();
    });
    h.view(views::REPORT_VIEW);
    let report = slot.borrow().clone().unwrap();
    let (seconds, [by_task, by_note, _]) = h.cx.read(|cx| report.read(cx).summary(cx));
    assert_eq!(seconds, 60);
    assert_eq!(by_task[0].name.as_ref(), "Medir");
    assert_eq!(by_note[0].name.as_ref(), "a");

    let target = h.vault.path().join("saida.csv");
    h.cx.update(|window, cx| report.update(cx, |report, cx| report.export(window, cx)));
    let chosen = target.clone();
    h.cx.cx.simulate_new_path_selection(|_| Some(chosen));
    settle(h.cx);
    let csv = std::fs::read_to_string(target).unwrap();
    assert!(csv.contains("m1"), "{csv}");
}

#[gpui_kit::test]
fn the_timers_panel_builds_with_pending_work(cx: &mut TestAppContext) {
    let mut h = open(cx, &[("a.md", "- [ ] x\n")]);
    let seen: Rc<Cell<bool>> = Rc::default();
    let flag = seen.clone();
    h.cx.update(|_, cx| {
        cx.observe_new::<TimersPanel>(move |_, _, _| flag.set(true))
            .detach();
    });
    h.view(TIMERS_VIEW);
    assert!(seen.get());
}

#[gpui_kit::test]
fn an_unknown_repeat_rule_shows_an_error_and_saves_nothing(cx: &mut TestAppContext) {
    let note = "- [ ] Tarefa [due:: 2026-03-20]
";
    let mut h = open(cx, &[("a.md", note)]);
    let panel = h.panel();
    h.keys("down d");
    h.click("task-repeat");
    h.type_text("quando der vontade");
    h.keys("enter");
    assert!(h.cx.read(|cx| panel.read(cx).is_editing_dates()));
    assert!(h.cx.debug_bounds("task-repeat-error").is_some());
    assert_eq!(h.read("a.md"), note);

    h.keys("ctrl-a");
    h.type_text("every week");
    h.keys("enter");
    assert!(!h.cx.read(|cx| panel.read(cx).is_editing_dates()));
    assert_eq!(
        h.read("a.md"),
        "- [ ] Tarefa [due:: 2026-03-20] [repeat:: every week]
"
    );
}

#[gpui_kit::test]
fn the_report_is_exported_to_the_chosen_file(cx: &mut TestAppContext) {
    let vault = tempfile::tempdir().unwrap();
    write_notes(
        vault.path(),
        &[(
            "a.md",
            "- [ ] Escrever [id:: e1]
",
        )],
    );
    let mut session = Session::new(
        Stamp::from_zoned(&start_time()),
        Stamp::from_zoned(&start_time().checked_add(30.minutes()).unwrap()),
    );
    session.task = Some("e1".into());
    append_session(vault.path(), &session).unwrap();
    let mut h = open_in(cx, vault, tempfile::tempdir().unwrap(), Settings::default());
    h.view(REPORT_VIEW);
    assert!(h.cx.debug_bounds("report-chart").is_some());
    assert!(h.cx.debug_bounds("report-empty").is_none());

    let out = tempfile::tempdir().unwrap();
    let target = out.path().join("tempo.csv");
    // Desistir do diálogo não grava nada.
    h.click("report-export");
    h.cx.simulate_new_path_selection(|_| None);
    settle(h.cx);
    assert!(!target.exists());

    h.click("report-export");
    let chosen = target.clone();
    h.cx.simulate_new_path_selection(move |_| Some(chosen));
    settle(h.cx);
    let csv = std::fs::read_to_string(&target).unwrap();
    assert!(csv.contains("e1") && csv.contains("Escrever"), "{csv}");
    assert_eq!(csv.lines().count(), 2, "{csv}");
}

#[gpui_kit::test]
fn timers_open_from_the_rail(cx: &mut TestAppContext) {
    let mut h = open(cx, &[]);
    let shell = h.shell.clone();
    let right = |h: &mut Harness| h.cx.read(|cx| shell.read(cx).open_right_view());
    h.click("rail-pomodoro");
    assert_eq!(right(&mut h), Some(TIMERS_VIEW));
    h.click("rail-pomodoro");
    assert_eq!(right(&mut h), None);
}

#[gpui_kit::test]
fn the_status_countdown_button_pauses_and_resumes(cx: &mut TestAppContext) {
    let mut h = open(cx, &[]);
    let services = h.services();
    h.cx.update(|_, cx| {
        services
            .timers
            .update(cx, |timers, cx| timers.add_countdown(60, None, cx));
    });
    settle(h.cx);
    let status = |h: &mut Harness| {
        h.cx.read(|cx| services.timers.read(cx).countdowns()[0].status())
    };
    assert_eq!(
        status(&mut h),
        scriba_features::time::timers::CountdownStatus::Running
    );
    h.wait(5);
    h.click("status-countdown-toggle");
    assert_eq!(
        status(&mut h),
        scriba_features::time::timers::CountdownStatus::Paused
    );
    h.click("status-countdown-toggle");
    assert_eq!(
        status(&mut h),
        scriba_features::time::timers::CountdownStatus::Running
    );
}

#[gpui_kit::test]
fn a_week_without_records_draws_no_chart_and_offers_the_commands(cx: &mut TestAppContext) {
    let mut h = open(cx, &[("a.md", "- [ ] Escrever [id:: e1]\n")]);
    h.view(REPORT_VIEW);
    // Com máximo zero o eixo repetiria "0h": o gráfico não é desenhado.
    assert!(h.cx.debug_bounds("report-chart").is_none());
    assert!(h.cx.debug_bounds("report-empty").is_some());
    assert!(h.cx.debug_bounds("report-empty-tasks").is_some());
    assert!(h.cx.debug_bounds("report-empty-pomodoro").is_some());
}

#[test]
fn when_label_names_today_tomorrow_yesterday_and_other_days() {
    use scriba_app::ui::time::when_label;
    let now: jiff::Zoned = "2026-12-15T11:18:00[UTC]".parse().unwrap();
    let label = |days: i64| {
        let at = now.checked_add(jiff::Span::new().days(days)).unwrap();
        when_label(at.datetime(), &now)
    };
    let all = [label(0), label(1), label(-1), label(5)];
    assert!(all.iter().all(|text| text.contains("11:18")));
    assert!(all[3].contains("20") && all[3].contains("12") && all[3].contains("2026"));
    for (i, a) in all.iter().enumerate() {
        assert!(all[i + 1..].iter().all(|b| a != b));
    }
}

#[test]
fn a_duration_in_a_sentence_counts_minutes_before_the_first_hour() {
    use scriba_app::ui::time::spoken_duration;
    let said = [5, 24 * 60, 3599, 3600, 7500].map(spoken_duration);
    assert_eq!(said, ["1 min", "24 min", "59 min", "1h 00m", "2h 05m"]);
}
