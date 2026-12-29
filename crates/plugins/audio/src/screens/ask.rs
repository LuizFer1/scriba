//! Do clique em "Transcrever" até a fila: qual modelo, se a memória dá, e as
//! perguntas antes de perder uma transcrição em andamento.

use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme as _, StyledExt as _, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_core::vault::VaultPath;
use scriba_shell::app::zoomed;
use scriba_shell::i18n::{t, tf};
use scriba_shell::plugins::{Other, Question};
use scriba_shell::theme::metrics::{CHOICE_GAP, HELP_LINE_HEIGHT, SPACE_0P5, SPACE_3, TEXT_SMALL};
use scriba_shell::ui::question::{self, button};
use scriba_shell::workspace::Workspace;

use super::names::ask_names;
use super::parts::{cancel, choice, framed, heading};
use super::{separate, texts};
use crate::labels::audio_name;
use crate::speeches::speeches;
use crate::transcribe::{Desk, Library, Model, Queue, Request, Stage, State, choose};

/// Um áudio embutido na nota de uma aba em edição.
#[derive(Clone)]
pub(crate) struct Spot {
    pub workspace: WeakEntity<Workspace>,
    pub tab: u64,
    pub file: VaultPath,
    /// Onde a linha dele acaba no texto da nota.
    pub ends: usize,
}

impl Spot {
    fn request(&self, window: &Window, cx: &mut App) -> Option<Request> {
        let place = (&self.file, self.ends);
        let request = self.workspace.update(cx, |workspace, cx| {
            Request::new(workspace, self.tab, place, window, cx)
        });
        request.ok().flatten()
    }

    /// Se a transcrição de uma reunião já está abaixo dele.
    pub(crate) fn has_speeches(&self, cx: &App) -> bool {
        let below = self.workspace.read_with(cx, |workspace, _| {
            let note = workspace.tab(self.tab)?.note()?;
            Some(!speeches(note.document.text(), self.ends).is_empty())
        });
        below.ok().flatten().unwrap_or_default()
    }
}

/// O clique em "Transcrever", no tocador.
pub(crate) fn transcribe(spot: &Spot, window: &mut Window, cx: &mut App) {
    if let Some(request) = spot.request(window, cx) {
        ask(request, window, cx);
    }
}

/// O clique em "Quem falou", no tocador.
pub(crate) fn who_spoke(spot: &Spot, window: &mut Window, cx: &mut App) {
    if let Some(request) = spot.request(window, cx) {
        ask_names(request, window, cx);
    }
}

/// `audio.transcribe`: o áudio na linha do cursor.
pub(crate) fn transcribe_at_cursor(
    workspace: &mut Workspace,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    let found = workspace.active_tab_id().and_then(|tab| {
        let editor = workspace.active_editor(cx)?;
        let file = editor.read(cx).file_at_cursor()?;
        let path = file.path.filter(crate::blocks::is_audio)?;
        Request::new(workspace, tab, (&path, file.ends?), window, cx)
    });
    let Some(request) = found else {
        window.push_notification(Notification::warning(t("transcribe.needs_audio")), cx);
        return;
    };
    ask(request, window, cx);
}

/// Põe `request` na fila, ou antes pergunta o que falta saber.
fn ask(request: Request, window: &mut Window, cx: &mut App) {
    let Some(desk) = Desk::opened(cx) else {
        return;
    };
    if !desk.able {
        window.push_notification(Notification::warning(t("transcribe.no_avx2")), cx);
        return;
    }
    if desk.queue.read(cx).of(&request.audio).is_some() {
        return;
    }
    let library = desk.library.read(cx);
    let chosen = library.chosen(cx);
    match library.state(chosen) {
        State::Ready | State::Downloading { .. } | State::Checking => {
            check_memory(&desk, request, chosen, window, cx);
        }
        State::Missing { .. } | State::Failed(_) => {
            choose_model(desk, request, chosen, window, cx);
        }
    }
}

/// Avisa se o modelo pode não caber na memória; senão, segue.
fn check_memory(
    desk: &Desk,
    request: Request,
    model: &'static Model,
    window: &mut Window,
    cx: &mut App,
) {
    let own = desk.clone();
    let push = move |model: &'static Model, window: &mut Window, cx: &mut App| {
        separate::push(&own, request.clone(), model, window, cx);
    };
    let Some(free) = desk.short_of_memory(model, cx) else {
        push(model, window, cx);
        return;
    };
    let library = desk.library.read(cx);
    // O outro só ajuda se gasta menos e já está no computador.
    let lighter = library
        .models
        .iter()
        .find(|other| other.memory < model.memory && library.state(other) == State::Ready);
    let name = texts::of("name", model);
    // Cabe por pouco, ou nem isso.
    let (title, text) = match free < model.memory {
        true => ("transcribe.memory.title", "transcribe.memory.text"),
        false => ("transcribe.tight.title", "transcribe.tight.text"),
    };
    let args = [
        ("free", texts::at_most(free)),
        ("memory", texts::of("memory", model).to_string()),
    ];
    let args = args.each_ref().map(|(name, value)| (*name, value.as_str()));
    let question = Question {
        title: tf(title, &[("name", &name)]),
        text: tf(text, &args),
        ok: t("transcribe.memory.go_on"),
        strong: None,
        other: None,
    };
    let pushed = push.clone();
    let buttons = move |cx: &App| {
        let answer = |id, label, model: &'static Model| {
            let push = pushed.clone();
            let button = button(id, label, cx).on_click(move |_, window, cx| {
                window.close_dialog(cx);
                let push = push.clone();
                window.defer(cx, move |window, cx| push(model, window, cx));
            });
            (id, button)
        };
        let (id, go_on) = answer("transcribe-memory-ok", t("transcribe.memory.go_on"), model);
        let mut buttons = vec![cancel("transcribe-memory-cancel", cx)];
        match lighter {
            None => buttons.push((id, go_on.primary().font_semibold())),
            Some(lighter) => {
                buttons.push((id, go_on.outline().bg(cx.theme().popover)));
                let name = texts::of("name", lighter);
                let label = tf("transcribe.memory.lighter", &[("name", &name)]);
                let (id, lighter) = answer("transcribe-memory-lighter", label, lighter);
                buttons.push((id, lighter.primary().font_semibold()));
            }
        }
        buttons
    };
    let on_ok = move |window: &mut Window, cx: &mut App| {
        let push = push.clone();
        window.defer(cx, move |window, cx| {
            push(lighter.unwrap_or(model), window, cx)
        });
        true
    };
    question::ask("transcribe-memory", question, buttons, on_ok, window, cx);
}

/// A escolha entre os modelos, na primeira vez.
struct Choices {
    library: Entity<Library>,
    chosen: &'static Model,
    focus: [FocusHandle; 2],
}

impl Choices {
    fn choose(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.chosen = &self.library.read(cx).models[at];
        window.focus(&self.focus[at], cx);
        // O botão do diálogo muda com a escolha.
        window.refresh();
        cx.notify();
    }

    /// As setas passam de um para o outro, como em qualquer grupo de opções.
    fn step(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let at = match event.keystroke.key.as_str() {
            "up" | "left" => 0,
            "down" | "right" => 1,
            _ => return,
        };
        self.choose(at, window, cx);
        cx.stop_propagation();
    }
}

impl Render for Choices {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let models = self.library.read(cx).models;
        let border = cx.theme().border;
        let rows = models.iter().enumerate().map(|(at, model)| {
            let body = option_body(model, at == 0, cx);
            let on = self.chosen == model;
            let selector = format!("transcribe-choice-{}", model.id);
            choice(
                selector,
                texts::spoken(model),
                on,
                &self.focus[at],
                body,
                window,
                cx,
            )
            .px(zoomed(cx, CHOICE_GAP))
            .py(zoomed(cx, SPACE_3))
            .rounded_none()
            .when(at > 0, |this| this.border_t_1().border_color(border))
            .on_click(cx.listener(move |this, _, window, cx| this.choose(at, window, cx)))
        });
        let rows: Vec<_> = rows.collect();
        framed(cx)
            .id("transcribe-choices")
            .role(Role::RadioGroup)
            .on_key_down(cx.listener(|this, event, window, cx| this.step(event, window, cx)))
            .children(rows)
    }
}

/// O nome, o tamanho e, embaixo, o que o modelo gasta e erra.
fn option_body(model: &Model, recommended: bool, cx: &App) -> Div {
    let theme = cx.theme();
    let args = ["memory", "time", "errors"].map(|part| (part, texts::of(part, model)));
    let args = args.each_ref().map(|(name, value)| (*name, value.as_str()));
    let small = || div().text_size(zoomed(cx, TEXT_SMALL));
    div()
        .v_flex()
        .gap(zoomed(cx, SPACE_0P5))
        .child(
            heading(model, recommended, cx).child(
                small()
                    .ml_auto()
                    .text_color(theme.secondary_foreground)
                    .child(texts::size(model.bytes)),
            ),
        )
        .child(
            small()
                .line_height(relative(HELP_LINE_HEIGHT))
                .text_color(theme.muted_foreground)
                .child(tf("transcribe.choose.costs", &args)),
        )
}

fn choose_model(
    desk: Desk,
    request: Request,
    chosen: &'static Model,
    window: &mut Window,
    cx: &mut App,
) {
    let choices = cx.new(|cx| Choices {
        library: desk.library.clone(),
        chosen,
        focus: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
    });
    let question = Question {
        title: t("transcribe.choose.title"),
        text: t("transcribe.choose.text"),
        ok: t("transcribe.choose.ok"),
        strong: None,
        other: None,
    };
    let answered = choices.clone();
    // O próximo diálogo, se a memória pedir um, abre com este já fechado.
    let go = move |window: &mut Window, cx: &mut App| {
        let model = answered.read(cx).chosen;
        choose(model, cx);
        let (desk, request) = (desk.clone(), request.clone());
        window.defer(cx, move |window, cx| {
            check_memory(&desk, request, model, window, cx);
        });
    };
    let (clicked, shown) = (go.clone(), choices.clone());
    let buttons = move |cx: &App| {
        let choices = shown.read(cx);
        let ready = choices.library.read(cx).state(choices.chosen) == State::Ready;
        let label = match ready {
            true => t("transcribe.start"),
            false => t("transcribe.choose.ok"),
        };
        let go = clicked.clone();
        let ok = button("transcribe-choose-ok", label, cx)
            .primary()
            .font_semibold()
            .on_click(move |_, window, cx| {
                window.close_dialog(cx);
                go(window, cx);
            });
        vec![
            cancel("transcribe-choose-cancel", cx),
            ("transcribe-choose-ok", ok),
        ]
    };
    let on_ok = move |window: &mut Window, cx: &mut App| {
        go(window, cx);
        true
    };
    let middle = Some(choices.into());
    question::ask_with(
        "transcribe-choose",
        question,
        middle,
        buttons,
        on_ok,
        window,
        cx,
    );
}

/// Fechar o Scriba com uma transcrição por terminar.
pub(crate) fn before_exit(cx: &App) -> Option<Question> {
    ending("exit", cx)
}

/// Desligar o plugin com uma transcrição por terminar.
pub(crate) fn before_off(cx: &App) -> Option<Question> {
    ending("off", cx)
}

/// A pergunta antes de `what`, que dá nome aos textos dela.
fn ending(what: &str, cx: &App) -> Option<Question> {
    let desk = Desk::opened(cx)?;
    let queue = desk.queue.read(cx);
    let ticket = queue.unsaved()?;
    let say = |part: &str| t(&format!("transcribe.{what}.{part}"));
    let name = audio_name(&ticket.request.file);
    let strong = Some(name.clone().into());
    let copy = |main| Other {
        label: say("lost.copy"),
        first: |cx| with_queue(cx, Queue::copy_all),
        main,
    };
    if ticket.stage == Stage::Refused {
        return Some(Question {
            title: say("lost.title"),
            text: tf("transcribe.lost.text", &[("name", &name)]),
            ok: say("lost.ok"),
            strong,
            other: Some(copy(true)),
        });
    }
    let percent = format!("{}%", ticket.percent());
    let args = [("name", name.as_str()), ("percent", percent.as_str())];
    let mut text = tf("transcribe.exit.text", &args);
    let refused = queue.has_refused();
    if refused {
        text = format!("{text} {}", t("transcribe.lost.also")).into();
    }
    let keep = queue.has_text().then(|| Other {
        label: say("keep"),
        first: |cx| with_queue(cx, Queue::keep_all),
        main: false,
    });
    Some(Question {
        title: say("title"),
        text,
        ok: say("ok"),
        strong,
        other: keep.or_else(|| refused.then(|| copy(false))),
    })
}

fn with_queue(cx: &mut App, change: fn(&mut Queue, &mut Context<Queue>)) {
    if let Some(desk) = Desk::opened(cx) {
        desk.queue.update(cx, change);
    }
}
