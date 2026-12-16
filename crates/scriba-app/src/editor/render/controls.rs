//! Controles que acompanham o conteúdo: guias de lista, alça do item e botão
//! Copiar do bloco de código. Nenhum aparece no modo Fonte.

use gpui_kit::assets::IconName;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme as _, Icon, Root, WindowExt as _};
use gpui_kit::*;
use scriba_core::preview::UnitKind;

use super::Row;
use super::row::{FOLD_GROUP, QUOTE_BAR};
use crate::editor::{EditorMode, MarkdownEditor};

/// Grupo de hover do bloco de código, que mostra o botão Copiar.
pub(super) const CODE_GROUP: &str = "code-block";

impl MarkdownEditor {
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
        let column = self.appearance.font_size * 1.6;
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
        let ix = row.ix;
        let width = self.appearance.font_size * 1.4;
        let column = self.appearance.font_size * 1.6;
        let quotes = QUOTE_BAR * f32::from(unit.quote_depth);
        Some(
            div()
                .debug_selector(move || format!("item-handle-{ix}"))
                .absolute()
                .left(quotes + column * f32::from(unit.list_depth - 1) - width * 2.)
                .w(width)
                .h(line)
                .flex()
                .items_center()
                .justify_center()
                .text_color(cx.theme().muted_foreground)
                .opacity(0.)
                .group_hover(FOLD_GROUP, |this| this.opacity(1.))
                .child(Icon::new(IconName::GripVertical).size(width * 0.6))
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
