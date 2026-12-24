//! Callouts (`> [!tipo] Título`): a citação vira um `<div>` com título e corpo.

use std::ops::Range;

use pulldown_cmark::{Event, Tag, TagEnd};

use super::html::escape;
use scriba_core::preview::parse_header;

/// Onde o passe está: quais citações abertas são callouts e se o cabeçalho
/// (primeira linha do primeiro parágrafo) ainda está sendo descartado.
#[derive(Default)]
pub(super) struct Callouts {
    open: Vec<bool>,
    in_header: bool,
    /// O cabeçalho era um título setext que continuou em outra linha: o fim vira `</p>`.
    demote: bool,
    /// O cabeçalho que está sendo descartado é um título setext.
    heading: bool,
}

impl Callouts {
    /// Consome o evento quando é do callout; devolve-o quando segue o caminho normal.
    pub(super) fn take<'a>(
        &mut self,
        event: Event<'a>,
        range: &Range<usize>,
        source: &str,
        out: &mut Vec<Event<'a>>,
    ) -> Option<Event<'a>> {
        match event {
            Event::Start(Tag::BlockQuote(_)) => match opening(source, range.start) {
                Some(html) => {
                    self.open.push(true);
                    self.in_header = true;
                    self.heading = false;
                    self.demote = false;
                    out.push(Event::Html(html.into()));
                    None
                }
                None => {
                    self.open.push(false);
                    Some(event)
                }
            },
            Event::End(TagEnd::BlockQuote(_)) => match self.open.pop() {
                Some(true) => {
                    self.in_header = false;
                    out.push(Event::Html("</div>\n".into()));
                    None
                }
                _ => Some(event),
            },
            Event::End(TagEnd::Heading(_)) if self.demote => {
                self.demote = false;
                Some(Event::End(TagEnd::Paragraph))
            }
            _ if self.in_header => {
                match event {
                    Event::Start(Tag::Heading { .. }) => self.heading = true,
                    Event::SoftBreak | Event::HardBreak => {
                        out.push(Event::Start(Tag::Paragraph));
                        self.in_header = false;
                        self.demote = std::mem::take(&mut self.heading);
                    }
                    Event::End(TagEnd::Paragraph | TagEnd::Heading(_)) => {
                        self.in_header = false;
                        self.heading = false;
                    }
                    _ => {}
                }
                None
            }
            _ => Some(event),
        }
    }
}

/// Abertura do `<div>` e título, se a citação em `start` começa com um cabeçalho de callout.
fn opening(source: &str, start: usize) -> Option<String> {
    let line = source.get(start..)?.lines().next()?;
    let header = parse_header(line)?;
    // Um `>` a mais antes do marcador é uma citação aninhada: o cabeçalho é dela.
    if line.get(..header.marker.start)?.matches('>').count() != 1 {
        return None;
    }
    let name = header.kind.name();
    let title = line.get(header.title).filter(|t| !t.is_empty());
    Some(format!(
        "<div class=\"callout callout-{name}\">\n<div class=\"callout-title\">{}</div>\n",
        escape(title.unwrap_or(name))
    ))
}
