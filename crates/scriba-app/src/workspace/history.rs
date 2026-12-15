//! Pilha de notas visitadas por painel, para voltar e avançar. Sem interface.

use scriba_core::vault::VaultPath;

use super::tabs::is_under;

/// No máximo tantas entradas; as mais antigas saem primeiro.
pub const MAX_ENTRIES: usize = 50;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Visit {
    pub path: VaultPath,
    pub cursor: usize,
}

/// `at` aponta para a entrada atual quando há alguma.
#[derive(Clone, Debug, Default)]
pub struct History {
    entries: Vec<Visit>,
    at: usize,
}

impl History {
    /// Guarda o cursor da entrada atual, joga fora o que estava à frente e
    /// empilha `path`. Visitar a nota atual de novo só atualiza o cursor.
    pub fn visit(&mut self, path: VaultPath, cursor: usize) {
        self.save_cursor(cursor);
        if let Some(current) = self.entries.get(self.at) {
            if current.path == path {
                return;
            }
            self.entries.truncate(self.at + 1);
        }
        self.entries.push(Visit { path, cursor: 0 });
        let excess = self.entries.len().saturating_sub(MAX_ENTRIES);
        self.entries.drain(..excess);
        self.at = self.entries.len() - 1;
    }

    /// O caminho da entrada atual.
    pub fn current(&self) -> Option<&VaultPath> {
        self.entries.get(self.at).map(|visit| &visit.path)
    }

    pub fn back(&mut self, cursor: usize) -> Option<Visit> {
        self.step(self.at.checked_sub(1)?, cursor)
    }

    pub fn forward(&mut self, cursor: usize) -> Option<Visit> {
        self.step(self.at + 1, cursor)
    }

    /// A nota (ou pasta) apagada sai da pilha.
    pub fn remove(&mut self, path: &VaultPath) {
        let before = self.entries[..self.at.min(self.entries.len())]
            .iter()
            .filter(|visit| is_under(&visit.path, path))
            .count();
        self.entries.retain(|visit| !is_under(&visit.path, path));
        self.at = (self.at - before).min(self.entries.len().saturating_sub(1));
    }

    /// Renomear ou mover `old` para `new` vale também para o que está dentro.
    pub fn retarget(&mut self, old: &VaultPath, new: &VaultPath) {
        for visit in &mut self.entries {
            if is_under(&visit.path, old)
                && let Some(rest) = visit.path.as_str().get(old.as_str().len()..)
                && let Ok(path) = VaultPath::new(&format!("{new}{rest}"))
            {
                visit.path = path;
            }
        }
    }

    fn save_cursor(&mut self, cursor: usize) {
        if let Some(current) = self.entries.get_mut(self.at) {
            current.cursor = cursor;
        }
    }

    fn step(&mut self, to: usize, cursor: usize) -> Option<Visit> {
        let target = self.entries.get(to)?.clone();
        self.save_cursor(cursor);
        self.at = to;
        Some(target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(name: &str) -> VaultPath {
        VaultPath::new(name).expect("caminho válido")
    }

    fn paths(history: &History) -> Vec<&str> {
        history.entries.iter().map(|v| v.path.as_str()).collect()
    }

    fn visited(names: &[&str]) -> History {
        let mut history = History::default();
        for name in names {
            history.visit(path(name), 0);
        }
        history
    }

    #[test]
    fn back_and_forward_walk_the_stack() {
        let mut history = History::default();
        history.visit(path("a.md"), 0);
        history.visit(path("b.md"), 1);
        history.visit(path("c.md"), 2);
        let b = history.back(3).expect("volta");
        assert_eq!((b.path.as_str(), b.cursor), ("b.md", 2));
        let a = history.back(20).expect("volta");
        assert_eq!((a.path.as_str(), a.cursor), ("a.md", 1));
        assert_eq!(history.back(10), None);
        assert_eq!(history.forward(11).expect("avança").cursor, 20);
        assert_eq!(history.forward(21).expect("avança").cursor, 3);
        assert_eq!(history.forward(31), None);
        assert_eq!(History::default().back(0), None);
    }

    #[test]
    fn visiting_from_the_middle_drops_what_was_ahead() {
        let mut history = visited(&["a.md", "b.md", "c.md"]);
        history.back(0);
        history.back(0);
        history.visit(path("d.md"), 0);
        assert_eq!(paths(&history), ["a.md", "d.md"]);
        assert_eq!(history.forward(0), None);
    }

    #[test]
    fn the_stack_keeps_at_most_fifty() {
        let names: Vec<String> = (0..60).map(|n| format!("{n}.md")).collect();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let mut history = visited(&refs);
        assert_eq!(history.entries.len(), MAX_ENTRIES);
        assert_eq!(history.entries[0].path.as_str(), "10.md");
        assert_eq!(history.back(0).expect("volta").path.as_str(), "58.md");
    }

    #[test]
    fn a_deleted_note_leaves_the_history() {
        let mut history = visited(&["a.md", "dir/b.md", "c.md"]);
        history.remove(&path("dir"));
        assert_eq!(paths(&history), ["a.md", "c.md"]);
        assert_eq!(history.back(0).expect("volta").path.as_str(), "a.md");
        history.remove(&path("a.md"));
        history.remove(&path("c.md"));
        assert_eq!(history.back(0), None);
        assert_eq!(history.forward(0), None);
    }

    #[test]
    fn a_rename_retargets_entries() {
        let mut history = visited(&["a.md", "old/b.md", "older/c.md"]);
        history.retarget(&path("old"), &path("new/x"));
        assert_eq!(paths(&history), ["a.md", "new/x/b.md", "older/c.md"]);
        history.retarget(&path("a.md"), &path("z.md"));
        assert_eq!(paths(&history)[0], "z.md");
    }
}
