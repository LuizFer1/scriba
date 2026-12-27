//! O texto, linha por linha, com a quebra que o arquivo já traz.

use std::fmt::Write;

use super::colors::color;
use super::fonts::{self, EXCALIDRAW};
use super::{Context, Out, bounded, number, text_field};
use crate::scene::Element;

/// O texto pronto para o XML: sem os caracteres que ele não aceita.
pub(super) fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for one in text.chars() {
        match one {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\t' => out.push_str("        "),
            '\n' | '\r' | '\u{fffe}' | '\u{ffff}' => {}
            one if one < ' ' => {}
            one => out.push(one),
        }
    }
    out
}

/// Uma linha com a base em `y`. `family` e `color` já são nossos, não do
/// arquivo.
pub(super) struct Line<'a> {
    pub x: f64,
    pub y: f64,
    pub size: f64,
    pub family: &'a str,
    pub color: &'a str,
    pub anchor: &'a str,
}

impl Line<'_> {
    pub(super) fn write(&self, text: &str, out: &mut String) {
        let Line {
            x,
            y,
            size,
            family,
            color,
            anchor,
        } = self;
        let _ = write!(
            out,
            "<text x=\"{x}\" y=\"{y}\" font-family=\"{family}\" font-size=\"{size}\" \
             fill=\"{color}\" text-anchor=\"{anchor}\" xml:space=\"preserve\">{}</text>",
            escape(text)
        );
    }
}

pub(super) fn draw(context: &Context, element: &Element, out: &mut Out) {
    let Some(ink) = color(&element.stroke_color, context.theme) else {
        return;
    };
    let id = element.raw.get("fontFamily").and_then(|id| id.as_i64());
    let family = fonts::family(id.unwrap_or(EXCALIDRAW));
    let size = number(element.raw.get("fontSize")).unwrap_or(20.);
    let size = size.clamp(1., 1000.);
    let spacing = number(element.raw.get("lineHeight")).filter(|&one| one > 0.);
    let height = size * spacing.unwrap_or(family.line_height).min(10.);
    let width = bounded(element.width);
    let (x, anchor) = match text_field(element, "textAlign") {
        Some("center") => (width / 2., "middle"),
        Some("right") => (width, "end"),
        _ => (0., "start"),
    };
    // Como no Excalidraw: a folga da linha se divide em cima e embaixo.
    let gap = (height - size * family.ascender + size * family.descender) / 2.;
    let first = size * family.ascender + gap;
    let text = text_field(element, "text").unwrap_or_default();
    for (ix, content) in text.split('\n').enumerate() {
        let line = Line {
            x,
            y: first + ix as f64 * height,
            size,
            family: family.css,
            color: &ink,
            anchor,
        };
        line.write(content, &mut out.body);
    }
}
