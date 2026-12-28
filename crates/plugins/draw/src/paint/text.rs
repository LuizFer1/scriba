//! O texto, linha por linha, com a quebra que o arquivo já traz.

use std::collections::HashMap;
use std::fmt::Write;
use std::sync::{LazyLock, Mutex, PoisonError};

use resvg::usvg::Node;
use resvg::usvg::fontdb::ID;

use super::colors::color;
use super::fonts::{self, EXCALIDRAW, Family};
use super::{Context, Out, bounded, number, parse, text_field};
use crate::scene::Element;

/// O tamanho em que as larguras são medidas; a de outro é proporcional.
const MEASURE: f64 = 100.;
/// Além disto o cache recomeça: cada tecla pode trazer um trecho novo.
const CACHED: usize = 20_000;

/// A largura de um trecho em `MEASURE` e a fonte de todos os sinais dele, se é
/// uma só.
type Shaped = (f64, Option<ID>);

/// O que já foi medido, por família e trecho. Medir lê um SVG inteiro, caro
/// demais para cada quadro.
static WIDTHS: LazyLock<Mutex<HashMap<&'static str, HashMap<String, Shaped>>>> =
    LazyLock::new(Mutex::default);

#[cfg(test)]
thread_local! {
    /// Quantas medidas esta linha de execução fez de verdade.
    pub(crate) static MEASURED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Os trechos em que uma linha pode quebrar: cada um acaba num espaço ou num
/// hífen.
pub(crate) fn pieces(line: &str) -> impl Iterator<Item = &str> {
    line.split_inclusive(|one: char| one.is_whitespace() || one == '-')
}

/// A medida de um trecho, do cache ou feita agora.
fn cached(family: &'static str, text: &str) -> Shaped {
    let mut widths = WIDTHS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(&found) = widths.get(family).and_then(|known| known.get(text)) {
        return found;
    }
    // Só espaços não desenham nada e o `usvg` descarta o texto: mede-se o que
    // eles afastam duas letras.
    let found = if text.trim().is_empty() {
        let (between, font) = shaped(family, &format!("l{text}l"));
        (between - shaped(family, "ll").0, font)
    } else {
        shaped(family, text)
    };
    if widths.values().map(HashMap::len).sum::<usize>() >= CACHED {
        widths.clear();
    }
    let known = widths.entry(family).or_default();
    known.insert(text.to_owned(), found);
    found
}

/// A medida de um trecho por quem o desenha.
fn shaped(family: &str, text: &str) -> Shaped {
    #[cfg(test)]
    MEASURED.set(MEASURED.get() + 1);
    let mut svg =
        String::from("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1\" height=\"1\">");
    let line = Line {
        x: 0.,
        y: 0.,
        size: MEASURE,
        family,
        color: "#000000",
        anchor: "start",
    };
    line.write(text, &mut svg);
    svg.push_str("</svg>");
    let tree = parse(&svg);
    let Some(Node::Text(node)) = tree
        .as_ref()
        .and_then(|tree| tree.root().children().first())
    else {
        return (0., None);
    };
    let spans = node.layouted().iter();
    let mut fonts = spans.flat_map(|span| span.positioned_glyphs.iter().map(|one| one.font));
    let first = fonts.next();
    let font = first.filter(|&first| fonts.all(|one| one == first));
    (node.bounding_box().width().into(), font)
}

/// A letra de um texto, com os padrões do Excalidraw.
pub(crate) struct Font {
    family: Family,
    pub size: f64,
    /// A altura de cada linha, na cena.
    pub line: f64,
}

impl Font {
    pub fn of(element: &Element) -> Self {
        let id = element.raw.get("fontFamily").and_then(|id| id.as_i64());
        let family = fonts::family(id.unwrap_or(EXCALIDRAW));
        let size = number(element.raw.get("fontSize")).unwrap_or(20.);
        let size = size.clamp(1., 1000.);
        let spacing = number(element.raw.get("lineHeight")).filter(|&one| one > 0.);
        let line = size * spacing.unwrap_or(family.line_height).min(10.);
        Self { family, size, line }
    }

    /// O primeiro nome da lista: o do campo de texto na tela.
    pub fn screen_family(&self) -> &'static str {
        let first = self.family.css.split(',').next().unwrap_or_default();
        first.trim_matches('\'')
    }

    /// A largura de uma linha: a soma dos trechos e dos espaços entre eles. Com
    /// um sinal que a fonte não tem, o `usvg` pode trocar a fonte da linha
    /// inteira, e só a linha inteira diz a largura.
    pub fn width(&self, line: &str) -> f64 {
        let family = self.family.css;
        let own = cached(family, "l").1;
        let parts = pieces(line).flat_map(|piece| {
            let (word, space) = piece.split_at(piece.trim_end().len());
            [word, space]
        });
        let mut sum = 0.;
        for part in parts.filter(|part| !part.is_empty()) {
            let (width, font) = cached(family, part);
            if font != own {
                sum = cached(family, line).0;
                break;
            }
            sum += width;
        }
        sum * self.size / MEASURE
    }
}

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
    let Font {
        family,
        size,
        line: height,
    } = Font::of(element);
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

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Font, MEASURE, shaped};
    use crate::scene::Element;

    #[test]
    fn the_width_of_the_pieces_is_the_width_of_the_line() {
        let lines = [
            "uma frase, com acentos: ção e um bem-te-vi  com dois espaços",
            "AVATAR To Wa. Revisão",
            "AVATAR To Wa. → 🚀 Revisão ",
            "a → b",
        ];
        let mut wrong = Vec::new();
        for family in [1, 2, 3, 5, 6] {
            let raw = json!({ "type": "text", "fontFamily": family, "fontSize": 28 });
            let font = Font::of(&Element::new(raw.as_object().unwrap().clone()));
            assert!(font.width(" ") > 0., "{family}");
            for line in lines {
                let whole = shaped(font.family.css, line).0 * font.size / MEASURE;
                let sum = font.width(line);
                // Menos de 1 px: o par de letras em volta de um espaço (Arial).
                if (sum - whole).abs() >= 1. {
                    wrong.push((family, line, sum, whole));
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }
}
