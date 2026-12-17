//! Paleta de comandos e abertura rápida de notas pelo nome.

use crate::theme::metrics::TextCaption as _;
use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::command::{Command, CommandGroup, CommandItem, CommandState};
use gpui_kit::component::{
    ActiveTheme as _, Icon, IndexPath, Selectable as _, Sizable as _, StyledExt as _,
    WindowExt as _,
};
use gpui_kit::*;
use scriba_core::search::match_files;
use scriba_core::vault::{ExcludedFolders, VaultPath};

use super::Workspace;
use crate::app::{self, update_settings};
use crate::commands::display_keys;
use crate::commands::shell::{self, Commands};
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
    Note(VaultPath),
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

/// O texto em que a busca de comandos e de pastas procura.
fn title(entry: &Entry) -> Option<&str> {
    match entry {
        Entry::Command { title, .. } | Entry::Folder(_, title) => Some(title),
        Entry::Workspace(name) => Some(name),
        _ => None,
    }
}

/// As entradas que casam com `query`, da melhor à pior; sem busca, a ordem dada.
fn ranked(query: &str, all: &[Entry]) -> Vec<Entry> {
    let mut found: Vec<(i32, &Entry)> = all
        .iter()
        .filter_map(|entry| Some((fuzzy_score(query, title(entry)?)?, entry)))
        .collect();
    // Estável: sem busca, fica a ordem original.
    found.sort_by_key(|(score, _)| -score);
    found.into_iter().map(|(_, entry)| entry.clone()).collect()
}

/// A nota que `query` criaria, se nenhuma tiver esse nome ou caminho.
fn missing_note(query: &str, files: &[VaultPath]) -> Option<VaultPath> {
    let query = query.trim();
    let query = query.strip_suffix(".md").unwrap_or(query);
    if query.is_empty() {
        return None;
    }
    let path = VaultPath::new(&format!("{query}.md")).ok()?;
    let wanted = path.as_str().to_lowercase();
    let name = query.to_lowercase();
    let exists = files
        .iter()
        .any(|file| file.as_str().to_lowercase() == wanted || file.stem().to_lowercase() == name);
    (!exists).then_some(path)
}

/// Quão bem `query` casa com `text` como subsequência, ignorando maiúsculas e
/// espaços da busca. Letras seguidas e começos de palavra valem mais.
fn fuzzy_score(query: &str, text: &str) -> Option<i32> {
    let text: Vec<char> = text.chars().flat_map(char::to_lowercase).collect();
    let mut from = 0;
    let mut score = 0;
    for wanted in query
        .chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_lowercase)
    {
        let at = from + text[from..].iter().position(|c| *c == wanted)?;
        if at == 0 || !text[at - 1].is_alphanumeric() {
            score += 8;
        }
        if at == from && from > 0 {
            score += 5;
        }
        score -= (at - from).min(5) as i32;
        from = at + 1;
    }
    Some(score)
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
                    .map(|found| Entry::Note(found.path))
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
                    Entry::Note(path) => match merge_from {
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

fn item(entry: &Entry, palette: &Entity<Palette>, cx: &App) -> CommandItem {
    let pin = match entry {
        Entry::Command { id, .. } => Some((
            *id,
            app::settings(cx).palette.pinned.iter().any(|p| p == id),
        )),
        _ => None,
    };
    let palette = palette.downgrade();
    let (label, name, detail): (SharedString, SharedString, Option<SharedString>) = match entry {
        Entry::Command { title, keys, .. } => (title.clone(), title.clone(), keys.clone()),
        Entry::Folder(_, label) => (label.clone(), label.clone(), None),
        Entry::Workspace(name) => (name.clone().into(), name.clone().into(), None),
        Entry::Note(path) | Entry::Template(path) => (
            path.as_str().to_owned().into(),
            path.stem().to_owned().into(),
            path.parent()
                .map(|folder| folder.as_str().to_owned().into()),
        ),
        Entry::Create(path) => {
            let name = path.as_str().strip_suffix(".md").unwrap_or(path.as_str());
            let label: SharedString = tf("quickopen.create", &[("name", name)]);
            (label.clone(), label, None)
        }
    };
    CommandItem::new().label(label).child(move |_, cx| {
        let palette = palette.clone();
        div()
            .h_flex()
            .w_full()
            .justify_between()
            .gap_3()
            .child(div().min_w_0().truncate().child(name.clone()))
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
                None => command.items(items),
            };
        }
        div()
            .key_context(CONTEXT)
            .on_action(cx.listener(|this, _: &TogglePin, _, cx| this.pin_selected(cx)))
            .child(command)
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
                .w(px(560.))
                .p_0()
                .pb_1()
                .content(move |content, _, _| content.child(palette.clone()))
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{Entry, Palette, Pick, fuzzy_score, pickable, ranked};
    use crate::settings::PaletteMemory;
    use scriba_core::vault::VaultPath;

    fn folder(path: Option<&str>) -> Entry {
        let path = path.map(|p| VaultPath::new(p).expect("caminho válido"));
        let label = path.as_ref().map_or("Raiz", |p| p.as_str()).to_owned();
        Entry::Folder(path, label.into())
    }

    #[test]
    fn the_folder_list_has_the_root_and_filters_folders() {
        let all = [
            folder(None),
            folder(Some("Projetos")),
            folder(Some("Diário")),
        ];
        assert_eq!(ranked("", &all).len(), 3);
        let found = ranked("proj", &all);
        assert!(
            matches!(found.as_slice(), [Entry::Folder(Some(p), _)] if p.as_str() == "Projetos")
        );
        assert!(matches!(
            ranked("raiz", &all).as_slice(),
            [Entry::Folder(None, _)]
        ));
    }

    fn command(id: &'static str) -> Entry {
        Entry::Command {
            id,
            title: id.into(),
            keys: None,
        }
    }

    #[test]
    fn the_empty_palette_groups_pinned_recent_and_the_rest() {
        let all = [command("a"), command("b"), command("c")];
        let memory = PaletteMemory {
            pinned: vec!["c".into()],
            recent: vec!["b".into()],
            ..Default::default()
        };
        let sections = Palette::grouped(&all, &memory);
        let ids: Vec<Vec<&str>> = sections
            .iter()
            .map(|(_, entries)| {
                entries
                    .iter()
                    .map(|e| e.command_id().unwrap_or(""))
                    .collect()
            })
            .collect();
        assert_eq!(ids, [vec!["c"], vec!["b"], vec!["a"]]);
    }

    #[test]
    fn the_merge_pick_does_not_list_the_current_note() {
        let note = |path| VaultPath::new(path).expect("caminho válido");
        let notes = vec![note("A.md"), note("B.md")];
        let merge = Pick::MergeFrom(note("A.md"));
        assert_eq!(pickable(notes.clone(), &merge), [note("B.md")]);
        assert_eq!(pickable(notes, &Pick::Open).len(), 2);
    }

    #[test]
    fn the_command_search_is_a_subsequence() {
        assert!(fuzzy_score("", "Nova nota").is_some());
        assert!(fuzzy_score("nn", "Nova nota").is_some());
        assert!(fuzzy_score("NOVA NOTA", "nova nota").is_some());
        assert!(fuzzy_score("xyz", "Nova nota").is_none());
        assert!(fuzzy_score("atonavon", "Nova nota").is_none());
    }

    #[test]
    fn word_starts_and_runs_rank_first() {
        let score = |text| fuzzy_score("not", text).unwrap();
        assert!(score("Nota") > score("Anotação"));
        assert!(score("Nota") > score("No outro lado, tudo"));
    }
}
