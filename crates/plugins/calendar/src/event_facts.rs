//! O evento ou alarme que a leitura do vault tira de cada nota.

use scriba_core::vault::VaultPath;
use scriba_features::time::events::Event;

use scriba_shell::views::vault_scan::{NoteReader, VaultScan};

/// O evento de uma nota, se ela for um.
pub struct NoteEvent(Option<Event>);

pub fn reader() -> NoteReader {
    // Um evento ilegível fica de fora; a nota continua como está.
    NoteReader::new(|_, text| NoteEvent(Event::from_note(text).ok().flatten()))
}

pub fn events(scan: &VaultScan) -> impl Iterator<Item = (&VaultPath, &Event)> {
    scan.facts::<NoteEvent>()
        .filter_map(|(path, note)| Some((path, note.0.as_ref()?)))
}
