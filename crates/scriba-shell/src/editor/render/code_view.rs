//! Blocos de código desenhados por um renderizador registrado para a linguagem.

use std::rc::Rc;

use gpui_kit::*;
use scriba_core::preview::{self, Unit, UnitKind};
use scriba_core::vault::VaultPath;

use super::Row;
use crate::editor::MarkdownEditor;

/// O que um renderizador recebe para desenhar um bloco de código.
pub struct CodeBlock {
    pub language: String,
    /// O conteúdo, sem as cercas.
    pub body: String,
    /// A nota embutida de onde o bloco vem; `None` na nota aberta.
    pub origin: Option<VaultPath>,
    /// Falso dentro de um embed, onde nada é clicável.
    pub interactive: bool,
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
        };
        renderer(&block, window, cx)
    }
}
