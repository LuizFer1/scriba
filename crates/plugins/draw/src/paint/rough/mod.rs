//! O traço à mão do rough.js 4.6.4 (MIT, Copyright (c) 2019 Preet Shihn), com
//! os mesmos números sorteados: a mesma semente dá a mesma linha que no
//! Excalidraw. A ordem dos sorteios faz parte do desenho; não reordene as contas.

mod geometry;
mod pen;

use std::f64::consts::PI;

pub(super) use geometry::simplify;
use geometry::{flat_path, through};
pub(crate) use geometry::{flatten, segment_distance_sq, spline};
use pen::Pen;

pub type Point = [f64; 2];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op {
    Move(Point),
    Line(Point),
    Curve([f64; 6]),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// O contorno, riscado com a cor do traço.
    Outline,
    /// O fundo sólido, pintado com a cor de fundo.
    Solid,
    /// A hachura, riscada com a cor de fundo.
    Sketch,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Path {
    pub part: Part,
    pub ops: Vec<Op>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fill {
    Hachure,
    CrossHatch,
    Solid,
}

#[derive(Clone, Debug)]
pub struct Style {
    pub seed: i32,
    pub roughness: f64,
    pub fill: Option<Fill>,
    pub gap: f64,
    pub curve_fitting: f64,
    /// Um risco só, para tracejado e pontilhado.
    pub single: bool,
    pub keep_corners: bool,
    pub outline: bool,
}

impl Style {
    pub fn new(seed: i32) -> Self {
        Self {
            seed,
            roughness: 1.,
            fill: None,
            gap: 4.,
            curve_fitting: 0.95,
            single: false,
            keep_corners: false,
            outline: true,
        }
    }
}

const CURVE_STEPS: f64 = 9.;
/// O fundo sólido treme mais que o contorno.
const FILL_GAIN: f64 = 0.8;

pub(super) struct Ellipse {
    pub(super) center: Point,
    pub(super) rx: f64,
    pub(super) ry: f64,
    pub(super) step: f64,
}

pub(super) struct Wedge {
    pub(super) center: Point,
    pub(super) rx: f64,
    pub(super) ry: f64,
    pub(super) start: f64,
    pub(super) stop: f64,
}

impl Wedge {
    fn at(&self, angle: f64) -> Point {
        [
            self.center[0] + self.rx * angle.cos(),
            self.center[1] + self.ry * angle.sin(),
        ]
    }
}

/// O fundo antes do contorno, como o rough.js pinta.
fn stacked(style: &Style, background: Option<Path>, outline: Vec<Op>) -> Vec<Path> {
    let outline = style.outline.then_some(Path {
        part: Part::Outline,
        ops: outline,
    });
    background.into_iter().chain(outline).collect()
}

pub fn line(a: Point, b: Point, style: &Style) -> Vec<Path> {
    let ops = Pen::new(style).double_line(a, b, false);
    vec![Path {
        part: Part::Outline,
        ops,
    }]
}

/// Linha quebrada, aberta e sem fundo.
pub fn polyline(points: &[Point], style: &Style) -> Vec<Path> {
    let ops = Pen::new(style).lines(points, false);
    vec![Path {
        part: Part::Outline,
        ops,
    }]
}

pub fn polygon(points: &[Point], style: &Style) -> Vec<Path> {
    let mut pen = Pen::new(style);
    let outline = pen.lines(points, true);
    let background = pen.background(points);
    stacked(style, background, outline)
}

pub fn rectangle(width: f64, height: f64, style: &Style) -> Vec<Path> {
    polygon(
        &[[0., 0.], [width, 0.], [width, height], [0., height]],
        style,
    )
}

pub fn ellipse(center: Point, width: f64, height: f64, style: &Style) -> Vec<Path> {
    let mut pen = Pen::new(style);
    let mean = (((width / 2.).powi(2) + (height / 2.).powi(2)) / 2.).sqrt();
    let steps = (CURVE_STEPS / 200f64.sqrt() * (PI * 2. * mean).sqrt())
        .max(CURVE_STEPS)
        .ceil();
    let (mut rx, mut ry) = ((width / 2.).abs(), (height / 2.).abs());
    let loose = 1. - style.curve_fitting;
    rx += pen.shake(rx * loose);
    ry += pen.shake(ry * loose);
    let shape = Ellipse {
        center,
        rx,
        ry,
        step: PI * 2. / steps,
    };
    let (outline, core) = pen.ellipse(&shape);
    let background = style.fill.map(|fill| match fill {
        Fill::Solid => Path {
            part: Part::Solid,
            ops: pen.ellipse(&shape).0,
        },
        fill => pen.hatch(&core, fill),
    });
    stacked(style, background, outline)
}

pub fn curve(points: &[Point], style: &Style) -> Vec<Path> {
    let mut pen = Pen::new(style);
    let outline = pen.curve(points);
    let background = style
        .fill
        .filter(|_| points.len() >= 3)
        .map(|fill| match fill {
            Fill::Solid => pen.merged(|pen| pen.curve(points)),
            fill => {
                let flat = simplify(&flatten(&through(points), 10.), (1. + style.roughness) / 2.);
                pen.hatch(&flat, fill)
            }
        });
    stacked(style, background, outline)
}

/// Um caminho de trechos retos e curvos, sem fechar sozinho.
pub fn path(segments: &[Op], style: &Style) -> Vec<Path> {
    let mut pen = Pen::new(style);
    let outline = pen.path(segments);
    let background = style.fill.map(|fill| match fill {
        Fill::Solid => pen.merged(|pen| pen.path(segments)),
        fill => {
            let flat = simplify(&flat_path(segments), (1. + style.roughness) / 2.);
            pen.hatch(&flat, fill)
        }
    });
    stacked(style, background, outline)
}

/// Uma curva quadrática como cúbica.
pub fn quadratic(from: Point, control: Point, to: Point) -> Op {
    let near = |end: f64, control: f64| end + 2. * (control - end) / 3.;
    Op::Curve([
        near(from[0], control[0]),
        near(from[1], control[1]),
        near(to[0], control[0]),
        near(to[1], control[1]),
        to[0],
        to[1],
    ])
}

/// A fatia de uma elipse, do centro ao arco e de volta: `generator.arc` fechado.
pub fn arc(
    center: Point,
    width: f64,
    height: f64,
    start: f64,
    sweep: f64,
    style: &Style,
) -> Vec<Path> {
    let start = if start < 0. {
        start.rem_euclid(PI * 2.)
    } else {
        start
    };
    // Um arco sem abertura não anda: o passo dele seria zero.
    let sweep = sweep.clamp(0.001, PI * 2.);
    // O contorno e o fundo sorteiam cada um os seus raios.
    let wedge = |pen: &mut Pen| {
        let (rx, ry) = ((width / 2.).abs(), (height / 2.).abs());
        Wedge {
            center,
            rx: rx + pen.shake(rx * 0.01),
            ry: ry + pen.shake(ry * 0.01),
            start,
            stop: start + sweep,
        }
    };
    let mut pen = Pen::new(style);
    let shape = wedge(&mut pen);
    let mut outline = pen.arc(&shape, 1.);
    if !style.single {
        outline.extend(pen.arc(&shape, 1.5));
    }
    for angle in [shape.start, shape.stop] {
        outline.extend(pen.double_line(center, shape.at(angle), false));
    }
    let background = style.fill.map(|fill| {
        let shape = wedge(&mut pen);
        match fill {
            Fill::Solid => {
                pen.single = true;
                let mut ops = pen.arc(&shape, 1.);
                ops.extend([Op::Line(center), Op::Line(shape.at(shape.start))]);
                Path {
                    part: Part::Solid,
                    ops,
                }
            }
            fill => {
                let step = sweep / CURVE_STEPS;
                let mut points = Vec::new();
                let mut angle = shape.start;
                while angle <= shape.stop {
                    points.push(shape.at(angle));
                    angle += step;
                }
                points.extend([shape.at(shape.stop), center]);
                pen.hatch(&points, fill)
            }
        }
    });
    stacked(style, background, outline)
}

#[cfg(test)]
mod tests;
