use super::*;

/// Monta o buffer a partir de um texto com `|` no lugar do cursor.
fn buffer(marked: &str) -> Buffer {
    let at = marked.find('|').expect("cursor");
    let mut buffer = Buffer::new(marked.replacen('|', "", 1));
    buffer.set_selection(at, at);
    buffer
}

fn shown(buffer: &Buffer) -> String {
    let mut text = buffer.text().to_owned();
    text.insert(buffer.selection().head, '|');
    text
}

fn check(action: impl Fn(&mut Buffer), cases: &[(&str, &str)]) {
    for (before, after) in cases {
        let mut buffer = buffer(before);
        action(&mut buffer);
        assert_eq!(shown(&buffer), *after, "de {before:?}");
        if buffer.undo() {
            assert_eq!(shown(&buffer), *before, "desfazer num passo");
        }
    }
}

#[test]
fn enter_continues_lists_and_quotes() {
    check(
        enter,
        &[
            ("- um|", "- um\n- |"),
            ("* um|\nx", "* um\n* |\nx"),
            ("  + um|", "  + um\n  + |"),
            ("9. um|", "9. um\n10. |"),
            ("1) um|", "1) um\n2) |"),
            ("- [x] feita|", "- [x] feita\n- [ ] |"),
            ("> citação|", "> citação\n> |"),
            ("> > dupla|", "> > dupla\n> > |"),
            ("> - na citação|", "> - na citação\n> - |"),
            ("> um\n> dois|", "> um\n> dois\n> |"),
            ("- um|dois", "- um\n- |dois"),
            ("- um|\r\n- dois\r\n", "- um\r\n- |\r\n- dois\r\n"),
        ],
    );
}

#[test]
fn enter_on_an_empty_item_ends_the_list() {
    check(
        enter,
        &[
            ("- um\n- |", "- um\n|"),
            ("1. um\n2. |", "1. um\n|"),
            ("- [ ] |", "|"),
            ("- um\n\t- |", "- um\n|"),
            ("> um\n> |", "> um\n|"),
            ("> - |", "> |"),
            ("- um\r\n- |\r\nfim", "- um\r\n|\r\nfim"),
        ],
    );
}

#[test]
fn enter_elsewhere_just_breaks_the_line() {
    check(
        enter,
        &[
            ("texto|", "texto\n|"),
            ("|- um", "\n|- um"),
            ("-|um", "-\n|um"),
            ("# título|", "# título\n|"),
            ("a\r\nb|", "a\r\nb\r\n|"),
        ],
    );
}

#[test]
fn backspace_at_the_start_of_an_item_removes_the_marker() {
    let remove = |buffer: &mut Buffer| {
        assert!(remove_marker(buffer));
    };
    check(
        remove,
        &[
            ("- |um", "|um"),
            ("12. |um", "|um"),
            ("- [ ] |um", "|um"),
            ("  - |um", "|um"),
            ("> |um", "|um"),
            ("> > |um", "> |um"),
            ("> - |um", "> |um"),
            ("a\r\n- |um\r\n", "a\r\n|um\r\n"),
        ],
    );
    for other in ["-| um", "- um|", "texto|", "# |título", "|"] {
        let mut buffer = buffer(other);
        assert!(!remove_marker(&mut buffer), "{other:?}");
        assert_eq!(shown(&buffer), other);
    }
}

#[test]
fn ordered_lists_are_renumbered_around_enter() {
    check(
        enter,
        &[
            (
                "1. a|
2. b
3. c",
                "1. a
2. |
3. b
4. c",
            ),
            (
                "1) a|b
2) c",
                "1) a
2) |b
3) c",
            ),
            (
                "9. a|
10. b",
                "9. a
10. |
11. b",
            ),
            // O que está dentro do item e as linhas em branco não contam.
            (
                "1. a|
   - x
   1. y

2. b",
                "1. a
2. |
   - x
   1. y

3. b",
            ),
            (
                "> 1. a|
> 2. b",
                "> 1. a
> 2. |
> 3. b",
            ),
            // Numerada de outro jeito, fica como está; outra lista também.
            (
                "1. a|
1. b",
                "1. a
2. |
1. b",
            ),
            (
                "1. a|

texto

2. b",
                "1. a
2. |

texto

2. b",
            ),
            (
                "1. a
2. |
3. b
4. c",
                "1. a
|
2. b
3. c",
            ),
        ],
    );
}

#[test]
fn ordered_lists_are_renumbered_when_a_marker_is_removed() {
    let remove = |buffer: &mut Buffer| {
        assert!(remove_marker(buffer));
    };
    check(
        remove,
        &[
            (
                "1. a
2. |b
3. c
4. d",
                "1. a
|b
2. c
3. d",
            ),
            (
                "1. |a
2. b
",
                "|a
1. b
",
            ),
            (
                "1. |a
1. b",
                "|a
1. b",
            ),
        ],
    );
}

#[test]
fn tab_nests_an_item_with_its_children() {
    let tab = |buffer: &mut Buffer| {
        assert!(indent(buffer, None));
    };
    check(
        tab,
        &[
            ("- a\n- b|", "- a\n\t- b|"),
            ("- a\n- |b\n\t- c\n- d", "- a\n\t- |b\n\t\t- c\n- d"),
            ("- a\n\t- x\n- b|", "- a\n\t- x\n\t- b|"),
            ("> - a\n> - b|", "> - a\n> \t- b|"),
            ("- a\r\n- b|\r\n", "- a\r\n\t- b|\r\n"),
            // Sem irmão acima, virar filho daria um bloco de código.
            ("- a|", "- a|"),
            ("texto\n- a|", "texto\n- a|"),
            ("- a\n\t- b|", "- a\n\t- b|"),
        ],
    );
    let mut plain = buffer("texto|");
    assert!(!indent(&mut plain, None));
}

#[test]
fn items_with_children_nest_by_the_indent_unit() {
    let mut item = buffer("- a\n- |b\n  - c");
    assert!(indent(&mut item, Some(2)));
    assert_eq!(item.text(), "- a\n  - b\n    - c");
    assert!(outdent(&mut item, Some(2)));
    assert_eq!(item.text(), "- a\n- b\n  - c");
}

#[test]
fn shift_tab_outdents_an_item_with_its_children() {
    let back = |buffer: &mut Buffer| {
        assert!(outdent(buffer, None));
    };
    check(
        back,
        &[
            ("- a\n\t- b|\n\t\t- c", "- a\n- b|\n\t- c"),
            ("- a\n  - |b", "- a\n- |b"),
            ("> - a\n> \t- b|", "> - a\n> - b|"),
            ("- a|", "- a|"),
        ],
    );
    let mut plain = buffer("\ttexto|");
    assert!(!outdent(&mut plain, None));
}

#[test]
fn move_item_swaps_with_the_children() {
    check(
        |b| {
            move_item(b, true);
        },
        &[
            ("- a\n- b|\n  - c\n  - d\n", "- b|\n  - c\n  - d\n- a\n"),
            ("- a\n- b\n  - c|\n- d", "- a\n- b\n  - c|\n- d"),
        ],
    );
    check(
        |b| {
            move_item(b, false);
        },
        &[("- a|\n  - x\n  - y\n- b\n", "- b\n- a|\n  - x\n  - y\n")],
    );
}

#[test]
fn move_item_stops_at_the_edges_and_between_lists() {
    for (text, up) in [
        ("- a\n- b|", false),
        ("- a|\n- b", true),
        ("- a\n\n- b|", true),
        ("- a|\n\n- b", false),
        ("- a\n  - b|\n- c", false),
        ("texto|", true),
    ] {
        let mut buffer = buffer(text);
        assert!(!move_item(&mut buffer, up), "{text:?}");
        assert_eq!(shown(&buffer), text);
    }
}

#[test]
fn move_item_renumbers_and_handles_any_indent() {
    check(
        |b| {
            move_item(b, true);
        },
        &[
            ("1. a\n2. b|\n3. c", "1. b|\n2. a\n3. c"),
            ("- a\n  - x\n  - y|\n  - z", "- a\n  - y|\n  - x\n  - z"),
            ("- a\n\t- x\n\t- y|", "- a\n\t- y|\n\t- x"),
            ("- a\n    - x\n    - y|", "- a\n    - y|\n    - x"),
        ],
    );
}

/// Move o item que começa em `from` para antes do que começa em `to`.
fn drag(text: &str, from: &str, to: &str) -> (bool, String) {
    let mut buffer = Buffer::new(text.to_owned());
    let at = |needle: &str| text.find(needle).expect("trecho");
    let moved = move_item_to(&mut buffer, at(from), at(to));
    (moved, buffer.text().to_owned())
}

#[test]
fn move_item_to_takes_the_children_past_the_third_item() {
    let text = "- a\n  - x\n- b\n- c\n- d\n";
    assert_eq!(
        drag(text, "- a", "- d"),
        (true, "- b\n- c\n- a\n  - x\n- d\n".into())
    );
    assert_eq!(drag("- a\n- b\n- c", "- c", "- a").1, "- c\n- a\n- b");
    assert_eq!(drag("- a\n- b\n- c", "- a", "- c").1, "- b\n- a\n- c");
}

#[test]
fn move_item_to_does_nothing_inside_itself_or_outside_lists() {
    for (text, from, to) in [
        ("- a\n  - x\n- b", "- a", "  - x"),
        ("- a\n- b", "- a", "- a"),
        ("- a\n\ntexto\n", "- a", "texto"),
        ("texto\n\n- a\n", "texto", "- a"),
    ] {
        assert_eq!(drag(text, from, to), (false, text.to_owned()), "{text:?}");
    }
}

#[test]
fn move_item_to_renumbers_the_lists() {
    assert_eq!(
        drag("1. a\n2. b\n3. c\n4. d", "1. a", "4. d").1,
        "1. b\n2. c\n3. a\n4. d"
    );
    assert_eq!(
        drag("1. a\n2. b\n3. c\n4. d", "4. d", "1. a").1,
        "1. d\n2. a\n3. b\n4. c"
    );
}

#[test]
fn move_item_to_takes_the_level_of_the_target() {
    let text = "- a\n  - b\n    - y\n- c";
    assert_eq!(drag(text, "  - b", "- c").1, "- a\n- b\n  - y\n- c");
    assert_eq!(
        drag("- a\n- b\n- c\n  - d", "- a", "  - d").1,
        "- b\n- c\n  - a\n  - d"
    );
}

#[test]
fn move_item_works_at_the_end_of_a_text_without_newline() {
    check(
        |b| {
            move_item(b, false);
        },
        &[
            ("- a|\n- b", "- b\n- a|"),
            ("- a|\n- b\n  - c", "- b\n  - c\n- a|"),
        ],
    );
    assert_eq!(drag("- a\n- b\n- c", "- a", "- c").1, "- b\n- a\n- c");
}

#[test]
fn move_item_keeps_numbers_of_lists_out_of_sequence() {
    check(
        |b| {
            move_item(b, true);
        },
        &[
            ("1. a\n1. b|\n1. c", "1. b|\n1. a\n1. c"),
            ("1. a\n5. b|\n6. c", "5. b|\n1. a\n6. c"),
        ],
    );
    check(
        |b| {
            move_item(b, false);
        },
        &[
            ("1. a|\n1. b\n1. c", "1. b\n1. a|\n1. c"),
            ("1. a|\n1. b", "1. b\n1. a|"),
        ],
    );
    assert_eq!(
        drag("1. a\n1. b\n1. c", "1. c", "1. a").1,
        "1. c\n1. a\n1. b"
    );
}
