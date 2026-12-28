//! O desfazer do quadro. Cada passo é a lista de elementos de antes; o que um
//! passo não mudou é o mesmo valor nos dois lados, sem cópia.

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::sync::Arc;

use super::{Changes, Editor, select};
use crate::scene::{Element, Kind, Scene};

const MAX_STEPS: usize = 200;

type Snapshot = Vec<Arc<Element>>;

#[derive(Default)]
pub(super) struct History {
    /// A cena no último passo.
    now: Snapshot,
    past: VecDeque<Snapshot>,
    future: Vec<Snapshot>,
}

fn by_id(snapshot: &Snapshot) -> HashMap<&str, &Arc<Element>> {
    snapshot.iter().map(|one| (one.id.as_str(), one)).collect()
}

/// A cena como está, aproveitando de `before` o que não mudou.
fn snapshot(scene: &Scene, before: &Snapshot) -> Snapshot {
    let found = by_id(before);
    let elements = scene.elements.iter().map(|one| {
        let same = found.get(one.id.as_str()).copied();
        let same = same.filter(|old| ***old == *one);
        same.map_or_else(|| Arc::new(one.clone()), Arc::clone)
    });
    elements.collect()
}

fn equal(a: &Snapshot, b: &Snapshot) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| Arc::ptr_eq(a, b))
}

impl History {
    pub fn new(scene: &Scene) -> Self {
        Self {
            now: snapshot(scene, &Vec::new()),
            ..Self::default()
        }
    }

    /// A mesma cena lida de novo do texto que ela escreveu: os passos valem.
    pub fn carried(old: &History, scene: &Scene) -> Self {
        Self {
            now: snapshot(scene, &old.now),
            past: old.past.clone(),
            future: old.future.clone(),
        }
    }

    fn record(&mut self, scene: &Scene) {
        let new = snapshot(scene, &self.now);
        if equal(&new, &self.now) {
            return;
        }
        self.past.push_back(std::mem::replace(&mut self.now, new));
        if self.past.len() > MAX_STEPS {
            self.past.pop_front();
        }
        self.future.clear();
    }

    /// O passo de antes, ou o seguinte.
    fn step(&mut self, back: bool) -> Option<&Snapshot> {
        let to = if back {
            self.past.pop_back()?
        } else {
            self.future.pop()?
        };
        let from = std::mem::replace(&mut self.now, to);
        if back {
            self.future.push(from);
        } else {
            self.past.push_back(from);
        }
        Some(&self.now)
    }
}

impl Editor {
    /// Um gesto acabado é um passo.
    pub(super) fn recorded(&mut self, changes: Changes) -> Changes {
        if changes.done {
            self.history.record(&self.scene);
        }
        changes
    }

    pub(super) fn undo(&mut self, back: bool) -> Changes {
        let Some(to) = self.history.step(back) else {
            return Changes::default();
        };
        let elements: Vec<Element> = to.iter().map(|one| Element::clone(one)).collect();
        let chosen: BTreeSet<String> = self.selected().map(|one| one.id.clone()).collect();
        let old = std::mem::replace(&mut self.scene.elements, elements);
        let places: HashMap<&str, usize> = old
            .iter()
            .enumerate()
            .map(|(ix, one)| (one.id.as_str(), ix))
            .collect();
        // O que não estava na cena não tem lugar de onde vir.
        let order: Vec<usize> = (self.scene.elements.iter())
            .map(|one| places.get(one.id.as_str()).copied().unwrap_or(usize::MAX))
            .collect();
        let mut changed = BTreeSet::new();
        // O texto de uma seta interrompe a linha dela, mesmo que só ele mude.
        let mut around = BTreeSet::new();
        for (ix, (element, &was)) in self.scene.elements.iter().zip(&order).enumerate() {
            let before = old.get(was);
            if before == Some(element) {
                continue;
            }
            changed.insert(ix);
            if element.kind == Kind::Text {
                around.extend(element.container_id());
            }
        }
        let gone = old.iter().filter(|one| {
            one.kind == Kind::Text && !self.scene.elements.iter().any(|now| now.id == one.id)
        });
        around.extend(gone.filter_map(Element::container_id));
        let elements = self.scene.elements.iter().enumerate();
        changed.extend(
            elements
                .filter(|(_, one)| around.contains(one.id.as_str()))
                .map(|(ix, _)| ix),
        );
        let elements = self.scene.elements.iter().enumerate();
        self.selected = elements
            .filter(|(_, one)| select::pickable(one) && chosen.contains(&one.id))
            .map(|(ix, _)| ix)
            .collect();
        Changes {
            elements: changed.into_iter().collect(),
            order: Some(order),
            done: true,
            ..Changes::default()
        }
    }
}
