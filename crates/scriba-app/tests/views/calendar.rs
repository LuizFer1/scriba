use super::*;

const MEETING: &str = "---\ntype: event\nstart: 2026-03-12T09:00\nend: 2026-03-12T10:00\n\
                       location: Sala 2\nextra: [a, b]\n---\n# Pauta\n\ncorpo\n";

#[gpui_kit::test]
fn the_calendar_shows_events_alarms_and_dated_tasks(cx: &mut TestAppContext) {
    let mut h = open(
        cx,
        &[
            (
                "Eventos/Academia.md",
                "---\ntype: event\nstart: 2026-03-05T07:00\nrepeat: weekly\n---\n",
            ),
            (
                "Eventos/Remédio.md",
                "---\ntype: alarm\nstart: 2026-03-13T08:00\n---\n",
            ),
            (
                "a.md",
                "- [ ] Pagar [due:: 2026-03-12] [scheduled:: 2026-03-13]\n- [-] Fora [due:: 2026-03-12]\n",
            ),
        ],
    );
    // Os eventos antes das tarefas.
    assert_eq!(h.titles(12), ["Academia", "Pagar"]);
    assert_eq!(h.titles(13), ["Remédio", "Pagar"]);
    assert_eq!(h.titles(19), ["Academia"]);

    // Concluir pela caixa do calendário.
    h.click("cal-check-2026-03-12-1");
    assert!(
        h.read("a.md").starts_with("- [x] Pagar"),
        "{}",
        h.read("a.md")
    );
}

#[gpui_kit::test]
fn the_event_dialog_takes_the_keys_of_the_calendar_shortcuts(cx: &mut TestAppContext) {
    let mut h = open(cx, &[]);
    let calendar = h.calendar();
    let state = |h: &mut Harness| {
        h.cx.read(|cx| {
            let calendar = calendar.read(cx);
            (calendar.mode(), calendar.cursor())
        })
    };
    let before = state(&mut h);
    h.keys("n");
    h.type_text("tmwdno ");
    h.keys("left");
    h.type_text("x");
    h.keys("right up down");
    assert_eq!(state(&mut h), before);

    // Mesmo no mês, o evento novo começa com hora.
    h.click("event-start-time");
    h.keys("ctrl-a");
    h.type_text("1415");
    h.keys("left left");
    h.type_text(":");
    h.click("event-end-time");
    h.keys("ctrl-a");
    h.type_text("15:00");
    h.keys("enter");
    let note = h.read("Eventos/tmwdnox.md");
    assert!(note.contains("14:15") && note.contains("15:00"), "{note}");
    assert_eq!(state(&mut h), before);
}

#[gpui_kit::test]
fn a_typed_reminder_becomes_a_chip_before_the_event_is_created(cx: &mut TestAppContext) {
    let mut h = open(cx, &[]);
    // Sem a janela ativa o campo não recebe foco nem o perde.
    h.cx.update(|window, _| window.activate_window());
    h.calendar();
    h.keys("n");
    h.type_text("Consulta");
    // Enter no campo do lembrete só junta o lembrete.
    h.click("event-reminder-add");
    h.type_text("10");
    h.keys("enter");
    assert!(h.cx.debug_bounds("event-reminder-0").is_some());
    assert!(!h.vault.path().join("Eventos/Consulta.md").exists());
    // "Adicionar" de novo também junta, e o campo segue aberto.
    h.type_text("60");
    h.click("event-reminder-add");
    assert!(h.cx.debug_bounds("event-reminder-1").is_some());
    // Sair do campo, também.
    h.type_text("5");
    h.click("event-start-time");
    assert!(h.cx.debug_bounds("event-reminder-2").is_some());
    h.keys("enter");
    let note = h.read("Eventos/Consulta.md");
    assert!(note.contains("reminder: [5, 10, 60]"), "{note}");
}

#[gpui_kit::test]
fn a_click_or_a_drag_on_the_month_creates_an_event(cx: &mut TestAppContext) {
    let mut h = open(cx, &[]);
    h.calendar();
    h.click("cal-day-2026-03-20");
    h.type_text("Feriado");
    h.keys("enter");
    assert_eq!(
        h.read("Eventos/Feriado.md"),
        "---\ntype: event\nstart: 2026-03-20\n---\n"
    );
    assert_eq!(h.titles(20), ["Feriado"]);

    let from = h.bounds("cal-day-2026-03-25").center();
    let to = h.bounds("cal-day-2026-03-27").center();
    h.drag(from, to);
    h.type_text("Viagem");
    h.keys("enter");
    assert_eq!(
        h.read("Eventos/Viagem.md"),
        "---\ntype: event\nstart: 2026-03-25\nend: 2026-03-27\n---\n"
    );
    assert_eq!(h.titles(26), ["Viagem"]);

    // Escape desiste sem criar nada.
    h.click("cal-day-2026-03-02");
    h.type_text("Nada");
    h.keys("escape");
    assert!(!h.vault.path().join("Eventos/Nada.md").exists());
}

#[gpui_kit::test]
fn dragging_in_the_week_moves_and_resizes_keeping_the_note(cx: &mut TestAppContext) {
    let mut h = open(cx, &[("Eventos/Reunião.md", MEETING)]);
    h.calendar();
    h.keys("w");
    // Um dia adiante e uma hora e quinze depois.
    let grab = h.at(12, 9.5);
    let drop = h.at(13, 10.75);
    h.drag(grab, drop);
    assert_eq!(
        h.read("Eventos/Reunião.md"),
        MEETING
            .replace("start: 2026-03-12T09:00", "start: 2026-03-13T10:15")
            .replace("end: 2026-03-12T10:00", "end: 2026-03-13T11:15")
    );

    let bottom = h.bounds("cal-resize-end-2026-03-13-0").center();
    h.drag(bottom, point(bottom.x, bottom.y + px(56.)));
    assert!(
        h.read("Eventos/Reunião.md")
            .contains("end: 2026-03-13T12:15")
    );

    let top = h.bounds("cal-resize-start-2026-03-13-0").center();
    h.drag(top, point(top.x, top.y - px(22.)));
    let text = h.read("Eventos/Reunião.md");
    assert!(text.contains("start: 2026-03-13T09:45"), "{text}");
    assert!(text.contains("end: 2026-03-13T12:15"), "{text}");
}

#[gpui_kit::test]
fn a_time_range_dragged_in_the_week_becomes_a_new_event(cx: &mut TestAppContext) {
    let mut h = open(cx, &[]);
    h.calendar();
    h.keys("w");
    let from = h.at(12, 13.0);
    let to = h.at(12, 14.5);
    h.drag(from, to);
    h.type_text("Revisão");
    h.keys("enter");
    assert_eq!(
        h.read("Eventos/Revisão.md"),
        "---\ntype: event\nstart: 2026-03-12T13:00\nend: 2026-03-12T14:30\n---\n"
    );
}

#[gpui_kit::test]
fn the_keyboard_selects_moves_and_resizes(cx: &mut TestAppContext) {
    let mut h = open(
        cx,
        &[
            ("Eventos/Reunião.md", MEETING),
            ("a.md", "- [ ] Pagar [due:: 2026-03-12]\n"),
        ],
    );
    let calendar = h.calendar();
    // O evento vem antes da tarefa.
    h.keys("tab tab space");
    assert!(h.read("a.md").starts_with("- [x] Pagar"));
    h.keys("shift-tab alt-down alt-shift-down alt-shift-down");
    let text = h.read("Eventos/Reunião.md");
    assert!(text.contains("start: 2026-03-12T09:15"), "{text}");
    assert!(text.contains("end: 2026-03-12T10:45"), "{text}");
    h.keys("alt-right");
    assert!(
        h.read("Eventos/Reunião.md")
            .contains("start: 2026-03-13T09:15")
    );
    assert_eq!(
        h.cx.read(|cx| calendar.read(cx).cursor()),
        date(2026, 3, 13)
    );

    // Navegação.
    h.keys("pagedown");
    assert_eq!(
        h.cx.read(|cx| calendar.read(cx).cursor()),
        date(2026, 4, 13)
    );
    h.keys("t d right");
    assert_eq!(
        h.cx.read(|cx| calendar.read(cx).cursor()),
        date(2026, 3, 13)
    );
    assert_eq!(
        h.cx.read(|cx| calendar.read(cx).range()),
        (date(2026, 3, 13), date(2026, 3, 13))
    );
}

#[gpui_kit::test]
fn editing_a_series_says_so_and_can_rename_the_note(cx: &mut TestAppContext) {
    let note = "---\ntype: event\nstart: 2026-03-05T07:00\nrepeat: weekly\n---\ncorpo\n";
    let mut h = open(
        cx,
        &[
            ("Eventos/Academia.md", note),
            ("diario.md", "Ver [[Academia]].\n"),
        ],
    );
    h.calendar();
    // A ocorrência do dia 12 edita a série.
    h.click("cal-item-2026-03-12-0");
    assert!(h.cx.debug_bounds("event-series").is_some());
    h.keys("ctrl-a");
    h.type_text("Natação");
    h.keys("enter");
    assert!(!h.vault.path().join("Eventos/Academia.md").exists());
    // Nada mudou além do nome.
    assert_eq!(h.read("Eventos/Natação.md"), note);
    assert_eq!(h.read("diario.md"), "Ver [[Natação]].\n");
}

#[gpui_kit::test]
fn the_event_dialog_refuses_bad_times(cx: &mut TestAppContext) {
    let mut h = open(cx, &[("Eventos/Reunião.md", MEETING)]);
    h.calendar();
    h.click("cal-item-2026-03-12-0");
    h.click("event-end-time");
    h.keys("ctrl-a");
    h.type_text("08:00");
    h.keys("enter");
    assert!(h.cx.debug_bounds("event-error-end").is_some());
    assert_eq!(h.read("Eventos/Reunião.md"), MEETING);
}

#[gpui_kit::test]
fn week_start_comes_from_the_settings(cx: &mut TestAppContext) {
    let mut h = open(cx, &[]);
    let calendar = h.calendar();
    h.keys("w");
    assert_eq!(
        h.cx.read(|cx| calendar.read(cx).range()),
        (date(2026, 3, 9), date(2026, 3, 15))
    );
    h.click("cal-options");
    h.click("cal-sunday");
    assert_eq!(
        h.cx.read(|cx| calendar.read(cx).range()),
        (date(2026, 3, 8), date(2026, 3, 14))
    );
}

#[gpui_kit::test]
fn tasks_in_an_excluded_folder_leave_the_calendar_but_events_stay(cx: &mut TestAppContext) {
    let mut h = open(
        cx,
        &[
            ("a.md", "- [ ] Fica [due:: 2026-03-12]\n"),
            ("privado/b.md", "- [ ] Some [due:: 2026-03-12]\n"),
            (
                "privado/Reunião.md",
                "---\ntype: event\nstart: 2026-03-12T09:00\n---\n",
            ),
        ],
    );
    assert_eq!(h.titles(12), ["Reunião", "Fica", "Some"]);
    super::tasks::exclude_folder(&mut h, "privado");
    assert_eq!(h.titles(12), ["Reunião", "Fica"]);
}

#[gpui_kit::test]
fn only_open_tasks_past_their_due_date_are_overdue_on_every_chip(cx: &mut TestAppContext) {
    let mut h = open(
        cx,
        &[(
            "a.md",
            "- [ ] Atrasada [due:: 2026-03-10]\n- [x] Feita [due:: 2026-03-10]\n\
             - [ ] Agendada [scheduled:: 2026-03-10] [due:: 2026-03-20]\n",
        )],
    );
    let calendar = h.calendar();
    let overdue = |day: i8, cx: &mut VisualTestContext| -> Vec<(String, bool)> {
        cx.read(|cx| {
            calendar
                .read(cx)
                .items(date(2026, 3, day))
                .iter()
                .map(|item| (item.title.to_string(), item.overdue))
                .collect()
        })
    };
    let on_10 = overdue(10, &mut *h.cx);
    assert!(on_10.contains(&("Atrasada".to_owned(), true)), "{on_10:?}");
    assert!(on_10.contains(&("Feita".to_owned(), false)), "{on_10:?}");
    assert!(on_10.contains(&("Agendada".to_owned(), false)), "{on_10:?}");
    assert_eq!(overdue(20, &mut *h.cx), [("Agendada".to_owned(), false)]);
}
