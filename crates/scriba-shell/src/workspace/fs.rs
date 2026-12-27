//! Todo o acesso a arquivos do vault passa por aqui.
//!
//! A leitura e a gravação são do `scriba_core::vault`; o que se acrescenta é o
//! que a interface precisa: nomes digitados pelo usuário, nomes livres,
//! lixeira do sistema e o filtro do que a árvore mostra.

use std::path::{Path, PathBuf};

use super::file_kinds::FileKinds;
use super::panels::VaultMode;
use scriba_core::vault::{EntryKind, FileStamp, Note, TreeSort, Vault, VaultError, VaultPath};

/// Uma pasta ou nota do vault.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    pub path: VaultPath,
    pub is_dir: bool,
    pub children: Vec<Node>,
}

impl Node {
    /// Nome mostrado na árvore: notas sem o sufixo, o resto com a extensão.
    pub fn label(&self, kinds: &FileKinds) -> &str {
        if self.is_dir || !self.path.is_note() {
            self.path.name()
        } else {
            kinds.display_name(&self.path)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FsError {
    NameEmpty,
    /// Nome que algum sistema recusa, com separador ou começando com ponto.
    NameInvalid,
    Exists,
    /// O arquivo mudou ou sumiu desde a leitura.
    Conflict,
    NotFound,
    NotUtf8,
    /// Falha de disco; o detalhe vai para o log.
    Io,
}

impl From<VaultError> for FsError {
    fn from(error: VaultError) -> Self {
        match error {
            VaultError::InvalidName(_) | VaultError::InvalidPath(_) => FsError::NameInvalid,
            VaultError::AlreadyExists(_) => FsError::Exists,
            VaultError::Conflict(_) => FsError::Conflict,
            VaultError::NotFound(_) => FsError::NotFound,
            VaultError::NotUtf8(_) => FsError::NotUtf8,
            error => {
                eprintln!("scriba: {error}");
                FsError::Io
            }
        }
    }
}

/// Um nome digitado vale como um único item, visível.
fn typed_name(name: &str) -> Result<&str, FsError> {
    let name = name.trim();
    if name.is_empty() {
        Err(FsError::NameEmpty)
    } else if name.starts_with('.') || name.contains(['/', '\\']) {
        Err(FsError::NameInvalid)
    } else {
        Ok(name)
    }
}

fn with_extension(name: &str, extension: &str) -> String {
    if name.to_lowercase().ends_with(&format!(".{extension}")) {
        name.to_owned()
    } else {
        format!("{name}.{extension}")
    }
}

fn with_note_extension(name: &str) -> String {
    with_extension(name, "md")
}

#[derive(Clone)]
pub struct VaultFs {
    vault: Vault,
}

impl VaultFs {
    pub fn open(root: &Path) -> Result<Self, FsError> {
        Ok(Self {
            vault: Vault::open(root)?,
        })
    }

    /// Abre como `mode` pede: o modo avulso só vê a pasta, sem subpastas.
    pub fn open_as(root: &Path, mode: VaultMode) -> Result<Self, FsError> {
        let vault = match mode {
            VaultMode::Normal => Vault::open(root)?,
            VaultMode::Standalone => Vault::open_flat(root)?,
        };
        Ok(Self { vault })
    }

    pub fn root(&self) -> &Path {
        self.vault.root()
    }

    pub fn vault(&self) -> &Vault {
        &self.vault
    }

    /// Pastas, notas e arquivos das `extensions`, pastas primeiro, cada nível
    /// na ordem `sort`.
    pub fn tree(&self, sort: TreeSort, extensions: &[&str]) -> Result<Vec<Node>, FsError> {
        fn convert(entries: Vec<scriba_core::vault::Entry>, extensions: &[&str]) -> Vec<Node> {
            let shown = |path: &VaultPath| extensions.iter().any(|e| path.has_extension(e));
            entries
                .into_iter()
                .filter(|entry| entry.kind != EntryKind::File || shown(&entry.path))
                .map(|entry| Node {
                    is_dir: entry.kind == EntryKind::Folder,
                    path: entry.path,
                    children: convert(entry.children, extensions),
                })
                .collect()
        }
        Ok(convert(self.vault.tree_sorted(sort)?, extensions))
    }

    /// O caminho relativo de um arquivo do vault, se ele aparece na árvore.
    pub fn relative(&self, path: &Path) -> Option<VaultPath> {
        let relative = path.strip_prefix(self.root()).ok()?;
        let mut parts = Vec::new();
        for part in relative.components() {
            let part = part.as_os_str().to_str()?;
            if part.starts_with('.') {
                return None;
            }
            parts.push(part);
        }
        VaultPath::new(&parts.join("/")).ok()
    }

    pub fn absolute(&self, path: &VaultPath) -> Result<PathBuf, FsError> {
        Ok(self.vault.absolute_path(path)?)
    }

    /// Quando a nota mudou por último no disco, se der para ler.
    pub fn modified(&self, path: &VaultPath) -> Option<std::time::SystemTime> {
        self.absolute(path).ok()?.metadata().ok()?.modified().ok()
    }

    pub fn read(&self, path: &VaultPath) -> Result<Note, FsError> {
        Ok(self.vault.read(path)?)
    }

    pub fn write(
        &self,
        path: &VaultPath,
        text: &str,
        expected: &FileStamp,
    ) -> Result<FileStamp, FsError> {
        Ok(self.vault.write(path, text, expected)?)
    }

    pub fn write_conflict_copy(
        &self,
        original: &VaultPath,
        name: &str,
        content: &str,
    ) -> Result<VaultPath, FsError> {
        Ok(self.vault.write_conflict_copy(original, name, content)?)
    }

    /// Primeiro nome livre em `folder`: `Base`, `Base 2`, `Base 3`..., sem
    /// contar `extension` (com o ponto, ou vazia) na hora de comparar.
    pub fn free_name(&self, folder: Option<&VaultPath>, base: &str, extension: &str) -> String {
        let mut number = 1;
        loop {
            let name = if number > 1 {
                format!("{base} {number}")
            } else {
                base.to_owned()
            };
            if !self.exists(folder, &format!("{name}{extension}")) {
                return name;
            }
            number += 1;
        }
    }

    /// Se `folder` já tem algo chamado `name`, sem diferenciar maiúsculas.
    fn exists(&self, folder: Option<&VaultPath>, name: &str) -> bool {
        let dir = match folder {
            Some(folder) => match self.vault.absolute_path(folder) {
                Ok(dir) => dir,
                Err(_) => return false,
            },
            None => self.root().to_owned(),
        };
        let wanted = name.to_lowercase();
        std::fs::read_dir(dir).is_ok_and(|entries| {
            entries
                .flatten()
                .any(|entry| entry.file_name().to_string_lossy().to_lowercase() == wanted)
        })
    }

    /// Cria uma nota vazia; `.md` é acrescentado se faltar.
    pub fn create_note(
        &self,
        folder: Option<&VaultPath>,
        name: &str,
    ) -> Result<VaultPath, FsError> {
        let path = self.note_path(folder, name)?;
        Ok(self.vault.create_note(&path, "")?.0)
    }

    /// O caminho da nota digitada em `folder`; `.md` é acrescentado se faltar.
    pub fn note_path(&self, folder: Option<&VaultPath>, name: &str) -> Result<VaultPath, FsError> {
        Ok(VaultPath::child(
            folder,
            &with_note_extension(typed_name(name)?),
        )?)
    }

    /// Cria `name.extension` em `folder` com `content`, sem sobrescrever.
    pub fn create_with_extension(
        &self,
        folder: Option<&VaultPath>,
        name: &str,
        extension: &str,
        content: &str,
    ) -> Result<VaultPath, FsError> {
        let file = with_extension(typed_name(name)?, extension);
        self.create_file(&VaultPath::child(folder, &file)?, content.as_bytes())
    }

    /// Cria o arquivo em `path` com `bytes`, com as pastas que faltarem, sem
    /// sobrescrever.
    pub fn create_file(&self, path: &VaultPath, bytes: &[u8]) -> Result<VaultPath, FsError> {
        Ok(self.vault.create_file(path, bytes)?)
    }

    /// Cria a nota em `path`, com as pastas que faltarem, sem sobrescrever.
    pub fn create_note_at(&self, path: &VaultPath, content: &str) -> Result<VaultPath, FsError> {
        Ok(self.vault.create_note(path, content)?.0)
    }

    pub fn create_folder(
        &self,
        folder: Option<&VaultPath>,
        name: &str,
    ) -> Result<VaultPath, FsError> {
        let path = VaultPath::child(folder, typed_name(name)?)?;
        Ok(self.vault.create_folder(&path)?)
    }

    /// Para onde leva renomear `path` no mesmo lugar. Os arquivos das
    /// `extensions` mantêm a deles, a mais longa que servir; as outras notas
    /// continuam `.md`.
    pub fn rename_target(
        &self,
        path: &VaultPath,
        new_name: &str,
        is_dir: bool,
        extensions: &[&str],
    ) -> Result<VaultPath, FsError> {
        let name = typed_name(new_name)?;
        let kept = extensions.iter().filter(|e| path.has_extension(e));
        let name = if is_dir {
            name.to_owned()
        } else if let Some(extension) = kept.max_by_key(|e| e.len()) {
            with_extension(name, extension)
        } else if path.is_note() {
            with_note_extension(name)
        } else {
            name.to_owned()
        };
        Ok(VaultPath::child(path.parent().as_ref(), &name)?)
    }

    /// O que [`VaultFs::move_to`] recusaria, sem mover: usado antes de calcular
    /// o que muda nas outras notas.
    pub fn can_move(&self, from: &VaultPath, to: &VaultPath) -> Result<(), FsError> {
        self.vault
            .can_move(from, to)
            .map(drop)
            .map_err(|error| match error {
                VaultError::MoveIntoItself(_) => FsError::NameInvalid,
                error => error.into(),
            })
    }

    /// Renomeia ou move, sem sobrescrever nada.
    pub fn move_to(&self, from: &VaultPath, to: &VaultPath) -> Result<VaultPath, FsError> {
        Ok(self.vault.move_to(from, to)?)
    }

    /// Manda para a lixeira do sistema (D38).
    pub fn trash(&self, path: &VaultPath) -> Result<(), FsError> {
        let full = self.absolute(path)?;
        trash::delete(full).map_err(|error| {
            eprintln!("scriba: lixeira: {error}");
            FsError::Io
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vault() -> (tempfile::TempDir, VaultFs) {
        let dir = tempfile::tempdir().unwrap();
        let fs = VaultFs::open(dir.path()).unwrap();
        (dir, fs)
    }

    fn path(path: &str) -> VaultPath {
        VaultPath::new(path).unwrap()
    }

    #[test]
    fn the_tree_shows_folders_and_notes_only() {
        let (dir, fs) = vault();
        for folder in ["zeta", "Alfa", ".obsidian", ".scriba"] {
            std::fs::create_dir_all(dir.path().join(folder)).unwrap();
        }
        for file in [
            "b.md",
            "foto.png",
            "x.base",
            "Alfa/ç.md",
            ".obsidian/app.json",
        ] {
            std::fs::write(dir.path().join(file), "x").unwrap();
        }
        let tree = fs.tree(TreeSort::Name, &["base"]).unwrap();
        let kinds = FileKinds::default();
        let labels: Vec<_> = tree.iter().map(|node| node.label(&kinds)).collect();
        assert_eq!(labels, ["Alfa", "zeta", "b", "x.base"]);
        assert_eq!(tree[0].children[0].path, path("Alfa/ç.md"));
    }

    #[test]
    fn only_visible_files_inside_the_vault_have_a_relative_path() {
        let (dir, fs) = vault();
        let root = fs.root().to_owned();
        assert_eq!(
            fs.relative(&root.join("p").join("a.md")),
            Some(path("p/a.md"))
        );
        assert_eq!(fs.relative(&root.join(".obsidian").join("a.json")), None);
        assert_eq!(fs.relative(&root.join("p").join(".scriba-1-0.tmp")), None);
        assert_eq!(fs.relative(&root), None);
        assert_eq!(fs.relative(&dir.path().join("..").join("fora.md")), None);
    }

    #[test]
    fn typed_names_are_a_single_visible_item() {
        let (_dir, fs) = vault();
        assert_eq!(fs.create_note(None, "  "), Err(FsError::NameEmpty));
        for name in ["a/b", "a\\b", ".oculta", "..", "a:b", "CON", "a|b"] {
            assert_eq!(
                fs.create_note(None, name),
                Err(FsError::NameInvalid),
                "{name}"
            );
            assert_eq!(
                fs.create_folder(None, name),
                Err(FsError::NameInvalid),
                "{name}"
            );
        }
        assert!(fs.tree(TreeSort::Name, &["base"]).unwrap().is_empty());
    }

    #[test]
    fn creating_never_overwrites() {
        let (dir, fs) = vault();
        assert_eq!(fs.create_note(None, "Ideia"), Ok(path("Ideia.md")));
        std::fs::write(dir.path().join("Ideia.md"), "conteúdo").unwrap();
        assert_eq!(fs.create_note(None, "ideia.md"), Err(FsError::Exists));
        assert_eq!(fs.free_name(None, "Ideia", ".md"), "Ideia 2");
        assert_eq!(fs.free_name(None, "Outra", ".md"), "Outra");

        let folder = fs.create_folder(None, "Pasta").unwrap();
        assert_eq!(fs.create_folder(None, "PASTA"), Err(FsError::Exists));
        assert_eq!(fs.free_name(None, "Pasta", ""), "Pasta 2");
        std::fs::write(dir.path().join("Colado X.png"), "").unwrap();
        assert_eq!(fs.free_name(None, "Colado X", ".png"), "Colado X 2");
        assert_eq!(fs.free_name(None, "Colado X", ".md"), "Colado X");
        assert_eq!(
            fs.create_note(Some(&folder), "Dentro"),
            Ok(path("Pasta/Dentro.md"))
        );
    }

    #[test]
    fn renaming_keeps_the_extension_and_refuses_taken_names() {
        let (_dir, fs) = vault();
        let a = fs.create_note(None, "a").unwrap();
        fs.create_note(None, "b").unwrap();
        let rename = |from: &VaultPath, name: &str, is_dir| {
            let target = fs.rename_target(from, name, is_dir, &["base"])?;
            fs.can_move(from, &target)?;
            fs.move_to(from, &target)
        };
        assert_eq!(rename(&a, "B", false), Err(FsError::Exists));
        assert_eq!(rename(&a, "A", false), Ok(path("A.md")));
        assert_eq!(
            rename(&path("A.md"), "Nota v1.2", false),
            Ok(path("Nota v1.2.md"))
        );
        std::fs::write(fs.root().join("x.base"), "x").unwrap();
        assert_eq!(rename(&path("x.base"), "y", false), Ok(path("y.base")));
        let folder = fs.create_folder(None, "p").unwrap();
        assert_eq!(rename(&folder, "q.v2", true), Ok(path("q.v2")));
        assert_eq!(
            rename(&path("b.md"), "x/y", false),
            Err(FsError::NameInvalid)
        );
        assert_eq!(
            rename(&path("b.md"), "x|y", false),
            Err(FsError::NameInvalid)
        );
    }
}
