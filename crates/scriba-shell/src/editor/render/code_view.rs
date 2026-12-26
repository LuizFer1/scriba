//! Blocos de código desenhados por um renderizador registrado para a linguagem.

use std::rc::Rc;

use gpui_kit::*;
use scriba_core::preview::{self, Unit, UnitKind};
use scriba_core::vault::VaultPath;

use super::Row;
use crate::editor::{EditorMode, MarkdownEditor};

/// O que um renderizador recebe para desenhar um bloco de código.
pub struct CodeBlock {
    pub language: String,
    /// O conteúdo, sem as cercas.
    pub body: String,
    /// A nota embutida de onde o bloco vem; `None` na nota aberta.
    pub origin: Option<VaultPath>,
    /// Falso dentro de um embed, onde nada é clicável.
    pub interactive: bool,
    /// A posição do bloco entre as unidades da nota, que não muda enquanto se
    /// digita dentro dele. Só identifica o bloco quando `editing`.
    pub unit: usize,
    /// O cursor está no bloco, e o desenho aparece embaixo do código.
    pub editing: bool,
}

pub type CodeRenderer = Rc<dyn Fn(&CodeBlock, &mut Window, &mut App) -> AnyElement>;

impl MarkdownEditor {
    /// O renderizador da linguagem do bloco, se há um e o bloco não está
    /// revelado.
    pub(super) fn code_renderer(&self, unit: &Unit, revealed: bool) -> Option<CodeRenderer> {
        match &unit.kind {
            UnitKind::Code {
                language: Some(language),
            } if !revealed => self.resources.code_renderer(language),
            _ => None,
        }
    }

    pub(super) fn render_code_view(
        &self,
        row: &Row,
        renderer: &CodeRenderer,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let language = match &row.unit.kind {
            UnitKind::Code { language } => language.clone().unwrap_or_default(),
            _ => String::new(),
        };
        let block = CodeBlock {
            language,
            body: preview::code_body(&row.source[row.unit.range.clone()]).to_owned(),
            origin: row.origin.cloned(),
            interactive: row.keyed,
            unit: row.ix,
            editing: row.revealed,
        };
        renderer(&block, window, cx)
    }

    /// O bloco revelado no Live, com o desenho embaixo se o renderizador da
    /// linguagem acompanha a digitação.
    pub(super) fn with_live_view(
        &self,
        row: &Row,
        code: AnyElement,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let renderer = match &row.unit.kind {
            UnitKind::Code {
                language: Some(language),
            } if row.revealed && self.mode == EditorMode::LivePreview => {
                self.resources.live_code_renderer(language)
            }
            _ => None,
        };
        let Some(renderer) = renderer else {
            return code;
        };
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(code)
            .child(self.render_code_view(row, &renderer, window, cx))
            .into_any_element()
    }
}
