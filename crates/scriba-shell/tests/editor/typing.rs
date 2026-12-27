use super::*;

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

/// Se `at` cai no recuo ou no `- ` de um item fora de citação.
fn in_drawn_bullet(source: &str, at: usize) -> bool {
    let start = source[..at].rfind('\n').map_or(0, |ix| ix + 1);
    let line = &source[start..];
    let indent = line.len() - line.trim_start_matches(' ').len();
    let item = &line[indent..];
    item.starts_with("- ") && !item.starts_with("- [") && at < start + indent + 2
}

#[gpui_kit::test]
fn arrows_visit_every_position_of_the_document(cx: &mut TestAppContext) {
    let source = FIXTURE.replace('\n', "\r\n");
    let (editor, cx) = open(cx, &source);
    // O editor abre depois do frontmatter; o percurso é do documento todo.
    set_cursor(&editor, cx, 0);
    // No Live, o cursor salta o `- ` de um item, que fica desenhado.
    let expected: Vec<usize> = boundaries(&source)
        .into_iter()
        .filter(|&at| !in_drawn_bullet(&source, at))
        .collect();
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
    // Na primeira linha do corpo, Up entra nos campos do frontmatter.
    assert_eq!(line_of(previous), 4);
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
fn a_highlight_is_drawn_with_the_theme_color(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "ini\n\na ==x== b\n\nfim\n");
    set_cursor(&editor, cx, 0);
    let color = cx.update(|_, cx| scriba_shell::theme::highlight(cx));
    let leaves = editor.read_with(cx, |editor, _| editor.leaf_styles());
    let leaf = leaves
        .iter()
        .find(|leaf| leaf.text == "a x b")
        .expect("leaf");
    assert_eq!(leaf.highlights, vec![(2..3, color)]);
}

#[gpui_kit::test]
fn a_comment_is_invisible_in_reading_and_muted_in_live(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "ini\n\na %%x%% b\n\n%%\ninteiro\n%%\n\nfim\n");
    let shown = |editor: &Editor, cx: &mut VisualTestContext| {
        editor.read_with(cx, |editor, _| editor.displayed_texts())
    };
    let muted = cx.update(|_, cx| gpui_kit::component::ActiveTheme::theme(cx).muted_foreground);
    let leaves = editor.read_with(cx, |editor, _| editor.leaf_styles());
    let leaf = leaves
        .iter()
        .find(|leaf| leaf.text == "a x b")
        .expect("leaf");
    assert!(leaf.colors.contains(&(2..3, muted)), "{:?}", leaf.colors);
    editor.update(cx, |editor, cx| editor.set_mode(EditorMode::Reading, cx));
    settle(cx);
    let reading = shown(&editor, cx);
    assert!(reading.contains(&"a  b".to_owned()), "{reading:?}");
    assert!(reading.iter().all(|text| !text.contains("inteiro")));
    assert!(reading.contains(&"fim".to_owned()));
}

#[gpui_kit::test]
fn a_task_comment_is_hidden_in_reading_next_to_a_chip(cx: &mut TestAppContext) {
    let (editor, cx) = open(
        cx,
        "ini\n\n- [ ] pagar %%conta 1234%% [due:: 2026-12-20]\n\nfim\n",
    );
    editor.update(cx, |editor, cx| {
        editor.set_inline_fields(Some(FIELDS), cx);
        editor.set_mode(EditorMode::Reading, cx);
    });
    settle(cx);
    let reading = editor.read_with(cx, |editor, _| editor.displayed_texts());
    assert!(
        reading.iter().all(|text| !text.contains("1234")),
        "{reading:?}"
    );
}

#[gpui_kit::test]
fn a_block_id_hides_until_the_cursor_enters_its_line(cx: &mut TestAppContext) {
    let source = "ini\n\nDecidimos lançar. ^decisao\n\nfim\n";
    let (editor, cx) = open(cx, source);
    let shown = |editor: &Editor, cx: &mut VisualTestContext| {
        editor.read_with(cx, |editor, _| editor.displayed_texts().join("\n"))
    };
    set_cursor(&editor, cx, 0);
    assert!(!shown(&editor, cx).contains("^decisao"));
    set_cursor(&editor, cx, 8);
    assert!(shown(&editor, cx).contains("^decisao"));
}

#[gpui_kit::test]
fn an_anchor_follows_typing_and_goes_with_the_text(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, "um\ndois\n");
    set_cursor(&editor, cx, 3);
    let anchor = editor.update(cx, |editor, _| editor.anchor());
    let at = |editor: &Editor, cx: &mut VisualTestContext| {
        editor.read_with(cx, |editor, _| editor.anchored(&anchor))
    };
    set_cursor(&editor, cx, 0);
    type_text(cx, "antes ");
    assert_eq!(at(&editor, cx), Some(9));
    keys(cx, "ctrl-z");
    assert_eq!(at(&editor, cx), Some(3));
    // Uma mudança de fora troca o texto inteiro: a posição já não vale.
    editor.update(cx, |editor, cx| editor.set_text("outro\n", cx));
    assert_eq!(at(&editor, cx), None);
}
