//! Um gráfico de barras. Cada linha do bloco `barras` é uma barra:
//!
//! ```text
//! Café: 12
//! Chá: 7,5
//! ```

use scriba_plugin_api::{Block, Content, Context, Plugin, Result, Theme, plugin};

#[derive(Default)]
struct Bars;

plugin!(Bars);

const ROW: f32 = 30.;
const BAR: f32 = 18.;
const TEXT: f32 = 13.;
/// A largura de uma letra, na média, para o nome e o valor caberem.
const LETTER: f32 = 7.5;

struct Bar<'a> {
    name: &'a str,
    value: f32,
    /// Como a pessoa o escreveu.
    written: &'a str,
}

fn bar(line: &str) -> Option<Bar<'_>> {
    let (name, written) = line.rsplit_once(':')?;
    let written = written.trim();
    let value = written.replace(',', ".").parse::<f32>().ok()?;
    let fits = value.is_finite() && value >= 0.;
    fits.then_some(Bar {
        name: name.trim(),
        value,
        written,
    })
}

impl Plugin for Bars {
    fn block(&mut self, block: &Block, context: &Context) -> Result<Content> {
        let portuguese = context.language == "pt-BR";
        let mut bars = Vec::new();
        let lines = block.body.lines().enumerate();
        for (ix, line) in lines.filter(|(_, line)| !line.trim().is_empty()) {
            bars.push(bar(line).ok_or_else(|| match portuguese {
                true => format!("a linha {} não é “nome: valor”", ix + 1),
                false => format!("line {} is not “name: value”", ix + 1),
            })?);
        }
        if bars.is_empty() {
            return Ok(Content::text(match portuguese {
                true => "Escreva uma linha “nome: valor” para cada barra.",
                false => "Write a “name: value” line for each bar.",
            }));
        }
        let label: Vec<_> = bars
            .iter()
            .map(|bar| format!("{} {}", bar.name, bar.written))
            .collect();
        let chart = chart(&bars, block.width.clamp(240., 640.), &context.theme);
        Ok(Content::svg(chart, label.join(", ")))
    }
}

fn letters(texts: impl Iterator<Item = usize>) -> f32 {
    texts.max().unwrap_or_default() as f32 * LETTER
}

fn chart(bars: &[Bar], width: f32, theme: &Theme) -> String {
    let names = letters(bars.iter().map(|bar| bar.name.chars().count())).min(width * 0.4);
    let values = letters(bars.iter().map(|bar| bar.written.len()));
    let most = bars
        .iter()
        .map(|bar| bar.value)
        .fold(0., f32::max)
        .max(1e-6);
    let room = (width - names - values - 24.).max(20.);
    let height = bars.len() as f32 * ROW;
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" \
         font-family=\"Inter, 'Segoe UI', sans-serif\" font-size=\"{TEXT}\">"
    );
    let (text, muted, accent) = (&theme.text, &theme.muted, &theme.accent);
    for (ix, bar) in bars.iter().enumerate() {
        let top = ix as f32 * ROW + (ROW - BAR) / 2.;
        let base = ix as f32 * ROW + ROW / 2. + TEXT * 0.35;
        let long = (bar.value / most * room).max(1.);
        let (name, value) = (escape(bar.name), escape(bar.written));
        let after = names + 20. + long;
        out += &format!(
            "<text x=\"{names}\" y=\"{base}\" text-anchor=\"end\" fill=\"{text}\">{name}</text>\
             <rect x=\"{x}\" y=\"{top}\" width=\"{long}\" height=\"{BAR}\" rx=\"3\" fill=\"{accent}\"/>\
             <text x=\"{after}\" y=\"{base}\" fill=\"{muted}\">{value}</text>",
            x = names + 12.,
        );
    }
    out + "</svg>"
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use scriba_plugin_api::Part;

    use super::*;

    fn draw(body: &str) -> Result<Content> {
        let mut context = Context::default();
        context.language = "pt-BR".into();
        context.theme.accent = "#0b57d0".into();
        let mut block = Block::new("barras", body);
        block.width = 500.;
        Bars.block(&block, &context)
    }

    #[test]
    fn each_line_is_a_bar_and_the_label_reads_them() {
        let content = draw("Café: 12\n\nR&D: 7,5\n").unwrap();
        let [Part::Svg { svg, label }] = &content.parts[..] else {
            panic!("{content:?}")
        };
        assert_eq!(label, "Café 12, R&D 7,5");
        assert_eq!(svg.matches("<rect").count(), 2);
        assert!(svg.contains(">R&amp;D</text>") && svg.contains("fill=\"#0b57d0\""));
    }

    #[test]
    fn a_line_without_a_number_is_pointed_out() {
        let error = draw("Café: 12\nChá: muito\n").unwrap_err();
        assert_eq!(error.to_string(), "a linha 2 não é “nome: valor”");
        assert!(draw("a: -1").is_err() && draw("a: inf").is_err());
        assert!(matches!(
            &draw("\n").unwrap().parts[..],
            [Part::Text { .. }]
        ));
    }
}
