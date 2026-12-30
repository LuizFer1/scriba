//! Vault: uma pasta de arquivos Markdown (D1, D8).
//!
//! Todos os caminhos da API são [`VaultPath`], relativos à raiz. As gravações
//! são atômicas, mantêm o BOM e o estilo de quebra de linha do arquivo, não
//! tocam num arquivo cujo conteúdo não mudou e recusam sobrescrever uma
//! alteração feita por fora (D14).

mod attachments;
mod config;
mod exclude;
mod find;
mod locate;
mod path;
mod tree;

#[cfg(test)]
mod tests;

use std::fmt;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub use attachments::{AttachmentLocation, attachment_path};
pub use config::{CONFIG_FILE, SCRIBA_DIR, VaultConfig};
pub use exclude::ExcludedFolders;
pub use locate::{Marker, known_vault, marked_root};
pub use path::{VaultPath, conflict_name, is_forbidden_name_char, numbered_name};
pub use tree::{Entry, EntryKind, TreeSort};

const BOM: &[u8] = b"\xef\xbb\xbf";

#[derive(Debug)]
pub enum VaultError {
    /// Caminho vazio, absoluto ou que sai da raiz.
    InvalidPath(String),
    /// Nome que não vale para um arquivo novo.
    InvalidName(String),
    /// Um link simbólico leva o caminho para fora do vault.
    OutsideVault(VaultPath),
    NotFound(VaultPath),
    AlreadyExists(VaultPath),
    MoveIntoItself(VaultPath),
    NotUtf8(VaultPath),
    /// O arquivo mudou (ou sumiu) no disco desde a leitura.
    Conflict(VaultPath),
    Io {
        path: PathBuf,
        source: io::Error,
    },
}

impl fmt::Display for VaultError {
    // Só para logs: a interface traduz a partir da variante.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for VaultError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

fn io_error(path: &Path) -> impl FnOnce(io::Error) -> VaultError {
    let path = path.to_owned();
    move |source| VaultError::Io { path, source }
}

/// Marca do conteúdo lido, para detectar alteração externa.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileStamp {
    len: u64,
    hash: u64,
}

impl FileStamp {
    /// Texto opaco que identifica a marca, para guardar fora do processo.
    pub fn to_token(&self) -> String {
        format!("{:x}-{:016x}", self.len, self.hash)
    }

    pub fn from_token(token: &str) -> Option<Self> {
        let (len, hash) = token.split_once('-')?;
        Some(Self {
            len: u64::from_str_radix(len, 16).ok()?,
            hash: u64::from_str_radix(hash, 16).ok()?,
        })
    }
}

/// A chave do vault em `agent_access`: o caminho canônico, em texto.
pub fn vault_key(root: &Path) -> Option<String> {
    Some(fs::canonicalize(root).ok()?.to_str()?.to_owned())
}

fn stamp_of(bytes: &[u8]) -> FileStamp {
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    FileStamp {
        len: bytes.len() as u64,
        hash: hasher.finish(),
    }
}

/// Nota lida do disco. `content` vem sem BOM e com as quebras de linha do
/// arquivo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub content: String,
    pub stamp: FileStamp,
}

/// Converte `content` para o formato do arquivo que está no disco. Um arquivo
/// com estilos misturados é gravado como o editor entregou.
fn encode_like(content: &str, disk: &[u8]) -> Vec<u8> {
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);
    let line_feeds = disk.iter().filter(|&&b| b == b'\n').count();
    let crlf = disk.windows(2).filter(|w| w == b"\r\n").count();
    let text = if line_feeds > 0 && crlf == line_feeds {
        content.replace("\r\n", "\n").replace('\n', "\r\n")
    } else if line_feeds > 0 && crlf == 0 {
        content.replace("\r\n", "\n")
    } else {
        content.to_owned()
    };
    let mut bytes = Vec::with_capacity(text.len() + BOM.len());
    if disk.starts_with(BOM) {
        bytes.extend_from_slice(BOM);
    }
    bytes.extend_from_slice(text.as_bytes());
    bytes
}

/// Cria um arquivo que ainda não existe.
fn create_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = fs::File::options()
        .write(true)
        .create_new(true)
        .open(path)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    if written.is_err() {
        drop(file);
        let _ = fs::remove_file(path);
    }
    written
}

/// Troca o conteúdo de um arquivo existente sem estado intermediário visível:
/// grava um temporário oculto ao lado e o renomeia por cima.
fn replace_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    // Um link simbólico (já validado) continua sendo link.
    let target = if fs::symlink_metadata(path)?.is_symlink() {
        fs::canonicalize(path)?
    } else {
        path.to_owned()
    };
    let temp = target.with_file_name(format!(
        ".scriba-{}-{}.tmp",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    create_file(&temp, bytes)?;
    let renamed = keep_permissions(&target, &temp).and_then(|()| fs::rename(&temp, &target));
    if renamed.is_err() {
        let _ = fs::remove_file(&temp);
    }
    renamed
}

#[cfg(unix)]
fn keep_permissions(from: &Path, to: &Path) -> io::Result<()> {
    fs::set_permissions(to, fs::metadata(from)?.permissions())
}

#[cfg(not(unix))]
fn keep_permissions(_from: &Path, _to: &Path) -> io::Result<()> {
    Ok(())
}

/// Nome, como está no disco, da entrada de `dir` igual a `name` sem
/// diferenciar maiúsculas. A grafia exata tem preferência.
fn find_sibling(dir: &Path, name: &str) -> Option<String> {
    let wanted = name.to_lowercase();
    let mut found = None;
    for entry in fs::read_dir(dir).ok()?.flatten() {
        let Ok(existing) = entry.file_name().into_string() else {
            continue;
        };
        if existing == name {
            return Some(existing);
        }
        if existing.to_lowercase() == wanted {
            found = Some(existing);
        }
    }
    found
}

/// Se nenhum link simbólico leva `path` para fora de `real_root`, a raiz
/// canônica. Confere o trecho que já existe, seguindo os links.
fn stays_in(real_root: &Path, path: &Path) -> bool {
    let existing = path
        .ancestors()
        .find(|part| fs::symlink_metadata(part).is_ok());
    let real = existing.and_then(|existing| fs::canonicalize(existing).ok());
    real.is_some_and(|real| real.starts_with(real_root))
}

/// `<root>/<relative>`, para quem lê ou grava em `.scriba/` sem um [`Vault`].
/// Falha se um link simbólico o levar para fora: a pasta viaja com o vault, e
/// outra pessoa pode ter posto o link.
pub fn path_inside(root: &Path, relative: impl AsRef<Path>) -> io::Result<PathBuf> {
    let path = root.join(relative);
    match stays_in(&fs::canonicalize(root)?, &path) {
        true => Ok(path),
        false => Err(io::ErrorKind::PermissionDenied.into()),
    }
}

#[derive(Clone, Debug)]
pub struct Vault {
    root: PathBuf,
    real_root: PathBuf,
    /// Só a pasta da raiz, sem subpastas (arquivo avulso).
    flat: bool,
}

impl Vault {
    /// Abre uma pasta existente como vault.
    pub fn open(root: impl AsRef<Path>) -> Result<Self, VaultError> {
        Self::open_with(root.as_ref(), false)
    }

    /// Abre só a pasta, sem descer em subpastas nem criar nada dentro delas.
    pub fn open_flat(root: impl AsRef<Path>) -> Result<Self, VaultError> {
        Self::open_with(root.as_ref(), true)
    }

    fn open_with(root: &Path, flat: bool) -> Result<Self, VaultError> {
        let real_root = fs::canonicalize(root).map_err(io_error(root))?;
        if !real_root.is_dir() {
            return Err(io_error(root)(io::ErrorKind::NotADirectory.into()));
        }
        Ok(Self {
            root: std::path::absolute(root).map_err(io_error(root))?,
            real_root,
            flat,
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// A raiz canônica, sem links simbólicos.
    pub fn real_root(&self) -> &Path {
        &self.real_root
    }

    /// Caminho no sistema de arquivos, para a interface (lixeira, abrir com…).
    /// Falha se um link simbólico levar para fora do vault.
    pub fn absolute_path(&self, path: &VaultPath) -> Result<PathBuf, VaultError> {
        let mut full = self.root.clone();
        full.extend(path.as_str().split('/'));
        match stays_in(&self.real_root, &full) {
            true => Ok(full),
            false => Err(VaultError::OutsideVault(path.clone())),
        }
    }

    /// O caminho como está no disco, mesmo que `path` use outro nome para ele:
    /// outra caixa, o nome curto do Windows ou um link. O trecho que ainda não
    /// existe fica como veio.
    pub fn real_path(&self, path: &VaultPath) -> Result<VaultPath, VaultError> {
        let full = self.absolute_path(path)?;
        let existing = full
            .ancestors()
            .find(|part| fs::symlink_metadata(part).is_ok())
            .unwrap_or(&self.root);
        let real = fs::canonicalize(existing).map_err(io_error(existing))?;
        let outside = || VaultError::OutsideVault(path.clone());
        let inside = real.strip_prefix(&self.real_root).map_err(|_| outside())?;
        let new = full.strip_prefix(existing).map_err(|_| outside())?;
        let parts = inside.iter().chain(new.iter()).map(|part| part.to_str());
        let parts: Option<Vec<&str>> = parts.collect();
        VaultPath::new(&parts.ok_or_else(outside)?.join("/"))
    }

    /// Notas, anexos e pastas, a partir da raiz.
    pub fn tree(&self) -> Result<Vec<Entry>, VaultError> {
        self.tree_sorted(TreeSort::Name)
    }

    /// Como [`Vault::tree`], na ordem pedida.
    pub fn tree_sorted(&self, order: TreeSort) -> Result<Vec<Entry>, VaultError> {
        tree::read_folder(&self.root, None, order, self.flat).map_err(io_error(&self.root))
    }

    /// Todos os arquivos (notas e anexos), na ordem da árvore.
    pub fn files(&self) -> Result<Vec<VaultPath>, VaultError> {
        let mut files = Vec::new();
        tree::collect_files(self.tree()?, &mut files);
        Ok(files)
    }

    fn bytes(&self, path: &VaultPath) -> Result<Option<Vec<u8>>, VaultError> {
        let full = self.absolute_path(path)?;
        match fs::read(&full) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(io_error(&full)(e)),
        }
    }

    pub fn read(&self, path: &VaultPath) -> Result<Note, VaultError> {
        let mut bytes = self
            .bytes(path)?
            .ok_or_else(|| VaultError::NotFound(path.clone()))?;
        let stamp = stamp_of(&bytes);
        if bytes.starts_with(BOM) {
            bytes.drain(..BOM.len());
        }
        let content = String::from_utf8(bytes).map_err(|_| VaultError::NotUtf8(path.clone()))?;
        Ok(Note { content, stamp })
    }

    /// Se o arquivo mudou ou sumiu desde que `stamp` foi obtido.
    pub fn has_changed(&self, path: &VaultPath, stamp: &FileStamp) -> Result<bool, VaultError> {
        Ok(self
            .bytes(path)?
            .is_none_or(|bytes| stamp_of(&bytes) != *stamp))
    }

    /// Grava uma nota já lida. Devolve [`VaultError::Conflict`], sem tocar no
    /// disco, se o arquivo mudou desde `expected`.
    pub fn write(
        &self,
        path: &VaultPath,
        content: &str,
        expected: &FileStamp,
    ) -> Result<FileStamp, VaultError> {
        let conflict = || VaultError::Conflict(path.clone());
        let disk = self.bytes(path)?.ok_or_else(conflict)?;
        let bytes = encode_like(content, &disk);
        if bytes == disk {
            return Ok(stamp_of(&disk));
        }
        if stamp_of(&disk) != *expected {
            return Err(conflict());
        }
        let full = self.absolute_path(path)?;
        replace_file(&full, &bytes).map_err(io_error(&full))?;
        Ok(stamp_of(&bytes))
    }

    /// Grava a versão local que perdeu um conflito ao lado da nota, com o nome
    /// pedido. Se o nome já existir, acrescenta um número: nada é sobrescrito.
    pub fn write_conflict_copy(
        &self,
        original: &VaultPath,
        name: &str,
        content: &str,
    ) -> Result<VaultPath, VaultError> {
        // O nome deriva de um arquivo que já existe: as regras de nome novo não
        // se aplicam, porque recusar aqui perderia o texto local.
        if name.contains(['/', std::path::MAIN_SEPARATOR]) {
            return Err(VaultError::InvalidName(name.to_owned()));
        }
        let parent = original.parent();
        let mut candidate = name.to_owned();
        let mut number = 1;
        loop {
            let target = VaultPath::child(parent.as_ref(), &candidate)?;
            let full = self.absolute_path(&target)?;
            let folder = full.parent().unwrap_or(&self.root);
            fs::create_dir_all(folder).map_err(io_error(folder))?;
            if find_sibling(folder, target.name()).is_none() {
                match create_file(&full, content.as_bytes()) {
                    Ok(()) => return Ok(target),
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                    Err(e) => return Err(io_error(&full)(e)),
                }
            }
            number += 1;
            candidate = numbered_name(name, number);
        }
    }

    /// Ajusta as pastas de `path` à grafia que já existe no disco.
    fn existing_case(&self, path: &VaultPath) -> Result<VaultPath, VaultError> {
        if self.flat && path.parent().is_some() {
            return Err(VaultError::InvalidPath(path.as_str().to_owned()));
        }
        let mut dir = self.root.clone();
        let mut parts = Vec::new();
        let mut folders: Vec<&str> = path.as_str().split('/').collect();
        let leaf = folders.pop().unwrap_or_default();
        for folder in folders {
            let name = find_sibling(&dir, folder);
            if name.is_none() {
                path::check_new_name(folder)?;
            }
            let name = name.unwrap_or_else(|| folder.to_owned());
            dir.push(&name);
            parts.push(name);
        }
        parts.push(leaf.to_owned());
        VaultPath::new(&parts.join("/"))
    }

    /// Resolve um destino novo: pastas na grafia existente e nome válido, livre
    /// mesmo sem diferenciar maiúsculas.
    fn new_target(&self, path: &VaultPath) -> Result<(VaultPath, PathBuf), VaultError> {
        let path = self.existing_case(path)?;
        path::check_new_name(path.name())?;
        let full = self.absolute_path(&path)?;
        if let Some(parent) = full.parent()
            && find_sibling(parent, path.name()).is_some()
        {
            return Err(VaultError::AlreadyExists(path));
        }
        Ok((path, full))
    }

    /// Cria uma nota, e as pastas que faltarem.
    pub fn create_note(
        &self,
        path: &VaultPath,
        content: &str,
    ) -> Result<(VaultPath, FileStamp), VaultError> {
        let path = self.create_file(path, content.as_bytes())?;
        Ok((path, stamp_of(content.as_bytes())))
    }

    /// Cria um arquivo com `bytes`, e as pastas que faltarem; nunca sobrescreve.
    pub fn create_file(&self, path: &VaultPath, bytes: &[u8]) -> Result<VaultPath, VaultError> {
        let (path, full) = self.new_target(path)?;
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent).map_err(io_error(parent))?;
        }
        match create_file(&full, bytes) {
            Ok(()) => Ok(path),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                Err(VaultError::AlreadyExists(path))
            }
            Err(e) => Err(io_error(&full)(e)),
        }
    }

    /// Cria uma pasta, e as pastas acima que faltarem.
    pub fn create_folder(&self, path: &VaultPath) -> Result<VaultPath, VaultError> {
        let (path, full) = self.new_target(path)?;
        fs::create_dir_all(&full).map_err(io_error(&full))?;
        Ok(path)
    }

    /// O que [`Vault::move_to`] recusaria, sem mover: nome inválido, mover para
    /// dentro de si mesma ou um destino que já existe (sem diferenciar
    /// maiúsculas).
    pub fn can_move(&self, from: &VaultPath, to: &VaultPath) -> Result<VaultPath, VaultError> {
        self.checked_target(from, to)
    }

    /// `to` na grafia das pastas existentes, se o movimento é permitido.
    fn checked_target(&self, from: &VaultPath, to: &VaultPath) -> Result<VaultPath, VaultError> {
        let to = self.existing_case(to)?;
        // Um nome que já existe pode mudar de pasta mesmo fora do padrão.
        if to.name() != from.name() {
            path::check_new_name(to.name())?;
        }
        let inside = format!("{}/", from.as_str().to_lowercase());
        if to.as_str().to_lowercase().starts_with(&inside) {
            return Err(VaultError::MoveIntoItself(from.clone()));
        }
        let target = self.absolute_path(&to)?;
        let parent = target.parent().unwrap_or(&self.root);
        let case_only = from.as_str().to_lowercase() == to.as_str().to_lowercase();
        if let Some(existing) = find_sibling(parent, to.name()) {
            // Mudando só a grafia, a entrada encontrada é a própria origem.
            if !case_only || existing != from.name() {
                return Err(VaultError::AlreadyExists(to));
            }
        }
        Ok(to)
    }

    /// Renomeia ou move uma nota, anexo ou pasta, sem sobrescrever nada. Os
    /// links das outras notas são assunto de [`crate::links`].
    pub fn move_to(&self, from: &VaultPath, to: &VaultPath) -> Result<VaultPath, VaultError> {
        let source = self.absolute_path(from)?;
        fs::symlink_metadata(&source).map_err(|_| VaultError::NotFound(from.clone()))?;
        if from == to {
            return Ok(to.clone());
        }
        let to = self.checked_target(from, to)?;
        let target = self.absolute_path(&to)?;
        let parent = target.parent().unwrap_or(&self.root);
        fs::create_dir_all(parent).map_err(io_error(parent))?;
        fs::rename(&source, &target).map_err(io_error(&source))?;
        Ok(to)
    }

    /// Apaga de vez uma nota, anexo ou pasta (com tudo dentro). A interface
    /// deve preferir a lixeira do sistema (D38), usando
    /// [`Vault::absolute_path`].
    pub fn delete(&self, path: &VaultPath) -> Result<(), VaultError> {
        let full = self.absolute_path(path)?;
        let metadata =
            fs::symlink_metadata(&full).map_err(|_| VaultError::NotFound(path.clone()))?;
        let removed = if metadata.is_dir() {
            fs::remove_dir_all(&full)
        } else if metadata.is_symlink() {
            // Remove o link, nunca o destino.
            fs::remove_file(&full).or_else(|_| fs::remove_dir(&full))
        } else {
            fs::remove_file(&full)
        };
        removed.map_err(io_error(&full))
    }
}
