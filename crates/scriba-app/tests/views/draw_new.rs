//! Criar um desenho, inseri-lo numa nota, o menu do elemento e os comandos do
//! quadro, e o plugin saindo com algo por salvar.

use gpui_kit::{
    ClipboardEntry, Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px,
};
use scriba_app::app::settings;
use scriba_app::commands::shell::{self, Commands};
use scriba_app::i18n::{Lang, t_in};
use scriba_app::plugins::{turn_off, turn_on};
use scriba_app::settings::Settings;
use scriba_core::vault::VaultPath;
use scriba_plugin_draw::Board;
use scriba_shell::testing::*;
use tempfile::TempDir;

use crate::draw::{active_text, board, on, open, shows};

const NOTE: &str = "# Nota\n\n";

fn run(shell: &Shell, cx: &mut VisualTestContext, command: &'static str) {
    on_shell(shell, cx, |workspace, window, cx| {
        shell::run(workspace, command, window, cx)
    });
    settle(cx);
}

/// Os desenhos criados em `folder`, pelo nome.
fn created(dir: &TempDir, folder: &str) -> Vec<String> {
    let entries = std::fs::read_dir(dir.path().join(folder)).unwrap();
    let names = entries.map(|entry| entry.unwrap().file_name().into_string().unwrap());
    let mut names: Vec<String> = names
        .filter(|name| name.ends_with(".excalidraw.md"))
        .collect();
    names.sort();
    names
}

#[gpui_kit::test]
fn a_new_drawing_goes_to_the_folder_of_the_note(cx: &mut TestAppContext) {
    let dir = vault(&[("raiz.md", NOTE), ("pasta/a.md", NOTE)]);
    let (shell, cx) = open(cx, &dir, on());
    run(&shell, cx, "draw.new");
    let root = created(&dir, "");
    assert_eq!(root.len(), 1);
    // `Desenho AAAA-MM-DD HHmm`, no idioma em uso.
    let (word, rest) = root[0].split_once(' ').unwrap();
    assert!(!word.is_empty() && rest.len() == "2026-01-01 0000.excalidraw.md".len());
    assert!(shows(cx, "draw-board") && shows(cx, "draw-empty"));
    let text = content(&dir, &root[0]);
    keys(cx, "r v");
    assert_eq!(content(&dir, &root[0]), text);

    open_note(&shell, cx, "pasta/a.md");
    run(&shell, cx, "draw.new");
    // Com o desenho em foco, a pasta é a dele; o nome repetido ganha número,
    // a não ser que o minuto tenha virado.
    run(&shell, cx, "draw.new");
    let inside = created(&dir, "pasta");
    assert_eq!(inside.len(), 2);
}

#[gpui_kit::test]
fn inserting_a_drawing_embeds_it_at_the_cursor(cx: &mut TestAppContext) {
    let dir = vault(&[("nota.md", NOTE)]);
    let (shell, cx) = open(cx, &dir, on());
    open_note(&shell, cx, "nota.md");
    keys(cx, "ctrl-end");
    run(&shell, cx, "draw.insert");
    let name = created(&dir, "").remove(0);
    let embed = format!("![[{}]]", name.trim_end_matches(".md"));
    let path = VaultPath::new(&name).unwrap();
    shell.read_with(cx, |shell, cx| {
        assert!(
            shell
                .index()
                .read(cx)
                .data()
                .files()
                .any(|one| one == &path)
        );
    });
    assert_eq!(active_text(&shell, cx), format!("{NOTE}{embed}"));
    shell.read_with(cx, |shell, _| {
        assert!(shell.active_custom::<Board>().is_none())
    });

    // Lendo a nota não há cursor: nada é criado.
    open_note(&shell, cx, "nota.md");
    run(&shell, cx, "editor.mode_reading");
    run(&shell, cx, "draw.insert");
    assert_eq!(created(&dir, ""), std::slice::from_ref(&name));

    // Com um desenho em foco não há nota onde inserir.
    open_note(&shell, cx, &name);
    let text = content(&dir, &name);
    run(&shell, cx, "draw.insert");
    keys(cx, "ctrl-s");
    assert_eq!(created(&dir, ""), std::slice::from_ref(&name));
    assert_eq!(content(&dir, &name), text);
}

#[gpui_kit::test]
fn the_board_commands_do_not_take_keys_from_notes(cx: &mut TestAppContext) {
    let dir = vault(&[("nota.md", NOTE)]);
    let (shell, cx) = open(cx, &dir, on());
    cx.update(|_, cx| {
        let keymap = &cx.global::<Commands>().keymap;
        assert_eq!(keymap.keys_for("graph.open"), Some("ctrl-shift-g"));
        assert_eq!(keymap.keys_for("draw.board.ungroup"), None);
        assert_eq!(keymap.keys_for("draw.board.rectangle"), Some("r"));
        let registry = &cx.global::<Commands>().registry;
        let drawing = registry.iter().filter(|one| one.id.starts_with("draw."));
        for command in drawing {
            for lang in Lang::ALL {
                let title = t_in(lang, command.title_key);
                assert_ne!(title.as_ref(), command.title_key, "{}", command.id);
            }
        }
    });
    open_note(&shell, cx, "nota.md");
    keys(cx, "ctrl-end");
    type_text(cx, "rv1");
    assert_eq!(active_text(&shell, cx), format!("{NOTE}rv1"));

    // Nem lugar na paleta: sem o quadro em foco eles não servem.
    let ran = |cx: &mut VisualTestContext| {
        run_from_palette(cx, "draw.command.align_left");
        let recent = cx.update(|_, cx| settings(cx).palette.recent.clone());
        recent.iter().any(|id| id == "draw.board.align_left")
    };
    assert!(!ran(cx));
    keys(cx, "escape");
    run(&shell, cx, "draw.new");
    assert!(ran(cx));
}

/// Cria um desenho, desenha um retângulo e devolve o nome do arquivo.
fn with_rectangle(shell: &Shell, cx: &mut VisualTestContext, dir: &TempDir) -> String {
    run(shell, cx, "draw.new");
    let middle = cx.debug_bounds("draw-board").unwrap().center();
    let corner = middle + point(px(120.), px(80.));
    keys(cx, "r");
    cx.simulate_mouse_down(middle, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(corner, Some(MouseButton::Left), Modifiers::default());
    cx.simulate_mouse_up(corner, MouseButton::Left, Modifiers::default());
    settle(cx);
    created(dir, "").remove(0)
}

#[gpui_kit::test]
fn the_element_menu_and_delete_act_on_the_selection(cx: &mut TestAppContext) {
    let dir = vault(&[]);
    let (shell, cx) = open(cx, &dir, on());
    let name = with_rectangle(&shell, cx, &dir);
    let board = board(&shell, cx);
    let selected = |cx: &mut VisualTestContext| board.read_with(cx, |board, _| board.selected());
    let rectangles = |cx: &mut VisualTestContext| {
        keys(cx, "ctrl-s");
        let text = content(&dir, &name);
        let live = text.matches("\"isDeleted\": false").count();
        (text.matches("\"type\": \"rectangle\"").count(), live)
    };
    assert_eq!(rectangles(cx), (1, 1));
    let middle = cx.debug_bounds("draw-board").unwrap().center();
    keys(cx, "escape");
    // No vazio não há menu: as teclas continuam do quadro.
    let empty = middle - point(px(200.), px(150.));
    cx.simulate_mouse_down(empty, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(empty, MouseButton::Right, Modifiers::default());
    settle(cx);
    keys(cx, "down down enter");
    assert_eq!(rectangles(cx), (1, 1));
    assert_eq!(selected(cx), 0);
    cx.simulate_mouse_down(middle, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(middle, MouseButton::Right, Modifiers::default());
    settle(cx);
    assert_eq!(selected(cx), 1);
    run(&shell, cx, "draw.board.copy_png");
    let copied = cx.read_from_clipboard().expect("imagem copiada");
    assert!(matches!(copied.entries(), [ClipboardEntry::Image(_)]));
    // Copiar, Duplicar: o segundo item.
    keys(cx, "down down enter");
    assert_eq!(rectangles(cx), (2, 2));
    keys(cx, "delete");
    assert_eq!(selected(cx), 0);
    assert_eq!(rectangles(cx).1, 1);

    // Backspace é fixo e também apaga.
    cx.simulate_mouse_down(middle, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(middle, MouseButton::Right, Modifiers::default());
    settle(cx);
    keys(cx, "escape");
    cx.simulate_mouse_down(middle, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(middle, MouseButton::Right, Modifiers::default());
    settle(cx);
    keys(cx, "escape backspace");
    assert_eq!(rectangles(cx).1, 0);
}

#[gpui_kit::test]
fn every_board_command_runs_from_the_palette_path(cx: &mut TestAppContext) {
    let dir = vault(&[]);
    let (shell, cx) = open(cx, &dir, on());
    with_rectangle(&shell, cx, &dir);
    run(&shell, cx, "draw.board.export");
    assert!(has_dialog(cx));
    keys(cx, "escape");
    let ids: Vec<&'static str> = cx.update(|_, cx| {
        let commands = cx.global::<Commands>().registry.iter();
        let board = commands.filter(|one| one.id.starts_with("draw.board."));
        board.map(|one| one.id).collect()
    });
    for id in ids.into_iter().filter(|id| *id != "draw.board.export") {
        run(&shell, cx, id);
    }
    // As teclas repetidas pela janela e pelo quadro não são conflito.
    cx.update(|_, cx| {
        assert_eq!(shell::command_using("ctrl-0", "view.zoom_reset", cx), None);
        assert_eq!(
            shell::command_using("ctrl-0", "draw.board.actual_size", cx),
            None
        );
    });
}

#[gpui_kit::test]
fn the_plugin_leaves_with_an_unsaved_drawing_and_comes_back(cx: &mut TestAppContext) {
    let dir = vault(&[]);
    let settings = Settings {
        plugins: on().plugins,
        ..manual_save()
    };
    let (shell, cx) = open(cx, &dir, settings);
    let name = with_rectangle(&shell, cx, &dir);
    let turn = |cx: &mut VisualTestContext, on: bool| {
        cx.update(|_, cx| {
            if on {
                turn_on(cx, "draw");
            } else {
                turn_off(cx, "draw");
            }
        });
        settle(cx);
    };
    turn(cx, false);
    assert!(shows(cx, "disabled-file"));
    cx.update(|_, cx| {
        let commands = &cx.global::<Commands>().registry;
        assert!(commands.get("draw.new").is_none());
    });
    assert!(!content(&dir, &name).contains("rectangle"));

    turn(cx, true);
    assert!(shows(cx, "draw-board") && !shows(cx, "draw-empty"));
    keys(cx, "ctrl-s");
    assert!(content(&dir, &name).contains("rectangle"));
}
