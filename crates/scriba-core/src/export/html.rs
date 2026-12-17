//! Passe sobre os eventos do pulldown-cmark que escreve o corpo em HTML.

use std::ops::Range;

use pulldown_cmark::{CowStr, Event, LinkType, Parser, Tag, TagEnd};

use super::callouts::Callouts;
use crate::markup;
use crate::preview::blocks::parser_options;

pub(super) fn escape(text: &str) -> String {
    let mut out = String::new();
    pulldown_cmark::html::push_html(&mut out, [Event::Text(text.into())].into_iter());
    out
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

/// Corpo HTML da nota, sem frontmatter nem comentários.
pub(super) fn body(source: &str) -> String {
    let source = without_comments(source);
    let markers = markers(&source);
    let mut events = Vec::new();
    let mut in_metadata = false;
    let mut in_internal = false;
    let mut callouts = Callouts::default();
    for (event, range) in Parser::new_ext(&source, parser_options()).into_offset_iter() {
        let Some(event) = callouts.take(event, &range, &source, &mut events) else {
            continue;
        };
        match event {
            Event::Start(Tag::MetadataBlock(_)) => in_metadata = true,
            Event::End(TagEnd::MetadataBlock(_)) => in_metadata = false,
            _ if in_metadata => {}
            Event::Start(Tag::Link {
                link_type,
                ref dest_url,
                ..
            }) if drops_link(link_type, dest_url) => {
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
