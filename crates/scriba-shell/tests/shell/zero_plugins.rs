//! GP2: sem nenhum plugin, a janela continua um editor de notas inteiro.

use gpui_kit::test::TestWindowExt as _;

use super::*;

const NOTE: &str = "antes\n\n```query\ntag:#x\n```\n\nfim\n";

fn view_ids(cx: &mut VisualTestContext, placement: Placement) -> Vec<&'static str> {
    cx.update(|_, cx| views(cx, placement).iter().map(|spec| spec.id).collect())
}

#[gpui_kit::test]
fn a_note_is_edited_renamed_and_saved(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "um\n")]);
    let (shell, cx) = open(cx, manual_save(), dir.path());
    open_note(&shell, cx, "a.md");
    type_text(cx, "dois ");
    keys(cx, "ctrl-s");
    rename(&shell, cx, "a.md", "b", false);

    assert_eq!(tabs(&shell, cx), ["b.md"]);
    assert_eq!(content(&dir, "b.md"), "dois um\n");
    assert!(!dir.path().join("a.md").exists());
}

#[gpui_kit::test]
fn the_window_has_only_what_the_shell_registers(cx: &mut TestAppContext) {
    let dir = vault(&[("nota.md", NOTE)]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "nota.md");

    // O trilho: só arquivos e configurações.
    assert_eq!(view_ids(cx, Placement::Left), ["files"]);
    assert_eq!(view_ids(cx, Placement::Main), ["settings"]);
    assert!(cx.debug_bounds("rail-files").is_some());
    assert!(cx.debug_bounds("rail-settings").is_some());

    // O painel direito não aparece: a nota vai até a borda da janela.
    assert!(view_ids(cx, Placement::Right).is_empty());
    let header = cx.debug_bounds("pane-header").expect("cabeçalho da nota");
    cx.update(|window, _| {
        assert_eq!(header.right(), window.viewport_size().width);
        // O botão da esquerda prova que a barra de título foi desenhada.
        assert!(window.try_find("toggle-sidebar").is_some());
        assert!(window.try_find("toggle-right-sidebar").is_none());
    });
    let right = |cx: &mut VisualTestContext| {
        shell.read_with(cx, |shell, _| (shell.right_open(), shell.open_right_view()))
    };
    let before = right(cx);
    on_shell(&shell, cx, |shell, window, cx| {
        scriba_shell::commands::shell::run(shell, "view.toggle_right_sidebar", window, cx)
    });
    assert_eq!(right(cx), before);

    // O bloco `query` não tem quem o desenhe: com o cursor fora dele, o corpo
    // continua na tela como código.
    shell.read_with(cx, |shell, cx| {
        assert!(shell.block_exporters(cx).is_empty())
    });
    top_of(&shell, cx, "tag:#x");
    assert!(cx.debug_bounds("palette-footer").is_none());
    keys(cx, "ctrl-p");
    assert!(cx.debug_bounds("palette-footer").is_some());
}
