use super::blocks::{code_body, parser_options};
use crate::markup;
use std::ops::Range;

use pulldown_cmark::{Event, LinkType, Parser, Tag};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpanKind {
    Bold,
    Italic,
    Strikethrough,
    Code,
    Link,
    WikiLink,
    Highlight,
    Comment,
}

/// Um trecho formatado: o intervalo inteiro e o que há entre os marcadores.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InlineSpan {
    pub kind: SpanKind,
    pub range: Range<usize>,
    pub content: Range<usize>,
}

/// O que há entre os marcadores. Os eventos dos filhos não bastam: a barra de
/// um escape (`\#`) fica fora deles.
fn span_content(
    source: &str,
    kind: SpanKind,
    range: &Range<usize>,
    children: Option<Range<usize>>,
) -> Range<usize> {
    let marker = match kind {
        SpanKind::Bold | SpanKind::Highlight | SpanKind::Comment => 2,
        SpanKind::Italic => 1,
        SpanKind::Strikethrough => {
            range.len() - source[range.clone()].trim_start_matches('~').len()
        }
        // `[texto](alvo)`: só o fim do texto depende dos filhos.
        SpanKind::Link => {
            let start = range.start + 1;
            return start..children.map_or(start, |children| children.end.max(start));
        }
        SpanKind::WikiLink | SpanKind::Code => {
            let start = range.start + 1;
            return children.unwrap_or(start..start);
        }
    };
    range.start + marker..range.end - marker
}

/// Realces e comentários, em ordem e sem sobreposição. Um comentário sem par
/// não tem marcador de fechamento.
pub(super) fn mark_spans(source: &str) -> Vec<InlineSpan> {
    // Sem marcadores, nada a procurar: poupa a leitura do Markdown a cada tecla.
    if !source.contains("%%") && !source.contains("==") {
        return Vec::new();
    }
    let code = markup::code_ranges(source);
    let comments = markup::comments(source, &code);
    let highlights = markup::highlights(source, &code, &comments);
    let mut spans: Vec<_> = comments
        .into_iter()
        .map(|range| (SpanKind::Comment, range))
        .chain(
            highlights
                .into_iter()
                .map(|range| (SpanKind::Highlight, range)),
        )
        .map(|(kind, range)| {
            let closed = range.len() >= 4
                && source[range.clone()].ends_with(match kind {
                    SpanKind::Comment => "%%",
                    _ => "==",
                });
            let end = if closed { range.end - 2 } else { range.end };
            InlineSpan {
                kind,
                content: (range.start + 2).min(end)..end,
                range,
            }
        })
        .collect();
    spans.sort_by_key(|span| span.range.start);
    spans
}

/// Todos os trechos formatados do documento, inclusive os aninhados.
pub fn inline_spans(source: &str) -> Vec<InlineSpan> {
    struct Open {
        kind: Option<SpanKind>,
        range: Range<usize>,
        content: Option<Range<usize>>,
    }
    // O conteúdo de quem está aberto vai do primeiro ao último filho.
    fn cover(open: &mut [Open], child: &Range<usize>) {
        for parent in open {
            let content = parent.content.get_or_insert_with(|| child.clone());
            content.start = content.start.min(child.start);
            content.end = content.end.max(child.end);
        }
    }

    let mut spans = mark_spans(source);
    let mut open: Vec<Open> = Vec::new();
    for (event, range) in Parser::new_ext(source, parser_options()).into_offset_iter() {
        match event {
            Event::Start(tag) => {
                cover(&mut open, &range);
                let kind = match tag {
                    Tag::Strong => Some(SpanKind::Bold),
                    Tag::Emphasis => Some(SpanKind::Italic),
                    Tag::Strikethrough => Some(SpanKind::Strikethrough),
                    Tag::Link {
                        link_type: LinkType::WikiLink { .. },
                        ..
                    } => Some(SpanKind::WikiLink),
                    Tag::Link { .. } => Some(SpanKind::Link),
                    _ => None,
                };
                open.push(Open {
                    kind,
                    range,
                    content: None,
                });
            }
            Event::End(_) => {
                if let Some(done) = open.pop()
                    && let Some(kind) = done.kind
                {
                    spans.push(InlineSpan {
                        kind,
                        content: span_content(source, kind, &done.range, done.content),
                        range: done.range,
                    });
                }
            }
            Event::Code(_) => {
                cover(&mut open, &range);
                spans.push(InlineSpan {
                    kind: SpanKind::Code,
                    content: code_body(source, range.clone()),
                    range,
                });
            }
            _ => cover(&mut open, &range),
        }
    }
    spans
}
