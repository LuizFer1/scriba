//! O traço livre, com o contorno do `perfect-freehand`, como o Excalidraw.

use std::f64::consts::PI;
use std::fmt::Write;

use perfect_freehand::{InputPoint, StrokeOptions, get_stroke};
use serde_json::Value;

use super::colors::color;
use super::rough::{self, Point};
use super::shapes;
use super::{Context, Out, lines, number, points};
use crate::scene::Element;

/// O contorno como curvas pelos pontos do meio (`getSvgPathFromStroke`).
fn outline_data(points: &[Point], out: &mut String) {
    let Some(&[x, y]) = points.first() else {
        return;
    };
    let _ = write!(out, "M{x:.2} {y:.2}Q");
    let next = points.iter().cycle().skip(1);
    for (&[x, y], &[u, v]) in points.iter().zip(next) {
        let _ = write!(
            out,
            "{x:.2} {y:.2} {:.2} {:.2} ",
            (x + u) / 2.,
            (y + v) / 2.
        );
    }
    let _ = write!(out, "L{x:.2} {y:.2}Z");
}

fn streamline(element: &Element) -> f64 {
    let options = element.raw.get("strokeOptions");
    number(options.and_then(|one| one.get("streamline"))).unwrap_or(0.5)
}

/// A largura varia com a pressão, gravada ou simulada pela velocidade.
fn pressured(element: &Element, points: &[Point]) -> Vec<Point> {
    let pressures = element.raw.get("pressures").and_then(Value::as_array);
    let flag = element.raw.get("simulatePressure").and_then(Value::as_bool);
    // Sem o campo, as pressões gravadas valem.
    let simulate = flag.unwrap_or_else(|| pressures.is_none_or(Vec::is_empty));
    let input: Vec<InputPoint> = points
        .iter()
        .enumerate()
        .map(|(ix, &point)| {
            let pressure = pressures.and_then(|list| list.get(ix)?.as_f64());
            InputPoint::Array(point, pressure.filter(|_| !simulate))
        })
        .collect();
    let options = StrokeOptions {
        size: Some(shapes::stroke_width(element) * 4.25),
        thinning: Some(0.6),
        smoothing: Some(0.5),
        streamline: Some(streamline(element)),
        easing: Some(|t| (t * PI / 2.).sin()),
        simulate_pressure: Some(simulate),
        last: Some(true),
        ..Default::default()
    };
    get_stroke(&input, &options)
}

/// Largura fixa: uma linha grossa pelos pontos. O 1,4 do Excalidraw é o raio do
/// `LaserPointer`, então a largura é o dobro.
fn constant(element: &Element, points: &[Point], stroke: &str, out: &mut String) {
    let width = shapes::stroke_width(element) * 2.8;
    let _ = write!(
        out,
        "<path fill=\"none\" stroke=\"{stroke}\" stroke-width=\"{width}\" \
         stroke-linecap=\"round\" stroke-linejoin=\"round\" d=\""
    );
    // O primeiro ponto repetido faz um ponto só aparecer.
    let first = points.iter().take(1);
    for (ix, [x, y]) in first.chain(points).enumerate() {
        let command = if ix == 0 { 'M' } else { 'L' };
        let _ = write!(out, "{command}{x:.2} {y:.2}");
    }
    out.push_str("\"/>");
}

pub(super) fn draw(context: &Context, element: &Element, out: &mut Out) {
    let points = points(element);
    if lines::is_loop(&points)
        && let Some(fill) = shapes::fill(context, element)
    {
        let mut style = shapes::style(element, false);
        style.fill = Some(fill);
        style.outline = false;
        let paths = rough::curve(&rough::simplify(&points, 0.75), &style);
        shapes::write_paths(&paths, &shapes::ink(context, element), &mut out.body);
    }
    let Some(stroke) = color(&element.stroke_color, context.theme) else {
        return;
    };
    let options = element.raw.get("strokeOptions");
    let variability = options.and_then(|one| one.get("variability")?.as_str());
    if variability == Some("constant") {
        constant(element, &points, &stroke, &mut out.body);
        return;
    }
    let _ = write!(out.body, "<path fill=\"{stroke}\" d=\"");
    outline_data(&pressured(element, &points), &mut out.body);
    out.body.push_str("\"/>");
}
