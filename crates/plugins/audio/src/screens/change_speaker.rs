//! `audio.change_speaker`: a fala do cursor é de outra pessoa, das que já estão
//! na transcrição ou de uma nova.

use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme as _, StyledExt as _, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_shell::app::zoomed;
use scriba_shell::editor::Anchor;
use scriba_shell::i18n::t;
use scriba_shell::plugins::Question;
use scriba_shell::theme::metrics::{
    CHOICE_GAP, PLUGIN_OFF_LINE_HEIGHT, RADIUS_MD, SETTINGS_CONTROL, SPACE_2P5, SPACE_3,
    SPEAKER_ROW, SPEAKER_ROW_Y, TEXT_BODY,
};
use scriba_shell::ui::question::{self, button};
use scriba_shell::workspace::Workspace;

use super::parts::{cancel, choice, framed};
use super::text_edit::edit;
use crate::labels::time;
use crate::speeches::{clean, speech_at, transcript_at, voices};

struct Change {
    workspace: WeakEntity<Workspace>,
    /// No que foi dito, que acompanha as edições.
    speech: Anchor,
    /// O tempo e o começo da fala.
    quote: SharedString,
    names: Vec<String>,
    /// Um de `names`, ou depois deles se é outra pessoa.
    chosen: usize,
    focus: Vec<FocusHandle>,
    other: Entity<InputState>,
}

pub(crate) fn change_speaker(
    workspace: &mut Workspace,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    let handle = cx.weak_entity();
    let found = workspace.active_editor(cx).and_then(|editor| {
        editor.update(cx, |editor, _| {
            let text = editor.text();
            let (speeches, at) = transcript_at(text, editor.cursor())?;
            let speech = &speeches[at];
            let said = &text[speech.said.clone()];
            let quote = format!("{} · {said}", time(speech.at)).into();
            let own = &text[speech.name.clone()];
            let people = voices(text, &speeches).into_iter().map(|one| one.name);
            let names: Vec<String> = people.collect();
            let chosen = names.iter().position(|name| name == own)?;
            let start = speech.said.start;
            Some((editor.anchor_at(start), quote, names, chosen))
        })
    });
    let Some((speech, quote, names, chosen)) = found else {
        window.push_notification(Notification::warning(t("speaker.needs_speech")), cx);
        return;
    };
    let other = cx.new(|cx| InputState::new(window, cx).placeholder(t("speaker.name")));
    let change = cx.new(|cx| Change {
        workspace: handle,
        speech,
        quote,
        focus: (0..=names.len())
            .map(|_| cx.focus_handle().tab_stop(true))
            .collect(),
        names,
        chosen,
        other,
    });
    ask(change, window, cx);
}

fn ask(change: Entity<Change>, window: &mut Window, cx: &mut App) {
    let question = Question {
        title: t("speaker.title"),
        text: SharedString::default(),
        ok: t("speaker.ok"),
        strong: None,
        other: None,
    };
    let save = {
        let change = change.clone();
        move |window: &mut Window, cx: &mut App| {
            change.update(cx, |change, cx| change.save(window, cx))
        }
    };
    let clicked = save.clone();
    let buttons = move |cx: &App| {
        let save = clicked.clone();
        let ok = button("speaker-ok", t("speaker.ok"), cx)
            .primary()
            .font_semibold()
            .on_click(move |_, window, cx| {
                if save(window, cx) {
                    window.close_dialog(cx);
                }
            });
        vec![cancel("speaker-cancel", cx), ("speaker-ok", ok)]
    };
    let middle = Some(change.clone().into());
    question::ask_with("speaker", question, middle, buttons, save, window, cx);
    change.update(cx, |change, cx| change.choose(change.chosen, window, cx));
}

impl Change {
    fn choose(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.chosen = at;
        if at == self.names.len() {
            self.other.update(cx, |other, cx| other.focus(window, cx));
        } else {
            window.focus(&self.focus[at], cx);
        }
        cx.notify();
    }

    /// As setas passam de um para o outro, como em qualquer grupo de opções.
    fn step(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let at = match event.keystroke.key.as_str() {
            "up" => self.chosen.saturating_sub(1),
            "down" => (self.chosen + 1).min(self.names.len()),
            _ => return,
        };
        self.choose(at, window, cx);
        cx.stop_propagation();
    }

    /// Troca o nome na fala. Diz se o diálogo pode fechar: outra pessoa precisa
    /// de um nome.
    fn save(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let known = self.names.get(self.chosen).cloned();
        let Some(name) = known.or_else(|| clean(&self.other.read(cx).value())) else {
            self.other.update(cx, |other, cx| other.focus(window, cx));
            return false;
        };
        let saved = self.workspace.update(cx, |workspace, cx| {
            let editor = workspace.active_editor(cx)?;
            let at = editor.read(cx).anchored(&self.speech)?;
            let change = |text: &str| {
                let speech = speech_at(text, at);
                speech
                    .map(|speech| (speech.name, name))
                    .into_iter()
                    .collect()
            };
            Some(edit(workspace, change, window, cx))
        });
        saved.ok().flatten().unwrap_or(true)
    }

    /// Uma pessoa, ou "Outra pessoa", com o campo do nome quando escolhida.
    fn option(&self, at: usize, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let on = self.chosen == at;
        let other = at == self.names.len();
        let (label, selector) = match self.names.get(at) {
            Some(name) => (name.clone().into(), format!("speaker-choice-{at}")),
            None => (t("speaker.other"), "speaker-other".to_owned()),
        };
        let body = div()
            .h_flex()
            .gap(zoomed(cx, SPACE_3))
            .text_size(zoomed(cx, TEXT_BODY))
            .child(div().min_w_0().child(label.clone()))
            .when(on && other, |this| {
                let field = Styled::h(Input::new(&self.other), zoomed(cx, SETTINGS_CONTROL))
                    .px(zoomed(cx, SPACE_2P5))
                    .rounded(px(RADIUS_MD))
                    .bg(cx.theme().background)
                    .text_size(zoomed(cx, TEXT_BODY));
                this.child(div().flex_1().min_w_0().child(field))
            });
        let border = cx.theme().border;
        choice(
            selector,
            (label, None),
            on,
            &self.focus[at],
            body,
            window,
            cx,
        )
        .min_h(zoomed(cx, SPEAKER_ROW))
        .px(zoomed(cx, CHOICE_GAP))
        .py(zoomed(cx, SPEAKER_ROW_Y))
        .rounded_none()
        .when(at > 0, |this| this.border_t_1().border_color(border))
        .on_click(cx.listener(move |this, _, window, cx| this.choose(at, window, cx)))
    }
}

impl Render for Change {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let shown = format!("speaker-quote-{}", self.quote);
        let quote = div()
            .debug_selector(move || shown)
            .border_l_2()
            .border_color(theme.input)
            .pl(zoomed(cx, SPACE_3))
            .text_size(zoomed(cx, TEXT_BODY))
            .line_height(relative(PLUGIN_OFF_LINE_HEIGHT))
            .text_color(theme.secondary_foreground)
            .child(
                div()
                    .line_clamp(2)
                    .text_ellipsis()
                    .child(self.quote.clone()),
            );
        let mut options = Vec::new();
        for at in 0..=self.names.len() {
            options.push(self.option(at, window, cx));
        }
        let options = framed(cx).child(
            div()
                .id("speaker-options")
                .role(Role::RadioGroup)
                .on_key_down(cx.listener(|this, event, window, cx| this.step(event, window, cx)))
                .v_flex()
                .children(options),
        );
        div()
            .v_flex()
            .gap(zoomed(cx, SPACE_3))
            .child(quote)
            .child(options)
    }
}
