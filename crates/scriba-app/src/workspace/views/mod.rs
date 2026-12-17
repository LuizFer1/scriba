//! As vistas de conhecimento (v0.2): backlinks, outline, tags e busca. Entram
//! pela mesma porta que qualquer outra vista ([`super::panels`]).

pub(crate) mod backlinks;
pub(crate) mod outgoing;
mod outline;
pub(crate) mod search;
mod tags;

use crate::theme::metrics::TextCaption as _;
use gpui_kit::assets::IconName;
use gpui_kit::component::button::Button;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, StyledExt as _};
use gpui_kit::*;

use std::cell::Cell;
use std::rc::Rc;

use scriba_core::vault::VaultPath;

use super::Workspace;
pub(crate) use super::hover_preview::PreviewAt;
use super::panels::{Placement, ViewSpec, register_view};

pub(crate) fn register(cx: &mut App) {
    let views = [
        ViewSpec {
            id: "search",
            title_key: "view.search",
            icon: IconName::Search,
            placement: Placement::Left,
            rail: false,
            build: |context, window, cx| {
                cx.new(|cx| search::SearchView::new(context, window, cx))
                    .into()
            },
        },
        ViewSpec {
            id: "tags",
            title_key: "view.tags",
            icon: IconName::Tag,
            placement: Placement::Left,
            rail: false,
            build: |context, _, cx| cx.new(|cx| tags::Tags::new(context, cx)).into(),
        },
        ViewSpec {
            id: "backlinks",
            title_key: "view.backlinks",
            icon: IconName::Link,
            placement: Placement::Right,
            rail: false,
            build: |context, _, cx| cx.new(|cx| backlinks::Backlinks::new(context, cx)).into(),
        },
        ViewSpec {
            id: "outgoing",
            title_key: "view.outgoing",
            icon: IconName::Link,
            placement: Placement::Right,
            rail: false,
            build: |context, _, cx| cx.new(|cx| outgoing::Outgoing::new(context, cx)).into(),
        },
        ViewSpec {
            id: "outline",
            title_key: "view.outline",
            icon: IconName::ListTree,
            placement: Placement::Right,
            rail: false,
            build: |context, window, cx| {
                cx.new(|cx| outline::Outline::new(context, window, cx))
                    .into()
            },
        },
    ];
    for view in views {
        register_view(cx, view);
    }
}

/// Título de uma vista da barra lateral.
fn header(title: SharedString, cx: &App) -> Div {
    div()
        .h_flex()
        .h(crate::app::zoomed(cx, crate::theme::HEADER_HEIGHT))
        .flex_none()
        .px_3()
        .child(div().font_semibold().truncate().child(title))
}

/// Linha de texto apagado, para vistas sem nada a mostrar.
fn hint(text: SharedString, cx: &App) -> Div {
    div()
        .px_3()
        .py_1()
        .text_color(cx.theme().muted_foreground)
        .child(text)
}

/// Botão que roda um comando registrado, com o atalho lido do registro.
pub(crate) fn command_button(
    id: &'static str,
    command: &'static str,
    label: &'static str,
    workspace: &WeakEntity<Workspace>,
    cx: &App,
) -> Button {
    let muted = cx.theme().muted_foreground;
    let workspace = workspace.clone();
    Button::new(id)
        .outline()
        .small()
        .child(crate::i18n::t(label))
        .children(
            crate::workspace::render::shortcut(command, cx)
                .map(|keys| div().pl_2().text_caption().text_color(muted).child(keys)),
        )
        .on_click(move |_, window, cx| {
            workspace
                .update(cx, |workspace, cx| {
                    crate::commands::shell::run(workspace, command, window, cx)
                })
                .ok();
        })
}

/// O estado vazio dos painéis: ícone em caixa, título, uma frase e, onde há
/// comando que caiba, uma ação.
pub(crate) fn empty_state(
    icon: IconName,
    title: SharedString,
    text: SharedString,
    action: Option<Button>,
    cx: &App,
) -> Div {
    let theme = cx.theme();
    div()
        .v_flex()
        .items_start()
        .gap_2()
        .px_4()
        .py_7()
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(crate::app::zoomed(
                    cx,
                    crate::theme::metrics::EMPTY_ICON_BOX,
                ))
                .rounded(theme.radius)
                .border_1()
                .border_color(theme.border)
                .bg(theme.muted)
                .child(Icon::new(icon).text_color(theme.muted_foreground)),
        )
        .child(
            div()
                .text_size(rems(crate::theme::metrics::EMPTY_TITLE_REM))
                .font_semibold()
                .child(title),
        )
        .children((!text.is_empty()).then(|| div().text_color(theme.muted_foreground).child(text)))
        .children(action.map(|button| div().pt_1().child(button)))
}

/// Uma linha clicável das listas.
fn row(id: impl Into<ElementId>, cx: &App) -> Stateful<Div> {
    let theme = cx.theme();
    let hover = theme.accent;
    div()
        .id(id)
        .w_full()
        .px_2()
        .py_0p5()
        .rounded(theme.radius)
        .hover(move |style| style.bg(hover))
}

/// Faz a linha mostrar a prévia de `path` em `at` ao passar o ponteiro, e a
/// fechar ao sair. A espera é a da própria prévia.
pub(crate) fn with_preview(
    row: Stateful<Div>,
    workspace: WeakEntity<Workspace>,
    path: VaultPath,
    at: PreviewAt,
) -> Stateful<Div> {
    let bounds = Rc::new(Cell::new(Bounds::default()));
    let measured = bounds.clone();
    row.relative()
        .child(
            canvas(move |bounds, _, _| measured.set(bounds), |_, _, _, _| {})
                .absolute()
                .size_full(),
        )
        .on_hover(move |hovered, _, cx| {
            workspace
                .update(cx, |workspace, cx| {
                    if *hovered {
                        workspace.preview_note(&path, at.clone(), bounds.get(), cx)
                    } else {
                        workspace.end_preview(cx)
                    }
                })
                .ok();
        })
}
