//! Agrupar, desagrupar, prender no lugar e alinhar.

use std::collections::{BTreeMap, BTreeSet};

use super::create::ID_LENGTH;
use super::hit::Quad;
use super::{Changes, Editor, Point, select, transform};

/// Para onde alinhar: o eixo (0 é X) e o lado, -1 o começo e 1 o fim.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct Align {
    pub axis: usize,
    pub side: f64,
}

impl Editor {
    pub(super) fn has_locked(&self) -> bool {
        self.selected().any(|one| one.locked)
    }

    /// Os escolhidos e os textos deles.
    fn members(&self) -> BTreeSet<usize> {
        select::followers(&self.scene, &self.selected, false)
    }

    /// Os escolhidos em blocos que andam juntos: cada grupo, ou cada elemento.
    /// Quem já vai com outro escolhido fica de fora.
    fn units(&self) -> Vec<BTreeSet<usize>> {
        let mut units: BTreeMap<String, BTreeSet<usize>> = BTreeMap::new();
        let follows = select::follows(&self.scene, &self.selected, true);
        for &ix in &self.selected {
            let Some(element) = self.scene.elements.get(ix) else {
                continue;
            };
            if follows(element) {
                continue;
            }
            let group = select::group_of(element, self.entered.as_deref());
            let name = group.map_or_else(|| format!("#{ix}"), str::to_owned);
            units.entry(name).or_default().insert(ix);
        }
        units.into_values().collect()
    }

    /// Um grupo novo com os escolhidos, dentro do grupo em que se entrou; os
    /// membros ficam juntos na altura do mais alto.
    pub(super) fn group(&mut self) -> Changes {
        if self.units().len() < 2 {
            return Changes::default();
        }
        let id = self.fresh_id(ID_LENGTH, 64);
        let members = self.members();
        for &ix in &members {
            if let Some(element) = self.scene.elements.get_mut(ix) {
                let entered = self.entered.as_ref();
                let inside = entered
                    .and_then(|entered| element.group_ids.iter().position(|one| one == entered));
                let at = inside.unwrap_or(element.group_ids.len());
                element.group_ids.insert(at, id.clone());
            }
        }
        let top = members.last().copied().unwrap_or_default();
        let mut order: Vec<usize> = (0..self.scene.elements.len()).collect();
        // Os que não entram e estão abaixo do mais alto, o grupo, o resto.
        order.sort_by_key(|ix| match members.contains(ix) {
            true => 1,
            false if *ix < top => 0,
            false => 2,
        });
        let moved = self.reorder(order, &members);
        let elements = match moved.order {
            Some(_) => moved.elements,
            None => members.into_iter().collect(),
        };
        Changes {
            elements,
            done: true,
            ..moved
        }
    }

    pub(super) fn ungroup(&mut self) -> Changes {
        let entered = self.entered.clone();
        let groups: BTreeSet<String> = self
            .selected()
            .filter_map(|one| select::group_of(one, entered.as_deref()))
            .map(str::to_owned)
            .collect();
        let mut changed = Vec::new();
        for (ix, element) in self.scene.elements.iter_mut().enumerate() {
            let before = element.group_ids.len();
            element.group_ids.retain(|one| !groups.contains(one));
            if element.group_ids.len() != before {
                changed.push(ix);
            }
        }
        Changes {
            done: !changed.is_empty(),
            elements: changed,
            ..Changes::default()
        }
    }

    /// Prende os escolhidos ou, se já estão todos presos, solta. Sem nada
    /// escolhido, solta e escolhe tudo o que está preso: um clique não pega o
    /// preso.
    pub(super) fn lock(&mut self) -> Changes {
        if self.selected.is_empty() {
            let elements = self.scene.elements.iter().enumerate();
            let held = elements.filter(|(_, one)| one.locked && !one.is_deleted);
            let held: BTreeSet<usize> = held.map(|(ix, _)| ix).collect();
            // O texto de uma forma presa vai com ela.
            let follows = select::follows(&self.scene, &held, false);
            let elements = &self.scene.elements;
            let own = held.iter().copied();
            self.selected = own
                .filter(|&ix| elements.get(ix).is_some_and(|one| !follows(one)))
                .collect();
        }
        let locked = !self.selected().all(|one| one.locked);
        let members = self.members();
        for &ix in &members {
            if let Some(element) = self.scene.elements.get_mut(ix) {
                element.locked = locked;
            }
        }
        Changes {
            done: !members.is_empty(),
            elements: members.into_iter().collect(),
            ..Changes::default()
        }
    }

    /// Encosta cada bloco escolhido no lado da caixa de todos.
    pub(super) fn align(&mut self, to: Align) -> Changes {
        if self.has_locked() {
            return Changes::default();
        }
        let edge = |unit: &BTreeSet<usize>| {
            let elements = unit.iter().filter_map(|&ix| self.scene.elements.get(ix));
            let corners = elements.flat_map(|one| Quad::of(one).corners());
            let along = corners.map(|corner| corner[to.axis.min(1)] * to.side);
            along.fold(f64::MIN, f64::max)
        };
        let units = self.units();
        let edges: Vec<f64> = units.iter().map(edge).collect();
        let last = edges.iter().copied().fold(f64::MIN, f64::max);
        let mut changed = BTreeSet::new();
        for (unit, edge) in units.iter().zip(edges) {
            let mut by: Point = [0., 0.];
            by[to.axis.min(1)] = (last - edge) * to.side;
            if by == [0., 0.] {
                continue;
            }
            // Também os textos do que a moldura leva.
            let along = select::followers(&self.scene, unit, true);
            for ix in select::followers(&self.scene, &along, false) {
                if !changed.insert(ix) {
                    continue;
                }
                if let Some(element) = self.scene.elements.get_mut(ix) {
                    *element = transform::moved(element, by);
                }
            }
        }
        Changes {
            done: !changed.is_empty(),
            elements: changed.into_iter().collect(),
            ..Changes::default()
        }
    }
}
