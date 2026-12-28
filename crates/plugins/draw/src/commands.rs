//! Os comandos do quadro: criar um desenho, inseri-lo numa nota e, com o foco
//! no quadro (`draw.board.`), o que os atalhos e o menu do elemento fazem.

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::notification::Notification;
use gpui_kit::*;
use scriba_core::vault::VaultPath;
use scriba_shell::commands::Command;
use scriba_shell::commands::shell::{Handler, register_command, register_command_after};
use scriba_shell::i18n::t;
use scriba_shell::plugins::Registrar;
use scriba_shell::workspace::Workspace;
use scriba_shell::workspace::clock::now;
use scriba_shell::workspace::note_view::NoteMode;

use crate::board::{Board, KEY_CONTEXT};
use crate::edit::{Align, Command as Change, Layering, Tool};

pub(crate) const SUFFIX: &str = "excalidraw.md";

/// Uma cena sem elementos, como o plugin do Obsidian grava.
pub(crate) const EMPTY: &str = r##"---

excalidraw-plugin: parsed
tags: [excalidraw]

---

# Excalidraw Data

## Text Elements
%%
## Drawing
```json
{
	"type": "excalidraw",
	"version": 2,
	"source": "scriba",
	"elements": [],
	"appState": {
		"gridSize": null,
		"viewBackgroundColor": "#ffffff"
	},
	"files": {}
}
```
%%
"##;

/// Roda `run` no desenho em foco, fora da atualização da janela: o quadro
/// volta a ela, como ao abrir a exportação.
fn on_drawing(
    workspace: &Workspace,
    run: fn(&mut Board, &mut Window, &mut Context<Board>),
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    if let Some(board) = workspace.active_custom::<Board>() {
        window.defer(cx, move |window, cx| {
            board.update(cx, |board, cx| {
                if board.drawing() {
                    run(board, window, cx);
                }
            });
        });
    }
}

/// Um comando que age no quadro em foco; sem um desenho à vista, nada.
macro_rules! on_board {
    ($id:literal, $title:expr, [$($key:literal),*], $run:expr) => {
        Command {
            context: Some(KEY_CONTEXT),
            ..Command::<Handler>::new(
                concat!("draw.board.", $id),
                $title,
                &[$($key),*],
                |workspace, window, cx| {
                    let run: fn(&mut Board, &mut Window, &mut Context<Board>) = $run;
                    on_drawing(workspace, run, window, cx);
                },
            )
        }
    };
}

macro_rules! tool {
    ($id:literal, $tool:ident, [$($key:literal),*]) => {
        on_board!($id, concat!("draw.tool.", $id), [$($key),*], |board, window, cx| {
            board.choose(Tool::$tool, window, cx)
        })
    };
}

macro_rules! change {
    ($id:literal, $title:literal, [$($key:literal),*], $change:expr) => {
        on_board!($id, $title, [$($key),*], |board, window, cx| {
            board.act(window, cx, |editor| editor.run($change))
        })
    };
}

pub(crate) fn register(cx: &mut Registrar) {
    register_command_after(
        cx,
        "note.new",
        Command::new("draw.new", "cmd.draw_new", &[], new_drawing as Handler),
    );
    register_command_after(
        cx,
        "draw.new",
        Command::new(
            "draw.insert",
            "cmd.draw_insert",
            &[],
            insert_drawing as Handler,
        ),
    );
    for command in board_commands() {
        register_command(cx, command);
    }
}

fn board_commands() -> impl IntoIterator<Item = Command<Handler>> {
    use Change::{Delete, Duplicate, Group, Layer, Lock, SelectAll, Ungroup};
    const fn align(axis: usize, side: f64) -> Change {
        Change::Align(Align { axis, side })
    }
    [
        tool!("select", Select, ["v", "1"]),
        tool!("hand", Hand, ["h"]),
        tool!("rectangle", Rectangle, ["r", "2"]),
        tool!("diamond", Diamond, ["d", "3"]),
        tool!("ellipse", Ellipse, ["o", "4"]),
        tool!("arrow", Arrow, ["a", "5"]),
        tool!("line", Line, ["l", "6"]),
        tool!("freedraw", Freedraw, ["p", "7"]),
        tool!("text", Text, ["t", "8"]),
        tool!("image", Image, ["9"]),
        tool!("eraser", Eraser, ["e", "0"]),
        on_board!("keep_tool", "draw.tool.lock", ["q"], |board, _, cx| {
            board.keep_tool(cx)
        }),
        change!(
            "backward",
            "draw.style.layer.backward",
            ["ctrl-["],
            Layer(Layering::Backward)
        ),
        change!(
            "forward",
            "draw.style.layer.forward",
            ["ctrl-]"],
            Layer(Layering::Forward)
        ),
        change!(
            "back",
            "draw.style.layer.back",
            ["ctrl-shift-["],
            Layer(Layering::Back)
        ),
        change!(
            "front",
            "draw.style.layer.front",
            ["ctrl-shift-]"],
            Layer(Layering::Front)
        ),
        change!(
            "select_all",
            "draw.command.select_all",
            ["ctrl-a"],
            SelectAll
        ),
        change!("group", "draw.command.group", ["ctrl-g"], Group),
        // Sem atalho: Ctrl+Shift+G é do Grafo.
        change!("ungroup", "draw.command.ungroup", [], Ungroup),
        change!("duplicate", "draw.command.duplicate", ["ctrl-d"], Duplicate),
        change!("lock", "draw.command.lock", ["ctrl-shift-l"], Lock),
        // Backspace é fixo, em `view.rs`: o menu mostra o último atalho ligado.
        change!("delete", "draw.command.delete", ["delete"], Delete),
        change!(
            "align_left",
            "draw.command.align_left",
            ["ctrl-shift-left"],
            align(0, -1.)
        ),
        change!(
            "align_right",
            "draw.command.align_right",
            ["ctrl-shift-right"],
            align(0, 1.)
        ),
        change!(
            "align_top",
            "draw.command.align_top",
            ["ctrl-shift-up"],
            align(1, -1.)
        ),
        change!(
            "align_bottom",
            "draw.command.align_bottom",
            ["ctrl-shift-down"],
            align(1, 1.)
        ),
        on_board!("zoom_out", "draw.zoom.out", [], |board, _, cx| board
            .zoom_step(false, cx)),
        on_board!("zoom_in", "draw.zoom.in", [], |board, _, cx| board
            .zoom_step(true, cx)),
        on_board!(
            "actual_size",
            "draw.zoom.reset",
            ["ctrl-0"],
            |board, _, cx| { board.zoom_middle(1., cx) }
        ),
        // Onde o sistema entrega o caractere no lugar da tecla, `!`.
        on_board!(
            "zoom_fit",
            "draw.zoom.fit",
            ["shift-1", "!"],
            |board, _, cx| { board.show_all(cx) }
        ),
        on_board!(
            "copy_png",
            "draw.command.copy_png",
            [],
            |board, window, cx| { board.copy_selection(window, cx) }
        ),
        on_board!("export", "draw.export.menu", [], |board, window, cx| {
            board.open_export(window, cx)
        }),
    ]
}

/// Cria `Desenho AAAA-MM-DD HHmm.excalidraw.md` (com número se já existir) na
/// pasta da nota em foco.
fn create(
    workspace: &mut Workspace,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> Option<VaultPath> {
    let Some(fs) = workspace.fs(cx) else {
        workspace.pick_vault(window, cx);
        return None;
    };
    let folder = workspace.current_folder();
    let base = format!("{} {}", t("draw.label"), now().strftime("%Y-%m-%d %H%M"));
    let name = fs.free_name(folder.as_ref(), &base, &format!(".{SUFFIX}"));
    match fs.create_with_extension(folder.as_ref(), &name, SUFFIX, EMPTY) {
        Ok(path) => {
            // Sem esperar o vigia: o embed e a busca já o acham.
            let index = workspace.index();
            index.update(cx, |index, cx| index.note_saved(&path, EMPTY, cx));
            workspace.refresh_tree(cx);
            if let Some(folder) = &folder {
                workspace.expand(folder, cx);
            }
            Some(path)
        }
        Err(error) => {
            workspace.report(error, window, cx);
            None
        }
    }
}

fn new_drawing(workspace: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    if let Some(path) = create(workspace, window, cx) {
        workspace.open_note(&path, false, window, cx);
    }
}

/// Com uma nota em foco, cria o desenho e o embute no cursor.
fn insert_drawing(workspace: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    // Numa aba de desenho há um editor escondido, que não é o da nota em foco.
    let view = workspace.active_view();
    let Some(view) = view.filter(|_| workspace.active_editor(cx).is_some()) else {
        return;
    };
    if view.read(cx).mode() == NoteMode::Reading {
        return window.push_notification(Notification::info(t("draw.insert.reading")), cx);
    }
    if let Some(path) = create(workspace, window, cx) {
        let name = path.name().trim_end_matches(".md");
        let embed = format!("![[{name}]]");
        view.update(cx, |view, cx| view.insert(&embed, window, cx));
    }
}
