//! As linhas das bases a partir dos índices.

use std::time::SystemTime;

use scriba_core::bases::{FileMeta as BaseMeta, Row as BaseRow};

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
    /// Uma linha por nota, para as bases.
    pub fn base_rows(&self) -> Vec<BaseRow> {
        let notes = self.files.iter().filter(|(path, _)| path.is_note());
        notes
            .filter_map(|(path, meta)| {
                let note = self.links.note(path)?;
                Some(BaseRow::from_note(path.as_str(), note, meta.for_base()))
            })
            .collect()
    }
}
