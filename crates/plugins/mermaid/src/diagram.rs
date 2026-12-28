//! Do corpo do bloco ao SVG. Só este arquivo desenha com o `merman`: o corpo
//! é limpo antes e o SVG é conferido depois.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use merman::theme::{Appearance, Color, ThemeCompiler, ThemeSelection};
use merman::{MermaidConfig, OperationControl, RenderError, RenderOutput, RenderRequest, Renderer};
use serde_json::json;

use crate::error::{Failure, first_word};
use crate::palette::Palette;

const MAX_BODY: usize = 100 * 1024;
const DEADLINE: Duration = Duration::from_secs(5);
/// Marcas que o `merman` escreveria no diagrama. `<br>` fica.
const TAGS: [&str; 5] = ["b", "i", "strong", "em", "u"];

/// A fonte de um texto medido, como o SVG a descreve.
#[derive(Clone, Debug, PartialEq)]
pub struct Font {
    pub family: String,
    pub size: f32,
    pub weight: String,
    pub style: String,
}

/// A largura de um texto de uma linha.
pub type Measure = Arc<dyn Fn(&str, &Font) -> Option<f64> + Send + Sync>;

pub fn draw(body: &str, palette: &Palette, measure: &Measure) -> Result<String, Failure> {
    if body.len() > MAX_BODY {
        return Err(Failure::TooLarge);
    }
    if body.trim().is_empty() {
        return Err(Failure::Empty);
    }
    let body = clean(body);
    let svg = render(&body, palette, measure, DEADLINE)?;
    // O `<foreignObject>` não é desenhado: sairiam as caixas sem o texto.
    if svg.contains("<foreignObject") {
        return Err(Failure::Unsupported);
    }
    Ok(check(&svg))
}

pub(crate) fn render(
    body: &str,
    palette: &Palette,
    measure: &Measure,
    deadline: Duration,
) -> Result<String, Failure> {
    let appearance = if palette.dark {
        Appearance::Dark
    } else {
        Appearance::Light
    };
    let theme = ThemeCompiler::new()
        .compile_json(palette.theme().to_string().as_bytes(), Some(appearance))
        .map_err(|error| Failure::Other(error.to_string()))?;
    let renderer = renderer(measure.clone())?;
    // O pedido vem do desenhista: o `SvgRequest::default()` pede outro perfil.
    let mut request = renderer
        .default_svg_request()
        .with_native_theme(ThemeSelection::compiled(theme))
        // O bloco pode estar sobre a cor de um callout.
        .with_background(Color::TRANSPARENT);
    // Dois diagramas na mesma página não podem repetir `id`.
    let mut hasher = DefaultHasher::new();
    (body, palette).hash(&mut hasher);
    request.options.diagram_id = Some(format!("mermaid-{:x}", hasher.finish()));
    let control = OperationControl::new().with_deadline(deadline);
    let output = renderer.render(RenderRequest::svg(body, control, request));
    match output.map_err(|error| Failure::new(error, body))? {
        RenderOutput::Svg(Some(svg)) => Ok(svg.svg().to_owned()),
        _ => Err(Failure::new(RenderError::NoDiagram, body)),
    }
}

/// O tamanho natural do desenho, do `viewBox` da raiz: a largura e a altura
/// dela podem vir como `100%`.
pub(crate) fn natural_size(svg: &str) -> Option<(f32, f32)> {
    let root = svg.get(..tag_end(svg)?)?;
    let (_, rest) = root.split_once("viewBox=\"")?;
    let (values, _) = rest.split_once('"')?;
    let mut sides = values.split_whitespace().skip(2).map(str::parse::<f32>);
    let (width, height) = (sides.next()?.ok()?, sides.next()?.ok()?);
    (width > 0. && height > 0.).then_some((width, height))
}

/// Um desenhista que mede o texto como quem vai mostrá-lo, e guarda as larguras:
/// o arranjo pede as mesmas muitas vezes.
fn renderer(measure: Measure) -> Result<Renderer, Failure> {
    let seen = Mutex::new(HashMap::<(String, String, u32, String, String), _>::new());
    // Rótulos sempre em `<text>`: o diagrama não pode pedir HTML, nem na raiz
    // nem por tipo (a trava vale em qualquer nível).
    let config = json!({"htmlLabels": false, "secure": ["htmlLabels"]});
    Renderer::builder()
        .with_site_config(MermaidConfig::from_value(config))
        .with_line_width_measurer(move |text, style| {
            let font = Font {
                family: style.font_family.as_deref().unwrap_or("sans-serif").into(),
                size: style.font_size as f32,
                weight: style.font_weight.as_deref().unwrap_or("400").into(),
                style: style.font_style.as_deref().unwrap_or("normal").into(),
            };
            let key = (
                text.to_owned(),
                font.family.clone(),
                font.size.to_bits(),
                font.weight.clone(),
                font.style.clone(),
            );
            let mut seen = seen.lock().unwrap_or_else(PoisonError::into_inner);
            *seen.entry(key).or_insert_with(|| measure(text, &font))
        })
        .build()
        .map_err(|error| Failure::Other(error.to_string()))
}

/// Tira os links e as marcas de HTML sem mudar o número das linhas. Com um link,
/// o `merman` troca de desenho e deixa as cores do tema.
fn clean(body: &str) -> String {
    let kind = first_word(body).unwrap_or_default();
    // Um rótulo entre aspas pode ter várias linhas.
    let mut quoted = false;
    let mut lines = Vec::new();
    for line in body.lines() {
        let link = !quoted && is_link(kind, line);
        quoted ^= line.matches('"').count() % 2 == 1;
        lines.push(if link { String::new() } else { unmarked(line) });
    }
    lines.join("\n")
}

/// `click`, `link` e `links` também são nomes de nós: só a forma inteira da
/// instrução, no tipo de diagrama que a tem, é um link.
fn is_link(kind: &str, line: &str) -> bool {
    let mut words = line.split_whitespace();
    let (first, id) = (words.next(), words.next().unwrap_or_default());
    let named = |word: &str| word.starts_with(|c: char| c.is_alphanumeric() || c == '_');
    if !named(id) {
        return false;
    }
    let action = words.next().unwrap_or_default();
    let text = |word: &str| word.starts_with('"');
    let flow = kind.starts_with("flowchart") || kind.starts_with("graph");
    match first {
        Some("click") if flow || kind.starts_with("stateDiagram") || kind == "gantt" => {
            text(action)
                || matches!(action, "href" | "call")
                // `click A funcao "dica"`
                || flow && named(action) && words.next().is_none_or(text)
        }
        Some("link") if kind == "sequenceDiagram" => line.contains('@'),
        Some("links") if kind == "sequenceDiagram" => line.contains('{'),
        _ => false,
    }
}

fn unmarked(line: &str) -> String {
    TAGS.iter().fold(line.to_owned(), |line, tag| {
        line.replace(&format!("<{tag}>"), "")
            .replace(&format!("</{tag}>"), "")
    })
}

/// Tira do SVG todo endereço que não aponte para dentro dele. O texto dos
/// rótulos fica como está; só as marcas e as folhas de estilo mudam.
pub(crate) fn check(svg: &str) -> String {
    let mut out = String::with_capacity(svg.len());
    let mut rest = svg;
    let mut style = false;
    while !rest.is_empty() {
        let tag = rest.starts_with('<');
        let end = if tag { tag_end(rest) } else { rest.find('<') };
        let (part, after) = rest.split_at(end.unwrap_or(rest.len()));
        rest = after;
        if tag {
            style = part.starts_with("<style");
            out.push_str(&local_urls(&local_addresses(part)));
        } else if style {
            out.push_str(&local_urls(&part.replace("@import", "")));
        } else {
            out.push_str(part);
        }
    }
    out
}

/// Onde acaba a marca que abre `text`. Um `>` entre aspas é parte do valor; em
/// `<!…` as aspas não têm par.
fn tag_end(text: &str) -> Option<usize> {
    let quoted = !text.starts_with("<!");
    let mut open = None;
    for (at, c) in text.char_indices() {
        match open {
            Some(quote) if c == quote => open = None,
            Some(_) => {}
            None if c == '>' => return Some(at + 1),
            None if quoted && matches!(c, '"' | '\'') => open = Some(c),
            None => {}
        }
    }
    None
}

/// Sem os `href`, `xlink:href`, `src` e `srcset` que não começam com `#`.
fn local_addresses(tag: &str) -> String {
    let mut out = String::new();
    let mut rest = tag;
    while let Some((at, name)) = ["href=", "src=", "srcset="]
        .iter()
        .filter_map(|name| rest.find(name).map(|at| (at, *name)))
        .min()
    {
        let (head, attribute) = rest.split_at(at);
        let value = &attribute[name.len()..];
        let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''));
        // `data-src` e afins não são endereços.
        let own_name = head.ends_with(|c: char| c.is_whitespace() || c == ':');
        let Some((quote, inner)) = quote.zip(value.get(1..)).filter(|_| own_name) else {
            out.push_str(head);
            out.push_str(name);
            rest = value;
            continue;
        };
        let close = inner.find(quote).unwrap_or(inner.len());
        rest = inner.get(close + 1..).unwrap_or_default();
        if inner.starts_with('#') {
            out.push_str(head);
            out.push_str(&attribute[..attribute.len() - rest.len()]);
        } else {
            out.push_str(head.strip_suffix("xlink:").unwrap_or(head).trim_end());
        }
    }
    out.push_str(rest);
    out
}

/// Troca por `none` todo `url(…)` que não seja `url(#…)`.
fn local_urls(text: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let mut out = String::new();
    let mut copied = 0;
    for (at, key) in lower.match_indices("url(") {
        if at < copied {
            continue;
        }
        let value = &lower[at + key.len()..];
        let inner = value
            .trim_start()
            .trim_start_matches("&quot;")
            .trim_start_matches(['"', '\'']);
        if inner.starts_with('#') {
            continue;
        }
        let end = value
            .find(')')
            .map_or(text.len(), |close| at + key.len() + close + 1);
        out.push_str(&text[copied..at]);
        out.push_str("none");
        copied = end;
    }
    out.push_str(&text[copied..]);
    out
}
