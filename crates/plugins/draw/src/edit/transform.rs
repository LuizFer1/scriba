//! Mover, redimensionar e girar. Cada passo parte dos elementos como estavam no
//! começo do gesto, para voltar ao ponto de partida devolver os mesmos números.

use std::f64::consts::{PI, TAU};

use serde_json::Value;

use super::hit::Quad;
use super::{Drag, Modifiers, Point, text};
use crate::paint::{extent, has_points, rotate};
use crate::scene::{Element, Kind};

/// O passo do giro com Shift.
pub(super) const SNAP: f64 = PI / 12.;

/// Por onde a escolha é arrastada.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Grip {
    Move,
    /// Uma das alças da caixa: de que lado está, em cada eixo, -1, 0 ou 1.
    Size(Point),
    Turn,
}

/// Leva os elementos do gesto até `at`. Devolve quanto andaram desde o passo
/// anterior, se só andaram.
pub(super) fn apply(
    drag: &mut Drag,
    elements: &mut [Element],
    at: Point,
    modifiers: Modifiers,
) -> Option<Point> {
    let (from, quad) = (drag.from, drag.quad);
    let changed: Box<dyn Fn(&Element) -> Element + '_> = match drag.grip {
        Grip::Move => {
            let total = [at[0] - from[0], at[1] - from[1]];
            let step = [total[0] - drag.moved[0], total[1] - drag.moved[1]];
            drag.moved = total;
            for (ix, before) in &drag.before {
                if let Some(element) = elements.get_mut(*ix) {
                    *element = moved(before, total);
                }
            }
            return Some(step);
        }
        Grip::Size(side) => resizing(drag, side, at, modifiers),
        Grip::Turn => {
            let angle = |p: Point| (p[1] - quad.center[1]).atan2(p[0] - quad.center[0]);
            let mut by = angle(at) - angle(from);
            if modifiers.shift {
                by = ((quad.angle + by) / SNAP).round() * SNAP - quad.angle;
            }
            let arrows: Vec<&str> = drag
                .before
                .iter()
                .filter(|(_, one)| one.kind == Kind::Arrow)
                .map(|(_, one)| one.id.as_str())
                .collect();
            Box::new(move |before| {
                // O rótulo de uma seta anda com ela e continua na horizontal.
                let label = before.container_id().is_some_and(|id| arrows.contains(&id));
                let mut after = turned(before, quad.center, by);
                if label {
                    after.angle = before.angle;
                }
                after
            })
        }
    };
    for (ix, before) in &drag.before {
        if let Some(element) = elements.get_mut(*ix) {
            *element = changed(before);
        }
    }
    None
}

/// Depois de um passo do redimensionamento, o texto das formas que mudaram
/// quebra de novo. O de uma forma que voltou ao que era fica como veio.
pub(super) fn rewrap(drag: &Drag, side: Point, elements: &mut [Element], modifiers: Modifiers) {
    let same = |id: &str| {
        let mut all = drag.before.iter();
        all.any(|(ix, before)| before.id == id && elements.get(*ix) == Some(before))
    };
    let changed: Vec<usize> = drag
        .before
        .iter()
        .map(|(ix, _)| *ix)
        .filter(|&ix| {
            let around = elements.get(ix).and_then(Element::container_id);
            !around.is_some_and(same)
        })
        .collect();
    let quad = drag.quad;
    text::refit(elements, changed.into_iter(), |shape| {
        held(quad, side, modifiers, shape)
    });
}

/// O lado de `shape` que o redimensionamento deixa parado em Y, para o texto a
/// fazer crescer para o outro: -1 o alto, 0 o meio, 1 o baixo.
fn held(quad: Quad, side: Point, modifiers: Modifiers, shape: &Element) -> f64 {
    if modifiers.alt || (side[1] == 0. && modifiers.shift) {
        return 0.;
    }
    if side[1] == 0. {
        return -1.;
    }
    // O lado oposto à alça; passando dele, a forma vira e é o outro dela.
    let anchor = -side[1] * quad.half[1];
    (anchor - quad.local(Quad::of(shape).center)[1]).signum()
}

pub(super) fn moved(element: &Element, by: Point) -> Element {
    let mut element = element.clone();
    element.x += by[0];
    element.y += by[1];
    element
}

/// Gira `by` radianos em torno de `pivot`.
fn turned(element: &Element, pivot: Point, by: f64) -> Element {
    if by.rem_euclid(TAU) == 0. {
        return element.clone();
    }
    let center = Quad::of(element).center;
    let now = rotate(center, pivot, by);
    let mut element = moved(element, [now[0] - center[0], now[1] - center[1]]);
    element.angle = (element.angle + by).rem_euclid(TAU);
    element
}

/// Quanto cada lado cresce e o ponto da caixa que fica parado, a partir do meio
/// dela, quando a alça do lado `side` anda `by`.
fn factors(
    quad: Quad,
    side: Point,
    by: Point,
    modifiers: Modifiers,
    uniform: bool,
) -> (Point, Point) {
    let anchor = [0, 1].map(|axis| {
        if modifiers.alt {
            0.
        } else {
            -side[axis] * quad.half[axis]
        }
    });
    let mut factor = [0, 1].map(|axis| {
        let edge = side[axis] * quad.half[axis];
        let length = edge - anchor[axis];
        if length.abs() < 1e-9 {
            return 1.;
        }
        (edge + by[axis] - anchor[axis]) / length
    });
    if uniform || modifiers.shift {
        let kept = match side {
            [x, y] if x != 0. && y != 0. => factor[0].abs().max(factor[1].abs()),
            [x, _] if x != 0. => factor[0].abs(),
            _ => factor[1].abs(),
        };
        // Só um elemento sozinho pode virar do avesso.
        factor = factor.map(|one| if uniform { kept } else { kept.copysign(one) });
    }
    // Nenhum lado fica com menos de uma unidade: de zero não se volta.
    let factor = [0, 1].map(|axis| {
        let least = (1. / (2. * quad.half[axis]).max(1.)).min(1.);
        factor[axis].abs().max(least).copysign(factor[axis])
    });
    (anchor, factor)
}

/// O que fazer com cada elemento do gesto ao puxar a alça `side` até `at`. Um
/// elemento sozinho cresce nos eixos dele e leva o texto junto, sem mudar o
/// tamanho da letra; vários, ou um texto, crescem por igual.
fn resizing<'a>(
    drag: &'a Drag,
    side: Point,
    at: Point,
    modifiers: Modifiers,
) -> Box<dyn Fn(&Element) -> Element + 'a> {
    let quad = drag.quad;
    let single = drag.single.and_then(|single| {
        let found = drag.before.iter().find(|(ix, _)| *ix == single)?;
        Some(&found.1)
    });
    let uniform = single.is_none_or(|one| one.kind == Kind::Text);
    let [from, to] = [drag.from, at].map(|p| quad.local(p));
    let by = [to[0] - from[0], to[1] - from[1]];
    let (anchor, factor) = factors(quad, side, by, modifiers, uniform);
    let sized = move |before: &Element| {
        if factor == [1., 1.] {
            return before.clone();
        }
        let local = quad.local(Quad::of(before).center);
        let center = [0, 1].map(|axis| anchor[axis] + (local[axis] - anchor[axis]) * factor[axis]);
        sized(before, quad.place(center), factor)
    };
    let Some(single) = single else {
        return Box::new(sized);
    };
    let grown = sized(single);
    let (old, new) = (Quad::of(single).center, Quad::of(&grown).center);
    let along = [new[0] - old[0], new[1] - old[1]];
    Box::new(move |before| {
        if before.id == grown.id {
            grown.clone()
        } else {
            moved(before, along)
        }
    })
}

/// O elemento com os lados multiplicados por `factor` e o meio em `center`.
fn sized(before: &Element, center: Point, factor: Point) -> Element {
    let mut element = before.clone();
    element.width *= factor[0].abs();
    element.height *= factor[1].abs();
    if has_points(before) {
        let points = element.raw.get_mut("points").and_then(Value::as_array_mut);
        for point in points.into_iter().flatten() {
            let sides = point.as_array_mut().into_iter().flatten();
            for (side, factor) in sides.zip(factor) {
                if let Some(value) = side.as_f64() {
                    *side = (value * factor).into();
                }
            }
        }
    }
    if before.kind == Kind::Text {
        let size = element.raw.get("fontSize").and_then(Value::as_f64);
        let size = size.unwrap_or(20.) * factor[0].abs();
        element.raw.insert("fontSize".into(), size.into());
    }
    let [low, high] = extent(&element);
    element.x = center[0] - (low[0] + high[0]) / 2.;
    element.y = center[1] - (low[1] + high[1]) / 2.;
    element
}
