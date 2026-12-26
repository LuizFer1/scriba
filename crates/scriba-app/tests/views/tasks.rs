use super::*;
use scriba_features::tasks::{Filter, GroupBy};
use scriba_features::time::timelog::{RunningSession, load_running, save_running};
use scriba_plugin_calendar::event_facts;
use scriba_plugin_tasks::edit::TaskKey;
use scriba_plugin_tasks::task_facts;

const NOTE: &str = "# Casa\r\n\r\n- [ ] Atrasada [due:: 2026-03-01] #obra\r\n- [ ] Para hoje [due:: 2026-03-12]\r\n- [ ] Depois [due:: 2026-04-01] [priority:: high]\r\n- [ ] Sem data ação\r\n- [x] Já feita [completion:: 2026-03-02]\r\n\r\ntexto que fica\r\n";

#[gpui_kit::test]
fn the_panel_filters_counts_and_searches(cx: &mut TestAppContext) {
    let mut h = open(
        cx,
        &[
            ("casa.md", NOTE),
            (
                "trabalho/b.md",
                "- [ ] Espera outra [dependsOn:: abc]\n- [ ] Outra [id:: abc]\n",
            ),
        ],
    );
    let panel = h.panel();
    // abertas (sem a feita), hoje, próximas, vencidas, sem data, feitas
    assert_eq!(h.cx.read(|cx| panel.read(cx).counts()), [6, 1, 1, 1, 3, 1]);

    // Com tarefas em todos os filtros, todo contador aparece.
    let badges = h.cx.read(|cx| panel.read(cx).filter_badges());
    assert_eq!(badges.map(|b| b.is_some()), [true; 6]);

    for (filter, expected) in [
        (Filter::Today, vec!["Para hoje"]),
        (Filter::Overdue, vec!["Atrasada #obra"]),
        (Filter::Upcoming, vec!["Depois"]),
        (Filter::Done, vec!["Já feita"]),
    ] {
        h.cx.update(|_, cx| panel.update(cx, |panel, cx| panel.set_filter(filter, cx)));
        assert_eq!(h.visible(), expected, "{filter:?}");
    }

    h.cx.update(|_, cx| {
        panel.update(cx, |panel, cx| {
            panel.set_filter(Filter::Open, cx);
            panel.set_group_by(GroupBy::Note, cx);
        });
    });
    assert_eq!(h.visible().len(), 6);
    assert_eq!(h.visible()[0], "Atrasada #obra");

    // Uma nota criada por fora entra sozinha.
    write_notes(h.vault.path(), &[("nova.md", "- [ ] Chegou depois\n")]);
    let shell = h.shell.clone();
    h.cx.update(|_, cx| {
        let index = shell.read(cx).index().clone();
        index.update(cx, |index, cx| {
            let path = scriba_core::vault::VaultPath::new("nova.md").unwrap();
            index.note_saved(&path, "- [ ] Chegou depois\n", cx);
        });
    });
    settle(h.cx);
    assert!(h.visible().contains(&"Chegou depois".to_owned()));
}

#[gpui_kit::test]
fn toggling_from_the_keyboard_changes_only_that_line(cx: &mut TestAppContext) {
    let mut h = open(
        cx,
        &[(
            "a.md",
            "intro\r\n- [ ] Regar [due:: 2026-03-12] [repeat:: every week]\r\n- [ ] Outra\r\nfim\r\n",
        )],
    );
    h.view(TASKS_VIEW);
    h.keys("down space");
    assert_eq!(
        h.read("a.md"),
        format!(
            "intro\r\n- [x] Regar [due:: 2026-03-12] [repeat:: every week] [completion:: {TODAY}]\r\n- [ ] Regar [due:: 2026-03-19] [repeat:: every week]\r\n- [ ] Outra\r\nfim\r\n"
        )
    );
}

#[gpui_kit::test]
fn an_open_note_with_unsaved_text_is_edited_in_its_tab(cx: &mut TestAppContext) {
    let settings = Settings {
        autosave: false,
        ..Settings::default()
    };
    let vault = tempfile::tempdir().unwrap();
    write_notes(vault.path(), &[("a.md", "- [ ] Uma\n")]);
    let mut h = open_in(cx, vault, tempfile::tempdir().unwrap(), settings);
    let path = scriba_core::vault::VaultPath::new("a.md").unwrap();
    let shell = h.shell.clone();
    h.cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.open_note(&path, false, window, cx));
    });
    settle(h.cx);
    h.keys("ctrl-end");
    h.type_text("ainda não gravado");
    h.view(TASKS_VIEW);
    h.keys("down space");

    let text =
        h.cx.update(|_, cx| shell.read(cx).read_note(&path, cx).unwrap());
    assert_eq!(
        text,
        format!("- [x] Uma [completion:: {TODAY}]\nainda não gravado")
    );
    // No salvamento manual, o que o usuário não gravou continua só na aba.
    assert_eq!(h.read("a.md"), "- [ ] Uma\n");
}

#[gpui_kit::test]
fn a_line_changed_elsewhere_is_not_overwritten(cx: &mut TestAppContext) {
    let mut h = open(cx, &[("a.md", "- [ ] Uma\n")]);
    h.view(TASKS_VIEW);
    h.keys("down");
    write_notes(h.vault.path(), &[("a.md", "- [ ] Uma, mudada por fora\n")]);
    h.keys("space");
    assert_eq!(h.read("a.md"), "- [ ] Uma, mudada por fora\n");
}

#[gpui_kit::test]
fn the_description_is_edited_in_place(cx: &mut TestAppContext) {
    let mut h = open(cx, &[("a.md", "- [ ] Velho [due:: 2026-03-20]\n")]);
    h.view(TASKS_VIEW);
    h.keys("down e ctrl-a");
    h.type_text("Novo com espaço e d s");
    h.keys("enter");
    assert_eq!(
        h.read("a.md"),
        "- [ ] Novo com espaço e d s [due:: 2026-03-20]\n"
    );

    // Escape desiste.
    h.keys("e ctrl-a");
    h.type_text("descartado");
    h.keys("escape");
    assert_eq!(
        h.read("a.md"),
        "- [ ] Novo com espaço e d s [due:: 2026-03-20]\n"
    );
}

#[gpui_kit::test]
fn the_task_filters_take_the_keys_of_the_list_shortcuts(cx: &mut TestAppContext) {
    let note = "- [ ] Velho [due:: 2026-03-20]
";
    let mut h = open(cx, &[("a.md", note)]);
    let panel = h.panel();
    h.keys("down");
    for (index, selector) in ["task-field-search", "task-field-tag"]
        .into_iter()
        .enumerate()
    {
        let field =
            h.cx.read(|cx| panel.read(cx).filter_fields()[index].clone());
        h.click(selector);
        h.type_text("eds ");
        h.keys("left left");
        h.type_text("x");
        h.keys("right up down");
        let value = h.cx.read(|cx| field.read(cx).value().to_string());
        assert_eq!(value, "edxs ", "{selector}");
        assert!(!h.cx.read(|cx| panel.read(cx).is_editing_dates()));
        assert_eq!(h.read("a.md"), note);
        h.keys("ctrl-a backspace");
    }
}

#[gpui_kit::test]
fn the_date_editor_saves_only_what_changed(cx: &mut TestAppContext) {
    let mut h = open(cx, &[("a.md", "- [ ] Tarefa 📅 2026-03-20\n")]);
    let panel = h.panel();
    h.keys("down d");
    assert!(h.cx.read(|cx| panel.read(cx).is_editing_dates()));
    // Sem mudar nada, o arquivo não é reescrito (os emoji ficam).
    h.keys("ctrl-enter");
    assert_eq!(h.read("a.md"), "- [ ] Tarefa 📅 2026-03-20\n");
    h.keys("d escape");
    assert!(!h.cx.read(|cx| panel.read(cx).is_editing_dates()));

    // Mudou a prioridade: a linha passa para Dataview (D44).
    h.keys("d");
    let high = h.cx.debug_bounds("task-priority-4").expect("botão");
    h.cx.simulate_click(high.center(), Modifiers::none());
    settle(h.cx);
    h.keys("ctrl-enter");
    assert!(!h.cx.read(|cx| panel.read(cx).is_editing_dates()));
    assert_eq!(
        h.read("a.md"),
        "- [ ] Tarefa [due:: 2026-03-20] [priority:: high]
"
    );
}

#[gpui_kit::test]
fn tracking_gives_the_task_an_id_and_logs_the_session(cx: &mut TestAppContext) {
    let mut h = open(cx, &[("a.md", "- [ ] Escrever relatório #docs\n")]);
    h.view(TASKS_VIEW);
    h.keys("down s");
    let line = h.read("a.md");
    let id = line
        .split_once("[id:: ")
        .and_then(|(_, rest)| rest.split_once(']'))
        .map(|(id, _)| id.to_owned())
        .expect("a tarefa ganhou um id");
    let running = load_running(h.vault.path()).unwrap().unwrap();
    assert_eq!(running.task.as_deref(), Some(id.as_str()));

    h.wait(90);
    let services = h.services();
    let now = h.now.borrow().clone();
    assert_eq!(h.cx.read(|cx| services.tracker.read(cx).elapsed(&now)), 90);
    // O sinal de vida avança enquanto conta.
    let alive = load_running(h.vault.path()).unwrap().unwrap().last_alive;
    assert!(alive.seconds_since(running.start) >= 30);
    assert!(
        h.fake.tray.borrow().items.iter().any(|item| {
            item.id == "time.stop_task" && item.label.contains("Escrever relatório")
        })
    );

    h.keys("s");
    assert!(load_running(h.vault.path()).unwrap().is_none());
    let sessions = h.sessions();
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].task.as_deref(), Some(id.as_str()));
    assert_eq!(sessions[0].end.seconds_since(sessions[0].start), 90);
    assert_eq!(h.cx.read(|cx| services.tracker.read(cx).total(&id)), 90);
}

#[gpui_kit::test]
fn undo_keeps_the_id_the_timer_gave_to_an_open_note(cx: &mut TestAppContext) {
    let mut h = open(
        cx,
        &[(
            "a.md",
            "- [ ] Escrever
",
        )],
    );
    let path = VaultPath::new("a.md").unwrap();
    let shell = h.shell.clone();
    h.cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.open_note(&path, false, window, cx));
    });
    settle(h.cx);
    h.keys("ctrl-home end");
    h.type_text(" o relatório");
    h.cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            let text = shell.read_note(&path, cx).unwrap();
            let task = scriba_features::tasks::parse_note(Path::new("a.md"), &text).remove(0);
            let key = TaskKey {
                path: path.clone(),
                line: task.line,
                raw: task.raw,
            };
            scriba_plugin_tracking::tracking::start_tracking(shell, &key, window, cx);
        });
    });
    settle(h.cx);
    let id = load_running(h.vault.path())
        .unwrap()
        .and_then(|running| running.task)
        .expect("contando");
    let field = format!(" [id:: {id}]");
    let read = |h: &mut Harness| {
        h.cx.update(|_, cx| shell.read(cx).read_note(&path, cx).unwrap())
    };
    assert_eq!(
        read(&mut h),
        format!(
            "- [ ] Escrever o relatório{field}
"
        )
    );

    // Mais desfazeres do que passos: o que foi digitado volta, o id fica.
    for _ in 0..6 {
        h.keys("ctrl-z");
    }
    assert_eq!(
        read(&mut h),
        format!(
            "- [ ] Escrever{field}
"
        )
    );
    h.keys("ctrl-shift-z ctrl-shift-z ctrl-shift-z");
    assert_eq!(
        read(&mut h),
        format!(
            "- [ ] Escrever o relatório{field}
"
        )
    );
}

/// Um vault com uma sessão de 20 min que ficou aberta, já com o diálogo.
fn left_open(cx: &mut TestAppContext) -> Harness<'_> {
    let vault = tempfile::tempdir().unwrap();
    write_notes(vault.path(), &[("a.md", "- [ ] Antiga [id:: t1]\n")]);
    let before = date(2026, 3, 11)
        .at(18, 0, 0, 0)
        .to_zoned(TimeZone::UTC)
        .unwrap();
    let mut old = RunningSession::start(Stamp::from_zoned(&before), Some("t1".into()));
    let alive = before
        .checked_add(jiff::SignedDuration::from_mins(20))
        .unwrap();
    old.heartbeat(Stamp::from_zoned(&alive));
    save_running(vault.path(), &old).unwrap();
    open_in(cx, vault, tempfile::tempdir().unwrap(), Settings::default())
}

#[gpui_kit::test]
fn the_unfinished_dialog_confirms_the_chosen_card(cx: &mut TestAppContext) {
    let mut h = left_open(cx);
    // Encerrar no último sinal já vem marcado: Enter grava os 20 min.
    h.keys("enter");
    let sessions = h.sessions();
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].end.seconds_since(sessions[0].start), 20 * 60);
    assert!(!h.cx.update(|window, cx| window.has_active_dialog(cx)));
}

#[gpui_kit::test]
fn the_arrows_move_between_the_unfinished_choices(cx: &mut TestAppContext) {
    let mut h = left_open(cx);
    // Encerrar, Continuar, Descartar: duas descidas chegam ao fim, e a
    // terceira para lá.
    h.keys("down down down");
    h.keys("enter");
    assert!(h.sessions().is_empty());
    assert!(load_running(h.vault.path()).unwrap().is_none());
}

#[gpui_kit::test]
fn discarding_an_unfinished_session_records_nothing(cx: &mut TestAppContext) {
    let mut h = left_open(cx);
    h.click("unfinished-discard");
    h.click("unfinished-confirm");
    assert!(h.sessions().is_empty());
    assert!(load_running(h.vault.path()).unwrap().is_none());
    assert!(!h.cx.update(|window, cx| window.has_active_dialog(cx)));
}

#[gpui_kit::test]
fn an_unfinished_session_is_asked_about_and_not_closed_at_now(cx: &mut TestAppContext) {
    let mut h = left_open(cx);
    let services = h.services();
    assert!(h.cx.update(|window, cx| window.has_active_dialog(cx)));
    assert!(h.cx.read(|cx| services.tracker.read(cx).unfinished().is_some()));
    assert!(h.sessions().is_empty());
    h.cx.update(|window, cx| {
        scriba_plugin_tracking::resolve_unfinished(
            scriba_plugin_tracking::tracking::Resume::Close,
            window,
            cx,
        );
    });
    settle(h.cx);
    let sessions = h.sessions();
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].end.seconds_since(sessions[0].start), 20 * 60);
    assert!(load_running(h.vault.path()).unwrap().is_none());
}

pub(crate) fn exclude_folder(h: &mut Harness<'_>, folder: &str) {
    let store = h.cx.read(|cx| h.shell.read(cx).store().clone());
    let folder = folder.to_owned();
    h.cx.update(|_, cx| {
        store.update(cx, |store, cx| {
            store.update_config(|config| config.excluded_folders = vec![folder], cx);
        });
    });
    settle(h.cx);
}

#[gpui_kit::test]
fn tasks_in_an_excluded_folder_leave_the_panel(cx: &mut TestAppContext) {
    let mut h = open(
        cx,
        &[
            ("casa.md", "- [ ] Fica\n"),
            ("privado/b.md", "- [ ] Some\n"),
        ],
    );
    assert_eq!(h.visible().len(), 2);
    exclude_folder(&mut h, "privado");
    assert_eq!(h.visible(), ["Fica"]);
    exclude_folder(&mut h, "outra");
    assert_eq!(h.visible().len(), 2);
}

#[gpui_kit::test]
fn a_task_stays_blocked_by_an_open_task_in_an_excluded_folder(cx: &mut TestAppContext) {
    let mut h = open(
        cx,
        &[
            ("casa.md", "- [ ] A [dependsOn:: x1]\n"),
            ("privado/b.md", "- [ ] X [id:: x1]\n"),
        ],
    );
    exclude_folder(&mut h, "privado");
    assert_eq!(h.visible(), ["A"]);
    let panel = h.panel();
    let blocked = h.cx.read(|cx| panel.read(cx).blocked_count());
    assert_eq!(blocked, 1);
}

#[gpui_kit::test]
fn alarms_in_an_excluded_folder_still_ring(cx: &mut TestAppContext) {
    let mut h = open(
        cx,
        &[(
            "privado/Remédio.md",
            "---\ntype: alarm\nstart: 2026-03-12 10:01\n---\n- [ ] Tarefa [id:: x1]\n",
        )],
    );
    exclude_folder(&mut h, "privado");
    let services = h.services();
    let (events, ids, tasks) = h.cx.read(|cx| {
        let scan = services.scan.read(cx);
        (
            event_facts::events(scan).count(),
            task_facts::ids(scan),
            task_facts::shown_tasks(scan).count(),
        )
    });
    assert_eq!((events, tasks), (1, 0));
    assert!(ids.contains("x1"));
    h.wait(65);
    assert_eq!(h.notifications().len(), 1);
}

#[gpui_kit::test]
fn hovering_a_task_opens_no_note_preview(cx: &mut TestAppContext) {
    // A lista já mostra a nota de cada tarefa; o canvas não tem prévia nela.
    let mut h = open(cx, &[("a.md", "intro\n- [ ] Regar\nfim\n")]);
    h.view(TASKS_VIEW);
    let row = h.bounds("task-1");
    h.cx.simulate_mouse_move(row.center(), None, Modifiers::none());
    settle(h.cx);
    h.cx.executor().advance_clock(Duration::from_millis(1000));
    settle(h.cx);
    let shell = h.shell.clone();
    assert!(!h.cx.read(|cx| shell.read(cx).preview_visible()));
}

#[gpui_kit::test]
fn putting_a_note_with_a_new_task_bumps_the_scan_revision(cx: &mut TestAppContext) {
    let mut h = open(cx, &[("casa.md", "- [ ] Fica\n")]);
    let scan = h.services().scan.clone();
    let before = h.cx.read(|cx| scan.read(cx).revision());
    h.cx.update(|_, cx| {
        scan.update(cx, |scan, cx| {
            let path = scriba_core::vault::VaultPath::new("casa.md").unwrap();
            scan.put(&path, "- [ ] Fica\n- [ ] Nova\n", cx);
        });
    });
    assert!(h.cx.read(|cx| scan.read(cx).revision()) > before);
}

#[gpui_kit::test]
fn a_filter_with_no_tasks_shows_no_count(cx: &mut TestAppContext) {
    let mut h = open(cx, &[("a.md", "- [ ] Só uma\n")]);
    let panel = h.panel();
    // todas, hoje, próximas, vencidas, sem data, feitas
    let badges = h.cx.read(|cx| panel.read(cx).filter_badges());
    assert_eq!(badges, [Some(1), None, None, None, Some(1), None]);
}

#[gpui_kit::test]
fn the_welcome_block_shows_only_in_a_vault_without_tasks(cx: &mut TestAppContext) {
    let mut h = open(cx, &[("a.md", "so texto\n")]);
    h.panel();
    settle(h.cx);
    assert!(h.cx.debug_bounds("tasks-empty-daily").is_some());
    assert!(h.cx.debug_bounds("tasks-empty-new").is_some());
    // Uma busca sem resultado num cofre sem tarefas não mostra as boas-vindas.
    h.click("task-field-search");
    h.type_text("zzz");
    settle(h.cx);
    assert!(h.cx.debug_bounds("tasks-empty-daily").is_none());

    let mut h = open(cx, &[("a.md", "- [ ] Só uma\n")]);
    h.panel();
    settle(h.cx);
    assert!(h.cx.debug_bounds("tasks-empty-daily").is_none());
    h.click("task-field-search");
    h.type_text("zzz");
    settle(h.cx);
    assert!(h.cx.debug_bounds("tasks-empty-daily").is_none());
}

#[gpui_kit::test]
fn each_tab_count_matches_the_tasks_it_lists(cx: &mut TestAppContext) {
    let note = "- [ ] Site [due:: 2026-03-20]\n  - [ ] Página inicial\n    - [ ] Página detalhe\n  \
                - [ ] Página de preços\n- [ ] Solta\n- [x] Feita\n  - [ ] Pendente da feita\n";
    let mut h = open(cx, &[("a.md", note)]);
    let panel = h.panel();
    let filters = [
        Filter::Open,
        Filter::Today,
        Filter::Upcoming,
        Filter::Overdue,
        Filter::NoDate,
        Filter::Done,
    ];
    let check = |h: &mut Harness<'_>, expected: [usize; 6]| {
        let counts = h.cx.read(|cx| panel.read(cx).counts());
        assert_eq!(counts, expected);
        for (index, filter) in filters.into_iter().enumerate() {
            h.cx.update(|_, cx| panel.update(cx, |panel, cx| panel.set_filter(filter, cx)));
            assert_eq!(h.visible().len(), counts[index], "{filter:?}");
        }
    };
    // As subtarefas sem data ficam com a mãe, até a neta; a da feita, não.
    check(&mut h, [6, 0, 4, 0, 2, 1]);
    // Numa busca sem a mãe, cada uma conta no próprio grupo.
    h.click("task-field-search");
    h.type_text("Página");
    settle(h.cx);
    check(&mut h, [3, 0, 0, 0, 3, 0]);
}
