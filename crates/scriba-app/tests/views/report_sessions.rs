use super::*;
use scriba_features::time::reports::Period;
use scriba_features::time::timelog::Kind;
use scriba_plugin_tracking::report_view::ReportView;

const LOG: &str = ".scriba/time/2026-03.md";

fn at(hour: i8, minute: i8) -> Stamp {
    let time = date(2026, 3, 12).at(hour, minute, 0, 0);
    Stamp::from_zoned(&time.to_zoned(TimeZone::UTC).unwrap())
}

fn seeded(cx: &mut TestAppContext) -> (Harness<'_>, Entity<ReportView>) {
    let vault = tempfile::tempdir().unwrap();
    write_notes(vault.path(), &[("a.md", "- [ ] Escrever [id:: e1]\n")]);
    let mut first = Session::new(at(9, 0), at(9, 30));
    first.task = Some("e1".into());
    first.kind = Kind::Stopwatch;
    append_session(vault.path(), &first).unwrap();
    append_session(vault.path(), &Session::new(at(11, 0), at(11, 45))).unwrap();
    let mut h = open_in(cx, vault, tempfile::tempdir().unwrap(), Settings::default());
    let slot: Rc<RefCell<Option<Entity<ReportView>>>> = Rc::default();
    let out = slot.clone();
    h.cx.update(|_, cx| {
        cx.observe_new::<ReportView>(move |_, _, cx| *out.borrow_mut() = Some(cx.entity()))
            .detach();
    });
    h.view(REPORT_VIEW);
    let report = slot.borrow().clone().unwrap();
    h.cx.update(|_, cx| report.update(cx, |report, cx| report.set_period(Period::Day, cx)));
    settle(h.cx);
    (h, report)
}

fn total(h: &mut Harness, report: &Entity<ReportView>) -> i64 {
    h.cx.read(|cx| report.read(cx).summary(cx).0)
}

fn type_in(h: &mut Harness, field: &'static str, text: &str) {
    h.click(field);
    h.keys("ctrl-a");
    h.type_text(text);
}

#[gpui_kit::test]
fn a_day_with_two_sessions_lists_both(cx: &mut TestAppContext) {
    let (h, _) = seeded(cx);
    assert!(h.cx.debug_bounds("report-session-0").is_some());
    assert!(h.cx.debug_bounds("report-session-1").is_some());
    assert!(h.cx.debug_bounds("report-session-2").is_none());
    assert!(h.cx.debug_bounds("report-session-panel").is_none());
}

#[gpui_kit::test]
fn correcting_the_end_rewrites_the_log_and_changes_the_total(cx: &mut TestAppContext) {
    let (mut h, report) = seeded(cx);
    assert_eq!(total(&mut h, &report), 75 * 60);
    h.click("report-session-edit-0");
    assert!(h.cx.debug_bounds("report-session-panel").is_some());
    type_in(&mut h, "report-session-end", "09:45");
    h.click("report-session-save");
    assert!(h.cx.debug_bounds("report-session-panel").is_none());
    assert!(h.read(LOG).contains("T09:45:00"), "{}", h.read(LOG));
    assert!(h.read(LOG).contains("T11:45:00"));
    assert_eq!(total(&mut h, &report), 90 * 60);
}

#[gpui_kit::test]
fn a_manual_session_is_added_and_listed(cx: &mut TestAppContext) {
    let (mut h, report) = seeded(cx);
    h.click("report-session-add");
    h.type_text("13:00");
    type_in(&mut h, "report-session-end", "13:20");
    h.click("report-session-save");
    assert!(h.cx.debug_bounds("report-session-2").is_some());
    assert!(h.read(LOG).contains("kind:: manual"));
    assert_eq!(total(&mut h, &report), 95 * 60);
}

#[gpui_kit::test]
fn an_end_before_the_start_shows_the_error_and_saves_nothing(cx: &mut TestAppContext) {
    let (mut h, _) = seeded(cx);
    let before = h.read(LOG);
    h.click("report-session-edit-0");
    type_in(&mut h, "report-session-end", "08:00");
    h.click("report-session-save");
    assert!(h.cx.debug_bounds("report-session-error-end").is_some());
    assert!(h.cx.debug_bounds("report-session-panel").is_some());
    assert_eq!(h.read(LOG), before);
    h.keys("escape");
    assert!(h.cx.debug_bounds("report-session-panel").is_none());
}

#[gpui_kit::test]
fn changing_the_period_closes_the_panel(cx: &mut TestAppContext) {
    let (mut h, report) = seeded(cx);
    h.click("report-session-edit-0");
    assert!(h.cx.debug_bounds("report-session-panel").is_some());
    h.cx.update(|_, cx| report.update(cx, |report, cx| report.set_period(Period::Week, cx)));
    h.cx.update(|_, cx| report.update(cx, |report, cx| report.set_period(Period::Day, cx)));
    settle(h.cx);
    assert!(h.cx.debug_bounds("report-session-panel").is_none());
}
