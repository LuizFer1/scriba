//! Texto, seleção e histórico do editor, sem dependência de interface.
//!
//! O texto é a única verdade: nada aqui normaliza o que o usuário digitou. Só o
//! que vem da área de transferência tem as quebras de linha ajustadas ao padrão
//! do documento.

use std::ops::Range;

use scriba_core::preview::{ListMarker, line_prefix};
use unicode_segmentation::GraphemeCursor;

/// Seleção em bytes; `head` é a ponta que se move (o cursor).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    pub anchor: usize,
    pub head: usize,
}

impl Selection {
    pub fn caret(at: usize) -> Self {
        Self {
            anchor: at,
            head: at,
        }
    }

    pub fn range(&self) -> Range<usize> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }
}

/// Decide quais edições seguidas viram um único passo de desfazer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditKind {
    Typing,
    Delete,
    /// Sempre um passo próprio (colar, recortar, alternar tarefa…).
    Other,
}

/// Uma substituição já aplicada; `at` vale no texto daquele momento.
struct Edit {
    at: usize,
    removed: String,
    inserted: String,
}

impl Edit {
    /// Tira o começo e o fim que o que saiu e o que entrou têm em comum.
    fn minimize(&mut self) {
        let same = |(a, b): &(char, char)| a == b;
        let tail: usize = self
            .inserted
            .chars()
            .rev()
            .zip(self.removed.chars().rev())
            .take_while(same)
            .map(|(c, _)| c.len_utf8())
            .sum();
        self.inserted.truncate(self.inserted.len() - tail);
        self.removed.truncate(self.removed.len() - tail);
        let head: usize = self
            .inserted
            .chars()
            .zip(self.removed.chars())
            .take_while(same)
            .map(|(c, _)| c.len_utf8())
            .sum();
        self.inserted.drain(..head);
        self.removed.drain(..head);
        self.at += head;
    }
}

struct Transaction {
    edits: Vec<Edit>,
    before: Selection,
    after: Selection,
    kind: EditKind,
}

#[derive(Default)]
pub struct Buffer {
    text: String,
    selection: Selection,
    undo: Vec<Transaction>,
    redo: Vec<Transaction>,
    /// A próxima edição pode entrar no último passo de desfazer.
    coalesce: bool,
    /// Há uma composição (IME) aberta.
    grouping: bool,
    /// A composição aberta já tem seu passo na pilha.
    group_started: bool,
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum CharClass {
    Space,
    Word,
    Punctuation,
}

fn class(c: char) -> CharClass {
    if c.is_whitespace() {
        CharClass::Space
    } else if c.is_alphanumeric() || c == '_' {
        CharClass::Word
    } else {
        CharClass::Punctuation
    }
}

impl Buffer {
    pub fn new(text: String) -> Self {
        Self {
            text,
            ..Self::default()
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn selection(&self) -> Selection {
        self.selection
    }

    /// Ajusta uma posição para um lugar onde o cursor pode ficar.
    pub fn clip(&self, offset: usize) -> usize {
        let mut offset = offset.min(self.text.len());
        while !self.text.is_char_boundary(offset) {
            offset -= 1;
        }
        let bytes = self.text.as_bytes();
        if offset > 0 && bytes[offset - 1] == b'\r' && bytes.get(offset) == Some(&b'\n') {
            offset -= 1;
        }
        offset
    }

    /// Move o cursor; encerra o agrupamento do desfazer.
    pub fn set_selection(&mut self, anchor: usize, head: usize) {
        self.selection = Selection {
            anchor: self.clip(anchor),
            head: self.clip(head),
        };
        self.coalesce = false;
    }

    /// A quebra de linha do documento, decidida pela primeira que aparece.
    pub fn eol(&self) -> &'static str {
        match self.text.find('\n') {
            Some(at) if self.text[..at].ends_with('\r') => "\r\n",
            _ => "\n",
        }
    }

    fn joins(&self, last: &Transaction, range: &Range<usize>, new: &str, kind: EditKind) -> bool {
        if !self.coalesce || last.kind != kind {
            return false;
        }
        let Some(previous) = last.edits.last() else {
            return false;
        };
        match kind {
            EditKind::Typing => {
                let starts_word = previous.inserted.ends_with(char::is_whitespace)
                    && !new.starts_with(char::is_whitespace);
                range.is_empty()
                    && range.start == previous.at + previous.inserted.len()
                    && !new.contains('\n')
                    && !starts_word
            }
            EditKind::Delete => range.end == previous.at || range.start == previous.at,
            EditKind::Other => false,
        }
    }

    fn apply(&mut self, range: Range<usize>, new: &str, kind: EditKind, after: Selection) {
        if range.is_empty() && new.is_empty() {
            return;
        }
        let edit = Edit {
            at: range.start,
            removed: self.text[range.clone()].to_owned(),
            inserted: new.to_owned(),
        };
        let join = if self.grouping {
            self.group_started
        } else {
            self.undo
                .last()
                .is_some_and(|last| self.joins(last, &range, new, kind))
        };
        let before = self.selection;
        self.text.replace_range(range, new);
        self.selection = after;
        self.redo.clear();
        match self.undo.last_mut() {
            Some(last) if join => {
                last.edits.push(edit);
                last.after = after;
            }
            _ => self.undo.push(Transaction {
                edits: vec![edit],
                before,
                after,
                kind,
            }),
        }
        self.group_started = self.grouping;
        self.coalesce = kind != EditKind::Other;
    }

    /// Substitui um trecho e deixa o cursor no fim do que entrou.
    pub fn replace(&mut self, range: Range<usize>, new: &str, kind: EditKind) {
        let start = self.clip(range.start);
        let range = start..self.clip(range.end).max(start);
        let caret = Selection::caret(start + new.len());
        self.apply(range, new, kind, caret);
    }

    /// Várias substituições sem sobreposição, em ordem, num único passo de
    /// desfazer. A seleção acompanha o texto.
    pub fn apply_edits(&mut self, edits: &[(Range<usize>, String)]) {
        let moved = |position: usize| {
            let mut result = position;
            for (range, new) in edits {
                if range.end <= position {
                    result = result + new.len() - range.len();
                } else if range.start < position {
                    // Dentro do trecho trocado: vai para o fim do que entrou.
                    result = result + new.len() - (position - range.start);
                }
            }
            result
        };
        let after = Selection {
            anchor: moved(self.selection.anchor),
            head: moved(self.selection.head),
        };
        self.apply_edits_selecting(edits, after);
    }

    /// Como `apply_edits`, com a seleção onde quem chama disser.
    pub fn apply_edits_selecting(&mut self, edits: &[(Range<usize>, String)], after: Selection) {
        self.begin_group();
        for (range, new) in edits.iter().rev() {
            self.apply(range.clone(), new, EditKind::Other, after);
        }
        self.end_group();
        self.set_selection(after.anchor, after.head);
    }

    /// Troca um trecho por outro do mesmo tamanho sem mexer no cursor.
    pub fn substitute(&mut self, range: Range<usize>, new: &str) {
        if range.len() == new.len() {
            self.apply(range, new, EditKind::Other, self.selection);
        }
    }

    /// Troca um trecho que fica todo depois da seleção, sem mexer nela.
    pub fn replace_after_selection(&mut self, range: Range<usize>, new: &str) {
        debug_assert!(range.start >= self.selection.range().end);
        self.apply(range, new, EditKind::Other, self.selection);
    }

    /// Troca a seleção por `new`.
    pub fn insert(&mut self, new: &str, kind: EditKind) {
        self.replace(self.selection.range(), new, kind);
    }

    /// Insere texto vindo da área de transferência, com as quebras do documento.
    pub fn paste(&mut self, new: &str) {
        let mut text = new.replace("\r\n", "\n");
        if self.eol() == "\r\n" {
            text = text.replace('\n', "\r\n");
        }
        self.insert(&text, EditKind::Other);
    }

    fn remove_selection_or(&mut self, other: Range<usize>) -> bool {
        let selection = self.selection.range();
        let (range, kind) = if selection.is_empty() {
            (other, EditKind::Delete)
        } else {
            (selection, EditKind::Other)
        };
        if range.is_empty() {
            return false;
        }
        self.replace(range, "", kind);
        true
    }

    pub fn backspace(&mut self) -> bool {
        let head = self.selection.head;
        self.remove_selection_or(self.prev(head)..head)
    }

    pub fn delete(&mut self) -> bool {
        let head = self.selection.head;
        self.remove_selection_or(head..self.next(head))
    }

    pub fn backspace_word(&mut self) -> bool {
        let head = self.selection.head;
        self.remove_selection_or(self.prev_word(head)..head)
    }

    pub fn delete_word(&mut self) -> bool {
        let head = self.selection.head;
        self.remove_selection_or(head..self.next_word(head))
    }

    /// Começos das linhas que a seleção toca.
    pub fn selected_lines(&self) -> Vec<usize> {
        let range = self.selection.range();
        let mut starts = vec![self.line_at(range.start).start];
        starts.extend(
            self.text[range.clone()]
                .match_indices('\n')
                .map(|(at, _)| range.start + at + 1)
                .filter(|&start| start < range.end),
        );
        starts
    }

    /// Tab: uma tabulação no cursor, ou em cada linha de uma seleção que passa
    /// de uma linha.
    pub fn indent(&mut self) {
        let selection = self.selection;
        if !self.text[selection.range()].contains('\n') {
            self.insert("\t", EditKind::Typing);
            return;
        }
        let starts = self.selected_lines();
        let moved = |position: usize| position + starts.iter().filter(|&&s| s <= position).count();
        let after = Selection {
            anchor: moved(selection.anchor),
            head: moved(selection.head),
        };
        self.begin_group();
        for &start in starts.iter().rev() {
            self.apply(start..start, "\t", EditKind::Other, after);
        }
        self.end_group();
    }

    /// Shift+Tab: tira um nível de recuo das linhas selecionadas.
    pub fn outdent(&mut self) -> bool {
        let removals: Vec<Range<usize>> = self
            .selected_lines()
            .into_iter()
            .filter_map(|start| {
                let line = &self.text[start..];
                let length = if line.starts_with('\t') {
                    1
                } else {
                    line.bytes().take(4).take_while(|&b| b == b' ').count()
                };
                (length > 0).then(|| start..start + length)
            })
            .collect();
        if removals.is_empty() {
            return false;
        }
        let moved = |position: usize| {
            position
                - removals
                    .iter()
                    .map(|r| position.saturating_sub(r.start).min(r.len()))
                    .sum::<usize>()
        };
        let after = Selection {
            anchor: moved(self.selection.anchor),
            head: moved(self.selection.head),
        };
        self.begin_group();
        for range in removals.iter().rev() {
            self.apply(range.clone(), "", EditKind::Other, after);
        }
        self.end_group();
        true
    }

    /// Insere `new` em `at` de um jeito que desfazer não tira: o trecho passa
    /// a existir também nos estados anteriores do histórico, enquanto neles
    /// houver uma linha de tarefa para recebê-lo. Desfazer a criação da tarefa
    /// leva o trecho junto. O refazer pendente se perde.
    ///
    /// Serve para o `id` que o aplicativo dá a uma tarefa: o registro de tempo
    /// e as dependências passam a apontar para ele.
    pub fn insert_permanent(&mut self, at: usize, new: &str) {
        self.end_group();
        let at = self.clip(at);
        let length = new.len();
        // `place` é onde o trecho entra no estado em que a seleção vale.
        let shifted = |selection: Selection, place: usize| {
            let moved = |at: usize| if at > place { at + length } else { at };
            Selection {
                anchor: moved(selection.anchor),
                head: moved(selection.head),
            }
        };
        // Anda para trás no histórico, com o texto de cada estado sem o trecho.
        let mut text = self.text.clone();
        self.text.insert_str(at, new);
        self.selection = shifted(self.selection, at);
        self.redo.clear();
        self.coalesce = false;
        let mut place = at;
        for transaction in self.undo.iter_mut().rev() {
            transaction.after = shifted(transaction.after, place);
            for edit in transaction.edits.iter_mut().rev() {
                // Perto do trecho, vale só o que a edição mudou de fato: quem
                // troca a linha inteira não é dono do que ficou igual.
                if (edit.at..=edit.at + edit.inserted.len()).contains(&place) {
                    edit.minimize();
                }
                let end = edit.at + edit.inserted.len();
                // O trecho fica antes do que a edição mexeu.
                let ahead = place < edit.at
                    || (place == edit.at
                        && (end > edit.at || edit.removed.starts_with(['\r', '\n'])));
                text.replace_range(edit.at..end, &edit.removed);
                if ahead {
                    edit.at += length;
                    continue;
                }
                let earlier =
                    (place >= end).then(|| place + edit.removed.len() - edit.inserted.len());
                match earlier {
                    Some(earlier) if place > end || in_task(&text, earlier) => place = earlier,
                    _ => {
                        // Antes desta edição não havia a tarefa: o trecho é dela.
                        edit.inserted.insert_str(place - edit.at, new);
                        return;
                    }
                }
            }
            transaction.before = shifted(transaction.before, place);
        }
    }

    pub fn begin_group(&mut self) {
        if !self.grouping {
            self.grouping = true;
            self.group_started = false;
        }
    }

    pub fn end_group(&mut self) {
        if self.grouping {
            self.grouping = false;
            self.group_started = false;
            self.coalesce = false;
        }
    }

    pub fn undo(&mut self) -> bool {
        self.end_group();
        let Some(transaction) = self.undo.pop() else {
            return false;
        };
        for edit in transaction.edits.iter().rev() {
            self.text
                .replace_range(edit.at..edit.at + edit.inserted.len(), &edit.removed);
        }
        self.selection = transaction.before;
        self.redo.push(transaction);
        self.coalesce = false;
        true
    }

    pub fn redo(&mut self) -> bool {
        self.end_group();
        let Some(transaction) = self.redo.pop() else {
            return false;
        };
        for edit in &transaction.edits {
            self.text
                .replace_range(edit.at..edit.at + edit.removed.len(), &edit.inserted);
        }
        self.selection = transaction.after;
        self.undo.push(transaction);
        self.coalesce = false;
        true
    }

    /// Início do grafema anterior; `\r\n` conta como um só.
    pub fn prev(&self, offset: usize) -> usize {
        GraphemeCursor::new(offset, self.text.len(), true)
            .prev_boundary(&self.text, 0)
            .ok()
            .flatten()
            .unwrap_or(0)
    }

    pub fn next(&self, offset: usize) -> usize {
        GraphemeCursor::new(offset, self.text.len(), true)
            .next_boundary(&self.text, 0)
            .ok()
            .flatten()
            .unwrap_or(self.text.len())
    }

    pub fn prev_word(&self, offset: usize) -> usize {
        let mut chars = self.text[..offset].char_indices().rev().peekable();
        let mut at = offset;
        while let Some(&(i, c)) = chars.peek()
            && class(c) == CharClass::Space
        {
            at = i;
            chars.next();
        }
        if let Some(&(_, first)) = chars.peek() {
            let wanted = class(first);
            for (i, c) in chars {
                if class(c) != wanted {
                    break;
                }
                at = i;
            }
        }
        at
    }

    pub fn next_word(&self, offset: usize) -> usize {
        let rest = &self.text[offset..];
        let trimmed = rest.trim_start();
        let Some(first) = trimmed.chars().next() else {
            return self.text.len();
        };
        let wanted = class(first);
        let word = trimmed
            .find(|c| class(c) != wanted)
            .unwrap_or(trimmed.len());
        offset + (rest.len() - trimmed.len()) + word
    }

    /// O trecho de mesma classe em volta da posição (duplo clique).
    pub fn word_at(&self, offset: usize) -> Range<usize> {
        let offset = self.clip(offset);
        let line = self.line_at(offset);
        let at = self.text[offset..line.end]
            .chars()
            .next()
            .or_else(|| self.text[line.start..offset].chars().next_back());
        let Some(wanted) = at.map(class) else {
            return offset..offset;
        };
        let start = self.text[line.start..offset]
            .rfind(|c| class(c) != wanted)
            .map_or(line.start, |i| {
                let i = line.start + i;
                i + self.text[i..].chars().next().map_or(0, char::len_utf8)
            });
        let end = self.text[offset..line.end]
            .find(|c| class(c) != wanted)
            .map_or(line.end, |i| offset + i);
        start..end
    }

    /// A linha da posição, sem a quebra.
    pub fn line_at(&self, offset: usize) -> Range<usize> {
        let start = self.text[..offset].rfind('\n').map_or(0, |at| at + 1);
        let end = self.text[offset..]
            .find('\n')
            .map_or(self.text.len(), |at| offset + at);
        let end = if end < self.text.len() && self.text[start..end].ends_with('\r') {
            end - 1
        } else {
            end
        };
        start..end
    }
}

/// Se `at` cai numa linha de tarefa.
fn in_task(text: &str, at: usize) -> bool {
    let start = text[..at].rfind('\n').map_or(0, |found| found + 1);
    let end = text[at..].find('\n').map_or(text.len(), |found| at + found);
    let line = text[start..end].trim_end_matches('\r');
    matches!(line_prefix(line).marker, Some(ListMarker::Task { .. }))
}

#[cfg(test)]
mod tests {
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
        buffer.indent();
        assert_eq!(buffer.text(), "\t- a\n\t- b\nc");
        assert_eq!(buffer.selection().range(), 2..8);
        assert!(buffer.outdent());
        assert_eq!(buffer.text(), "- a\n- b\nc");
        assert_eq!(buffer.selection().range(), 1..6);
        assert!(!buffer.outdent());
    }

    #[test]
    fn tab_inside_a_line_inserts_a_tab() {
        let mut buffer = buffer("ab", 1);
        buffer.indent();
        assert_eq!(buffer.text(), "a\tb");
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
}
