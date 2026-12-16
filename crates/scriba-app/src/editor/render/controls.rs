//! Controles que acompanham o conteúdo: guias de lista, alça do item e botão
//! Copiar do bloco de código. Nenhum aparece no modo Fonte.

use gpui_kit::assets::IconName;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme as _, Icon, Root, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_core::preview::UnitKind;

use super::Row;
use super::row::{FOLD_GROUP, QUOTE_BAR};
use crate::editor::{EditorMode, MarkdownEditor};

/// Grupo de hover do bloco de código, que mostra o botão Copiar.
pub(super) const CODE_GROUP: &str = "code-block";

/// O item que a alça está arrastando, pelo começo da linha dele.
#[derive(Clone)]
struct DraggedItem {
    editor: EntityId,
    line: usize,
}

impl Render for DraggedItem {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .p(px(4.))
            .rounded(theme.radius)
            .bg(theme.popover)
            .text_color(theme.muted_foreground)
            .child(Icon::new(IconName::GripVertical))
    }
}

impl MarkdownEditor {
    /// As linhas de item aceitam uma alça solta sobre elas e se destacam com o
    /// arrasto por cima.
    pub(super) fn with_item_drop(&self, element: Div, row: &Row, cx: &mut Context<Self>) -> Div {
        if row.revealed
            || !row.keyed
            || row.unit.marker.is_none()
            || self.mode == EditorMode::Source
        {
            return element;
        }
        let target = row.unit.range.start;
        let (accent, id) = (cx.theme().accent, cx.entity_id());
        element
            .drag_over::<DraggedItem>(move |style, dragged, _, _| match dragged.editor == id {
                true => style.bg(accent),
                false => style,
            })
            .on_drop(cx.listener(move |this, dragged: &DraggedItem, _, cx| {
                cx.stop_propagation();
                // Uma alça de outro painel não vale aqui: os deslocamentos são de outro texto.
                if dragged.editor == cx.entity_id() {
                    this.move_item_to(dragged.line, target, cx);
                }
            }))
    }

    /// Uma linha vertical por nível de ancestral, na coluna do marcador do pai.
    pub(super) fn render_list_guides(
        &self,
        row: &Row,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let levels = row.unit.list_depth.checked_sub(1).filter(|n| *n > 0)?;
        if !row.keyed || self.mode == EditorMode::Source {
            return None;
        }
        let ix = row.ix;
        let column = self.list_column();
        let border = cx.theme().border;
        let guides = (0..levels).map(|level| {
            div()
                .absolute()
                .left(column * f32::from(level) + column * 0.5)
                .top_0()
                .bottom_0()
                .w(px(1.))
                .bg(border)
        });
        Some(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(QUOTE_BAR * f32::from(row.unit.quote_depth))
                .debug_selector(move || format!("list-guide-{ix}"))
                .children(guides)
                .into_any_element(),
        )
    }

    /// A alça à esquerda do marcador, ao lado da seta de dobra; só aparece ao pairar.
    pub(super) fn render_item_handle(
        &self,
        row: &Row,
        line: Pixels,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let unit = row.unit;
        if row.revealed || !row.keyed || unit.marker.is_none() || self.mode == EditorMode::Source {
            return None;
        }
        let (ix, line_start, editor) = (row.ix, unit.range.start, cx.entity_id());
        let width = self.control_width();
        let room = self.gutter_room(unit.quote_depth);
        Some(
            div()
                .id(("item-handle", ix))
                .debug_selector(move || format!("item-handle-{ix}"))
                .absolute()
                .left((-width * 2.).max(-room))
                .w(width)
                .h(line)
                .flex()
                .items_center()
                .justify_center()
                .text_color(cx.theme().muted_foreground)
                .opacity(0.)
                .group_hover(FOLD_GROUP, |this| this.opacity(1.))
                .child(Icon::new(IconName::GripVertical).size(width * 0.6))
                .when(self.mode != EditorMode::Reading, |this| {
                    let dragged = DraggedItem {
                        editor,
                        line: line_start,
                    };
                    this.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_drag(dragged, |dragged, _, _, cx| cx.new(|_| dragged.clone()))
                })
                .into_any_element(),
        )
    }

    /// O botão Copiar no canto do bloco de código; aparece ao pairar no bloco.
    pub(super) fn render_code_copy(&self, row: &Row, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !matches!(row.unit.kind, UnitKind::Code { .. })
            || !row.keyed
            || self.mode == EditorMode::Source
        {
            return None;
        }
        let ix = row.ix;
        let theme = cx.theme();
        Some(
            div()
                .id(("code-copy", ix))
                .debug_selector(move || format!("code-copy-{ix}"))
                .absolute()
                .top(px(4.))
                .right(px(6.))
                .px(px(6.))
                .py(px(2.))
                .rounded(px(4.))
                .cursor_pointer()
                .text_size(self.appearance.font_size * 0.8)
                .text_color(theme.muted_foreground)
                .bg(theme.background)
                .opacity(0.)
                .group_hover(CODE_GROUP, |this| this.opacity(1.))
                .child(self.labels.copy.clone())
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.copy_code_unit(ix, cx);
                        // Sem a raiz do app (testes) não há onde mostrar o aviso.
                        if window.root::<Root>().flatten().is_some() {
                            let notice = Notification::new().message(this.labels.copied.clone());
                            window.push_notification(notice, cx);
                        }
                    }),
                )
                .into_any_element(),
        )
    }
}
