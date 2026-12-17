//! Diálogo de um alarme novo.

use crate::theme::metrics::TextCaption as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::calendar::Date as PickerDate;
use gpui_kit::component::date_picker::{DatePicker, DatePickerState};
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{WindowExt as _, h_flex, v_flex};
use gpui_kit::*;
use jiff::civil::{Date, Time};

use crate::i18n::t;
use crate::views::alarms::create_alarm;
use crate::views::{host, notice};

/// Abre o diálogo de um alarme novo, já com título e dia se conhecidos.
pub fn new_alarm_dialog(title: String, date: Option<Date>, window: &mut Window, cx: &mut App) {
    let name = cx.new(|cx| InputState::new(window, cx));
    name.update(cx, |input, cx| {
        input.set_value(title, window, cx);
        input.focus(window, cx);
    });
    let now = host::now(cx);
    let day = cx.new(|cx| {
        DatePickerState::new(window, cx).date_format(t("alarm.new.date_format").as_ref())
    });
    let date = date.unwrap_or_else(|| now.date());
    day.update(cx, |day, cx| {
        day.set_date(PickerDate::Single(Some(host::to_picker(date))), window, cx)
    });
    // A próxima hora cheia, para o padrão não ficar no passado.
    let hour = format!("{:02}:00", (i32::from(now.hour()) + 1) % 24);
    let time = cx.new(|cx| InputState::new(window, cx).placeholder("HH:MM"));
    time.update(cx, |input, cx| input.set_value(hour, window, cx));

    let submit = {
        let (name, day, time) = (name.clone(), day.clone(), time.clone());
        move |window: &mut Window, cx: &mut App| -> bool {
            let date = match day.read(cx).date() {
                PickerDate::Single(date) | PickerDate::Range(date, _) => {
                    date.map(host::from_picker)
                }
            };
            let at = Time::strptime("%H:%M", time.read(cx).value().trim()).ok();
            let (Some(date), Some(at)) = (date, at) else {
                notice(window, cx, "alarm.new.invalid");
                return false;
            };
            let title = name.read(cx).value().to_string();
            let Some(workspace) = host::workspace(cx) else {
                return true;
            };
            let created = workspace.update(cx, |workspace, cx| {
                create_alarm(workspace, &title, date.to_datetime(at), window, cx)
            });
            match created {
                Ok(Ok(_)) => {
                    notice(window, cx, "alarm.new.created");
                    true
                }
                _ => {
                    notice(window, cx, "alarm.new.failed");
                    false
                }
            }
        }
    };

    window.open_dialog(cx, move |dialog, _, _| {
        let (name, day, time) = (name.clone(), day.clone(), time.clone());
        let confirm = submit.clone();
        let click = submit.clone();
        dialog
            .title(t("alarm.new.title"))
            .w(px(360.))
            .content(move |content, _, _| {
                content.child(
                    v_flex()
                        .gap_3()
                        .child(field("alarm.new.name", Input::new(&name)))
                        .child(
                            h_flex()
                                .gap_2()
                                .child(
                                    div()
                                        .flex_1()
                                        .child(field("alarm.new.date", DatePicker::new(&day))),
                                )
                                .child(
                                    div()
                                        .w(px(90.))
                                        .child(field("alarm.new.time", Input::new(&time))),
                                ),
                        ),
                )
            })
            .footer(
                DialogFooter::new()
                    .child(
                        Button::new("alarm-cancel")
                            .label(t("tasks.cancel"))
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("alarm-create")
                            .primary()
                            .label(t("alarm.new.create"))
                            .on_click(move |_, window, cx| {
                                if click(window, cx) {
                                    window.close_dialog(cx);
                                }
                            }),
                    ),
            )
            .on_ok(move |_, window, cx| confirm(window, cx))
    });
}

/// Um campo com o rÃ³tulo acima.
fn field(label: &str, input: impl IntoElement) -> Div {
    v_flex()
        .gap_1()
        .child(div().text_caption().child(t(label)))
        .child(input)
}
