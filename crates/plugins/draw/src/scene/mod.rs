//! A cena de um desenho em memória. Lê `.excalidraw` e `.excalidraw.md` e
//! grava trocando só o que mudou: o que o Scriba não conhece fica no arquivo.

mod container;
mod element;
mod json;
mod packed;

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use serde_json::{Map, Value};

pub(crate) use container::is_id;
use container::{Block, Ids, Section};
pub use element::{Element, Kind};

pub const MAX_BYTES: usize = 50 * 1024 * 1024;
pub const MAX_ELEMENTS: usize = 20_000;
pub const MAX_POINTS: usize = 100_000;
/// As vírgulas de um JSON, que contam os valores dele: cada um ocupa na memória
/// muitas vezes o que ocupa no arquivo.
const MAX_COMMAS: usize = 5_000_000;

/// Os campos que o Excalidraw troca a cada mudança. Quem os grava é o `write`.
const VERSION_FIELDS: [&str; 3] = ["version", "versionNonce", "updated"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    TooLarge,
    NotJson,
    /// O JSON não tem a lista de elementos, ou um deles não é um objeto.
    NotADrawing,
    /// A nota não tem a seção `Drawing` com a cerca.
    NoDrawingBlock,
    BadCompression,
    TooManyElements,
    TooManyPoints,
}

/// Por que o arquivo não foi lido, e a linha dele.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Error {
    pub line: usize,
    pub problem: Problem,
}

fn error(line: usize, problem: Problem) -> Error {
    Error { line, problem }
}

/// A hora e o sorteio de uma gravação, que vão nos elementos mudados.
#[derive(Debug, Clone, Copy)]
pub struct Stamp {
    /// Milissegundos desde 1970.
    pub updated: u64,
    pub nonce: u32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Scene {
    pub elements: Vec<Element>,
    /// As imagens guardadas no próprio JSON.
    pub files: Map<String, Value>,
    pub app_state: Map<String, Value>,
    /// O resto do JSON: `type`, `version`, `source`…
    pub rest: Map<String, Value>,
    /// `## Embedded Files` da nota: de onde vem cada imagem.
    pub embedded: BTreeMap<String, String>,
}

/// O texto do arquivo separado: o JSON e, numa nota, onde ele está.
struct Source<'a> {
    text: &'a str,
    json: Cow<'a, str>,
    block: Option<Block>,
}

/// O JSON tem mais do que se lê.
fn crowded(json: &str) -> bool {
    json.len() > MAX_BYTES || json.bytes().filter(|one| *one == b',').count() > MAX_COMMAS
}

impl<'a> Source<'a> {
    fn open(text: &'a str) -> Result<Self, Error> {
        if text.len() > MAX_BYTES {
            return Err(error(1, Problem::TooLarge));
        }
        if text.trim_start().starts_with('{') {
            if crowded(text) {
                return Err(error(1, Problem::TooLarge));
            }
            let json = text.into();
            return Ok(Self {
                text,
                json,
                block: None,
            });
        }
        let lines = text.lines().count().max(1);
        let block = Block::find(text).ok_or(error(lines, Problem::NoDrawingBlock))?;
        let fence = block.fence_line(text);
        let json = block.json(text).map_err(|problem| error(fence, problem))?;
        if crowded(&json) {
            return Err(error(fence, Problem::TooLarge));
        }
        Ok(Self {
            text,
            json,
            block: Some(block),
        })
    }

    /// A linha do arquivo que corresponde à linha `line` do JSON.
    fn line(&self, line: usize) -> usize {
        match &self.block {
            None => line,
            // Do texto compactado só se sabe onde está a cerca.
            Some(block) if block.compressed => block.fence_line(self.text),
            Some(block) => block.lines_before(self.text) + line,
        }
    }

    fn parse(&self) -> Result<Map<String, Value>, Error> {
        match serde_json::from_str(&self.json) {
            Ok(Value::Object(doc)) => Ok(doc),
            Ok(_) => Err(error(self.line(1), Problem::NotADrawing)),
            Err(cause) => Err(error(self.line(cause.line()), Problem::NotJson)),
        }
    }

    fn element(&self, ix: usize, value: Value) -> Result<Element, Error> {
        let at = |problem| {
            let line = json::item_line(&self.json, "elements", ix).unwrap_or(1);
            error(self.line(line), problem)
        };
        let Value::Object(raw) = value else {
            return Err(at(Problem::NotADrawing));
        };
        let element = Element::new(raw);
        if element.has_too_many_points() {
            return Err(at(Problem::TooManyPoints));
        }
        Ok(element)
    }

    fn scene(&self) -> Result<Scene, Error> {
        let mut doc = self.parse()?;
        let Some(Value::Array(items)) = doc.shift_remove("elements") else {
            return Err(error(self.line(1), Problem::NotADrawing));
        };
        if items.len() > MAX_ELEMENTS {
            return Err(error(self.line(1), Problem::TooManyElements));
        }
        let elements = items
            .into_iter()
            .enumerate()
            .map(|(ix, item)| self.element(ix, item))
            .collect::<Result<_, _>>()?;
        let mut object = |key| match doc.shift_remove(key) {
            Some(Value::Object(map)) => map,
            _ => Map::new(),
        };
        let mut scene = Scene {
            elements,
            files: object("files"),
            app_state: object("appState"),
            rest: doc,
            embedded: BTreeMap::new(),
        };
        if self.block.is_some() {
            scene.apply_note(self.text);
        }
        Ok(scene)
    }
}

/// A marca de ordem de bytes, se houver, e o resto do arquivo.
fn split_bom(file: &str) -> (&str, &str) {
    let text = file.trim_start_matches('\u{feff}');
    file.split_at(file.len() - text.len())
}

/// O que da cena vai para o arquivo: sem o que foi apagado aqui nem as imagens
/// que só ele mostrava. O que o arquivo já trazia apagado fica.
struct Kept<'a> {
    elements: Vec<&'a Element>,
    files: Cow<'a, Map<String, Value>>,
    embedded: Cow<'a, BTreeMap<String, String>>,
}

impl<'a> Kept<'a> {
    fn of(scene: &'a Scene, base: &Scene) -> Self {
        let deleted = base.elements.iter().filter(|one| one.is_deleted);
        let deleted: HashSet<&str> = deleted.map(|one| one.id.as_str()).collect();
        let (elements, gone): (Vec<_>, Vec<_>) = scene
            .elements
            .iter()
            .partition(|one| !one.is_deleted || deleted.contains(one.id.as_str()));
        let used: HashSet<&str> = elements.iter().filter_map(|one| one.file_id()).collect();
        let unused = gone.iter().filter_map(|one| one.file_id());
        let unused: HashSet<&str> = unused.filter(|id| !used.contains(id)).collect();
        let mut kept = Self {
            elements,
            files: Cow::Borrowed(&scene.files),
            embedded: Cow::Borrowed(&scene.embedded),
        };
        if unused.iter().any(|id| scene.files.contains_key(*id)) {
            kept.files
                .to_mut()
                .retain(|id, _| !unused.contains(id.as_str()));
        }
        if unused.iter().any(|id| scene.embedded.contains_key(*id)) {
            kept.embedded
                .to_mut()
                .retain(|id, _| !unused.contains(id.as_str()));
        }
        kept
    }

    /// Por que o arquivo não abriria mais, se fosse gravado assim.
    fn problem(&self) -> Option<Problem> {
        if self.elements.len() > MAX_ELEMENTS {
            return Some(Problem::TooManyElements);
        }
        let crowded = self.elements.iter().any(|one| one.has_too_many_points());
        crowded.then_some(Problem::TooManyPoints)
    }
}

impl Scene {
    pub fn read(file: &str) -> Result<Self, Error> {
        Source::open(split_bom(file).1)?.scene()
    }

    /// O que as listas da nota dizem vale mais que o JSON, como no plugin.
    fn apply_note(&mut self, text: &str) {
        let ids = self.ids();
        let pairs = |section| -> HashMap<_, _> {
            container::entries(text, section, &ids)
                .into_iter()
                .collect()
        };
        let (texts, links) = (pairs(Section::Texts), pairs(Section::Links));
        let embedded = container::entries(text, Section::Files, &ids);
        for element in &mut self.elements {
            if let Some(link) = links.get(&element.id) {
                element.link = Some(link.clone());
            }
            // A lista não guarda as linhas vazias das pontas: elas não contam.
            if let (Some(listed), Some(now)) = (texts.get(&element.id), element.source_text())
                && listed.trim() != now.trim()
            {
                element.set_source_text(listed);
            }
        }
        self.embedded = embedded.into_iter().collect();
    }

    /// `original`, o texto de onde a cena veio, com o que mudou desde então.
    /// Sem mudança, os mesmos bytes. O que não abriria de novo não é escrito.
    pub fn write(&self, original: &str, stamp: Stamp) -> Result<String, Error> {
        let (bom, text) = split_bom(original);
        let source = Source::open(text)?;
        let base = source.scene()?;
        let kept = Kept::of(self, &base);
        if kept.elements.iter().copied().eq(&base.elements)
            && *kept.files == base.files
            && *kept.embedded == base.embedded
            && self.app_state == base.app_state
            && self.rest == base.rest
        {
            return Ok(original.to_owned());
        }
        if let Some(problem) = kept.problem() {
            return Err(error(1, problem));
        }
        let document = self.document(&kept, &base, source.parse()?, stamp);
        let new_json = json::patch(&source.json, &document);
        if crowded(&new_json) {
            return Err(error(1, Problem::TooLarge));
        }
        let Some(block) = &source.block else {
            return Ok(format!("{bom}{new_json}"));
        };
        let mut out = text.to_owned();
        // As listas se dividem como na leitura, pelos ids que o arquivo tem.
        let ids = base.ids();
        if new_json != source.json {
            out.replace_range(block.body.clone(), &block.encode(text, &new_json));
        }
        for (section, old, new) in [
            (Section::Texts, base.texts(), self.texts()),
            (Section::Links, base.links(), self.links()),
            (
                Section::Files,
                listed(&base.embedded),
                listed(&kept.embedded),
            ),
        ] {
            out = container::update(out, section, &changes(&old, &new), &ids);
        }
        if out.len() > MAX_BYTES {
            return Err(error(1, Problem::TooLarge));
        }
        Ok(format!("{bom}{out}"))
    }

    /// O JSON como deve ficar: `doc`, o original, com o que difere de `base`.
    fn document(
        &self,
        kept: &Kept,
        base: &Scene,
        mut doc: Map<String, Value>,
        stamp: Stamp,
    ) -> Value {
        for (key, new, old) in [
            ("appState", &self.app_state, &base.app_state),
            ("files", &*kept.files, &base.files),
        ] {
            if new != old {
                doc.insert(key.into(), new.clone().into());
            }
        }
        for (key, value) in &self.rest {
            if base.rest.get(key) != Some(value) {
                doc.insert(key.clone(), value.clone());
            }
        }
        if !kept.elements.iter().copied().eq(&base.elements) {
            let old = match doc.get_mut("elements").map(Value::take) {
                Some(Value::Array(old)) => old,
                _ => Vec::new(),
            };
            let new = element_values(&kept.elements, base, &old, stamp);
            doc.insert("elements".into(), new.into());
        }
        doc.into()
    }

    fn ids(&self) -> Ids<'_> {
        let elements = self.elements.iter();
        elements
            .map(|one| (one.id.as_str(), one.source_text().unwrap_or_default()))
            .collect()
    }

    fn live(&self) -> impl Iterator<Item = &Element> {
        self.elements.iter().filter(|element| !element.is_deleted)
    }

    fn texts(&self) -> Vec<(&str, &str)> {
        self.live()
            .filter_map(|element| Some((element.id.as_str(), element.source_text()?)))
            .collect()
    }

    /// Todo link vai para a lista, como no plugin: ela vale mais que o JSON, e
    /// um item velho desfaria a mudança na leitura.
    fn links(&self) -> Vec<(&str, &str)> {
        self.live()
            .filter_map(|element| Some((element.id.as_str(), element.link.as_deref()?)))
            .filter(|(_, link)| !link.is_empty())
            .collect()
    }
}

fn listed(embedded: &BTreeMap<String, String>) -> Vec<(&str, &str)> {
    let items = embedded.iter();
    items.map(|(id, to)| (id.as_str(), to.as_str())).collect()
}

/// Cada elemento como vai para o arquivo: o que não mudou é o original; o
/// mudado sobe `version` e troca `versionNonce` e `updated`.
fn element_values(elements: &[&Element], base: &Scene, old: &[Value], stamp: Stamp) -> Vec<Value> {
    let mut places: HashMap<&str, VecDeque<usize>> = HashMap::new();
    for (ix, element) in base.elements.iter().enumerate() {
        places.entry(&element.id).or_default().push_back(ix);
    }
    // O que vai ao arquivo, para comparar: `10.0` na cena é o `10` lido.
    let content = |element: &Element| {
        let mut map = element.merged();
        map.retain(|key, _| !VERSION_FIELDS.contains(&key.as_str()));
        json::tidy(&map.into())
    };
    elements
        .iter()
        .zip(0u32..)
        .map(|(&element, ix)| {
            let at = places
                .get_mut(element.id.as_str())
                .and_then(VecDeque::pop_front);
            let found = at.and_then(|at| Some((base.elements.get(at)?, old.get(at)?)));
            let Some((before, value)) = found else {
                return element.merged().into();
            };
            if element == before || content(element) == content(before) {
                return value.clone();
            }
            let version = value.get("version").and_then(Value::as_u64).unwrap_or(1);
            // Espalha os bits para cada elemento ter o seu, em 31 bits.
            let nonce = stamp.nonce.wrapping_add(ix).wrapping_mul(2_654_435_761) >> 1;
            let mut new = element.merged();
            new.insert("version".into(), version.saturating_add(1).into());
            new.insert("versionNonce".into(), nonce.into());
            new.insert("updated".into(), stamp.updated.into());
            new.into()
        })
        .collect()
}

/// O que mudar numa lista da nota: os itens novos ou diferentes, na ordem de
/// `new`, e `None` para os que saíram.
fn changes(old: &[(&str, &str)], new: &[(&str, &str)]) -> Vec<(String, Option<String>)> {
    let before: HashMap<_, _> = old.iter().copied().collect();
    let after: HashMap<_, _> = new.iter().copied().collect();
    let written = new
        .iter()
        .filter(|(id, value)| before.get(id) != Some(value))
        .map(|(id, value)| (id.to_string(), Some(value.to_string())));
    let gone = old
        .iter()
        .filter(|(id, _)| !after.contains_key(id))
        .map(|(id, _)| (id.to_string(), None));
    written.chain(gone).collect()
}

#[cfg(test)]
mod tests;
