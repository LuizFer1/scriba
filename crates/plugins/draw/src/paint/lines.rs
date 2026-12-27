//! Linhas e setas: retas, curvas e em cotovelo.

use serde_json::Value;

use super::rough::{self, Op, Path, Point};
use super::shapes::{self, Ink};
use super::{Context, Out, arrowheads, points};
use crate::scene::{Element, Kind};

/// A distância entre as pontas que ainda fecha um laço.
const LOOP: f64 = 8.;
const ELBOW_RADIUS: f64 = 16.;

pub(super) fn is_loop(points: &[Point]) -> bool {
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

/// Os trechos retos de uma seta em cotovelo, com os cantos arredondados.
fn elbow(points: &[Point]) -> Vec<Op> {
    let distance = |a: Point, b: Point| (b[0] - a[0]).hypot(b[1] - a[1]);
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

pub(super) fn draw(context: &Context, element: &Element, out: &mut Out) {
    let points = points(element);
    let paths = shaft(context, element, &points);
    let ink: Ink = shapes::ink(context, element);
    shapes::write_paths(&paths, &ink, &mut out.body);
    if element.kind == Kind::Arrow
        && let Some(outline) = paths.last()
    {
        arrowheads::draw(context, element, &points, &outline.ops, &mut out.body);
    }
}
