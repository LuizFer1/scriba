//! A borracha: passar por cima marca, soltar apaga. Alt desmarca.

use std::collections::BTreeSet;

use super::hit::{Quad, hit, reach};
use super::{Changes, Editor, Modifiers, Point, State, select};
use crate::paint::margin;

/// De quanto em quanto o caminho da borracha é provado, na tela.
const STEP: f64 = 8.;
/// Um salto do ponteiro não vira mais provas que isto.
const MOST_STEPS: f64 = 64.;

#[derive(Clone)]
pub(super) struct Erasing {
    last: Point,
    zoom: f64,
    marked: BTreeSet<usize>,
}

impl Editor {
    /// O que a borracha vai apagar ao soltar.
    pub fn doomed(&self) -> impl Iterator<Item = &str> {
        let marked = match &self.state {
            State::Erase(erasing) => Some(&erasing.marked),
            _ => None,
        };
        let marked = marked.into_iter().flatten();
        marked.filter_map(|&ix| Some(self.scene.elements.get(ix)?.id.as_str()))
    }

    pub(super) fn start_erasing(&mut self, at: Point, zoom: f64, modifiers: Modifiers) -> Changes {
        self.state = State::Erase(Erasing {
            last: at,
            zoom,
            marked: BTreeSet::new(),
        });
        self.erase_to(at, modifiers)
    }

    /// O que algum ponto de `path` toca, com o grupo e os textos; o texto de uma
    /// forma leva a forma.
    fn touched(&self, path: &[Point], zoom: f64) -> BTreeSet<usize> {
        let elements = self.scene.elements.iter().enumerate();
        let under = elements.filter(|(_, one)| {
            select::pickable(one) && {
                // A caixa antes do contorno, que é caro. Uma curva passa dela.
                let around = Quad::of(one).grown(reach(one, zoom) + margin(one));
                let mut path = path.iter().filter(|&&at| {
                    let [x, y] = around.local(at);
                    x.abs() <= around.half[0] && y.abs() <= around.half[1]
                });
                path.any(|&at| hit(one, at, zoom))
            }
        });
        let owners: BTreeSet<usize> = under
            .filter_map(|(ix, one)| select::owner(&self.scene, ix, one))
            .collect();
        let units = owners
            .into_iter()
            .flat_map(|ix| select::unit(&self.scene, ix, None));
        select::followers(&self.scene, &units.collect(), false)
    }

    pub(super) fn erase_to(&mut self, at: Point, modifiers: Modifiers) -> Changes {
        let State::Erase(Erasing { last, zoom, .. }) = self.state else {
            return Changes::default();
        };
        let length = (at[0] - last[0]).hypot(at[1] - last[1]);
        let steps = (length * zoom / STEP).ceil().clamp(1., MOST_STEPS);
        let path: Vec<Point> = (1..=steps as u32)
            .map(|step| {
                let part = f64::from(step) / steps;
                [0, 1].map(|axis| last[axis] + (at[axis] - last[axis]) * part)
            })
            .collect();
        let touched = self.touched(&path, zoom);
        let State::Erase(erasing) = &mut self.state else {
            return Changes::default();
        };
        erasing.last = at;
        let elements = touched
            .into_iter()
            .filter(|ix| {
                if modifiers.alt {
                    erasing.marked.remove(ix)
                } else {
                    erasing.marked.insert(*ix)
                }
            })
            .collect();
        Changes {
            elements,
            ..Changes::default()
        }
    }

    /// Solta a borracha: `apply` apaga o marcado; sem ele, tudo volta.
    pub(super) fn stop_erasing(&mut self, apply: bool) -> Changes {
        let State::Erase(erasing) = std::mem::replace(&mut self.state, State::Idle) else {
            return Changes::default();
        };
        if apply {
            for &ix in &erasing.marked {
                if let Some(element) = self.scene.elements.get_mut(ix) {
                    element.is_deleted = true;
                }
            }
        }
        Changes {
            done: apply && !erasing.marked.is_empty(),
            elements: erasing.marked.into_iter().collect(),
            ..Changes::default()
        }
    }
}
