//! Links no editor (D43): imagens e embeds, clique para navegar e a atualização
//! dos links quando algo é renomeado ou movido (D38).

use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::button::ButtonVariant;
use gpui_kit::component::dialog::DialogButtonProps;
use gpui_kit::component::notification::Notification;
use gpui_kit::*;
use scriba_core::links::{
    CompletionContext, CompletionKind, LinkKind, block_range, section, suggest_headings,
    suggest_notes, without_frontmatter, write_new_link,
};
use scriba_core::vault::{ExcludedFolders, Vault, VaultPath};

use super::Workspace;
use super::block_complete::{BlockRequests, block_items};
use super::index::IndexData;
use super::link_target::{Destination, destination};
use super::store::{VaultConfig, VaultStore};
use super::tabs::Content;
use crate::editor::{CompletionItem, EmbedSource, MarkdownEditor};
use crate::i18n::{t, tf};

/// Extensões que um wikilink pode citar sem querer dizer uma nota.
const ATTACHMENTS: [&str; 17] = [
    "png", "jpg", "jpeg", "gif", "svg", "webp", "bmp", "avif", "pdf", "mp3", "m4a", "wav", "ogg",
    "mp4", "webm", "mov", "canvas",
];

/// Liga os resolvedores de imagem e de embed da nota. `location` acompanha a
/// nota quando ela muda de lugar.
pub(crate) fn install_resolvers(
    editor: &Entity<MarkdownEditor>,
    data: Rc<RefCell<IndexData>>,
    vault: Vault,
    location: Rc<RefCell<VaultPath>>,
    (store, requests): (Entity<VaultStore>, BlockRequests),
    ready: bool,
    cx: &mut App,
) {
    editor.update(cx, |editor, cx| {
        let (images, root) = (data.clone(), vault.root().to_owned());
        let current = location.clone();
        editor.set_link_resolver(link_resolver(data.clone(), location.clone(), ready));
        editor.set_completion_provider(completer(data.clone(), location.clone(), store, requests));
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
            Some(EmbedSource {
                text: shown.to_owned(),
                origin: Some(found),
            })
        });
        cx.notify();
    });
}

/// O texto de um link de `from` para `to`, no formato e no estilo do vault.
pub(crate) fn link_to(
    data: &IndexData,
    config: &VaultConfig,
    from: &VaultPath,
    to: &VaultPath,
    fragment: Option<&str>,
    alias: Option<&str>,
) -> String {
    let (format, style) = (config.link_format, config.link_style);
    data.links
        .link_text(from, to, fragment, alias, format, style)
}

/// As sugestões de `[[`, `[[nota#` e `[[nota#^`: notas (menos as de pastas
/// excluídas, como no quick switcher), títulos e blocos.
fn completer(
    data: Rc<RefCell<IndexData>>,
    location: Rc<RefCell<VaultPath>>,
    store: Entity<VaultStore>,
    requests: BlockRequests,
) -> impl Fn(&CompletionContext, &App) -> Vec<CompletionItem> {
    move |context, cx| {
        let (data, from) = (data.borrow(), location.borrow());
        let config = store.read(cx).config();
        match &context.kind {
            CompletionKind::Note => note_items(&data, config, &from, &context.query),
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
) -> Vec<CompletionItem> {
    let excluded = ExcludedFolders::new(&config.excluded_folders);
    let notes = data.files().filter(|path| !excluded.contains(path));
    let found = suggest_notes(&data.links, notes, query, 50);
    let mut items: Vec<_> = found
        .iter()
        .map(|found| {
            let alias = found.alias.as_deref();
            CompletionItem {
                label: alias.unwrap_or_else(|| found.path.stem()).to_owned().into(),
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

/// Se um link leva a algum lugar. URLs, `#fragmentos` e anexos contam como
/// resolvidos, e tudo conta enquanto o índice não está pronto, para nada
/// piscar como quebrado na abertura.
fn link_resolver(
    data: Rc<RefCell<IndexData>>,
    location: Rc<RefCell<VaultPath>>,
    ready: bool,
) -> impl Fn(&str, bool, Option<&VaultPath>) -> bool {
    move |target, wiki, origin| {
        let Destination::Internal { file, fragment } = destination(target, wiki) else {
            return true;
        };
        let opened = location.borrow();
        let source = origin.unwrap_or(&opened);
        if !ready || file.is_empty() || missing_path(source, &file, wiki).is_none() {
            return true;
        }
        let kind = if wiki {
            LinkKind::Wiki
        } else {
            LinkKind::Markdown
        };
        let data = data.borrow();
        let Some(found) = data.links.resolve(source, &file, kind) else {
            return false;
        };
        // Só `^id` é conferido; um título inexistente continua valendo.
        let id = fragment.as_deref().and_then(|f| f.strip_prefix('^'));
        let content = data.search.content(&found);
        id.is_none_or(|id| content.is_none_or(|text| block_range(text, id).is_some()))
    }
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

impl Workspace {
    /// Liga os resolvedores em todas as abas, para o editor perguntar de novo.
    pub(crate) fn refresh_resolvers(&mut self, cx: &mut Context<Self>) {
        let Some(fs) = self.fs(cx) else { return };
        let data = self.index.read(cx).shared();
        let ready = self.index.read(cx).is_ready();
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
            let vault = fs.vault().clone();
            let deps = (self.store.clone(), self.block_requests.clone());
            install_resolvers(&editor, data.clone(), vault, location, deps, ready, cx);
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
    pub(super) fn navigate(
        &mut self,
        path: VaultPath,
        fragment: Option<String>,
        new_tab: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let from = self.leaving(cx);
        let new_tab = new_tab || self.active_tab_pinned();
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
                        this.record_visit(from, &path, cx);
                        if let Some(fragment) = fragment {
                            this.reveal_fragment(&fragment, window, cx);
                        }
                    }),
                );
            }
            _ => {
                self.open_note(&path, false, window, cx);
                self.record_visit(from, &path, cx);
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
        self.go_to_note(path, false, window, cx);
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
        self.go_to_note(path, false, window, cx);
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
        let Some(range) = section(&view.read(cx).text(cx), fragment) else {
            return;
        };
        self.reveal_in_active(range.start..range.start, window, cx);
        let editor = view.read(cx).editor().clone();
        editor.update(cx, |editor, cx| editor.flash(range, cx));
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

    /// Troca a menção `text` em `range` de `source` por um link para `target`,
    /// com o texto original como apelido quando difere do nome da nota.
    pub(crate) fn link_mention(
        &mut self,
        source: &VaultPath,
        range: std::ops::Range<usize>,
        text: &str,
        target: &VaultPath,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let alias = (text != target.stem()).then_some(text);
        let link = {
            let (data, store) = (self.index.read(cx).data(), self.store.read(cx));
            link_to(&data, store.config(), source, target, None, alias)
        };
        let stale = std::cell::Cell::new(false);
        let result = self.edit_note(
            source,
            |note| match note.get(range.clone()) {
                Some(found) if found == text => {
                    format!("{}{link}{}", &note[..range.start], &note[range.end..])
                }
                _ => {
                    stale.set(true);
                    note.to_owned()
                }
            },
            window,
            cx,
        );
        match result {
            _ if stale.get() => self.toast_error(t("backlinks.mentions.changed"), window, cx),
            Err(error) => self.report(error, window, cx),
            Ok(()) => {}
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
