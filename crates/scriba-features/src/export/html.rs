//! Passe sobre os eventos do pulldown-cmark que escreve o corpo em HTML.

use std::cell::RefCell;
use std::ops::Range;

use pulldown_cmark::{CodeBlockKind, CowStr, Event, LinkType, Parser, Tag, TagEnd};

use super::callouts::Callouts;
use super::embed::{Pending, Scope, is_embed, render};
use super::{Host, LATER, results};
use scriba_core::blocks::BlockResult;
use scriba_core::markup;
use scriba_core::preview::parser_options;
use scriba_core::vault::VaultPath;

pub(super) fn escape(text: &str) -> String {
    let mut out = String::new();
    pulldown_cmark::html::push_html(&mut out, [Event::Text(text.into())].into_iter());
    out
}

/// Como `escape`, para valores entre aspas de atributos.
pub(super) fn attr(text: &str) -> String {
    escape(text).replace('"', "&quot;").replace('\'', "&#39;")
}

/// Marcador `==` de um realce: abre ou fecha.
struct Marker {
    range: Range<usize>,
    open: bool,
}

fn markers(source: &str) -> Vec<Marker> {
    let code = markup::code_ranges(source);
    markup::highlights(source, &code, &[])
        .into_iter()
        .flat_map(|h| {
            [
                Marker {
                    range: h.start..h.start + 2,
                    open: true,
                },
                Marker {
                    range: h.end - 2..h.end,
                    open: false,
                },
            ]
        })
        .collect()
}

/// O HTML de um texto que não é do vault: nada nele abre um endereço nem puxa
/// outra nota.
pub(super) fn outside(text: &str) -> String {
    struct Nobody;
    impl Host for Nobody {}
    let Ok(nowhere) = VaultPath::new("x.md") else {
        return escape(text);
    };
    let later = RefCell::default();
    let mut scope = Scope::root(&Nobody, &nowhere, &later);
    scope.outside = true;
    body(text, &scope)
}

/// Corpo HTML da nota, sem frontmatter nem comentários.
pub(super) fn body(source: &str, scope: &Scope) -> String {
    let source = without_comments(source);
    let markers = markers(&source);
    let mut events = Vec::new();
    let mut in_metadata = false;
    let mut in_internal = false;
    let mut callouts = Callouts::default();
    let mut image: Option<Pending> = None;
    let mut code: Option<(CowStr<'_>, String)> = None;
    for (event, range) in Parser::new_ext(&source, parser_options()).into_offset_iter() {
        let Some(event) = callouts.take(event, &range, &source, &mut events) else {
            continue;
        };
        match event {
            Event::Start(Tag::MetadataBlock(_)) => in_metadata = true,
            Event::End(TagEnd::MetadataBlock(_)) => in_metadata = false,
            _ if in_metadata => {}
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info))) if !info.is_empty() => {
                code = Some((info, String::new()));
            }
            Event::Text(text) if code.is_some() => {
                if let Some((_, body)) = code.as_mut() {
                    body.push_str(&text);
                }
            }
            Event::End(TagEnd::CodeBlock) if code.is_some() => {
                if let Some((info, body)) = code.take() {
                    code_block(scope, info, body, &mut events);
                }
            }
            Event::Start(Tag::Image {
                link_type,
                dest_url,
                ..
            }) => {
                image = Some(Pending {
                    link_type,
                    dest: dest_url.into_string(),
                    text: String::new(),
                    range,
                });
            }
            Event::End(TagEnd::Image) => {
                if let Some(pending) = image.take() {
                    events.push(render(scope, pending, &source));
                }
            }
            _ if image.is_some() => {
                if let Some(pending) = image.as_mut() {
                    match event {
                        Event::Text(t) | Event::Code(t) | Event::InlineHtml(t) => {
                            pending.text.push_str(&t)
                        }
                        Event::SoftBreak | Event::HardBreak => pending.text.push(' '),
                        _ => {}
                    }
                }
            }
            Event::End(TagEnd::Paragraph) => close_paragraph(&mut events),
            Event::Start(Tag::Link {
                link_type,
                ref dest_url,
                ..
            }) if scope.outside || drops_link(link_type, dest_url) => {
                in_internal = true;
            }
            Event::End(TagEnd::Link) if in_internal => in_internal = false,
            Event::Html(text) | Event::InlineHtml(text) => events.push(Event::Text(text)),
            Event::Text(text) => highlight(&source, text, range, &markers, &mut events),
            other => events.push(other),
        }
    }
    let mut out = String::new();
    pulldown_cmark::html::push_html(&mut out, events.into_iter());
    out
}

/// Um bloco com linguagem: o resultado do Host ou o código escapado.
fn code_block<'a>(scope: &Scope, info: CowStr<'a>, body: String, out: &mut Vec<Event<'a>>) {
    let language = info.split_whitespace().next().unwrap_or_default();
    match scope.host.block(language, &body, scope.from) {
        Some(BlockResult::Later(run)) => {
            scope.later.borrow_mut().push(run);
            out.push(Event::Html(LATER.into()));
        }
        Some(result) => out.push(Event::Html(results::render(result).into())),
        None => {
            out.push(Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info))));
            out.push(Event::Text(body.into()));
            out.push(Event::End(TagEnd::CodeBlock));
        }
    }
}

/// Fecha o parágrafo, salvo quando só tem um embed: aí o `<p>` some.
fn close_paragraph(events: &mut Vec<Event<'_>>) {
    let n = events.len();
    let lone = n >= 2
        && matches!(events.get(n - 2), Some(Event::Start(Tag::Paragraph)))
        && events.last().is_some_and(is_embed);
    if lone {
        events.remove(n - 2);
    } else {
        events.push(Event::End(TagEnd::Paragraph));
    }
}

/// O link vira texto do rótulo, salvo e-mail e http, https ou mailto: internos
/// e esquemas perigosos (javascript:, data:, file:) não saem como `<a href>`.
fn drops_link(link_type: LinkType, dest: &str) -> bool {
    if link_type == LinkType::Email {
        return false;
    }
    let dest = dest.trim_start().to_ascii_lowercase();
    let allowed = ["http://", "https://", "mailto:"];
    matches!(link_type, LinkType::WikiLink { .. }) || !allowed.iter().any(|s| dest.starts_with(s))
}

/// A nota sem os comentários `%%`.
fn without_comments(source: &str) -> String {
    let code = markup::code_ranges(source);
    let mut out = String::with_capacity(source.len());
    let mut from = 0;
    for comment in markup::comments(source, &code) {
        out.push_str(source.get(from..comment.start).unwrap_or_default());
        from = comment.end;
    }
    out.push_str(source.get(from..).unwrap_or_default());
    out
}

/// Troca os `==` dentro de um texto por `<mark>` e `</mark>`.
fn highlight<'a>(
    source: &str,
    text: CowStr<'a>,
    range: Range<usize>,
    markers: &[Marker],
    out: &mut Vec<Event<'a>>,
) {
    let plain = source.get(range.clone()) == Some(&text);
    let inside: Vec<&Marker> = markers
        .iter()
        .filter(|m| m.range.start >= range.start && m.range.end <= range.end)
        .collect();
    if !plain || inside.is_empty() {
        out.push(Event::Text(text));
        return;
    }
    let mut from = range.start;
    for marker in inside {
        push_text(source, from..marker.range.start, out);
        let tag = if marker.open { "<mark>" } else { "</mark>" };
        out.push(Event::Html(tag.into()));
        from = marker.range.end;
    }
    push_text(source, from..range.end, out);
}

fn push_text<'a>(source: &str, range: Range<usize>, out: &mut Vec<Event<'a>>) {
    if let Some(text) = source.get(range).filter(|t| !t.is_empty()) {
        out.push(Event::Text(text.to_string().into()));
    }
}
