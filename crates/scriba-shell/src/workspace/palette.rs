//! Paleta de comandos e abertura rápida de notas pelo nome.

use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::{ActiveTheme as _, WindowExt as _};
use gpui_kit::*;
use scriba_core::links::{LinkStyle, is_openable_url};
use scriba_core::search::match_files;
use scriba_core::vault::{ExcludedFolders, VaultPath};

use super::Workspace;
use crate::app::{self, update_settings, zoomed};
use crate::commands::display_keys;
use crate::commands::shell::{self, Commands};
use crate::i18n::t;
use crate::settings::PaletteMemory;
use crate::theme::metrics::{PALETTE_MARGIN, PALETTE_TOP, PALETTE_WIDTH, RADIUS_XL};

/// Quantas notas a abertura rápida mostra.
const NOTE_LIMIT: usize = 50;

/// Contexto de teclado da paleta, para atalhos que só valem nela.
const CONTEXT: &str = "ScribaPalette";

actions!(
    scriba_palette,
    [
        TogglePin,
        SelectPrevious,
        SelectNext,
        ConfirmSelected,
        Dismiss
    ]
);

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-shift-enter", TogglePin, Some(CONTEXT)),
        KeyBinding::new("up", SelectPrevious, Some(CONTEXT)),
        KeyBinding::new("down", SelectNext, Some(CONTEXT)),
        KeyBinding::new("enter", ConfirmSelected, Some(CONTEXT)),
        KeyBinding::new("escape", Dismiss, Some(CONTEXT)),
    ]);
}

/// Uma seção da lista: o título (se houver) e as entradas.
type Section = (Option<SharedString>, Vec<Entry>);

#[derive(Clone)]
enum Entry {
    Command {
        id: &'static str,
        title: SharedString,
        keys: Option<SharedString>,
    },
    /// A nota e os trechos do caminho que a busca casou.
    Note(VaultPath, Vec<Range<usize>>),
    /// A nota que a busca pede e ainda não existe.
    Create(VaultPath),
    /// Um arquivo de uma [`FilePick`].
    File(VaultPath),
    /// Um endereço digitado, para [`Pick::Link`].
    Url(String),
    /// Tirar o link, em [`Pick::Link`].
    Unlink,
    /// Destino de `note.move`; `None` é a raiz do vault.
    Folder(Option<VaultPath>, SharedString),
    Workspace(String),
}

impl Entry {
    fn command_id(&self) -> Option<&'static str> {
        match self {
            Entry::Command { id, .. } => Some(id),
            _ => None,
        }
    }
}

/// O que escolher uma nota faz.
#[derive(Clone)]
enum Pick {
    Open,
    /// Mesclar esta nota na escolhida; a lista não traz a própria nota.
    MergeFrom(VaultPath),
    /// Ligar algo de `from` a outra nota ou a um endereço; `linked` se já há link.
    Link {
        from: VaultPath,
        linked: bool,
        run: LinkRun,
    },
}

/// Recebe o link escolhido, ou `None` para tirar o que há.
pub type LinkRun = Rc<dyn Fn(Option<String>, &mut Window, &mut App)>;

/// Uma lista de arquivos para escolher um, com o que fazer com o escolhido.
pub struct FilePick {
    pub files: Vec<VaultPath>,
    /// Chaves de tradução do campo vazio e da lista sem resultados.
    pub placeholder: &'static str,
    pub empty: &'static str,
    pub run: fn(&mut Workspace, &VaultPath, &mut Window, &mut Context<Workspace>),
}

/// O que escolher um workspace faz.
#[derive(Clone, Copy)]
pub enum WorkspaceAction {
    Load,
    Delete,
}

enum Source {
    Commands(Vec<Entry>),
    Notes(Vec<VaultPath>, Pick),
    Files(FilePick),
    /// Só `Entry::Folder`, no mesmo critério de busca dos comandos.
    Folders(Vec<Entry>),
    /// Só `Entry::Workspace`, no mesmo critério de busca dos comandos.
    Workspaces(Vec<Entry>, WorkspaceAction),
}

/// O que se escolhe num link além de uma nota: o endereço digitado, ou tirar o
/// que há.
fn link_entries(query: &str, pick: &Pick) -> Vec<Entry> {
    let Pick::Link { linked, .. } = pick else {
        return Vec::new();
    };
    let url = query.trim();
    if is_openable_url(url) {
        vec![Entry::Url(url.to_owned())]
    } else if *linked && url.is_empty() {
        vec![Entry::Unlink]
    } else {
        Vec::new()
    }
}

/// As notas que `pick` deixa escolher.
fn pickable(mut notes: Vec<VaultPath>, pick: &Pick) -> Vec<VaultPath> {
    if let Pick::MergeFrom(from) | Pick::Link { from, .. } = pick {
        notes.retain(|note| note != from);
    }
    notes
}

struct Palette {
    query: Entity<InputState>,
    workspace: WeakEntity<Workspace>,
    source: Source,
    shown: Vec<Section>,
    /// A linha em destaque, contada em todas as seções.
    selected: usize,
    scroll: ScrollHandle,
    /// A linha em destaque mudou pelo teclado e deve aparecer na lista.
    reveal: bool,
    /// A linha sob o mouse, que mostra o alfinete para fixar.
    hovered: Option<usize>,
    /// O texto de ajuda do campo vazio, desenhado à parte do campo.
    placeholder: SharedString,
    _query: Subscription,
}

impl Palette {
    /// Comandos sem busca: fixados, recentes e o resto, em seções.
    fn grouped(all: &[Entry], memory: &PaletteMemory) -> Vec<Section> {
        let id = |entry: &Entry| entry.command_id().unwrap_or("");
        let ids: Vec<&str> = all.iter().map(id).collect();
        let (pinned, recent, rest) = memory.empty_query_order(&ids);
        let entries = |ids: Vec<&str>| -> Vec<Entry> {
            ids.iter()
                .filter_map(|wanted| all.iter().find(|entry| id(entry) == *wanted).cloned())
                .collect()
        };
        [
            ("palette.pinned", entries(pinned)),
            ("palette.recent", entries(recent)),
            ("palette.commands", entries(rest)),
        ]
        .into_iter()
        .filter(|(_, entries)| !entries.is_empty())
        .map(|(heading, entries)| (Some(t(heading)), entries))
        .collect()
    }

    fn filter(&mut self, query: &str, cx: &App) {
        self.shown = match &self.source {
            Source::Commands(all) if query.is_empty() => {
                Self::grouped(all, &app::settings(cx).palette)
            }
            Source::Commands(all) | Source::Folders(all) | Source::Workspaces(all, _) => {
                vec![(None, ranked(query, all))]
            }
            // "Criar" fica numa seção só sua, fora da lista que rola.
            Source::Notes(files, pick) => vec![
                (None, link_entries(query, pick)),
                (
                    Some(t("quickopen.notes")),
                    matched_notes(query, files, NOTE_LIMIT)
                        .into_iter()
                        .map(|found| Entry::Note(found.path, found.matches))
                        .collect(),
                ),
                (
                    None,
                    missing_note(query, files)
                        .filter(|_| matches!(pick, Pick::Open))
                        .map(Entry::Create)
                        .into_iter()
                        .collect(),
                ),
            ],
            Source::Files(pick) => vec![(
                None,
                match_files(query, &pick.files, NOTE_LIMIT)
                    .into_iter()
                    .map(|found| Entry::File(found.path))
                    .collect(),
            )],
        };
        self.shown.retain(|(_, entries)| !entries.is_empty());
        self.selected = self.selected.min(self.len().saturating_sub(1));
    }

    /// Filtra de novo pela busca do campo; `from_top` volta o destaque à primeira linha.
    fn refilter(&mut self, from_top: bool, cx: &mut Context<Self>) {
        if from_top {
            self.selected = 0;
        }
        let query = self.query.read(cx).value();
        self.filter(&query, cx);
        self.reveal = true;
        cx.notify();
    }

    fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.shown.iter().flat_map(|(_, entries)| entries)
    }

    fn len(&self) -> usize {
        self.entries().count()
    }

    fn entry_at(&self, index: usize) -> Option<Entry> {
        self.entries().nth(index).cloned()
    }

    fn select(&mut self, index: usize, reveal: bool, cx: &mut Context<Self>) {
        if index < self.len() && index != self.selected {
            self.selected = index;
            self.reveal = reveal;
            cx.notify();
        }
    }

    /// Anda `step` linhas, dando a volta nas pontas.
    fn select_by(&mut self, step: isize, cx: &mut Context<Self>) {
        let len = self.len() as isize;
        if len > 0 {
            let next = (self.selected as isize + step).rem_euclid(len);
            self.select(next as usize, true, cx);
        }
    }

    /// Esc limpa a busca e só depois fecha a paleta.
    fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.query.read(cx).value().is_empty() {
            cx.propagate();
            return;
        }
        self.query
            .update(cx, |query, cx| query.set_value("", window, cx));
        self.refilter(true, cx);
    }

    fn pin_selected(&mut self, cx: &mut Context<Self>) {
        let id = self
            .entry_at(self.selected)
            .and_then(|entry| entry.command_id());
        if let Some(id) = id {
            self.toggle_pin(id, cx);
        }
    }

    /// Fixa ou desafixa um comando, sem fechar a paleta; o destaque segue o
    /// comando para a seção nova.
    fn toggle_pin(&mut self, id: &'static str, cx: &mut Context<Self>) {
        update_settings(cx, |settings| settings.palette.toggle_pin(id));
        self.refilter(false, cx);
        if let Some(index) = command_index(&self.shown, id) {
            self.selected = index;
        }
    }

    fn confirm(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = self.entry_at(index) else {
            return;
        };
        if let Some(id) = entry.command_id() {
            update_settings(cx, |settings| settings.palette.remember(id));
        }
        let workspace = self.workspace.clone();
        let workspace_action = match &self.source {
            Source::Workspaces(_, action) => Some(*action),
            _ => None,
        };
        let pick = match &self.source {
            Source::Notes(_, pick) => Some(pick.clone()),
            _ => None,
        };
        let run_file = match &self.source {
            Source::Files(pick) => Some(pick.run),
            _ => None,
        };
        window.close_dialog(cx);
        // Depois do fechamento, que devolve o foco a quem o tinha.
        window.defer(cx, move |window, cx| {
            workspace
                .update(cx, |this, cx| match entry {
                    Entry::Command { id, .. } => shell::run(this, id, window, cx),
                    Entry::Note(path, _) => match pick {
                        Some(Pick::MergeFrom(from)) => this.confirm_merge(from, path, window, cx),
                        Some(Pick::Link { from, run, .. }) => {
                            let link = this.wiki_link(&from, &path, cx);
                            run(Some(link), window, cx);
                        }
                        _ => this.go_to_note(&path, false, window, cx),
                    },
                    Entry::Url(url) => {
                        if let Some(Pick::Link { run, .. }) = pick {
                            run(Some(url), window, cx);
                        }
                    }
                    Entry::Unlink => {
                        if let Some(Pick::Link { run, .. }) = pick {
                            run(None, window, cx);
                        }
                    }
                    Entry::Create(path) => {
                        if this.create_with(&path, "", window, cx) {
                            this.open_note(&path, false, window, cx);
                        }
                    }
                    Entry::File(path) => {
                        if let Some(run) = run_file {
                            run(this, &path, window, cx);
                        }
                    }
                    Entry::Workspace(name) => match workspace_action {
                        Some(WorkspaceAction::Delete) => this.delete_workspace(&name, cx),
                        _ => this.load_workspace(name, window, cx),
                    },
                    Entry::Folder(folder, _) => {
                        if let Some(note) = this.active_path() {
                            this.move_into(&note, folder.as_ref(), window, cx);
                        }
                    }
                })
                .ok();
        });
    }
}

impl Workspace {
    pub fn open_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // No avulso, o que não existe nele nem aparece.
        let standalone = self.vault.read(cx).mode.is_standalone();
        let commands = cx.global::<Commands>();
        // Os da vista de um plugin só servem com ela em foco.
        let focused = window.context_stack();
        let entries = commands
            .registry
            .iter()
            .filter(|command| command.id != "palette.open")
            .filter(|command| {
                let mut stack = focused.iter();
                command
                    .context
                    .is_none_or(|name| stack.any(|one| one.contains(name)))
            })
            .filter(|command| !standalone || command.standalone)
            .map(|command| Entry::Command {
                id: command.id,
                title: t(command.title_key),
                keys: commands
                    .keymap
                    .keys_for(command.id)
                    .map(|keys| display_keys(keys).into()),
            })
            .collect();
        self.show_palette(Source::Commands(entries), window, cx);
    }

    pub fn open_quick_open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.fs(cx).is_none() {
            return self.pick_vault(window, cx);
        }
        let notes = self.recent_notes(cx);
        self.show_palette(Source::Notes(notes, Pick::Open), window, cx);
    }

    /// As notas fora das pastas excluídas, da modificada por último à mais
    /// antiga, pelas datas que o índice guarda; no empate, a ordem da árvore.
    fn recent_notes(&self, cx: &App) -> Vec<VaultPath> {
        let excluded = ExcludedFolders::new(&self.store.read(cx).config().excluded_folders);
        let data = self.index.read(cx).data();
        let mut notes: Vec<_> = self
            .vault
            .read(cx)
            .notes()
            .into_iter()
            .filter(|note| !excluded.contains(note))
            .map(|note| (data.meta(&note).and_then(|meta| meta.modified()), note))
            .collect();
        notes.sort_by_key(|(modified, _)| std::cmp::Reverse(*modified));
        notes.into_iter().map(|(_, note)| note).collect()
    }

    /// Escolher a nota ou o endereço de um link escrito em `from`; `linked` se
    /// já há um, que pode ser tirado.
    pub fn pick_link(
        &mut self,
        from: VaultPath,
        linked: bool,
        run: LinkRun,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let pick = Pick::Link { from, linked, run };
        let notes = pickable(self.recent_notes(cx), &pick);
        self.show_palette(Source::Notes(notes, pick), window, cx);
    }

    /// O `[[link]]` de `from` para `to`: wikilink seja qual for o estilo do
    /// vault, que é o que os desenhos guardam.
    fn wiki_link(&self, from: &VaultPath, to: &VaultPath, cx: &App) -> String {
        let format = self.store.read(cx).config().link_format;
        let links = &self.index.read(cx).data().links;
        links.link_text(from, to, None, None, format, LinkStyle::Wiki)
    }

    /// Escolher a nota que recebe o texto da nota em foco.
    pub fn open_merge(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(current) = self.active_path() else {
            return;
        };
        let notes = pickable(self.recent_notes(cx), &Pick::MergeFrom(current.clone()));
        self.show_palette(Source::Notes(notes, Pick::MergeFrom(current)), window, cx);
    }

    /// Escolher um arquivo de uma lista dada por quem chama.
    pub fn pick_file(&mut self, pick: FilePick, window: &mut Window, cx: &mut Context<Self>) {
        self.show_palette(Source::Files(pick), window, cx);
    }

    /// Escolher a pasta para onde levar a nota em foco (a raiz inclusive).
    pub fn open_move_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.active_note().is_none() {
            return;
        }
        let root = Entry::Folder(None, t("move.root"));
        let folders = self.vault.read(cx).folders().into_iter().map(|folder| {
            let label = folder.as_str().to_owned().into();
            Entry::Folder(Some(folder), label)
        });
        let all = std::iter::once(root).chain(folders).collect();
        self.show_palette(Source::Folders(all), window, cx);
    }

    /// Escolher um dos workspaces guardados para trocar ou apagar.
    pub fn open_workspaces(
        &mut self,
        action: WorkspaceAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.has_workspaces(cx) {
            return;
        }
        let names = self.store.read(cx).workspaces().keys().cloned();
        let all = names.map(Entry::Workspace).collect();
        self.show_palette(Source::Workspaces(all, action), window, cx);
    }

    fn show_palette(&mut self, source: Source, window: &mut Window, cx: &mut Context<Self>) {
        let placeholder = match source {
            Source::Commands(_) => "palette.placeholder",
            Source::Notes(_, Pick::Open) => "quickopen.placeholder",
            Source::Notes(_, Pick::MergeFrom(_)) => "merge.placeholder",
            Source::Notes(_, Pick::Link { .. }) => "link.pick.placeholder",
            Source::Files(ref pick) => pick.placeholder,
            Source::Folders(_) => "move.placeholder",
            Source::Workspaces(..) => "workspace.placeholder",
        };
        let query = cx.new(|cx| InputState::new(window, cx));
        let workspace = cx.weak_entity();
        let palette = cx.new(|cx| {
            let _query = cx.subscribe(&query, |this: &mut Palette, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    this.refilter(true, cx);
                }
            });
            let mut palette = Palette {
                query: query.clone(),
                workspace,
                source,
                shown: Vec::new(),
                selected: 0,
                scroll: ScrollHandle::new(),
                reveal: false,
                hovered: None,
                placeholder: t(placeholder),
                _query,
            };
            palette.filter("", cx);
            palette
        });
        let focus_once = Rc::new(Cell::new(true));
        window.open_dialog(cx, move |dialog, window, cx| {
            if focus_once.replace(false) {
                let query = query.clone();
                window.defer(cx, move |window, cx| {
                    query.update(cx, |query, cx| query.focus(window, cx));
                });
            }
            let palette = palette.clone();
            let theme = cx.theme();
            dialog
                .close_button(false)
                .margin_top(zoomed(cx, PALETTE_TOP))
                .w(zoomed(cx, PALETTE_WIDTH))
                .max_w(window.viewport_size().width - px(PALETTE_MARGIN))
                .rounded(px(RADIUS_XL))
                .p_0()
                .bg(theme.popover)
                .border_color(theme.input)
                .shadow(crate::theme::popup_shadow(cx))
                .content(move |content, _, _| content.child(palette.clone()))
        });
    }
}

#[path = "palette_rank.rs"]
mod rank;

use rank::{command_index, matched_notes, missing_note, ranked};

#[path = "palette_view.rs"]
mod view;

#[cfg(test)]
#[path = "palette_tests.rs"]
mod tests;
