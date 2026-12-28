//! Setas presas às formas. A ponta presa guarda o lugar dela na caixa da forma
//! (`fixedPoint`, em frações) e encosta no contorno, a 5 px, quando um dos dois
//! lados anda. Uma ligação para um id que não existe fica como veio.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use serde_json::{Value, json};

use super::create::measure;
use super::hit::Quad;
use super::outline::{around, entry, nearest, rounded, surrounds};
use super::{Changes, Drag, Editor, Grip, Point, State, select, text};
use crate::paint::{points, rotate};
use crate::scene::{Element, Kind};

/// A distância da ponta presa ao contorno, na cena.
const GAP: f64 = 5.;
/// A do contorno que mostra onde ela vai prender.
const HINT_GAP: f64 = 7.;
/// A que distância uma ponta solta ainda prende, em pixels de tela.
const REACH: f64 = 10.;
/// Longe o bastante para estar fora de qualquer forma.
const FAR: f64 = 1e7;
/// As duas pontas: o começo e o fim.
const KEYS: [&str; 2] = ["startBinding", "endBinding"];

/// Uma ponta a levar até a forma dela.
struct Tie<'a> {
    shape: &'a Element,
    /// O lugar na caixa da forma, em frações.
    ratio: Point,
    /// A forma andou em relação à seta.
    moved: bool,
    /// O modo `inside` do Excalidraw: a ponta fica no lugar dela, dentro.
    inside: bool,
}

fn bindable(element: &Element) -> bool {
    let shape = matches!(
        element.kind,
        Kind::Rectangle | Kind::Diamond | Kind::Ellipse | Kind::Text | Kind::Image
    );
    // O texto escrito numa forma conta como ela.
    shape && select::pickable(element) && element.container_id().is_none()
}

/// A forma de cima que prende uma ponta solta em `at`.
fn near(elements: &[Element], at: Point, reach: f64) -> Option<usize> {
    elements.iter().rposition(|one| {
        bindable(one) && {
            let edge = around(one, 0.);
            let on = nearest(&edge, at);
            surrounds(&edge, at) || (on[0] - at[0]).hypot(on[1] - at[1]) <= reach
        }
    })
}

/// As formas que as duas pontas de `path` pegam; na mesma, nenhuma prende.
fn targets(elements: &[Element], path: &[Point], reach: f64) -> [Option<usize>; 2] {
    let found =
        [path.first(), path.last()].map(|tip| tip.and_then(|&tip| near(elements, tip, reach)));
    match found {
        [Some(start), Some(end)] if start == end => [None, None],
        _ => found,
    }
}

/// O lugar da ponta `tip` na caixa da forma; de fora, o mais perto dela.
fn ratio(shape: &Element, tip: Point) -> Point {
    let edge = around(shape, 0.);
    let on = if surrounds(&edge, tip) {
        tip
    } else {
        nearest(&edge, tip)
    };
    let quad = Quad::of(shape);
    let local = quad.local(on);
    [0, 1].map(|axis| match quad.half[axis] {
        half if half > 0. => local[axis] / (2. * half) + 0.5,
        _ => 0.5,
    })
}

/// O contrário de [`ratio`].
fn spot(shape: &Element, ratio: Point) -> Point {
    let quad = Quad::of(shape);
    quad.place([0, 1].map(|axis| (ratio[axis] - 0.5) * 2. * quad.half[axis]))
}

/// O id da forma a que a ponta `end` está presa.
fn bound(arrow: &Element, end: usize) -> Option<&str> {
    arrow.raw.get(KEYS[end])?.get("elementId")?.as_str()
}

fn fixed(arrow: &Element, end: usize) -> Option<Point> {
    let point = arrow.raw.get(KEYS[end])?.get("fixedPoint")?;
    Some([point.get(0)?.as_f64()?, point.get(1)?.as_f64()?])
}

fn inside(arrow: &Element, end: usize) -> bool {
    let mode = arrow.raw.get(KEYS[end]).and_then(|one| one.get("mode"));
    mode.and_then(Value::as_str) == Some("inside")
}

fn set_binding(arrow: &mut Element, end: usize, id: &str, ratio: Point) {
    let binding = json!({ "elementId": id, "fixedPoint": ratio, "mode": "orbit" });
    arrow.raw.insert(KEYS[end].into(), binding);
}

/// Os pontos da seta na cena.
fn path(arrow: &Element) -> Vec<Point> {
    let center = Quad::of(arrow).center;
    let place = |[x, y]: Point| rotate([arrow.x + x, arrow.y + y], center, arrow.angle);
    points(arrow).into_iter().map(place).collect()
}

/// Quais pontas do caminho `old` saíram do lugar em `new`.
fn walked(old: &[Point], new: &[Point]) -> [bool; 2] {
    let tips = [old.first().zip(new.first()), old.last().zip(new.last())];
    tips.map(|tip| tip.is_some_and(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1]) > 1e-6))
}

/// As formas em que as pontas `ends` da seta se prendem; nunca na que a outra,
/// parada, já segura.
fn found(elements: &[Element], arrow: &Element, ends: [bool; 2], reach: f64) -> [Option<usize>; 2] {
    let near = targets(elements, &path(arrow), reach);
    [0, 1].map(|end| {
        let other = bound(arrow, 1 - end).filter(|_| !ends[1 - end]);
        let free = |&at: &usize| other != elements.get(at).map(|one| one.id.as_str());
        near[end].filter(|at| ends[end] && free(at))
    })
}

/// A seta que o arrasto leva sozinha por uma alça de tamanho.
pub(super) fn pulled(drag: &Drag, elements: &[Element]) -> Option<usize> {
    let sizing = drag.started && matches!(drag.grip, Grip::Size(_));
    let arrow = |ix: &usize| elements.get(*ix).is_some_and(|one| one.kind == Kind::Arrow);
    drag.single.filter(|ix| sizing && arrow(ix))
}

fn elbowed(arrow: &Element) -> bool {
    arrow.raw.get("elbowed") == Some(&Value::Bool(true))
}

/// Junta às mudanças os que mudaram de desenho por causa das setas.
fn reshape(changes: &mut Changes, places: BTreeSet<usize>) {
    for list in [&mut changes.elements, &mut changes.reshaped] {
        let all: BTreeSet<usize> = list.iter().chain(&places).copied().collect();
        *list = all.into_iter().collect();
    }
}

/// Grava o caminho na seta: o começo em `x`, `y`, sem giro.
fn lay(arrow: &mut Element, path: &[Point]) {
    let Some(&[x, y]) = path.first() else {
        return;
    };
    (arrow.x, arrow.y, arrow.angle) = (x, y, 0.);
    let relative: Vec<Point> = path.iter().map(|at| [at[0] - x, at[1] - y]).collect();
    arrow.raw.insert("points".into(), json!(relative));
    measure(arrow);
}

/// Leva ao contorno as pontas presas cuja forma andou. Numa seta de dois pontos
/// uma puxa a outra, porque a reta muda. Em cotovelo, os trechos continuam
/// retos.
fn aim(path: &mut Vec<Point>, ties: &[Option<Tie>; 2], elbowed: bool) {
    let Some(last) = path.len().checked_sub(1).filter(|&last| last > 0) else {
        return;
    };
    let straight = last == 1;
    let any = ties.iter().flatten().any(|tie| tie.moved);
    let aimed = [0, 1].map(|end| {
        let tie = ties[end].as_ref()?;
        if !(tie.moved || straight && any) {
            return None;
        }
        let (tip, next) = [(0, 1), (last, last - 1)][end];
        let way = [path[next][0] - path[tip][0], path[next][1] - path[tip][1]];
        // O eixo do trecho da ponta.
        let along = usize::from(way[0].abs() < way[1].abs());
        let focus = spot(tie.shape, tie.ratio);
        let from = match &ties[1 - end] {
            _ if elbowed => {
                let mut from = focus;
                from[along] += FAR.copysign(way[along]);
                from
            }
            Some(other) if straight => spot(other.shape, other.ratio),
            _ => path[next],
        };
        let edge = around(tie.shape, GAP);
        let met = entry(&edge, from, focus).filter(|_| !tie.inside);
        Some((tip, next, along, met.unwrap_or(focus)))
    });
    for &(tip, next, along, to) in aimed.iter().flatten() {
        path[tip] = to;
        // O ponto vizinho anda no outro eixo, para o trecho continuar reto.
        if elbowed && !straight {
            path[next][1 - along] = to[1 - along];
        }
    }
    let Some((_, _, along, _)) = aimed.into_iter().flatten().next() else {
        return;
    };
    let (start, end, across) = (path[0], path[last], 1 - along);
    // O trecho único que entortou vira três.
    if elbowed && straight && (start[across] - end[across]).abs() > 1e-6 {
        let middle = (start[along] + end[along]) / 2.;
        let mut corners = [start, end];
        corners[0][along] = middle;
        corners[1][along] = middle;
        path.splice(1..1, corners);
    }
}

fn same_place(a: &Element, b: &Element) -> bool {
    let place = |one: &Element| [one.x, one.y, one.width, one.height, one.angle];
    place(a) == place(b) && a.raw.get("points") == b.raw.get("points")
}

/// A seta e a forma andaram o mesmo, sem mudar de tamanho nem girar.
fn together(arrow: &Element, old: &Element, shape: &Element, was: &Element) -> bool {
    let same = |a: f64, b: f64| (a - b).abs() < 1e-6;
    let kept = |a: &Element, b: &Element| {
        same(a.width, b.width) && same(a.height, b.height) && same(a.angle, b.angle)
    };
    kept(arrow, old)
        && kept(shape, was)
        && same(arrow.x - old.x, shape.x - was.x)
        && same(arrow.y - old.y, shape.y - was.y)
}

/// Devolve à seta o lugar e as ligações que ela tinha.
fn put_back(arrow: &mut Element, old: &Element) {
    (arrow.x, arrow.y, arrow.angle) = (old.x, old.y, old.angle);
    (arrow.width, arrow.height) = (old.width, old.height);
    for key in KEYS.into_iter().chain(["points"]) {
        if let Some(value) = old.raw.get(key) {
            arrow.raw.insert(key.into(), value.clone());
        }
    }
}

/// A seta como fica depois do gesto, e as pontas que se soltaram. `old` é a
/// seta no último passo, `dragged` diz que o gesto mexeu nela mesma e `shape`
/// dá uma forma como está, como estava e se o gesto a leva.
fn retied<'a>(
    arrow: &Element,
    old: &Element,
    dragged: bool,
    shape: impl Fn(&str) -> Option<(&'a Element, &'a Element, bool)>,
) -> (Element, Vec<usize>) {
    let mut new = arrow.clone();
    if !dragged {
        put_back(&mut new, old);
    }
    let tips = path(old);
    let strayed = walked(&tips, &path(&new));
    let mut loose = Vec::new();
    let ties = [0, 1].map(|end| {
        let (now, was, chosen) = shape(bound(&new, end)?)?;
        let changed = !same_place(now, was);
        // A ponta saiu do lugar e a forma não.
        let left = strayed[end] && !changed;
        // A forma foi apagada, ou a ponta foi levada para longe dela.
        if now.is_deleted && !was.is_deleted || left && !chosen {
            loose.push(end);
            return None;
        }
        let tip = *[tips.first(), tips.last()][end]?;
        // Uma forma do gesto que ficou, como no alinhar, chama a ponta de volta.
        let apart = changed && !(dragged && together(arrow, old, now, was));
        Some(Tie {
            shape: now,
            ratio: fixed(&new, end).unwrap_or_else(|| ratio(was, tip)),
            moved: !now.is_deleted && (apart || left),
            inside: inside(&new, end),
        })
    });
    let before = path(&new);
    let mut after = before.clone();
    aim(&mut after, &ties, elbowed(&new));
    let shifted = walked(&before, &after);
    for (end, tie) in ties.iter().enumerate() {
        let Some(tie) = tie else {
            continue;
        };
        // A ligação antiga, sem `fixedPoint`, só é reescrita se a ponta andou.
        if shifted[end] && fixed(&new, end).is_none() {
            set_binding(&mut new, end, &tie.shape.id, tie.ratio);
        }
    }
    if after != before {
        lay(&mut new, &after);
    }
    (new, loose)
}

/// Põe o rótulo da seta no lugar: o de antes, se ela voltou, ou no meio do
/// caminho novo. Devolve onde ele está, se mudou.
fn relabel(elements: &mut [Element], ix: usize, old: &Element, before: &Before) -> Option<usize> {
    let arrow = elements.get(ix)?;
    let back = same_place(arrow, old);
    let id = arrow.id.as_str();
    let label = elements
        .iter()
        .position(|one| !one.is_deleted && one.container_id() == Some(id))?;
    let shown = elements.get(label)?.clone();
    if back {
        let was = *before.get(shown.id.as_str())?;
        *elements.get_mut(label)? = was.clone();
    } else {
        text::refit(elements, std::iter::once(label), |_| 0.);
    }
    (elements.get(label) != Some(&shown)).then_some(label)
}

/// Os elementos como estavam no último passo, pelo id. Um id repetido não diz de
/// qual deles se fala: fica de fora.
type Before<'a> = HashMap<&'a str, &'a Element>;

fn before(elements: &[Arc<Element>]) -> Before<'_> {
    let mut found: HashMap<&str, Option<&Element>> = HashMap::new();
    for element in elements {
        found
            .entry(&element.id)
            .and_modify(|seen| *seen = None)
            .or_insert(Some(element));
    }
    let single = found.into_iter();
    single.filter_map(|(id, one)| Some((id, one?))).collect()
}

/// O que um gesto pede às setas presas.
#[derive(Default)]
struct Plan<'a> {
    /// As setas que mudam: o lugar, como ficam e como estavam.
    arrows: Vec<(usize, Element, &'a Element)>,
    /// Os lugares das formas que deixam de ter uma seta, e o id dela.
    released: Vec<(usize, String)>,
}

/// Uma seta presa a alguma coisa.
fn holds(element: &Element) -> bool {
    element.kind == Kind::Arrow && (0..2).any(|end| bound(element, end).is_some())
}

/// `dragged` são os que o gesto leva; só um gesto acabado (`done`) solta.
fn plan<'a>(
    elements: &[Element],
    before: &Before<'a>,
    dragged: &BTreeSet<usize>,
    done: bool,
) -> Plan<'a> {
    let places: HashMap<&str, usize> = (elements.iter().enumerate())
        .map(|(ix, one)| (one.id.as_str(), ix))
        .collect();
    let shape = |id: &str| {
        let ix = *places.get(id)?;
        Some((elements.get(ix)?, *before.get(id)?, dragged.contains(&ix)))
    };
    let mut plan = Plan::default();
    let mut released = Vec::new();
    for (ix, arrow) in elements.iter().enumerate().filter(|(_, one)| holds(one)) {
        // A seta nova ainda não tem de onde vir.
        let Some(&old) = before.get(arrow.id.as_str()) else {
            continue;
        };
        if arrow.is_deleted {
            if !old.is_deleted {
                let ids = (0..2).filter_map(|end| bound(arrow, end));
                released.extend(ids.map(|id| (id.to_owned(), arrow.id.clone())));
            }
            continue;
        }
        let own = dragged.contains(&ix) && !same_place(arrow, old);
        let (mut new, loose) = retied(arrow, old, own, shape);
        for end in loose.into_iter().filter(|_| done) {
            if let Some(id) = bound(&new, end) {
                released.push((id.to_owned(), new.id.clone()));
                new.raw.insert(KEYS[end].into(), Value::Null);
            }
        }
        if new != *arrow {
            plan.arrows.push((ix, new, old));
        }
    }
    let released = released.into_iter().filter(|_| done);
    plan.released = released
        .filter_map(|(shape, arrow)| Some((*places.get(shape.as_str())?, arrow)))
        .collect();
    plan
}

/// Leva o plano à cena. Devolve os lugares mudados.
fn carry_out(elements: &mut [Element], before: &Before, plan: Plan) -> BTreeSet<usize> {
    let mut changed = BTreeSet::new();
    // As setas que mudaram de lugar, e não só de ligação.
    let mut rerouted = Vec::new();
    for (ix, new, old) in plan.arrows {
        if let Some(slot) = elements.get_mut(ix) {
            if !same_place(slot, &new) {
                rerouted.push((ix, old));
            }
            *slot = new;
            changed.insert(ix);
        }
    }
    for (ix, old) in rerouted {
        changed.extend(relabel(elements, ix, old, before));
    }
    for (ix, arrow) in plan.released {
        if let Some(shape) = elements.get_mut(ix) {
            let other = |one: &Value| one.get("id").and_then(Value::as_str) != Some(&arrow);
            shape.bound_elements.retain(other);
            changed.insert(ix);
        }
    }
    changed
}

impl Editor {
    /// A folga para prender, na cena; com Ctrl, nada prende.
    fn reach(&self) -> Option<f64> {
        (!self.loose).then(|| REACH / self.zoom)
    }

    /// O contorno da forma que vai prender a ponta que se arrasta, e a ponta.
    pub fn tie_hint(&self) -> Option<(Vec<Point>, Point)> {
        let elements = &self.scene.elements;
        let (ix, ends) = match &self.state {
            State::Create(super::Creation { ix: Some(ix), .. }) | State::Points(ix) => {
                (*ix, [false, true])
            }
            State::Drag(drag) => {
                let ix = pulled(drag, elements)?;
                let (_, old) = drag.before.iter().find(|(at, _)| *at == ix)?;
                (ix, walked(&path(old), &path(elements.get(ix)?)))
            }
            _ => return None,
        };
        let arrow = elements.get(ix).filter(|one| one.kind == Kind::Arrow)?;
        let [start, end] = found(elements, arrow, ends, self.reach()?);
        let path = path(arrow);
        let tip = end.map_or(path.first(), |_| path.last())?;
        Some((rounded(elements.get(end.or(start)?)?, HINT_GAP), *tip))
    }

    /// Prende as pontas `ends` de uma seta às formas que elas tocam. Devolve os
    /// lugares das formas.
    pub(super) fn tie(&mut self, ix: usize, ends: [bool; 2]) -> Vec<usize> {
        let Some(reach) = self.reach() else {
            return Vec::new();
        };
        let elements = &mut self.scene.elements;
        let Some(mut arrow) = elements
            .get(ix)
            .filter(|one| one.kind == Kind::Arrow)
            .cloned()
        else {
            return Vec::new();
        };
        let mut route = path(&arrow);
        let found = found(elements, &arrow, ends, reach);
        // Uma seta solta fica com os números que o gesto deu.
        if found == [None, None] {
            return Vec::new();
        }
        let ties = [0, 1].map(|end| {
            let shape = elements.get(found[end]?)?;
            let tip = *[route.first(), route.last()][end]?;
            Some(Tie {
                shape,
                ratio: ratio(shape, tip),
                moved: true,
                inside: false,
            })
        });
        for (end, tie) in ties.iter().enumerate() {
            if let Some(tie) = tie {
                set_binding(&mut arrow, end, &tie.shape.id, tie.ratio);
            }
        }
        aim(&mut route, &ties, elbowed(&arrow));
        lay(&mut arrow, &route);
        let shapes: Vec<usize> = found.into_iter().flatten().collect();
        for &shape in &shapes {
            if let Some(shape) = elements.get_mut(shape) {
                let listed = |one: &Value| one.get("id").and_then(Value::as_str) == Some(&arrow.id);
                if !shape.bound_elements.iter().any(listed) {
                    shape
                        .bound_elements
                        .push(json!({ "type": "arrow", "id": arrow.id }));
                }
            }
        }
        if let Some(slot) = elements.get_mut(ix) {
            *slot = arrow;
        }
        shapes
    }

    /// Ao soltar, a seta levada por uma alça prende a ponta que andou.
    pub(super) fn retie(&mut self, changes: &mut Changes) {
        let Some(ix) = changes.pulled else {
            return;
        };
        let Some(arrow) = self.scene.elements.get(ix) else {
            return;
        };
        let mut all = self.history.before().iter();
        let Some(old) = all.find(|one| one.id == arrow.id).map(Arc::clone) else {
            return;
        };
        let shapes = self.tie(ix, walked(&path(&old), &path(arrow)));
        if shapes.is_empty() {
            return;
        }
        let before = before(self.history.before());
        let label = relabel(&mut self.scene.elements, ix, &old, &before);
        reshape(
            changes,
            shapes.into_iter().chain([ix]).chain(label).collect(),
        );
    }

    /// Acompanha o que o gesto mudou: as pontas presas vão com as formas e, num
    /// gesto acabado, solta-se o que se separou.
    pub(super) fn follow(&mut self, changes: &mut Changes) {
        let elements = &self.scene.elements;
        if !elements.iter().any(holds) {
            return;
        }
        let before = before(self.history.before());
        let dragged = select::followers(&self.scene, &self.selected, true);
        let plan = plan(elements, &before, &dragged, changes.done);
        let reshaped = carry_out(&mut self.scene.elements, &before, plan);
        if !reshaped.is_empty() {
            reshape(changes, reshaped);
        }
    }
}
