//! Refatorações que movem texto entre notas.

use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::notification::Notification;
use gpui_kit::*;
use scriba_core::links::without_frontmatter;
use scriba_core::vault::is_forbidden_name_char;

use super::Workspace;
use super::dialogs::Accept;
use super::linking::link_to;
use crate::editor::EditorMode;
use crate::i18n::t;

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

#[cfg(test)]
mod tests {
    use super::suggested_name;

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
