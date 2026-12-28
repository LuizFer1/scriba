//! O painel do Git na barra lateral: o botão de sincronizar, o que falta e a
//! lista das alterações.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_core::vault::VaultPath;
use scriba_shell::app::zoomed;
use scriba_shell::commands::shell;
use scriba_shell::i18n::{t, tf};
use scriba_shell::plugins::Registrar;
use scriba_shell::theme::metrics::*;
use scriba_shell::views::header::{content, outline_button, primary_button};
use scriba_shell::views::host;
use scriba_shell::workspace::Workspace;
use scriba_shell::workspace::chrome::icon_button;
use scriba_shell::workspace::file_kinds::{FileKinds, file_kinds};
use scriba_shell::workspace::panel_parts::{header, run_command};
use scriba_shell::workspace::panels::{PanelContext, Placement, ViewSpec, register_view};

use crate::diff_view::name_of;
use crate::service::create;
use crate::summary::{Row, Summary, kind_key, rows, summary};
use crate::{
    ChangeKind, GitError, GitService, Repository, authorize, diff_view, forms, shared, undo,
};

pub(crate) const VIEW: &str = "git";
const DOWNLOADS: &str = "https://git-scm.com/downloads";

const CONTEXT: &str = "GitPanel";

actions!(git_panel, [SelectPrevious, SelectNext, OpenRow]);

pub(crate) fn register(cx: &mut Registrar) {
    cx.bind_keys([
        KeyBinding::new("up", SelectPrevious, Some(CONTEXT)),
        KeyBinding::new("down", SelectNext, Some(CONTEXT)),
        KeyBinding::new("enter", OpenRow, Some(CONTEXT)),
    ]);
    register_view(
        cx,
        ViewSpec {
            id: VIEW,
            title_key: "view.git",
            icon: IconName::GitBranch,
            placement: Placement::Left,
            rail: false,
            build: |context, _, cx| cx.new(|cx| GitPanel::new(context, cx)).into(),
        },
    );
}

struct GitPanel {
    workspace: WeakEntity<Workspace>,
    service: Entity<GitService>,
    rows: Vec<Row>,
    /// O total de alterações, que conta cada configuração.
    total: usize,
    selected: Option<usize>,
    scroll: UniformListScrollHandle,
    focus: FocusHandle,
    _subscription: Subscription,
}

impl GitPanel {
    fn new(context: &PanelContext, cx: &mut Context<Self>) -> Self {
        let service = shared(cx);
        let subscription = cx.observe(&service, |this, _, cx| this.refresh(cx));
        let mut this = Self {
            workspace: context.workspace.clone(),
            service,
            rows: Vec::new(),
            total: 0,
            selected: None,
            scroll: UniformListScrollHandle::new(),
            focus: cx.focus_handle(),
            _subscription: subscription,
        };
        this.refresh(cx);
        this
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let (rows, total) = match self.service.read(cx).repository() {
            Repository::Ready(status) => (rows(status), status.changes.len()),
            _ => (Vec::new(), 0),
        };
        // A seleção segue a nota, não o lugar dela na lista.
        let selected = self.selected.and_then(|at| self.rows.get(at));
        self.selected = selected.and_then(|selected| {
            let path = row_path(selected);
            rows.iter().position(|row| row_path(row) == path)
        });
        (self.rows, self.total) = (rows, total);
        cx.notify();
    }

    fn select(&mut self, index: usize, cx: &mut Context<Self>) {
        self.selected = Some(index);
        self.scroll.scroll_to_item(index, ScrollStrategy::Nearest);
        cx.notify();
    }

    /// Abre a diferença do arquivo da linha, ou a nota, se ela é nova; o que foi
    /// apagado não tem o que abrir.
    fn open(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Row::Note(change)) = self.rows.get(index) else {
            return;
        };
        let (path, kind) = (change.path.clone(), change.kind.clone());
        self.workspace
            .update(cx, |workspace, cx| match kind {
                ChangeKind::New if path.is_note() => workspace.go_to_note(&path, false, window, cx),
                ChangeKind::Deleted => {}
                _ => diff_view::show(workspace, path, window, cx),
            })
            .ok();
    }

    /// O botão de desfazer da linha escolhida.
    fn undo_button(&self, path: VaultPath, cx: &App) -> Div {
        let workspace = self.workspace.clone();
        let button = icon_button("git-row-undo", IconName::Undo2, 22., 14., false, cx)
            .text_color(cx.theme().foreground)
            .tooltip(t("git.undo.confirm"))
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                workspace
                    .update(cx, |workspace, cx| {
                        undo::ask(path.clone(), workspace, window, cx)
                    })
                    .ok();
            });
        div()
            .flex_none()
            .debug_selector(|| "git-row-undo".to_owned())
            .child(button)
    }

    /// Anda `down` linhas para baixo ou uma para cima, parando nas pontas.
    fn step(&mut self, down: bool, cx: &mut Context<Self>) {
        let Some(last) = self.rows.len().checked_sub(1) else {
            return;
        };
        let next = match (self.selected, down) {
            (None, true) => 0,
            (None, false) => last,
            (Some(at), true) => (at + 1).min(last),
            (Some(at), false) => at.saturating_sub(1),
        };
        self.select(next, cx);
    }

    fn more(&self, cx: &App) -> impl IntoElement + use<> {
        let workspace = self.workspace.clone();
        icon_button("git-more", IconName::Ellipsis, ICON_BUTTON, 16., false, cx)
            .tooltip(t("header.more"))
            .dropdown_menu(move |menu, _, _| {
                let items = [
                    ("git.sync", "git.sync_now"),
                    ("settings.open", "cmd.settings"),
                ];
                items.into_iter().fold(menu, |menu, (command, title)| {
                    let workspace = workspace.clone();
                    menu.item(PopupMenuItem::new(t(title)).on_click(move |_, window, cx| {
                        workspace
                            .update(cx, |this, cx| shell::run(this, command, window, cx))
                            .ok();
                    }))
                })
            })
    }

    /// O botão e a linha de estado, sobre a lista.
    fn render_ready(&self, cx: &mut Context<Self>) -> Div {
        let service = self.service.read(cx);
        let Repository::Ready(status) = service.repository() else {
            return div();
        };
        let summary = summary(
            status,
            service.step(),
            service.stop(),
            service.last_sync(),
            &host::now(cx),
        );
        let syncing = service.step().is_some();
        let nested = service.nested();
        let link = status.remote.is_none() && !syncing;
        div()
            .v_flex()
            .flex_1()
            .min_h_0()
            .child(self.render_summary(summary, syncing, link, cx))
            .when(nested, |this| {
                this.child(
                    div()
                        .debug_selector(|| "git-nested".to_owned())
                        .px(zoomed(cx, SPACE_3))
                        .pb(zoomed(cx, SPACE_3))
                        .text_size(zoomed(cx, TEXT_BODY))
                        .line_height(relative(PLUGIN_OFF_LINE_HEIGHT))
                        .text_color(cx.theme().secondary_foreground)
                        .child(t("git.nested")),
                )
            })
            .when(!self.rows.is_empty(), |this| {
                this.child(self.render_list(cx))
            })
    }

    fn render_summary(&self, summary: Summary, syncing: bool, link: bool, cx: &App) -> Div {
        let theme = cx.theme();
        let state = summary.state;
        let button = Button::new("git-sync")
            .w_full()
            .h(zoomed(cx, BUTTON_HEIGHT))
            .map(|button| match summary.primary {
                true => button.primary().font_semibold(),
                false => button.outline().bg(theme.popover).border_color(theme.input),
            })
            // O desabilitado do kit apaga demais o que está acontecendo.
            .when(syncing, |button| {
                button.opacity(0.6).text_color(theme.foreground)
            })
            .disabled(syncing);
        let button = content(
            button,
            Some(summary.icon),
            summary.label.into(),
            TEXT_BODY,
            cx,
        )
        .on_click(run_command("git.sync", &self.workspace));
        div()
            .v_flex()
            .flex_none()
            .gap(zoomed(cx, SPACE_2))
            .px(zoomed(cx, SPACE_3))
            .pt(zoomed(cx, SPACE_1P5))
            .pb(zoomed(cx, SPACE_3))
            .child(div().debug_selector(move || state.to_owned()).child(button))
            .child(state_line(summary.line_icon, summary.line, link, cx))
    }

    fn render_list(&self, cx: &mut Context<Self>) -> Div {
        let list = uniform_list(
            "git-changes",
            self.rows.len(),
            cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                let kinds = file_kinds(cx);
                range
                    .filter_map(|index| {
                        Some(this.render_row(index, this.rows.get(index)?, &kinds, cx))
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.scroll)
        .flex_1();
        let title = div()
            .h_flex()
            .flex_none()
            .h(zoomed(cx, PANEL_ROW))
            .px(zoomed(cx, SPACE_3))
            .text_size(zoomed(cx, TEXT_SMALL))
            .text_color(cx.theme().muted_foreground)
            .child(div().flex_1().child(t("git.changes")))
            .child(SharedString::from(self.total.to_string()));
        div()
            .v_flex()
            .flex_1()
            .min_h_0()
            .px(zoomed(cx, SPACE_1P5))
            .child(title)
            .child(list)
    }

    fn render_row(
        &self,
        index: usize,
        row: &Row,
        kinds: &FileKinds,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let selected = self.selected == Some(index);
        let (icon, name, folder) = match row {
            Row::Note(change) => {
                let path = &change.path;
                let icon = match path.is_note() || kinds.of(path).is_some() {
                    true => kinds.icon(path),
                    false => IconName::File,
                };
                let folder = path.parent().map(|folder| folder.to_string());
                (icon, SharedString::from(name_of(path).to_owned()), folder)
            }
            Row::Settings => (IconName::FileText, t("git.vault_settings"), None),
        };
        // O botão de desfazer toma o lugar da etiqueta.
        let end = match row {
            Row::Note(change) if selected && undo::offered(&change.kind) => {
                Some(self.undo_button(change.path.clone(), cx))
            }
            Row::Note(change) => Some(kind_label(&change.kind, cx)),
            Row::Settings => None,
        };
        let hover = theme.accent;
        let line = div()
            .id(("git-row", index))
            .debug_selector(move || format!("git-row-{index}"))
            .h_flex()
            .w_full()
            .h(zoomed(cx, PANEL_ROW))
            .gap(zoomed(cx, SPACE_2))
            .pl(zoomed(cx, SPACE_3))
            .pr(zoomed(cx, SPACE_2P5))
            .rounded(theme.radius)
            .hover(move |style| style.bg(hover))
            .when(selected, |this| this.bg(hover))
            .child(
                Icon::new(icon)
                    .flex_none()
                    .size(zoomed(cx, 15.))
                    .text_color(theme.muted_foreground),
            )
            .child(row_name(name, folder, selected, cx))
            .children(end)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.focus.focus(window, cx);
                this.select(index, cx);
                this.open(index, window, cx);
            }));
        // 1 px entre as linhas, como no canvas.
        div().pb_px().child(line).into_any_element()
    }

    /// Um estado sem lista: uma explicação e, se há o que fazer, um botão.
    fn explain(
        &self,
        state: &'static str,
        text: SharedString,
        action: Option<Button>,
        cx: &App,
    ) -> Div {
        div()
            .debug_selector(move || state.to_owned())
            .v_flex()
            .items_start()
            .gap(zoomed(cx, SPACE_2P5))
            .px(zoomed(cx, SPACE_4))
            .pt(zoomed(cx, SPACE_2))
            .pb(zoomed(cx, SPACE_4))
            .line_height(relative(SNIPPET_LINE_HEIGHT))
            .text_color(cx.theme().secondary_foreground)
            .child(text)
            .children(
                action.map(|button| div().debug_selector(|| "git-action".into()).child(button)),
            )
    }

    fn render_body(&self, cx: &mut Context<Self>) -> Option<Div> {
        // A lista pode ser grande: o estado lido não é copiado a cada quadro.
        let service = self.service.clone();
        let repository = match service.read(cx).repository() {
            Repository::Ready(_) => return Some(self.render_ready(cx)),
            other => other.clone(),
        };
        let body = match repository {
            Repository::Unknown | Repository::Ready(_) => return None,
            Repository::Missing => {
                let label = t("git.create");
                let button = primary_button("git-create", IconName::FolderGit2, label, cx)
                    .px(zoomed(cx, SPACE_3))
                    .on_click(|_, _, cx| create(cx));
                let text = t("git.missing");
                self.explain("git-state-missing", text, Some(button), cx)
            }
            Repository::Unauthorized => {
                let label = t("git.use");
                let button = primary_button("git-authorize", IconName::GitBranch, label, cx)
                    .px(zoomed(cx, SPACE_3))
                    .on_click(|_, _, cx| authorize(true, cx));
                let text = t("git.unauthorized");
                self.explain("git-state-unauthorized", text, Some(button), cx)
            }
            Repository::Failed(GitError::NotInstalled) => {
                let label = t("git.open_page");
                let button = outline_button("git-download", IconName::ExternalLink, label, cx)
                    .px(zoomed(cx, SPACE_3))
                    .on_click(|_, _, cx| cx.open_url(DOWNLOADS));
                let text = t("git.not_installed");
                self.explain("git-state-no-git", text, Some(button), cx)
            }
            Repository::Failed(error) => {
                let text = match error {
                    GitError::TooOld(version) => tf("git.too_old", &[("version", &version)]),
                    GitError::Busy(_) => t("git.busy"),
                    _ => t("git.failed"),
                };
                self.explain("git-state-failed", text, None, cx)
            }
        };
        Some(body)
    }
}

/// A linha de estado, com o atalho para o endereço se `link`.
fn state_line(icon: IconName, line: String, link: bool, cx: &App) -> Div {
    let theme = cx.theme();
    let color = match icon {
        IconName::TriangleAlert => theme.warning,
        _ => theme.muted_foreground,
    };
    let icon = Icon::new(icon)
        .flex_none()
        .size(zoomed(cx, STATUS_ICON))
        .mt(zoomed(cx, 2.))
        .text_color(color);
    let address = || {
        div()
            .id("git-address")
            .debug_selector(|| "git-address".to_owned())
            .cursor_pointer()
            .text_color(theme.link)
            .child(t("git.give_address"))
            .on_click(|_, window, cx| forms::edit_address(None, window, cx))
    };
    let text = div()
        .h_flex()
        .flex_wrap()
        .flex_1()
        .min_w_0()
        .gap_x(zoomed(cx, SPACE_1))
        // Sem isto, a frase não quebra na borda do painel.
        .child(
            div()
                .debug_selector(|| "git-state-text".to_owned())
                .min_w_0()
                .child(line),
        )
        .children(link.then(address));
    div()
        .h_flex()
        .items_start()
        .gap(zoomed(cx, SPACE_1P5))
        .text_size(zoomed(cx, TEXT_SMALL))
        .line_height(relative(CANVAS_LINE_HEIGHT))
        .text_color(theme.secondary_foreground)
        .child(icon)
        .child(text)
}

/// O nome e, com o que sobrar da largura, a pasta.
fn row_name(name: SharedString, folder: Option<String>, selected: bool, cx: &App) -> Div {
    let theme = cx.theme();
    let color = match selected {
        true => theme.foreground,
        false => theme.secondary_foreground,
    };
    let name = div()
        .flex_shrink_0()
        .max_w_full()
        .truncate()
        .text_color(color)
        .child(name);
    let folder = folder.map(|folder| {
        div()
            .flex_1()
            .min_w_0()
            .truncate()
            .text_size(zoomed(cx, TEXT_CAPTION))
            .text_color(theme.muted_foreground)
            .child(SharedString::from(folder))
    });
    div()
        .h_flex()
        .flex_1()
        .min_w_0()
        .gap(zoomed(cx, SPACE_1))
        .overflow_hidden()
        .child(name)
        .children(folder)
}

/// A etiqueta do que houve com a nota.
fn kind_label(kind: &ChangeKind, cx: &App) -> Div {
    let theme = cx.theme();
    let color = match kind {
        ChangeKind::New => theme.success,
        ChangeKind::Deleted => theme.danger,
        _ => theme.secondary_foreground,
    };
    div()
        .flex_none()
        .text_size(zoomed(cx, TEXT_CAPTION))
        .text_color(color)
        .child(t(kind_key(kind)))
}

/// A nota da linha; nenhuma na das configurações.
fn row_path(row: &Row) -> Option<&VaultPath> {
    match row {
        Row::Note(change) => Some(&change.path),
        Row::Settings => None,
    }
}

impl Render for GitPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self
            .service
            .update(cx, |service, _| service.take_focus_request())
        {
            self.focus.focus(window, cx);
        }
        let more = self.more(cx);
        div()
            .v_flex()
            .size_full()
            .text_size(zoomed(cx, TREE_TEXT))
            .track_focus(&self.focus)
            .key_context(CONTEXT)
            .on_action(cx.listener(|this, _: &SelectPrevious, _, cx| this.step(false, cx)))
            .on_action(cx.listener(|this, _: &SelectNext, _, cx| this.step(true, cx)))
            .on_action(cx.listener(|this, _: &OpenRow, window, cx| {
                if let Some(selected) = this.selected {
                    this.open(selected, window, cx);
                }
            }))
            .child(header(t("view.git"), cx).child(more))
            .children(self.render_body(cx))
    }
}
