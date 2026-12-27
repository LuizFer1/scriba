//! A aba da diferença: o que mudou numa nota desde o último commit, com as
//! linhas dos dois lados.

use std::ops::RangeInclusive;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::Button;
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_core::vault::VaultPath;
use scriba_shell::app::zoomed;
use scriba_shell::i18n::{t, tf};
use scriba_shell::plugins::Registrar;
use scriba_shell::theme::metrics::*;
use scriba_shell::views::header::{content, outline_button};
use scriba_shell::views::host;
use scriba_shell::workspace::Workspace;
use scriba_shell::workspace::panels::{PanelContext, Placement, ViewSpec, register_view};

use crate::diff_rows::{DiffRow, counts, note_line, rows, text_of};
use crate::service::existing;
use crate::summary::counted;
use crate::{ChangeKind, Diff, GitService, Line, Repository, shared, undo};

const VIEW: &str = "git-diff";
const CONTEXT: &str = "GitDiff";
const LINE_HEIGHT: f32 = 26.;
const NUMBER_WIDTH: f32 = 44.;
const SIGN_WIDTH: f32 = 28.;
/// A opacidade do fundo de uma linha que entrou ou saiu.
const CHANGED_TINT: f32 = 0.10;

actions!(
    git_diff,
    [Previous, Next, ExtendUp, ExtendDown, All, Copy, Open]
);

pub(crate) fn register(cx: &mut Registrar) {
    cx.bind_keys([
        KeyBinding::new("up", Previous, Some(CONTEXT)),
        KeyBinding::new("down", Next, Some(CONTEXT)),
        KeyBinding::new("shift-up", ExtendUp, Some(CONTEXT)),
        KeyBinding::new("shift-down", ExtendDown, Some(CONTEXT)),
        KeyBinding::new("ctrl-a", All, Some(CONTEXT)),
        KeyBinding::new("ctrl-c", Copy, Some(CONTEXT)),
        KeyBinding::new("enter", Open, Some(CONTEXT)),
    ]);
    register_view(
        cx,
        ViewSpec {
            id: VIEW,
            title_key: "git.diff.title",
            icon: IconName::FileDiff,
            placement: Placement::Tab,
            rail: false,
            build: |context, window, cx| cx.new(|cx| DiffView::new(context, window, cx)).into(),
        },
    );
    host::register_view_title(cx, VIEW, |cx| {
        let service = existing(cx)?;
        let path = service.read(cx).diffed()?;
        Some(SharedString::from(name_of(path).to_owned()))
    });
}

pub(crate) fn name_of(path: &VaultPath) -> &str {
    if path.is_note() {
        path.stem()
    } else {
        path.name()
    }
}

/// Abre a aba com a diferença de `path`.
pub(crate) fn show(
    workspace: &mut Workspace,
    path: VaultPath,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    shared(cx).update(cx, |service, cx| service.set_diffed(path, cx));
    workspace.open_view(VIEW, window, cx);
}

struct DiffView {
    workspace: WeakEntity<Workspace>,
    service: Entity<GitService>,
    path: Option<VaultPath>,
    rows: Vec<DiffRow>,
    /// Onde a escolha começou e onde está.
    chosen: Option<(usize, usize)>,
    list: ListState,
    focus: FocusHandle,
    _subscription: Subscription,
}

impl DiffView {
    fn new(context: &PanelContext, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let service = shared(cx);
        let subscription = cx.observe(&service, |this, _, cx| this.refresh(cx));
        let mut this = Self {
            workspace: context.workspace.clone(),
            service,
            path: None,
            rows: Vec::new(),
            chosen: None,
            list: ListState::new(0, ListAlignment::Top, px(400.)),
            focus: cx.focus_handle(),
            _subscription: subscription,
        };
        // A janela guarda o foco pego aqui e o devolve ao voltar à aba.
        this.focus.focus(window, cx);
        this.refresh(cx);
        this
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let service = self.service.read(cx);
        let path = service.diffed().cloned();
        let read = match service.diff() {
            Some(Ok(Diff::Text(hunks))) => rows(hunks),
            _ => Vec::new(),
        };
        if path != self.path || read != self.rows {
            // Outra nota começa do alto; a mesma, relida, fica onde estava.
            let top = (path == self.path).then(|| self.list.logical_scroll_top());
            (self.path, self.rows, self.chosen) = (path, read, None);
            self.list.reset(self.rows.len());
            if let Some(top) = top {
                self.list.scroll_to(top);
            }
        }
        cx.notify();
    }

    fn chosen_range(&self) -> Option<RangeInclusive<usize>> {
        let (from, to) = self.chosen?;
        Some(from.min(to)..=from.max(to))
    }

    fn choose(&mut self, index: usize, extend: bool, cx: &mut Context<Self>) {
        // As linhas podem ter sido relidas depois do quadro em que se clicou.
        if index >= self.rows.len() {
            return;
        }
        let from = self
            .chosen
            .filter(|_| extend)
            .map_or(index, |(from, _)| from);
        self.chosen = Some((from, index));
        self.list.scroll_to_reveal_item(index);
        cx.notify();
    }

    fn step(&mut self, down: bool, extend: bool, cx: &mut Context<Self>) {
        let Some(last) = self.rows.len().checked_sub(1) else {
            return;
        };
        // As linhas iguais puladas não se escolhem.
        let line = |at: &usize| matches!(self.rows.get(*at), Some(DiffRow::Line(_)));
        let next = match self.chosen {
            None => (0..=last).find(line),
            Some((_, at)) if down => (at + 1..=last).find(line),
            Some((_, at)) => (0..at).rev().find(line),
        };
        if let Some(next) = next {
            self.choose(next, extend, cx);
        }
    }

    fn all(&mut self, cx: &mut Context<Self>) {
        self.chosen = self.rows.len().checked_sub(1).map(|last| (0, last));
        cx.notify();
    }

    fn copy(&self, cx: &mut Context<Self>) {
        if let Some(chosen) = self.chosen_range() {
            let text = text_of(&self.rows, chosen);
            // Nada a copiar não apaga o que há na área de transferência.
            if !text.is_empty() {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
            }
        }
    }

    fn kind<'a>(&self, cx: &'a App) -> Option<&'a ChangeKind> {
        self.service.read(cx).kind(self.path.as_ref()?)
    }

    /// Há nota de texto para abrir.
    fn opens(&self, cx: &App) -> bool {
        let binary = matches!(self.service.read(cx).diff(), Some(Ok(Diff::Binary { .. })));
        !binary && self.kind(cx) != Some(&ChangeKind::Deleted)
    }

    /// Abre a nota na linha escolhida.
    fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.path.clone().filter(|_| self.opens(cx)) else {
            return;
        };
        let line = self.chosen.and_then(|(_, at)| note_line(&self.rows, at));
        self.workspace
            .update(cx, |workspace, cx| match line {
                Some(line) => workspace.open_line(&path, line, None, window, cx),
                None => workspace.go_to_note(&path, false, window, cx),
            })
            .ok();
    }

    fn header_button(
        &self,
        id: &'static str,
        button: Button,
        run: fn(&mut Self, &mut Window, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) -> Div {
        let button = button.on_click(cx.listener(move |this, _, window, cx| run(this, window, cx)));
        div()
            .flex_none()
            .debug_selector(move || id.to_owned())
            .child(button)
    }

    fn ask_undo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.path.clone() else {
            return;
        };
        self.workspace
            .update(cx, |workspace, cx| undo::ask(path, workspace, window, cx))
            .ok();
    }

    fn render_header(&self, path: &VaultPath, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let (muted, foreground, border) = (theme.muted_foreground, theme.foreground, theme.border);
        let (success, danger) = (theme.success, theme.danger);
        let (added, removed) = counts(&self.rows);
        let folder = path.parent().map(|folder| folder.to_string());
        let undoable = self.kind(cx).is_some_and(undo::offered);
        let undo = undoable.then(|| {
            let button = outline_button("git-undo", IconName::Undo2, t("git.undo"), cx);
            let button = button.h(zoomed(cx, BUTTON_HEIGHT - 4.));
            self.header_button("git-diff-undo", button, Self::ask_undo, cx)
        });
        let open = self.opens(cx).then(|| {
            let theme = cx.theme();
            let button = Button::new("git-open")
                .outline()
                .bg(theme.popover)
                .border_color(theme.input)
                .h(zoomed(cx, BUTTON_HEIGHT - 4.))
                .px(zoomed(cx, SPACE_3));
            let button = content(button, None, t("git.diff.open"), TEXT_BODY, cx);
            self.header_button("git-diff-open", button, Self::open, cx)
        });
        div()
            .h_flex()
            .flex_none()
            .h(zoomed(cx, scriba_shell::theme::HEADER_HEIGHT))
            .gap(zoomed(cx, SPACE_2))
            .pl(zoomed(cx, 20.))
            .pr(zoomed(cx, SPACE_3))
            .border_b_1()
            .border_color(border)
            .text_size(zoomed(cx, TEXT_SMALL))
            .text_color(muted)
            .children(folder.map(|folder| {
                div()
                    .h_flex()
                    .gap(zoomed(cx, SPACE_2))
                    .child(SharedString::from(folder))
                    .child(Icon::new(IconName::ChevronRight).size(zoomed(cx, STATUS_ICON)))
            }))
            .child(
                div()
                    .text_color(foreground)
                    .truncate()
                    .child(SharedString::from(name_of(path).to_owned())),
            )
            .when(added + removed > 0, |this| {
                this.child(
                    div()
                        .ml(zoomed(cx, SPACE_2))
                        .text_color(success)
                        .child(format!("+{added}")),
                )
                .child(div().text_color(danger).child(format!("−{removed}")))
            })
            .child(div().flex_1())
            .children(undo)
            .children(open)
    }

    fn render_row(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let chosen = self
            .chosen_range()
            .is_some_and(|range| range.contains(&index));
        match self.rows.get(index) {
            Some(DiffRow::Equal(count)) => equal_row(*count, cx).into_any_element(),
            Some(DiffRow::Line(line)) => line_row(index, line, chosen, cx)
                .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                    this.focus.focus(window, cx);
                    this.choose(index, event.modifiers().shift, cx);
                }))
                .into_any_element(),
            None => div().into_any_element(),
        }
    }

    fn render_body(&self, cx: &mut Context<Self>) -> AnyElement {
        let service = self.service.read(cx);
        // Sem repositório que se leia, a diferença não vem.
        let unreadable = !matches!(
            service.repository(),
            Repository::Unknown | Repository::Ready(_)
        );
        let message = match service.diff() {
            None if unreadable => t("git.diff.failed"),
            None => t("git.diff.reading"),
            Some(Err(_)) => t("git.diff.failed"),
            Some(Ok(Diff::Binary { before, after })) => tf(
                "git.diff.binary",
                &[
                    ("before", &before.to_string()),
                    ("after", &after.to_string()),
                ],
            ),
            Some(Ok(Diff::Text(_))) if self.rows.is_empty() => match self.kind(cx) {
                Some(ChangeKind::Renamed { from }) => {
                    tf("git.diff.renamed", &[("path", from.as_str())])
                }
                _ => t("git.diff.none"),
            },
            Some(Ok(Diff::Text(_))) => {
                let row = cx.processor(|this, index, _, cx| this.render_row(index, cx));
                return list(self.list.clone(), row).size_full().into_any_element();
            }
        };
        div()
            .px(zoomed(cx, 20.))
            .py(zoomed(cx, SPACE_3))
            .text_color(cx.theme().muted_foreground)
            .child(message)
            .into_any_element()
    }
}

pub(crate) fn equal_row(count: u32, cx: &App) -> Div {
    let theme = cx.theme();
    div()
        .h_flex()
        .debug_selector(|| "git-diff-equal".to_owned())
        .w_full()
        .h(zoomed(cx, PANEL_ROW))
        .px(zoomed(cx, 20.))
        .bg(theme.sidebar)
        .text_size(zoomed(cx, TEXT_SMALL))
        .text_color(theme.muted_foreground)
        .child(counted("git.diff.equal", count as usize))
}

pub(crate) fn line_row(index: usize, line: &Line, chosen: bool, cx: &App) -> Stateful<Div> {
    let theme = cx.theme();
    let (sign, tint) = match (line.old, line.new) {
        (Some(_), None) => ("-", Some(theme.danger)),
        (None, Some(_)) => ("+", Some(theme.success)),
        _ => ("", None),
    };
    let number = |number: Option<u32>| {
        div()
            .w(zoomed(cx, NUMBER_WIDTH))
            .flex_none()
            .text_right()
            .text_size(zoomed(cx, TEXT_SMALL))
            .text_color(theme.muted_foreground)
            .children(number.map(|number| number.to_string()))
    };
    let color = match tint {
        Some(_) => theme.foreground,
        None => theme.secondary_foreground,
    };
    let background = tint.map(|tint| tint.opacity(CHANGED_TINT));
    div()
        .id(("git-diff-line", index))
        .debug_selector(move || format!("git-diff-line-{index}"))
        .h_flex()
        .items_start()
        .w_full()
        .min_h(zoomed(cx, LINE_HEIGHT))
        .line_height(zoomed(cx, LINE_HEIGHT))
        .pr(zoomed(cx, 20.))
        .font_family(theme.mono_font_family.clone())
        .text_size(zoomed(cx, TEXT_BODY))
        .when_some(background, |this, background| this.bg(background))
        .when(chosen, |this| this.bg(theme.accent))
        .child(number(line.old))
        .child(number(line.new))
        .child(
            div()
                .w(zoomed(cx, SIGN_WIDTH))
                .flex_none()
                .text_center()
                .text_color(tint.unwrap_or(theme.muted_foreground))
                .child(sign),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_color(color)
                .child(SharedString::from(line.text.clone())),
        )
}

impl Render for DiffView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let path = self.path.clone();
        div()
            .debug_selector(|| "git-diff".to_owned())
            .v_flex()
            .size_full()
            .track_focus(&self.focus)
            .key_context(CONTEXT)
            .on_action(cx.listener(|this, _: &Previous, _, cx| this.step(false, false, cx)))
            .on_action(cx.listener(|this, _: &Next, _, cx| this.step(true, false, cx)))
            .on_action(cx.listener(|this, _: &ExtendUp, _, cx| this.step(false, true, cx)))
            .on_action(cx.listener(|this, _: &ExtendDown, _, cx| this.step(true, true, cx)))
            .on_action(cx.listener(|this, _: &All, _, cx| this.all(cx)))
            .on_action(cx.listener(|this, _: &Copy, _, cx| this.copy(cx)))
            .on_action(cx.listener(|this, _: &Open, window, cx| this.open(window, cx)))
            .when_some(path, |this, path| {
                this.child(self.render_header(&path, cx))
                    .child(div().flex_1().min_h_0().child(self.render_body(cx)))
            })
    }
}
