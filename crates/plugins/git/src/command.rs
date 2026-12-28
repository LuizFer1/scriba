//! Uma chamada ao `git`: sem janela de console, sem pergunta no terminal, com o
//! ambiente limpo e com prazo.

use std::ffi::{OsStr, OsString};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use crate::{GitError, Language};

/// Valem por cima da configuração do repositório e da pessoa. O `fsmonitor` e o
/// protocolo `ext` mandariam o `git` executar um programa, e um repositório sem
/// `.git`, que pode chegar como arquivos do vault, traria uma configuração que
/// também manda.
const CONFIG: [&str; 10] = [
    "-c",
    "core.quotepath=false",
    "-c",
    "core.fsmonitor=false",
    "-c",
    "core.longpaths=true",
    "-c",
    "protocol.ext.allow=never",
    "-c",
    "safe.bareRepository=explicit",
];

/// Herdadas de quem abriu o Scriba, levariam o comando a outro repositório.
const INHERITED: [&str; 6] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_COMMON_DIR",
    "GIT_PREFIX",
];

const POLL: Duration = Duration::from_millis(10);
/// Quanto esperar mais saída depois que o `git` acabou: um programa que um
/// gancho deixou rodando pode segurar o cano aberto para sempre.
const DRAIN: Duration = Duration::from_secs(2);

/// O `git` num repositório.
#[derive(Clone, Debug)]
pub struct Git {
    pub program: PathBuf,
    /// Raiz do repositório, onde todo comando roda; sem repositório, o vault.
    pub root: PathBuf,
    /// A pasta do vault dentro da raiz, terminada em `/`; vazia quando é a raiz.
    pub prefix: String,
    /// A das mensagens de commit.
    pub language: Language,
    /// As extensões compostas, como `excalidraw.md`, que uma cópia mantém.
    pub(crate) suffixes: Vec<&'static str>,
    /// Ligado, encerra o `fetch` ou o `push` em curso e não começa outro.
    pub cancel: Arc<AtomicBool>,
    /// Se as chamadas deste obedecem a `cancel`: as que mexem no disco vão até o
    /// fim.
    pub(crate) cancellable: bool,
    /// Variáveis de uma chamada, postas depois de tiradas as herdadas.
    own: Vec<(&'static str, OsString)>,
    /// Isola os testes da configuração desta máquina.
    #[cfg(any(test, feature = "test-support"))]
    pub(crate) env: Vec<(&'static str, PathBuf)>,
    /// Nos testes, o subcomando que falha, sem rodar.
    #[cfg(test)]
    pub(crate) fails: Option<&'static str>,
}

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub timeout: Duration,
    /// Sem eles, uma leitura não disputa o `index.lock` com o Git da pessoa.
    pub optional_locks: bool,
}

impl Limits {
    /// `status`, `diff` e outras leituras.
    pub const READ: Self = Self {
        optional_locks: false,
        ..Self::LOCAL
    };
    pub const LOCAL: Self = Self {
        timeout: Duration::from_secs(30),
        optional_locks: true,
    };
    /// Com rede, em que a pessoa pode ter de entrar na conta; o `add`, que copia
    /// cada nota nova; e o `commit`, que pode rodar ganchos e assinatura.
    pub const SLOW: Self = Self {
        timeout: Duration::from_secs(600),
        ..Self::LOCAL
    };
}

#[derive(Debug)]
pub struct Output {
    pub stdout: Vec<u8>,
}

impl Git {
    pub(crate) fn new(program: PathBuf, vault: &Path) -> Self {
        Self {
            program,
            root: vault.to_path_buf(),
            prefix: String::new(),
            language: Language::default(),
            suffixes: Vec::new(),
            cancel: Arc::default(),
            cancellable: false,
            own: Vec::new(),
            #[cfg(any(test, feature = "test-support"))]
            env: Vec::new(),
            #[cfg(test)]
            fails: None,
        }
    }

    /// O mesmo `git` com mais uma variável no ambiente.
    pub(crate) fn with(&self, name: &'static str, value: impl Into<OsString>) -> Self {
        let mut git = self.clone();
        git.own.push((name, value.into()));
        git
    }

    /// Roda o `git` e espera. Saída diferente de zero é erro. Bloqueia: chamar
    /// fora da thread da interface.
    pub fn run<S: AsRef<OsStr>>(
        &self,
        args: impl IntoIterator<Item = S>,
        limits: Limits,
    ) -> Result<Output, GitError> {
        self.run_or(args, limits, 0)
    }

    /// Como [`Git::run`], mas a saída `answer` com algo escrito na saída
    /// normal também vale: é como o `merge-tree` diz que há conflito.
    pub(crate) fn run_or<S: AsRef<OsStr>>(
        &self,
        args: impl IntoIterator<Item = S>,
        limits: Limits,
        answer: i32,
    ) -> Result<Output, GitError> {
        let mut command = self.command(limits);
        command.args(args);
        #[cfg(test)]
        if let Some(name) = self.fails
            && command.get_args().any(|arg| arg == name)
        {
            return Err(GitError::Other {
                code: None,
                message: format!("{name} falhou"),
            });
        }
        let cancel = self.cancellable.then_some(&*self.cancel);
        if cancelled(cancel) {
            return Err(GitError::Cancelled);
        }
        let mut child = command.spawn().map_err(|error| self.not_started(error))?;
        let stdout = child.stdout.take().map(drain);
        let stderr = child.stderr.take().map(drain);
        let status = wait(&mut child, limits.timeout, cancel)?;
        let stdout = stdout.map(collect).unwrap_or_default();
        let answered = status.code() == Some(answer) && !stdout.is_empty();
        if status.success() || answered {
            return Ok(Output { stdout });
        }
        let stderr = stderr.map(collect).unwrap_or_default();
        Err(GitError::from_exit(status.code(), &stderr, &stdout))
    }

    /// A saída, sem o fim de linha, de um comando que responde numa linha.
    pub(crate) fn line<S: AsRef<OsStr>>(
        &self,
        args: impl IntoIterator<Item = S>,
    ) -> Result<String, GitError> {
        let output = self.run(args, Limits::READ)?;
        Ok(String::from_utf8_lossy(&output.stdout)
            .trim_end_matches(['\r', '\n'])
            .to_owned())
    }

    /// Como [`Git::line`], para quem sai com 1 quando não há o que dizer:
    /// `config --get`, `rev-parse --verify --quiet` e `merge-base`.
    pub(crate) fn found<S: AsRef<OsStr>>(
        &self,
        args: impl IntoIterator<Item = S>,
    ) -> Result<Option<String>, GitError> {
        match self.line(args) {
            Err(GitError::Other { code: Some(1), .. }) => Ok(None),
            line => line.map(Some),
        }
    }

    fn command(&self, limits: Limits) -> Command {
        let mut command = Command::new(&self.program);
        #[cfg(any(test, feature = "test-support"))]
        command.envs(self.env.iter().map(|(name, value)| (name, value)));
        for name in INHERITED {
            command.env_remove(name);
        }
        command.envs(self.own.iter().map(|(name, value)| (name, value)));
        command
            .current_dir(&self.root)
            .env("LC_ALL", "C")
            .env("GIT_TERMINAL_PROMPT", "0")
            .args(CONFIG)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if !limits.optional_locks {
            command.env("GIT_OPTIONAL_LOCKS", "0");
        }
        isolate(&mut command);
        command
    }

    fn not_started(&self, error: std::io::Error) -> GitError {
        // `NotFound` também é o que vem quando a pasta de trabalho sumiu.
        if error.kind() == std::io::ErrorKind::NotFound && !self.program.is_file() {
            return GitError::NotInstalled;
        }
        error.into()
    }
}

/// Os campos de uma saída separada por NUL (`-z`).
pub(crate) fn records(output: &[u8]) -> impl Iterator<Item = String> {
    output
        .split(|byte| *byte == 0)
        .filter(|field| !field.is_empty())
        .map(|field| String::from_utf8_lossy(field).into_owned())
}

/// Lê o cano noutra thread: cheio, ele pararia o `git`.
fn drain(mut pipe: impl Read + Send + 'static) -> Receiver<Vec<u8>> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut buffer = [0; 8192];
        while let Ok(read @ 1..) = pipe.read(&mut buffer) {
            let chunk = buffer.iter().take(read).copied().collect();
            if sender.send(chunk).is_err() {
                break;
            }
        }
    });
    receiver
}

fn collect(chunks: Receiver<Vec<u8>>) -> Vec<u8> {
    let mut all = Vec::new();
    let deadline = Instant::now() + DRAIN;
    while let Some(left) = deadline.checked_duration_since(Instant::now())
        && let Ok(chunk) = chunks.recv_timeout(left)
    {
        all.extend(chunk);
    }
    all
}

fn cancelled(cancel: Option<&AtomicBool>) -> bool {
    cancel.is_some_and(|cancel| cancel.load(Ordering::Relaxed))
}

fn wait(
    child: &mut Child,
    timeout: Duration,
    cancel: Option<&AtomicBool>,
) -> Result<ExitStatus, GitError> {
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) if Instant::now() < deadline && !cancelled(cancel) => thread::sleep(POLL),
            Ok(None) => {
                kill_tree(child);
                return Err(if cancelled(cancel) {
                    GitError::Cancelled
                } else {
                    GitError::Timeout
                });
            }
            Err(error) => {
                kill_tree(child);
                return Err(error.into());
            }
        }
    }
}

#[cfg(windows)]
fn isolate(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

/// Um grupo próprio, para encerrar o `git` junto com o que ele chamou.
#[cfg(unix)]
fn isolate(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    command.process_group(0);
}

/// Encerra o `git` e os filhos dele (ganchos, `ssh`, assinatura).
fn kill_tree(child: &mut Child) {
    let id = child.id();
    #[cfg(windows)]
    let (program, args) = ("taskkill", ["/T", "/F", "/PID", &id.to_string()]);
    #[cfg(unix)]
    let (program, args) = ("kill", ["-KILL", "--", &format!("-{id}")]);
    let mut killer = Command::new(program);
    killer
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    isolate(&mut killer);
    // Se o de fora falhar, ao menos o `git` acaba.
    let _ = killer.status();
    let _ = child.kill();
    let _ = child.wait();
}
