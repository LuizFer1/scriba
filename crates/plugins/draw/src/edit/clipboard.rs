//! Copiar e colar no formato `excalidraw/clipboard`, que o site também lê, o
//! texto solto e as imagens. O que entra cai em `at`.

use std::collections::BTreeSet;
use std::collections::HashSet;

use serde_json::{Map, Value, json};

use super::hit::Quad;
use super::text::Typing;
use super::{Changes, Editor, Point, Tool, select};
use crate::scene::{Element, Kind, Scene};

const CLIPBOARD: &str = "excalidraw/clipboard";
/// O tamanho dos ids de imagem do Excalidraw (um SHA-1 em hexadecimal).
const FILE_ID_LENGTH: usize = 40;

/// De onde vem uma imagem do desenho.
#[derive(Clone)]
pub(crate) enum Source {
    Vault(String),
    /// A entrada de `files`, com os bytes em `dataURL`.
    Inline(Value),
}

/// O que um texto da área de transferência diz, se é de um desenho.
fn drawing(text: &str) -> Option<Scene> {
    let scene = Scene::read(text).ok()?;
    let kind = scene.rest.get("type").and_then(Value::as_str);
    (kind == Some(CLIPBOARD)).then_some(scene)
}

/// Solta da moldura quem foi copiado sem ela: colado fora, seria recortado.
fn unframe(elements: &mut [Element]) {
    let frames: BTreeSet<String> = elements
        .iter()
        .filter(|one| one.kind == Kind::Frame)
        .map(|one| one.id.clone())
        .collect();
    for element in elements {
        let frame = element.raw.get("frameId").and_then(Value::as_str);
        if frame.is_some_and(|id| !frames.contains(id)) {
            element.raw.insert("frameId".into(), Value::Null);
        }
    }
}

fn has_file(scene: &Scene, id: &str) -> bool {
    scene.files.contains_key(id) || scene.embedded.contains_key(id)
}

fn put_file(scene: &mut Scene, file: &str, source: Source) {
    match source {
        Source::Vault(path) => {
            let target = format!("[[{path}]]");
            scene.embedded.insert(file.to_owned(), target);
        }
        Source::Inline(entry) => {
            scene.files.insert(file.to_owned(), entry);
        }
    }
}

impl Editor {
    /// Os ids do que uma cópia leva: os escolhidos e quem vai com eles.
    pub fn selected_ids(&self) -> HashSet<String> {
        let along = select::followers(&self.scene, &self.selected, true);
        let elements = along.iter().filter_map(|&ix| self.scene.elements.get(ix));
        elements.map(|element| element.id.clone()).collect()
    }

    /// Os escolhidos, com os textos escritos neles. `file` dá a entrada de
    /// `files` de uma imagem.
    pub fn copy(&self, file: impl Fn(&str) -> Option<Value>) -> Option<String> {
        if self.selected.is_empty() {
            return None;
        }
        let mut elements = Vec::new();
        let mut files = Map::new();
        for ix in select::followers(&self.scene, &self.selected, true) {
            let Some(element) = self.scene.elements.get(ix) else {
                continue;
            };
            let id = element.raw.get("fileId").and_then(Value::as_str);
            if let Some((id, entry)) = id.and_then(|id| Some((id, file(id)?))) {
                files.insert(id.to_owned(), entry);
            }
            elements.push(Value::Object(element.merged()));
        }
        Some(json!({ "type": CLIPBOARD, "elements": elements, "files": files }).to_string())
    }

    /// Os elementos de um desenho copiado, com o meio deles em `at`, ou um
    /// elemento de texto. Devolve também as imagens que vieram junto e a cena
    /// ainda não tem, por `fileId`.
    pub fn paste(&mut self, text: &str, at: Point) -> (Changes, Vec<(String, Value)>) {
        if self.busy() || text.trim().is_empty() {
            return Default::default();
        }
        let (changes, files) = match drawing(text) {
            Some(copied) => self.paste_elements(copied, at),
            None => {
                let typing = Typing::at(self, at);
                (self.paste_text(typing, text), Vec::new())
            }
        };
        (self.recorded(changes), files)
    }

    fn paste_elements(&mut self, copied: Scene, at: Point) -> (Changes, Vec<(String, Value)>) {
        let mut originals: Vec<Element> = copied
            .elements
            .into_iter()
            .filter(|one| !one.is_deleted)
            .collect();
        unframe(&mut originals);
        let Some(around) = Quad::around(originals.iter()) else {
            return Default::default();
        };
        let used = |id: &str| {
            let mut all = originals.iter();
            all.any(|one| one.raw.get("fileId").and_then(Value::as_str) == Some(id))
        };
        let files = copied
            .files
            .into_iter()
            .filter(|(id, _)| !has_file(&self.scene, id) && used(id));
        let files = files.collect();
        let by = [at[0] - around.center[0], at[1] - around.center[1]];
        let added = self.add_copies(&originals, &BTreeSet::new(), by);
        (self.chosen(added), files)
    }

    /// Guarda no desenho de onde vem a imagem `file`: um arquivo do vault, numa
    /// nota, ou os bytes dele.
    pub fn link_file(&mut self, file: &str, source: Source) {
        self.history.linked.insert(file.to_owned(), source.clone());
        put_file(&mut self.scene, file, source);
    }

    /// O desfazer e o refazer levam junto as imagens que entraram desde a
    /// abertura: sem elemento que a use, a entrada sai do desenho.
    pub(super) fn follow_files(&mut self) {
        let used: BTreeSet<String> = (self.scene.elements.iter())
            .filter_map(|one| Some(one.raw.get("fileId")?.as_str()?.to_owned()))
            .collect();
        for (id, source) in &self.history.linked {
            if !used.contains(id) {
                self.scene.files.remove(id);
                self.scene.embedded.remove(id);
            } else if !has_file(&self.scene, id) {
                put_file(&mut self.scene, id, source.clone());
            }
        }
    }

    /// Escolhe o que acabou de entrar, na Seleção.
    fn chosen(&mut self, added: Vec<usize>) -> Changes {
        let elements = &self.scene.elements;
        self.selected = added
            .iter()
            .copied()
            .filter(|&ix| {
                let element = elements.get(ix);
                element.is_some_and(|one| one.container_id().is_none())
            })
            .collect();
        self.tool = Tool::Select;
        self.entered = None;
        Changes {
            done: !added.is_empty(),
            elements: added,
            ..Changes::default()
        }
    }

    /// Uma imagem nova com o meio em `at`, no tamanho dela ou, se maior, com o
    /// lado até `most`. Devolve o `fileId` a que os bytes se ligam.
    pub fn insert_image(&mut self, at: Point, natural: [f64; 2], most: f64) -> (String, Changes) {
        // 16 letras: o id é um hexadecimal.
        let file = self.fresh_id(FILE_ID_LENGTH, 16).to_ascii_lowercase();
        if self.busy() {
            return (file, Changes::default());
        }
        let shrink = (most / natural[0].max(natural[1])).min(1.);
        let [width, height] = natural.map(|side| (side * shrink).max(1.));
        let corner = [at[0] - width / 2., at[1] - height / 2.];
        let ix = self.add_image(&file, corner, [width, height]);
        let changes = self.chosen(vec![ix]);
        (file, self.recorded(changes))
    }
}
