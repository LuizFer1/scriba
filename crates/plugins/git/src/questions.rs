//! As perguntas em diálogo: o conflito de cada nota, o outro histórico, quem
//! assina e a resposta do Git. Só quem pediu a sincronização as vê abrir;
//! pedir de novo abre outra vez.

use std::path::{Path, PathBuf};

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::dialog::DialogTitle;
use gpui_kit::component::{ActiveTheme as _, StyledExt as _, ThemeStyled as _, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_core::vault::{VaultPath, conflict_name};
use scriba_shell::app::zoomed;
use scriba_shell::i18n::{t, tf};
use scriba_shell::plugins::Question;
use scriba_shell::theme::metrics::*;
use scriba_shell::ui::question::{self, button};
use scriba_shell::views::header::labeled;
use scriba_shell::views::host;
use scriba_shell::workspace::chrome::radio;
use scriba_shell::workspace::file_kinds::file_kinds;

use crate::diff_rows::{DiffRow, cut, rows};
use crate::diff_view::{equal_row, line_row, name_of};
use crate::forms::signer;
use crate::service::{self, Job};
use crate::summary::counted;
use crate::{Choice, Conflict, GitError, Mode, Side, Stop, shared};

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
        Stop::Error(GitError::Identity) => signer(vault, Some(mode), None, window, cx),
        Stop::Error(_) => {}
    }
}

/// Sincroniza fazendo `job`, se o vault da pergunta ainda é o aberto.
pub(crate) fn answer(vault: &Path, mode: Mode, job: Job, cx: &mut App) {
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
        other: None,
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
pub(crate) fn open<V: Render>(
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

pub(crate) fn title(text: SharedString, cx: &App) -> DialogTitle {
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
pub(crate) fn footer(buttons: [(&'static str, Button); 2], cx: &App) -> Div {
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
pub(crate) fn dismiss(id: &'static str, label: &str, cx: &App) -> (&'static str, Button) {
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
    let Some(first) = conflicts.first() else {
        return;
    };
    let chosen = offered(first)[0];
    let form = cx.new(|cx| ConflictForm {
        vault,
        mode,
        conflicts,
        choices: Vec::new(),
        chosen,
        all: false,
        rest: None,
        focus: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
        time: host::now(cx).strftime("%Y-%m-%d %H%M").to_string(),
        compared: None,
        comparing: None,
    });
    let on_ok = |form: &Entity<ConflictForm>, window: &mut Window, cx: &mut App| {
        form.update(cx, |form, cx| form.next(window, cx))
    };
    open(form, on_ok, window, cx);
}

/// As respostas para `conflict`; a primeira já vem escolhida e nunca apaga.
/// Com um lado apagado, não há duas versões para guardar.
fn offered(conflict: &Conflict) -> &'static [Choice] {
    match (&conflict.ours, &conflict.theirs) {
        (Side::Deleted, _) => &[Choice::Theirs, Choice::Ours],
        (_, Side::Deleted) => &[Choice::Ours, Choice::Theirs],
        _ => &[Choice::Both, Choice::Ours, Choice::Theirs],
    }
}

fn one_deleted(conflict: &Conflict) -> bool {
    conflict.ours == Side::Deleted || conflict.theirs == Side::Deleted
}

/// Se `choice` apaga um arquivo que o outro lado mudou.
fn deletes(conflict: &Conflict, choice: Choice) -> bool {
    match choice {
        Choice::Both => false,
        Choice::Ours => conflict.ours == Side::Deleted,
        Choice::Theirs => conflict.theirs == Side::Deleted,
    }
}

/// Uma pergunta por nota; as respostas seguem juntas no fim.
struct ConflictForm {
    vault: PathBuf,
    mode: Mode,
    conflicts: Vec<Conflict>,
    choices: Vec<Choice>,
    chosen: Choice,
    /// A resposta de agora valerá para as que faltam.
    all: bool,
    /// A que vale para as que faltam. O que ela apagaria ainda é perguntado.
    rest: Option<Choice>,
    /// O foco de cada opção, na ordem de `Choice`.
    focus: [FocusHandle; 3],
    time: String,
    /// A diferença entre os dois lados, se pedida, e quantas linhas dela ficaram
    /// de fora.
    compared: Option<(Vec<DiffRow>, usize)>,
    /// A leitura dela, largada ao responder.
    comparing: Option<Task<()>>,
}

impl ConflictForm {
    /// Guarda a resposta e passa à próxima nota; sem próxima, envia tudo e diz
    /// que o diálogo pode fechar.
    fn next(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        // Um segundo clique, com o diálogo fechando.
        if self.choices.len() >= self.conflicts.len() {
            return false;
        }
        self.comparing = None;
        self.choices.push(self.chosen);
        if self.all && self.rest.is_none() {
            self.rest = Some(self.chosen);
        }
        if let Some(rest) = self.rest {
            let left = self.conflicts[self.choices.len()..].iter();
            let same = left.take_while(|conflict| !deletes(conflict, rest)).count();
            self.choices.extend(std::iter::repeat_n(rest, same));
        }
        if let Some(conflict) = self.conflicts.get(self.choices.len()) {
            let first = offered(conflict)[0];
            self.compared = None;
            self.choose(first, window, cx);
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

    fn choose(&mut self, choice: Choice, window: &mut Window, cx: &mut Context<Self>) {
        self.chosen = choice;
        self.focus[choice as usize].focus(window, cx);
        cx.notify();
    }

    /// As setas passam à opção vizinha.
    fn step(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(conflict) = self.conflicts.get(self.choices.len()) else {
            return;
        };
        let choices = offered(conflict);
        let at = choices.iter().position(|choice| *choice == self.chosen);
        let at = at.unwrap_or_default();
        let next = match event.keystroke.key.as_str() {
            "up" => at.saturating_sub(1),
            "down" => (at + 1).min(choices.len() - 1),
            _ => return,
        };
        self.choose(choices[next], window, cx);
        cx.stop_propagation();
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
                    let left_out = cut(&mut compared, DIFF_LINES);
                    this.compared = Some((compared, left_out));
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
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = cx.theme();
        let checked = self.chosen == choice;
        let focus = &self.focus[choice as usize];
        let ring = focus.is_focused(window) && window.last_input_was_keyboard();
        let texts = div()
            .flex_1()
            .min_w_0()
            .line_height(relative(CANVAS_LINE_HEIGHT))
            .child(div().text_size(zoomed(cx, TEXT_BODY)).child(t(label)))
            .child(
                div()
                    .text_size(zoomed(cx, TEXT_SMALL))
                    .text_color(theme.muted_foreground)
                    .child(hint.clone()),
            );
        div()
            .id(id)
            .debug_selector(move || id.to_owned())
            .role(Role::RadioButton)
            .aria_toggled(if checked {
                Toggled::True
            } else {
                Toggled::False
            })
            .aria_label(t(label))
            .aria_description(hint)
            .track_focus(focus)
            .cursor_pointer()
            .flex()
            .gap(zoomed(cx, SPACE_3))
            .px(zoomed(cx, CHOICE_GAP))
            .py(zoomed(cx, SPACE_3))
            .border_1()
            .border_color(if checked { theme.ring } else { theme.input })
            .rounded(theme.radius_lg)
            .child(radio(checked, THEME_RADIO, cx).mt(zoomed(cx, SPACE_0P5)))
            .child(texts)
            .when(ring, |this| this.focus_ring_style(window, cx))
            .on_click(cx.listener(move |this, _, window, cx| this.choose(choice, window, cx)))
    }

    /// Onde fica cada versão ao guardar as duas. Só a nota é dita sem a extensão.
    fn copied(&self, path: &VaultPath, cx: &App) -> SharedString {
        let label = t("conflict.label");
        let (stem, extension) = path.split_name(&file_kinds(cx).extensions());
        let (key, extension) = match path.is_note() {
            true => ("git.ask.both.copy", None),
            false => ("git.ask.both.file", extension),
        };
        let name = conflict_name(stem, &label, &self.time, extension);
        tf(key, &[("name", &name)])
    }

    /// O que acontece com o arquivo se `choice` é a resposta.
    fn hint(&self, conflict: &Conflict, choice: Choice, cx: &App) -> SharedString {
        match (&conflict.ours, &conflict.theirs, choice) {
            _ if deletes(conflict, choice) => t("git.ask.deleted.gone"),
            (Side::Deleted, ..) => t("git.ask.deleted.theirs"),
            (_, Side::Deleted, _) => t("git.ask.deleted.ours"),
            (.., Choice::Both) => self.copied(&conflict.path, cx),
            (.., Choice::Ours) => t("git.ask.ours.hint"),
            (.., Choice::Theirs) => t("git.ask.theirs.hint"),
        }
    }

    fn options(
        &self,
        conflict: &Conflict,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let options = offered(conflict).iter().map(|choice| {
            let (id, label) = match choice {
                Choice::Both => ("git-choice-both", "git.ask.both"),
                Choice::Ours => ("git-choice-ours", "git.ask.ours"),
                Choice::Theirs => ("git-choice-theirs", "git.ask.theirs"),
            };
            let label = match one_deleted(conflict) {
                true if deletes(conflict, *choice) => "git.ask.delete",
                true => "git.ask.keep",
                false => label,
            };
            let hint = self.hint(conflict, *choice, cx);
            self.option(id, *choice, label, hint, window, cx)
        });
        let options: Vec<_> = options.collect();
        div()
            .id("git-choices")
            .role(Role::RadioGroup)
            .on_key_down(cx.listener(|this, event, window, cx| this.step(event, window, cx)))
            .v_flex()
            .gap(zoomed(cx, SPACE_2))
            .children(options)
    }

    fn difference(&self, cx: &App) -> Option<Stateful<Div>> {
        let (compared, left_out) = self.compared.as_ref()?;
        let note = |text, cx| {
            paragraph(text, cx)
                .px(zoomed(cx, 20.))
                .py(zoomed(cx, SPACE_2))
        };
        let left_out = (*left_out > 0).then(|| {
            let text = counted("git.ask.diff.left_out", *left_out);
            note(text.into(), cx).debug_selector(|| "git-ask-left-out".to_owned())
        });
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
                .child(note(t("git.ask.diff.sides"), cx))
                .children(lines)
                .children(left_out),
        )
    }
}

impl Render for ConflictForm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(conflict) = self.conflicts.get(self.choices.len()).cloned() else {
            return div();
        };
        let path = &conflict.path;
        let folder = path.parent().map(|folder| folder.to_string());
        let (heading, text, comparable) = match (&conflict.ours, &conflict.theirs) {
            (Side::Deleted, _) => ("git.ask.deleted.here", "git.ask.deleted", false),
            (_, Side::Deleted) => ("git.ask.deleted.there", "git.ask.deleted", false),
            (Side::Text(_), Side::Text(_)) => ("git.ask.title", "git.ask.same_line", true),
            _ => ("git.ask.title", "git.ask.binary", false),
        };
        // A resposta sobre um arquivo apagado só vale para ele.
        let several = !one_deleted(&conflict) && self.conflicts.len() - self.choices.len() > 1;
        let difference = match self.compared {
            Some(_) => "git.ask.diff.hide",
            None => "git.ask.diff",
        };
        let resolve = button("git-resolve", t("git.ask.resolve"), cx)
            .primary()
            .font_semibold()
            .on_click(cx.listener(|this, _, window, cx| {
                if this.next(window, cx) {
                    window.close_dialog(cx);
                }
            }));
        let later = dismiss("git-later", "git.ask.later", cx);
        div()
            .v_flex()
            .debug_selector(|| "git-ask-conflict".to_owned())
            .gap(zoomed(cx, SPACE_3))
            .child(title(tf(heading, &[("name", name_of(path))]), cx))
            .children(folder.map(|folder| {
                paragraph(tf("git.ask.folder", &[("folder", &folder)]), cx)
                    .debug_selector(|| "git-ask-folder".to_owned())
            }))
            .child(paragraph(t(text), cx))
            .child(self.options(&conflict, window, cx))
            .when(comparable, |this| {
                let link = Button::new("git-ask-diff").link().text_decoration_0();
                let link = labeled(link, t(difference), cx)
                    .on_click(cx.listener(|this, _, _, cx| this.compare(cx)));
                let link = div()
                    .debug_selector(|| "git-ask-diff".to_owned())
                    .child(link);
                this.child(div().flex().child(link))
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
            .bg(cx.theme().popover)
            .border_color(cx.theme().input)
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
            .child(footer([close, ("git-copy", copy)], cx))
    }
}
