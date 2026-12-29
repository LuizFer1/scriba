use super::*;
use gpui_kit::Anchor;
use gpui_kit::component::ActiveTheme as _;
use scriba_plugin_calendar::event_dialog::{EventForm, Target, open_event_dialog};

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
    // O canto é dos alarmes: os outros avisos sobem enquanto há um.
    let place = |h: &mut Harness| h.cx.update(|_, cx| cx.theme().notification.placement);
    assert_eq!(place(&mut h), Anchor::TopRight);
    h.click("alarm-notice-dismiss");
    h.wait(1);
    assert_eq!(pending(&mut h), 0);
    assert!(!has(&mut h, "alarm-notice"));
    assert_eq!(place(&mut h), Anchor::BottomRight);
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
        assert!(!scriba_plugin_timers::alarm_notice::is_open(cx));
    });
}

fn open_new_alarm(h: &mut Harness) {
    h.cx.update(|window, cx| {
        scriba_plugin_timers::timers_panel::new_alarm_dialog(
            String::new(),
            Some(date(2026, 3, 20)),
            window,
            cx,
        );
    });
    settle(h.cx);
}

#[gpui_kit::test]
fn a_bad_time_is_shown_under_the_time_field_and_creates_nothing(cx: &mut TestAppContext) {
    let mut h = open(cx, &[]);
    open_new_alarm(&mut h);
    h.type_text("Ligar");
    // Foca a hora e troca por um valor impossível.
    h.keys("tab tab");
    h.keys("ctrl-a");
    h.type_text("25:00");
    h.keys("enter");
    assert!(has(&mut h, "alarm-error-time"));
    assert!(!has(&mut h, "alarm-error-date"));
    assert!(!h.vault.path().join("Eventos").exists());
    // Corrigir e criar.
    h.keys("ctrl-a");
    h.type_text("09:30");
    h.keys("enter");
    assert!(!has(&mut h, "alarm-error-time"));
    let text = h.read("Eventos/Ligar.md");
    assert!(text.contains("start: 2026-03-20T09:30"), "{text}");
}

#[gpui_kit::test]
fn a_bad_date_marks_the_date_and_the_name_hint_leaves_once_typed(cx: &mut TestAppContext) {
    let mut h = open(cx, &[]);
    open_new_alarm(&mut h);
    assert!(has(&mut h, "alarm-hint"));
    h.type_text("Ligar");
    assert!(!has(&mut h, "alarm-hint"));
    h.keys("tab");
    h.keys("ctrl-a");
    h.type_text("32/13/2026");
    h.keys("enter");
    assert!(has(&mut h, "alarm-error-date"));
    assert!(!h.vault.path().join("Eventos").exists());
}

fn open_edit(h: &mut Harness) -> Entity<EventForm> {
    let path = VaultPath::new("Eventos/Remédio.md").unwrap();
    let form =
        h.cx.update(|window, cx| open_event_dialog(Target::Existing(path), window, cx).unwrap());
    settle(h.cx);
    form
}

#[gpui_kit::test]
fn editing_an_alarm_marks_the_invalid_date_field(cx: &mut TestAppContext) {
    let mut h = open(cx, &[NOTE]);
    let form = open_edit(&mut h);
    h.cx.update(|window, cx| {
        form.update(cx, |form, cx| form.clear_start_date(window, cx));
    });
    h.keys("enter");
    assert!(has(&mut h, "event-error-start"));
    assert!(!has(&mut h, "event-error"));
    assert_eq!(
        h.cx.read(|cx| form.read(cx).error()),
        Some("calendar.form.error.start_date")
    );
}

#[gpui_kit::test]
fn a_recurring_alarm_warns_with_the_alarm_series_key(cx: &mut TestAppContext) {
    let mut h = open(
        cx,
        &[(
            "Eventos/Remédio.md",
            "---\ntype: alarm\nstart: 2026-03-12T10:01\nrepeat: daily\n---\n",
        )],
    );
    open_edit(&mut h);
    assert!(has(&mut h, "event-series-alarm"));
    assert!(!has(&mut h, "event-series"));
}

#[gpui_kit::test]
fn a_firing_alarm_rises_to_the_top_and_folds_the_pomodoro(cx: &mut TestAppContext) {
    let mut h = open(cx, &[NOTE]);
    h.view(TIMERS_VIEW);
    assert!(has(&mut h, "pomodoro-card"));
    assert!(!has(&mut h, "pomodoro-row"));
    h.wait(65);
    let top = |h: &mut Harness, selector| h.cx.debug_bounds(selector).unwrap().origin.y;
    assert!(top(&mut h, "alarm-card-0") < top(&mut h, "pomodoro-row"));
    assert!(!has(&mut h, "pomodoro-card"));
    // A seta abre o cartão inteiro de novo.
    h.click("pomodoro-expand");
    assert!(has(&mut h, "pomodoro-card"));
}

#[gpui_kit::test]
fn escape_without_a_notice_still_reaches_who_comes_next(cx: &mut TestAppContext) {
    let mut h = open(cx, &[("a.md", "x\n"), ("b.md", "y\n")]);
    let shell = h.shell.clone();
    h.cx.update(|window, cx| {
        let a = VaultPath::new("a.md").unwrap();
        let b = VaultPath::new("b.md").unwrap();
        shell.update(cx, |shell, cx| {
            shell.open_note(&a, false, window, cx);
            let link = Bounds::new(point(px(100.), px(100.)), gpui_kit::size(px(60.), px(16.)));
            shell.preview_note(&b, None, link, cx);
        });
    });
    settle(h.cx);
    h.cx.executor().advance_clock(Duration::from_millis(600));
    settle(h.cx);
    assert!(h.cx.read(|cx| shell.read(cx).preview_visible()));
    h.keys("escape");
    assert!(!h.cx.read(|cx| shell.read(cx).preview_visible()));
}
