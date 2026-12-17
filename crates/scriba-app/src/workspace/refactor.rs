//! Refatorações que movem texto entre notas.

use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::button::ButtonVariant;
use gpui_kit::component::dialog::DialogButtonProps;
use gpui_kit::component::notification::Notification;
use gpui_kit::*;
use scriba_core::frontmatter;
use scriba_core::links::{apply_edits, without_frontmatter};
use scriba_core::vault::{VaultPath, is_forbidden_name_char};

use super::dialogs::Accept;
use super::fs::FsError;
use super::linking::link_to;
use super::{Workspace, cause};
use crate::editor::EditorMode;
use crate::i18n::{t, tf};

const NAME_LIMIT: usize = 60;

/// A primeira linha não vazia, sem marcas de título nem caracteres proibidos.
fn suggested_name(selected: &str) -> String {
    let line = selected
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty());
    let name: String = line
        .unwrap_or_default()
        .trim_start_matches('#')
        .chars()
        .filter(|c| !is_forbidden_name_char(*c))
        .take(NAME_LIMIT)
        .collect();
    match name.trim() {
        "" => t("note.untitled").to_string(),
        name => name.to_owned(),
    }
}

/// O trecho que vira nota: a seleção sem o frontmatter, se ela começa nele.
struct Extraction {
    range: Range<usize>,
    text: String,
}

impl Workspace {
    /// Pede o nome e leva o trecho selecionado para uma nota nova.
    pub fn extract_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.reading(cx) {
            return;
        }
        let (Some(extraction), Some(source), Some(fs)) =
            (self.extraction(cx), self.active_path(), self.fs(cx))
        else {
            let message = t("extract.no_selection");
            return window.push_notification(Notification::warning(message), cx);
        };
        let folder = source.parent();
        let initial = fs.free_name(folder.as_ref(), &suggested_name(&extraction.text), ".md");
        let embed = Rc::new(Cell::new(false));
        let extra = (t("extract.embed"), embed.clone());
        let accept: Accept =
            Rc::new(move |this, name, window, cx| this.extract_to(name, embed.get(), window, cx));
        let title = t("extract.title");
        self.prompt_name(
            title,
            initial,
            t("dialog.create"),
            Some(extra),
            accept,
            window,
            cx,
        );
    }

    fn reading(&self, cx: &App) -> bool {
        self.active_editor(cx)
            .is_some_and(|editor| editor.read(cx).mode() == EditorMode::Reading)
    }

    /// A seleção da nota ativa; o frontmatter só fica de fora quando a seleção
    /// começa no início da nota.
    fn extraction(&self, cx: &App) -> Option<Extraction> {
        let editor = self.active_editor(cx)?;
        let editor = editor.read(cx);
        let range = editor.selection();
        let selected = editor.text().get(range.clone())?;
        let body = if range.start == 0 {
            without_frontmatter(selected)
        } else {
            selected
        };
        (!body.trim().is_empty()).then(|| Extraction {
            range: range.end - body.len()..range.end,
            text: body.to_owned(),
        })
    }

    /// Cria a nota `name` ao lado da origem com a seleção e a troca por um link
    /// (ou embed). `true` quando o diálogo pode fechar.
    pub fn extract_to(
        &mut self,
        name: &str,
        embed: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let (Some(source), Some(view), Some(fs)) = (
            self.active_path(),
            self.active_note().map(|note| note.view.clone()),
            self.fs(cx),
        ) else {
            return true;
        };
        let extraction = match self.extraction(cx) {
            Some(extraction) if !self.reading(cx) => extraction,
            _ => return true,
        };
        let path = match fs.note_path(source.parent().as_ref(), name) {
            Ok(path) => path,
            Err(error) => {
                self.report(error, window, cx);
                return false;
            }
        };
        if !self.create_with(&path, &extraction.text, window, cx) {
            return false;
        }
        let link = {
            let (data, store) = (self.index.read(cx).data(), self.store.read(cx));
            link_to(&data, store.config(), &source, &path, None, None)
        };
        let link = if embed { format!("!{link}") } else { link };
        view.update(cx, |view, cx| {
            view.editor()
                .update(cx, |editor, cx| editor.select(extraction.range, cx));
            view.insert(&link, window, cx)
        });
        window.push_notification(Notification::info(t("extract.created")), cx);
        true
    }
}

/// O que o diálogo de mesclar diz: as chaves do frontmatter que se perdem e o
/// destino do texto.
fn merge_description(from: &VaultPath, into: &VaultPath, text: &str) -> String {
    let keys: Vec<String> = frontmatter::properties(text)
        .unwrap_or_default()
        .into_iter()
        .map(|property| property.key)
        .collect();
    let (from, into) = (from.stem(), into.stem());
    let trash = tf("merge.trash", &[("from", from), ("to", into)]);
    if keys.is_empty() {
        return trash.to_string();
    }
    let lost = tf("merge.lost", &[("from", from), ("keys", &keys.join(", "))]);
    format!("{lost}\n\n{trash}")
}

/// `into` com o corpo de `from` no fim, separado por uma linha em branco.
fn appended(into: &str, body: &str) -> String {
    match (into.trim_end(), body.trim()) {
        (head, "") => format!("{head}\n"),
        ("", body) => format!("{body}\n"),
        (head, body) => format!("{head}\n\n{body}\n"),
    }
}

impl Workspace {
    /// Pergunta antes de mesclar `from` em `into`.
    pub fn confirm_merge(
        &mut self,
        from: VaultPath,
        into: VaultPath,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(text) = self.fs(cx).and_then(|fs| fs.read(&from).ok()) else {
            return;
        };
        let title = tf("merge.title", &[("from", from.stem()), ("to", into.stem())]);
        let body = merge_description(&from, &into, &text.content);
        let workspace = cx.weak_entity();
        window.open_alert_dialog(cx, move |dialog, _, _| {
            let (workspace, from, into) = (workspace.clone(), from.clone(), into.clone());
            dialog
                .title(title.clone())
                .description(body.clone())
                .button_props(
                    DialogButtonProps::default()
                        .ok_text(t("cmd.note_merge"))
                        .ok_variant(ButtonVariant::Danger)
                        .cancel_text(t("dialog.cancel"))
                        .show_cancel(true),
                )
                .on_ok(move |_, window, cx| {
                    workspace
                        .update(cx, |this, cx| this.merge(&from, &into, window, cx))
                        .ok();
                    true
                })
        });
    }

    /// Leva o texto de `from` para o fim de `into`, reaponta os links e manda
    /// `from` para a lixeira. Antes dela, qualquer falha deixa `from` onde está.
    fn merge(
        &mut self,
        from: &VaultPath,
        into: &VaultPath,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let from_tabs = self.tabs_under(from);
        match self.append_merged(from, into, window, cx) {
            Ok(true) => {}
            Ok(false) => return,
            Err(error) => {
                let message = tf("merge.failed", &[("error", &cause(error))]);
                return self.toast_error(message, window, cx);
            }
        }
        if self.trash_and_forget(from, &from_tabs, window, cx) {
            let into = into.clone();
            cx.defer_in(window, move |this, window, cx| {
                this.open_note(&into, false, window, cx);
            });
        }
    }

    /// Tudo o que vem antes da lixeira. `Ok(false)`: já avisado.
    fn append_merged(
        &mut self,
        from: &VaultPath,
        into: &VaultPath,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<bool, FsError> {
        let fs = self.fs(cx).ok_or(FsError::NotFound)?;
        for id in self
            .tabs_under(from)
            .into_iter()
            .chain(self.tabs_under(into))
        {
            if !self.save_tab(id, window, cx) {
                return Err(FsError::Io);
            }
        }
        self.index.update(cx, |index, cx| index.ensure_current(cx));
        let merge = self.index.read(cx).data().links.merge_edits(from, into);
        let source = fs.read(from)?.content;
        let moved = apply_edits(&source, &merge.body).map_err(|_| FsError::Conflict)?;
        if !self.apply_link_edits(merge.others, window, cx) {
            return Ok(false);
        }
        let body = frontmatter::body(&moved);
        match self.tabs_under(into).first() {
            Some(&id) => {
                let current = match self.tab(id).and_then(|tab| tab.note()) {
                    Some(note) => note.document.text().to_owned(),
                    None => return Err(FsError::NotFound),
                };
                self.replace_text(id, appended(&current, body), cx);
                if !self.save_tab(id, window, cx) {
                    return Err(FsError::Io);
                }
            }
            None => {
                let note = fs.read(into)?;
                let text = appended(&note.content, body);
                fs.write(into, &text, &note.stamp)?;
                self.index
                    .update(cx, |index, cx| index.note_saved(into, &text, cx));
            }
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::{appended, merge_description, suggested_name};
    use scriba_core::vault::VaultPath;

    #[test]
    fn the_merge_dialog_lists_the_lost_keys() {
        let path = |name| VaultPath::new(name).expect("caminho válido");
        let text = "---\ntags: [a]\nstatus: x\n---\ncorpo\n";
        let said = merge_description(&path("A.md"), &path("B.md"), text);
        assert!(said.contains("tags, status"), "{said}");
        let plain = merge_description(&path("A.md"), &path("B.md"), "corpo");
        assert!(!plain.contains("tags"));
    }

    #[test]
    fn the_body_goes_after_a_blank_line() {
        assert_eq!(appended("B\n\n", "\ncorpo\n"), "B\n\ncorpo\n");
        assert_eq!(appended("", "corpo"), "corpo\n");
    }

    #[test]
    fn the_name_comes_from_the_first_line_without_marks() {
        assert_eq!(suggested_name("\n\n## Título: a/b?\ncorpo"), "Título ab");
    }

    #[test]
    fn the_name_is_limited_to_sixty_characters() {
        assert_eq!(suggested_name(&"a".repeat(100)).chars().count(), 60);
    }

    #[test]
    fn an_empty_name_falls_back_to_untitled() {
        assert_eq!(suggested_name("  \n###\n"), crate::i18n::t("note.untitled"));
    }
}
