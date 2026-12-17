//! Diálogo da sessão que ficou aberta (D16).

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::*;
use scriba_core::time::Stamp;

use super::alarms::when_label;
use super::tracking::Resume;
use super::{Services, host, notice, short_duration, task_title};
use crate::i18n::{t, tf};
use crate::theme::metrics::TextCaption as _;

/// Uma escolha do diálogo: o botão e o que ela grava.
struct Choice {
    id: &'static str,
    label: &'static str,
    effect: SharedString,
    resume: Resume,
}

/// Pergunta o que fazer com a sessão que ficou aberta: nunca se encerra no
/// horário de agora sem perguntar.
pub fn ask_unfinished(cx: &mut App) {
    let tracker = cx.global::<Services>().tracker.clone();
    let Some(running) = tracker.read(cx).unfinished().cloned() else {
        return;
    };
    let now = host::now(cx);
    let task = running
        .task
        .as_deref()
        .map(|id| task_title(cx, id).unwrap_or_else(|| id.to_owned()))
        .unwrap_or_else(|| t("report.none.task").to_string());
    let when = |stamp: Stamp| when_label(stamp.datetime(), &now);
    let (start, alive) = (when(running.start), when(running.last_alive));
    let spent = |until: Stamp| short_duration(until.seconds_since(running.start));
    let choices = vec![
        Choice {
            id: "close",
            label: "time.unfinished.close",
            effect: tf(
                "time.unfinished.close.effect",
                &[("duration", &spent(running.last_alive)), ("alive", &alive)],
            ),
            resume: Resume::Close,
        },
        Choice {
            id: "continue",
            label: "time.unfinished.continue",
            effect: tf(
                "time.unfinished.continue.effect",
                &[
                    ("start", &start),
                    ("duration", &spent(Stamp::from_zoned(&now))),
                ],
            ),
            resume: Resume::Continue,
        },
        Choice {
            id: "discard",
            label: "time.unfinished.discard",
            effect: t("time.unfinished.discard.effect"),
            resume: Resume::Discard,
        },
    ];
    let intro = tf(
        "time.unfinished.body",
        &[("task", &task), ("start", &start), ("alive", &alive)],
    );
    host::with_workspace(cx, |_, window, cx| {
        let (intro, choices) = (intro.clone(), choices);
        window.open_dialog(cx, move |dialog, _, _| {
            let (intro, rows) = (intro.clone(), choice_rows(&choices));
            dialog
                .title(t("time.unfinished.title"))
                .w(px(440.))
                .content(move |content, _, cx| {
                    let muted = cx.theme().muted_foreground;
                    content.child(
                        v_flex()
                            .gap_3()
                            .child(div().child(intro.clone()))
                            .children(rows.iter().map(|row| row(muted))),
                    )
                })
        });
    });
}

type Row = Box<dyn Fn(Hsla) -> Div>;

fn choice_rows(choices: &[Choice]) -> Vec<Row> {
    choices
        .iter()
        .map(|choice| {
            let (id, label, resume) = (choice.id, choice.label, choice.resume);
            let effect = choice.effect.clone();
            Box::new(move |muted: Hsla| {
                let button = Button::new(id)
                    .label(t(label))
                    .on_click(move |_, window, cx| {
                        resolve_unfinished(resume, window, cx);
                        window.close_dialog(cx);
                    });
                let button = match resume {
                    Resume::Close => button.primary(),
                    Resume::Discard => button.danger(),
                    Resume::Continue => button.outline(),
                };
                h_flex()
                    .gap_3()
                    .items_center()
                    .child(div().w(px(170.)).child(button))
                    .child(
                        div()
                            .flex_1()
                            .text_caption()
                            .text_color(muted)
                            .child(effect.clone()),
                    )
            }) as Row
        })
        .collect()
}

pub fn resolve_unfinished(choice: Resume, window: &mut Window, cx: &mut App) {
    let tracker = cx.global::<Services>().tracker.clone();
    let now = host::now(cx);
    if let Err(error) = tracker.update(cx, |tracker, cx| tracker.resolve(choice, &now, cx)) {
        notice(window, cx, error.key());
    }
}
