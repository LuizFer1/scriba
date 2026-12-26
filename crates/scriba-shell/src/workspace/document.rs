//! O texto de uma nota aberta em relação ao que está no disco (D14).
//!
//! O arquivo é a fonte da verdade (D1): só é regravado se o usuário mudou algo.
//! A gravação em si, que mantém BOM e fim de linha, é do `scriba_core::vault`.

use scriba_core::vault::{FileStamp, Note};

/// O texto é o do arquivo, sem o BOM: os fins de linha ficam como estão, então
/// as posições valem igualmente para o editor e para os índices.
pub struct Document {
    /// O texto que está no disco.
    saved: String,
    text: String,
    stamp: FileStamp,
}

/// O que fazer depois que o arquivo mudou no disco.
#[derive(Debug, PartialEq, Eq)]
pub enum DiskChange {
    /// É a nossa própria gravação ou o texto não mudou.
    Unchanged,
    /// Mostrar o novo texto.
    Reload,
    /// Havia alterações locais: o disco vence e `local` vai para um arquivo ao lado.
    Conflict { local: String },
}

/// Se os dois textos só diferem nos fins de linha.
fn same_but_line_endings(a: &str, b: &str) -> bool {
    a.split('\n')
        .map(|line| line.trim_end_matches('\r'))
        .eq(b.split('\n').map(|line| line.trim_end_matches('\r')))
}

/// `text` com os fins de linha de `like`.
fn with_line_endings(text: &str, like: &str) -> String {
    let lf = text.replace("\r\n", "\n");
    if like.contains("\r\n") {
        lf.replace('\n', "\r\n")
    } else {
        lf
    }
}

impl Document {
    pub fn new(note: Note) -> Self {
        Self {
            saved: note.content.clone(),
            text: note.content,
            stamp: note.stamp,
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn set_text(&mut self, text: String) {
        self.text = text;
    }

    pub fn stamp(&self) -> &FileStamp {
        &self.stamp
    }

    pub fn is_dirty(&self) -> bool {
        self.text != self.saved
    }

    /// Registra que o texto atual foi gravado.
    pub fn saved(&mut self, stamp: FileStamp) {
        self.saved.clone_from(&self.text);
        self.stamp = stamp;
    }

    /// Desfaz as alterações não gravadas.
    pub fn discard(&mut self) {
        self.text.clone_from(&self.saved);
    }

    /// O arquivo agora é `note`.
    pub fn disk_changed(&mut self, note: Note) -> DiskChange {
        if note.stamp == self.stamp {
            return DiskChange::Unchanged;
        }
        let content = note.content;
        self.stamp = note.stamp;
        if content == self.text {
            self.saved = content;
            return DiskChange::Unchanged;
        }
        // Só mudaram os fins de linha: as alterações locais continuam valendo,
        // já na nova convenção.
        if self.is_dirty() && same_but_line_endings(&content, &self.saved) {
            self.text = with_line_endings(&self.text, &content);
            self.saved = content;
            return DiskChange::Reload;
        }
        if content == self.saved {
            // Só o BOM mudou.
            return DiskChange::Unchanged;
        }
        let local = self.is_dirty().then(|| std::mem::take(&mut self.text));
        self.text.clone_from(&content);
        self.saved = content;
        match local {
            Some(local) => DiskChange::Conflict { local },
            None => DiskChange::Reload,
        }
    }
}

/// Nome da cópia de conflito de uma nota.
pub fn conflict_name(stem: &str, label: &str, time: &str) -> String {
    format!("{stem} ({label} {time}).md")
}

#[cfg(test)]
mod tests {
    use scriba_core::vault::{Vault, VaultPath};

    use super::*;

    /// Um vault temporário com uma nota, para obter marcas de verdade.
    struct Disk {
        dir: tempfile::TempDir,
        path: VaultPath,
    }

    impl Disk {
        fn new(bytes: &[u8]) -> Self {
            let disk = Self {
                dir: tempfile::tempdir().unwrap(),
                path: VaultPath::new("n.md").unwrap(),
            };
            disk.put(bytes);
            disk
        }

        fn vault(&self) -> Vault {
            Vault::open(self.dir.path()).unwrap()
        }

        fn put(&self, bytes: &[u8]) {
            std::fs::write(self.dir.path().join("n.md"), bytes).unwrap();
        }

        fn bytes(&self) -> Vec<u8> {
            std::fs::read(self.dir.path().join("n.md")).unwrap()
        }

        fn note(&self) -> Note {
            self.vault().read(&self.path).unwrap()
        }

        fn open(&self) -> Document {
            Document::new(self.note())
        }

        fn save(&self, document: &mut Document) {
            let stamp = self
                .vault()
                .write(&self.path, document.text(), document.stamp())
                .unwrap();
            document.saved(stamp);
        }
    }

    #[test]
    fn opening_without_editing_is_clean_and_changes_no_byte() {
        for bytes in [
            &b""[..],
            b"a\nb\n",
            b"a\r\nb\r\n",
            b"\xef\xbb\xbf# T\r\n",
            b"misto\r\nde\nfins\r\n",
            "acentuação ç ã".as_bytes(),
        ] {
            let disk = Disk::new(bytes);
            let mut document = disk.open();
            assert!(!document.is_dirty(), "{bytes:?}");
            disk.save(&mut document);
            assert_eq!(disk.bytes(), bytes);
        }
    }

    #[test]
    fn a_crlf_file_is_edited_as_it_is_and_stays_crlf() {
        let disk = Disk::new(b"\xef\xbb\xbfum\r\ndois\r\n");
        let mut document = disk.open();
        assert_eq!(document.text(), "um\r\ndois\r\n");
        document.set_text("um\r\ndois\r\ntrês\r\n".into());
        assert!(document.is_dirty());
        disk.save(&mut document);
        assert!(!document.is_dirty());
        assert_eq!(disk.bytes(), "\u{feff}um\r\ndois\r\ntrês\r\n".as_bytes());
    }

    #[test]
    fn undoing_the_edit_leaves_the_note_clean() {
        let mut document = Disk::new(b"x\n").open();
        document.set_text("xy\n".into());
        assert!(document.is_dirty());
        document.set_text("x\n".into());
        assert!(!document.is_dirty());
    }

    #[test]
    fn our_own_write_is_not_an_external_change() {
        let disk = Disk::new(b"um");
        let mut document = disk.open();
        document.set_text("um dois".into());
        disk.save(&mut document);
        // O usuário continua digitando antes de o vigia avisar.
        document.set_text("um dois tr".into());
        assert_eq!(document.disk_changed(disk.note()), DiskChange::Unchanged);
        assert!(document.is_dirty());
        assert_eq!(document.text(), "um dois tr");
    }

    #[test]
    fn a_clean_note_reloads_external_changes() {
        let disk = Disk::new(b"velho\n");
        let mut document = disk.open();
        disk.put(b"novo\r\n");
        assert_eq!(document.disk_changed(disk.note()), DiskChange::Reload);
        assert_eq!(document.text(), "novo\r\n");
        assert!(!document.is_dirty());
    }

    #[test]
    fn with_unsaved_edits_the_disk_wins_and_the_local_text_is_handed_back() {
        let disk = Disk::new(b"base\r\n");
        let mut document = disk.open();
        document.set_text("base\r\nlocal\r\n".into());
        disk.put(b"remoto\n");
        assert_eq!(
            document.disk_changed(disk.note()),
            DiskChange::Conflict {
                local: "base\r\nlocal\r\n".into()
            }
        );
        assert_eq!(document.text(), "remoto\n");
        assert!(!document.is_dirty());
    }

    #[test]
    fn the_same_change_made_on_both_sides_is_not_a_conflict() {
        let disk = Disk::new(b"a");
        let mut document = disk.open();
        document.set_text("ab".into());
        disk.put(b"ab");
        assert_eq!(document.disk_changed(disk.note()), DiskChange::Unchanged);
        assert!(!document.is_dirty());
    }

    #[test]
    fn a_change_of_line_endings_alone_keeps_the_local_edits() {
        let disk = Disk::new(b"a\nb\n");
        let mut document = disk.open();
        document.set_text("a\nbc\n".into());
        disk.put(b"a\r\nb\r\n");
        assert_eq!(document.disk_changed(disk.note()), DiskChange::Reload);
        assert_eq!(document.text(), "a\r\nbc\r\n");
        assert!(document.is_dirty());
        disk.save(&mut document);
        assert_eq!(disk.bytes(), b"a\r\nbc\r\n");
    }

    #[test]
    fn conflict_copies_are_named_after_the_note() {
        assert_eq!(
            conflict_name("Diário", "conflito", "2026-12-09 14.30.05"),
            "Diário (conflito 2026-12-09 14.30.05).md"
        );
    }
}
