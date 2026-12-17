//! Índice de links e tags em memória (D3, D43).
//!
//! Não faz E/S: quem lê o vault entrega caminho e conteúdo. Cada nota guarda os
//! links como foram escritos, então criar, apagar ou renomear uma nota não exige
//! reler as outras. O destino de cada link fica resolvido, e um índice reverso
//! diz o que resolver de novo a cada mudança de nomes.

mod blocks;
mod complete;
mod extract;
mod rename;
mod resolve;
mod reverse;
mod write;

#[cfg(test)]
mod tests;

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ops::Range;

use crate::cache::parallel_map;
use crate::frontmatter;
use crate::vault::VaultPath;

pub use blocks::{
    BlockInfo, add_block_id, add_block_id_with, block_id, block_range, blocks, fresh_block_id,
    heading, section, taken_ids, without_frontmatter,
};
pub use complete::{
    CompletionContext, CompletionKind, NoteSuggestion, completion_context, suggest_blocks,
    suggest_headings, suggest_notes,
};
pub use extract::extract;
pub use rename::{EditError, MergeEdits, NoteEdits, TextEdit, apply_edits};
pub use write::{LinkFormat, LinkStyle, write_link, write_new_link};

/// Até onde um embed pode conter outro.
pub const EMBED_DEPTH: u8 = 3;

pub(crate) use resolve::Names;
use reverse::{Reverse, Sources};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkKind {
    /// `[[…]]` ou `![[…]]`.
    Wiki,
    /// `[…](…)` ou `![…](…)` para um arquivo do vault.
    Markdown,
}

/// Um link como está escrito. Os intervalos são em bytes do conteúdo da nota.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub kind: LinkKind,
    pub embed: bool,
    /// O link inteiro.
    pub range: Range<usize>,
    /// Só a parte do arquivo: é o que muda ao renomear.
    pub target_range: Range<usize>,
    /// Arquivo apontado, já decodificado; vazio é a própria nota.
    pub target: String,
    /// Texto em `target_range`.
    pub written: String,
    /// Título ou `^bloco`, sem o `#`.
    pub fragment: Option<String>,
    /// Apelido de um wikilink (`[[nota|apelido]]`).
    pub alias: Option<String>,
    /// Destino Markdown escrito entre `<>`.
    pub angle_brackets: bool,
    /// Linha, a partir de 1, e o texto dela.
    pub line: usize,
    pub context: String,
}

/// Uso de `#tag` no corpo; `range` inclui o `#`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TagUse {
    pub name: String,
    pub range: Range<usize>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NoteData {
    pub links: Vec<Link>,
    pub tags: Vec<TagUse>,
    pub frontmatter_tags: Vec<String>,
    pub aliases: Vec<String>,
    /// Valores das outras chaves do frontmatter; ver
    /// [`LinkIndex::property_links`].
    pub properties: Vec<String>,
    /// Chaves do frontmatter com valor, na ordem do arquivo.
    pub fields: Vec<(String, frontmatter::Value)>,
}

impl NoteData {
    /// Tags do frontmatter e do corpo, sem `#` e sem repetição.
    pub fn all_tags(&self) -> Vec<String> {
        let mut seen = BTreeSet::new();
        let body = self.tags.iter().map(|t| &t.name);
        self.frontmatter_tags
            .iter()
            .chain(body)
            .filter(|name| seen.insert(name.to_lowercase()))
            .cloned()
            .collect()
    }
}

#[derive(Clone, Debug)]
pub struct Outgoing<'a> {
    pub link: &'a Link,
    /// `None` quando o destino não existe.
    pub resolved: Option<VaultPath>,
}

/// Um link visto a partir da nota que o contém.
#[derive(Clone, Copy, Debug)]
pub struct LinkRef<'a> {
    pub source: &'a VaultPath,
    pub link: &'a Link,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TagCount {
    pub name: String,
    /// Notas com a tag ou uma subtag dela.
    pub count: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    Note,
    File,
    Unresolved,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    /// Caminho do arquivo ou, se não resolvido, o destino escrito.
    pub id: String,
    pub kind: NodeKind,
}

/// Notas, anexos citados e destinos inexistentes. As arestas são índices em
/// `nodes` (origem, destino), sem repetição nem laços.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Graph {
    pub nodes: Vec<Node>,
    pub edges: Vec<(usize, usize)>,
}

/// Esquemas de URL que o Scriba abre fora do app.
pub const OPEN_SCHEMES: [&str; 3] = ["http:", "https:", "mailto:"];

/// Se `url` começa por um esquema de `OPEN_SCHEMES` (sem diferenciar
/// maiúsculas) e tem algo depois dele (`https://` sozinho não vale).
pub fn is_openable_url(url: &str) -> bool {
    OPEN_SCHEMES.iter().any(|scheme| {
        url.get(..scheme.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(scheme))
            && !url[scheme.len()..].trim_start_matches('/').is_empty()
    })
}

/// Se começa com um esquema de URL (`https:`, `mailto:`...). Uma letra só é
/// unidade do Windows.
pub fn has_scheme(text: &str) -> bool {
    text.split_once(':').is_some_and(|(scheme, _)| {
        scheme.len() > 1
            && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c))
    })
}

/// Desfaz o `%XX` (dois dígitos hexadecimais); o que não decodifica fica como está.
pub fn percent_decode(text: &str) -> String {
    decode(text, false)
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .unwrap_or_else(|| text.to_owned())
}

/// Como [`percent_decode`], mas `None` para `%` inválido ou UTF-8 inválido.
/// O `+` continua `+`.
pub fn percent_decode_strict(text: &str) -> Option<String> {
    String::from_utf8(decode(text, true)?).ok()
}

/// O laço único: em modo estrito um `%` sem dois dígitos recusa o texto.
fn decode(text: &str, strict: bool) -> Option<Vec<u8>> {
    let bytes = text.as_bytes();
    let hex = |i: usize| bytes.get(i).and_then(|&b| char::from(b).to_digit(16));
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match (bytes[i], hex(i + 1), hex(i + 2)) {
            (b'%', Some(high), Some(low)) => {
                // Dois dígitos hexadecimais sempre cabem num byte.
                decoded.push((high * 16 + low) as u8);
                i += 3;
            }
            (b'%', ..) if strict => return None,
            (byte, ..) => {
                decoded.push(byte);
                i += 1;
            }
        }
    }
    Some(decoded)
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Entry {
    data: NoteData,
    /// Para onde cada link de `data` leva, na mesma ordem.
    targets: Vec<Option<VaultPath>>,
}

impl Entry {
    fn links(&self) -> impl Iterator<Item = (&Link, Option<&VaultPath>)> {
        let targets = self.targets.iter().map(Option::as_ref);
        self.data.links.iter().zip(targets)
    }
}

/// O que mudou e ainda não foi resolvido.
#[derive(Default)]
struct Pending {
    notes: Sources,
    files: HashSet<String>,
    aliases: HashSet<String>,
}

/// Índice de um vault. Alimente com [`LinkIndex::update_note`] para as notas e
/// [`LinkIndex::add_file`] para os anexos.
#[derive(Clone, Debug, Default)]
pub struct LinkIndex {
    notes: BTreeMap<VaultPath, Entry>,
    names: Names,
    reverse: Reverse,
}

impl LinkIndex {
    /// Indexa uma nota nova ou alterada.
    pub fn update_note(&mut self, path: &VaultPath, content: &str) {
        let mut pending = Pending::default();
        self.put(path, extract(content), &mut pending);
        self.settle(pending);
    }

    /// Muitas mudanças de uma vez, resolvendo cada link uma vez só: arquivos
    /// que sumiram, notas já extraídas e arquivos de que só o nome interessa
    /// (anexos, ou uma nota que não é UTF-8).
    pub fn update_all<'a>(
        &mut self,
        removed: impl IntoIterator<Item = &'a VaultPath>,
        notes: impl IntoIterator<Item = (VaultPath, NoteData)>,
        others: impl IntoIterator<Item = &'a VaultPath>,
    ) {
        let mut pending = Pending::default();
        for path in removed {
            self.take(path, &mut pending);
            self.drop_file(path, &mut pending);
        }
        for path in others {
            self.take(path, &mut pending);
            self.put_file(path, &mut pending);
        }
        for (path, data) in notes {
            self.put(&path, data, &mut pending);
        }
        self.settle(pending);
    }

    /// Registra um anexo, para que embeds e links o encontrem.
    pub fn add_file(&mut self, path: &VaultPath) {
        let mut pending = Pending::default();
        self.put_file(path, &mut pending);
        self.settle(pending);
    }

    pub fn remove(&mut self, path: &VaultPath) {
        let mut pending = Pending::default();
        self.take(path, &mut pending);
        self.drop_file(path, &mut pending);
        self.settle(pending);
    }

    /// Move uma entrada já indexada. Se as edições de
    /// [`LinkIndex::rename_edits`] mudarem notas, atualize-as depois.
    pub fn rename(&mut self, old: &VaultPath, new: &VaultPath) {
        self.rename_all([(old, new)]);
    }

    /// Várias movimentações de uma vez, como as de uma pasta.
    pub fn rename_all<'a>(
        &mut self,
        moves: impl IntoIterator<Item = (&'a VaultPath, &'a VaultPath)>,
    ) {
        let mut pending = Pending::default();
        for (old, new) in moves {
            let data = self.take(old, &mut pending);
            self.drop_file(old, &mut pending);
            self.put_file(new, &mut pending);
            if let Some(data) = data {
                self.put(new, data, &mut pending);
            }
        }
        self.settle(pending);
    }

    fn put_file(&mut self, path: &VaultPath, pending: &mut Pending) {
        if self.names.add_file(path) {
            pending.files.insert(path.name().to_lowercase());
        }
    }

    fn drop_file(&mut self, path: &VaultPath, pending: &mut Pending) {
        if self.names.remove_file(path) {
            pending.files.insert(path.name().to_lowercase());
        }
    }

    /// Tira a nota do índice; o arquivo continua nos nomes.
    fn take(&mut self, path: &VaultPath, pending: &mut Pending) -> Option<NoteData> {
        let entry = self.notes.remove(path)?;
        self.reverse.remove(path, &entry.data.links, &entry.targets);
        self.names.remove_aliases(path, &entry.data.aliases);
        let aliases = entry.data.aliases.iter().map(|a| a.to_lowercase());
        pending.aliases.extend(aliases);
        pending.notes.remove(path);
        Some(entry.data)
    }

    fn put(&mut self, path: &VaultPath, data: NoteData, pending: &mut Pending) {
        let old = self.notes.remove(path);
        if let Some(old) = &old {
            self.reverse.remove(path, &old.data.links, &old.targets);
        }
        let before = old
            .as_ref()
            .map_or(&[][..], |old| old.data.aliases.as_slice());
        // Salvar uma nota sem mexer nos apelidos não afeta as outras.
        if before != data.aliases {
            self.names.remove_aliases(path, before);
            self.names.add_aliases(path, &data.aliases);
            let aliases = before.iter().chain(&data.aliases);
            pending.aliases.extend(aliases.map(|a| a.to_lowercase()));
        }
        self.put_file(path, pending);
        let targets = Vec::new();
        self.notes.insert(path.clone(), Entry { data, targets });
        pending.notes.insert(path.clone());
    }

    /// Resolve os links das notas alteradas e das que citam um nome alterado.
    fn settle(&mut self, pending: Pending) {
        let mut sources = pending.notes;
        for name in &pending.files {
            self.reverse.file_changed(name, &mut sources);
        }
        for alias in &pending.aliases {
            self.reverse.alias_changed(alias, &mut sources);
        }
        let entries: Vec<(&VaultPath, &Entry)> = sources
            .iter()
            .filter_map(|source| self.notes.get_key_value(source))
            .collect();
        let names = &self.names;
        let resolved = parallel_map(&entries, |(source, entry)| {
            let links = entry.data.links.iter();
            let targets: Vec<_> = links
                .map(|link| names.resolve(source, &link.target, link.kind))
                .collect();
            ((*source).clone(), targets)
        });
        for (source, targets) in resolved {
            if let Some(entry) = self.notes.get_mut(&source) {
                let links = &entry.data.links;
                self.reverse.remove(&source, links, &entry.targets);
                self.reverse.insert(&source, links, &targets);
                entry.targets = targets;
            }
        }
    }

    pub fn note(&self, path: &VaultPath) -> Option<&NoteData> {
        self.notes.get(path).map(|entry| &entry.data)
    }

    /// Arquivo para onde `target`, escrito na nota `from`, leva.
    pub fn resolve(&self, from: &VaultPath, target: &str, kind: LinkKind) -> Option<VaultPath> {
        self.names.resolve(from, target, kind)
    }

    pub fn outgoing(&self, path: &VaultPath) -> Vec<Outgoing<'_>> {
        let links = self.notes.get(path).into_iter().flat_map(Entry::links);
        links
            .map(|(link, target)| Outgoing {
                link,
                resolved: target.cloned(),
            })
            .collect()
    }

    fn all_links(&self) -> impl Iterator<Item = (LinkRef<'_>, Option<&VaultPath>)> {
        self.notes.iter().flat_map(|(source, entry)| {
            let links = entry.links();
            links.map(move |(link, target)| (LinkRef { source, link }, target))
        })
    }

    /// Links de outras notas que chegam a `path`.
    pub fn backlinks(&self, path: &VaultPath) -> Vec<LinkRef<'_>> {
        self.reverse
            .sources(path)
            .filter(|source| *source != path)
            .filter_map(|source| self.notes.get_key_value(source))
            .flat_map(|(source, entry)| {
                entry
                    .links()
                    .filter(|(_, target)| *target == Some(path))
                    .map(move |(link, _)| LinkRef { source, link })
            })
            .collect()
    }

    pub fn unresolved(&self) -> Vec<LinkRef<'_>> {
        self.all_links()
            .filter_map(|(link, target)| target.is_none().then_some(link))
            .collect()
    }

    /// Todas as tags, com as tags-mãe das aninhadas, em ordem alfabética.
    pub fn tags(&self) -> Vec<TagCount> {
        let mut counts: BTreeMap<String, TagCount> = BTreeMap::new();
        for entry in self.notes.values() {
            let mut in_note = BTreeMap::new();
            for tag in entry.data.all_tags() {
                let ends = tag.match_indices('/').map(|(i, _)| i);
                for end in ends.chain([tag.len()]) {
                    let name = &tag[..end];
                    in_note.insert(name.to_lowercase(), name.to_owned());
                }
            }
            for (key, name) in in_note {
                counts
                    .entry(key)
                    .or_insert(TagCount { name, count: 0 })
                    .count += 1;
            }
        }
        counts.into_values().collect()
    }

    /// Notas com a tag (com ou sem `#`) ou uma subtag dela.
    pub fn notes_with_tag(&self, tag: &str) -> Vec<VaultPath> {
        let wanted = tag.trim_start_matches('#').to_lowercase();
        let nested = format!("{wanted}/");
        self.notes
            .iter()
            .filter(|(_, entry)| {
                entry.data.all_tags().iter().any(|t| {
                    let t = t.to_lowercase();
                    t == wanted || t.starts_with(&nested)
                })
            })
            .map(|(path, _)| path.clone())
            .collect()
    }

    /// Pares (nota, nota citada numa propriedade): um valor do frontmatter que
    /// leva a uma nota pelas regras do wikilink. Só para o grafo: não são
    /// links, então não entram nos backlinks nem são reescritos ao renomear.
    pub fn property_links(&self) -> impl Iterator<Item = (&VaultPath, VaultPath)> {
        self.notes.iter().flat_map(move |(source, entry)| {
            entry.data.properties.iter().filter_map(move |value| {
                let target = self.resolve(source, value, LinkKind::Wiki)?;
                let note = target != *source && self.notes.contains_key(&target);
                note.then_some((source, target))
            })
        })
    }

    pub fn graph(&self) -> Graph {
        let mut graph = Graph::default();
        let mut ids: HashMap<Cow<'_, str>, usize> = HashMap::new();
        let mut node = |graph: &mut Graph, key, id: &str, kind| {
            *ids.entry(key).or_insert_with(|| {
                graph.nodes.push(Node {
                    id: id.to_owned(),
                    kind,
                });
                graph.nodes.len() - 1
            })
        };
        let borrowed = |path| Cow::Borrowed(VaultPath::as_str(path));
        for path in self.notes.keys() {
            node(&mut graph, borrowed(path), path.as_str(), NodeKind::Note);
        }
        let mut edges = BTreeSet::new();
        for (LinkRef { source, link }, target) in self.all_links() {
            let from = node(&mut graph, borrowed(source), "", NodeKind::Note);
            let to = match target {
                Some(path) => node(&mut graph, borrowed(path), path.as_str(), NodeKind::File),
                None => {
                    // `/` não aparece no início de um caminho: não colide.
                    let key = link.target.to_lowercase();
                    let key = format!("/{}", key.strip_suffix(".md").unwrap_or(&key));
                    node(&mut graph, key.into(), &link.target, NodeKind::Unresolved)
                }
            };
            if from != to {
                edges.insert((from, to));
            }
        }
        graph.edges = edges.into_iter().collect();
        graph
    }
}
