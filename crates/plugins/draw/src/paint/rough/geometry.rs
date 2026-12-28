//! As contas sem sorteio: curvas em pontos, simplificação e as linhas da
//! hachura.

use std::f64::consts::PI;

use super::{Op, Point};

/// Uma forma absurda não prende o programa na hachura.
const MAX_SCAN: usize = 100_000;
/// Uma forma recortada tem muitas linhas em cada altura.
const MAX_LINES: usize = 200_000;

/// O trecho entre os dois pontos do meio de quatro.
pub(super) fn segment(four: &[Point]) -> Option<[f64; 6]> {
    let &[a, b, c, d] = four else {
        return None;
    };
    Some([
        b[0] + (c[0] - a[0]) / 6.,
        b[1] + (c[1] - a[1]) / 6.,
        c[0] + (b[0] - d[0]) / 6.,
        c[1] + (b[1] - d[1]) / 6.,
        c[0],
        c[1],
    ])
}

/// Os pontos de controle da curva que passa por `points`.
pub(super) fn through(points: &[Point]) -> Vec<Point> {
    if let [a, b, c] = points {
        return vec![*a, *b, *c, *c];
    }
    spline(points)
}

/// Os de [`through`] sem o caso de três pontos: a curva passa por todos.
pub(crate) fn spline(points: &[Point]) -> Vec<Point> {
    let (Some(first), Some(last)) = (points.first(), points.last()) else {
        return Vec::new();
    };
    let padded: Vec<Point> = [*first]
        .into_iter()
        .chain(points.iter().copied())
        .chain([*last])
        .collect();
    let mut out = vec![*first];
    for [a, b, c, d, e, f] in padded.windows(4).filter_map(segment) {
        out.extend([[a, b], [c, d], [e, f]]);
    }
    out
}

pub(super) fn lerp(a: Point, b: Point, t: f64) -> Point {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

fn distance_sq(a: Point, b: Point) -> f64 {
    (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)
}

/// Os pontos de uma sequência de curvas cúbicas.
pub(crate) fn flatten(controls: &[Point], tolerance: f64) -> Vec<Point> {
    let mut out = Vec::new();
    for four in controls.windows(4).step_by(3) {
        if let &[a, b, c, d] = four {
            split([a, b, c, d], tolerance, 0, &mut out);
        }
    }
    out
}

fn split([p1, p2, p3, p4]: [Point; 4], tolerance: f64, depth: u8, out: &mut Vec<Point>) {
    let bend = |axis: usize| {
        let u = 3. * p2[axis] - 2. * p1[axis] - p4[axis];
        let v = 3. * p3[axis] - 2. * p4[axis] - p1[axis];
        (u * u).max(v * v)
    };
    if bend(0) + bend(1) < tolerance || depth > 16 {
        if out
            .last()
            .is_none_or(|last| distance_sq(*last, p1).sqrt() > 1.)
        {
            out.push(p1);
        }
        out.push(p4);
        return;
    }
    let (q1, q2, q3) = (lerp(p1, p2, 0.5), lerp(p2, p3, 0.5), lerp(p3, p4, 0.5));
    let (r1, r2) = (lerp(q1, q2, 0.5), lerp(q2, q3, 0.5));
    let middle = lerp(r1, r2, 0.5);
    split([p1, q1, r1, middle], tolerance, depth + 1, out);
    split([middle, r2, q3, p4], tolerance, depth + 1, out);
}

pub(super) fn flat_path(segments: &[Op]) -> Vec<Point> {
    let mut out: Vec<Point> = Vec::new();
    let mut pending: Vec<Point> = Vec::new();
    for segment in segments {
        match *segment {
            Op::Move(to) | Op::Line(to) => {
                out.extend(flatten(&pending, 1.));
                pending.clear();
                out.push(to);
            }
            Op::Curve(c) => {
                if pending.is_empty() {
                    pending.push(out.last().copied().unwrap_or_default());
                }
                pending.extend([[c[0], c[1]], [c[2], c[3]], [c[4], c[5]]]);
            }
        }
    }
    out.extend(flatten(&pending, 1.));
    out
}

/// Ramer–Douglas–Peucker, com pilha própria: um traço longo não estoura a do
/// programa.
pub(crate) fn simplify(points: &[Point], distance: f64) -> Vec<Point> {
    let mut out = Vec::new();
    let mut waiting = vec![points];
    while let Some(points) = waiting.pop() {
        let [first, middle @ .., last] = points else {
            continue;
        };
        let mut far = (0., 0);
        for (i, point) in middle.iter().enumerate() {
            let d = segment_distance_sq(*point, *first, *last);
            if d > far.0 {
                far = (d, i + 1);
            }
        }
        if far.0.sqrt() > distance
            && let (Some(before), Some(after)) = (points.get(..=far.1), points.get(far.1..))
        {
            // O de antes por cima, para sair primeiro.
            waiting.extend([after, before]);
            continue;
        }
        if out.is_empty() {
            out.push(*first);
        }
        out.push(*last);
    }
    out
}

pub(crate) fn segment_distance_sq(p: Point, a: Point, b: Point) -> f64 {
    let length = distance_sq(a, b);
    if length == 0. {
        return distance_sq(p, a);
    }
    let t = ((p[0] - a[0]) * (b[0] - a[0]) + (p[1] - a[1]) * (b[1] - a[1])) / length;
    distance_sq(p, lerp(a, b, t.clamp(0., 1.)))
}

fn rotate([x, y]: Point, degrees: f64) -> Point {
    let (sin, cos) = (PI / 180. * degrees).sin_cos();
    [x * cos - y * sin, x * sin + y * cos]
}

struct Edge {
    top: f64,
    bottom: f64,
    x: f64,
    slope: f64,
}

/// As linhas paralelas que cobrem o polígono: gira, varre na horizontal e desgira.
pub(super) fn hachure_lines(points: &[Point], gap: f64, angle: f64, step: f64) -> Vec<[Point; 2]> {
    let mut turned: Vec<Point> = points.iter().map(|point| rotate(*point, angle)).collect();
    if let (Some(first), Some(last)) = (turned.first().copied(), turned.last())
        && first != *last
    {
        turned.push(first);
    }
    if turned.len() <= 2 {
        return Vec::new();
    }
    let mut edges: Vec<Edge> = turned
        .iter()
        .zip(turned.iter().skip(1))
        .filter(|(a, b)| a[1] != b[1])
        .map(|(&a, &b)| {
            let top = a[1].min(b[1]);
            Edge {
                top,
                bottom: a[1].max(b[1]),
                x: if top == a[1] { a[0] } else { b[0] },
                slope: (b[0] - a[0]) / (b[1] - a[1]),
            }
        })
        .collect();
    edges.sort_by(|a, b| {
        a.top
            .total_cmp(&b.top)
            .then(a.x.total_cmp(&b.x))
            .then(a.bottom.total_cmp(&b.bottom))
    });
    let mut lines = Vec::new();
    let mut waiting = edges.into_iter().peekable();
    let Some(mut y) = waiting.peek().map(|edge| edge.top) else {
        return lines;
    };
    let mut active: Vec<Edge> = Vec::new();
    for round in 0..MAX_SCAN {
        if active.is_empty() && waiting.peek().is_none() || lines.len() > MAX_LINES {
            break;
        }
        while let Some(edge) = waiting.next_if(|edge| edge.top <= y) {
            active.push(edge);
        }
        active.retain(|edge| edge.bottom > y);
        active.sort_by(|a, b| a.x.total_cmp(&b.x));
        if step != 1. || round as f64 % gap == 0. {
            let mut pairs = active.iter();
            while let (Some(a), Some(b)) = (pairs.next(), pairs.next()) {
                let ends = [[round_half_up(a.x), y], [round_half_up(b.x), y]];
                lines.push(ends.map(|end| rotate(end, -angle)));
            }
        }
        y += step;
        for edge in &mut active {
            edge.x += step * edge.slope;
        }
    }
    lines
}

/// `Math.round`: a metade sobe, também nos negativos.
fn round_half_up(value: f64) -> f64 {
    (value + 0.5).floor()
}
