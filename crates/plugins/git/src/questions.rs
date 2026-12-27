//! As perguntas em diálogo: o conflito de cada nota, o outro histórico, quem
//! assina e a resposta do Git. Só quem pediu a sincronização as vê abrir;
//! pedir de novo abre outra vez.

use std::path::{Path, PathBuf};

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::dialog::DialogTitle;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::radio::Radio;
use gpui_kit::component::{ActiveTheme as _, StyledExt as _, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_core::vault::conflict_name;
use scriba_shell::app::zoomed;
use scriba_shell::i18n::{t, tf};
use scriba_shell::plugins::Question;
use scriba_shell::theme::metrics::*;
use scriba_shell::ui::question::{self, button};
use scriba_shell::views::host;

use crate::diff_rows::{DiffRow, rows};
use crate::diff_view::{equal_row, line_row, name_of};
use crate::service::{self, Job};
use crate::{Choice, Conflict, GitError, Identity, Mode, Side, Stop, shared};

/// A largura das perguntas com campos ou opções.
const WIDTH: f32 = 520.;
/// A altura da diferença e da resposta, que rolam.
const SCROLLED: f32 = 240.;
/// Linhas da diferença mostradas na pergunta.
const DIFF_LINES: usize = 300;

/// Se o que parou a sincronização é uma pergunta.
pub(crate) fn asks(stop: &Stop) -> bool {
    matches!(
        stop,
        Stop::Conflicts(_) | Stop::OtherHistory | Stop::Error(GitError::Identity)
    )
}

/// Abre a pergunta do que parou a última sincronização.
pub(crate) fn ask(window: &mut Window, cx: &mut App) {
    let service = shared(cx);
    let service = service.read(cx);
    let (Some(vault), Some(stop)) = (service.vault(), service.stop()) else {
        return;
    };
    let (vault, mode) = (vault.to_owned(), service.answer_mode());
    match stop.clone() {
        Stop::Conflicts(conflicts) => conflict(vault, mode, conflicts, window, cx),
        Stop::OtherHistory => other_history(vault, window, cx),
        Stop::Error(GitError::Identity) => signer(vault, mode, window, cx),
        Stop::Error(_) => {}
    }
}

/// Sincroniza fazendo `job`, se o vault da pergunta ainda é o aberto.
fn answer(vault: &Path, mode: Mode, job: Job, cx: &mut App) {
    if shared(cx).read(cx).vault() != Some(vault) {
        return;
    }
    // Depois do clique que respondeu: dentro dele a janela já está em uso.
    cx.defer(move |cx| {
        host::with_workspace(cx, |workspace, window, cx| {
            service::run(workspace, mode, job, window, cx)
        });
    });
}

fn other_history(vault: PathBuf, window: &mut Window, cx: &mut App) {
    let question = Question {
        title: t("git.ask.join.title"),
        text: t("git.ask.join.text"),
        ok: t("git.ask.join"),
        strong: None,
    };
    let join = move |cx: &mut App| answer(&vault, Mode::JoinHistories, Job::Sync, cx);
    let clicked = join.clone();
    let focus = cx.focus_handle();
    let focused = focus.clone();
    let buttons = move |cx: &App| {
        let join = clicked.clone();
        let cancel = button("git-join-cancel", t("dialog.cancel"), cx)
            .ghost()
            .on_click(|_, window, cx| window.close_dialog(cx));
        let ok = button("git-join", t("git.ask.join"), cx)
            .primary()
            .font_semibold()
            .track_focus(&focus)
            .on_click(move |_, window, cx| {
                window.close_dialog(cx);
                join(cx);
            });
        vec![("git-join-cancel", cancel), ("git-join", ok)]
    };
    // A pergunta abre sozinha, no meio da digitação: o Enter só junta, e só
    // fecha, com o foco em "Juntar".
    let on_ok = move |window: &mut Window, cx: &mut App| {
        let chosen = focused.is_focused(window);
        if chosen {
            join(cx);
        }
        chosen
    };
    question::ask("git-ask-history", question, buttons, on_ok, window, cx);
}

/// Abre o diálogo com `body`; `on_ok` é o Enter e diz se o diálogo fecha.
fn open<V: Render>(
    body: Entity<V>,
    on_ok: impl Fn(&Entity<V>, &mut Window, &mut App) -> bool + Clone + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    window.open_dialog(cx, move |dialog, _, cx| {
        let (body, submitted, on_ok) = (body.clone(), body.clone(), on_ok.clone());
        dialog
            .w(zoomed(cx, WIDTH))
            .p(zoomed(cx, SPACE_5))
            .rounded(px(QUESTION_RADIUS))
            .bg(cx.theme().popover)
            .border_color(cx.theme().input)
            .close_button(false)
            .content(move |content, _, _| content.child(body.clone()))
            .on_ok(move |_, window, cx| on_ok(&submitted, window, cx))
    });
}

fn title(text: SharedString, cx: &App) -> DialogTitle {
    DialogTitle::new()
        .text_size(zoomed(cx, TEXT_HEADING))
        .line_height(relative(CANVAS_LINE_HEIGHT))
        .child(text)
}

fn paragraph(text: SharedString, cx: &App) -> Div {
    div()
        .text_size(zoomed(cx, TEXT_BODY))
        .line_height(relative(PLUGIN_OFF_LINE_HEIGHT))
        .text_color(cx.theme().secondary_foreground)
        .child(text)
}

/// Os botões, à direita.
fn footer(buttons: [(&'static str, Button); 2], cx: &App) -> Div {
    div()
        .h_flex()
        .justify_end()
        .gap(zoomed(cx, SPACE_2))
        .mt(zoomed(cx, SPACE_2))
        .children(
            buttons.map(|(id, button)| div().debug_selector(move || id.to_owned()).child(button)),
        )
}

/// O botão que fecha sem responder.
fn dismiss(id: &'static str, label: &str, cx: &App) -> (&'static str, Button) {
    let button = button(id, t(label), cx)
        .ghost()
        .on_click(|_, window, cx| window.close_dialog(cx));
    (id, button)
}

fn conflict(
    vault: PathBuf,
    mode: Mode,
    conflicts: Vec<Conflict>,
    window: &mut Window,
    cx: &mut App,
) {
    if conflicts.is_empty() {
        return;
    }
    let form = cx.new(|cx| ConflictForm {
        vault,
        mode,
        conflicts,
        choices: Vec::new(),
        chosen: Choice::Both,
        all: false,
        time: host::now(cx).strftime("%Y-%m-%d %H%M").to_string(),
        compared: None,
        comparing: None,
    });
    let on_ok = |form: &Entity<ConflictForm>, _: &mut Window, cx: &mut App| {
        form.update(cx, ConflictForm::next)
    };
    open(form, on_ok, window, cx);
}

/// Uma pergunta por nota; as respostas seguem juntas no fim.
struct ConflictForm {
    vault: PathBuf,
    mode: Mode,
    conflicts: Vec<Conflict>,
    choices: Vec<Choice>,
    chosen: Choice,
    /// A resposta vale para as que faltam.
    all: bool,
    time: String,
    /// A diferença entre os dois lados, se pedida.
    compared: Option<Vec<DiffRow>>,
    /// A leitura dela, largada ao responder.
    comparing: Option<Task<()>>,
}

impl ConflictForm {
    /// Guarda a resposta e passa à próxima nota; sem próxima, envia tudo e diz
    /// que o diálogo pode fechar.
    fn next(&mut self, cx: &mut Context<Self>) -> bool {
        // Um segundo clique, com o diálogo fechando.
        if self.choices.len() >= self.conflicts.len() {
            return false;
        }
        self.comparing = None;
        let count = match self.all {
            true => self.conflicts.len() - self.choices.len(),
            false => 1,
        };
        self.choices.extend(std::iter::repeat_n(self.chosen, count));
        if self.choices.len() < self.conflicts.len() {
            (self.chosen, self.compared) = (Choice::Both, None);
            cx.notify();
            return false;
        }
        let job = Job::Resolve {
            conflicts: self.conflicts.clone(),
            choices: self.choices.clone(),
            time: self.time.clone(),
        };
        let (vault, mode) = (self.vault.clone(), self.mode);
        answer(&vault, mode, job, cx);
        true
    }

    fn choose(&mut self, choice: Choice, cx: &mut Context<Self>) {
        self.chosen = choice;
        cx.notify();
    }

    fn compare(&mut self, cx: &mut Context<Self>) {
        if self.compared.take().is_some() {
            return cx.notify();
        }
        if self.comparing.is_some() {
            return;
        }
        let Some(Conflict {
            ours: Side::Text(ours),
            theirs: Side::Text(theirs),
            ..
        }) = self.conflicts.get(self.choices.len())
        else {
            return;
        };
        let (ours, theirs, asked) = (ours.clone(), theirs.clone(), self.choices.len());
        let Some((vault, find)) = shared(cx).update(cx, |service, cx| service.ready(cx)) else {
            return;
        };
        let read = cx.background_spawn(async move { find(&vault)?.git.compare(&ours, &theirs) });
        self.comparing = Some(cx.spawn(async move |this, cx| {
            let read = read.await;
            let _ = this.update(cx, |this, cx| {
                this.comparing = None;
                // A pergunta pode já ser a de outra nota.
                if let Ok(hunks) = read
                    && this.choices.len() == asked
                {
                    let mut compared = rows(&hunks);
                    compared.truncate(DIFF_LINES);
                    this.compared = Some(compared);
                    cx.notify();
                }
            });
        }));
    }

    fn option(
        &self,
        id: &'static str,
        choice: Choice,
        label: &str,
        hint: SharedString,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = cx.theme();
        let checked = self.chosen == choice;
        let border = if checked { theme.primary } else { theme.input };
        let radio = Radio::new(id)
            .label(t(label))
            .checked(checked)
            .child(
                div()
                    .text_size(zoomed(cx, TEXT_SMALL))
                    .text_color(theme.muted_foreground)
                    .child(hint),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.choose(choice, cx)));
        div()
            .id((id, 0usize))
            .on_click(cx.listener(move |this, _, _, cx| this.choose(choice, cx)))
            .cursor_pointer()
            .debug_selector(move || id.to_owned())
            .px(zoomed(cx, SPACE_3))
            .py(zoomed(cx, SPACE_3))
            .border_1()
            .border_color(border)
            .rounded(cx.theme().radius_lg)
            .child(radio)
    }

    fn options(&self, conflict: &Conflict, cx: &mut Context<Self>) -> Div {
        let note = &conflict.path;
        let deleted = conflict.ours == Side::Deleted || conflict.theirs == Side::Deleted;
        let both = match deleted {
            true => t("git.ask.both.one"),
            false => {
                let label = t("conflict.label");
                let copy = conflict_name(note.stem(), &label, &self.time, note.extension());
                let copy = copy
                    .rsplit_once('.')
                    .map_or(copy.as_str(), |(stem, _)| stem);
                tf("git.ask.both.copy", &[("name", copy)])
            }
        };
        div()
            .v_flex()
            .gap(zoomed(cx, SPACE_2))
            .child(self.option("git-choice-both", Choice::Both, "git.ask.both", both, cx))
            .child(self.option(
                "git-choice-ours",
                Choice::Ours,
                "git.ask.ours",
                t("git.ask.ours.hint"),
                cx,
            ))
            .child(self.option(
                "git-choice-theirs",
                Choice::Theirs,
                "git.ask.theirs",
                t("git.ask.theirs.hint"),
                cx,
            ))
    }

    fn difference(&self, cx: &App) -> Option<Stateful<Div>> {
        let compared = self.compared.as_ref()?;
        let lines = compared.iter().enumerate().map(|(index, row)| match row {
            DiffRow::Equal(count) => equal_row(*count, cx).into_any_element(),
            DiffRow::Line(line) => line_row(index, line, false, cx).into_any_element(),
        });
        Some(
            div()
                .id("git-ask-difference")
                .debug_selector(|| "git-ask-difference".to_owned())
                .max_h(zoomed(cx, SCROLLED))
                .overflow_y_scroll()
                .border_1()
                .border_color(cx.theme().input)
                .rounded(cx.theme().radius)
                .child(paragraph(t("git.ask.diff.sides"), cx).px(zoomed(cx, SPACE_2)))
                .children(lines),
        )
    }
}

impl Render for ConflictForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(conflict) = self.conflicts.get(self.choices.len()).cloned() else {
            return div();
        };
        let path = &conflict.path;
        let folder = path.parent().map(|folder| folder.to_string());
        let (text, comparable) = match (&conflict.ours, &conflict.theirs) {
            (Side::Deleted, _) | (_, Side::Deleted) => ("git.ask.deleted", false),
            (Side::Text(_), Side::Text(_)) => ("git.ask.same_line", true),
            _ => ("git.ask.binary", false),
        };
        let several = self.conflicts.len() - self.choices.len() > 1;
        let difference = match self.compared {
            Some(_) => "git.ask.diff.hide",
            None => "git.ask.diff",
        };
        let resolve = button("git-resolve", t("git.ask.resolve"), cx)
            .primary()
            .font_semibold()
            .on_click(cx.listener(|this, _, window, cx| {
                if this.next(cx) {
                    window.close_dialog(cx);
                }
            }));
        let later = dismiss("git-later", "git.ask.later", cx);
        div()
            .v_flex()
            .debug_selector(|| "git-ask-conflict".to_owned())
            .gap(zoomed(cx, SPACE_3))
            .child(title(tf("git.ask.title", &[("name", name_of(path))]), cx))
            .children(folder.map(|folder| {
                paragraph(tf("git.ask.folder", &[("folder", &folder)]), cx)
                    .debug_selector(|| "git-ask-folder".to_owned())
            }))
            .child(paragraph(t(text), cx))
            .child(self.options(&conflict, cx))
            .when(comparable, |this| {
                this.child(
                    div()
                        .id("git-ask-diff")
                        .debug_selector(|| "git-ask-diff".to_owned())
                        .cursor_pointer()
                        .text_color(cx.theme().link)
                        .child(t(difference))
                        .on_click(cx.listener(|this, _, _, cx| this.compare(cx))),
                )
            })
            .children(self.difference(cx))
            .when(several, |this| {
                let all = Checkbox::new("git-use-all")
                    .label(t("git.ask.use_all"))
                    .checked(self.all)
                    .on_click(cx.listener(|this, all: &bool, _, cx| {
                        this.all = *all;
                        cx.notify();
                    }));
                this.child(div().debug_selector(|| "git-use-all".to_owned()).child(all))
            })
            .child(footer([later, ("git-resolve", resolve)], cx))
    }
}

struct SignerForm {
    vault: PathBuf,
    mode: Mode,
    name: Entity<InputState>,
    email: Entity<InputState>,
}

impl SignerForm {
    /// Com os dois campos preenchidos, assina e sincroniza.
    fn submit(&self, cx: &mut App) -> bool {
        let value = |field: &Entity<InputState>| field.read(cx).value().trim().to_owned();
        let identity = Identity {
            name: value(&self.name),
            email: value(&self.email),
        };
        if identity.name.is_empty() || identity.email.is_empty() {
            return false;
        }
        let (vault, mode) = (self.vault.clone(), self.mode);
        answer(&vault, mode, Job::Sign(identity), cx);
        true
    }
}

fn signer(vault: PathBuf, mode: Mode, window: &mut Window, cx: &mut App) {
    let name = cx.new(|cx| InputState::new(window, cx));
    let email = cx.new(|cx| InputState::new(window, cx));
    let form = cx.new(|_| SignerForm {
        vault,
        mode,
        name: name.clone(),
        email,
    });
    let on_ok = |form: &Entity<SignerForm>, _: &mut Window, cx: &mut App| {
        form.update(cx, |form, cx| form.submit(cx))
    };
    open(form, on_ok, window, cx);
    name.update(cx, |input, cx| input.focus(window, cx));
}

impl Render for SignerForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let field = |label: &str, state: &Entity<InputState>, selector: &'static str| {
            div()
                .v_flex()
                .flex_1()
                .gap(zoomed(cx, SPACE_1))
                .debug_selector(move || selector.to_owned())
                .child(
                    div()
                        .text_size(zoomed(cx, TEXT_SMALL))
                        .text_color(cx.theme().secondary_foreground)
                        .child(t(label)),
                )
                .child(Input::new(state))
        };
        let fields = div()
            .h_flex()
            .gap(zoomed(cx, SPACE_3))
            .child(field("git.ask.name", &self.name, "git-signer-name"))
            .child(field("git.ask.email", &self.email, "git-signer-email"));
        let go = button("git-sign", t("git.ask.continue"), cx)
            .primary()
            .font_semibold()
            .on_click(cx.listener(|this, _, window, cx| {
                if this.submit(cx) {
                    window.close_dialog(cx);
                }
            }));
        let later = dismiss("git-later", "git.ask.later", cx);
        div()
            .v_flex()
            .debug_selector(|| "git-ask-signer".to_owned())
            .gap(zoomed(cx, SPACE_3))
            .child(title(t("git.ask.signer"), cx))
            .child(fields)
            .child(footer([later, ("git-sign", go)], cx))
    }
}

struct Response(SharedString);

/// Mostra o que o Git disse, com o botão de copiar.
pub(crate) fn response(message: SharedString, window: &mut Window, cx: &mut App) {
    let form = cx.new(|_| Response(message));
    open(form, |_, _, _| true, window, cx);
}

impl Render for Response {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let message = self.0.clone();
        let copy = button("git-copy", t("git.response.copy"), cx)
            .outline()
            .on_click(move |_, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(message.to_string()));
            });
        let close = dismiss("git-close", "git.response.close", cx);
        div()
            .v_flex()
            .debug_selector(|| "git-response".to_owned())
            .gap(zoomed(cx, SPACE_3))
            .child(title(t("git.response"), cx))
            .child(
                div()
                    .id("git-response-text")
                    .max_h(zoomed(cx, SCROLLED))
                    .overflow_y_scroll()
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_size(zoomed(cx, TEXT_SMALL))
                    .child(self.0.clone()),
            )
            .child(footer([("git-copy", copy), close], cx))
    }
}
