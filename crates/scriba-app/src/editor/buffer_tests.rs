use super::*;

fn buffer(text: &str, caret: usize) -> Buffer {
    let mut buffer = Buffer::new(text.to_owned());
    buffer.set_selection(caret, caret);
    buffer
}

fn typed(buffer: &mut Buffer, text: &str) {
    for c in text.chars() {
        buffer.insert(&c.to_string(), EditKind::Typing);
    }
}

#[test]
fn new_buffer_keeps_the_text_untouched() {
    let text = "a\r\nb\n\tç  \n";
    assert_eq!(Buffer::new(text.to_owned()).text(), text);
}

#[test]
fn typing_replaces_the_selection() {
    let mut buffer = buffer("abcd", 0);
    buffer.set_selection(1, 3);
    buffer.insert("X", EditKind::Typing);
    assert_eq!(buffer.text(), "aXd");
    assert_eq!(buffer.selection(), Selection::caret(2));
}

#[test]
fn selection_stays_on_character_boundaries() {
    let mut buffer = Buffer::new("aç\r\nb".to_owned());
    buffer.set_selection(2, 99);
    assert_eq!(buffer.selection().anchor, 1);
    assert_eq!(buffer.selection().head, 6);
    buffer.set_selection(4, 4);
    assert_eq!(buffer.selection().head, 3, "nunca entre \\r e \\n");
}

#[test]
fn backspace_and_delete_take_whole_graphemes_and_crlf() {
    let mut buffer = buffer("a👍🏽\r\nb", "a👍🏽\r\n".len());
    assert!(buffer.backspace());
    assert_eq!(buffer.text(), "a👍🏽b");
    assert!(buffer.backspace());
    assert_eq!(buffer.text(), "ab");
    buffer.set_selection(0, 0);
    assert!(!buffer.backspace());
    assert!(buffer.delete());
    assert_eq!(buffer.text(), "b");
    buffer.set_selection(1, 1);
    assert!(!buffer.delete());
}

#[test]
fn word_movement_and_deletion() {
    let text = "um  dois, três\nfim";
    let buffer_ = Buffer::new(text.to_owned());
    assert_eq!(buffer_.next_word(0), 2);
    assert_eq!(buffer_.next_word(2), "um  dois".len());
    assert_eq!(buffer_.prev_word(text.len()), text.find("fim").unwrap());
    assert_eq!(buffer_.word_at(5), 4..8);
    assert_eq!(buffer_.line_at(2), 0.."um  dois, três".len());

    let mut buffer_ = buffer(text, "um  dois".len());
    assert!(buffer_.backspace_word());
    assert_eq!(buffer_.text(), "um  , três\nfim");
    buffer_.set_selection(0, 0);
    assert!(buffer_.delete_word());
    assert_eq!(buffer_.text(), "  , três\nfim");
}

const ID: &str = " [id:: x]";

/// Os textos pelos quais o desfazer passa, do atual ao primeiro.
fn undone(buffer: &mut Buffer) -> Vec<String> {
    let mut states = vec![buffer.text().to_owned()];
    while buffer.undo() {
        states.push(buffer.text().to_owned());
    }
    states
}

#[test]
fn a_permanent_insert_survives_undo_while_the_task_exists() {
    let task = "- [ ] um dois";
    let mut control = buffer("", 0);
    typed(&mut control, task);
    let plain = undone(&mut control);

    let mut buffer = buffer("", 0);
    typed(&mut buffer, task);
    buffer.insert_permanent(task.len(), ID);
    assert_eq!(buffer.text(), "- [ ] um dois [id:: x]");
    assert_eq!(buffer.selection().head, task.len(), "o cursor não pula");
    let states = undone(&mut buffer);
    // Tirando o trecho, é o mesmo histórico de sempre.
    let without: Vec<_> = states.iter().map(|text| text.replace(ID, "")).collect();
    assert_eq!(without, plain);
    for text in &states {
        let is_task = in_task(&text.replace(ID, ""), 0);
        assert_eq!(text.contains(ID), is_task, "{text:?}");
    }
    while buffer.redo() {}
    assert_eq!(buffer.text(), "- [ ] um dois [id:: x]");
}

#[test]
fn a_permanent_insert_stays_on_its_line_through_other_edits() {
    // Enter depois da tarefa.
    let mut after_enter = buffer("- [ ] a", 7);
    after_enter.insert("\n- [ ] ", EditKind::Other);
    after_enter.insert_permanent(7, ID);
    assert!(after_enter.undo());
    assert_eq!(after_enter.text(), "- [ ] a [id:: x]");

    // Apagar o fim da linha.
    let mut after_delete = buffer("- [ ] abc\nfim", 9);
    assert!(after_delete.backspace());
    after_delete.insert_permanent(8, ID);
    assert!(after_delete.undo());
    assert_eq!(after_delete.text(), "- [ ] abc [id:: x]\nfim");

    // A linha inteira reescrita, como faz a troca vinda de fora.
    let old = "- [ ] a 📅 2026-01-02\n";
    let mut rewritten = buffer(old, 0);
    rewritten.replace(
        0..old.len(),
        "- [ ] a [due:: 2026-01-02]\n",
        EditKind::Other,
    );
    rewritten.insert_permanent("- [ ] a [due:: 2026-01-02]".len(), ID);
    assert!(rewritten.undo());
    assert_eq!(rewritten.text(), "- [ ] a 📅 2026-01-02 [id:: x]\n");

    // Colar a tarefa pronta: desfazer a leva inteira, sem resto.
    let mut pasted = buffer("antes\n", 6);
    pasted.paste("- [ ] colada\ndepois");
    pasted.insert_permanent("antes\n- [ ] colada".len(), ID);
    assert!(pasted.undo());
    assert_eq!(pasted.text(), "antes\n");
    assert!(pasted.redo());
    assert_eq!(pasted.text(), "antes\n- [ ] colada [id:: x]\ndepois");
}

#[test]
fn undo_groups_a_word_and_redo_restores_it() {
    let mut buffer = buffer("", 0);
    typed(&mut buffer, "um dois");
    assert!(buffer.undo());
    assert_eq!(buffer.text(), "um ");
    assert!(buffer.undo());
    assert_eq!(buffer.text(), "");
    assert!(!buffer.undo());
    assert!(buffer.redo());
    assert!(buffer.redo());
    assert_eq!(buffer.text(), "um dois");
    assert_eq!(buffer.selection(), Selection::caret(7));
    assert!(!buffer.redo());
}

#[test]
fn moving_the_caret_breaks_the_undo_group() {
    let mut buffer = buffer("", 0);
    typed(&mut buffer, "ab");
    buffer.set_selection(0, 0);
    typed(&mut buffer, "c");
    buffer.undo();
    assert_eq!(buffer.text(), "ab");
    assert_eq!(buffer.selection(), Selection::caret(0));
}

#[test]
fn deletions_group_and_other_edits_stand_alone() {
    let mut buffer = buffer("abc", 3);
    buffer.backspace();
    buffer.backspace();
    buffer.paste("XY");
    assert_eq!(buffer.text(), "aXY");
    buffer.undo();
    assert_eq!(buffer.text(), "a");
    buffer.undo();
    assert_eq!(buffer.text(), "abc");
}

#[test]
fn a_new_edit_discards_the_redo_stack() {
    let mut buffer = buffer("", 0);
    typed(&mut buffer, "a");
    buffer.undo();
    typed(&mut buffer, "b");
    assert!(!buffer.redo());
    assert_eq!(buffer.text(), "b");
}

#[test]
fn a_composition_is_a_single_undo_step() {
    let mut buffer = buffer("x", 1);
    buffer.begin_group();
    buffer.replace(1..1, "´", EditKind::Typing);
    buffer.replace(1..3, "á", EditKind::Typing);
    buffer.end_group();
    assert_eq!(buffer.text(), "xá");
    buffer.undo();
    assert_eq!(buffer.text(), "x");
}

#[test]
fn pasted_newlines_follow_the_document() {
    let mut crlf = buffer("a\r\n", 3);
    assert_eq!(crlf.eol(), "\r\n");
    crlf.paste("b\nc\r\nd");
    assert_eq!(crlf.text(), "a\r\nb\r\nc\r\nd");

    let mut lf = buffer("a\n", 2);
    assert_eq!(lf.eol(), "\n");
    lf.paste("b\r\nc");
    assert_eq!(lf.text(), "a\nb\nc");
}

#[test]
fn indent_and_outdent_cover_every_selected_line() {
    let mut buffer = buffer("- a\n- b\nc", 0);
    buffer.set_selection(1, 6);
    buffer.indent(None);
    assert_eq!(buffer.text(), "\t- a\n\t- b\nc");
    assert_eq!(buffer.selection().range(), 2..8);
    assert!(buffer.outdent(None));
    assert_eq!(buffer.text(), "- a\n- b\nc");
    assert_eq!(buffer.selection().range(), 1..6);
    assert!(!buffer.outdent(None));
}

#[test]
fn tab_inside_a_line_inserts_a_tab() {
    let mut buffer = buffer("ab", 1);
    buffer.indent(None);
    assert_eq!(buffer.text(), "a\tb");
}

#[test]
fn spaces_replace_the_tab_at_the_cursor_and_on_every_line() {
    let mut single = buffer("ab", 1);
    single.indent(Some(2));
    assert_eq!(single.text(), "a  b");
    let mut many = buffer("- a\n- b\nc", 0);
    many.set_selection(1, 6);
    many.indent(Some(2));
    assert_eq!(many.text(), "  - a\n  - b\nc");
    assert_eq!(many.selection().range(), 3..10);
    assert!(many.outdent(Some(2)));
    assert_eq!(many.text(), "- a\n- b\nc");
}

#[test]
fn outdent_takes_one_unit_of_spaces_or_a_tab() {
    let mut spaced = buffer("    a\n\tb", 0);
    spaced.set_selection(0, 8);
    assert!(spaced.outdent(Some(2)));
    assert_eq!(spaced.text(), "  a\nb");
}

#[test]
fn substitute_keeps_the_selection_and_undoes_alone() {
    let mut buffer = buffer("- [ ] a", 7);
    buffer.substitute(3..4, "x");
    assert_eq!(buffer.text(), "- [x] a");
    assert_eq!(buffer.selection(), Selection::caret(7));
    buffer.undo();
    assert_eq!(buffer.text(), "- [ ] a");
    assert_eq!(buffer.selection(), Selection::caret(7));
}
