//! O que um clique ou o laço pegam: o elemento, o grupo dele e quem vai junto.

use std::collections::BTreeSet;

use serde_json::Value;

use super::Point;
use super::hit::{Quad, hit};
use crate::paint::Rect;
use crate::scene::{Element, Kind, Scene};

/// Um elemento apagado ou preso não é pego.
pub(super) fn pickable(element: &Element) -> bool {
    !element.is_deleted && !element.locked
}

/// O elemento de cima em `at`. Um texto escrito numa forma conta como ela: com
/// a forma presa, o clique passa para o que está debaixo; apagada, fica o texto.
pub(super) fn topmost(scene: &Scene, at: Point, zoom: f64) -> Option<usize> {
    let elements = scene.elements.iter().enumerate().rev();
    let mut under = elements.filter(|(_, one)| pickable(one) && hit(one, at, zoom));
    under.find_map(|(ix, found)| owner(scene, ix, found))
}

/// Quem conta no lugar do elemento `ix`: a forma em que o texto está escrito, ou
/// ele mesmo. Nada, se a forma está presa.
pub(super) fn owner(scene: &Scene, ix: usize, element: &Element) -> Option<usize> {
    let around = element.container_id().and_then(|id| {
        let mut all = scene.elements.iter().enumerate();
        all.find(|(_, one)| one.id == id && !one.is_deleted)
    });
    match around {
        Some((around, shape)) => pickable(shape).then_some(around),
        None => Some(ix),
    }
}

/// O grupo que um clique no elemento pega: o de fora, ou o seguinte para dentro
/// depois do em que se entrou. `groupIds` vai do mais fundo ao mais de fora.
pub(super) fn group_of<'a>(element: &'a Element, entered: Option<&str>) -> Option<&'a str> {
    let groups = &element.group_ids;
    let end = entered
        .and_then(|entered| groups.iter().position(|group| group == entered))
        .unwrap_or(groups.len());
    let group = groups.get(end.checked_sub(1)?)?;
    Some(group)
}

/// O que é escolhido junto com o elemento `ix`: ele ou o grupo inteiro.
pub(super) fn unit(scene: &Scene, ix: usize, entered: Option<&str>) -> BTreeSet<usize> {
    let group = scene
        .elements
        .get(ix)
        .and_then(|one| group_of(one, entered));
    let Some(group) = group else {
        return BTreeSet::from([ix]);
    };
    let elements = scene.elements.iter().enumerate();
    let members =
        elements.filter(|(_, one)| pickable(one) && one.group_ids.iter().any(|id| id == group));
    members.map(|(ix, _)| ix).collect()
}

/// O retângulo entre dois cantos quaisquer.
pub(super) fn between(a: Point, b: Point) -> Rect {
    Rect {
        x: a[0].min(b[0]),
        y: a[1].min(b[1]),
        width: (b[0] - a[0]).abs(),
        height: (b[1] - a[1]).abs(),
    }
}

/// Tudo o que se pega; o texto escrito numa forma conta como ela.
pub(super) fn all(scene: &Scene) -> BTreeSet<usize> {
    let elements = scene.elements.iter().enumerate();
    let free = elements.filter(|(_, one)| pickable(one) && one.container_id().is_none());
    free.map(|(ix, _)| ix).collect()
}

/// O que o laço pega: os elementos inteiros dentro dele, com os grupos.
pub(super) fn inside(scene: &Scene, rect: Rect, entered: Option<&str>) -> BTreeSet<usize> {
    let holds = |[x, y]: Point| {
        x >= rect.x && x <= rect.x + rect.width && y >= rect.y && y <= rect.y + rect.height
    };
    let elements = scene.elements.iter().enumerate();
    let caught = elements.filter(|(_, one)| {
        pickable(one)
            && one.container_id().is_none()
            && Quad::of(one).corners().into_iter().all(holds)
    });
    let mut found = BTreeSet::new();
    let mut groups = BTreeSet::new();
    for (ix, element) in caught {
        match group_of(element, entered) {
            Some(group) => _ = groups.insert(group),
            None => _ = found.insert(ix),
        }
    }
    if !groups.is_empty() {
        let grouped = |one: &Element| one.group_ids.iter().any(|id| groups.contains(id.as_str()));
        let elements = scene.elements.iter().enumerate();
        let members = elements.filter(|(_, one)| pickable(one) && grouped(one));
        found.extend(members.map(|(ix, _)| ix));
    }
    found
}

/// Se o elemento já vai junto de um dos escolhidos: é o texto escrito nele ou,
/// ao mover, está na moldura escolhida.
pub(super) fn follows<'a>(
    scene: &'a Scene,
    selected: &BTreeSet<usize>,
    moving: bool,
) -> impl Fn(&Element) -> bool + use<'a> {
    let chosen = || selected.iter().filter_map(|&ix| scene.elements.get(ix));
    let ids: BTreeSet<&str> = chosen().map(|one| one.id.as_str()).collect();
    let frames: BTreeSet<&str> = chosen()
        .filter(|one| moving && one.kind == Kind::Frame)
        .map(|one| one.id.as_str())
        .collect();
    move |one| {
        let frame = one.raw.get("frameId").and_then(Value::as_str);
        one.container_id().is_some_and(|id| ids.contains(id))
            || frame.is_some_and(|id| frames.contains(id))
    }
}

/// Os escolhidos e quem vai com eles: os textos escritos neles e, ao mover, o
/// que está nas molduras escolhidas, com os textos.
pub(super) fn followers(
    scene: &Scene,
    selected: &BTreeSet<usize>,
    moving: bool,
) -> BTreeSet<usize> {
    let follows = follows(scene, selected, moving);
    let elements = scene.elements.iter().enumerate();
    let along = elements.filter(|(_, one)| !one.is_deleted && follows(one));
    let along = along.map(|(ix, _)| ix);
    let all = selected.iter().copied().chain(along).collect();
    if moving {
        followers(scene, &all, false)
    } else {
        all
    }
}
