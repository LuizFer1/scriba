//! O `.base` como tipo de arquivo: a aba mostra a tabela, um embed vira um
//! bloco `base`, e os comandos de Bases.

use gpui_kit::assets::IconName;
use gpui_kit::*;

use super::{BaseView, blocks};
use scriba_shell::commands::Command;
use scriba_shell::commands::shell::{Handler, register_command_after};
use scriba_shell::i18n::t;
use scriba_shell::plugins::Registrar;
use scriba_shell::workspace::Workspace;
use scriba_shell::workspace::file_kinds::{FileKind, FileView, register_file_kind};
use scriba_shell::workspace::note_view::NoteView;
use scriba_shell::workspace::panels::PanelContext;

pub const EXTENSION: &str = "base";

pub fn register(cx: &mut Registrar) {
    register_file_kind(
        cx,
        FileKind {
            extension: EXTENSION,
            icon: IconName::Table,
            open,
            embed,
        },
    );
    blocks::register(cx);
    register_commands(cx);
}

/// A paleta e a página de atalhos listam cada um junto dos seus vizinhos.
fn register_commands(cx: &mut Registrar) {
    let command = |id, title_key, run: Handler| Command {
        id,
        title_key,
        default_keys: &[],
        run,
    };
    register_command_after(cx, "note.new", command("base.new", "cmd.base_new", create));
    register_command_after(
        cx,
        "editor.mode_reading",
        command(
            "base.toggle_source",
            "cmd.base_toggle_source",
            Workspace::toggle_file_source,
        ),
    );
    register_command_after(
        cx,
        "base.toggle_source",
        command(
            "base.focus_table",
            "cmd.base_focus_table",
            |w, window, cx| w.focus_active(window, cx),
        ),
    );
}

/// Cria `Sem título.base` (com número se já existir) na pasta da nota em foco,
/// com uma visão de tabela, e abre a aba em texto.
pub fn create(workspace: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    let Some(fs) = workspace.fs(cx) else {
        return workspace.pick_vault(window, cx);
    };
    let folder = workspace.current_folder();
    let name = fs.free_name(
        folder.as_ref(),
        &t("note.untitled"),
        &format!(".{EXTENSION}"),
    );
    let model = format!(
        "views:\n  - type: table\n    name: {}\n    order: [file.name]\n",
        t("base.default_view")
    );
    match fs.create_with_extension(folder.as_ref(), &name, EXTENSION, &model) {
        Ok(path) => {
            workspace.refresh_tree(cx);
            if let Some(folder) = &folder {
                workspace.expand(folder, cx);
            }
            workspace.open_note(&path, false, window, cx);
            workspace.toggle_file_source(window, cx);
        }
        Err(error) => workspace.report(error, window, cx),
    }
}

fn open(
    note: &Entity<NoteView>,
    context: &PanelContext,
    window: &mut Window,
    cx: &mut App,
) -> Box<dyn FileView> {
    let (note, index) = (note.clone(), context.index.clone());
    let (workspace, store) = (context.workspace.clone(), context.store.clone());
    let view = cx.new(|cx| BaseView::new(note, index, workspace, store, window, cx));
    Box::new(Host(view))
}

/// A tabela sai do bloco `base`, sem interação (T12). O fragmento (a vista, no
/// Obsidian) é ignorado: o embed mostra a base inteira.
fn embed(content: &str) -> String {
    let ticks = content
        .split(|c| c != '`')
        .map(str::len)
        .max()
        .unwrap_or(0)
        .max(2)
        + 1;
    let fence = "`".repeat(ticks);
    format!("{fence}base\n{}\n{fence}", content.trim_end())
}

struct Host(Entity<BaseView>);

impl FileView for Host {
    fn view(&self) -> AnyView {
        self.0.clone().into()
    }

    fn shows_text(&self, cx: &App) -> bool {
        self.0.read(cx).shows_text()
    }

    fn toggle_source(&self, cx: &mut App) {
        self.0.update(cx, |base, cx| base.toggle_source(cx));
    }

    fn focus(&self, window: &mut Window, cx: &mut App) {
        self.0.update(cx, |base, cx| base.focus_table(window, cx));
    }
}
