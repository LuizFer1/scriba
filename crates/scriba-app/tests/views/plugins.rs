//! As vistas com um plugin que elas usam desligado (GP4).

use super::*;
use scriba_app::plugins::{question, turn_off, turn_on};
use scriba_app::views::graph::Mode as GraphMode;
use scriba_features::time::timelog::{RunningSession, load_running, save_running};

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
