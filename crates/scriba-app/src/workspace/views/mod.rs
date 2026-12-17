//! As vistas de conhecimento (v0.2): backlinks, outline, tags e busca. Entram
//! pela mesma porta que qualquer outra vista ([`super::panels`]).

pub(crate) mod backlinks;
pub(crate) mod outgoing;
mod outline;
pub(crate) mod search;
mod tags;

use crate::app::zoomed;
use crate::theme::metrics::*;
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _};
use gpui_kit::*;

use std::cell::Cell;
use std::ops::Range;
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
            build: |context, window, cx| cx.new(|cx| tags::Tags::new(context, window, cx)).into(),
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
    ];
    for view in views {
        register_view(cx, view);
    }
}

/// Cabeçalho de uma vista da barra lateral; os botões vêm depois, como filhos.
pub(crate) fn header(title: SharedString, cx: &App) -> Div {
    div()
        .h_flex()
        .h(zoomed(cx, crate::theme::HEADER_HEIGHT))
        .flex_none()
        .gap(zoomed(cx, SPACE_0P5))
        .pl(zoomed(cx, 14.))
        .pr(zoomed(cx, SPACE_1P5))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_sm()
                .font_semibold()
                .child(title),
        )
}

/// Um campo de busca ou de filtro com ícone, de `height` px (o dos painéis é
/// `FIELD_HEIGHT`).
pub(crate) fn field(state: &Entity<InputState>, icon: IconName, height: f32, cx: &App) -> Input {
    let theme = cx.theme();
    // `Input::h` só vale para várias linhas; a altura da caixa é a do estilo.
    Styled::h(Input::new(state), zoomed(cx, height))
        .px(zoomed(cx, SPACE_2P5))
        .gap(zoomed(cx, SPACE_2))
        .text_size(zoomed(cx, TEXT_BODY))
        .bg(theme.popover)
        .prefix(
            Icon::new(icon)
                .size(zoomed(cx, 15.))
                .text_color(theme.muted_foreground),
        )
}

/// Rótulo de seção dentro de um painel ("Como refinar", "Menções: 2").
fn label(text: SharedString, cx: &App) -> Div {
    div()
        .text_caption()
        .line_height(relative(CANVAS_LINE_HEIGHT))
        .text_color(cx.theme().muted_foreground)
        .child(text)
}

/// O texto com os trechos `matches` no tom da busca.
fn highlighted(text: String, matches: &[Range<usize>], cx: &App) -> StyledText {
    let style = HighlightStyle {
        background_color: Some(crate::theme::found(cx)),
        color: Some(cx.theme().foreground),
        ..HighlightStyle::default()
    };
    let highlights: Vec<(Range<usize>, HighlightStyle)> = matches
        .iter()
        .filter(|range| text.get((*range).clone()).is_some())
        .map(|range| (range.clone(), style))
        .collect();
    StyledText::new(text).with_highlights(highlights)
}

/// Linha de texto apagado, para vistas sem nada a mostrar.
fn hint(text: SharedString, cx: &App) -> Div {
    div()
        .px_3()
        .py_1()
        .text_color(cx.theme().muted_foreground)
        .child(text)
}

/// Botão secundário dos estados vazios, nas medidas do canvas.
fn action_button(id: impl Into<ElementId>, label: SharedString, cx: &App) -> Button {
    let theme = cx.theme();
    Button::new(id)
        .outline()
        .h(zoomed(cx, BUTTON_HEIGHT))
        .px(zoomed(cx, 14.))
        .text_size(zoomed(cx, TEXT_BODY))
        .bg(theme.popover)
        .border_color(theme.input)
        .child(label)
}

/// O clique que roda um comando registrado na área de trabalho.
pub(crate) fn run_command(
    command: &'static str,
    workspace: &WeakEntity<Workspace>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let workspace = workspace.clone();
    move |_, window, cx| {
        workspace
            .update(cx, |workspace, cx| {
                crate::commands::shell::run(workspace, command, window, cx)
            })
            .ok();
    }
}

/// Botão secundário que roda um comando registrado.
fn command_action(
    id: &'static str,
    command: &'static str,
    label: &'static str,
    workspace: &WeakEntity<Workspace>,
    cx: &App,
) -> Button {
    action_button(id, crate::i18n::t(label), cx).on_click(run_command(command, workspace))
}

/// Botão que roda um comando registrado e, ao lado, o atalho lido do
/// registro, como teclas.
pub(crate) fn command_button(
    id: &'static str,
    command: &'static str,
    label: &'static str,
    workspace: &WeakEntity<Workspace>,
    cx: &App,
) -> Div {
    div()
        .h_flex()
        .gap(zoomed(cx, SPACE_2))
        .child(command_action(id, command, label, workspace, cx))
        .children(
            crate::workspace::render::shortcut(command, cx)
                .map(|keys| crate::keycaps::keycaps(&keys, cx)),
        )
}

/// A ação principal de um estado vazio: botão cheio com o ícone e, ao lado,
/// o atalho do comando como teclas.
pub(crate) fn primary_command(
    id: &'static str,
    icon: IconName,
    command: &'static str,
    label: &'static str,
    workspace: &WeakEntity<Workspace>,
    cx: &App,
) -> Div {
    let button = Button::new(id)
        .primary()
        .h(zoomed(cx, BUTTON_HEIGHT))
        .px(zoomed(cx, 14.))
        .gap(zoomed(cx, SPACE_2))
        .text_size(zoomed(cx, TEXT_BODY))
        .font_semibold()
        .child(Icon::new(icon).size(zoomed(cx, 15.)))
        .child(crate::i18n::t(label))
        .on_click(run_command(command, workspace));
    div()
        .h_flex()
        .gap(zoomed(cx, SPACE_2))
        .child(button)
        .children(
            crate::workspace::render::shortcut(command, cx)
                .map(|keys| crate::keycaps::keycaps(&keys, cx)),
        )
}

/// O estado vazio dos painéis: ícone em caixa, título, uma frase e, onde há
/// comando que caiba, uma ação.
pub(crate) fn empty_state(
    icon: IconName,
    title: SharedString,
    text: SharedString,
    action: Option<AnyElement>,
    cx: &App,
) -> Div {
    let theme = cx.theme();
    let secondary = theme.secondary_foreground;
    div()
        .v_flex()
        .items_start()
        .gap(zoomed(cx, SPACE_2))
        .px(zoomed(cx, SPACE_4))
        .py(zoomed(cx, EMPTY_PADDING_Y))
        .line_height(relative(CANVAS_LINE_HEIGHT))
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(zoomed(cx, EMPTY_ICON_BOX))
                .rounded(px(RADIUS_LG))
                .border_1()
                .border_color(theme.border)
                .bg(theme.popover)
                .child(
                    Icon::new(icon)
                        .size(zoomed(cx, EMPTY_ICON))
                        .text_color(secondary),
                ),
        )
        .child(
            div()
                .mt(zoomed(cx, SPACE_1))
                .text_size(zoomed(cx, TEXT_LARGE))
                .font_semibold()
                .child(title),
        )
        .children((!text.is_empty()).then(|| {
            div()
                .text_size(zoomed(cx, TEXT_SMALL))
                .line_height(relative(SNIPPET_LINE_HEIGHT))
                .text_color(secondary)
                .child(text)
        }))
        .children(action.map(|button| div().mt(zoomed(cx, SPACE_2)).child(button)))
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
