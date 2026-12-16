//! Autocompletar de `[[nota#^`: os blocos da nota e o `^id` que falta neles.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::notification::Notification;
use gpui_kit::*;
use scriba_core::links::{TextEdit, add_block_id, apply_edits, blocks, suggest_blocks};
use scriba_core::vault::VaultPath;

use super::Workspace;
use super::index::IndexData;
use super::linking::{completion_target, link_to};
use super::store::VaultConfig;
use crate::editor::CompletionItem;
use crate::i18n::{t, tf};

/// O `^id` que um bloco sem id ganha na nota de destino, se o link for aceito.
pub(crate) struct BlockRequest {
    note: VaultPath,
    /// O texto da nota quando a sugestão foi feita.
    content: Rc<str>,
    edit: TextEdit,
    id: String,
    /// O texto do bloco, para achá-lo se o texto da própria nota já andou.
    block: String,
}

/// Os pedidos das sugestões da lista aberta, pela chave do item.
pub(crate) type BlockRequests = Rc<RefCell<HashMap<String, BlockRequest>>>;

/// Os blocos de `note` (vazio é a própria nota) que casam com `query`. Um
/// bloco sem id já ganha o id aqui, e o pedido fica em `requests`.
pub(super) fn block_items(
    data: &IndexData,
    config: &VaultConfig,
    from: &VaultPath,
    note: &str,
    query: &str,
    requests: &BlockRequests,
) -> Vec<CompletionItem> {
    let Some((target, content)) = completion_target(data, from, note) else {
        return Vec::new();
    };
    let shared: Rc<str> = content.into();
    let mut pending = requests.borrow_mut();
    pending.clear();
    let mut items = Vec::new();
    for block in suggest_blocks(content, query) {
        let (id, key) = match &block.id {
            Some(id) => (id.clone(), None),
            None => {
                let Some((edit, id)) = add_block_id(content, &block) else {
                    continue;
                };
                let key = format!("block:{}", block.range.start);
                let request = BlockRequest {
                    note: target.clone(),
                    content: shared.clone(),
                    edit,
                    id: id.clone(),
                    block: block.text.clone(),
                };
                pending.insert(key.clone(), request);
                (id, Some(key.into()))
            }
        };
        let fragment = format!("^{id}");
        items.push(CompletionItem {
            label: block.text.lines().next().unwrap_or("").to_owned().into(),
            detail: block.id.map(|_| fragment.clone().into()),
            insert: link_to(data, config, from, &target, Some(&fragment), None),
            key,
        });
    }
    items
}

impl BlockRequest {
    /// `text` com o id, ou `None` se o bloco mudou. A própria nota, ainda não
    /// gravada, pode ter andado: o bloco é procurado de novo pelo texto.
    fn apply(&self, text: &str, own: bool) -> Option<String> {
        if text == &*self.content {
            return apply_edits(text, std::slice::from_ref(&self.edit)).ok();
        }
        if !own {
            return None;
        }
        let block = blocks(text)
            .into_iter()
            .find(|b| b.id.is_none() && b.text == self.block)?;
        let (edit, fresh) = add_block_id(text, &block)?;
        let edit = TextEdit {
            replacement: edit.replacement.replace(&fresh, &self.id),
            ..edit
        };
        apply_edits(text, &[edit]).ok()
    }
}

impl Workspace {
    /// O item `key` da lista foi aceito na aba `tab`: grava o `^id` novo na
    /// nota de destino, perguntando antes se ela está aberta e alterada.
    pub(super) fn add_block_id_for(
        &mut self,
        tab: u64,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(request) = self.block_requests.borrow_mut().remove(key) else {
            return;
        };
        let own = self.tab(tab).and_then(|tab| tab.note()).map(|n| &n.path) == Some(&request.note);
        // A própria nota recebe a edição no editor em que o usuário está.
        let open = self.tab_showing(&request.note).filter(|_| !own);
        self.with_saved(
            open.into_iter().collect(),
            window,
            cx,
            Box::new(move |this, window, cx| this.write_block_id(&request, own, window, cx)),
        );
    }

    fn write_block_id(
        &mut self,
        request: &BlockRequest,
        own: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let stale = std::cell::Cell::new(false);
        let result = self.edit_note(
            &request.note,
            |text| {
                request.apply(text, own).unwrap_or_else(|| {
                    stale.set(true);
                    text.to_owned()
                })
            },
            window,
            cx,
        );
        match result {
            _ if stale.get() => self.toast_error(t("complete.block_changed"), window, cx),
            Err(error) => self.report(error, window, cx),
            Ok(()) => {
                let message = tf(
                    "complete.block_id_added",
                    &[("id", &request.id), ("note", request.note.stem())],
                );
                window.push_notification(Notification::info(message), cx);
            }
        }
    }
}
