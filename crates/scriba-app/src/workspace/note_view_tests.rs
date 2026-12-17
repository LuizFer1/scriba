// Importação explícita: `use super::*` traria o `test` do GPUI.
use super::{NoteMode, NoteStats, position};

#[test]
fn the_selection_stats_ignore_comments_and_keep_accents() {
    let text = "ação %%oculto%% já\nfim";
    let mut stats = NoteStats::default();
    stats.update(text, 1, 0..text.find('\n').unwrap_or(0));
    assert_eq!(stats.words, 3);
    assert_eq!(stats.selection, Some((2, 9)));
    stats.update(text, 1, 3..3);
    assert_eq!(stats.selection, None);
    // Fora de uma fronteira de caractere: sem selecionar, sem estourar.
    stats.update(text, 1, 1..2);
    assert_eq!(stats.selection, None);
}

#[test]
fn only_a_change_recounts() {
    let mut stats = NoteStats::default();
    assert_eq!(stats.update("um dois", 1, 0..0), (true, true));
    // Mover o cursor sem selecionar não reconta.
    assert_eq!(stats.update("um dois", 1, 3..3), (false, false));
    assert_eq!(stats.update("um dois", 1, 0..2), (false, true));
    assert_eq!(stats.update("um dois", 1, 0..2), (false, false));
    assert_eq!(stats.update("um dois", 1, 0..7), (false, true));
    // Texto novo refaz as palavras, e a seleção junto.
    assert_eq!(stats.update("um dois três", 2, 0..7), (true, true));
    assert_eq!(stats.words, 3);
}

#[test]
fn the_modes_cycle() {
    let mut mode = NoteMode::default();
    for expected in [NoteMode::Source, NoteMode::Reading, NoteMode::Live] {
        mode = mode.next();
        assert_eq!(mode, expected);
    }
}

#[test]
fn the_cursor_position_counts_characters_and_lines() {
    assert_eq!(position("", 0), (1, 1));
    assert_eq!(position("ação\r\ndois", 6), (1, 5));
    assert_eq!(position("ação\r\ndois", 10), (2, 3));
}

mod changed_lines_tests {
    use super::super::changed_lines;

    #[test]
    fn the_replacement_covers_whole_lines_and_is_never_empty() {
        for (old, new) in [
            ("a\nb\nc\n", "a\nB\nc\n"),
            ("a\nb\n", "a\nnova\nb\n"),
            ("b\n", "nova\nb\n"),
            ("a\n", "a\nfim\n"),
            ("a\nb\nc\n", "a\nc\n"),
            ("a\r\n- [ ] café\r\n", "a\r\n- [x] café ✅\r\n"),
            ("x\nx\n", "x\nx\nx\n"),
            ("sem fim", "sem fim\n"),
        ] {
            let (range, text) = changed_lines(old, new);
            assert!(!range.is_empty(), "{old:?} -> {new:?}");
            let mut result = old.to_owned();
            result.replace_range(range.clone(), text);
            assert_eq!(result, new, "{old:?}");
            assert!(range.start == 0 || old[..range.start].ends_with('\n'));
        }
    }
}
