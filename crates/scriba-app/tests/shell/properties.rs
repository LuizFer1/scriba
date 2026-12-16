use gpui_kit::test::TestWindowExt as _;
use scriba_core::time::events::When;

use super::*;

const MEETING: &str =
    "---\ntype: event\nstart: 2026-03-12T09:00\nend: 2026-03-12T10:00\n---\n\ncorpo\n";

/// Os dias, no índice do vault, em que começa cada evento.
fn event_days(cx: &mut VisualTestContext) -> Vec<String> {
    cx.update(|_, cx| {
        let scan = cx.global::<Services>().scan.clone();
        scan.read(cx)
            .events()
            .map(|(_, event)| match event.start {
                When::Date(day) => day.to_string(),
                When::DateTime(at) => at.date().to_string(),
            })
            .collect()
    })
}

#[gpui_kit::test]
fn editing_the_start_of_an_event_note_moves_it_in_the_calendar(cx: &mut TestAppContext) {
    let dir = vault(&[("Eventos/Reunião.md", MEETING)]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "Eventos/Reunião.md");
    assert_eq!(event_days(cx), ["2026-03-12"]);

    click_text(&shell, cx, "corpo", Modifiers::none());
    let field = cx.debug_bounds("property-date-1").expect("campo start");
    cx.simulate_click(field.center(), Modifiers::none());
    settle(cx);
    cx.update(|window, cx| window.click("calendar-2026-03-10-0-1", cx));
    settle(cx);
    wait(cx, 5);

    let written = content(&dir, "Eventos/Reunião.md");
    assert_eq!(written, MEETING.replace("03-12T09", "03-10T09"));
    assert_eq!(event_days(cx), ["2026-03-10"]);
}
