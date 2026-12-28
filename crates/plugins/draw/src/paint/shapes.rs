//! Retângulo, losango, elipse, moldura e o que o Scriba não conhece; e as
//! opções de traço de `generateRoughOptions`, que as linhas também usam.

use std::fmt::Write;

use scriba_shell::i18n::t;
use serde_json::Value;

use super::colors::color;
use super::rough::{self, Fill, Op, Part, Path, Style};
use super::text::{Line, escape};
use super::{Context, Out, bounded, number, text_field};
use crate::scene::{Element, Kind};

pub(super) fn stroke_width(element: &Element) -> f64 {
    bounded(element.stroke_width).clamp(0., 1000.)
}

pub(super) fn roughness(element: &Element) -> f64 {
    bounded(element.roughness).clamp(0., 10.)
}

/// Formas pequenas tremem menos, para continuarem legíveis.
fn adjusted_roughness(element: &Element) -> f64 {
    let (width, height) = (element.width.abs(), element.height.abs());
    let (small, large) = (width.min(height), width.max(height));
    let rounded = element.roundness.is_some()
        && matches!(
            element.kind,
            Kind::Rectangle | Kind::Diamond | Kind::Line | Kind::Image
        );
    let long_line = matches!(element.kind, Kind::Line | Kind::Arrow) && large >= 50.;
    let keep = (small >= 20. && large >= 50.) || (small >= 15. && rounded) || long_line;
    if keep {
        return roughness(element);
    }
    let divisor = if large < 10. { 3. } else { 2. };
    (roughness(element) / divisor).min(2.5)
}

/// O raio do canto de um lado de tamanho `side`.
pub(super) fn corner_radius(side: f64, element: &Element) -> f64 {
    let roundness = element.roundness.as_ref();
    match roundness.and_then(|one| one.get("type")?.as_i64()) {
        Some(1 | 2) => side * 0.25,
        Some(3) => {
            let fixed = number(roundness.and_then(|one| one.get("value"))).unwrap_or(32.);
            (side * 0.25).min(fixed)
        }
        _ => 0.,
    }
}

fn dash(element: &Element) -> Option<[f64; 2]> {
    let width = stroke_width(element);
    match element.stroke_style.as_str() {
        "dashed" => Some([8., 8. + width]),
        "dotted" => Some([1.5, 6. + width]),
        _ => None,
    }
}

/// As opções do traço, sem o fundo. `continuous` para um caminho só, que
/// mantém os vértices no lugar.
pub(super) fn style(element: &Element, continuous: bool) -> Style {
    let mut style = Style::new(element.seed as i32);
    style.roughness = adjusted_roughness(element);
    style.single = element.stroke_style != "solid";
    style.keep_corners = continuous || roughness(element) < 2.;
    style.gap = stroke_width(element) * 4.;
    style
}

/// O preenchimento pedido, se o fundo não é transparente.
pub(super) fn fill(context: &Context, element: &Element) -> Option<Fill> {
    color(&element.background_color, context.theme)?;
    Some(match element.fill_style.as_str() {
        "solid" => Fill::Solid,
        "cross-hatch" => Fill::CrossHatch,
        _ => Fill::Hachure,
    })
}

/// Os atributos de cada parte de um desenho do rough.
pub(super) struct Ink {
    pub stroke: String,
    pub background: String,
    pub width: f64,
    pub dash: Option<[f64; 2]>,
    /// `nonzero` para as formas de dois riscos fechados, `evenodd` para as
    /// outras.
    pub rule: &'static str,
}

pub(super) fn ink(context: &Context, element: &Element) -> Ink {
    let paint = |css| color(css, context.theme).unwrap_or_else(|| "none".into());
    // Sem o segundo risco, o tracejado engrossa para pesar o mesmo.
    let extra = if element.stroke_style == "solid" {
        0.
    } else {
        0.5
    };
    Ink {
        stroke: paint(&element.stroke_color),
        background: paint(&element.background_color),
        width: stroke_width(element) + extra,
        dash: dash(element),
        rule: "evenodd",
    }
}

pub(super) fn path_data(ops: &[Op], out: &mut String) {
    for op in ops {
        let _ = match op {
            Op::Move([x, y]) => write!(out, "M{x:.2} {y:.2}"),
            Op::Line([x, y]) => write!(out, "L{x:.2} {y:.2}"),
            Op::Curve([a, b, c, d, e, f]) => {
                write!(out, "C{a:.2} {b:.2} {c:.2} {d:.2} {e:.2} {f:.2}")
            }
        };
    }
}

pub(super) fn write_paths(paths: &[Path], ink: &Ink, out: &mut String) {
    let Ink {
        stroke,
        background,
        width,
        dash,
        rule,
    } = ink;
    for path in paths {
        let _ = match path.part {
            Part::Outline => write!(
                out,
                "<path fill=\"none\" stroke=\"{stroke}\" stroke-width=\"{width}\""
            ),
            Part::Sketch => {
                // A hachura não engrossa com o tracejado.
                let weight = if dash.is_some() { width - 0.5 } else { *width } / 2.;
                write!(
                    out,
                    "<path fill=\"none\" stroke=\"{background}\" stroke-width=\"{weight}\""
                )
            }
            Part::Solid => write!(out, "<path fill=\"{background}\" fill-rule=\"{rule}\""),
        };
        if let (Part::Outline, Some([on, off])) = (path.part, dash) {
            let _ = write!(out, " stroke-dasharray=\"{on} {off}\"");
        }
        out.push_str(" stroke-linecap=\"round\" stroke-linejoin=\"round\" d=\"");
        path_data(&path.ops, out);
        out.push_str("\"/>");
    }
}

fn size(element: &Element) -> (f64, f64) {
    (bounded(element.width), bounded(element.height))
}

pub(super) fn rectangle(context: &Context, element: &Element, out: &mut Out) {
    let (w, h) = size(element);
    let paths = if element.roundness.is_some() {
        let r = corner_radius(w.min(h), element);
        let mut style = style(element, true);
        style.fill = fill(context, element);
        let q = rough::quadratic;
        rough::path(
            &[
                Op::Move([r, 0.]),
                Op::Line([w - r, 0.]),
                q([w - r, 0.], [w, 0.], [w, r]),
                Op::Line([w, h - r]),
                q([w, h - r], [w, h], [w - r, h]),
                Op::Line([r, h]),
                q([r, h], [0., h], [0., h - r]),
                Op::Line([0., r]),
                q([0., r], [0., 0.], [r, 0.]),
            ],
            &style,
        )
    } else {
        let mut style = style(element, false);
        style.fill = fill(context, element);
        rough::rectangle(w, h, &style)
    };
    write_paths(&paths, &ink(context, element), &mut out.body);
}

pub(super) fn diamond(context: &Context, element: &Element, out: &mut Out) {
    let (w, h) = size(element);
    // O mais um é do Excalidraw: o rough.js não aceita zero.
    let (x, y) = ((w / 2.).floor() + 1., (h / 2.).floor() + 1.);
    let [top, right, bottom, left] = [[x, 0.], [w, y], [x, h], [0., y]];
    let paths = if element.roundness.is_some() {
        let a = corner_radius(x.abs(), element);
        let b = corner_radius((y - top[1]).abs(), element);
        let mut style = style(element, true);
        style.fill = fill(context, element);
        let corner =
            |[cx, cy]: [f64; 2], end: [f64; 2]| Op::Curve([cx, cy, cx, cy, end[0], end[1]]);
        rough::path(
            &[
                Op::Move([x + a, b]),
                Op::Line([w - a, y - b]),
                corner(right, [w - a, y + b]),
                Op::Line([x + a, h - b]),
                corner(bottom, [x - a, h - b]),
                Op::Line([a, y + b]),
                corner(left, [a, y - b]),
                Op::Line([x - a, b]),
                corner(top, [x + a, b]),
            ],
            &style,
        )
    } else {
        let mut style = style(element, false);
        style.fill = fill(context, element);
        rough::polygon(&[top, right, bottom, left], &style)
    };
    write_paths(&paths, &ink(context, element), &mut out.body);
}

pub(super) fn ellipse(context: &Context, element: &Element, out: &mut Out) {
    let (w, h) = size(element);
    let mut style = style(element, false);
    style.fill = fill(context, element);
    style.curve_fitting = 1.;
    let wedge = element.raw.get("arc").and_then(|arc| {
        let read = |key| number(arc.get(key));
        Some((read("start")?, read("sweep")?))
    });
    let center = [w / 2., h / 2.];
    let paths = match wedge {
        Some((start, sweep)) => rough::arc(center, w, h, start, sweep, &style),
        None => rough::ellipse(center, w, h, &style),
    };
    let ink = Ink {
        rule: "nonzero",
        ..ink(context, element)
    };
    write_paths(&paths, &ink, &mut out.body);
}

/// Um nome em cinza acima ou dentro de uma caixa sem traço à mão.
fn label(context: &Context, text: &str, [x, y]: [f64; 2], out: &mut String) {
    let gray = color("#999999", context.theme).unwrap_or_default();
    let line = Line {
        x,
        y,
        size: 14.,
        family: "Excalifont",
        color: &gray,
        anchor: "start",
    };
    line.write(text, out);
}

pub(super) fn frame(context: &Context, element: &Element, out: &mut Out) {
    let (w, h) = size(element);
    let stroke = color("#bbbbbb", context.theme).unwrap_or_default();
    let _ = write!(
        out.body,
        "<rect width=\"{}\" height=\"{}\" rx=\"8\" fill=\"none\" stroke=\"{stroke}\" \
         stroke-width=\"2\"/>",
        w.abs(),
        h.abs()
    );
    let name = element.raw.get("name").and_then(Value::as_str);
    label(context, name.unwrap_or("Frame"), [0., -5.], &mut out.body);
}

/// Uma caixa tracejada com o nome do tipo e onde ele se vê: dá para mover e
/// apagar.
pub(super) fn unknown(context: &Context, element: &Element, out: &mut Out) {
    let (w, h) = size(element);
    let stroke = color(&element.stroke_color, context.theme)
        .or_else(|| color("#999999", context.theme))
        .unwrap_or_default();
    let _ = write!(
        out.body,
        "<rect width=\"{}\" height=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"1\" \
         stroke-dasharray=\"6 4\"/>",
        w.abs(),
        h.abs(),
        escape(&stroke)
    );
    let kind = text_field(element, "type").unwrap_or("?");
    let note = t("draw.unknown");
    let gray = color("#999999", context.theme).unwrap_or_default();
    // O que não cabe na caixa fica de fora, a começar pela explicação.
    let middle = h.abs() / 2.;
    let lines: &[(&str, f64, f64)] = match h.abs() {
        high if high >= 44. => &[(kind, 14., middle - 3.), (&note, 12., middle + 17.)],
        high if high >= 18. => &[(kind, 14., middle + 5.)],
        _ => &[],
    };
    for &(text, size, y) in lines {
        let line = Line {
            x: w.abs() / 2.,
            y,
            size,
            family: super::fonts::PLAIN,
            color: &gray,
            anchor: "middle",
        };
        line.write(text, &mut out.body);
    }
}
