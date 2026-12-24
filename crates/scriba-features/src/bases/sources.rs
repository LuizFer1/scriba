//! As linhas das bases a partir dos índices.

use std::time::SystemTime;

use super::FileMeta;
use scriba_core::index::{self, IndexData};
use scriba_core::links::NoteData;

/// O mesmo, no formato das bases (hora local).
fn for_base(meta: index::FileMeta) -> FileMeta {
    let local = |time: Option<SystemTime>| {
        let stamp = jiff::Timestamp::try_from(time?).ok()?;
        Some(stamp.to_zoned(jiff::tz::TimeZone::system()).datetime())
    };
    FileMeta {
        mtime: local(meta.modified()),
        ctime: local(meta.created()),
        size: meta.size(),
    }
}

/// Cada nota com o que uma linha de base precisa.
pub fn sources(data: &IndexData) -> impl Iterator<Item = (&str, &NoteData, FileMeta)> {
    let notes = data.files().filter(|path| path.is_note());
    notes.filter_map(|path| {
        let note = data.links.note(path)?;
        Some((path.as_str(), note, for_base(data.meta(path)?)))
    })
}
