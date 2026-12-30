//! O SVG de um plugin, escrito de novo pelo Scriba só com o que se sabe pintar
//! sem susto: formas, caminhos, texto e grupos. É o que vai para a tela e para
//! a exportação; o texto do plugin, nunca.

use std::fmt::Write as _;
use std::str::FromStr;

use roxmltree::{Document, Node, ParsingOptions};
use svgtypes::{Color, Length, LengthUnit, NumberListParser, PathParser, Transform, ViewBox};

const XMLNS: &str = "http://www.w3.org/2000/svg";
const MAX_BYTES: usize = 256 * 1024;
const MAX_NODES: u32 = 10_000;
/// Os grupos um dentro do outro: quem pinta gasta pilha em cada um.
const MAX_DEPTH: usize = 32;
/// As transparências uma dentro da outra: cada uma é uma imagem do tamanho do
/// desenho, e todas ficam na memória ao mesmo tempo.
const MAX_LAYERS: usize = 4;
/// As linhas tracejadas: uma só vira até um milhão de traços.
const MAX_DASHED: usize = 500;
const MAX_SIDE: f64 = 4096.;
const MAX_AREA: f64 = 4_000_000.;

/// Um desenho pronto, com o tamanho dele sem zoom.
#[derive(Clone, Debug, PartialEq)]
pub struct Drawing {
    pub svg: String,
    pub width: f32,
    pub height: f32,
}

/// Por que o SVG não serve.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    /// Não se lê, ou não é um SVG: o que o leitor de XML disse.
    NotSvg(String),
    Element(String),
    Attribute(String),
    /// O valor deste atributo.
    Value(String),
    Layers,
    TooLarge,
    /// Sem `width` e `height`, nem `viewBox`.
    NoSize,
}

/// O que um atributo guarda.
enum Holds {
    Number,
    Numbers,
    Color,
    Path,
    Transform,
    /// Uma palavra ou um número: `middle`, `700`.
    Word,
    Font,
    /// O nome é para quem escreve ou para o leitor de tela, que lê o rótulo.
    Nothing,
}

fn holds(attribute: &str) -> Option<Holds> {
    Some(match attribute {
        "cx" | "cy" | "r" | "rx" | "ry" | "x1" | "y1" | "x2" | "y2" | "width" | "height"
        | "opacity" | "fill-opacity" | "stroke-opacity" | "stroke-width" | "stroke-dashoffset"
        | "stroke-miterlimit" | "font-size" | "letter-spacing" => Holds::Number,
        "x" | "y" | "dx" | "dy" | "points" | "stroke-dasharray" => Holds::Numbers,
        "fill" | "stroke" => Holds::Color,
        "d" => Holds::Path,
        "transform" => Holds::Transform,
        "fill-rule" | "stroke-linecap" | "stroke-linejoin" | "font-weight" | "font-style"
        | "text-anchor" | "dominant-baseline" => Holds::Word,
        "font-family" => Holds::Font,
        "id" | "class" | "role" | "version" | "space" | "preserveAspectRatio" => Holds::Nothing,
        _ if attribute.starts_with("data-") || attribute.starts_with("aria-") => Holds::Nothing,
        _ => return None,
    })
}

fn number(text: &str) -> Option<f64> {
    let length = Length::from_str(text.trim()).ok()?;
    let plain = matches!(length.unit, LengthUnit::None | LengthUnit::Px);
    (plain && (length.number as f32).is_finite()).then_some(length.number)
}

fn numbers(text: &str) -> Option<String> {
    let mut out = String::new();
    for number in NumberListParser::from(text) {
        let number = number.ok().filter(|number| (*number as f32).is_finite())?;
        let space = if out.is_empty() { "" } else { " " };
        write!(out, "{space}{number}").ok()?;
    }
    Some(out)
}

fn color(text: &str) -> Option<String> {
    if text.trim() == "none" {
        return Some("none".to_owned());
    }
    let Color {
        red,
        green,
        blue,
        alpha,
    } = Color::from_str(text.trim()).ok()?;
    Some(if alpha == 255 {
        format!("#{red:02x}{green:02x}{blue:02x}")
    } else {
        format!("rgba({red}, {green}, {blue}, {})", f32::from(alpha) / 255.)
    })
}

fn path(text: &str) -> Option<String> {
    let known = |letter: char| {
        letter.is_ascii_digit() || letter.is_ascii_whitespace() || "+-.,eE".contains(letter) || {
            "MmLlHhVvCcSsQqTtAaZz".contains(letter)
        }
    };
    let whole = text.chars().all(known) && PathParser::from(text).all(|part| part.is_ok());
    whole.then(|| text.to_owned())
}

fn transform(text: &str) -> Option<String> {
    let Transform { a, b, c, d, e, f } = Transform::from_str(text).ok()?;
    let finite = [a, b, c, d, e, f].iter().all(|n| (*n as f32).is_finite());
    finite.then(|| format!("matrix({a} {b} {c} {d} {e} {f})"))
}

fn spelled(text: &str, others: &str) -> Option<String> {
    let known = |letter: char| letter.is_alphanumeric() || others.contains(letter);
    text.chars().all(known).then(|| text.to_owned())
}

/// O valor como o Scriba o escreve; nada, se não é o que o atributo guarda.
fn written(holds: &Holds, value: &str) -> Option<String> {
    match holds {
        Holds::Number => number(value).map(|number| number.to_string()),
        Holds::Numbers => match number(value) {
            Some(number) => Some(number.to_string()),
            None => numbers(value),
        },
        Holds::Color => color(value),
        Holds::Path => path(value),
        Holds::Transform => transform(value),
        Holds::Word => spelled(value, "-"),
        Holds::Font => spelled(value, " ,-_'"),
        Holds::Nothing => None,
    }
}

/// O que vale para quem está dentro.
#[derive(Clone, Copy, Default)]
struct Inside {
    depth: usize,
    layers: usize,
    dashed: bool,
    /// Num texto, onde as letras contam.
    text: bool,
}

#[derive(Default)]
struct Writer {
    out: String,
    dashed: usize,
}

pub fn rewrite(text: &str) -> Result<Drawing, Refused> {
    if text.len() > MAX_BYTES {
        return Err(Refused::TooLarge);
    }
    let options = ParsingOptions {
        nodes_limit: MAX_NODES,
        ..ParsingOptions::default()
    };
    let document = Document::parse_with_options(text, options).map_err(|error| match error {
        roxmltree::Error::NodesLimitReached => Refused::TooLarge,
        error => Refused::NotSvg(error.to_string()),
    })?;
    let root = document.root_element();
    if !root.has_tag_name((XMLNS, "svg")) {
        return Err(Refused::NotSvg(root.tag_name().name().to_owned()));
    }
    let (view, width, height) = size(root)?;
    let mut writer = Writer::default();
    let ViewBox { x, y, w, h } = view;
    write!(
        writer.out,
        "<svg xmlns=\"{XMLNS}\" width=\"{width}\" height=\"{height}\" viewBox=\"{x} {y} {w} {h}\""
    )
    .ok();
    writer.element(root, "svg", Inside::default())?;
    Ok(Drawing {
        svg: writer.out,
        width: width as f32,
        height: height as f32,
    })
}

/// A área mostrada e o tamanho do desenho. Um tamanho relativo, como `100%`, é
/// como não ter: vale o da área.
fn size(root: Node) -> Result<(ViewBox, f64, f64), Refused> {
    let side = |name| root.attribute(name).and_then(number);
    let view = match root.attribute("viewBox") {
        Some(view) => Some(
            view.parse::<ViewBox>()
                .map_err(|_| Refused::Value("viewBox".into()))?,
        ),
        None => None,
    };
    let (width, height) = match (side("width"), side("height"), view) {
        (Some(width), Some(height), _) => (width, height),
        (Some(width), None, Some(view)) => (width, width * view.h / view.w),
        (None, Some(height), Some(view)) => (height * view.w / view.h, height),
        (None, None, Some(view)) => (view.w, view.h),
        _ => return Err(Refused::NoSize),
    };
    let view = view.unwrap_or(ViewBox {
        x: 0.,
        y: 0.,
        w: width,
        h: height,
    });
    let real = [view.x, view.y, view.w, view.h, width, height];
    if !real.iter().all(|side| side.is_finite()) || width <= 0. || height <= 0. {
        return Err(Refused::NoSize);
    }
    if width > MAX_SIDE || height > MAX_SIDE || width * height > MAX_AREA {
        return Err(Refused::TooLarge);
    }
    Ok((view, width, height))
}

impl Writer {
    /// Os atributos e o que há dentro de `node`, cuja marca `name` já começou.
    fn element(&mut self, node: Node, name: &str, around: Inside) -> Result<(), Refused> {
        let mut inside = Inside {
            depth: around.depth + 1,
            text: matches!(name, "text" | "tspan"),
            ..around
        };
        if inside.depth > MAX_DEPTH {
            return Err(Refused::TooLarge);
        }
        self.attributes(node, name, &mut inside)?;
        if inside.layers > MAX_LAYERS {
            return Err(Refused::Layers);
        }
        if inside.dashed && !matches!(name, "svg" | "g") {
            self.dashed += 1;
            if self.dashed > MAX_DASHED {
                return Err(Refused::TooLarge);
            }
        }
        let start = self.out.len();
        self.out.push('>');
        for child in node.children() {
            self.child(child, inside)?;
        }
        if self.out.len() == start + 1 {
            self.out.truncate(start);
            self.out.push_str("/>");
        } else {
            write!(self.out, "</{name}>").ok();
        }
        Ok(())
    }

    fn attributes(&mut self, node: Node, name: &str, inside: &mut Inside) -> Result<(), Refused> {
        let root = name == "svg";
        for attribute in node.attributes() {
            let (key, value) = (attribute.name(), attribute.value());
            if root && matches!(key, "width" | "height" | "viewBox" | "x" | "y") {
                continue;
            }
            let holds = holds(key).ok_or_else(|| Refused::Attribute(key.to_owned()))?;
            if matches!(holds, Holds::Nothing) {
                continue;
            }
            let value = match value.trim() {
                "none" if key == "stroke-dasharray" => "none".to_owned(),
                _ => written(&holds, value).ok_or_else(|| Refused::Value(key.to_owned()))?,
            };
            match key {
                "opacity" if value != "1" => inside.layers += 1,
                "stroke-dasharray" => inside.dashed = value != "none",
                _ => {}
            }
            write!(self.out, " {key}=\"{value}\"").ok();
        }
        Ok(())
    }

    fn child(&mut self, node: Node, inside: Inside) -> Result<(), Refused> {
        if let Some(text) = node.text().filter(|_| node.is_text() && inside.text) {
            for letter in text.chars() {
                match letter {
                    '&' => self.out.push_str("&amp;"),
                    '<' => self.out.push_str("&lt;"),
                    '>' => self.out.push_str("&gt;"),
                    letter => self.out.push(letter),
                }
            }
        }
        if !node.is_element() {
            return Ok(());
        }
        let tag = node.tag_name();
        let name = tag.name();
        let ours = tag.namespace() == Some(XMLNS);
        match name {
            "title" | "desc" if ours => Ok(()),
            "g" | "path" | "rect" | "circle" | "ellipse" | "line" | "polyline" | "polygon"
            | "text" | "tspan"
                if ours =>
            {
                write!(self.out, "<{name}").ok();
                self.element(node, name, inside)
            }
            _ => Err(Refused::Element(name.to_owned())),
        }
    }
}
