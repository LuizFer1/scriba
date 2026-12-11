use super::blocks::{code_body, parser_options};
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
        SpanKind::Bold => 2,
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

    let mut spans = Vec::new();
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
