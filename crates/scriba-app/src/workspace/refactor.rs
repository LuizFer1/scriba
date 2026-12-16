//! Refatorações que movem texto entre notas.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::notification::Notification;
use gpui_kit::*;
use scriba_core::links::without_frontmatter;
use scriba_core::vault::{VaultPath, is_forbidden_name_char};

use super::Workspace;
use super::dialogs::Accept;
use super::linking::link_to;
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

impl Workspace {
    /// Pede o nome e leva o trecho selecionado para uma nota nova.
    pub fn extract_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let selected = self
            .selected_text(cx)
            .filter(|text| !text.trim().is_empty());
        let (Some(selected), Some(source), Some(fs)) = (selected, self.active_path(), self.fs(cx))
        else {
            let message = t("extract.no_selection");
            return window.push_notification(Notification::warning(message), cx);
        };
        let folder = source.parent();
        let initial = fs.free_name(folder.as_ref(), &suggested_name(&selected), ".md");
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

    fn selected_text(&self, cx: &App) -> Option<String> {
        let editor = self.active_editor(cx)?;
        let editor = editor.read(cx);
        editor.text().get(editor.selection()).map(str::to_owned)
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
        let (Some(source), Some(selected), Some(view)) = (
            self.active_path(),
            self.selected_text(cx),
            self.active_note().map(|note| note.view.clone()),
        ) else {
            return true;
        };
        let name = name.trim();
        let Some(path) = (!name.is_empty())
            .then(|| VaultPath::child(source.parent().as_ref(), &format!("{name}.md")).ok())
            .flatten()
        else {
            return false;
        };
        if !self.create_with(&path, without_frontmatter(&selected), window, cx) {
            return false;
        }
        let link = {
            let (data, store) = (self.index.read(cx).data(), self.store.read(cx));
            link_to(&data, store.config(), &source, &path, None, None)
        };
        let link = if embed { format!("!{link}") } else { link };
        view.update(cx, |view, cx| view.insert(&link, window, cx));
        window.push_notification(Notification::info(t("extract.created")), cx);
        true
    }
}
