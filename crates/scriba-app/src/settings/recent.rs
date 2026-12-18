//! O que a sessão do vault lembra de uso recente: as notas abertas por último e
//! as buscas feitas.

use serde::{Deserialize, Serialize};

/// Quantas notas e quantas buscas recentes se guardam.
pub const MAX_RECENT_NOTES: usize = 20;
pub const MAX_RECENT_SEARCHES: usize = 5;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RecentNote {
    /// Relativo ao vault, com `/`.
    pub path: String,
    /// Segundos desde 1970, em UTC.
    pub opened: i64,
}

/// Da nota aberta mais recentemente à mais antiga.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RecentNotes(Vec<RecentNote>);

impl RecentNotes {
    pub fn iter(&self) -> impl Iterator<Item = &RecentNote> {
        self.0.iter()
    }

    /// `path` foi aberta em `at`: passa para o topo.
    pub fn opened(&mut self, path: &str, at: i64) {
        self.0.retain(|note| note.path != path);
        self.0.insert(
            0,
            RecentNote {
                path: path.to_owned(),
                opened: at,
            },
        );
        self.0.truncate(MAX_RECENT_NOTES);
    }

    /// `old` (nota ou pasta) agora é `new`; `None` foi apagada.
    pub fn retarget(&mut self, old: &str, new: Option<&str>) {
        let inside = format!("{old}/");
        self.0.retain_mut(|note| {
            if note.path != old && !note.path.starts_with(&inside) {
                return true;
            }
            let Some(new) = new else { return false };
            note.path = format!("{new}{}", &note.path[old.len()..]);
            true
        });
    }
}

/// Põe `query` no topo das buscas recentes, sem repetir.
pub fn remember_search(searches: &mut Vec<String>, query: &str) {
    let query = query.trim();
    if query.is_empty() {
        return;
    }
    searches.retain(|search| search != query);
    searches.insert(0, query.to_owned());
    searches.truncate(MAX_RECENT_SEARCHES);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reopening_a_note_moves_it_to_the_top_and_moves_follow_it() {
        let mut notes = RecentNotes::default();
        notes.opened("a.md", 1);
        notes.opened("p/b.md", 2);
        notes.opened("a.md", 3);
        let paths = |notes: &RecentNotes| -> Vec<String> {
            notes.iter().map(|note| note.path.clone()).collect()
        };
        assert_eq!(paths(&notes), ["a.md", "p/b.md"]);
        notes.retarget("p", Some("q"));
        assert_eq!(paths(&notes), ["a.md", "q/b.md"]);
        notes.retarget("a.md", None);
        assert_eq!(paths(&notes), ["q/b.md"]);
    }

    #[test]
    fn searches_are_trimmed_unique_and_capped() {
        let mut searches = Vec::new();
        for query in ["a", " b ", "", "a", "c", "d", "e", "f"] {
            remember_search(&mut searches, query);
        }
        assert_eq!(searches, ["f", "e", "d", "c", "a"]);
    }
}
