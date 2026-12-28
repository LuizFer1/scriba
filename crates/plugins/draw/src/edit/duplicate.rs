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
    fn names(&mut self, copied: &BTreeSet<usize>) -> Names {
        let mut ids = HashMap::new();
        let mut taken = BTreeSet::new();
        for &ix in copied {
            let Some((id, kind)) = self
                .scene
                .elements
                .get(ix)
                .map(|one| (one.id.clone(), one.kind))
            else {
                continue;
            };
            let length = if kind == Kind::Text {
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
            ids.insert(id, new);
        }
        let mut partial = BTreeSet::new();
        let mut whole = BTreeSet::new();
        for (ix, element) in self.scene.elements.iter().enumerate() {
            let set = match copied.contains(&ix) {
                true => &mut whole,
                false if select::pickable(element) => &mut partial,
                false => continue,
            };
            set.extend(element.group_ids.iter().cloned());
        }
        let groups = whole
            .difference(&partial)
            .map(|group| (group.clone(), self.fresh_id(ID_LENGTH, 64)))
            .collect();
        Names { ids, groups }
    }

    /// Copia os escolhidos, `by` adiante, e escolhe as cópias.
    pub(super) fn duplicate(&mut self, by: Point) -> Changes {
        let copied = select::followers(&self.scene, &self.selected, true);
        if copied.is_empty() {
            return Changes::default();
        }
        let names = self.names(&copied);
        let first = self.scene.elements.len();
        let mut selected = BTreeSet::new();
        for &ix in &copied {
            let Some(element) = self.scene.elements.get(ix) else {
                continue;
            };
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
            if self.selected.contains(&ix) {
                selected.insert(self.scene.elements.len());
            }
            self.scene.elements.push(copy);
        }
        let added: BTreeSet<usize> = (first..self.scene.elements.len()).collect();
        reindex(&mut self.scene.elements, &added);
        self.selected = selected;
        Changes {
            elements: added.into_iter().collect(),
            done: true,
            ..Changes::default()
        }
    }
}
