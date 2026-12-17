//! Paleta de comandos e abertura rápida de notas pelo nome.

use crate::theme::metrics::{PALETTE_MARGIN, PALETTE_WIDTH, RADIUS_XL, TextCaption as _};
use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::command::{Command, CommandGroup, CommandItem, CommandState};
use gpui_kit::component::kbd::Kbd;
use gpui_kit::component::{
    ActiveTheme as _, Icon, IndexPath, Selectable as _, Sizable as _, StyledExt as _,
    WindowExt as _,
};
use gpui_kit::*;
use scriba_core::search::match_files;
use scriba_core::vault::{ExcludedFolders, VaultPath};

use super::Workspace;
use crate::app::{self, update_settings};
use crate::commands::shell::{self, Commands};
use crate::commands::{area_of, display_keys};
use crate::i18n::{t, tf};
use crate::settings::PaletteMemory;

/// Quantas notas a abertura rápida mostra.
const NOTE_LIMIT: usize = 50;

/// Contexto de teclado da paleta, para atalhos que só valem nela.
const CONTEXT: &str = "ScribaPalette";

actions!(scriba_palette, [TogglePin]);

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([KeyBinding::new(
        "ctrl-shift-enter",
        TogglePin,
        Some(CONTEXT),
    )]);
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
    Template(VaultPath),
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
    Templates(Vec<VaultPath>),
    /// Só `Entry::Folder`, no mesmo critério de busca dos comandos.
    Folders(Vec<Entry>),
    /// Só `Entry::Workspace`, no mesmo critério de busca dos comandos.
    Workspaces(Vec<Entry>, WorkspaceAction),
}

/// As notas que `pick` deixa escolher.
fn pickable(mut notes: Vec<VaultPath>, pick: &Pick) -> Vec<VaultPath> {
    if let Pick::MergeFrom(current) = pick {
        notes.retain(|note| note != current);
    }
    notes
}

struct Palette {
    state: Entity<CommandState>,
    workspace: WeakEntity<Workspace>,
    source: Source,
    shown: Vec<Section>,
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
            Source::Notes(files, pick) => vec![(
                None,
                match_files(query, files, NOTE_LIMIT)
                    .into_iter()
                    .map(|found| Entry::Note(found.path, found.matches))
                    .chain(
                        missing_note(query, files)
                            .filter(|_| matches!(pick, Pick::Open))
                            .map(Entry::Create),
                    )
                    .collect(),
            )],
            Source::Templates(files) => vec![(
                None,
                match_files(query, files, NOTE_LIMIT)
                    .into_iter()
                    .map(|found| Entry::Template(found.path))
                    .collect(),
            )],
        };
    }

    fn entry_at(&self, index: IndexPath) -> Option<Entry> {
        self.shown
            .get(index.section)
            .and_then(|(_, entries)| entries.get(index.row))
            .cloned()
    }

    /// Fixa ou desafixa um comando, sem fechar a paleta.
    fn toggle_pin(&mut self, id: &str, cx: &mut Context<Self>) {
        update_settings(cx, |settings| settings.palette.toggle_pin(id));
        let query = self.state.read(cx).query(cx);
        self.filter(&query, cx);
        cx.notify();
    }

    fn pin_selected(&mut self, cx: &mut Context<Self>) {
        let selected = self.state.read(cx).selected_index();
        let id = selected
            .and_then(|index| self.entry_at(index))
            .and_then(|entry| entry.command_id());
        if let Some(id) = id {
            self.toggle_pin(id, cx);
        }
    }

    fn confirm(&mut self, index: IndexPath, window: &mut Window, cx: &mut Context<Self>) {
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
        let merge_from = match &self.source {
            Source::Notes(_, Pick::MergeFrom(from)) => Some(from.clone()),
            _ => None,
        };
        window.close_dialog(cx);
        // Depois do fechamento, que devolve o foco a quem o tinha.
        window.defer(cx, move |window, cx| {
            workspace
                .update(cx, |this, cx| match entry {
                    Entry::Command { id, .. } => shell::run(this, id, window, cx),
                    Entry::Note(path, _) => match merge_from {
                        Some(from) => this.confirm_merge(from, path, window, cx),
                        None => this.go_to_note(&path, false, window, cx),
                    },
                    Entry::Create(path) => {
                        if this.create_with(&path, "", window, cx) {
                            this.open_note(&path, false, window, cx);
                        }
                    }
                    Entry::Template(path) => this.insert_template(&path, window, cx),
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

/// O nome da nota sem a pasta e a extensão, com os trechos casados dentro dele.
fn stem_marks(path: &VaultPath, matches: &[Range<usize>]) -> (SharedString, Vec<Range<usize>>) {
    let stem = path.stem();
    let start = path.as_str().rfind('/').map_or(0, |slash| slash + 1);
    let marks = matches
        .iter()
        .filter(|range| range.start >= start && range.end <= start + stem.len())
        .map(|range| range.start - start..range.end - start)
        .collect();
    (stem.to_owned().into(), marks)
}

fn folder_of(path: &VaultPath) -> Option<SharedString> {
    path.parent()
        .map(|folder| folder.as_str().to_owned().into())
}

/// O texto com os trechos casados em destaque, na cor do Kit para buscas.
fn marked(text: SharedString, marks: &[Range<usize>], cx: &App) -> StyledText {
    let style = HighlightStyle {
        color: Some(cx.theme().list_highlight_foreground),
        ..HighlightStyle::default()
    };
    let highlights = marks
        .iter()
        .filter(|range| text.get((*range).clone()).is_some())
        .map(|range| (range.clone(), style))
        .collect::<Vec<_>>();
    StyledText::new(text).with_highlights(highlights)
}

fn item(entry: &Entry, palette: &Entity<Palette>, cx: &App) -> CommandItem {
    let pin = match entry {
        Entry::Command { id, .. } => Some((
            *id,
            app::settings(cx).palette.pinned.iter().any(|p| p == id),
        )),
        _ => None,
    };
    let palette = palette.downgrade();
    let (label, name, detail, marks): (SharedString, SharedString, Option<SharedString>, _) =
        match entry {
            Entry::Command { title, .. } => (title.clone(), title.clone(), None, Vec::new()),
            Entry::Folder(_, label) => (label.clone(), label.clone(), None, Vec::new()),
            Entry::Workspace(name) => (name.clone().into(), name.clone().into(), None, Vec::new()),
            Entry::Note(path, matches) => {
                let (name, marks) = stem_marks(path, matches);
                (
                    path.as_str().to_owned().into(),
                    name,
                    folder_of(path),
                    marks,
                )
            }
            Entry::Template(path) => (
                path.as_str().to_owned().into(),
                path.stem().to_owned().into(),
                folder_of(path),
                Vec::new(),
            ),
            Entry::Create(path) => {
                let name = path.as_str().strip_suffix(".md").unwrap_or(path.as_str());
                let label: SharedString = tf("quickopen.create", &[("name", name)]);
                (label.clone(), label, None, Vec::new())
            }
        };
    let area = match entry {
        Entry::Command { id, .. } => Some(t(&format!("settings.keyboard.area.{}", area_of(id)))),
        _ => None,
    };
    let keys = match entry {
        Entry::Command { keys, .. } => keys.clone(),
        _ => None,
    };
    CommandItem::new().label(label).child(move |_, cx| {
        let palette = palette.clone();
        let text = marked(name.clone(), &marks, cx);
        div()
            .h_flex()
            .w_full()
            .gap_3()
            .child(div().flex_1().min_w_0().truncate().child(text))
            .children(area.clone().map(|area| {
                div()
                    .flex_none()
                    .text_caption()
                    .text_color(cx.theme().muted_foreground)
                    .child(area)
            }))
            .children(keys.clone().map(Kbd::label))
            .children(detail.clone().map(|detail| {
                div()
                    .flex_none()
                    .text_caption()
                    .text_color(cx.theme().muted_foreground)
                    .child(detail)
            }))
            .children(pin.map(|(id, pinned)| {
                let palette = palette.clone();
                Button::new(id)
                    .ghost()
                    .xsmall()
                    .icon(Icon::new(IconName::Pin))
                    .selected(pinned)
                    .tooltip(t(if pinned {
                        "palette.unpin"
                    } else {
                        "palette.pin"
                    }))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(move |_, _, cx| {
                        cx.stop_propagation();
                        palette.update(cx, |this, cx| this.toggle_pin(id, cx)).ok();
                    })
            }))
    })
}

impl Render for Palette {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let me = cx.entity();
        let (placeholder, empty) = match self.source {
            Source::Commands(_) => (t("palette.placeholder"), t("palette.empty")),
            Source::Notes(_, Pick::Open) => (t("quickopen.placeholder"), t("quickopen.empty")),
            Source::Notes(_, Pick::MergeFrom(_)) => (t("merge.placeholder"), t("quickopen.empty")),
            Source::Templates(_) => (t("template.placeholder"), t("template.empty")),
            Source::Folders(_) => (t("move.placeholder"), t("move.empty")),
            Source::Workspaces(..) => (t("workspace.placeholder"), t("workspace.empty")),
        };
        let on_query = cx.weak_entity();
        let on_confirm = cx.weak_entity();
        let mut command = Command::new(&self.state)
            .bordered(false)
            .filterable(false)
            .max_h(px(360.))
            .large()
            .placeholder(placeholder)
            .empty(move |_, _, cx| {
                div()
                    .py_6()
                    .text_center()
                    .text_color(cx.theme().muted_foreground)
                    .child(empty.clone())
            })
            .on_query(move |query, _, cx| {
                on_query
                    .update(cx, |this, cx| {
                        this.filter(query, cx);
                        cx.notify();
                    })
                    .ok();
            })
            .on_confirm(move |index: IndexPath, window, cx| {
                on_confirm
                    .update(cx, |this, cx| this.confirm(index, window, cx))
                    .ok();
            });
        for (heading, entries) in &self.shown {
            let items = entries.iter().map(|entry| item(entry, &me, cx));
            command = match heading {
                Some(heading) => {
                    command.group(CommandGroup::new().label(heading.clone()).items(items))
                }
                None => {
                    for (entry, item) in entries.iter().zip(items) {
                        if matches!(entry, Entry::Create(_)) {
                            command = command.separator();
                        }
                        command = command.item(item);
                    }
                    command
                }
            };
        }
        let theme = cx.theme();
        let enter = match self.source {
            Source::Commands(_) => "palette.hint.run",
            _ => "palette.hint.select",
        };
        let key = |keys: &'static str, label: &'static str| {
            div()
                .h_flex()
                .gap_1()
                .child(Kbd::label(keys))
                .child(t(label))
        };
        div()
            .key_context(CONTEXT)
            .on_action(cx.listener(|this, _: &TogglePin, _, cx| this.pin_selected(cx)))
            .child(command)
            .child(
                div()
                    .debug_selector(|| "palette-footer".to_owned())
                    .h_flex()
                    .gap_4()
                    .px_4()
                    .pt_2()
                    .border_t_1()
                    .border_color(theme.border)
                    .text_caption()
                    .text_color(theme.muted_foreground)
                    .child(key("↑↓", "palette.hint.navigate"))
                    .child(key("↵", enter))
                    .child(key("Esc", "palette.hint.close")),
            )
    }
}

impl Workspace {
    pub fn open_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let commands = cx.global::<Commands>();
        let entries = commands
            .registry
            .iter()
            .filter(|command| command.id != "palette.open")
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
        let excluded = ExcludedFolders::new(&self.store.read(cx).config().excluded_folders);
        let mut notes = self.vault.read(cx).notes();
        notes.retain(|note| !excluded.contains(note));
        self.show_palette(Source::Notes(notes, Pick::Open), window, cx);
    }

    /// Escolher a nota que recebe o texto da nota em foco.
    pub fn open_merge(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(current) = self.active_path() else {
            return;
        };
        let excluded = ExcludedFolders::new(&self.store.read(cx).config().excluded_folders);
        let mut notes = self.vault.read(cx).notes();
        notes.retain(|note| !excluded.contains(note));
        let notes = pickable(notes, &Pick::MergeFrom(current.clone()));
        self.show_palette(Source::Notes(notes, Pick::MergeFrom(current)), window, cx);
    }

    /// Escolher um modelo para inserir na nota em foco.
    pub fn open_templates(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.active_note().is_none() {
            return;
        }
        let templates = self.templates(cx);
        self.show_palette(Source::Templates(templates), window, cx);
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
        let state = cx.new(|cx| CommandState::new(window, cx));
        let workspace = cx.weak_entity();
        let palette = cx.new(|cx| {
            let mut palette = Palette {
                state: state.clone(),
                workspace,
                source,
                shown: Vec::new(),
            };
            palette.filter("", cx);
            palette
        });
        let focus_once = Rc::new(Cell::new(true));
        window.open_dialog(cx, move |dialog, window, cx| {
            if focus_once.replace(false) {
                let state = state.clone();
                window.defer(cx, move |window, cx| {
                    state.update(cx, |state, cx| state.focus(window, cx));
                });
            }
            let palette = palette.clone();
            dialog
                .close_button(false)
                .w(px(PALETTE_WIDTH))
                .max_w(window.viewport_size().width - px(PALETTE_MARGIN))
                .rounded(px(RADIUS_XL))
                .p_0()
                .pb_1()
                .content(move |content, _, _| content.child(palette.clone()))
        });
    }
}

#[path = "palette_rank.rs"]
mod rank;

use rank::{missing_note, ranked};

#[cfg(test)]
#[path = "palette_tests.rs"]
mod tests;
