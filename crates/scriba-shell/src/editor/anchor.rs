//! Posições que acompanham as edições do texto. Cada uma vale enquanto o texto
//! em que nasceu existir: recarregar o texto ou fechar o editor a solta.

use std::cell::Cell;
use std::rc::{Rc, Weak};

use super::MarkdownEditor;
use super::buffer::Edit;

/// Uma posição tomada por [`MarkdownEditor::anchor`].
#[derive(Clone)]
pub struct Anchor(Rc<Cell<usize>>);

/// As posições que um texto está acompanhando.
#[derive(Default)]
pub(super) struct Anchors(Vec<Weak<Cell<usize>>>);

impl Anchors {
    pub(super) fn add(&mut self, at: usize) -> Anchor {
        self.0.retain(|held| held.strong_count() > 0);
        let held = Rc::new(Cell::new(at));
        self.0.push(Rc::downgrade(&held));
        Anchor(held)
    }

    /// Onde `anchor` está, se nasceu neste texto.
    pub(super) fn position(&self, anchor: &Anchor) -> Option<usize> {
        let wanted = Rc::as_ptr(&anchor.0);
        let ours = self.0.iter().any(|held| held.as_ptr() == wanted);
        ours.then(|| anchor.0.get())
    }

    /// Em `at`, `removed` deu lugar a `inserted`. O que entra bem na posição
    /// fica depois dela; o que tinha a posição no meio a leva para o começo.
    pub(super) fn replaced(&mut self, at: usize, removed: &str, inserted: &str) {
        if self.0.is_empty() {
            return;
        }
        // Quem reescreve a linha inteira só mexeu no que ficou diferente.
        let mut edit = Edit::new(at, removed, inserted);
        edit.minimize();
        let (at, removed, inserted) = (edit.at, edit.removed.len(), edit.inserted.len());
        for held in self.0.iter().filter_map(Weak::upgrade) {
            let position = held.get();
            if position > at {
                held.set(if position >= at + removed {
                    position - removed + inserted
                } else {
                    at
                });
            }
        }
    }
}

impl MarkdownEditor {
    /// A posição do cursor, que daqui em diante acompanha as edições.
    pub fn anchor(&mut self) -> Anchor {
        self.anchor_at(self.cursor())
    }

    /// Como [`Self::anchor`], da posição `at`.
    pub fn anchor_at(&mut self, at: usize) -> Anchor {
        self.buffer.anchors.add(at.min(self.buffer.text().len()))
    }

    /// Onde `anchor` está agora; `None` se não é do texto deste editor.
    pub fn anchored(&self, anchor: &Anchor) -> Option<usize> {
        self.buffer.anchors.position(anchor)
    }
}

#[cfg(test)]
mod tests {
    use super::super::buffer::{Buffer, EditKind};

    /// O que vem depois da posição, marcada antes de `fim`.
    fn follows(change: impl FnOnce(&mut Buffer)) -> String {
        let mut buffer = Buffer::new("um\ndois fim\n".into());
        let anchor = buffer.anchors.add("um\ndois ".len());
        change(&mut buffer);
        let at = buffer.anchors.position(&anchor).unwrap();
        buffer.text()[at..].to_owned()
    }

    #[test]
    fn edits_before_and_after_keep_the_place() {
        assert_eq!(
            follows(|b| b.replace(0..0, "zero ", EditKind::Other)),
            "fim\n"
        );
        assert_eq!(follows(|b| b.replace(0..2, "", EditKind::Other)), "fim\n");
        assert_eq!(
            follows(|b| b.replace(12..12, "!", EditKind::Other)),
            "fim\n!"
        );
        // O que entra bem na posição fica depois dela.
        assert_eq!(
            follows(|b| b.replace(8..8, "novo ", EditKind::Typing)),
            "novo fim\n"
        );
    }

    #[test]
    fn removing_around_the_place_takes_it_to_the_start() {
        assert_eq!(follows(|b| b.replace(5..11, "", EditKind::Other)), "\n");
        // A linha reescrita com o mesmo começo não leva a posição embora.
        let rewritten = |b: &mut Buffer| b.replace(3..11, "dois fim!", EditKind::Other);
        assert_eq!(follows(rewritten), "fim!\n");
    }

    #[test]
    fn undo_redo_and_the_permanent_insert_keep_the_place() {
        assert_eq!(
            follows(|b| {
                b.replace(0..0, "zero ", EditKind::Other);
                b.undo();
            }),
            "fim\n"
        );
        assert_eq!(
            follows(|b| {
                b.replace(0..0, "zero ", EditKind::Other);
                b.undo();
                b.redo();
            }),
            "fim\n"
        );
        assert_eq!(follows(|b| b.insert_permanent(2, " id")), "fim\n");
    }

    #[test]
    fn another_text_does_not_know_the_place() {
        let mut first = Buffer::new("a".into());
        let anchor = first.anchors.add(1);
        assert_eq!(Buffer::new("a".into()).anchors.position(&anchor), None);
    }
}
