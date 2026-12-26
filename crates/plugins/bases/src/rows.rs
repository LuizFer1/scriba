//! As linhas da base, guardadas por caminho: só a nota que mudou é refeita.

use std::collections::HashMap;

use scriba_core::links::NoteData;
use scriba_features::bases::{FileMeta, Row};

#[derive(Default)]
pub struct RowCache {
    entries: HashMap<String, (NoteData, FileMeta, Row)>,
    rebuilt: usize,
}

impl RowCache {
    /// As linhas de `sources`; reaproveita a de quem não mudou.
    pub fn rows<'a>(
        &mut self,
        sources: impl Iterator<Item = (&'a str, &'a NoteData, FileMeta)>,
    ) -> Vec<Row> {
        let mut old = std::mem::take(&mut self.entries);
        let mut rows = Vec::new();
        for (path, note, meta) in sources {
            let kept = old.remove(path).filter(|(n, m, _)| n == note && *m == meta);
            let entry = kept.unwrap_or_else(|| {
                self.rebuilt += 1;
                (note.clone(), meta, Row::from_note(path, note, meta))
            });
            rows.push(entry.2.clone());
            self.entries.insert(path.to_owned(), entry);
        }
        rows
    }

    /// Quantas linhas foram refeitas desde o início. Para os testes.
    pub fn rebuilt(&self) -> usize {
        self.rebuilt
    }
}
