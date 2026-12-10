//! Índice de links e tags em memória (D3, D43).
//!
//! Não faz E/S: quem lê o vault entrega caminho e conteúdo. Cada nota guarda os
//! links como foram escritos e a resolução acontece na consulta, então criar,
//! apagar ou renomear uma nota não exige reler as outras.

mod extract;
mod frontmatter;
mod rename;
mod resolve;

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::Range;

use crate::vault::VaultPath;

pub use extract::extract;
pub use rename::{EditError, NoteEdits, TextEdit, apply_edits};

use resolve::Names;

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

/// Igualdade sem diferenciar maiúsculas, sem alocar.
fn same_lowercase(a: &str, b: &str) -> bool {
    // `str::to_lowercase`, usado na resolução, produz o sigma final grego.
    let lower = |c: char| c.to_lowercase().map(|c| if c == 'ς' { 'σ' } else { c });
    a.chars().flat_map(lower).eq(b.chars().flat_map(lower))
}

fn percent_decode(text: &str) -> String {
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
            (byte, ..) => {
                decoded.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8(decoded).unwrap_or_else(|_| text.to_owned())
}

/// Índice de um vault. Alimente com [`LinkIndex::update_note`] para as notas e
/// [`LinkIndex::add_file`] para os anexos.
#[derive(Clone, Debug, Default)]
pub struct LinkIndex {
    notes: BTreeMap<VaultPath, NoteData>,
    names: Names,
}

impl LinkIndex {
    /// Indexa uma nota nova ou alterada.
    pub fn update_note(&mut self, path: &VaultPath, content: &str) {
        let data = extract(content);
        if let Some(old) = self.notes.get(path) {
            self.names.remove_aliases(path, &old.aliases);
        }
        self.names.add_file(path);
        self.names.add_aliases(path, &data.aliases);
        self.notes.insert(path.clone(), data);
    }

    /// Registra um anexo, para que embeds e links o encontrem.
    pub fn add_file(&mut self, path: &VaultPath) {
        self.names.add_file(path);
    }

    pub fn remove(&mut self, path: &VaultPath) {
        if let Some(old) = self.notes.remove(path) {
            self.names.remove_aliases(path, &old.aliases);
        }
        self.names.remove_file(path);
    }

    /// Move uma entrada já indexada. Se as edições de
    /// [`LinkIndex::rename_edits`] mudarem notas, atualize-as depois.
    pub fn rename(&mut self, old: &VaultPath, new: &VaultPath) {
        let data = self.notes.remove(old);
        self.names.remove_file(old);
        self.names.add_file(new);
        if let Some(data) = data {
            self.names.remove_aliases(old, &data.aliases);
            self.names.add_aliases(new, &data.aliases);
            self.notes.insert(new.clone(), data);
        }
    }

    pub fn note(&self, path: &VaultPath) -> Option<&NoteData> {
        self.notes.get(path)
    }

    /// Arquivo para onde `target`, escrito na nota `from`, leva.
    pub fn resolve(&self, from: &VaultPath, target: &str, kind: LinkKind) -> Option<VaultPath> {
        self.names.resolve(from, target, kind)
    }

    pub fn outgoing(&self, path: &VaultPath) -> Vec<Outgoing<'_>> {
        let links = self.notes.get(path).map(|d| d.links.as_slice());
        links
            .unwrap_or_default()
            .iter()
            .map(|link| Outgoing {
                link,
                resolved: self.names.resolve(path, &link.target, link.kind),
            })
            .collect()
    }

    fn all_links(&self) -> impl Iterator<Item = LinkRef<'_>> {
        self.notes
            .iter()
            .flat_map(|(source, data)| data.links.iter().map(move |link| LinkRef { source, link }))
    }

    /// Links de outras notas que chegam a `path`.
    pub fn backlinks(&self, path: &VaultPath) -> Vec<LinkRef<'_>> {
        // Só vale resolver quem cita o arquivo pelo nome ou por um apelido.
        let aliases = self.notes.get(path).map(|d| d.aliases.as_slice());
        let aliases = aliases.unwrap_or_default().iter().map(String::as_str);
        let names: Vec<&str> = [path.name(), path.stem()]
            .into_iter()
            .chain(aliases)
            .collect();
        let named = |target: &str| {
            let target = target.trim();
            let last = target.rsplit(['/', '\\']).next().unwrap_or(target);
            names
                .iter()
                .any(|name| same_lowercase(last, name) || same_lowercase(target, name))
        };
        self.all_links()
            .filter(|r| r.source != path && named(&r.link.target))
            .filter(|r| {
                let found = self.names.resolve(r.source, &r.link.target, r.link.kind);
                found.as_ref() == Some(path)
            })
            .collect()
    }

    pub fn unresolved(&self) -> Vec<LinkRef<'_>> {
        self.all_links()
            .filter(|r| {
                self.names
                    .resolve(r.source, &r.link.target, r.link.kind)
                    .is_none()
            })
            .collect()
    }

    /// Todas as tags, com as tags-mãe das aninhadas, em ordem alfabética.
    pub fn tags(&self) -> Vec<TagCount> {
        let mut counts: BTreeMap<String, TagCount> = BTreeMap::new();
        for data in self.notes.values() {
            let mut in_note = BTreeMap::new();
            for tag in data.all_tags() {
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
            .filter(|(_, data)| {
                data.all_tags().iter().any(|t| {
                    let t = t.to_lowercase();
                    t == wanted || t.starts_with(&nested)
                })
            })
            .map(|(path, _)| path.clone())
            .collect()
    }

    pub fn graph(&self) -> Graph {
        let mut graph = Graph::default();
        let mut ids: HashMap<String, usize> = HashMap::new();
        let mut node = |graph: &mut Graph, key: String, id: &str, kind| {
            *ids.entry(key).or_insert_with(|| {
                graph.nodes.push(Node {
                    id: id.to_owned(),
                    kind,
                });
                graph.nodes.len() - 1
            })
        };
        for path in self.notes.keys() {
            node(&mut graph, path.to_string(), path.as_str(), NodeKind::Note);
        }
        let mut edges = BTreeSet::new();
        for LinkRef { source, link } in self.all_links() {
            let from = node(&mut graph, source.to_string(), "", NodeKind::Note);
            let to = match self.names.resolve(source, &link.target, link.kind) {
                Some(path) => node(&mut graph, path.to_string(), path.as_str(), NodeKind::File),
                None => {
                    // `/` não aparece no início de um caminho: não colide.
                    let key = link.target.to_lowercase();
                    let key = format!("/{}", key.strip_suffix(".md").unwrap_or(&key));
                    node(&mut graph, key, &link.target, NodeKind::Unresolved)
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
