//! Diálogo de um alarme novo: nome, data e hora, com cabeçalho e rodapé
//! próprios.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{ActiveTheme as _, StyledExt as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use jiff::civil::{Date, Time};
use std::cell::Cell;
use std::rc::Rc;

use crate::app::zoomed;
use crate::i18n::{t, tf};
use crate::theme::metrics::{
    ALARM_DIALOG_HEADER, ALARM_DIALOG_RADIUS, ALARM_DIALOG_WIDTH, ALARM_TIME_FIELD, DIALOG_FIELD,
    ICON_BUTTON, SPACE_1P5, SPACE_2, SPACE_2P5, STEPPER_HEIGHT, TEXT_BODY, TEXT_CAPTION,
    TEXT_SMALL,
};
use crate::views::alarms::create_alarm;
use crate::views::event_dialog::field_error;
use crate::views::{host, notice};
use crate::workspace::chrome::icon_button;
use crate::workspace::views::field;

/// Abre o diálogo de um alarme novo, já com título e dia se conhecidos.
pub fn new_alarm_dialog(title: String, date: Option<Date>, window: &mut Window, cx: &mut App) {
    let name = cx.new(|cx| InputState::new(window, cx).placeholder(t("alarm.new.name")));
    name.update(cx, |input, cx| {
        input.set_value(title, window, cx);
        input.focus(window, cx);
    });
    // A ajuda do nome só aparece com ele vazio.
    cx.subscribe(&name, |_, event: &InputEvent, cx| {
        if matches!(event, InputEvent::Change) {
            cx.refresh_windows();
        }
    })
    .detach();
    let now = host::now(cx);
    let format = t("alarm.new.date_format");
    let date = date.unwrap_or_else(|| now.date());
    let day = cx.new(|cx| InputState::new(window, cx));
    let shown = date.strftime(format.as_ref()).to_string();
    day.update(cx, |input, cx| input.set_value(shown, window, cx));
    // A próxima hora cheia, para o padrão não ficar no passado.
    let hour = format!("{:02}:00", (i32::from(now.hour()) + 1) % 24);
    let time = cx.new(|cx| InputState::new(window, cx).placeholder("HH:MM"));
    time.update(cx, |input, cx| input.set_value(hour, window, cx));

    // Qual campo está inválido: (data, hora).
    let invalid = Rc::new(Cell::new((false, false)));
    let submit = {
        let (name, day, time, invalid) = (name.clone(), day.clone(), time.clone(), invalid.clone());
        move |window: &mut Window, cx: &mut App| -> bool {
            let date = Date::strptime(format.as_ref(), day.read(cx).value().trim()).ok();
            let at = Time::strptime("%H:%M", time.read(cx).value().trim()).ok();
            let (Some(date), Some(at)) = (date, at) else {
                invalid.set((date.is_none(), at.is_none()));
                window.refresh();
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

    window.open_dialog(cx, move |dialog, _, cx| {
        let (name, day, time, invalid) = (name.clone(), day.clone(), time.clone(), invalid.clone());
        let confirm = submit.clone();
        let click = submit.clone();
        let theme = cx.theme();
        // Cabeçalho e rodapé são do conteúdo; a caixa do kit fica sem recuo.
        dialog
            .w(px(ALARM_DIALOG_WIDTH))
            .p_0()
            .close_button(false)
            .bg(theme.popover)
            .border_color(theme.input)
            .rounded(px(ALARM_DIALOG_RADIUS))
            .content(move |content, _, cx| {
                let click = click.clone();
                content.child(
                    v_flex()
                        .line_height(relative(1.4))
                        .child(header(cx))
                        .child(body(&name, &day, &time, invalid.get(), cx))
                        .child(
                            footer(cx).child(
                                footer_button(
                                    Button::new("alarm-create").primary(),
                                    "alarm.new.create",
                                    cx,
                                )
                                .px(zoomed(cx, 14.))
                                .font_semibold()
                                .on_click(move |_, window, cx| {
                                    if click(window, cx) {
                                        window.close_dialog(cx);
                                    }
                                }),
                            ),
                        ),
                )
            })
            .on_ok(move |_, window, cx| confirm(window, cx))
    });
}

fn header(cx: &App) -> Div {
    h_flex()
        .h(zoomed(cx, ALARM_DIALOG_HEADER))
        .pl(zoomed(cx, 18.))
        .pr(zoomed(cx, SPACE_2))
        .gap(zoomed(cx, SPACE_2))
        .child(
            div()
                .flex_1()
                .text_size(zoomed(cx, 16.))
                .font_semibold()
                .child(t("alarm.new.title")),
        )
        .child(
            icon_button("alarm-close", IconName::X, ICON_BUTTON, 16., false, cx)
                .tab_stop(false)
                .on_click(|_, window, cx| window.close_dialog(cx)),
        )
}

/// Nome, com a ajuda embaixo enquanto vazio; data e hora lado a lado, com um
/// só erro embaixo das duas.
fn body(
    name: &Entity<InputState>,
    day: &Entity<InputState>,
    time: &Entity<InputState>,
    (bad_date, bad_time): (bool, bool),
    cx: &App,
) -> Div {
    let invalid = bad_date || bad_time;
    let selector = if bad_date {
        "alarm-error-date"
    } else {
        "alarm-error-time"
    };
    let muted = cx.theme().muted_foreground;
    v_flex()
        .pt(px(2.))
        .px(zoomed(cx, 18.))
        .pb(zoomed(cx, 18.))
        .gap(zoomed(cx, 14.))
        .child(labelled("alarm.new.name", text_field(name, cx), cx).when(
            name.read(cx).value().trim().is_empty(),
            |field| {
                field.child(
                    div()
                        .debug_selector(|| "alarm-hint".into())
                        .text_size(zoomed(cx, TEXT_CAPTION))
                        .line_height(relative(1.45))
                        .text_color(muted)
                        .child(tf("alarm.new.hint", &[("name", &t("alarm.default_name"))])),
                )
            },
        ))
        .child(
            h_flex()
                .gap(zoomed(cx, SPACE_2P5))
                .items_start()
                .child(div().flex_1().min_w_0().child(labelled(
                    "alarm.new.date",
                    marked(
                        field(day, IconName::Calendar, DIALOG_FIELD, cx).bg(cx.theme().sidebar),
                        invalid,
                        cx,
                    ),
                    cx,
                )))
                .child(
                    div()
                        .w(zoomed(cx, ALARM_TIME_FIELD))
                        .flex_none()
                        .child(labelled(
                            "alarm.new.time",
                            marked(text_field(time, cx), invalid, cx),
                            cx,
                        )),
                ),
        )
        .when(invalid, |body| {
            body.child(field_error("alarm.new.error.when", selector, cx))
        })
}

/// O rótulo de 13 px acima do campo.
fn labelled(label: &str, input: impl IntoElement, cx: &App) -> Div {
    v_flex()
        .gap(zoomed(cx, SPACE_1P5))
        .child(
            div()
                .text_size(zoomed(cx, TEXT_SMALL))
                .text_color(cx.theme().secondary_foreground)
                .child(t(label)),
        )
        .child(input)
}

/// O campo com a borda danger quando a data ou a hora não valem.
fn marked(input: Input, invalid: bool, cx: &App) -> Input {
    input.when(invalid, |input| input.border_color(cx.theme().danger))
}

fn text_field(state: &Entity<InputState>, cx: &App) -> Input {
    Styled::h(Input::new(state), zoomed(cx, DIALOG_FIELD))
        .px(zoomed(cx, SPACE_2P5))
        .text_size(zoomed(cx, TEXT_BODY))
        .bg(cx.theme().sidebar)
}

/// O rodapé com a divisória e Cancelar; Criar vem por último.
fn footer(cx: &App) -> Div {
    let theme = cx.theme();
    h_flex()
        .px(zoomed(cx, 18.))
        .py(zoomed(cx, 12.))
        .gap(zoomed(cx, SPACE_2))
        .border_t_1()
        .border_color(theme.border)
        .bg(theme.sidebar)
        .rounded_b(px(ALARM_DIALOG_RADIUS))
        .child(div().flex_1())
        .child(
            footer_button(Button::new("alarm-cancel").ghost(), "tasks.cancel", cx)
                .text_color(theme.secondary_foreground)
                .on_click(|_, window, cx| window.close_dialog(cx)),
        )
}

/// Um botão de 32 px do rodapé.
fn footer_button(button: Button, label: &str, cx: &App) -> Button {
    button
        .h(zoomed(cx, STEPPER_HEIGHT))
        .px(zoomed(cx, SPACE_2P5))
        .text_size(zoomed(cx, TEXT_BODY))
        .child(t(label))
}
