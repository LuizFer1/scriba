//! A geometria do que se clica: a caixa girada de um elemento ou da escolha, o
//! contorno de cada forma e as alças.

use std::f64::consts::TAU;

use super::{Grip, Point};
use crate::paint::{Theme, bounded, color, extent, is_loop, points, rotate};
use crate::scene::{Element, Kind};

/// A folga para pegar uma borda, em pixels de tela.
const HIT_SLACK: f64 = 10.;
/// Quanto a caixa da escolha passa dos elementos, na tela.
pub(crate) const PAD: f64 = 8.;
/// Do alto da caixa à alça de giro, na tela.
const TURN_GAP: f64 = 28.;
/// Meio lado do quadrado em que uma alça é pega, na tela. Menor que [`PAD`],
/// para a borda do elemento não ser da alça.
const REACH: f64 = 7.;
/// Um lado menor que isto, na tela, não tem alça no meio.
const SIDE_ROOM: f64 = 32.;
/// Os pontos por trecho de uma curva e os de uma elipse.
const CURVE_STEPS: u32 = 12;
const ELLIPSE_STEPS: u32 = 48;

/// Um retângulo girado em torno do meio.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Quad {
    pub center: Point,
    /// Metade da largura e da altura.
    pub half: Point,
    pub angle: f64,
}

impl Quad {
    pub fn of(element: &Element) -> Self {
        let [low, high] = extent(element);
        let middle = |axis: usize| (low[axis] + high[axis]) / 2.;
        Self {
            center: [
                bounded(element.x) + middle(0),
                bounded(element.y) + middle(1),
            ],
            half: [(high[0] - low[0]) / 2., (high[1] - low[1]) / 2.],
            angle: bounded(element.angle),
        }
    }

    /// O retângulo sem giro em volta de todos.
    pub fn around<'a>(elements: impl Iterator<Item = &'a Element>) -> Option<Self> {
        let corners = elements.flat_map(|one| Self::of(one).corners());
        let start = [[f64::MAX; 2], [f64::MIN; 2]];
        let [low, high] = corners.fold(start, |[low, high], at| {
            [
                [low[0].min(at[0]), low[1].min(at[1])],
                [high[0].max(at[0]), high[1].max(at[1])],
            ]
        });
        (low[0] <= high[0]).then(|| Self {
            center: [(low[0] + high[0]) / 2., (low[1] + high[1]) / 2.],
            half: [(high[0] - low[0]) / 2., (high[1] - low[1]) / 2.],
            angle: 0.,
        })
    }

    /// `at` da cena visto de dentro: a partir do meio e sem o giro.
    pub fn local(&self, at: Point) -> Point {
        let at = rotate(at, self.center, -self.angle);
        [at[0] - self.center[0], at[1] - self.center[1]]
    }

    /// O contrário de [`Quad::local`].
    pub fn place(&self, local: Point) -> Point {
        let at = [self.center[0] + local[0], self.center[1] + local[1]];
        rotate(at, self.center, self.angle)
    }

    pub fn grown(self, by: f64) -> Self {
        Self {
            half: [self.half[0] + by, self.half[1] + by],
            ..self
        }
    }

    pub fn corners(&self) -> [Point; 4] {
        let [w, h] = self.half;
        [[-w, -h], [w, -h], [w, h], [-w, h]].map(|corner| self.place(corner))
    }

    /// `at` cai na caixa desenhada em volta, com a folga dela.
    pub fn holds(&self, at: Point, zoom: f64) -> bool {
        let local = self.local(at);
        let half = self.grown(PAD / zoom).half;
        local[0].abs() <= half[0] && local[1].abs() <= half[1]
    }
}

/// As alças de uma caixa e onde ficam na cena: a de giro, se houver, e as oito
/// de tamanho, ou quatro numa caixa pequena.
pub(super) fn grips(quad: &Quad, zoom: f64, turns: bool) -> Vec<(Grip, Point)> {
    let outer = quad.grown(PAD / zoom);
    let [w, h] = outer.half;
    let room = |half: f64| 2. * half * zoom >= SIDE_ROOM;
    let turn = turns.then(|| (Grip::Turn, outer.place([0., -h - TURN_GAP / zoom])));
    let sides = [-1., 0., 1.]
        .into_iter()
        .flat_map(|x| [-1., 0., 1.].map(|y| [x, y]));
    let sizes = sides.filter(|&[x, y]| {
        let corner = x != 0. && y != 0.;
        let middle = (x == 0. && y != 0. && room(quad.half[0]))
            || (y == 0. && x != 0. && room(quad.half[1]));
        corner || middle
    });
    let sizes = sizes.map(|[x, y]| (Grip::Size([x, y]), outer.place([x * w, y * h])));
    turn.into_iter().chain(sizes).collect()
}

/// A alça debaixo de `at`.
pub(super) fn grabbed(quad: &Quad, grips: &[(Grip, Point)], at: Point, zoom: f64) -> Option<Grip> {
    let at = quad.local(at);
    let reach = REACH / zoom;
    let under = grips.iter().find(|(_, place)| {
        let place = quad.local(*place);
        (at[0] - place[0]).abs() <= reach && (at[1] - place[1]).abs() <= reach
    });
    under.map(|(grip, _)| *grip)
}

fn closed(mut points: Vec<Point>) -> Vec<Point> {
    points.extend(points.first().copied());
    points
}

/// A curva que passa pelos pontos, como a do rough, em trechos retos.
fn smoothed(points: &[Point]) -> Vec<Point> {
    let at = |ix: usize| points.get(ix.min(points.len().saturating_sub(1)));
    let mut out: Vec<Point> = points.first().copied().into_iter().collect();
    for ix in 0..points.len().saturating_sub(1) {
        let four = (at(ix.saturating_sub(1)), at(ix), at(ix + 1), at(ix + 2));
        let (Some(&a), Some(&b), Some(&c), Some(&d)) = four else {
            continue;
        };
        for step in 1..=CURVE_STEPS {
            let t = f64::from(step) / f64::from(CURVE_STEPS);
            let u = 1. - t;
            out.push([0, 1].map(|axis| {
                let first = b[axis] + (c[axis] - a[axis]) / 6.;
                let second = c[axis] - (d[axis] - b[axis]) / 6.;
                u * u * u * b[axis]
                    + 3. * u * u * t * first
                    + 3. * u * t * t * second
                    + t * t * t * c[axis]
            }));
        }
    }
    out
}

/// O risco do elemento, a partir de `x`, `y`, sem o giro.
fn outline(element: &Element) -> Vec<Point> {
    let [w, h] = [element.width, element.height].map(bounded);
    match element.kind {
        Kind::Line | Kind::Arrow | Kind::Freedraw => {
            let points = points(element);
            let curved = element.kind != Kind::Freedraw && element.roundness.is_some();
            match points.as_slice() {
                &[one] => vec![one, one],
                [_, _, _, ..] if curved => smoothed(&points),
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

/// Se o elemento é pego também por dentro.
fn filled(element: &Element) -> bool {
    let background = || color(&element.background_color, Theme::Light).is_some();
    match element.kind {
        Kind::Image | Kind::Text | Kind::Unknown => true,
        Kind::Arrow | Kind::Frame => false,
        Kind::Line | Kind::Freedraw => background() && is_loop(&points(element)),
        Kind::Rectangle | Kind::Diamond | Kind::Ellipse => background(),
    }
}

fn distance(at: Point, a: Point, b: Point) -> f64 {
    let (side, to) = ([b[0] - a[0], b[1] - a[1]], [at[0] - a[0], at[1] - a[1]]);
    let length = side[0] * side[0] + side[1] * side[1];
    let part = if length > 0. {
        ((to[0] * side[0] + to[1] * side[1]) / length).clamp(0., 1.)
    } else {
        0.
    };
    (to[0] - side[0] * part).hypot(to[1] - side[1] * part)
}

/// Um ponto está dentro se uma reta dele para a direita cruza o contorno um
/// número ímpar de vezes.
fn surrounds(outline: &[Point], at: Point) -> bool {
    let sides = outline.iter().zip(outline.iter().cycle().skip(1));
    let crossed = sides.filter(|&(a, b)| {
        (a[1] > at[1]) != (b[1] > at[1])
            && at[0] < a[0] + (at[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
    });
    crossed.count() % 2 == 1
}

/// Se o ponto `at` da cena pega o elemento.
pub(super) fn hit(element: &Element, at: Point, zoom: f64) -> bool {
    let quad = Quad::of(element);
    let at = rotate(at, quad.center, -quad.angle);
    let at = [at[0] - bounded(element.x), at[1] - bounded(element.y)];
    let reach = HIT_SLACK / zoom + bounded(element.stroke_width).abs() / 2.;
    let outline = outline(element);
    let near = outline
        .windows(2)
        .any(|side| matches!(side, &[a, b] if distance(at, a, b) <= reach));
    near || (filled(element) && surrounds(&outline, at))
}
