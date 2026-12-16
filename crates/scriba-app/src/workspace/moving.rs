//! Renomear e mover (D38): leva junto os links e o estado do cofre.

use std::collections::{HashMap, HashSet};

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::notification::Notification;
use gpui_kit::*;
use scriba_core::links::{NoteEdits, TextEdit, apply_edits};
use scriba_core::vault::VaultPath;

use super::Workspace;
use super::index::Scope;
use super::tabs::is_under;
use crate::i18n::tf;

/// Os pares antigo → novo ao mover `old` (arquivo ou pasta) para `new`.
fn moves(files: &[VaultPath], old: &VaultPath, new: &VaultPath) -> Vec<(VaultPath, VaultPath)> {
    files
        .iter()
        .filter_map(|file| {
            let rest = file.as_str().get(old.as_str().len()..)?;
            let to = VaultPath::new(&format!("{new}{rest}")).ok()?;
            Some((file.clone(), to))
        })
        .collect()
}

impl Workspace {
    /// Arrasta `path` para dentro de `folder` (`None` é a raiz).
    pub fn move_into(
        &mut self,
        path: &VaultPath,
        folder: Option<&VaultPath>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Para dentro de si mesma ou onde já está: nada a fazer.
        if folder.is_some_and(|folder| is_under(folder, path)) || path.parent().as_ref() == folder {
            return;
        }
        let Ok(target) = VaultPath::child(folder, path.name()) else {
            return;
        };
        self.move_entry(path.clone(), target, window, cx);
    }

    /// Move `path` para `target` e leva junto os links. `false` quando nada foi
    /// feito e o pedido pode ser corrigido.
    pub(crate) fn move_entry(
        &mut self,
        path: VaultPath,
        target: VaultPath,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(fs) = self.fs(cx) else { return true };
        if target == path {
            return true;
        }
        if let Err(error) = fs.can_move(&path, &target) {
            self.report(error, window, cx);
            return false;
        }
        // O texto das notas abertas precisa estar no disco: os links são
        // reescritos lá.
        let dirty = self
            .panes
            .iter()
            .filter_map(|tab| tab.note())
            .any(|note| note.document.is_dirty());
        if !dirty || crate::app::settings(cx).autosave {
            for id in self.tab_ids() {
                if !self.save_tab(id, window, cx) {
                    return false;
                }
            }
            return self.perform_move(&path, &target, window, cx);
        }
        // Salvamento manual: perguntar, depois de o diálogo atual fechar.
        let workspace = cx.weak_entity();
        window.defer(cx, move |window, cx| {
            workspace
                .update(cx, |this, cx| {
                    let ids = this.tab_ids();
                    this.with_saved(
                        ids,
                        window,
                        cx,
                        Box::new(move |this, window, cx| {
                            this.perform_move(&path, &target, window, cx);
                        }),
                    );
                })
                .ok();
        });
        true
    }

    fn perform_move(
        &mut self,
        path: &VaultPath,
        target: &VaultPath,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(fs) = self.fs(cx) else { return true };
        // Os links são calculados antes de mover, com o índice em dia.
        self.index.update(cx, |index, cx| index.ensure_current(cx));
        let edits: Vec<NoteEdits> = {
            let data = self.index.read(cx).data();
            let files = data.files_under(path);
            data.links.rename_edits(&moves(&files, path, target))
        };
        let moved = match fs.move_to(path, target) {
            Ok(moved) => moved,
            Err(error) => {
                self.report(error, window, cx);
                return false;
            }
        };
        self.index
            .update(cx, |index, cx| index.renamed(path, &moved, cx));
        self.retarget_tabs(path, &moved);
        for history in self.panes.histories_mut() {
            history.retarget(path, &moved);
        }
        self.store
            .update(cx, |store, cx| store.retarget(path, Some(&moved), cx));
        self.retarget_vault_state(path, &moved, cx);
        let _ = self.apply_link_edits(edits, window, cx);
        self.refresh_tree(cx);
        self.refresh_resolvers(cx);
        self.refresh_titles(window, cx);
        self.after_tab_change(window, cx);
        true
    }

    /// Pastas abertas na árvore e o que mais lembra caminhos.
    fn retarget_vault_state(&mut self, old: &VaultPath, new: &VaultPath, cx: &mut Context<Self>) {
        self.vault.update(cx, |vault, cx| {
            vault.expanded = std::mem::take(&mut vault.expanded)
                .into_iter()
                .map(|folder| match folder.as_str().get(old.as_str().len()..) {
                    Some(rest) if is_under(&folder, old) => {
                        VaultPath::new(&format!("{new}{rest}")).unwrap_or(folder)
                    }
                    _ => folder,
                })
                .collect();
            cx.notify();
        });
    }

    /// Reescreve os links nas notas e diz quantos mudaram.
    /// `false` quando alguma nota não pôde ser reescrita.
    pub(super) fn apply_link_edits(
        &mut self,
        edits: Vec<NoteEdits>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if edits.is_empty() {
            return true;
        }
        let Some(fs) = self.fs(cx) else { return true };
        let open: HashMap<VaultPath, u64> = self
            .panes
            .iter()
            .filter_map(|tab| Some((tab.note()?.path.clone(), tab.id)))
            .collect();
        let (mut links, mut notes) = (0, 0);
        let mut failed = Vec::new();
        let mut written = HashSet::new();
        for NoteEdits { path, edits } in edits {
            let done = match open.get(&path) {
                Some(&id) => self.edit_open_note(id, &edits, window, cx),
                None => fs.read(&path).and_then(|note| {
                    let text = apply_edits(&note.content, &edits)
                        .map_err(|_| super::fs::FsError::Conflict)?;
                    fs.write(&path, &text, &note.stamp)?;
                    self.index
                        .update(cx, |index, cx| index.note_saved(&path, &text, cx));
                    Ok(())
                }),
            };
            match done {
                Ok(()) => {
                    links += edits.len();
                    notes += 1;
                    written.insert(path);
                }
                Err(_) => failed.push(path.stem().to_owned()),
            }
        }
        self.index
            .update(cx, |index, cx| index.sync(Scope::Paths(written), cx));
        let counts = [("links", links.to_string()), ("notes", notes.to_string())];
        let counts = counts.each_ref().map(|(key, value)| (*key, value.as_str()));
        if failed.is_empty() {
            let message = tf("link.updated", &counts);
            window.push_notification(Notification::success(message), cx);
        } else {
            let message = tf("link.update_failed", &[("names", &failed.join(", "))]);
            self.toast_error(message, window, cx);
        }
        failed.is_empty()
    }

    /// Aplica as edições ao texto de uma aba e grava.
    fn edit_open_note(
        &mut self,
        id: u64,
        edits: &[TextEdit],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), super::fs::FsError> {
        let text = self
            .tab(id)
            .and_then(|tab| tab.note())
            .map(|note| note.document.text().to_owned())
            .ok_or(super::fs::FsError::NotFound)?;
        let text = apply_edits(&text, edits).map_err(|_| super::fs::FsError::Conflict)?;
        self.replace_text(id, text, cx);
        if self.save_tab(id, window, cx) {
            Ok(())
        } else {
            Err(super::fs::FsError::Io)
        }
    }
}
