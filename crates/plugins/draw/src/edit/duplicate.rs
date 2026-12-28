//! Duplicar: as cópias vão para o alto da cena, com ids e grupos novos e as
//! ligações entre elas refeitas.

use std::collections::{BTreeSet, HashMap};

use serde_json::{Value, json};

use super::create::ID_LENGTH;
use super::order::reindex;
use super::{Changes, Editor, Point, select, text, transform};
use crate::scene::{Element, Kind};

/// O novo nome de cada id copiado e de cada grupo copiado por inteiro.
struct Names {
    ids: HashMap<String, String>,
    groups: HashMap<String, String>,
}

/// Aponta `raw[key]`, um id ou um objeto com `elementId`, para a cópia; o que
/// aponta para fora delas fica solto.
fn rebind(element: &mut Element, ids: &HashMap<String, String>, key: &str) {
    let Some(value) = element.raw.get_mut(key).filter(|one| !one.is_null()) else {
        return;
    };
    let target = if value.is_object() {
        value.get_mut("elementId")
    } else {
        Some(&mut *value)
    };
    let new = target
        .as_deref()
        .and_then(Value::as_str)
        .and_then(|id| ids.get(id));
    match (new, target) {
        (Some(new), Some(target)) => *target = json!(new),
        _ => *value = Value::Null,
    }
}

fn copy_of(element: &Element, names: &Names, by: Point) -> Element {
    let mut copy = transform::moved(element, by);
    if let Some(id) = names.ids.get(&copy.id) {
        copy.id.clone_from(id);
    }
    for group in &mut copy.group_ids {
        if let Some(new) = names.groups.get(group) {
            group.clone_from(new);
        }
    }
    copy.bound_elements.retain_mut(|bound| {
        let id = bound.get("id").and_then(Value::as_str);
        match id.and_then(|id| names.ids.get(id)) {
            Some(new) => {
                bound["id"] = json!(new);
                true
            }
            None => false,
        }
    });
    for key in ["containerId", "startBinding", "endBinding"] {
        rebind(&mut copy, &names.ids, key);
    }
    // A moldura copiada leva as cópias; a outra continua a ser a delas.
    let frame = copy.raw.get("frameId").and_then(Value::as_str);
    if let Some(new) = frame.and_then(|id| names.ids.get(id)).cloned() {
        copy.raw.insert("frameId".into(), new.into());
    }
    copy
}

impl Editor {
    /// Um nome novo para cada elemento de `copied` e para cada grupo que vai
    /// inteiro. O grupo que só vai em parte, como o em que se entrou, ganha as
    /// cópias.
    fn names(&mut self, originals: &[Element], partial: &BTreeSet<String>) -> Names {
        let mut ids = HashMap::new();
        let mut taken = BTreeSet::new();
        for element in originals {
            let length = if element.kind == Kind::Text {
                text::ID_LENGTH
            } else {
                ID_LENGTH
            };
            // 62 letras: a lista de textos da nota só aceita letras e números.
            let new = loop {
                let new = self.fresh_id(length, 62);
                if taken.insert(new.clone()) {
                    break new;
                }
            };
            ids.insert(element.id.clone(), new);
        }
        let whole: BTreeSet<String> = originals
            .iter()
            .flat_map(|one| one.group_ids.iter().cloned())
            .collect();
        let groups = whole
            .difference(partial)
            .map(|group| (group.clone(), self.fresh_id(ID_LENGTH, 64)))
            .collect();
        Names { ids, groups }
    }

    /// Põe no alto da cena cópias de `originals`, `by` adiante, e devolve os
    /// lugares delas.
    pub(super) fn add_copies(
        &mut self,
        originals: &[Element],
        partial: &BTreeSet<String>,
        by: Point,
    ) -> Vec<usize> {
        let names = self.names(originals, partial);
        let first = self.scene.elements.len();
        for element in originals {
            let mut copy = copy_of(element, &names, by);
            copy.seed = (self.fresh_seed() >> 33) as i64;
            for (key, value) in [
                ("index", Value::Null),
                ("version", json!(1)),
                ("versionNonce", json!(self.clock.nonce >> 1)),
                ("updated", json!(self.clock.updated)),
            ] {
                copy.raw.insert(key.into(), value);
            }
            self.scene.elements.push(copy);
        }
        // Uma moldura que não veio junto nem está na cena não recorta nada.
        let frames: BTreeSet<&str> = self
            .scene
            .elements
            .iter()
            .filter(|one| one.kind == Kind::Frame)
            .map(|one| one.id.as_str())
            .collect();
        let lost: Vec<usize> = (first..self.scene.elements.len())
            .filter(|&ix| {
                let frame = self.scene.elements.get(ix);
                let frame = frame.and_then(|one| one.raw.get("frameId")?.as_str());
                frame.is_some_and(|id| !frames.contains(id))
            })
            .collect();
        for ix in lost {
            if let Some(element) = self.scene.elements.get_mut(ix) {
                element.raw.insert("frameId".into(), Value::Null);
            }
        }
        let added: BTreeSet<usize> = (first..self.scene.elements.len()).collect();
        reindex(&mut self.scene.elements, &added);
        added.into_iter().collect()
    }

    /// Copia os escolhidos, `by` adiante, e escolhe as cópias.
    pub(super) fn duplicate(&mut self, by: Point) -> Changes {
        let copied = select::followers(&self.scene, &self.selected, true);
        if copied.is_empty() {
            return Changes::default();
        }
        // Os grupos de quem fica.
        let elements = self.scene.elements.iter().enumerate();
        let partial: BTreeSet<String> = elements
            .filter(|(ix, one)| !copied.contains(ix) && select::pickable(one))
            .flat_map(|(_, one)| one.group_ids.iter().cloned())
            .collect();
        let originals: Vec<Element> = copied
            .iter()
            .filter_map(|&ix| self.scene.elements.get(ix).cloned())
            .collect();
        let added = self.add_copies(&originals, &partial, by);
        self.selected = copied
            .iter()
            .zip(&added)
            .filter(|(ix, _)| self.selected.contains(ix))
            .map(|(_, &new)| new)
            .collect();
        Changes {
            elements: added,
            done: true,
            ..Changes::default()
        }
    }
}
