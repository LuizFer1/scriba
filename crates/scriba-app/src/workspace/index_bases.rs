//! As linhas das bases a partir dos índices.

use std::time::SystemTime;

use scriba_core::bases::FileMeta as BaseMeta;
use scriba_core::links::NoteData;

use super::{FileMeta, IndexData};

impl FileMeta {
    /// O mesmo, no formato das bases (hora local).
    fn for_base(&self) -> BaseMeta {
        let local = |time: Option<SystemTime>| {
            let stamp = jiff::Timestamp::try_from(time?).ok()?;
            Some(stamp.to_zoned(jiff::tz::TimeZone::system()).datetime())
        };
        BaseMeta {
            mtime: local(self.modified),
            ctime: local(self.created),
            size: self.len,
        }
    }
}

impl IndexData {
    /// Cada nota com o que uma linha de base precisa.
    pub fn base_sources(&self) -> impl Iterator<Item = (&str, &NoteData, BaseMeta)> {
        let notes = self.files.iter().filter(|(path, _)| path.is_note());
        notes.filter_map(|(path, meta)| {
            let note = self.links.note(path)?;
            Some((path.as_str(), note, meta.for_base()))
        })
    }
}
