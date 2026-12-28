//! As camadas: a ordem dos elementos na cena, que é a da tela e a do arquivo, e
//! o `index` de quem mudou de lugar.

use std::collections::BTreeSet;

use super::index::{many, valid};
use super::{Changes, Editor, select};
use crate::scene::Element;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Layering {
    #[default]
    Back,
    Backward,
    Forward,
    Front,
}

fn index_of(element: &Element) -> Option<&str> {
    let key = element.raw.get("index")?.as_str()?;
    valid(key).then_some(key)
}

/// Dá a cada elemento de `moved` uma chave entre as dos vizinhos. Os outros
/// ficam como vieram.
pub(super) fn reindex(elements: &mut [Element], moved: &BTreeSet<usize>) {
    let kept: Vec<(usize, String)> = (elements.iter().enumerate())
        .filter(|(ix, _)| !moved.contains(ix))
        .filter_map(|(ix, one)| Some((ix, index_of(one)?.to_owned())))
        .collect();
    let mut moved = moved.iter().copied().peekable();
    while let Some(first) = moved.next() {
        // Os que ficaram lado a lado dividem o mesmo vão.
        let mut end = first + 1;
        while moved.next_if_eq(&end).is_some() {
            end += 1;
        }
        let (before, after) = kept.split_at(kept.partition_point(|(ix, _)| *ix < first));
        let low = before.last().map(|(_, key)| key.as_str());
        let mut after = after.iter().map(|(_, key)| key.as_str());
        let high = after.find(|key| low.is_none_or(|low| *key > low));
        let keys = many(low, high, end - first);
        let places = elements.get_mut(first..end).into_iter().flatten();
        for (element, key) in places.zip(keys) {
            element.raw.insert("index".into(), key.into());
        }
    }
}

/// Os dois andam juntos: a forma e o texto dela, ou um grupo que o `chosen` não
/// divide com eles.
fn together(one: &Element, other: &Element, chosen: &Element) -> bool {
    let holds = |a: &Element, b: &Element| a.container_id() == Some(b.id.as_str());
    let grouped =
        |group: &String| other.group_ids.contains(group) && !chosen.group_ids.contains(group);
    holds(one, other) || holds(other, one) || one.group_ids.iter().any(grouped)
}

/// Sobe cada escolhido um passo em `order`: passa o vizinho inteiro, com o
/// grupo dele, e os apagados no caminho.
fn step_up(elements: &[Element], order: &mut [usize], chosen: &BTreeSet<usize>) {
    for at in (0..order.len()).rev() {
        let Some(mine) = order.get(at).filter(|ix| chosen.contains(ix)) else {
            continue;
        };
        let Some(mine) = elements.get(*mine) else {
            continue;
        };
        let above = |to: usize| {
            let ix = order.get(to).filter(|ix| !chosen.contains(ix))?;
            elements.get(*ix)
        };
        let mut end = at + 1;
        while above(end).is_some_and(|one| one.is_deleted) {
            end += 1;
        }
        let Some(neighbour) = above(end) else {
            continue;
        };
        while above(end + 1).is_some_and(|one| together(neighbour, one, mine)) {
            end += 1;
        }
        if let Some(run) = order.get_mut(at..=end) {
            run.rotate_left(1);
        }
    }
}

/// A ordem nova: em cada lugar, o lugar de onde o elemento vem.
fn arranged(elements: &[Element], chosen: &BTreeSet<usize>, to: Layering) -> Vec<usize> {
    let mut order: Vec<usize> = (0..elements.len()).collect();
    match to {
        Layering::Back => order.sort_by_key(|ix| !chosen.contains(ix)),
        Layering::Front => order.sort_by_key(|ix| chosen.contains(ix)),
        Layering::Forward => step_up(elements, &mut order, chosen),
        Layering::Backward => {
            order.reverse();
            step_up(elements, &mut order, chosen);
            order.reverse();
        }
    }
    order
}

impl Editor {
    pub(super) fn layer(&mut self, to: Layering) -> Changes {
        let chosen = select::followers(&self.scene, &self.selected, false);
        let order = arranged(&self.scene.elements, &chosen, to);
        self.reorder(order, &chosen)
    }

    /// Põe a cena na ordem `order`; `chosen` são os que se quis mover.
    pub(super) fn reorder(&mut self, order: Vec<usize>, chosen: &BTreeSet<usize>) -> Changes {
        if order.iter().copied().eq(0..self.scene.elements.len()) {
            return Changes::default();
        }
        let mut old: Vec<Option<Element>> = std::mem::take(&mut self.scene.elements)
            .into_iter()
            .map(Some)
            .collect();
        let taken = order.iter().filter_map(|&ix| old.get_mut(ix)?.take());
        self.scene.elements = taken.collect();
        let places = |set: &BTreeSet<usize>| -> BTreeSet<usize> {
            let found = order.iter().enumerate();
            found
                .filter(|(_, was)| set.contains(was))
                .map(|(now, _)| now)
                .collect()
        };
        let moved = places(chosen);
        self.selected = places(&self.selected);
        reindex(&mut self.scene.elements, &moved);
        Changes {
            elements: moved.into_iter().collect(),
            order: Some(order),
            done: true,
            ..Changes::default()
        }
    }
}
