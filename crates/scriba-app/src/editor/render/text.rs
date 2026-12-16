//! Folhas de texto: o contexto de desenho, o parágrafo e o texto de uma unidade.

use std::collections::HashMap;
use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::base::text::TextViewStyle;
use gpui_kit::base::text::editor_host::{
    BlockNode, FlowPosition, ImageNode, InlineNode, Paragraph, RenderContext, TextMark,
};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;
use scriba_core::preview::{DisplayText, Link, Role, UnitKind};
use scriba_core::vault::VaultPath;

use super::Row;
use super::media::is_image_path;
use crate::editor::{EditorMode, LeafText, MarkdownEditor};

/// Cores por trecho do texto exibido.
type Colored = Vec<(Range<usize>, Hsla)>;

/// A parte de `whole` dentro de um pedaço que começa em `start` com `len`
/// bytes, contada a partir do pedaço.
fn local_range(whole: &Range<usize>, start: usize, len: usize) -> Option<Range<usize>> {
    let range = whole.start.max(start)..whole.end.min(start + len);
    (!range.is_empty()).then(|| range.start - start..range.end - start)
}

impl MarkdownEditor {
    pub(super) fn render_context(&self, cx: &App) -> RenderContext {
        let theme = cx.theme();
        let style: TextViewStyle = RenderContext::from_app(cx)
            .style()
            .clone()
            .with_link(theme.link)
            .with_foreground(theme.foreground)
            .with_muted_foreground(theme.muted_foreground)
            .with_border(theme.border);
        RenderContext::from_app(cx)
            .with_style(style)
            .with_body_font_size(self.appearance.font_size)
    }

    /// Os intervalos, na origem, dos links que não levam a lugar nenhum.
    pub(super) fn missing_links(
        &self,
        links: &[Link],
        origin: Option<&VaultPath>,
    ) -> Vec<Range<usize>> {
        links
            .iter()
            .filter(|link| {
                !self
                    .resources
                    .link_resolves(&link.target, link.wiki, origin)
            })
            .map(|link| link.range.clone())
            .collect()
    }

    /// Monta o parágrafo de uma folha e registra o texto para o hit-test.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn paragraph(
        &mut self,
        row: &Row,
        part: usize,
        display: &DisplayText,
        chips: &[(Range<usize>, bool)],
        missing: &[Range<usize>],
        struck: bool,
        cx: &App,
    ) -> (Paragraph, Colored, Colored) {
        let theme = cx.theme();
        let code_unit = matches!(row.unit.kind, UnitKind::Code { .. });
        let source_mode = self.mode == EditorMode::Source;
        // Texto em composição aparece sublinhado.
        let marked = self
            .marked
            .as_ref()
            .filter(|_| row.keyed)
            .map(|range| display.to_display(range.start)..display.to_display(range.end));

        // O GPUI só sublinha de um jeito: a diferença fica na cor.
        let missing: Vec<_> = missing
            .iter()
            .map(|range| display.to_display(range.start)..display.to_display(range.end))
            .collect();
        let mut paragraph = Paragraph::default();
        let mut colors = Vec::new();
        let mut highlights = Vec::new();
        let mut text = String::new();
        let mut marks: Vec<(Range<usize>, TextMark)> = Vec::new();
        // Onde o trecho de texto aberto começa no texto exibido: as imagens
        // dividem a folha, e as marcas contam a partir de cada pedaço.
        let mut chunk = 0;
        let flush = |paragraph: &mut Paragraph,
                     text: &mut String,
                     marks: &mut Vec<(Range<usize>, TextMark)>,
                     chunk: usize| {
            if text.is_empty() {
                return;
            }
            if let Some(range) = marked
                .as_ref()
                .and_then(|marked| local_range(marked, chunk, text.len()))
            {
                marks.push((range, TextMark::default().underline()));
            }
            paragraph.push(InlineNode::new(std::mem::take(text)).marks(std::mem::take(marks)));
        };
        for run in &display.runs {
            if let Some(image) = run.image.and_then(|ix| row.unit.images.get(ix)) {
                flush(&mut paragraph, &mut text, &mut marks, chunk);
                let mut node = ImageNode::default();
                node.url = image.target.clone().into();
                node.alt = Some(image.alt.clone().into());
                paragraph.push(InlineNode::image(node));
                chunk = run.range.end;
                continue;
            }
            let start = text.len();
            text.push_str(&display.text[run.range.clone()]);
            let range = start..text.len();
            let style = run.style;
            let chip = chips.iter().find(|(chip, _)| *chip == run.range);
            let highlight = style.highlight.then(|| crate::theme::highlight(cx));
            if let Some(color) = highlight {
                highlights.push((run.range.clone(), color));
            }
            let mark = TextMark {
                bold: style.bold,
                italic: style.italic,
                strikethrough: style.strikethrough || struck,
                // A etiqueta usa a pastilha do código.
                code: chip.is_some() || (style.code && !code_unit && !source_mode),
                underline: style.link && run.role == Role::Content,
                highlight,
                ..TextMark::default()
            };
            if mark != TextMark::default() {
                marks.push((range, mark));
            }
            if let Some((_, overdue)) = chip {
                let color = if *overdue {
                    theme.danger
                } else {
                    theme.muted_foreground
                };
                colors.push((run.range.clone(), color));
            } else if run.role == Role::Marker
                || style.comment
                || (style.link && missing.iter().any(|link| link.contains(&run.range.start)))
            {
                colors.push((run.range.clone(), theme.muted_foreground));
            } else if style.link {
                colors.push((run.range.clone(), theme.link));
            }
        }
        flush(&mut paragraph, &mut text, &mut marks, chunk);
        if row.keyed || !missing.is_empty() {
            paragraph = paragraph.with_leaf_key(row.leaf_key(part));
        }
        (paragraph, colors, highlights)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn render_text(
        &mut self,
        row: &Row,
        part: usize,
        display: DisplayText,
        chips: &[(Range<usize>, bool)],
        links: Vec<Link>,
        struck: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let missing = self.missing_links(&links, row.origin);
        let (paragraph, colors, highlights) =
            self.paragraph(row, part, &display, chips, &missing, struck, cx);
        let key = row.leaf_key(part);
        // Links sem destino numa nota embutida também precisam da cor.
        let tracked = row.keyed || !missing.is_empty();
        let mut context = self.render_context(cx);
        if tracked {
            context = context.with_foreground_ranges(key, colors.clone());
        }
        if !row.unit.images.is_empty() {
            let paths: HashMap<String, PathBuf> = row
                .unit
                .images
                .iter()
                // Uma nota embutida não é arquivo de imagem.
                .filter(|image| !image.embed || is_image_path(&image.target))
                .filter_map(|image| {
                    Some((image.target.clone(), self.resolve_image(&image.target)?))
                })
                .collect();
            let paths = Arc::new(paths);
            // Só arquivos locais: abrir uma nota não pode buscar nada na rede.
            context = context.with_image_source(move |url| {
                paths.get(url.as_ref()).cloned().unwrap_or_default().into()
            });
        }
        let node = BlockNode::Paragraph(paragraph);
        let flow = FlowPosition::at(&[&node], 0, true);
        let id: ElementId = if row.keyed {
            ("leaf", key).into()
        } else {
            ("embed-leaf", row.ix).into()
        };
        let element = node.render_with_id(id, flow, &context, window, cx);
        if tracked {
            self.frame.texts.insert(
                key,
                LeafText {
                    display,
                    links,
                    origin: row.origin.cloned(),
                    missing,
                    revealed: row.revealed,
                    colors,
                    highlights,
                },
            );
        }
        element
    }
}

#[cfg(test)]
mod tests {
    use super::local_range;

    #[test]
    fn marks_are_counted_from_each_text_chunk() {
        // "antes " + imagem (3 bytes) + " depois"
        assert_eq!(local_range(&(2..4), 0, 6), Some(2..4));
        assert_eq!(local_range(&(2..4), 9, 7), None);
        assert_eq!(local_range(&(10..12), 0, 6), None);
        assert_eq!(local_range(&(10..12), 9, 7), Some(1..3));
        assert_eq!(local_range(&(4..12), 0, 6), Some(4..6));
        assert_eq!(local_range(&(4..12), 9, 7), Some(0..3));
    }
}
