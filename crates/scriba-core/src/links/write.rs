//! Texto de um link novo, no formato e no estilo escolhidos (D38).

use serde::{Deserialize, Serialize};

use crate::vault::VaultPath;

use super::{LinkIndex, LinkKind};

/// Como o destino é escrito.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkFormat {
    /// O menor sufixo do caminho que ainda leva ao arquivo.
    #[default]
    Shortest,
    /// Caminho a partir da pasta da nota.
    Relative,
    /// Caminho a partir da raiz do vault.
    Absolute,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkStyle {
    #[default]
    Wiki,
    Markdown,
}

/// Caminho de `to` visto de dentro da pasta `folder`.
pub(super) fn relative(folder: Option<&VaultPath>, to: &str) -> String {
    let mut from: Vec<&str> = folder.map_or_else(Vec::new, |f| f.as_str().split('/').collect());
    let mut parts: Vec<&str> = to.split('/').collect();
    let common = from
        .iter()
        .zip(&parts[..parts.len() - 1])
        .take_while(|(a, b)| a == b)
        .count();
    from.drain(..common);
    parts.drain(..common);
    let mut result = "../".repeat(from.len());
    result.push_str(&parts.join("/"));
    result
}

pub(super) fn encode(target: &str, angle_brackets: bool) -> String {
    let mut encoded = String::with_capacity(target.len());
    for c in target.chars() {
        match c {
            '%' => encoded.push_str("%25"),
            '#' => encoded.push_str("%23"),
            '<' => encoded.push_str("%3C"),
            '>' => encoded.push_str("%3E"),
            ' ' if !angle_brackets => encoded.push_str("%20"),
            '(' if !angle_brackets => encoded.push_str("%28"),
            ')' if !angle_brackets => encoded.push_str("%29"),
            _ => encoded.push(c),
        }
    }
    encoded
}

/// Escreve o link de `from` para `to`. `resolve` diz para onde um destino
/// escrito leva, como [`LinkIndex::resolve`] a partir de `from`.
pub fn write_link(
    from: &VaultPath,
    to: &VaultPath,
    fragment: Option<&str>,
    alias: Option<&str>,
    format: LinkFormat,
    style: LinkStyle,
    resolve: impl Fn(&str, LinkKind) -> Option<VaultPath>,
) -> String {
    let markdown = style == LinkStyle::Markdown;
    // Só o wikilink esconde o `.md` das notas.
    let full = match to.as_str().strip_suffix(".md") {
        Some(stem) if !markdown => stem,
        _ => to.as_str(),
    };
    let kind = if markdown {
        LinkKind::Markdown
    } else {
        LinkKind::Wiki
    };
    // O caminho relativo sempre chega: é o que sobra quando um vizinho de mesmo
    // nome encobre o destino (um link Markdown parte da pasta da nota).
    let mut relative = relative(from.parent().as_ref(), full);
    if resolve(&relative, kind).as_ref() != Some(to) {
        relative = format!("./{relative}");
    }
    let target = match format {
        LinkFormat::Relative => relative,
        _ => suffixes(full, format == LinkFormat::Absolute)
            .into_iter()
            .find(|candidate| resolve(candidate, kind).as_ref() == Some(to))
            .unwrap_or(relative),
    };
    if markdown {
        let text = alias.unwrap_or_else(|| to.stem());
        let fragment = fragment.map_or_else(String::new, |f| format!("#{}", encode(f, false)));
        return format!("[{text}]({}{fragment})", encode(&target, false));
    }
    let fragment = fragment.map_or_else(String::new, |f| format!("#{f}"));
    let alias = alias.map_or_else(String::new, |a| format!("|{a}"));
    format!("[[{target}{fragment}{alias}]]")
}

/// Link para uma nota que ainda não existe, a partir do nome digitado.
pub fn write_new_link(name: &str, style: LinkStyle) -> String {
    match style {
        LinkStyle::Wiki => format!("[[{name}]]"),
        LinkStyle::Markdown => format!("[{name}]({}.md)", encode(name, false)),
    }
}

/// Sufixos de `full`, do menor ao caminho todo; só o caminho todo para
/// [`LinkFormat::Absolute`].
fn suffixes(full: &str, whole_only: bool) -> Vec<String> {
    let parts: Vec<&str> = full.split('/').collect();
    let first = if whole_only { parts.len() } else { 1 };
    (first..=parts.len())
        .map(|n| parts[parts.len() - n..].join("/"))
        .collect()
}

impl LinkIndex {
    /// [`write_link`] com os nomes do índice.
    pub fn link_text(
        &self,
        from: &VaultPath,
        to: &VaultPath,
        fragment: Option<&str>,
        alias: Option<&str>,
        format: LinkFormat,
        style: LinkStyle,
    ) -> String {
        let resolve = |target: &str, kind| self.resolve(from, target, kind);
        write_link(from, to, fragment, alias, format, style, resolve)
    }
}
