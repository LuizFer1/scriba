//! A geometria do que se clica: a caixa girada de um elemento ou da escolha e
//! as alças.

use super::outline::{outline, surrounds, unturned};
use super::{Grip, Point};
use crate::paint::{Theme, bounded, color, extent, is_loop, points, rotate, segment_distance_sq};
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
/// Entre a alça do canto e o botão ao lado dela, na tela.
const BADGE_GAP: f64 = 2.;
/// Um lado menor que isto, na tela, não tem alça no meio.
const SIDE_ROOM: f64 = 32.;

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

    /// Onde fica o meio de um botão de lado `side`, na tela, posto na diagonal
    /// do canto de cima e à direita sem tocar na alça dele, com qualquer giro.
    pub fn badge(&self, side: f64, zoom: f64) -> Point {
        let by = PAD + REACH + side / 2. + BADGE_GAP;
        self.grown(by / zoom).corners()[1]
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

/// Se `at` está dentro do contorno do elemento, mesmo sem preenchimento.
pub(super) fn within(element: &Element, at: Point) -> bool {
    surrounds(&outline(element), unturned(element, at))
}

/// A que distância do contorno o elemento ainda é pego.
pub(super) fn reach(element: &Element, zoom: f64) -> f64 {
    HIT_SLACK / zoom + bounded(element.stroke_width).abs() / 2.
}

/// Se o ponto `at` da cena pega o elemento.
pub(super) fn hit(element: &Element, at: Point, zoom: f64) -> bool {
    let at = unturned(element, at);
    let reach = reach(element, zoom);
    let outline = outline(element);
    let near = outline
        .windows(2)
        .any(|side| matches!(side, &[a, b] if segment_distance_sq(at, a, b) <= reach * reach));
    near || (filled(element) && surrounds(&outline, at))
}

#[cfg(test)]
mod tests {
    // Importação explícita: `use super::*` traria o `test` do GPUI.
    use super::{Quad, grabbed, grips};

    #[test]
    fn a_badge_never_covers_a_grip_at_any_angle() {
        for degrees in [0., 45., 90., 135., 180., 270.] {
            for (side, zoom) in [(22., 1.), (33., 1.), (22., 0.5), (33., 2.)] {
                let quad = Quad {
                    center: [10., 20.],
                    half: [50., 30.],
                    angle: f64::to_radians(degrees),
                };
                let [x, y] = quad.badge(side, zoom);
                let all = grips(&quad, zoom, true);
                let half = side / 2. / zoom;
                for dx in [-half, 0., half] {
                    for dy in [-half, 0., half] {
                        let at = [x + dx, y + dy];
                        let under = grabbed(&quad, &all, at, zoom);
                        assert_eq!(under, None, "{degrees} {side} {zoom} {dx} {dy}");
                    }
                }
            }
        }
    }
}
