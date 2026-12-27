//! O que mudou numa nota desde o último commit, em blocos de linhas.

use std::env;
use std::ffi::OsStr;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::process;
use std::sync::atomic::{AtomicU32, Ordering};

use scriba_core::vault::VaultPath;

use crate::merge::Scratch;
use crate::{Git, GitError, Limits};

/// O modo de um link simbólico num commit.
pub(crate) const LINK: &str = "120000";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Diff {
    Text(Vec<Hunk>),
    /// Não é texto: os tamanhos em bytes, zero do lado em que não existe.
    Binary {
        before: u64,
        after: u64,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hunk {
    /// Linhas iguais puladas antes deste bloco.
    pub skipped: u32,
    pub lines: Vec<Line>,
}

/// Com os dois números a linha é igual; só com o antigo, saiu; só com o novo,
/// entrou.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub old: Option<u32>,
    pub new: Option<u32>,
    /// Sem o fim de linha, seja LF ou CRLF.
    pub text: String,
}

impl Git {
    /// A diferença entre o último commit e o arquivo no disco. `from` é o nome
    /// que uma nota renomeada tinha lá.
    pub fn diff(&self, path: &VaultPath, from: Option<&VaultPath>) -> Result<Diff, GitError> {
        let old = format!("{}{}", self.prefix, from.unwrap_or(path));
        let path = format!("{}{path}", self.prefix);
        let file = self.root.join(&path);
        let now = contents(&file)?;
        let after = now.len() as u64;
        let Some((_, before)) = self.committed_entry(&old)? else {
            return Ok(match text(&now) {
                Some(text) => Diff::Text(added(text)),
                None => Diff::Binary { before: 0, after },
            });
        };
        // `diff HEAD` dá por apagado o que saiu do índice e continua no disco:
        // o que está no disco é comparado direto com o objeto do commit.
        let committed = match file.symlink_metadata() {
            Ok(_) => format!("HEAD:{old}"),
            Err(_) => "HEAD".to_owned(),
        };
        let pathspec = format!(":(top,literal){path}");
        let args = [
            "diff",
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            "-U3",
            // Com `autocrlf`, `HEAD:<caminho>` compara um commit em CRLF com o
            // disco já em LF. `Line` não leva o fim de linha: nota em que só ele
            // mudou sai sem blocos.
            "--ignore-cr-at-eol",
            &committed,
            "--",
            &pathspec,
        ];
        let output = self.run(args, Limits::READ)?;
        let binary = output
            .stdout
            .split(|byte| *byte == b'\n')
            .any(|line| line.starts_with(b"Binary files "));
        Ok(if binary || text(&now).is_none() {
            Diff::Binary { before, after }
        } else {
            Diff::Text(hunks(&output.stdout))
        })
    }

    /// A diferença entre dois textos que o repositório já tem, como os dois
    /// lados de um conflito. Nada é escrito nele.
    pub(crate) fn compare(&self, before: &str, after: &str) -> Result<Vec<Hunk>, GitError> {
        // Lida enquanto uma junção pode correr: a pasta dela fica intocada. Fora
        // do repositório, o que uma queda deixar fica com o sistema.
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("scriba-diff-{}-{number}", process::id());
        let scratch = Scratch::empty(env::temp_dir().join(name))?;
        let object = |name: &str, text: &str| {
            let file = scratch.0.join(name);
            fs::write(&file, text)?;
            let args = ["hash-object", "--no-filters"].map(OsStr::new);
            self.line(args.into_iter().chain([file.as_os_str()]))
        };
        let (before, after) = (object("before", before)?, object("after", after)?);
        let args = [
            "diff",
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            "-U3",
            "--ignore-cr-at-eol",
            &before,
            &after,
        ];
        Ok(hunks(&self.run(args, Limits::READ)?.stdout))
    }

    /// O arquivo como o último commit o escreveria no disco, com o fim de
    /// linha daqui; nenhum se o commit não o tem. De um link simbólico é um
    /// erro: o que se tem dele é o destino, não o que escrever.
    pub fn committed(&self, path: &VaultPath) -> Result<Option<Vec<u8>>, GitError> {
        let path = format!("{}{path}", self.prefix);
        match self.committed_entry(&path)? {
            None => return Ok(None),
            Some((true, _)) => return Err(std::io::Error::from(ErrorKind::Unsupported).into()),
            Some((false, _)) => {}
        }
        let object = format!("HEAD:{path}");
        let output = self.run(["cat-file", "--filters", &object], Limits::READ)?;
        Ok(Some(output.stdout))
    }

    /// Se é um link simbólico no `HEAD`, e o tamanho lá; nenhum se não está lá, ou se ainda não há
    /// commit.
    fn committed_entry(&self, path: &str) -> Result<Option<(bool, u64)>, GitError> {
        // Sai com zero quando o caminho não está lá: nenhuma mensagem leva o
        // nome da nota, que se passaria por outra falha.
        let args = ["ls-tree", "-l", "-z", "HEAD", "--", path];
        match self.run(args, Limits::READ) {
            Ok(output) => {
                let listed = String::from_utf8_lossy(&output.stdout);
                let mut fields = listed.split_whitespace();
                let link = fields.next() == Some(LINK);
                Ok(fields
                    .nth(2)
                    .and_then(|size| size.parse().ok())
                    .map(|size| (link, size)))
            }
            // A 128 é de qualquer erro fatal: só a falta do `HEAD` conta.
            Err(GitError::Other {
                code: Some(128),
                message,
            }) if message.contains("Not a valid object name HEAD") => Ok(None),
            Err(error) => Err(error),
        }
    }
}

/// O que o Git guardaria: de um link, o destino, sem segui-lo. Apagado é vazio.
fn contents(file: &Path) -> Result<Vec<u8>, GitError> {
    let read = match fs::read_link(file) {
        Ok(target) => Ok(target.into_os_string().into_encoded_bytes()),
        Err(_) => fs::read(file),
    };
    match read {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(error.into()),
        read => Ok(read.unwrap_or_default()),
    }
}

pub(crate) fn text(bytes: &[u8]) -> Option<&str> {
    std::str::from_utf8(bytes)
        .ok()
        .filter(|text| !text.contains('\0'))
}

/// Uma nota que o commit não tem: tudo entrou.
fn added(text: &str) -> Vec<Hunk> {
    let lines: Vec<_> = (1..)
        .zip(text.lines())
        .map(|(number, line)| Line {
            old: None,
            new: Some(number),
            text: line.to_owned(),
        })
        .collect();
    if lines.is_empty() {
        return Vec::new();
    }
    vec![Hunk { skipped: 0, lines }]
}

/// Lê os blocos `@@` da saída do `diff` de um arquivo.
fn hunks(output: &[u8]) -> Vec<Hunk> {
    let mut hunks: Vec<Hunk> = Vec::new();
    // Os números da próxima linha de cada lado; nenhum fora de um bloco.
    let mut next: Option<(u32, u32)> = None;
    let mut reached = 1;
    for line in String::from_utf8_lossy(output).lines() {
        if let Some((old, new)) = starts(line) {
            hunks.push(Hunk {
                skipped: old.saturating_sub(reached),
                lines: Vec::new(),
            });
            next = Some((old, new));
            reached = old;
            continue;
        }
        let (Some((old, new)), Some(hunk)) = (next.as_mut(), hunks.last_mut()) else {
            continue;
        };
        let mut chars = line.chars();
        let (in_old, in_new) = match chars.next() {
            // Vazia com `diff.suppressBlankEmpty`, que tira o espaço.
            Some(' ') | None => (true, true),
            Some('-') => (true, false),
            Some('+') => (false, true),
            // `\ No newline at end of file` não é uma linha.
            Some('\\') => continue,
            _ => {
                next = None;
                continue;
            }
        };
        hunk.lines.push(Line {
            old: in_old.then_some(*old),
            new: in_new.then_some(*new),
            text: chars.as_str().to_owned(),
        });
        *old += u32::from(in_old);
        *new += u32::from(in_new);
        reached = *old;
    }
    hunks
}

/// A primeira linha de cada lado em `@@ -a,b +c,d @@`. Um lado sem linhas diz a
/// anterior ao lugar.
fn starts(line: &str) -> Option<(u32, u32)> {
    let mut ranges = line.strip_prefix("@@ -")?.split(' ');
    let first = |range: &str| {
        let (start, count) = range.split_once(',').unwrap_or((range, "1"));
        Some(start.parse::<u32>().ok()? + u32::from(count == "0"))
    };
    let old = first(ranges.next()?)?;
    let new = first(ranges.next()?.strip_prefix('+')?)?;
    Some((old, new))
}
