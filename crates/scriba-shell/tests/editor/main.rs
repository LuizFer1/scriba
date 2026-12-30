//! Testes do editor numa janela sem tela, com teclado e mouse simulados.

use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AppContext as _, ClipboardItem, Context, Entity, EntityInputHandler as _, Focusable as _,
    InteractiveElement as _, IntoElement, KeyBinding, Modifiers, MouseButton, ParentElement as _,
    Pixels, Point, Render, ScrollDelta, ScrollEvent, Styled as _, TestAppContext,
    VisualTestContext, Window, div, point, px,
};
use scriba_core::preview::InlineField;
use scriba_core::vault::VaultPath;
use scriba_shell::editor::{
    Chip, ChipContext, EditorAppearance, EditorLabels, EditorMode, EditorOptions, EmbedFile,
    EmbedRenderer, Format, InlineFields, MarkdownEditor, MarkdownEditorEvent,
};
use unicode_segmentation::UnicodeSegmentation as _;

type Editor = Entity<MarkdownEditor>;

/// Etiquetas com o nome e o valor como escritos, no lugar das do app.
const FIELDS: InlineFields = InlineFields {
    names: &["due", "priority", "id"],
    chip: written,
};

fn written(field: &InlineField, _: &ChipContext) -> Chip {
    Chip {
        text: format!("{}\u{a0}{}", field.name, field.value),
        alert: false,
    }
}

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

fn long_note(lines: usize) -> String {
    (0..lines)
        .map(|n| match n % 10 {
            0 => format!("## Seção {n}\n"),
            3 => format!("- [ ] tarefa {n} com [[Nota {n}]]\n"),
            _ => format!("Linha {n} com **negrito** e `código`.\n"),
        })
        .collect()
}

mod callouts;
mod code_view;
mod complete;
mod controls;
mod find;
mod folds;
mod header;
mod lists;
mod media;
mod mouse;
mod pairs;
mod paste;
mod properties;
mod source;
mod still;
mod typing;
