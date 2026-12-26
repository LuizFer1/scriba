//! As vistas com um plugin que elas usam desligado (GP4).

use super::*;
use scriba_app::plugins::{turn_off, turn_on};
use scriba_app::views::graph::Mode as GraphMode;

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
