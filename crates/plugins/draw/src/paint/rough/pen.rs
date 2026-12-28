//! O sorteio em andamento: cada risco consome os números na ordem do rough.js.

use std::f64::consts::PI;

use super::geometry::{hachure_lines, segment};
use super::{CURVE_STEPS, Ellipse, FILL_GAIN, Fill, Op, Part, Path, Point, Style, Wedge};

const OFFSET: f64 = 2.;
const HACHURE_ANGLE: f64 = -41.;

/// O estilo com o sorteio em andamento.
pub(super) struct Pen<'a> {
    style: &'a Style,
    seed: i32,
    roughness: f64,
    pub(super) single: bool,
}

impl<'a> Pen<'a> {
    pub(super) fn new(style: &'a Style) -> Self {
        Self {
            style,
            seed: style.seed.max(1),
            roughness: style.roughness,
            single: style.single,
        }
    }

    pub(super) fn random(&mut self) -> f64 {
        self.seed = self.seed.wrapping_mul(48271);
        f64::from(self.seed & i32::MAX) / 2147483648.
    }

    pub(super) fn between(&mut self, min: f64, max: f64) -> f64 {
        self.roughness * (self.random() * (max - min) + min)
    }

    pub(super) fn shake(&mut self, size: f64) -> f64 {
        self.between(-size, size)
    }

    pub(super) fn shaken(&mut self, [x, y]: Point, size: f64) -> Point {
        [x + self.shake(size), y + self.shake(size)]
    }

    pub(super) fn double_line(&mut self, a: Point, b: Point, filling: bool) -> Vec<Op> {
        let mut ops = self.line(a, b, false);
        if filling || !self.single {
            ops.extend(self.line(a, b, true));
        }
        ops
    }

    pub(super) fn line(&mut self, [x1, y1]: Point, [x2, y2]: Point, overlay: bool) -> Vec<Op> {
        let length_sq = (x1 - x2).powi(2) + (y1 - y2).powi(2);
        let length = length_sq.sqrt();
        let gain = match length {
            l if l < 200. => 1.,
            l if l > 500. => 0.4,
            l => -0.0016668 * l + 1.233334,
        };
        let offset = if OFFSET * OFFSET * 100. > length_sq {
            length / 10.
        } else {
            OFFSET
        };
        let size = if overlay { offset / 2. } else { offset };
        let bend = 0.2 + self.random() * 0.2;
        let mut shake = |size: f64| self.roughness_shake(size, gain);
        let mid_x = shake(OFFSET * (y2 - y1) / 200.);
        let mid_y = shake(OFFSET * (x1 - x2) / 200.);
        let keep = self.style.keep_corners;
        let mut shake = |fixed: bool| {
            if fixed {
                0.
            } else {
                self.roughness_shake(size, gain)
            }
        };
        let start = [x1 + shake(keep), y1 + shake(keep)];
        let curve = [
            mid_x + x1 + (x2 - x1) * bend + shake(false),
            mid_y + y1 + (y2 - y1) * bend + shake(false),
            mid_x + x1 + 2. * (x2 - x1) * bend + shake(false),
            mid_y + y1 + 2. * (y2 - y1) * bend + shake(false),
            x2 + shake(keep),
            y2 + shake(keep),
        ];
        vec![Op::Move(start), Op::Curve(curve)]
    }

    pub(super) fn roughness_shake(&mut self, size: f64, gain: f64) -> f64 {
        self.roughness * gain * (self.random() * (size + size) - size)
    }

    pub(super) fn lines(&mut self, points: &[Point], close: bool) -> Vec<Op> {
        let mut ops = Vec::new();
        for (from, to) in points.iter().zip(points.iter().skip(1)) {
            ops.extend(self.double_line(*from, *to, false));
        }
        if let (true, [first, _, .., last]) = (close, points) {
            ops.extend(self.double_line(*last, *first, false));
        }
        ops
    }

    pub(super) fn curve(&mut self, points: &[Point]) -> Vec<Op> {
        let mut ops = self.shaken_curve(points, 1. + self.roughness * 0.2);
        if !self.single {
            let mut second = Pen {
                seed: self.style.seed.max(1).wrapping_add(1),
                ..*self
            };
            ops.extend(second.shaken_curve(points, 1.5 * (1. + self.roughness * 0.22)));
        }
        ops
    }

    pub(super) fn shaken_curve(&mut self, points: &[Point], size: f64) -> Vec<Op> {
        let (Some(first), Some(last)) = (points.first(), points.last()) else {
            return Vec::new();
        };
        let mut shaken = vec![self.shaken(*first, size), self.shaken(*first, size)];
        shaken.extend(points.iter().skip(1).map(|point| self.shaken(*point, size)));
        if points.len() > 1 {
            shaken.push(self.shaken(*last, size));
        }
        self.smooth(&shaken)
    }

    /// Curva que passa pelos pontos do meio; o primeiro e o último só guiam.
    pub(super) fn smooth(&mut self, points: &[Point]) -> Vec<Op> {
        match points {
            [a, b] => self.line(*a, *b, true),
            [_, b, c] => vec![
                Op::Move(*b),
                Op::Curve([b[0], b[1], c[0], c[1], c[0], c[1]]),
            ],
            [_, start, _, _, ..] => {
                let mut ops = vec![Op::Move(*start)];
                ops.extend(points.windows(4).filter_map(segment).map(Op::Curve));
                ops
            }
            _ => Vec::new(),
        }
    }

    /// Os pontos da elipse para a curva e para o preenchimento.
    pub(super) fn ellipse_points(
        &mut self,
        e: &Ellipse,
        size: f64,
        overlap: f64,
    ) -> (Vec<Point>, Vec<Point>) {
        let at = |angle: f64, scale: f64| {
            [
                e.center[0] + scale * e.rx * angle.cos(),
                e.center[1] + scale * e.ry * angle.sin(),
            ]
        };
        let (mut core, mut all) = (Vec::new(), Vec::new());
        if self.roughness == 0. {
            let step = e.step / 4.;
            all.push(at(-step, 1.));
            let mut angle = 0.;
            while angle <= PI * 2. {
                core.push(at(angle, 1.));
                angle += step;
            }
            all.extend(&core);
            all.extend([at(0., 1.), at(step, 1.)]);
            return (all, core);
        }
        let start = self.shake(0.5) - PI / 2.;
        // O rough.js sorteia antes de somar: aqui a soma vem depois, com o mesmo resultado.
        let mut put = |angle: f64, scale: f64| {
            let (dx, dy) = (self.shake(size), self.shake(size));
            [
                dx + e.center[0] + scale * e.rx * angle.cos(),
                dy + e.center[1] + scale * e.ry * angle.sin(),
            ]
        };
        all.push(put(start - e.step, 0.9));
        let end = PI * 2. + start - 0.01;
        let mut angle = start;
        while angle < end {
            core.push(put(angle, 1.));
            angle += e.step;
        }
        all.extend(&core);
        all.push(put(start + PI * 2. + overlap * 0.5, 1.));
        all.push(put(start + overlap, 0.98));
        all.push(put(start + overlap * 0.5, 0.9));
        (all, core)
    }

    pub(super) fn ellipse(&mut self, e: &Ellipse) -> (Vec<Op>, Vec<Point>) {
        let inner = self.between(0.4, 1.);
        let overlap = e.step * self.between(0.1, inner);
        let (points, core) = self.ellipse_points(e, 1., overlap);
        let mut ops = self.smooth(&points);
        if !self.single && self.roughness != 0. {
            let (points, _) = self.ellipse_points(e, 1.5, 0.);
            ops.extend(self.smooth(&points));
        }
        (ops, core)
    }

    pub(super) fn path(&mut self, segments: &[Op]) -> Vec<Op> {
        let mut ops = Vec::new();
        let mut at = [0., 0.];
        for segment in segments {
            match *segment {
                Op::Move(to) => at = to,
                Op::Line(to) => {
                    ops.extend(self.double_line(at, to, false));
                    at = to;
                }
                Op::Curve(c) => {
                    ops.extend(self.bezier(at, c));
                    at = [c[4], c[5]];
                }
            }
        }
        ops
    }

    pub(super) fn bezier(&mut self, from: Point, c: [f64; 6]) -> Vec<Op> {
        let keep = self.style.keep_corners;
        let mut ops = Vec::new();
        for (pass, size) in [OFFSET, OFFSET + 0.3].into_iter().enumerate() {
            if pass == 1 && self.single {
                break;
            }
            let start = if pass == 0 || keep {
                from
            } else {
                self.shaken(from, OFFSET)
            };
            ops.push(Op::Move(start));
            let end = [c[4], c[5]];
            let end = if keep { end } else { self.shaken(end, size) };
            let a = self.shaken([c[0], c[1]], size);
            let b = self.shaken([c[2], c[3]], size);
            ops.push(Op::Curve([a[0], a[1], b[0], b[1], end[0], end[1]]));
        }
        ops
    }

    pub(super) fn solid(&mut self, points: &[Point]) -> Path {
        let ops = points.iter().enumerate().map(|(i, point)| {
            let point = self.shaken(*point, OFFSET);
            if i == 0 {
                Op::Move(point)
            } else {
                Op::Line(point)
            }
        });
        Path {
            part: Part::Solid,
            ops: ops.collect(),
        }
    }

    pub(super) fn hatch(&mut self, points: &[Point], fill: Fill) -> Path {
        let mut ops = self.hachure(points, HACHURE_ANGLE);
        if fill == Fill::CrossHatch {
            ops.extend(self.hachure(points, HACHURE_ANGLE + 90.));
        }
        Path {
            part: Part::Sketch,
            ops,
        }
    }

    pub(super) fn hachure(&mut self, points: &[Point], angle: f64) -> Vec<Op> {
        let gap = self.style.gap.max(0.1);
        let mut step = 1.;
        if self.roughness >= 1. && self.random() > 0.7 {
            step = gap;
        }
        let lines = hachure_lines(points, gap, angle + 90., step);
        lines
            .iter()
            .flat_map(|[a, b]| self.double_line(*a, *b, true))
            .collect()
    }

    /// O fundo de um polígono, no preenchimento pedido.
    pub(super) fn background(&mut self, points: &[Point]) -> Option<Path> {
        self.style.fill.map(|fill| match fill {
            Fill::Solid => self.solid(points),
            fill => self.hatch(points, fill),
        })
    }

    /// O fundo sólido de uma curva ou de um caminho: o próprio contorno, com
    /// um risco só e mais tremido.
    pub(super) fn merged(&mut self, draw: impl FnOnce(&mut Self) -> Vec<Op>) -> Path {
        let (roughness, single) = (self.roughness, self.single);
        self.roughness = if roughness == 0. {
            0.
        } else {
            roughness + FILL_GAIN
        };
        self.single = true;
        let ops = draw(self);
        (self.roughness, self.single) = (roughness, single);
        let ops = ops.into_iter().enumerate();
        let ops = ops.filter(|(i, op)| *i == 0 || !matches!(op, Op::Move(_)));
        Path {
            part: Part::Solid,
            ops: ops.map(|(_, op)| op).collect(),
        }
    }

    /// Os pontos da fatia de um arco, já com o centro e os raios sorteados.
    pub(super) fn arc(&mut self, wedge: &Wedge, size: f64) -> Vec<Op> {
        let Wedge {
            center: [cx, cy],
            rx,
            ry,
            start,
            stop,
        } = *wedge;
        let step = (PI / CURVE_STEPS).min((stop - start) / 2.);
        let offset = start + self.shake(0.1);
        let mut put = |angle: f64, scale: f64| {
            let (dx, dy) = (self.shake(size), self.shake(size));
            [
                dx + cx + scale * rx * angle.cos(),
                dy + cy + scale * ry * angle.sin(),
            ]
        };
        let mut points = vec![put(offset - step, 0.9)];
        let mut angle = offset;
        while angle <= stop {
            points.push(put(angle, 1.));
            angle += step;
        }
        let end = [cx + rx * stop.cos(), cy + ry * stop.sin()];
        points.extend([end, end]);
        self.smooth(&points)
    }
}
