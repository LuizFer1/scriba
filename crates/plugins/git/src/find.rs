//! Achar o `git` e o repositório do vault, e ver se dá para mexer nele.

use std::ffi::OsStr;
use std::iter;
use std::path::{Path, PathBuf};

use crate::{Git, GitError, Limits, Operation};

/// A primeira versão com o `merge-tree --write-tree`.
const OLDEST: (u32, u32) = (2, 38);

/// Os arquivos que o `git` deixa na pasta dele enquanto algo está pela metade.
const MARKS: [(&str, Operation); 6] = [
    // Um `rebase` parado também deixa os outros.
    ("rebase-merge", Operation::Rebase),
    ("rebase-apply", Operation::Rebase),
    ("MERGE_HEAD", Operation::Merge),
    ("CHERRY_PICK_HEAD", Operation::Merge),
    ("REVERT_HEAD", Operation::Merge),
    ("index.lock", Operation::IndexLock),
];

#[derive(Debug)]
pub struct Found {
    pub git: Git,
    pub version: String,
}

/// Se o vault está num repositório. Só olha as pastas: não executa nada.
pub fn has_repository(root: &Path) -> bool {
    let above = |dir: &Path| dir.ancestors().any(|dir| dir.join(".git").exists());
    // O `git` parte da pasta de verdade, a que um atalho aponta.
    above(root) || root.canonicalize().is_ok_and(|real| above(&real))
}

/// O `git` instalado e o repositório do vault. Num repositório, chama o `git`
/// dentro dele: só depois que a pessoa autorizar o vault.
pub fn find(vault: &Path) -> Result<Found, GitError> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let program = program(&path, vault).ok_or(GitError::NotInstalled)?;
    Git::new(program, vault).locate()
}

/// O primeiro `git` das pastas absolutas do `PATH` que ficam fora do vault: um
/// vault de outra pessoa pode trazer um programa com esse nome.
pub(crate) fn program(path: &OsStr, vault: &Path) -> Option<PathBuf> {
    let name = if cfg!(windows) { "git.exe" } else { "git" };
    let vault = vault.canonicalize().unwrap_or_else(|_| vault.to_path_buf());
    let inside = |path: &Path| {
        path.canonicalize()
            .is_ok_and(|real| real.starts_with(&vault))
    };
    std::env::split_paths(path)
        .filter(|dir| dir.is_absolute() && !inside(dir))
        .map(|dir| dir.join(name))
        .find(|file| file.is_file() && !inside(file))
}

/// A versão dita por `git --version`, se serve.
pub(crate) fn supported(output: &[u8]) -> Result<String, GitError> {
    let text = String::from_utf8_lossy(output);
    let version = text.split_whitespace().nth(2).unwrap_or_default();
    let mut numbers = version.split('.').map(|part| part.parse::<u32>());
    match (numbers.next(), numbers.next()) {
        (Some(Ok(major)), Some(Ok(minor))) if (major, minor) >= OLDEST => Ok(version.to_owned()),
        (Some(Ok(_)), Some(Ok(_))) => Err(GitError::TooOld(version.to_owned())),
        _ => Err(GitError::Other {
            code: None,
            message: text.trim().to_owned(),
        }),
    }
}

impl Git {
    /// Confere a versão e, num repositório, troca o vault pela raiz dele.
    pub(crate) fn locate(mut self) -> Result<Found, GitError> {
        let version = supported(&self.run(["--version"], Limits::LOCAL)?.stdout)?;
        if has_repository(&self.root) {
            let args = ["rev-parse", "--show-toplevel", "--show-prefix"];
            let output = self.run(args, Limits::READ)?;
            let text = String::from_utf8_lossy(&output.stdout);
            let mut lines = text.lines();
            self.root = PathBuf::from(lines.next().unwrap_or_default());
            self.prefix = lines.next().unwrap_or_default().to_owned();
        }
        Ok(Found { git: self, version })
    }

    /// `Busy` quando há uma operação pela metade: aí o Scriba não mexe.
    pub fn check_idle(&self) -> Result<(), GitError> {
        let marks = MARKS.iter().flat_map(|(name, _)| ["--git-path", *name]);
        let output = self.run(iter::once("rev-parse").chain(marks), Limits::READ)?;
        let paths = String::from_utf8_lossy(&output.stdout);
        let found = paths
            .lines()
            .zip(MARKS)
            .find(|(path, _)| self.root.join(path).exists());
        if let Some((_, (_, operation))) = found {
            return Err(GitError::Busy(operation));
        }
        match self.run(["symbolic-ref", "--quiet", "HEAD"], Limits::READ) {
            Err(GitError::Other { code: Some(1), .. }) => Err(GitError::Busy(Operation::Detached)),
            other => other.map(drop),
        }
    }
}
