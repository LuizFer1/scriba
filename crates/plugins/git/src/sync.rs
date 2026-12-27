//! Sincronizar: guardar o que mudou no vault, buscar, juntar e enviar. Nunca
//! força o envio nem reescreve o histórico.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs;
use std::path::Path;

use scriba_core::vault::VaultPath;

use crate::command::records;
use crate::conflict::Answers;
use crate::status::relative;
use crate::{Conflict, Git, GitError, Limits};

/// Quantas vezes começar de novo quando algo muda no meio.
const ATTEMPTS: u32 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// A pessoa pediu: o gerenciador de credenciais pode abrir a janela dele.
    Asked,
    /// O Scriba sozinho, sem janela de ninguém.
    Automatic,
    /// A pessoa aceitou juntar o outro histórico que há no endereço.
    JoinHistories,
}

/// A língua das mensagens de commit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    Portuguese,
    English,
}

/// Dito antes de cada passo; uma nova tentativa repete os passos.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Saving,
    /// Com quantos arquivos foram guardados.
    Receiving {
        saved: usize,
    },
    Sending,
}

/// Os arquivos do vault que passaram por cada passo.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Synced {
    pub saved: BTreeSet<VaultPath>,
    /// Os que mudaram no disco.
    pub received: BTreeSet<VaultPath>,
    pub sent: BTreeSet<VaultPath>,
}

/// Por que a sincronização parou. O que já tinha sido guardado continua no
/// commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stop {
    Conflicts(Vec<Conflict>),
    /// O endereço já tem um histórico sem nada em comum com o daqui.
    OtherHistory,
    Error(GitError),
}

impl From<GitError> for Stop {
    fn from(error: GitError) -> Self {
        Self::Error(error)
    }
}

/// Para onde o ramo atual vai.
pub(crate) struct Upstream {
    pub(crate) remote: String,
    /// O nome do ramo do lado de lá.
    branch: String,
    /// Se o ramo daqui já o acompanha.
    followed: bool,
}

impl Upstream {
    /// Onde o `fetch` deixa o que há do lado de lá.
    pub(crate) fn tracking(&self) -> String {
        format!("refs/remotes/{}/{}", self.remote, self.branch)
    }
}

impl Git {
    /// Guarda, recebe e envia. Sem endereço, termina depois de guardar.
    /// Bloqueia: chamar fora da thread da interface.
    pub fn sync(&self, mode: Mode, progress: &mut dyn FnMut(Step)) -> Result<Synced, Stop> {
        self.check_idle()?;
        let mut synced = Synced::default();
        let mut left = ATTEMPTS;
        loop {
            left -= 1;
            match self.attempt(mode, progress, &mut synced) {
                Err(Stop::Error(error)) if left > 0 && self.moved_meanwhile(&error) => {}
                result => return result.map(|()| synced),
            }
        }
    }

    fn attempt(
        &self,
        mode: Mode,
        progress: &mut dyn FnMut(Step),
        synced: &mut Synced,
    ) -> Result<(), Stop> {
        progress(Step::Saving);
        synced.saved.extend(self.save()?);
        let upstream = self.upstream()?;
        let Some(address) = self.address(&upstream.remote)? else {
            return Ok(());
        };
        let network = self.for_network(mode);
        progress(Step::Receiving {
            saved: synced.saved.len(),
        });
        network
            .fetch(&upstream.remote)
            .map_err(|error| unreachable_folder(&address).unwrap_or(error))?;
        let theirs = self.commit_of(&upstream.tracking())?;
        if let Some(theirs) = &theirs {
            synced
                .received
                .extend(self.join(theirs, mode, &Answers::default())?);
        }
        // Depois da junção, o que há de diferente é o que falta enviar. O estado
        // de um computador não conta: cada lado junta mantendo o seu, e enviar
        // só por isso faria o outro juntar e devolver, sem fim.
        if let Some(head) = self.commit_of("HEAD")? {
            let from = match &theirs {
                Some(theirs) => theirs.clone(),
                None => self.empty_tree()?,
            };
            let pending = self.differing(&from, &head)?;
            if theirs.is_none() || !pending.is_empty() {
                progress(Step::Sending);
                network.push(&upstream, &head)?;
                synced.sent.extend(self.in_vault(pending));
            }
        }
        Ok(self.follow(&upstream)?)
    }

    /// Guarda num commit o que mudou no vault e devolve os arquivos. O que a
    /// pessoa preparou fora dele continua preparado.
    pub(crate) fn save(&self) -> Result<Vec<VaultPath>, GitError> {
        let touched = self.touched()?;
        if touched.is_empty() {
            return Ok(Vec::new());
        }
        self.add(&touched)?;
        let on_vault = |args: &[&str]| {
            let args = args.iter().map(|arg| (*arg).to_owned());
            args.chain(["--".to_owned()])
                .chain(self.vault_paths())
                .collect::<Vec<_>>()
        };
        // Sem diferença no índice não há commit: com `autocrlf`, o `status`
        // acusa mudança numa nota igual, e o `add` a desfaz.
        let list = ["diff", "--cached", "--name-only", "-z", "--find-renames"];
        let staged = self.run(on_vault(&list), Limits::READ)?;
        let saved = self.in_vault(records(&staged.stdout));
        if saved.is_empty() {
            return Ok(saved);
        }
        let message = self.language.saved(&saved);
        let commit = [
            "-c",
            "user.useConfigOnly=true",
            "commit",
            "--quiet",
            "--only",
            "-m",
            &message,
        ];
        self.run(on_vault(&commit), Limits::SLOW)?;
        Ok(saved)
    }

    /// Leva ao índice os arquivos de `list`, terminados por NUL. A lista é exata
    /// porque o `add` erra com `:(exclude)`: num vault em subpasta, o Git 2.53
    /// corta o começo de cada exclusão, e uma delas passa a valer para tudo.
    fn add(&self, list: &[u8]) -> Result<(), GitError> {
        let scratch = self.scratch()?;
        let file = scratch.0.join("paths");
        fs::write(&file, list)?;
        let mut from = OsString::from("--pathspec-from-file=");
        from.push(file);
        let args = ["add", "-A", "--pathspec-file-nul"].map(OsString::from);
        self.with("GIT_LITERAL_PATHSPECS", "1")
            .run(args.into_iter().chain([from]), Limits::SLOW)
            .map(drop)
    }

    /// O ramo atual, o que ele já acompanha, ou `origin` com o mesmo nome.
    pub(crate) fn upstream(&self) -> Result<Upstream, GitError> {
        let head = self.line(["symbolic-ref", "HEAD"])?;
        let branch = head.trim_start_matches("refs/heads/");
        let config = |key| self.found(["config", "--get", &format!("branch.{branch}.{key}")]);
        Ok(match (config("remote")?, config("merge")?) {
            // `.` é um ramo acompanhando outro daqui mesmo.
            (Some(remote), Some(merge)) if remote != "." => Upstream {
                remote,
                branch: merge.trim_start_matches("refs/heads/").to_owned(),
                followed: true,
            },
            _ => Upstream {
                remote: "origin".to_owned(),
                branch: branch.to_owned(),
                followed: false,
            },
        })
    }

    fn for_network(&self, mode: Mode) -> Self {
        let mut git = self.clone();
        git.cancellable = true;
        if mode != Mode::Automatic {
            return git;
        }
        git.with("GCM_INTERACTIVE", "never")
            .with("GIT_ASKPASS", "")
            .with("SSH_ASKPASS", "")
    }

    fn fetch(&self, remote: &str) -> Result<(), GitError> {
        // Dito aqui, vale também num clone que só buscava um ramo.
        let refs = format!("+refs/heads/*:refs/remotes/{remote}/*");
        let args = [
            "fetch",
            "--quiet",
            "--prune",
            "--no-recurse-submodules",
            remote,
            &refs,
        ];
        self.run(args, Limits::SLOW).map(drop)
    }

    fn push(&self, upstream: &Upstream, head: &str) -> Result<(), GitError> {
        let refs = format!("{head}:refs/heads/{}", upstream.branch);
        let args = ["push", "--no-recurse-submodules", &upstream.remote, &refs];
        self.run(args, Limits::SLOW).map(drop)
    }

    /// Passa a acompanhar o ramo de lá: sem isso o `status` não diz o que falta
    /// enviar.
    fn follow(&self, upstream: &Upstream) -> Result<(), GitError> {
        if upstream.followed || self.commit_of(&upstream.tracking())?.is_none() {
            return Ok(());
        }
        let set = format!("--set-upstream-to={}", upstream.tracking());
        self.run(["branch", "--quiet", &set], Limits::LOCAL)
            .map(drop)
    }

    pub(crate) fn commit_of(&self, name: &str) -> Result<Option<String>, GitError> {
        self.found(["rev-parse", "--verify", "--quiet", name])
    }

    /// O outro lado avançou, ou uma nota mudou entre o commit e o avanço.
    fn moved_meanwhile(&self, error: &GitError) -> bool {
        match error {
            GitError::Rejected => true,
            GitError::Blocked(files) => files
                .iter()
                .all(|file| relative(file, &self.prefix).is_some()),
            _ => false,
        }
    }

    /// Dos caminhos contados da raiz do repositório, os do vault.
    pub(crate) fn in_vault(&self, paths: impl IntoIterator<Item = String>) -> Vec<VaultPath> {
        paths
            .into_iter()
            .filter_map(|path| relative(&path, &self.prefix))
            .collect()
    }
}

/// Uma pasta que sumiu, de um disco ou da rede, é o servidor fora do alcance:
/// o `git` só diz que ali não há um repositório.
fn unreachable_folder(address: &str) -> Option<GitError> {
    let folder = Path::new(address);
    (folder.is_absolute() && !folder.exists()).then_some(GitError::Offline)
}

impl Language {
    /// `Scriba: Lançamento e mais 3`.
    fn saved(self, files: &[VaultPath]) -> String {
        let mut notes = files.iter().filter(|file| !file.is_hidden());
        let Some(first) = notes.next() else {
            return match self {
                Self::Portuguese => "Scriba: configurações do vault",
                Self::English => "Scriba: vault settings",
            }
            .to_owned();
        };
        let name = first.stem();
        match (self, notes.count()) {
            (_, 0) => format!("Scriba: {name}"),
            (Self::Portuguese, others) => format!("Scriba: {name} e mais {others}"),
            (Self::English, others) => format!("Scriba: {name} and {others} more"),
        }
    }

    pub(crate) fn joined(self) -> &'static str {
        match self {
            Self::Portuguese => "Scriba: junção",
            Self::English => "Scriba: merge",
        }
    }
}
