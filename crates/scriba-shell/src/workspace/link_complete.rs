//! Autocompletar de `[[` e `[[nota#`: as notas e os títulos, e o desvio para
//! os blocos de `[[nota#^`.

use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::*;
use scriba_core::links::{
    CompletionContext, CompletionKind, LinkKind, suggest_headings, suggest_notes, write_new_link,
};
use scriba_core::vault::{ExcludedFolders, VaultPath};

use super::block_complete::{BlockRequests, block_items};
use super::file_kinds::{FileKinds, file_kinds};
use super::index::IndexData;
use super::linking::link_to;
use super::store::{VaultConfig, VaultStore};
use crate::editor::CompletionItem;
use crate::i18n::tf;

/// As sugestões de `[[`, `[[nota#` e `[[nota#^`: notas (menos as de pastas
/// excluídas, como no quick switcher), títulos e blocos.
pub(super) fn completer(
    data: Rc<RefCell<IndexData>>,
    location: Rc<RefCell<VaultPath>>,
    store: Entity<VaultStore>,
    requests: BlockRequests,
) -> impl Fn(&CompletionContext, &App) -> Vec<CompletionItem> {
    move |context, cx| {
        let (data, from) = (data.borrow(), location.borrow());
        let config = store.read(cx).config();
        match &context.kind {
            CompletionKind::Note => {
                note_items(&data, config, &from, &context.query, &file_kinds(cx))
            }
            CompletionKind::Heading { note } => {
                heading_items(&data, config, &from, note, &context.query)
            }
            CompletionKind::Block { note } => {
                block_items(&data, config, &from, note, &context.query, &requests)
            }
        }
    }
}

fn note_items(
    data: &IndexData,
    config: &VaultConfig,
    from: &VaultPath,
    query: &str,
    kinds: &FileKinds,
) -> Vec<CompletionItem> {
    let excluded = ExcludedFolders::new(&config.excluded_folders);
    let notes = data.files().filter(|path| !excluded.contains(path));
    let found = suggest_notes(&data.links, notes, query, 50);
    let mut items: Vec<_> = found
        .iter()
        .map(|found| {
            let alias = found.alias.as_deref();
            CompletionItem {
                label: alias
                    .unwrap_or_else(|| kinds.display_name(&found.path))
                    .to_owned()
                    .into(),
                detail: Some(found.path.as_str().to_owned().into()),
                insert: link_to(data, config, from, &found.path, None, alias),
                key: None,
            }
        })
        .collect();
    let exact = found
        .iter()
        .any(|found| found.path.stem().eq_ignore_ascii_case(query));
    if !query.is_empty() && !exact {
        items.push(CompletionItem {
            label: tf("complete.create", &[("name", query)]),
            detail: None,
            insert: write_new_link(query, config.link_style),
            key: None,
        });
    }
    items
}

/// A nota que `[[note#…` cita (vazio é a própria) e o texto dela no índice.
pub(super) fn completion_target<'a>(
    data: &'a IndexData,
    from: &VaultPath,
    note: &str,
) -> Option<(VaultPath, &'a str)> {
    let target = if note.is_empty() {
        from.clone()
    } else {
        data.links.resolve(from, note, LinkKind::Wiki)?
    };
    let content = data.search.content(&target)?;
    Some((target, content))
}

fn heading_items(
    data: &IndexData,
    config: &VaultConfig,
    from: &VaultPath,
    note: &str,
    query: &str,
) -> Vec<CompletionItem> {
    let Some((target, content)) = completion_target(data, from, note) else {
        return Vec::new();
    };
    suggest_headings(content, query)
        .into_iter()
        .map(|(_, title)| CompletionItem {
            label: title.clone().into(),
            detail: None,
            insert: link_to(data, config, from, &target, Some(&title), None),
            key: None,
        })
        .collect()
}
