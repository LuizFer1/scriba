//! Linhas e setas: retas, curvas e em cotovelo.

use std::fmt::Write;

use serde_json::Value;

use super::rough::{self, Op, Path, Point};
use super::shapes::{self, Ink};
use super::{Context, Out, arrowheads, bounded, center, points, rotate};
use crate::scene::{Element, Kind};

/// A folga da linha em volta do texto dela.
const GAP: f64 = 5.;
/// Além disto não há traço a mostrar em volta de uma seta.
const FAR: f64 = 1e5;

/// A distância entre as pontas que ainda fecha um laço.
const LOOP: f64 = 8.;
const ELBOW_RADIUS: f64 = 16.;

pub(crate) fn is_loop(points: &[Point]) -> bool {
    let (Some(first), Some(last)) = (points.first(), points.last()) else {
        return false;
    };
    points.len() >= 3 && (first[0] - last[0]).hypot(first[1] - last[1]) <= LOOP
}

/// O ponto de `from` na direção de `to`, a `distance` dele.
fn toward(from: Point, to: Point, distance: f64) -> Point {
    let length = (to[0] - from[0]).hypot(to[1] - from[1]);
    if length == 0. {
        return from;
    }
    let part = distance / length;
    [
        from[0] + (to[0] - from[0]) * part,
        from[1] + (to[1] - from[1]) * part,
    ]
}

fn distance(a: Point, b: Point) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

/// Os pontos sem os degraus curtos demais para se ver: menos de 1 px entre dois
/// trechos no mesmo sentido, que o rough desenharia como um nó (`isJog`).
fn without_jogs(points: &[Point]) -> Vec<Point> {
    // O item `n` diz se há um degrau entre os pontos `n + 1` e `n + 2`.
    let jogs: Vec<bool> = points
        .windows(4)
        .map(|four| {
            let &[a, b, c, d] = four else {
                return false;
            };
            let ahead = (b[0] - a[0]) * (d[0] - c[0]) + (b[1] - a[1]) * (d[1] - c[1]);
            distance(b, c) < 1. && distance(a, b) >= 1. && distance(c, d) >= 1. && ahead > 0.
        })
        .collect();
    let jog = |ix: Option<usize>| ix.and_then(|ix| jogs.get(ix)) == Some(&true);
    let kept = points.iter().enumerate();
    kept.filter(|&(ix, _)| !jog(ix.checked_sub(1)) && !jog(ix.checked_sub(2)))
        .map(|(_, point)| *point)
        .collect()
}

/// Os trechos retos de uma seta em cotovelo, com os cantos arredondados.
fn elbow(points: &[Point]) -> Vec<Op> {
    let points = without_jogs(points);
    let mut ops: Vec<Op> = points.first().copied().map(Op::Move).into_iter().collect();
    for three in points.windows(3) {
        let &[before, corner, after] = three else {
            continue;
        };
        let radius = ELBOW_RADIUS
            .min(distance(corner, before) / 2.)
            .min(distance(corner, after) / 2.);
        let start = toward(corner, before, radius);
        ops.push(Op::Line(start));
        ops.push(rough::quadratic(
            start,
            corner,
            toward(corner, after, radius),
        ));
    }
    ops.extend(points.last().copied().map(Op::Line));
    ops
}

/// O risco da linha, sem as pontas.
fn shaft(context: &Context, element: &Element, points: &[Point]) -> Vec<Path> {
    let elbowed = element.kind == Kind::Arrow
        && element.raw.get("elbowed").and_then(Value::as_bool) == Some(true);
    let mut style = shapes::style(element, elbowed);
    if element.kind == Kind::Line && is_loop(points) {
        style.fill = shapes::fill(context, element);
    }
    if elbowed {
        rough::path(&elbow(points), &style)
    } else if element.roundness.is_some() {
        rough::curve(points, &style)
    } else if style.fill.is_some() {
        rough::polygon(points, &style)
    } else {
        rough::polyline(points, &style)
    }
}

/// Um recorte com um buraco onde o texto da seta está. O texto não gira com
/// ela: os cantos dele são desgirados para as coordenadas da seta.
fn gap(element: &Element, label: &Element, id: &str) -> String {
    let [x, y] = [label.x - element.x, label.y - element.y].map(bounded);
    let [width, height] = [label.width, label.height].map(bounded);
    let [left, right] = [x - GAP, x + width + GAP];
    let [top, bottom] = [y - GAP, y + height + GAP];
    let turn = -bounded(element.angle);
    let corners = [[left, top], [right, top], [right, bottom], [left, bottom]];
    let [a, b, c, d] = corners.map(|corner| {
        let [x, y] = rotate(corner, center(element), turn);
        format!("{x:.2} {y:.2}")
    });
    format!(
        "<clipPath id=\"{id}\"><path clip-rule=\"evenodd\" \
         d=\"M-{FAR} -{FAR}H{FAR}V{FAR}H-{FAR}ZM{a}L{b}L{c}L{d}Z\"/></clipPath>"
    )
}

pub(super) fn draw(context: &Context, element: &Element, out: &mut Out) {
    let label = context.labels.get(element.id.as_str());
    let label = label.filter(|_| element.kind == Kind::Arrow);
    if let Some(label) = label {
        let id = format!("label{}-{}", element.seed, out.id);
        out.defs.push_str(&gap(element, label, &id));
        let _ = write!(out.body, "<g clip-path=\"url(#{id})\">");
    }
    let points = points(element);
    let paths = shaft(context, element, &points);
    let ink: Ink = shapes::ink(context, element);
    shapes::write_paths(&paths, &ink, &mut out.body);
    if element.kind == Kind::Arrow
        && let Some(outline) = paths.last()
    {
        arrowheads::draw(context, element, &points, &outline.ops, &mut out.body);
    }
    if label.is_some() {
        out.body.push_str("</g>");
    }
}
