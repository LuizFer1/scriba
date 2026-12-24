//! Diálogo da sessão que ficou aberta (D16): três escolhas em cartões e um
//! "Confirmar". Encerrar no último sinal já vem marcado.

use std::ops::Range;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_features::time::Stamp;

use super::tracking::Resume;
use super::{Services, host, task_title};
use crate::app::zoomed;
use crate::i18n::{t, tf};
use crate::keycaps::keys;
use crate::theme::metrics::{
    DIALOG_HEADER, RADIUS_LG, RADIUS_XL, SPACE_0P5, SPACE_2, SPACE_2P5, SPACE_3, SPACE_5,
    STEPPER_HEIGHT, TEXT_BODY, TEXT_CAPTION, TEXT_HEADING, TEXT_LARGE, TEXT_SMALL,
    UNFINISHED_DIALOG_TOP, UNFINISHED_DIALOG_WIDTH, UNFINISHED_RADIO,
};
use crate::ui::notice::notice;
use crate::ui::time::short_duration;
use crate::ui::time::{when_at_label, when_label};

/// Uma escolha: o que ela grava, dito por extenso, e quanto tempo dá.
struct Choice {
    id: &'static str,
    label: &'static str,
    effect: SharedString,
    spent: Option<String>,
    resume: Resume,
}

struct UnfinishedForm {
    /// O `id` da tarefa; o título vem da varredura, que pode chegar depois.
    task: Option<String>,
    note: Option<SharedString>,
    intro: SharedString,
    /// As datas da frase de abertura, no tom do texto.
    dates: Vec<Range<usize>>,
    choices: Vec<Choice>,
    chosen: Resume,
    focus: FocusHandle,
}

/// Pergunta o que fazer com a sessão que ficou aberta: nunca se encerra no
/// horário de agora sem perguntar.
pub fn ask_unfinished(cx: &mut App) {
    let tracker = cx.global::<Services>().tracker.clone();
    let Some(running) = tracker.read(cx).unfinished().cloned() else {
        return;
    };
    let now = host::now(cx);
    let task = running.task.clone();
    let note = running.note.as_deref().map(|note| {
        note.trim_end_matches(".md")
            .replace(['/', '\\'], " / ")
            .into()
    });
    let when = |stamp: Stamp| when_label(stamp.datetime(), &now);
    let hour = |stamp: Stamp| stamp.datetime().strftime("%H:%M").to_string();
    let start = when(running.start);
    // A frase de abertura usa "ontem às 17:40"; a escolha, "ontem, 17:40".
    let at = |stamp: Stamp| when_at_label(stamp.datetime(), &now);
    let (since, alive) = (at(running.start), at(running.last_alive));
    let spent = |until: Stamp| short_duration(until.seconds_since(running.start));
    let choices = vec![
        Choice {
            id: "close",
            label: "time.unfinished.close",
            effect: tf(
                "time.unfinished.close.effect",
                &[
                    ("from", &hour(running.start)),
                    ("to", &hour(running.last_alive)),
                ],
            ),
            spent: Some(spent(running.last_alive)),
            resume: Resume::Close,
        },
        Choice {
            id: "continue",
            label: "time.unfinished.continue",
            effect: tf("time.unfinished.continue.effect", &[("start", &start)]),
            spent: Some(spent(Stamp::from_zoned(&now))),
            resume: Resume::Continue,
        },
        Choice {
            id: "discard",
            label: "time.unfinished.discard",
            effect: t("time.unfinished.discard.effect"),
            spent: None,
            resume: Resume::Discard,
        },
    ];
    let intro = tf(
        "time.unfinished.body",
        &[("start", &since), ("alive", &alive)],
    );
    let dates = ranges(&intro, [since.as_str(), alive.as_str()]);
    host::with_workspace(cx, move |_, window, cx| {
        let scan = cx.global::<Services>().scan.clone();
        let form = cx.new(|cx| {
            cx.observe(&scan, |_, _, cx| cx.notify()).detach();
            UnfinishedForm {
                task,
                note,
                intro,
                dates,
                choices,
                chosen: Resume::Close,
                focus: cx.focus_handle(),
            }
        });
        // O foco no formulário faz as setas trocarem a escolha.
        let focus = form.read(cx).focus.clone();
        window.open_dialog(cx, move |dialog, _, cx| {
            let (shown, submit) = (form.clone(), form.clone());
            let theme = cx.theme();
            // Cabeçalho, corpo e rodapé são do formulário; a caixa do kit fica
            // sem recuo e sem o botão de fechar, como no desenho.
            dialog
                .w(px(UNFINISHED_DIALOG_WIDTH))
                .margin_top(px(UNFINISHED_DIALOG_TOP))
                .p_0()
                .close_button(false)
                .bg(theme.popover)
                .border_color(theme.input)
                .rounded(px(RADIUS_XL))
                .content(move |content, _, _| content.child(shown.clone()))
                .on_ok(move |_, window, cx| {
                    let chosen = submit.read(cx).chosen;
                    resolve_unfinished(chosen, window, cx);
                    true
                })
        });
        window.focus(&focus, cx);
    });
}

/// Onde cada trecho aparece no texto, um depois do outro.
fn ranges<'a>(text: &str, parts: impl IntoIterator<Item = &'a str>) -> Vec<Range<usize>> {
    let mut from = 0;
    parts
        .into_iter()
        .filter_map(|part| {
            let at = from + text.get(from..)?.find(part)?;
            from = at + part.len();
            Some(at..from)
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

impl UnfinishedForm {
    /// Sobe ou desce uma escolha, parando nas pontas.
    fn step(&mut self, down: bool, cx: &mut Context<Self>) {
        let at = self
            .choices
            .iter()
            .position(|choice| choice.resume == self.chosen);
        let Some(at) = at else {
            return;
        };
        let next = if down {
            (at + 1).min(self.choices.len() - 1)
        } else {
            at.saturating_sub(1)
        };
        self.chosen = self.choices[next].resume;
        cx.notify();
    }

    fn task_title(&self, cx: &App) -> String {
        match &self.task {
            Some(id) => task_title(cx, id).unwrap_or_else(|| id.clone()),
            None => t("report.none.task").to_string(),
        }
    }

    /// O círculo de escolha: cheio com miolo quando marcado.
    fn radio(on: bool, cx: &App) -> Div {
        let theme = cx.theme();
        let size = zoomed(cx, UNFINISHED_RADIO);
        let circle = div()
            .flex_none()
            .size(size)
            .mt(zoomed(cx, SPACE_0P5))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center();
        if on {
            circle
                .bg(theme.ring)
                .child(div().size(zoomed(cx, 6.)).rounded_full().bg(theme.sidebar))
        } else {
            circle.border_1().border_color(theme.muted_foreground)
        }
    }

    fn render_choice(&self, choice: &Choice, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = cx.theme();
        let on = choice.resume == self.chosen;
        let (id, resume) = (choice.id, choice.resume);
        let title = if resume == Resume::Discard {
            theme.danger
        } else {
            theme.foreground
        };
        let ring = theme.ring;
        h_flex()
            .id(id)
            .debug_selector(move || format!("unfinished-{id}"))
            .items_start()
            .gap(zoomed(cx, SPACE_3))
            .px(zoomed(cx, 14.))
            .py(zoomed(cx, SPACE_3))
            .rounded(px(RADIUS_LG))
            .bg(theme.sidebar)
            .border_1()
            .border_color(if on { ring } else { theme.input })
            .when(on, |card| {
                card.shadow(vec![BoxShadow {
                    color: ring.opacity(0.16),
                    offset: point(px(0.), px(0.)),
                    blur_radius: px(0.),
                    spread_radius: px(2.),
                    inset: false,
                }])
            })
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.chosen = resume;
                cx.notify();
            }))
            .child(Self::radio(on, cx))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(SPACE_0P5))
                    .child(
                        div()
                            .text_size(zoomed(cx, TEXT_LARGE))
                            .text_color(title)
                            .when(on, |text| text.font_semibold())
                            .child(t(choice.label)),
                    )
                    .child(
                        div()
                            .text_size(zoomed(cx, TEXT_SMALL))
                            .line_height(relative(1.45))
                            .text_color(theme.secondary_foreground)
                            .child(choice.effect.clone()),
                    ),
            )
            .children(choice.spent.clone().map(|spent| {
                div()
                    .flex_none()
                    .text_size(zoomed(cx, TEXT_BODY))
                    .font_semibold()
                    .text_color(theme.foreground)
                    .child(spent)
            }))
    }

    fn render_intro(&self, cx: &App) -> Div {
        let theme = cx.theme();
        let style = HighlightStyle {
            color: Some(theme.foreground),
            ..HighlightStyle::default()
        };
        let highlights = self.dates.iter().map(|range| (range.clone(), style));
        div()
            .text_size(zoomed(cx, TEXT_BODY))
            .line_height(relative(1.55))
            .text_color(theme.secondary_foreground)
            .child(StyledText::new(self.intro.clone()).with_highlights(highlights))
    }
}

impl Render for UnfinishedForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let header = h_flex()
            .h(zoomed(cx, DIALOG_HEADER))
            .px(zoomed(cx, SPACE_5))
            .border_b_1()
            .border_color(theme.border)
            .text_size(zoomed(cx, TEXT_HEADING))
            .font_semibold()
            .child(t("time.unfinished.title"));
        let task = h_flex()
            .gap(zoomed(cx, SPACE_2P5))
            .text_size(zoomed(cx, TEXT_LARGE))
            .text_color(theme.foreground)
            .child(
                Icon::new(IconName::Timer)
                    .size(zoomed(cx, 16.))
                    .text_color(theme.secondary_foreground),
            )
            .child(div().font_semibold().child(self.task_title(cx)))
            .children(self.note.clone().map(|note| {
                div()
                    .text_size(zoomed(cx, TEXT_SMALL))
                    .text_color(theme.muted_foreground)
                    .child(note)
            }));
        let choices: Vec<_> = self
            .choices
            .iter()
            .map(|choice| self.render_choice(choice, cx))
            .collect();
        let body = v_flex()
            .p(zoomed(cx, SPACE_5))
            .gap(zoomed(cx, 14.))
            .child(task)
            .child(self.render_intro(cx))
            .child(v_flex().gap(zoomed(cx, SPACE_2)).children(choices));
        let footer = h_flex()
            .px(zoomed(cx, SPACE_5))
            .py(zoomed(cx, 14.))
            .gap(zoomed(cx, SPACE_2))
            .border_t_1()
            .border_color(theme.border)
            .child(
                div()
                    .flex_1()
                    .text_size(zoomed(cx, TEXT_CAPTION))
                    .text_color(theme.muted_foreground)
                    .child(t("time.unfinished.meanwhile")),
            )
            .child(
                div().debug_selector(|| "unfinished-confirm".into()).child(
                    Button::new("unfinished-confirm")
                        .primary()
                        .h(zoomed(cx, STEPPER_HEIGHT))
                        .px(zoomed(cx, 14.))
                        .text_size(zoomed(cx, TEXT_BODY))
                        .font_semibold()
                        .child(t("time.unfinished.confirm"))
                        .on_click(cx.listener(|this, _, window, cx| {
                            resolve_unfinished(this.chosen, window, cx);
                            window.close_dialog(cx);
                        })),
                ),
            )
            .child(keys(["Enter"], cx));
        v_flex()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                match event.keystroke.key.as_str() {
                    "up" => this.step(false, cx),
                    "down" => this.step(true, cx),
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .line_height(relative(1.4))
            .child(header)
            .child(body)
            .child(footer)
    }
}
