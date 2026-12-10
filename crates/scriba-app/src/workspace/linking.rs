//! Links no editor (D43): imagens e embeds, clique para navegar e a atualização
//! dos links quando algo é renomeado ou movido (D38).

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::button::ButtonVariant;
use gpui_kit::component::dialog::DialogButtonProps;
use gpui_kit::component::notification::Notification;
use gpui_kit::*;
use scriba_core::links::{LinkKind, NoteEdits, TextEdit, apply_edits};
use scriba_core::vault::{Vault, VaultPath};

use super::Workspace;
use super::index::{IndexData, Scope};
use super::note_view::NoteView;
use super::tabs::{Content, is_under};
use crate::i18n::{t, tf};

/// Extensões que um wikilink pode citar sem querer dizer uma nota.
const ATTACHMENTS: [&str; 17] = [
    "png", "jpg", "jpeg", "gif", "svg", "webp", "bmp", "avif", "pdf", "mp3", "m4a", "wav", "ogg",
    "mp4", "webm", "mov", "canvas",
];

/// Para onde um link escrito aponta.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Destination {
    /// Endereço fora do vault (`https:`, `mailto:`...).
    External(String),
    /// Arquivo (vazio é a própria nota) e trecho: título ou `^bloco`.
    Internal {
        file: String,
        fragment: Option<String>,
    },
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let hex = |at: usize| bytes.get(at).and_then(|&b| char::from(b).to_digit(16));
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        match (bytes[at], hex(at + 1), hex(at + 2)) {
            (b'%', Some(high), Some(low)) => {
                decoded.push((high * 16 + low) as u8);
                at += 3;
            }
            (byte, ..) => {
                decoded.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8(decoded).unwrap_or_else(|_| text.to_owned())
}

/// Se começa com um esquema de URL. Uma letra só é unidade do Windows.
fn has_scheme(text: &str) -> bool {
    text.split_once(':').is_some_and(|(scheme, _)| {
        scheme.len() > 1
            && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c))
    })
}

pub(crate) fn destination(target: &str, wiki: bool) -> Destination {
    let target = if wiki {
        // `[[nota|apelido]]`; em tabelas a barra vem escapada.
        let name = target.split('|').next().unwrap_or("");
        name.trim_end_matches('\\').trim().to_owned()
    } else {
        let raw = target.trim().trim_start_matches('<').trim_end_matches('>');
        if has_scheme(raw) {
            return Destination::External(raw.to_owned());
        }
        percent_decode(raw)
    };
    let (file, fragment) = match target.split_once('#') {
        Some((file, fragment)) => (file, Some(fragment.trim().to_owned())),
        None => (target.as_str(), None),
    };
    Destination::Internal {
        file: file.trim().to_owned(),
        fragment: fragment.filter(|fragment| !fragment.is_empty()),
    }
}

/// Texto de um título sem os `#`.
pub(crate) fn heading(line: &str) -> Option<(usize, &str)> {
    let text = line.trim_start_matches(' ');
    let level = text.len() - text.trim_start_matches('#').len();
    let rest = &text[level..];
    ((1..=6).contains(&level) && rest.starts_with([' ', '\t']))
        .then(|| (level, rest.trim().trim_end_matches('#').trim_end()))
}

/// Onde fica o trecho `fragment` em `content`: do título até o próximo do mesmo
/// nível, ou a linha marcada com `^bloco`.
pub(crate) fn section(content: &str, fragment: &str) -> Option<std::ops::Range<usize>> {
    let block = fragment.starts_with('^');
    // `[[nota#A#B]]` aponta para o último.
    let wanted = fragment
        .rsplit('#')
        .next()
        .unwrap_or(fragment)
        .to_lowercase();
    let mut at = 0;
    let mut found: Option<(usize, usize)> = None;
    let mut fenced = false;
    for line in content.split_inclusive('\n') {
        let start = at;
        at += line.len();
        let text = line.trim_end_matches(['\n', '\r']);
        if text.trim_start().starts_with("```") || text.trim_start().starts_with("~~~") {
            fenced = !fenced;
        }
        if fenced {
            continue;
        }
        if block {
            if text.to_lowercase().split_whitespace().next_back() == Some(wanted.as_str()) {
                return Some(start..start + text.len());
            }
            continue;
        }
        let Some((level, title)) = heading(text) else {
            continue;
        };
        match found {
            None if title.to_lowercase() == wanted => found = Some((start, level)),
            Some((from, depth)) if level <= depth => return Some(from..start),
            _ => {}
        }
    }
    found.map(|(from, _)| from..content.len())
}

/// O corpo da nota, sem o frontmatter.
fn without_frontmatter(content: &str) -> &str {
    let mut lines = content.split_inclusive('\n');
    if lines.next().map(str::trim_end) != Some("---") {
        return content;
    }
    let mut at = content.find('\n').map_or(content.len(), |end| end + 1);
    for line in lines {
        at += line.len();
        if matches!(line.trim_end(), "---" | "...") {
            return &content[at..];
        }
    }
    content
}

/// Liga os resolvedores de imagem e de embed da nota. `location` acompanha a
/// nota quando ela muda de lugar.
pub(crate) fn install_resolvers(
    view: &Entity<NoteView>,
    data: Rc<RefCell<IndexData>>,
    vault: Vault,
    location: Rc<RefCell<VaultPath>>,
    cx: &mut App,
) {
    let editor = view.read(cx).editor().clone();
    editor.update(cx, |editor, cx| {
        let (images, root) = (data.clone(), vault.root().to_owned());
        let current = location.clone();
        editor.set_image_resolver(move |target| {
            let found = images.borrow().resolve_any(&current.borrow(), target)?;
            let mut full = root.clone();
            full.extend(found.as_str().split('/'));
            Some(full)
        });
        editor.set_embed_resolver(move |target| {
            let Destination::Internal { file, fragment } = destination(target, true) else {
                return None;
            };
            let data = data.borrow();
            let found = if file.is_empty() {
                location.borrow().clone()
            } else {
                data.resolve_any(&location.borrow(), &file)?
            };
            if !found.is_note() {
                return None;
            }
            let content = data.embedded(&vault, &found)?;
            let shown = match fragment {
                Some(fragment) => &content[section(&content, &fragment)?],
                None => without_frontmatter(&content),
            };
            Some(shown.to_owned())
        });
        cx.notify();
    });
}

/// Onde um link para `file`, escrito em `source`, criaria a nota. `None` para
/// um anexo ou um nome que não pode ser de arquivo.
fn missing_path(source: &VaultPath, file: &str, wiki: bool) -> Option<VaultPath> {
    let extension = file.rsplit_once('.').map(|(_, e)| e.to_lowercase());
    if extension
        .as_deref()
        .is_some_and(|e| ATTACHMENTS.contains(&e))
    {
        return None;
    }
    // Um link Markdown é relativo à nota; um wikilink, à raiz.
    let folder = source.parent().filter(|_| !wiki);
    let name = if file.to_lowercase().ends_with(".md") {
        file.to_owned()
    } else {
        format!("{file}.md")
    };
    VaultPath::child(folder.as_ref(), name.trim_start_matches('/')).ok()
}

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
    /// Liga os resolvedores em todas as abas, para o editor perguntar de novo.
    pub(crate) fn refresh_resolvers(&mut self, cx: &mut Context<Self>) {
        let Some(fs) = self.fs(cx) else { return };
        let data = self.index.read(cx).shared();
        let notes: Vec<_> = self
            .panes
            .iter()
            .filter_map(|tab| tab.note())
            .map(|note| (note.view.clone(), note.location.clone()))
            .collect();
        for (view, location) in notes {
            // Esquece o que o editor guardou, inclusive imagens já carregadas.
            let editor = view.read(cx).editor().clone();
            editor.update(cx, |editor, cx| editor.invalidate_resources(cx));
            install_resolvers(&view, data.clone(), fs.vault().clone(), location, cx);
        }
    }

    /// Um link clicado na nota da aba `id`. Com `new_tab`, abre ao lado das
    /// outras abas; sem, no lugar da atual.
    pub(crate) fn follow_link(
        &mut self,
        id: u64,
        target: &str,
        wiki: bool,
        new_tab: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (file, fragment) = match destination(target, wiki) {
            Destination::External(url) => {
                let allowed = ["http:", "https:", "mailto:"];
                let lower = url.to_lowercase();
                if allowed.iter().any(|scheme| lower.starts_with(scheme)) {
                    cx.open_url(&url);
                } else {
                    let message = tf("link.unsupported", &[("url", &url)]);
                    self.toast_error(message, window, cx);
                }
                return;
            }
            Destination::Internal { file, fragment } => (file, fragment),
        };
        let Some(source) = self
            .tab(id)
            .and_then(|tab| tab.note())
            .map(|note| note.path.clone())
        else {
            return;
        };
        if file.is_empty() {
            if let Some(fragment) = fragment {
                self.reveal_fragment(&fragment, window, cx);
            }
            return;
        }
        let index = self.index.read(cx);
        if !index.is_ready() {
            let message = t("link.indexing");
            window.push_notification(Notification::info(message), cx);
            return;
        }
        let kind = if wiki {
            LinkKind::Wiki
        } else {
            LinkKind::Markdown
        };
        let found = index.data().links.resolve(&source, &file, kind);
        match found {
            Some(found) if found.is_note() => {
                self.navigate(found, fragment, new_tab, window, cx);
            }
            Some(found) => {
                if let Some(full) = self.fs(cx).and_then(|fs| fs.absolute(&found).ok()) {
                    cx.open_with_system(&full);
                }
            }
            None => self.offer_to_create(&source, &file, wiki, new_tab, window, cx),
        }
    }

    /// Abre a nota: na aba que já a mostra, numa nova ou no lugar da atual.
    fn navigate(
        &mut self,
        path: VaultPath,
        fragment: Option<String>,
        new_tab: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let open = self
            .panes
            .position(|tab| tab.note().is_some_and(|note| note.path == path));
        let current = self
            .panes
            .active()
            .filter(|tab| matches!(tab.content, Content::Note(_)))
            .map(|tab| tab.id);
        match current {
            Some(current) if !new_tab && open.is_none() => {
                self.with_saved(
                    vec![current],
                    window,
                    cx,
                    Box::new(move |this, window, cx| {
                        this.replace_tab(current, &path, window, cx);
                        if let Some(fragment) = fragment {
                            this.reveal_fragment(&fragment, window, cx);
                        }
                    }),
                );
            }
            _ => {
                self.open_note(&path, false, window, cx);
                if let Some(fragment) = fragment {
                    self.reveal_fragment(&fragment, window, cx);
                }
            }
        }
    }

    /// Abre a nota (ou a mostra, se já aberta) e leva até `range`.
    pub fn open_at(
        &mut self,
        path: &VaultPath,
        range: Option<std::ops::Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_note(path, false, window, cx);
        if let Some(range) = range
            && self.active_path().as_ref() == Some(path)
        {
            self.reveal_in_active(range, window, cx);
        }
    }

    /// Abre a nota na linha `line` (a partir de 1), selecionando `found`.
    pub fn open_line(
        &mut self,
        path: &VaultPath,
        line: usize,
        found: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_note(path, false, window, cx);
        if self.active_path().as_ref() != Some(path) {
            return;
        }
        let Some(text) = self.active_text() else {
            return;
        };
        let mut lines = text.split_inclusive('\n');
        let start: usize = lines
            .by_ref()
            .take(line.saturating_sub(1))
            .map(str::len)
            .sum();
        let content = lines.next().unwrap_or("");
        let range = found
            .and_then(|found| Some((content.find(found)?, found.len())))
            .map_or(start..start, |(at, len)| start + at..start + at + len);
        self.reveal_in_active(range, window, cx);
    }

    /// Seleciona `range` na nota em foco, rola até ele e dá o foco a ela.
    pub fn reveal_in_active(
        &mut self,
        range: std::ops::Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(view) = self.active_note().map(|note| note.view.clone()) else {
            return;
        };
        view.update(cx, |view, cx| view.reveal(range, cx));
        self.focus_active(window, cx);
    }

    /// Leva a nota em foco ao título ou bloco `fragment`.
    fn reveal_fragment(&mut self, fragment: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.active_note().map(|note| note.view.clone()) else {
            return;
        };
        let at = section(&view.read(cx).text(cx), fragment).map(|range| range.start);
        if let Some(at) = at {
            self.reveal_in_active(at..at, window, cx);
        }
    }

    fn offer_to_create(
        &mut self,
        source: &VaultPath,
        file: &str,
        wiki: bool,
        new_tab: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(path) = missing_path(source, file, wiki) else {
            let message = tf("link.missing_file", &[("name", file)]);
            self.toast_error(message, window, cx);
            return;
        };
        let workspace = cx.weak_entity();
        window.open_alert_dialog(cx, move |dialog, _, _| {
            let (workspace, path) = (workspace.clone(), path.clone());
            dialog
                .title(tf("link.create.title", &[("name", path.stem())]))
                .description(tf("link.create.body", &[("path", path.as_str())]))
                .button_props(
                    DialogButtonProps::default()
                        .ok_text(t("dialog.create"))
                        .ok_variant(ButtonVariant::Primary)
                        .cancel_text(t("dialog.cancel"))
                        .show_cancel(true),
                )
                .on_ok(move |_, window, cx| {
                    let (workspace, path) = (workspace.clone(), path.clone());
                    // Depois que o diálogo fechar, para o foco ficar na nota.
                    window.defer(cx, move |window, cx| {
                        workspace
                            .update(cx, |this, cx| {
                                if this.create_with(&path, "", window, cx) {
                                    this.navigate(path, None, new_tab, window, cx);
                                }
                            })
                            .ok();
                    });
                    true
                })
        });
    }

    /// Cria, sem perguntar, a nota que falta para um link de `source` para
    /// `file`, e a abre: o clique num nó inexistente do grafo.
    pub(crate) fn create_missing(
        &mut self,
        source: &VaultPath,
        file: &str,
        wiki: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(path) = missing_path(source, file, wiki) else {
            let message = tf("link.missing_file", &[("name", file)]);
            self.toast_error(message, window, cx);
            return;
        };
        if self.create_with(&path, "", window, cx) {
            self.open_note(&path, false, window, cx);
        }
    }

    /// Cria a nota (e as pastas que faltarem) com `content`.
    pub(crate) fn create_with(
        &mut self,
        path: &VaultPath,
        content: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(fs) = self.fs(cx) else { return false };
        match fs.create_note_at(path, content) {
            Ok(path) => {
                self.refresh_tree(cx);
                self.index.update(cx, |index, cx| {
                    index.note_saved(&path, content, cx);
                });
                true
            }
            Err(error) => {
                self.report(error, window, cx);
                false
            }
        }
    }

    // ----- Renomear e mover -----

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
        self.store
            .update(cx, |store, cx| store.retarget(path, Some(&moved), cx));
        self.retarget_vault_state(path, &moved, cx);
        self.apply_link_edits(edits, window, cx);
        self.refresh_tree(cx);
        self.refresh_resolvers(cx);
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
    fn apply_link_edits(
        &mut self,
        edits: Vec<NoteEdits>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if edits.is_empty() {
            return;
        }
        let Some(fs) = self.fs(cx) else { return };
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

/// Um alvo sem nota e os lugares onde ele é citado.
pub(crate) type Unresolved = (String, Vec<(VaultPath, std::ops::Range<usize>)>);

/// Quantas notas citam algo que não existe, para o painel de backlinks: o alvo
/// escrito e onde aparece.
pub(crate) fn unresolved_targets(data: &IndexData) -> Vec<Unresolved> {
    let mut found: std::collections::BTreeMap<String, (String, Vec<_>)> = Default::default();
    for reference in data.links.unresolved() {
        let target = reference.link.target.trim();
        if target.is_empty() {
            continue;
        }
        found
            .entry(target.to_lowercase())
            .or_insert_with(|| (target.to_owned(), Vec::new()))
            .1
            .push((reference.source.clone(), reference.link.range.clone()));
    }
    found.into_values().collect()
}

#[cfg(test)]
mod tests {
    // Importação explícita: `use super::*` traria o `test` do GPUI.
    use super::{Destination, destination, section, without_frontmatter};

    fn internal(file: &str, fragment: Option<&str>) -> Destination {
        Destination::Internal {
            file: file.into(),
            fragment: fragment.map(str::to_owned),
        }
    }

    #[test]
    fn link_targets_are_split_into_file_and_fragment() {
        assert_eq!(destination("Nota", true), internal("Nota", None));
        assert_eq!(
            destination("a/Nota#Seção|x", true),
            internal("a/Nota", Some("Seção"))
        );
        assert_eq!(destination("Nota\\|apelido", true), internal("Nota", None));
        assert_eq!(destination("#^abc", true), internal("", Some("^abc")));
        assert_eq!(
            destination("a%20b.md#c", false),
            internal("a b.md", Some("c"))
        );
        assert_eq!(destination("<a b.md>", false), internal("a b.md", None));
        assert_eq!(
            destination("https://x.org/#y", false),
            Destination::External("https://x.org/#y".into())
        );
        assert_eq!(destination("C:\\x.md", false), internal("C:\\x.md", None));
    }

    #[test]
    fn a_fragment_finds_its_section_or_block() {
        let text = "# A\num\n## B\ndois ^id\n```\n# não\n```\n# C\n";
        assert_eq!(
            &text[section(text, "b").unwrap()],
            "## B\ndois ^id\n```\n# não\n```\n"
        );
        assert_eq!(
            &text[section(text, "A#B").unwrap()].lines().next(),
            &Some("## B")
        );
        assert_eq!(&text[section(text, "^id").unwrap()], "dois ^id");
        assert_eq!(section(text, "não"), None);
    }

    #[test]
    fn embeds_leave_the_frontmatter_out() {
        assert_eq!(without_frontmatter("---\r\na: 1\r\n---\r\ncorpo"), "corpo");
        assert_eq!(without_frontmatter("---\nsem fim"), "---\nsem fim");
        assert_eq!(without_frontmatter("texto"), "texto");
    }
}
