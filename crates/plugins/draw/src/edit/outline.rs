//! O contorno de cada forma: o que o clique pega e onde a ponta de uma seta
//! presa encosta.

use std::f64::consts::{FRAC_PI_2, TAU};

use super::Point;
use super::hit::Quad;
use crate::paint::{bounded, corner_radius, flatten, points, rotate, spline};
use crate::scene::{Element, Kind};

/// Quanto a curva em retas pode se afastar, e os pontos de uma elipse.
const FLATNESS: f64 = 1.;
const ELLIPSE_STEPS: u32 = 48;
const CORNER_STEPS: u32 = 8;

fn closed(mut points: Vec<Point>) -> Vec<Point> {
    points.extend(points.first().copied());
    points
}

/// O risco do elemento, a partir de `x`, `y`, sem o giro.
pub(super) fn outline(element: &Element) -> Vec<Point> {
    let [w, h] = [element.width, element.height].map(bounded);
    match element.kind {
        Kind::Line | Kind::Arrow | Kind::Freedraw => {
            let points = points(element);
            let curved = element.kind != Kind::Freedraw && element.roundness.is_some();
            match points.as_slice() {
                &[one] => vec![one, one],
                // A mesma curva que o rough risca, em trechos retos.
                [_, _, _, ..] if curved => flatten(&spline(&points), FLATNESS),
                _ => points,
            }
        }
        Kind::Diamond => closed(vec![[w / 2., 0.], [w, h / 2.], [w / 2., h], [0., h / 2.]]),
        Kind::Ellipse => closed(
            (0..ELLIPSE_STEPS)
                .map(|step| {
                    let turn = TAU * f64::from(step) / f64::from(ELLIPSE_STEPS);
                    [w / 2. * (1. + turn.cos()), h / 2. * (1. + turn.sin())]
                })
                .collect(),
        ),
        _ => closed(vec![[0., 0.], [w, 0.], [w, h], [0., h]]),
    }
}

/// Um ponto está dentro se uma reta dele para a direita cruza o contorno um
/// número ímpar de vezes.
pub(super) fn surrounds(outline: &[Point], at: Point) -> bool {
    let sides = outline.iter().zip(outline.iter().cycle().skip(1));
    let crossed = sides.filter(|&(a, b)| {
        (a[1] > at[1]) != (b[1] > at[1])
            && at[0] < a[0] + (at[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
    });
    crossed.count() % 2 == 1
}

/// `at` da cena visto do elemento: a partir de `x`, `y` e sem o giro.
pub(super) fn unturned(element: &Element, at: Point) -> Point {
    let quad = Quad::of(element);
    let at = rotate(at, quad.center, -quad.angle);
    [at[0] - bounded(element.x), at[1] - bounded(element.y)]
}

/// O contorno de uma forma na cena, `gap` para fora dela.
pub(super) fn around(shape: &Element, gap: f64) -> Vec<Point> {
    let [a, b] = [shape.width, shape.height].map(|side| (bounded(side).abs() / 2.).max(0.5));
    // Os lados do losango são inclinados: a caixa cresce mais que a folga.
    let [x, y] = match shape.kind {
        Kind::Diamond => {
            let slant = gap * (1. / a).hypot(1. / b);
            [a * slant, b * slant]
        }
        _ => [gap, gap],
    };
    let mut grown = shape.clone();
    grown.x -= x;
    grown.y -= y;
    grown.width += 2. * x;
    grown.height += 2. * y;
    let quad = Quad::of(shape);
    let place = |[px, py]: Point| rotate([grown.x + px, grown.y + py], quad.center, quad.angle);
    outline(&grown).into_iter().map(place).collect()
}

/// O de [`around`] para mostrar: com os cantos da forma, e não retos.
pub(super) fn rounded(shape: &Element, gap: f64) -> Vec<Point> {
    let edge = around(shape, gap);
    let &[a, b, c, d, _] = edge.as_slice() else {
        return edge;
    };
    if shape.kind == Kind::Diamond {
        return edge;
    }
    let side = bounded(shape.width).abs().min(bounded(shape.height).abs());
    let radius = corner_radius(side, shape).max(0.) + gap;
    let turn = |(before, corner, after): (Point, Point, Point)| {
        let toward = |to: Point| {
            let way = [to[0] - corner[0], to[1] - corner[1]];
            let part = radius / way[0].hypot(way[1]).max(radius);
            way.map(|side| side * part)
        };
        let (from, to) = (toward(before), toward(after));
        (0..=CORNER_STEPS).map(move |step| {
            let angle = FRAC_PI_2 * f64::from(step) / f64::from(CORNER_STEPS);
            let (sin, cos) = angle.sin_cos();
            [0, 1].map(|axis| corner[axis] + (1. - sin) * from[axis] + (1. - cos) * to[axis])
        })
    };
    let corners = [(d, a, b), (a, b, c), (b, c, d), (c, d, a)];
    corners.into_iter().flat_map(turn).collect()
}

/// O ponto do contorno mais perto de `at`.
pub(super) fn nearest(outline: &[Point], at: Point) -> Point {
    let on_side = |side: &[Point]| {
        let &[a, b] = side else {
            return None;
        };
        let along = [b[0] - a[0], b[1] - a[1]];
        let length = along[0] * along[0] + along[1] * along[1];
        let dot = (at[0] - a[0]) * along[0] + (at[1] - a[1]) * along[1];
        let part = if length > 0. {
            (dot / length).clamp(0., 1.)
        } else {
            0.
        };
        Some([a[0] + along[0] * part, a[1] + along[1] * part])
    };
    let away = |point: &Point| (point[0] - at[0]).hypot(point[1] - at[1]);
    let sides = outline.windows(2).filter_map(on_side);
    sides
        .min_by(|one, other| away(one).total_cmp(&away(other)))
        .unwrap_or(at)
}

/// Onde o trecho de `from` a `to` entra no contorno. `None` se `from` já está
/// dentro ou se o trecho não chega a ele.
pub(super) fn entry(outline: &[Point], from: Point, to: Point) -> Option<Point> {
    if surrounds(outline, from) {
        return None;
    }
    let way = [to[0] - from[0], to[1] - from[1]];
    let cross = |a: Point, b: Point| a[0] * b[1] - a[1] * b[0];
    let crossings = outline.windows(2).filter_map(|side| {
        let &[a, b] = side else {
            return None;
        };
        let edge = [b[0] - a[0], b[1] - a[1]];
        let turn = cross(way, edge);
        if turn == 0. {
            return None;
        }
        let start = [a[0] - from[0], a[1] - from[1]];
        let (part, on_edge) = (cross(start, edge) / turn, cross(start, way) / turn);
        // A folga pega o trecho que passa bem num canto.
        let meets = (0. ..=1.).contains(&part) && (-1e-9..=1. + 1e-9).contains(&on_edge);
        meets.then_some(part)
    });
    let first = crossings.min_by(f64::total_cmp)?;
    Some([from[0] + way[0] * first, from[1] + way[1] * first])
}
