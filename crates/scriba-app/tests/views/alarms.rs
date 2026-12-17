use super::*;

const NOTE: (&str, &str) = (
    "Eventos/Remédio.md",
    "---\ntype: alarm\nstart: 2026-03-12 10:01\n---\n",
);

fn pending(h: &mut Harness) -> usize {
    let services = h.services();
    let now = h.now.borrow().clone();
    h.cx.read(|cx| services.alarms.read(cx).pending(&now).len())
}

fn has(h: &mut Harness, selector: &'static str) -> bool {
    h.cx.debug_bounds(selector).is_some()
}

#[gpui_kit::test]
fn a_fired_alarm_shows_the_notice_in_the_window(cx: &mut TestAppContext) {
    let mut h = open(cx, &[NOTE]);
    assert!(!has(&mut h, "alarm-notice"));
    h.wait(65);
    for action in ["snooze5", "snooze10", "snooze15", "dismiss"] {
        assert!(has(
            &mut h,
            Box::leak(format!("alarm-notice-{action}").into_boxed_str())
        ));
    }
}

#[gpui_kit::test]
fn snoozing_ten_minutes_brings_the_alarm_back_later(cx: &mut TestAppContext) {
    let mut h = open(cx, &[NOTE]);
    h.wait(65);
    h.click("alarm-notice-snooze10");
    h.wait(1);
    assert_eq!(pending(&mut h), 0);
    assert!(!has(&mut h, "alarm-notice"));
    h.wait(9 * 60);
    assert_eq!(pending(&mut h), 0);
    h.wait(2 * 60);
    assert_eq!(pending(&mut h), 1);
    assert!(has(&mut h, "alarm-notice"));
}

#[gpui_kit::test]
fn dismissing_removes_the_alarm_and_the_notice(cx: &mut TestAppContext) {
    let mut h = open(cx, &[NOTE]);
    h.wait(65);
    h.click("alarm-notice-dismiss");
    h.wait(1);
    assert_eq!(pending(&mut h), 0);
    assert!(!has(&mut h, "alarm-notice"));
}

#[gpui_kit::test]
fn closing_the_notice_keeps_the_alarm_in_the_panel(cx: &mut TestAppContext) {
    let mut h = open(cx, &[NOTE]);
    h.wait(65);
    h.keys("escape");
    h.wait(1);
    assert!(!has(&mut h, "alarm-notice"));
    assert_eq!(pending(&mut h), 1);
}

#[gpui_kit::test]
fn a_finished_pomodoro_phase_shows_the_notice_without_snooze(cx: &mut TestAppContext) {
    let mut h = open(cx, &[("a.md", "- [ ] Focar [id:: f1]\n")]);
    let services = h.services();
    h.cx.update(|_, cx| {
        services.timers.update(cx, |timers, cx| {
            let mut config = timers.pomodoro().config();
            config.focus_minutes = 1;
            timers.configure(config, false, cx);
            timers.start(cx);
        });
    });
    settle(h.cx);
    h.wait(61);
    assert!(has(&mut h, "alarm-notice-pomodoro"));
    assert!(!has(&mut h, "alarm-notice-snooze10"));
}

#[gpui_kit::test]
fn handling_the_alarm_elsewhere_closes_the_notice(cx: &mut TestAppContext) {
    let mut h = open(cx, &[NOTE]);
    h.wait(65);
    assert!(has(&mut h, "alarm-notice"));
    let services = h.services();
    let now = h.now.borrow().clone();
    h.cx.update(|_, cx| {
        let key = services.alarms.read(cx).pending(&now)[0].key.clone();
        services
            .alarms
            .update(cx, |alarms, cx| alarms.dismiss(&key, cx));
    });
    h.wait(1);
    assert!(!has(&mut h, "alarm-notice"));
}

#[gpui_kit::test]
fn a_plain_toast_does_not_count_as_an_alarm_notice(cx: &mut TestAppContext) {
    let h = open(cx, &[NOTE]);
    h.cx.update(|window, cx| {
        window.push_notification(
            gpui_kit::component::notification::Notification::info("x"),
            cx,
        );
        assert!(!scriba_app::views::alarm_notice::is_open(cx));
    });
}
