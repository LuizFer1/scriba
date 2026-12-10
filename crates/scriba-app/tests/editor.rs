//! Testes do editor numa janela sem tela, com teclado e mouse simulados.

use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::{
    AppContext as _, ClipboardItem, Context, Entity, EntityInputHandler as _, Focusable as _,
    InteractiveElement as _, IntoElement, KeyBinding, Modifiers, MouseButton, ParentElement as _,
    Pixels, Point, Render, Styled as _, TestAppContext, VisualTestContext, Window, div, point, px,
};
use scriba_app::editor::{
    EditorAppearance, EditorLabels, EditorMode, Format, MarkdownEditor, MarkdownEditorEvent,
};
use unicode_segmentation::UnicodeSegmentation as _;

type Editor = Entity<MarkdownEditor>;

const FIXTURE: &str = "---\ntitle: x\n---\n\n# Título com ção\n\nTexto com **negrito**, *itálico*, ~~riscado~~, `código`, [link](http://x.y) e [[Nota|apelido]].\nsegunda linha 👍🏽\n\n- um\n- [ ] tarefa\n- [x] feita\n  - filha\n1. numerada\n\n> citação\n> segue\n>\n> - na citação\n\n```rust\nfn main() {}\n\n```\n\n| a | b |\n|---|:-:|\n| 1 | **2** |\n\n![img](nao-existe.png)\n\n![[outra]]\n\n[ref]: http://z\n\n---\n\tfim sem quebra   ";

fn open<'a>(cx: &'a mut TestAppContext, text: &str) -> (Editor, &'a mut VisualTestContext) {
    cx.update(gpui_kit::init);
    let text = text.to_owned();
    let (editor, cx) = cx.add_window_view(|window, cx| {
        let editor = MarkdownEditor::new(text, cx);
        window.focus(&editor.focus_handle(cx), cx);
        editor
    });
    settle(cx);
    (editor, cx)
}

fn settle(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
}

fn keys(cx: &mut VisualTestContext, keystrokes: &str) {
    cx.simulate_keystrokes(keystrokes);
    settle(cx);
}

fn type_text(cx: &mut VisualTestContext, text: &str) {
    cx.simulate_input(text);
    settle(cx);
}

fn text(editor: &Editor, cx: &mut VisualTestContext) -> String {
    editor.read_with(cx, |editor, _| editor.text().to_owned())
}

fn cursor(editor: &Editor, cx: &mut VisualTestContext) -> usize {
    editor.read_with(cx, |editor, _| editor.cursor())
}

fn selected(editor: &Editor, cx: &mut VisualTestContext) -> String {
    editor.read_with(cx, |editor, _| editor.text()[editor.selection()].to_owned())
}

/// Põe o cursor logo antes de `needle`.
fn place(editor: &Editor, cx: &mut VisualTestContext, needle: &str) -> usize {
    let at = editor
        .read_with(cx, |editor, _| editor.text().find(needle))
        .unwrap_or_else(|| panic!("texto sem {needle:?}"));
    set_cursor(editor, cx, at);
    at
}

fn set_cursor(editor: &Editor, cx: &mut VisualTestContext, at: usize) {
    editor.update(cx, |editor, cx| editor.select(at..at, cx));
    settle(cx);
}

fn position(editor: &Editor, cx: &mut VisualTestContext, offset: usize) -> Point<Pixels> {
    let bounds = editor
        .read_with(cx, |editor, _| editor.bounds_for_offset(offset))
        .unwrap_or_else(|| panic!("posição {offset} não foi desenhada"));
    point(bounds.origin.x + px(0.3), bounds.center().y)
}

fn click(cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
}

fn narrow(editor: &Editor, cx: &mut VisualTestContext) {
    editor.update(cx, |editor, cx| {
        let appearance = EditorAppearance {
            max_line_width: Some(px(220.)),
            ..editor.appearance().clone()
        };
        editor.set_appearance(appearance, cx);
    });
    settle(cx);
}

fn events(editor: &Editor, cx: &mut VisualTestContext) -> Rc<RefCell<Vec<MarkdownEditorEvent>>> {
    let events = Rc::new(RefCell::new(Vec::new()));
    let sink = events.clone();
    cx.update(|_, cx| {
        cx.subscribe(editor, move |_, event: &MarkdownEditorEvent, _| {
            sink.borrow_mut().push(event.clone());
        })
        .detach();
    });
    events
}

/// Limites de grafema: as posições em que o cursor pode parar.
fn boundaries(text: &str) -> Vec<usize> {
    text.grapheme_indices(true)
        .map(|(at, _)| at)
        .chain([text.len()])
        .collect()
}

#[gpui_kit::test]
fn opening_and_navigating_never_changes_the_text(cx: &mut TestAppContext) {
    let crlf = FIXTURE.replace('\n', "\r\n");
    for source in [FIXTURE.to_owned(), crlf, format!("{FIXTURE}\n\n")] {
        let (editor, cx) = open(cx, &source);
        let events = events(&editor, cx);
        keys(
            cx,
            "down down down end home ctrl-end up up ctrl-home pagedown pageup right right",
        );
        keys(cx, "shift-down shift-end ctrl-a ctrl-c left");
        for mode in [
            EditorMode::Source,
            EditorMode::Reading,
            EditorMode::LivePreview,
        ] {
            editor.update(cx, |editor, cx| editor.set_mode(mode, cx));
            settle(cx);
        }
        assert_eq!(text(&editor, cx), source);
        assert!(events.borrow().is_empty());
    }
}

#[gpui_kit::test]
fn typing_inserts_at_the_caret_and_reports_the_change(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "um\n\n**dois**\n");
    let events = events(&editor, cx);
    place(&editor, cx, "dois");
    type_text(cx, "ção ");
    assert_eq!(text(&editor, cx), "um\n\n**ção dois**\n");
    assert_eq!(cursor(&editor, cx), "um\n\n**ção ".len());
    assert!(
        events
            .borrow()
            .iter()
            .all(|event| *event == MarkdownEditorEvent::Changed)
    );
    assert!(!events.borrow().is_empty());
}

#[gpui_kit::test]
fn markers_typed_one_by_one_do_not_move_the_caret(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "");
    let typed = "# a **b** `c` [d](e) [[f]]";
    for (count, character) in typed.chars().enumerate() {
        type_text(cx, &character.to_string());
        assert_eq!(cursor(&editor, cx), count + 1);
    }
    keys(cx, "enter");
    type_text(cx, "- [ ] g");
    assert_eq!(text(&editor, cx), format!("{typed}\n- [ ] g"));
    assert_eq!(cursor(&editor, cx), typed.len() + 8);
}

#[gpui_kit::test]
fn enter_uses_the_line_ending_of_the_document(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "ab\r\ncd\r\n");
    set_cursor(&editor, cx, 1);
    keys(cx, "enter");
    assert_eq!(text(&editor, cx), "a\r\nb\r\ncd\r\n");
    assert_eq!(cursor(&editor, cx), 3);
    keys(cx, "backspace");
    assert_eq!(text(&editor, cx), "ab\r\ncd\r\n");
    assert_eq!(cursor(&editor, cx), 1);
}

#[gpui_kit::test]
fn backspace_and_delete_cross_markers_and_blocks(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "a **b** c\n\n# d");
    set_cursor(&editor, cx, "a **b**".len());
    keys(cx, "backspace");
    assert_eq!(text(&editor, cx), "a **b* c\n\n# d");
    keys(cx, "backspace");
    assert_eq!(text(&editor, cx), "a **b c\n\n# d");
    // Do começo do título, apagar para trás junta os blocos.
    place(&editor, cx, "# d");
    keys(cx, "backspace backspace");
    assert_eq!(text(&editor, cx), "a **b c# d");
    assert_eq!(cursor(&editor, cx), "a **b c".len());
    keys(cx, "delete delete delete");
    assert_eq!(text(&editor, cx), "a **b c");
}

#[gpui_kit::test]
fn arrows_visit_every_position_of_the_document(cx: &mut TestAppContext) {
    let source = FIXTURE.replace('\n', "\r\n");
    let (editor, cx) = open(cx, &source);
    // O editor abre depois do frontmatter; o percurso é do documento todo.
    set_cursor(&editor, cx, 0);
    let expected = boundaries(&source);
    let mut visited = vec![cursor(&editor, cx)];
    for _ in 1..expected.len() {
        cx.simulate_keystrokes("right");
        visited.push(cursor(&editor, cx));
    }
    assert_eq!(visited, expected);
    for _ in 1..expected.len() {
        cx.simulate_keystrokes("left");
        visited.pop();
        assert_eq!(Some(&cursor(&editor, cx)), visited.last());
    }
}

#[gpui_kit::test]
fn up_and_down_walk_through_every_block(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, FIXTURE);
    let lines = FIXTURE.split('\n').count();
    let line_of = |offset: usize| FIXTURE[..offset].matches('\n').count();

    set_cursor(&editor, cx, 0);
    let mut previous = cursor(&editor, cx);
    let mut visited = vec![line_of(previous)];
    for _ in 0..lines * 2 {
        keys(cx, "down");
        let now = cursor(&editor, cx);
        if now == previous {
            break;
        }
        assert!(now > previous, "desceu para trás: {previous} -> {now}");
        assert!(
            line_of(now) - line_of(previous) <= 1,
            "pulou da linha {} para a {}",
            line_of(previous),
            line_of(now)
        );
        previous = now;
        visited.push(line_of(now));
    }
    visited.dedup();
    assert_eq!(visited, (0..lines).collect::<Vec<_>>());

    for _ in 0..lines * 2 {
        keys(cx, "up");
        let now = cursor(&editor, cx);
        if now == previous {
            break;
        }
        assert!(now < previous, "subiu para a frente: {previous} -> {now}");
        assert!(line_of(previous) - line_of(now) <= 1);
        previous = now;
    }
    assert_eq!(line_of(previous), 0);
}

#[gpui_kit::test]
fn vertical_movement_remembers_the_column(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "abcdefgh\n\nij\n\nabcdefgh");
    set_cursor(&editor, cx, 5);
    keys(cx, "down down");
    assert_eq!(cursor(&editor, cx), "abcdefgh\n\nij".len());
    keys(cx, "down down");
    assert_eq!(cursor(&editor, cx), "abcdefgh\n\nij\n\nabcde".len());
}

#[gpui_kit::test]
fn home_end_and_arrows_follow_wrapped_lines(cx: &mut TestAppContext) {
    let paragraph = "palavra ".repeat(20);
    let source = format!("{paragraph}fim");
    let (editor, cx) = open(cx, &source);
    narrow(&editor, cx);
    set_cursor(&editor, cx, 84);

    keys(cx, "home");
    let start = cursor(&editor, cx);
    assert!(start > 0 && start <= 84, "início da linha visual: {start}");
    let top = position(&editor, cx, start).y;
    keys(cx, "end");
    let end = cursor(&editor, cx);
    assert!(
        end >= 84 && end < source.len(),
        "fim da linha visual: {end}"
    );
    // Home depois de End volta à mesma linha visual, não à seguinte.
    keys(cx, "home");
    assert_eq!(cursor(&editor, cx), start);

    set_cursor(&editor, cx, 84);
    keys(cx, "down");
    let below = cursor(&editor, cx);
    assert!(below > 84 && below < source.len());
    assert!(position(&editor, cx, below).y > top);
    keys(cx, "up");
    assert_eq!(cursor(&editor, cx), 84);
    keys(cx, "shift-home");
    assert_eq!(selected(&editor, cx), source[start..84]);
}

#[gpui_kit::test]
fn control_arrows_move_by_word(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "um  dois, três");
    keys(cx, "ctrl-right ctrl-right");
    assert_eq!(cursor(&editor, cx), "um  dois".len());
    keys(cx, "ctrl-left");
    assert_eq!(cursor(&editor, cx), "um  ".len());
    keys(cx, "ctrl-shift-right");
    assert_eq!(selected(&editor, cx), "dois");
    keys(cx, "ctrl-end ctrl-backspace");
    assert_eq!(text(&editor, cx), "um  dois, ");
}

fn long_note(lines: usize) -> String {
    (0..lines)
        .map(|n| match n % 10 {
            0 => format!("## Seção {n}\n"),
            3 => format!("- [ ] tarefa {n} com [[Nota {n}]]\n"),
            _ => format!("Linha {n} com **negrito** e `código`.\n"),
        })
        .collect()
}

#[gpui_kit::test]
fn page_keys_move_about_one_screen_and_keep_the_caret_visible(cx: &mut TestAppContext) {
    let source = long_note(400);
    let (editor, cx) = open(cx, &source);
    let line_of = |offset: usize| source[..offset].matches('\n').count();
    let height = cx.update(|window, _| window.viewport_size().height);

    keys(cx, "pagedown");
    let first = cursor(&editor, cx);
    assert!(line_of(first) > 10, "linha {}", line_of(first));
    assert!(position(&editor, cx, first).y < height);
    keys(cx, "pagedown pagedown");
    let third = cursor(&editor, cx);
    assert!(line_of(third) > line_of(first) * 2);
    assert!(position(&editor, cx, third).y < height);
    keys(cx, "pageup pageup pageup pageup");
    assert_eq!(line_of(cursor(&editor, cx)), 0);

    keys(cx, "ctrl-end");
    assert_eq!(cursor(&editor, cx), source.len());
    settle(cx);
    assert!(position(&editor, cx, source.len()).y < height);
    type_text(cx, "no fim");
    assert_eq!(text(&editor, cx), format!("{source}no fim"));
    keys(cx, "ctrl-home");
    settle(cx);
    type_text(cx, "x");
    assert!(text(&editor, cx).starts_with("x## Seção 0"));
}

#[gpui_kit::test]
fn markers_are_hidden_outside_the_caret_block(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "## Título\n\ntexto **forte**\n\nfim");
    let hash = 0;
    let title = "## ".len();
    place(&editor, cx, "fim");
    let hidden = |editor: &Editor, cx: &mut VisualTestContext, from, to| {
        position(editor, cx, from).x == position(editor, cx, to).x
    };
    let strong = "## Título\n\ntexto ".len();
    assert!(hidden(&editor, cx, hash, title), "'## ' deveria sumir");
    assert!(
        hidden(&editor, cx, strong, strong + 2),
        "'**' deveria sumir"
    );

    set_cursor(&editor, cx, title);
    assert!(!hidden(&editor, cx, hash, title), "'## ' deveria aparecer");
    assert!(hidden(&editor, cx, strong, strong + 2));

    set_cursor(&editor, cx, strong);
    assert!(hidden(&editor, cx, hash, title));
    assert!(!hidden(&editor, cx, strong, strong + 2));

    // No modo Fonte tudo aparece; no de Leitura, nada.
    editor.update(cx, |editor, cx| editor.set_mode(EditorMode::Source, cx));
    settle(cx);
    assert!(!hidden(&editor, cx, hash, title));
    editor.update(cx, |editor, cx| editor.set_mode(EditorMode::Reading, cx));
    settle(cx);
    assert!(hidden(&editor, cx, strong, strong + 2));
}

#[gpui_kit::test]
fn clicks_place_the_caret_in_hidden_and_wrapped_text(cx: &mut TestAppContext) {
    let paragraph = "palavra ".repeat(20);
    let source = format!("# Um\n\n**negrito** aqui\n\n{paragraph}\n\n- item");
    let (editor, cx) = open(cx, &source);
    narrow(&editor, cx);
    place(&editor, cx, "item");

    // Bloco escondido: o clique cai no texto certo, depois dos marcadores.
    let target = source.find("grito").expect("alvo");
    let at = position(&editor, cx, target);
    click(cx, at);
    assert_eq!(cursor(&editor, cx), target);

    // Linha quebrada.
    let target = source.find(&paragraph).expect("alvo") + 8 * 9 + 3;
    let at = position(&editor, cx, target);
    click(cx, at);
    assert_eq!(cursor(&editor, cx), target);

    // Item de lista.
    let target = source.find("item").expect("alvo") + 2;
    let at = position(&editor, cx, target);
    click(cx, at);
    assert_eq!(cursor(&editor, cx), target);

    // Abaixo do último bloco vai para o fim.
    let height = cx.update(|window, _| window.viewport_size().height);
    click(cx, point(px(400.), height - px(4.)));
    assert_eq!(cursor(&editor, cx), source.len());
}

#[gpui_kit::test]
fn clicks_reach_table_cells(cx: &mut TestAppContext) {
    let source = "| a | b |\n|---|---|\n| um | **dois** |\n\nfim";
    let (editor, cx) = open(cx, source);
    place(&editor, cx, "fim");
    let target = source.find("ois").expect("alvo");
    let at = position(&editor, cx, target);
    click(cx, at);
    assert_eq!(cursor(&editor, cx), target);
    // Com o cursor dentro, a tabela vira texto cru e continua editável.
    type_text(cx, "X");
    assert_eq!(text(&editor, cx), source.replace("dois", "dXois"));
}

#[gpui_kit::test]
fn dragging_and_shift_clicking_select_text(cx: &mut TestAppContext) {
    let source = "primeira linha\n\nsegunda linha";
    let (editor, cx) = open(cx, source);
    let from = position(&editor, cx, 3);
    let to_offset = source.find("segunda").expect("alvo") + 4;
    let to = position(&editor, cx, to_offset);

    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    settle(cx);
    cx.simulate_mouse_move(to, Some(MouseButton::Left), Modifiers::default());
    settle(cx);
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    settle(cx);
    assert_eq!(selected(&editor, cx), source[3..to_offset]);

    // Soltar o botão encerra o arrasto.
    cx.simulate_mouse_move(from, None::<MouseButton>, Modifiers::default());
    settle(cx);
    assert_eq!(selected(&editor, cx), source[3..to_offset]);

    keys(cx, "ctrl-home");
    let at = position(&editor, cx, 8);
    cx.simulate_click(at, Modifiers::shift());
    settle(cx);
    assert_eq!(selected(&editor, cx), "primeira");
}

#[gpui_kit::test]
fn double_and_triple_click_select_word_and_line(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "um dois três\nquatro");
    let at = position(&editor, cx, 5);
    for (count, expected) in [(2, "dois"), (3, "um dois três")] {
        cx.simulate_event(gpui_kit::MouseDownEvent {
            position: at,
            button: MouseButton::Left,
            modifiers: Modifiers::default(),
            click_count: count,
            first_mouse: false,
        });
        cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
        settle(cx);
        assert_eq!(selected(&editor, cx), expected);
    }
}

#[gpui_kit::test]
fn copy_cut_and_paste(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "um **dois** três\r\n");
    keys(cx, "ctrl-shift-right ctrl-c");
    let clipboard = cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text()));
    assert_eq!(clipboard.as_deref(), Some("um"));

    keys(cx, "end");
    keys(cx, "ctrl-v");
    assert_eq!(text(&editor, cx), "um **dois** trêsum\r\n");

    keys(cx, "shift-home ctrl-x");
    assert_eq!(text(&editor, cx), "\r\n");
    keys(cx, "ctrl-v ctrl-v");
    assert_eq!(
        text(&editor, cx),
        "um **dois** trêsumum **dois** trêsum\r\n"
    );

    // O que vem de fora segue as quebras do documento.
    cx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string("a\nb".to_owned())));
    keys(cx, "ctrl-a ctrl-v");
    assert_eq!(text(&editor, cx), "a\r\nb");
}

#[gpui_kit::test]
fn undo_and_redo_from_the_keyboard(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "início");
    keys(cx, "ctrl-end");
    type_text(cx, " um dois");
    keys(cx, "ctrl-z");
    assert_eq!(text(&editor, cx), "início um ");
    keys(cx, "ctrl-z ctrl-z");
    assert_eq!(text(&editor, cx), "início");
    keys(cx, "ctrl-y ctrl-shift-z ctrl-y");
    assert_eq!(text(&editor, cx), "início um dois");
    assert_eq!(cursor(&editor, cx), "início um dois".len());
}

#[gpui_kit::test]
fn clicking_a_checkbox_toggles_the_task(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "intro\n\n- [ ] a\n- [x] b\n");
    let events = events(&editor, cx);
    // Unidades: 0 intro, 1 linha em branco, 2 e 3 as tarefas.
    let first = cx.debug_bounds("task-2").expect("checkbox");
    click(cx, first.center());
    assert_eq!(text(&editor, cx), "intro\n\n- [x] a\n- [x] b\n");
    assert_eq!(cursor(&editor, cx), 0, "marcar não move o cursor");
    let second = cx.debug_bounds("task-3").expect("checkbox");
    click(cx, second.center());
    assert_eq!(text(&editor, cx), "intro\n\n- [x] a\n- [ ] b\n");

    let toggles: Vec<_> = events
        .borrow()
        .iter()
        .filter(|event| **event != MarkdownEditorEvent::Changed)
        .cloned()
        .collect();
    assert_eq!(
        toggles,
        [
            MarkdownEditorEvent::TaskToggled {
                offset: "intro\n\n- [".len(),
                done: true
            },
            MarkdownEditorEvent::TaskToggled {
                offset: "intro\n\n- [ ] a\n- [".len(),
                done: false
            },
        ]
    );
    keys(cx, "ctrl-z ctrl-z");
    assert_eq!(text(&editor, cx), "intro\n\n- [ ] a\n- [x] b\n");
}

#[gpui_kit::test]
fn reference_links_are_rendered_and_clickable(cx: &mut TestAppContext) {
    let source = "[um][ref] fim\n\n- [Ref][]\n\n| [tres][ref] |\n|---|\n| ref |\n\n[ref]: http://exemplo.com\n\ncursor";
    let (editor, cx) = open(cx, source);
    let events = events(&editor, cx);
    place(&editor, cx, "cursor");

    for needle in ["um", "Ref", "tres"] {
        let inside = source.find(needle).expect("alvo") + 1;
        let at = position(&editor, cx, inside);
        click(cx, at);
    }
    let expected = MarkdownEditorEvent::LinkClicked("http://exemplo.com".to_owned());
    assert_eq!(*events.borrow(), vec![expected.clone(); 3]);

    // A definição digitada depois vale para o que já estava na tela.
    let definition = source.find("[ref]: ").expect("definição");
    editor.update(cx, |editor, cx| {
        editor.select(definition..definition + 1, cx)
    });
    keys(cx, "delete");
    place(&editor, cx, "cursor");
    events.borrow_mut().clear();
    let at = position(&editor, cx, 2);
    click(cx, at);
    assert_eq!(*events.borrow(), [], "sem definição não é link");

    set_cursor(&editor, cx, definition);
    type_text(cx, "[");
    place(&editor, cx, "cursor");
    assert_eq!(text(&editor, cx), source);
    events.borrow_mut().clear();
    for needle in ["um", "tres"] {
        let inside = source.find(needle).expect("alvo") + 1;
        let at = position(&editor, cx, inside);
        click(cx, at);
    }
    assert_eq!(*events.borrow(), vec![expected; 2]);
}

#[gpui_kit::test]
fn clicking_a_rendered_link_reports_its_target(cx: &mut TestAppContext) {
    let source = "[site](http://exemplo.com) e [[Outra nota|apelido]] fim\n\ncursor";
    let (editor, cx) = open(cx, source);
    let events = events(&editor, cx);
    let before = place(&editor, cx, "cursor");

    let at = position(&editor, cx, 2);
    click(cx, at);
    let wiki = source.find("apelido").expect("apelido") + 2;
    let at = position(&editor, cx, wiki);
    click(cx, at);
    assert_eq!(
        *events.borrow(),
        [
            MarkdownEditorEvent::LinkClicked("http://exemplo.com".to_owned()),
            MarkdownEditorEvent::WikiLinkClicked("Outra nota".to_owned()),
        ]
    );
    assert_eq!(cursor(&editor, cx), before);

    // Fora do link, o clique só move o cursor.
    let end = source.find("fim").expect("fim") + 2;
    let at = position(&editor, cx, end);
    click(cx, at);
    assert_eq!(cursor(&editor, cx), end);
    assert_eq!(events.borrow().len(), 2);

    // Com o bloco revelado, clicar no link edita; Ctrl+clique segue.
    let at = position(&editor, cx, 2);
    click(cx, at);
    assert_eq!(cursor(&editor, cx), 2);
    assert_eq!(events.borrow().len(), 2);
    let at = position(&editor, cx, 3);
    cx.simulate_click(at, Modifiers::control());
    settle(cx);
    assert_eq!(events.borrow().len(), 3);
}

#[gpui_kit::test]
fn reading_mode_never_edits(cx: &mut TestAppContext) {
    let source = "- [ ] tarefa\n\ntexto";
    let (editor, cx) = open(cx, source);
    editor.update(cx, |editor, cx| editor.set_mode(EditorMode::Reading, cx));
    settle(cx);
    type_text(cx, "abc");
    keys(cx, "enter backspace delete tab ctrl-a ctrl-x ctrl-v ctrl-z");
    let checkbox = cx.debug_bounds("task-0").expect("checkbox");
    click(cx, checkbox.center());
    assert_eq!(text(&editor, cx), source);
    keys(cx, "ctrl-a ctrl-c");
    let clipboard = cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text()));
    assert_eq!(clipboard.as_deref(), Some(source));
}

#[gpui_kit::test]
fn ime_composition_is_one_edit_with_utf16_offsets(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "👍 ");
    keys(cx, "ctrl-end");
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            // Tecla morta: primeiro o acento em composição, depois a letra.
            editor.replace_and_mark_text_in_range(None, "´", Some(1..1), window, cx);
            assert_eq!(editor.marked_text_range(window, cx), Some(3..4));
            editor.replace_text_in_range(None, "á", window, cx);
            assert_eq!(editor.marked_text_range(window, cx), None);
            let selection = editor.selected_text_range(false, window, cx);
            assert_eq!(selection.map(|s| s.range), Some(4..4));
            let mut adjusted = None;
            assert_eq!(
                editor
                    .text_for_range(0..2, &mut adjusted, window, cx)
                    .as_deref(),
                Some("👍")
            );
        });
    });
    settle(cx);
    assert_eq!(text(&editor, cx), "👍 á");
    keys(cx, "ctrl-z");
    assert_eq!(text(&editor, cx), "👍 ");
}

#[gpui_kit::test]
fn accented_input_arrives_as_typed(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "");
    type_text(cx, "á ã ç ê");
    assert_eq!(text(&editor, cx), "á ã ç ê");
}

#[gpui_kit::test]
fn tab_indents_lines(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "- a\n- b\n");
    keys(cx, "down tab");
    assert_eq!(text(&editor, cx), "- a\n\t- b\n");
    keys(cx, "shift-tab ctrl-a tab");
    assert_eq!(text(&editor, cx), "\t- a\n\t- b\n");
    keys(cx, "shift-tab");
    assert_eq!(text(&editor, cx), "- a\n- b\n");
}

#[gpui_kit::test]
fn external_reload_replaces_the_text_without_an_event(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "antigo texto longo");
    let events = events(&editor, cx);
    keys(cx, "ctrl-end");
    editor.update(cx, |editor, cx| editor.set_text("novo ç", cx));
    settle(cx);
    assert_eq!(text(&editor, cx), "novo ç");
    assert_eq!(cursor(&editor, cx), "novo ç".len());
    keys(cx, "ctrl-z");
    assert_eq!(text(&editor, cx), "novo ç");
    assert!(events.borrow().is_empty());
}

#[gpui_kit::test]
fn embeds_and_images_use_the_resolvers(cx: &mut TestAppContext) {
    let source = "![[nota]]\n\n![x](pasta/a%20b.png)\n\nfim";
    cx.update(gpui_kit::init);
    let asked = Rc::new(RefCell::new(Vec::new()));
    let (editor, cx) = {
        let asked = asked.clone();
        let (editor, cx) = cx.add_window_view(move |window, cx| {
            let mut editor = MarkdownEditor::new(source, cx);
            let embeds = asked.clone();
            editor.set_embed_resolver(move |target| {
                embeds.borrow_mut().push(format!("embed:{target}"));
                Some("# Embutida\n\n- item".to_owned())
            });
            let images = asked.clone();
            editor.set_image_resolver(move |target| {
                images.borrow_mut().push(format!("imagem:{target}"));
                None
            });
            window.focus(&editor.focus_handle(cx), cx);
            editor
        });
        (editor, cx)
    };
    place(&editor, cx, "fim");
    assert!(asked.borrow().contains(&"embed:nota".to_owned()));
    assert!(asked.borrow().contains(&"imagem:pasta/a b.png".to_owned()));
    // Com o cursor no embed, volta o texto cru.
    set_cursor(&editor, cx, 3);
    position(&editor, cx, 3);
    assert_eq!(text(&editor, cx), source);
}

#[gpui_kit::test]
fn arrows_scroll_a_long_note_without_losing_the_column(cx: &mut TestAppContext) {
    let source = "abcdefgh

"
    .repeat(200);
    let (editor, cx) = open(cx, &source);
    let height = cx.update(|window, _| window.viewport_size().height);
    set_cursor(&editor, cx, 5);
    // Cada bloco ocupa uma linha de texto e uma em branco, de 10 bytes ao todo.
    for block in 1..=80 {
        keys(cx, "down down");
        assert_eq!(cursor(&editor, cx), block * 10 + 5, "bloco {block}");
        let at = cursor(&editor, cx);
        assert!(position(&editor, cx, at).y < height);
    }
    for block in (0..80).rev() {
        keys(cx, "up up");
        assert_eq!(cursor(&editor, cx), block * 10 + 5, "bloco {block}");
        let at = cursor(&editor, cx);
        assert!(position(&editor, cx, at).y > px(0.));
    }
}

/// Garante que a primeira letra de `word` não sai do lugar quando o cursor
/// entra na linha.
fn assert_reveal_keeps_x(editor: &Editor, cx: &mut VisualTestContext, word: &str) {
    let at = editor
        .read_with(cx, |editor, _| editor.text().find(word))
        .unwrap_or_else(|| panic!("texto sem {word:?}"));
    place(editor, cx, "fim");
    let hidden = position(editor, cx, at).x;
    set_cursor(editor, cx, at);
    let revealed = position(editor, cx, at).x;
    assert!(
        (revealed - hidden).abs() < px(1.),
        "{word}: {hidden:?} -> {revealed:?}"
    );
}

#[gpui_kit::test]
fn revealing_a_list_item_keeps_its_text_in_place(cx: &mut TestAppContext) {
    let source = "- item

- [ ] tarefa

1. um
  - filho

fim";
    let (editor, cx) = open(cx, source);
    for word in ["item", "tarefa", "um", "filho"] {
        assert_reveal_keeps_x(&editor, cx, word);
    }
}

#[gpui_kit::test]
fn revealing_headings_and_quotes_keeps_their_text_in_place(cx: &mut TestAppContext) {
    let source = "# h1

## h2

### h3

#### h4

##### h5

###### h6

> citada
> segunda

> > dupla

> - itemcitado

> ## titulocitado

fim";
    let (editor, cx) = open(cx, source);
    for word in [
        "h1",
        "h2",
        "h3",
        "h4",
        "h5",
        "h6",
        "citada",
        "segunda",
        "dupla",
        "itemcitado",
        "titulocitado",
    ] {
        assert_reveal_keeps_x(&editor, cx, word);
    }
}

#[gpui_kit::test]
fn remote_images_are_never_resolved(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let asked = Rc::new(RefCell::new(Vec::new()));
    let seen = asked.clone();
    let source = "![a](https://exemplo.com/a.png)\n\ntexto ![b](https://exemplo.com/b.png)\n\nfim";
    let (editor, cx) = cx.add_window_view(move |_, cx| {
        let mut editor = MarkdownEditor::new(source, cx);
        editor.set_image_resolver(move |target| {
            seen.borrow_mut().push(target.to_owned());
            None
        });
        editor
    });
    settle(cx);
    assert!(asked.borrow().is_empty());
    assert_eq!(text(&editor, cx), source);
}

#[gpui_kit::test]
fn list_keys_continue_end_and_nest_items(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "");
    type_text(cx, "- [ ] um");
    keys(cx, "enter");
    type_text(cx, "dois");
    keys(cx, "enter");
    keys(cx, "tab");
    assert_eq!(text(&editor, cx), "- [ ] um\n- [ ] dois\n\t- [ ] ");
    keys(cx, "shift-tab enter");
    assert_eq!(text(&editor, cx), "- [ ] um\n- [ ] dois\n");

    editor.update(cx, |editor, cx| editor.set_text("1. um", cx));
    settle(cx);
    keys(cx, "ctrl-end enter");
    assert_eq!(text(&editor, cx), "1. um\n2. ");
    keys(cx, "backspace");
    assert_eq!(text(&editor, cx), "1. um\n");
    keys(cx, "ctrl-z");
    assert_eq!(text(&editor, cx), "1. um\n2. ");

    editor.update(cx, |editor, cx| editor.set_text("> citação", cx));
    settle(cx);
    keys(cx, "ctrl-end shift-enter");
    assert_eq!(text(&editor, cx), "> citação\n");
    keys(cx, "ctrl-z enter");
    assert_eq!(text(&editor, cx), "> citação\n> ");
}

#[gpui_kit::test]
fn list_keys_leave_code_blocks_alone(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "```\n- a\n> b\n```\n");
    place(&editor, cx, "\n> b");
    keys(cx, "enter");
    assert_eq!(text(&editor, cx), "```\n- a\n\n> b\n```\n");
    keys(cx, "ctrl-z");
    set_cursor(&editor, cx, "```\n- ".len());
    keys(cx, "backspace");
    assert_eq!(text(&editor, cx), "```\n-a\n> b\n```\n");
    keys(cx, "ctrl-z tab");
    assert_eq!(text(&editor, cx), "```\n- \ta\n> b\n```\n");
}

fn advance(cx: &mut VisualTestContext, milliseconds: u64) {
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(milliseconds));
    settle(cx);
}

fn caret_shown(editor: &Editor, cx: &mut VisualTestContext) -> bool {
    editor.read_with(cx, |editor, _| editor.caret_visible())
}

#[gpui_kit::test]
fn the_caret_blinks_only_while_idle(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "texto");
    cx.update(|window, _| window.activate_window());
    settle(cx);
    assert!(caret_shown(&editor, cx));
    advance(cx, 550);
    assert!(!caret_shown(&editor, cx));
    advance(cx, 550);
    assert!(caret_shown(&editor, cx));
    advance(cx, 550);
    assert!(!caret_shown(&editor, cx));
    // Digitar mostra o cursor na hora e reinicia a espera.
    type_text(cx, "a");
    assert!(caret_shown(&editor, cx));
    advance(cx, 300);
    keys(cx, "right");
    advance(cx, 300);
    assert!(caret_shown(&editor, cx));
    advance(cx, 300);
    assert!(!caret_shown(&editor, cx));

    // Sem edição possível não há o que piscar.
    editor.update(cx, |editor, cx| editor.set_mode(EditorMode::Reading, cx));
    settle(cx);
    advance(cx, 550);
    assert!(caret_shown(&editor, cx));
}

#[gpui_kit::test]
fn dragging_past_the_edge_scrolls_and_extends_the_selection(cx: &mut TestAppContext) {
    let source = long_note(400);
    let (editor, cx) = open(cx, &source);
    let height = cx.update(|window, _| window.viewport_size().height);
    let line_of = |offset: usize| source[..offset].matches('\n').count();
    let head = |editor: &Editor, cx: &mut VisualTestContext| line_of(cursor(editor, cx));

    let from = position(&editor, cx, 3);
    let below = point(from.x, height + px(40.));
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    settle(cx);
    cx.simulate_mouse_move(below, Some(MouseButton::Left), Modifiers::default());
    settle(cx);
    let first = head(&editor, cx);
    // O ponteiro fica parado: quem rola é o temporizador.
    for _ in 0..60 {
        advance(cx, 20);
    }
    let later = head(&editor, cx);
    assert!(later > first + 20, "{first} -> {later}");
    assert_eq!(editor.read_with(cx, |e, _| e.selection().start), 3);

    // Para cima, volta.
    let above = point(from.x, px(-40.));
    cx.simulate_mouse_move(above, Some(MouseButton::Left), Modifiers::default());
    settle(cx);
    for _ in 0..60 {
        advance(cx, 20);
    }
    assert!(head(&editor, cx) < later - 20);

    cx.simulate_mouse_up(above, MouseButton::Left, Modifiers::default());
    settle(cx);
    let released = cursor(&editor, cx);
    for _ in 0..20 {
        advance(cx, 20);
    }
    assert_eq!(cursor(&editor, cx), released);
}

#[gpui_kit::test]
fn task_fields_show_as_chips_outside_the_task_line(cx: &mut TestAppContext) {
    let source =
        "- [ ] pagar [due:: 2000-01-01] [priority:: high] fim\n\n- [ ] [id:: x] depois\n\ncursor";
    let (editor, cx) = open(cx, source);
    let field = source.find("[due").expect("campo");
    let after = source.find(" [priority").expect("campo");
    let end = source.find("fim").expect("fim");
    place(&editor, cx, "cursor");

    let width = |editor: &Editor, cx: &mut VisualTestContext| {
        position(editor, cx, after).x - position(editor, cx, field).x
    };
    let chip = width(&editor, cx);
    // Os rótulos vêm do app.
    editor.update(cx, |editor, cx| {
        let labels = EditorLabels {
            due: "prazo para entregar".into(),
            ..EditorLabels::default()
        };
        editor.set_labels(labels, cx);
        editor.set_today("2026-12-10", cx);
    });
    settle(cx);
    assert!(width(&editor, cx) > chip + px(40.));

    // Selecionar e clicar continuam caindo no lugar certo.
    keys(cx, "ctrl-a");
    set_cursor(&editor, cx, source.len());
    let at = position(&editor, cx, end + 1);
    click(cx, at);
    assert_eq!(cursor(&editor, cx), end + 1);

    // Na linha da tarefa volta o texto cru.
    set_cursor(&editor, cx, field);
    let raw = width(&editor, cx);
    set_cursor(&editor, cx, source.len());
    editor.update(cx, |editor, cx| editor.set_mode(EditorMode::Source, cx));
    settle(cx);
    set_cursor(&editor, cx, field);
    assert!(position(&editor, cx, after).x > position(&editor, cx, field).x);
    assert!(raw > px(100.));
    assert_eq!(text(&editor, cx), source);
}

type Calls = Rc<RefCell<Vec<String>>>;

/// Um editor cujos resolvedores anotam cada chamada.
fn open_with_resources<'a>(
    cx: &'a mut TestAppContext,
    source: &str,
    embeds: &'static [(&'static str, &'static str)],
) -> (Editor, Calls, &'a mut VisualTestContext) {
    cx.update(gpui_kit::init);
    let calls: Calls = Rc::default();
    let seen = calls.clone();
    let source = source.to_owned();
    let (editor, cx) = cx.add_window_view(move |window, cx| {
        let mut editor = MarkdownEditor::new(source, cx);
        let log = seen.clone();
        editor.set_embed_resolver(move |target| {
            log.borrow_mut().push(target.to_owned());
            embeds
                .iter()
                .find(|(name, _)| *name == target)
                .map(|(_, content)| (*content).to_owned())
        });
        let log = seen.clone();
        editor.set_image_resolver(move |target| {
            log.borrow_mut().push(target.to_owned());
            None
        });
        window.focus(&editor.focus_handle(cx), cx);
        editor
    });
    settle(cx);
    (editor, calls, cx)
}

#[gpui_kit::test]
fn resolvers_are_asked_once_per_target(cx: &mut TestAppContext) {
    let source =
        "inicio\n\n![[nota]]\n\n![[nota]]\n\n![x](a.png)\n\ntexto ![y](a.png)\n\n![[falta]]";
    let (editor, calls, cx) = open_with_resources(cx, source, &[("nota", "conteudo")]);
    let sorted = |calls: &Calls| {
        let mut calls = calls.borrow().clone();
        calls.sort();
        calls
    };
    type_text(cx, "abc");
    keys(cx, "down down ctrl-end ctrl-home");
    assert_eq!(sorted(&calls), ["a.png", "falta", "nota"]);

    editor.update(cx, |editor, cx| editor.invalidate_resources(cx));
    settle(cx);
    assert_eq!(calls.borrow().len(), 6);

    editor.update(cx, |editor, cx| editor.set_text("![[nota]]\n\nfim", cx));
    settle(cx);
    keys(cx, "ctrl-end");
    assert_eq!(calls.borrow().len(), 7);
    // Recarregar o mesmo texto também descarta o que estava guardado.
    editor.update(cx, |editor, cx| editor.set_text("![[nota]]\n\nfim", cx));
    settle(cx);
    assert_eq!(calls.borrow().len(), 8);
}

#[gpui_kit::test]
fn embeds_that_include_each_other_stop_at_depth_three(cx: &mut TestAppContext) {
    let embeds = &[
        ("a", "dentro de a\n\n![[b]]"),
        ("b", "dentro de b\n\n![[a]]"),
    ];
    let (editor, calls, cx) = open_with_resources(cx, "![[a]]\n\nfim", embeds);
    set_cursor(&editor, cx, "![[a]]\n\n".len());
    assert!(cx.debug_bounds("embed-3").is_some());
    assert!(cx.debug_bounds("embed-4").is_none());
    assert!(cx.debug_bounds("embed-limit").is_some());
    assert_eq!(*calls.borrow(), ["a", "b"]);
}

fn status(editor: &Editor, cx: &mut VisualTestContext) -> Option<(usize, usize)> {
    editor.read_with(cx, |editor, _| editor.find_status())
}

fn click_on(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} não foi desenhado"));
    click(cx, bounds.center());
}

#[gpui_kit::test]
fn find_walks_through_matches(cx: &mut TestAppContext) {
    let source = "Ação aqui\n\n**ação** ali\n\nfim AÇÃO";
    let (editor, cx) = open(cx, source);
    let at = |nth: usize| {
        source
            .to_lowercase()
            .match_indices("ação")
            .nth(nth)
            .map(|m| m.0)
    };

    keys(cx, "ctrl-f");
    type_text(cx, "ação");
    assert_eq!(status(&editor, cx), Some((1, 3)));
    assert_eq!(selected(&editor, cx), "Ação");
    keys(cx, "enter");
    assert_eq!(status(&editor, cx), Some((2, 3)));
    assert_eq!(Some(cursor(&editor, cx)), at(1).map(|at| at + "ação".len()));
    keys(cx, "enter enter");
    assert_eq!(status(&editor, cx), Some((1, 3)));
    keys(cx, "shift-enter");
    assert_eq!(status(&editor, cx), Some((3, 3)));
    keys(cx, "f3");
    assert_eq!(status(&editor, cx), Some((1, 3)));
    keys(cx, "shift-f3");
    assert_eq!(status(&editor, cx), Some((3, 3)));

    click_on(cx, "find-case");
    assert_eq!(status(&editor, cx), Some((1, 1)));
    assert_eq!(selected(&editor, cx), "ação");

    // Escape fecha e devolve o teclado à nota, que não mudou.
    keys(cx, "escape");
    assert_eq!(status(&editor, cx), None);
    assert_eq!(text(&editor, cx), source);
    keys(cx, "ctrl-home");
    type_text(cx, "x");
    assert_eq!(text(&editor, cx), format!("x{source}"));
}

#[gpui_kit::test]
fn typing_in_the_search_field_never_edits_the_note(cx: &mut TestAppContext) {
    let source = "- um\n- dois";
    let (editor, cx) = open(cx, source);
    keys(cx, "ctrl-f");
    type_text(cx, "nada");
    let caret = cursor(&editor, cx);
    keys(cx, "left right up down home end");
    assert_eq!(cursor(&editor, cx), caret);
    keys(cx, "backspace tab shift-tab ctrl-z ctrl-a delete");
    assert_eq!(text(&editor, cx), source);
    assert_eq!(status(&editor, cx), Some((0, 0)));
}

#[gpui_kit::test]
fn replace_one_or_all_with_a_single_undo_step(cx: &mut TestAppContext) {
    let source = "um gato\r\n\r\ngato e **gato**";
    let (editor, cx) = open(cx, source);
    let events = events(&editor, cx);
    keys(cx, "ctrl-h");
    type_text(cx, "gato");
    click_on(cx, "find-replacement");
    type_text(cx, "cão");
    click_on(cx, "find-replace-one");
    assert_eq!(text(&editor, cx), "um cão\r\n\r\ngato e **gato**");
    assert_eq!(status(&editor, cx), Some((1, 2)));
    click_on(cx, "find-replace-all");
    assert_eq!(text(&editor, cx), "um cão\r\n\r\ncão e **cão**");
    assert_eq!(status(&editor, cx), Some((0, 0)));
    assert_eq!(events.borrow().len(), 2);
    keys(cx, "escape ctrl-z");
    assert_eq!(text(&editor, cx), "um cão\r\n\r\ngato e **gato**");
    keys(cx, "ctrl-z");
    assert_eq!(text(&editor, cx), source);
}

#[gpui_kit::test]
fn reading_mode_searches_but_does_not_replace(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "gato gato");
    editor.update(cx, |editor, cx| editor.set_mode(EditorMode::Reading, cx));
    settle(cx);
    keys(cx, "ctrl-h");
    type_text(cx, "gato");
    assert_eq!(status(&editor, cx), Some((1, 2)));
    assert!(cx.debug_bounds("find-replace-all").is_none());
}

#[gpui_kit::test]
fn format_commands_edit_the_selection_in_one_step(cx: &mut TestAppContext) {
    let (editor, cx) = open(
        cx,
        "um dois três

outra",
    );
    let events = events(&editor, cx);
    let at = place(&editor, cx, "dois");
    editor.update(cx, |editor, cx| editor.select(at..at + 4, cx));
    editor.update(cx, |editor, cx| editor.format(Format::Bold, cx));
    settle(cx);
    assert_eq!(
        text(&editor, cx),
        "um **dois** três

outra"
    );
    assert_eq!(selected(&editor, cx), "dois");
    assert_eq!(*events.borrow(), [MarkdownEditorEvent::Changed]);

    // Alternar de novo desfaz a marcação; o teclado desfaz um passo por vez.
    editor.update(cx, |editor, cx| editor.format(Format::Bold, cx));
    settle(cx);
    assert_eq!(
        text(&editor, cx),
        "um dois três

outra"
    );
    keys(cx, "ctrl-z");
    assert_eq!(
        text(&editor, cx),
        "um **dois** três

outra"
    );
    keys(cx, "ctrl-z");
    assert_eq!(
        text(&editor, cx),
        "um dois três

outra"
    );

    place(&editor, cx, "outra");
    editor.update(cx, |editor, cx| editor.format(Format::TaskList, cx));
    settle(cx);
    type_text(cx, "nova ");
    assert_eq!(
        text(&editor, cx),
        "um dois três

- [ ] nova outra"
    );
}

#[gpui_kit::test]
fn reading_mode_ignores_format_commands(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "um dois");
    editor.update(cx, |editor, cx| {
        editor.set_mode(EditorMode::Reading, cx);
        editor.select(0..2, cx);
        editor.format(Format::Italic, cx);
        editor.format(Format::Heading(1), cx);
    });
    settle(cx);
    assert_eq!(text(&editor, cx), "um dois");
}

gpui_kit::actions!(editor_test, [CloseApp]);

/// O editor dentro de um app que também usa o Escape.
struct App {
    editor: Editor,
    closed: Rc<RefCell<usize>>,
}

impl Render for App {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let closed = self.closed.clone();
        div()
            .size_full()
            .key_context("App")
            .on_action(move |_: &CloseApp, _, _| *closed.borrow_mut() += 1)
            .child(self.editor.clone())
    }
}

#[gpui_kit::test]
fn escape_reaches_the_app_when_the_search_is_closed(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let closed = Rc::new(RefCell::new(0));
    let sink = closed.clone();
    let (_app, cx) = cx.add_window_view(|window, cx| {
        let editor = cx.new(|cx| MarkdownEditor::new("texto", cx));
        window.focus(&editor.focus_handle(cx), cx);
        cx.bind_keys([KeyBinding::new("escape", CloseApp, Some("App"))]);
        App {
            editor,
            closed: sink,
        }
    });
    settle(cx);
    keys(cx, "escape");
    assert_eq!(*closed.borrow(), 1);
    // Com a busca aberta, o primeiro Escape é dela.
    keys(cx, "ctrl-f");
    keys(cx, "escape");
    assert_eq!(*closed.borrow(), 1);
    keys(cx, "escape");
    assert_eq!(*closed.borrow(), 2);
}

#[gpui_kit::test]
fn next_match_starts_from_where_the_cursor_was_moved(cx: &mut TestAppContext) {
    let (editor, cx) = open(
        cx,
        "um a
dois a
três a
fim",
    );
    keys(cx, "ctrl-f");
    type_text(cx, "a");
    assert_eq!(status(&editor, cx), Some((1, 3)));
    place(&editor, cx, "fim");
    keys(cx, "shift-f3");
    assert_eq!(status(&editor, cx), Some((3, 3)));
    place(&editor, cx, "dois");
    keys(cx, "f3");
    assert_eq!(status(&editor, cx), Some((2, 3)));
}

#[gpui_kit::test]
fn frontmatter_shows_as_properties_until_the_caret_enters_it(cx: &mut TestAppContext) {
    const NOTE: &str = "---
title: Ata
tags: [a, b]
---
Primeira linha
";
    let (editor, cx) = open(cx, NOTE);
    let body = NOTE.find("Primeira").unwrap();
    // Abre com o cursor no corpo, e o bloco como propriedades.
    assert_eq!(cursor(&editor, cx), body);
    let shown = cx.debug_bounds("properties").expect("propriedades");

    // Um clique no bloco revela o YAML.
    click(cx, shown.center());
    assert!(cursor(&editor, cx) < body);
    assert!(cx.debug_bounds("properties").is_none());

    // Voltando ao corpo e subindo, o cursor entra no bloco outra vez.
    set_cursor(&editor, cx, body);
    assert!(cx.debug_bounds("properties").is_some());
    keys(cx, "up");
    assert!(cursor(&editor, cx) < body);
    assert!(cx.debug_bounds("properties").is_none());
    assert_eq!(text(&editor, cx), NOTE);

    // Em leitura continuam sendo propriedades.
    set_cursor(&editor, cx, 4);
    editor.update(cx, |editor, cx| editor.set_mode(EditorMode::Reading, cx));
    settle(cx);
    assert!(cx.debug_bounds("properties").is_some());
}
