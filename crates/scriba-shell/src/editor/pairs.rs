//! Fechamento automático de pares: `(`, `[`, `{`, crase, `"` e `'`.

use super::buffer::{Buffer, Selection};

/// O que a digitação fez.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Outcome {
    /// Não é um par: quem chama insere o texto normalmente.
    Ignored,
    Edited,
    /// O cursor passou por cima de um fecho que já estava lá.
    Skipped,
}

fn close_of(open: char) -> Option<char> {
    Some(match open {
        '(' => ')',
        '[' => ']',
        '{' => '}',
        '`' | '"' | '\'' => open,
        _ => return None,
    })
}

fn single_char(text: &str) -> Option<char> {
    let mut chars = text.chars();
    chars.next().filter(|_| chars.as_str().is_empty())
}

fn char_before(buffer: &Buffer, at: usize) -> Option<char> {
    buffer.text().get(..at)?.chars().next_back()
}

fn char_after(buffer: &Buffer, at: usize) -> Option<char> {
    buffer.text().get(at..)?.chars().next()
}

/// Trata um caractere digitado, fora de bloco de código e sem composição. Em
/// código em linha só a crase que fecha o trecho é pulada.
pub(super) fn typed(buffer: &mut Buffer, text: &str, inline_code: bool) -> Outcome {
    let Some(typed) = single_char(text) else {
        return Outcome::Ignored;
    };
    let range = buffer.selection().range();
    let skippable = !inline_code || typed == '`';
    if skippable
        && range.is_empty()
        && char_after(buffer, range.start) == Some(typed)
        && is_closer(typed)
    {
        buffer.set_selection(range.end + typed.len_utf8(), range.end + typed.len_utf8());
        return Outcome::Skipped;
    }
    let Some(close) = close_of(typed).filter(|_| !inline_code) else {
        return Outcome::Ignored;
    };
    let before = char_before(buffer, range.start);
    let after = char_after(buffer, range.end);
    if range.is_empty() && !opens_a_pair(typed, before, after) {
        return Outcome::Ignored;
    }
    let inner = buffer.text()[range.clone()].to_owned();
    let start = range.start + typed.len_utf8();
    let selected = Selection {
        anchor: start,
        head: start + inner.len(),
    };
    let wrapped = format!("{typed}{inner}{close}");
    buffer.apply_edits_selecting(&[(range, wrapped)], selected);
    Outcome::Edited
}

fn is_closer(c: char) -> bool {
    matches!(c, ')' | ']' | '}' | '`' | '"' | '\'')
}

/// Antes de uma letra o par atrapalha; `'` depois de letra é apóstrofo
/// ("don't"); uma crase depois de crase é uma cerca de código.
fn opens_a_pair(typed: char, before: Option<char>, after: Option<char>) -> bool {
    if after.is_some_and(char::is_alphanumeric) {
        return false;
    }
    match typed {
        '\'' | '"' | '`' => {
            !before.is_some_and(char::is_alphanumeric) && (typed != '`' || before != Some('`'))
        }
        _ => true,
    }
}

/// Backspace entre um par vazio apaga os dois.
pub(super) fn backspace(buffer: &mut Buffer) -> bool {
    let at = buffer.selection();
    if at.anchor != at.head {
        return false;
    }
    let (Some(open), Some(close)) = (char_before(buffer, at.head), char_after(buffer, at.head))
    else {
        return false;
    };
    if close_of(open) != Some(close) {
        return false;
    }
    let range = at.head - open.len_utf8()..at.head + close.len_utf8();
    buffer.apply_edits_selecting(
        &[(range.clone(), String::new())],
        Selection::caret(range.start),
    );
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str, from: usize, to: usize, typed_text: &str) -> (Outcome, String, Selection) {
        let mut buffer = Buffer::new(text.to_owned());
        buffer.set_selection(from, to);
        let outcome = typed(&mut buffer, typed_text, false);
        (outcome, buffer.text().to_owned(), buffer.selection())
    }

    #[test]
    fn opening_inserts_the_pair_with_the_caret_inside() {
        let (outcome, text, selection) = run("a ", 2, 2, "(");
        assert_eq!(outcome, Outcome::Edited);
        assert_eq!(text, "a ()");
        assert_eq!(selection, Selection::caret(3));
    }

    #[test]
    fn a_selection_is_wrapped_and_stays_selected() {
        let (_, text, selection) = run("um dois", 3, 7, "[");
        assert_eq!(text, "um [dois]");
        assert_eq!((selection.anchor, selection.head), (4, 8));
    }

    #[test]
    fn typing_the_closer_skips_over_it() {
        let (outcome, text, selection) = run("(a)", 2, 2, ")");
        assert_eq!((outcome, text.as_str()), (Outcome::Skipped, "(a)"));
        assert_eq!(selection, Selection::caret(3));
    }

    #[test]
    fn in_inline_code_only_the_closing_backtick_is_skipped() {
        let mut buffer = Buffer::new("`a`".to_owned());
        buffer.set_selection(2, 2);
        assert_eq!(typed(&mut buffer, "`", true), Outcome::Skipped);
        buffer.set_selection(1, 1);
        assert_eq!(typed(&mut buffer, "(", true), Outcome::Ignored);
    }

    #[test]
    fn a_closer_without_a_match_is_typed_normally() {
        assert_eq!(run("a", 1, 1, ")").0, Outcome::Ignored);
    }

    #[test]
    fn backspace_in_an_empty_pair_removes_both() {
        let mut buffer = Buffer::new("a()b".to_owned());
        buffer.set_selection(2, 2);
        assert!(backspace(&mut buffer));
        assert_eq!(buffer.text(), "ab");
        assert_eq!(buffer.selection(), Selection::caret(1));
        assert!(!backspace(&mut buffer));
    }

    #[test]
    fn an_apostrophe_after_a_letter_does_not_open_a_pair() {
        assert_eq!(run("don", 3, 3, "'").0, Outcome::Ignored);
        assert_eq!(run("a ", 2, 2, "'").1, "a ''");
    }

    #[test]
    fn a_quote_or_backtick_after_a_word_is_typed_alone() {
        assert_eq!(run("\"word", 5, 5, "\"").0, Outcome::Ignored);
        assert_eq!(run("`word", 5, 5, "`").0, Outcome::Ignored);
        assert_eq!(run("a ", 2, 2, "\"").1, "a \"\"");
    }

    #[test]
    fn no_pair_before_a_word() {
        assert_eq!(run("a b", 2, 2, "(").0, Outcome::Ignored);
    }

    #[test]
    fn a_third_backtick_makes_a_fence_not_a_pair() {
        assert_eq!(run("``", 2, 2, "`").0, Outcome::Ignored);
    }

    #[test]
    fn two_brackets_make_a_wikilink_shell() {
        let (_, text, selection) = run("[]", 1, 1, "[");
        assert_eq!(text, "[[]]");
        assert_eq!(selection, Selection::caret(2));
    }

    #[test]
    fn longer_text_is_not_a_pair() {
        assert_eq!(run("", 0, 0, "((").0, Outcome::Ignored);
    }
}
