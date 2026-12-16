//! Edições que mantêm os links apontando para o mesmo arquivo depois de
//! renomear ou mover (D38).

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::ops::Range;

use crate::vault::VaultPath;

use super::resolve::{Names, is_relative};
use super::reverse::Sources;
use super::write::{encode, relative};
use super::{Entry, Link, LinkIndex, LinkKind};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextEdit {
    pub range: Range<usize>,
    /// Texto esperado em `range`; protege contra aplicar sobre outra versão.
    pub original: String,
    pub replacement: String,
}

/// Edições de uma nota. `path` é o caminho **depois** da movimentação.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteEdits {
    pub path: VaultPath,
    pub edits: Vec<TextEdit>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditError {
    /// Intervalo fora do texto ou no meio de um caractere.
    OutOfBounds(Range<usize>),
    Overlap(Range<usize>),
    /// O texto no intervalo não é o esperado.
    Mismatch(Range<usize>),
}

impl fmt::Display for EditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for EditError {}

/// Aplica as edições, em qualquer ordem. Ou aplica todas, ou nenhuma.
pub fn apply_edits(content: &str, edits: &[TextEdit]) -> Result<String, EditError> {
    let mut ordered: Vec<_> = edits.iter().collect();
    ordered.sort_by_key(|e| (e.range.start, e.range.end));
    let mut result = String::with_capacity(content.len());
    let mut copied = 0;
    for edit in ordered {
        let range = edit.range.clone();
        let Some(current) = content.get(range.clone()) else {
            return Err(EditError::OutOfBounds(range));
        };
        if range.start < copied {
            return Err(EditError::Overlap(range));
        }
        if current != edit.original {
            return Err(EditError::Mismatch(range));
        }
        result.push_str(&content[copied..range.start]);
        result.push_str(&edit.replacement);
        copied = range.end;
    }
    result.push_str(&content[copied..]);
    Ok(result)
}

/// Uma ocorrência que precisa apontar para `expected` a partir de `new_source`.
struct Retarget<'a> {
    link: &'a Link,
    source: &'a VaultPath,
    new_source: &'a VaultPath,
    before: &'a VaultPath,
    expected: &'a VaultPath,
    names: &'a Names,
}

impl Retarget<'_> {
    fn resolves(&self, target: &str) -> bool {
        let found = self.names.resolve(self.new_source, target, self.link.kind);
        found.as_ref() == Some(self.expected)
    }

    /// Se `text`, em minúsculas, é o caminho completo do destino antigo.
    fn is_before_path(&self, text: &str) -> bool {
        let before = self.before.as_str().to_lowercase();
        text == before || format!("{text}.md") == before
    }

    /// Se o link foi escrito a partir da pasta da nota (`../x.md`, ou um link
    /// Markdown para um arquivo vizinho ou numa subpasta).
    fn relative_style(&self) -> bool {
        let old = self.link.target.replace('\\', "/").to_lowercase();
        if is_relative(&old) {
            return true;
        }
        self.link.kind == LinkKind::Markdown
            && !old.starts_with('/')
            && !self.is_before_path(&old)
            && self.source.parent().is_some_and(|folder| {
                self.is_before_path(&format!("{}/{old}", folder.as_str().to_lowercase()))
            })
    }

    /// Se o link, sem mudar, continua certo. Um link relativo precisa continuar
    /// valendo como relativo, não só ser achado pelo nome.
    fn still_valid(&self) -> bool {
        let target = &self.link.target;
        self.resolves(target)
            && (!self.relative_style()
                || is_relative(target)
                || self.resolves(&format!("./{target}")))
    }

    /// Novo destino, no estilo do antigo, sem codificação.
    fn target(&self) -> String {
        let link = self.link;
        let old = link.target.replace('\\', "/");
        let rooted = old.starts_with('/');
        let old = old.trim_start_matches('/');
        let old_lower = old.to_lowercase();

        // A extensão `.md` só aparece se já aparecia.
        let hide_extension = self.expected.is_note()
            && !(link.kind == LinkKind::Markdown || old_lower.ends_with(".md"));
        let full = self.expected.as_str();
        let full = match full.rfind('.') {
            Some(dot) if hide_extension => &full[..dot],
            _ => full,
        };

        if self.relative_style() {
            let path = relative(self.new_source.parent().as_ref(), full);
            return if old.starts_with("./") && !path.starts_with("../") {
                format!("./{path}")
            } else {
                path
            };
        }

        let parts: Vec<&str> = full.split('/').collect();
        let depth = old.split('/').count();
        let from_root = depth > 1 && self.is_before_path(&old_lower);
        let shortest = if from_root {
            parts.len()
        } else {
            depth.min(parts.len())
        };
        let found = (shortest..=parts.len())
            .map(|n| parts[parts.len() - n..].join("/"))
            .find(|candidate| self.resolves(candidate))
            .unwrap_or_else(|| full.to_owned());
        if rooted { format!("/{found}") } else { found }
    }

    fn replacement(&self) -> String {
        let link = self.link;
        let target = self.target();
        if link.kind == LinkKind::Markdown {
            return encode(&target, link.angle_brackets);
        }
        // Link por apelido que deixa de funcionar: o texto exibido continua.
        let path = self.before.as_str().to_lowercase();
        let named = link.target.trim_start_matches(['.', '/']).to_lowercase();
        let by_alias = !path.ends_with(&named) && !path.ends_with(&format!("{named}.md"));
        if by_alias && link.alias.is_none() && link.fragment.is_none() {
            let pipe = if link.context.trim_start().starts_with('|') {
                "\\|"
            } else {
                "|"
            };
            return format!("{target}{pipe}{}", link.target);
        }
        target
    }
}

/// As tabelas de nomes como ficarão depois de `moves`.
pub(super) fn names_after(
    current: &Names,
    notes: &BTreeMap<VaultPath, Entry>,
    moves: &[(VaultPath, VaultPath)],
) -> Names {
    let mut names = current.clone();
    for (old, _) in moves {
        names.remove_file(old);
        if let Some(entry) = notes.get(old) {
            names.remove_aliases(old, &entry.data.aliases);
        }
    }
    for (old, new) in moves {
        names.add_file(new);
        if let Some(entry) = notes.get(old) {
            names.add_aliases(new, &entry.data.aliases);
        }
    }
    names
}

impl LinkIndex {
    /// Edições para que todo link continue apontando para o mesmo arquivo
    /// depois de mover `moves` (pares antigo → novo; uma pasta é a lista dos
    /// seus arquivos). Chame antes de atualizar o índice; não grava nada.
    ///
    /// Inclui os links relativos das próprias notas movidas e os links para
    /// outros arquivos que o novo nome passaria a encobrir.
    pub fn rename_edits(&self, moves: &[(VaultPath, VaultPath)]) -> Vec<NoteEdits> {
        let moved: HashMap<&VaultPath, &VaultPath> = moves.iter().map(|(a, b)| (a, b)).collect();
        let names = names_after(&self.names, &self.notes, moves);

        // Só podem mudar: quem aponta para um arquivo movido, quem escreve um
        // dos nomes novos ou um apelido de nota movida, e as próprias movidas.
        let mut candidates = Sources::new();
        for (old, new) in moves {
            candidates.insert(old.clone());
            candidates.extend(self.reverse.sources(old).cloned());
            self.reverse
                .file_changed(&new.name().to_lowercase(), &mut candidates);
            if let Some(entry) = self.notes.get(old) {
                for alias in &entry.data.aliases {
                    self.reverse
                        .alias_changed(&alias.to_lowercase(), &mut candidates);
                }
            }
        }

        candidates
            .iter()
            .filter_map(|source| self.notes.get_key_value(source))
            .filter_map(|(source, entry)| edits_for(source, entry, &moved, &names))
            .collect()
    }
}

/// Edições para mesclar uma nota em outra que já existe.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MergeEdits {
    /// Notas (inclusive o destino) com links para a mesclada, agora para o destino.
    pub others: Vec<NoteEdits>,
    /// Edições do texto da nota mesclada, como se ela morasse no caminho do destino.
    pub body: Vec<TextEdit>,
}

impl LinkIndex {
    /// Edições para mesclar `from` em `into`, que já existe: todo link para
    /// `from` (ou para um apelido dele) passa a apontar para `into`. Chame
    /// antes de atualizar o índice; não grava nada.
    pub fn merge_edits(&self, from: &VaultPath, into: &VaultPath) -> MergeEdits {
        let mut names = self.names.clone();
        names.remove_file(from);
        if let Some(entry) = self.notes.get(from) {
            names.remove_aliases(from, &entry.data.aliases);
        }
        let moved = HashMap::from([(from, into)]);
        let edits = |source: &VaultPath| {
            let entry = self.notes.get(source)?;
            edits_for(source, entry, &moved, &names)
        };
        let others = self
            .reverse
            .sources(from)
            .filter(|source| *source != from)
            .filter_map(edits)
            .collect();
        let body = edits(from).map(|note| note.edits).unwrap_or_default();
        MergeEdits { others, body }
    }
}

/// As edições de uma nota, se algum dos seus links precisar mudar.
pub(super) fn edits_for(
    source: &VaultPath,
    entry: &Entry,
    moved: &HashMap<&VaultPath, &VaultPath>,
    names: &Names,
) -> Option<NoteEdits> {
    let new_source = moved.get(source).copied().unwrap_or(source);
    let mut edits = Vec::new();
    for (link, before) in entry.links() {
        let Some(before) = before.filter(|_| !link.target.is_empty()) else {
            continue;
        };
        let expected = moved.get(before).copied().unwrap_or(before);
        let retarget = Retarget {
            link,
            source,
            new_source,
            before,
            expected,
            names,
        };
        if retarget.still_valid() {
            continue;
        }
        let replacement = retarget.replacement();
        if replacement != link.written {
            edits.push(TextEdit {
                range: link.target_range.clone(),
                original: link.written.clone(),
                replacement,
            });
        }
    }
    (!edits.is_empty()).then(|| NoteEdits {
        path: new_source.clone(),
        edits,
    })
}
