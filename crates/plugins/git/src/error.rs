//! O que pode dar errado com o `git`, decidido pelo código de saída e pela
//! mensagem, que sai sempre em inglês (`LC_ALL=C`).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    /// Junção, ou um `cherry-pick` ou `revert` pela metade.
    Merge,
    Rebase,
    /// Sem ramo atual.
    Detached,
    IndexLock,
}

/// Nenhuma mensagem guardada aqui leva a senha de um endereço.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GitError {
    NotInstalled,
    /// Com a versão instalada.
    TooOld(String),
    Offline,
    /// Com a resposta do Git, que a pessoa pode pedir para ver.
    Denied(String),
    Identity,
    Busy(Operation),
    Rejected,
    /// Os arquivos que a junção trocaria por cima; nenhum quando um deles sumiu
    /// antes de ser guardado.
    Blocked(Vec<String>),
    /// O endereço informado não é de um tipo aceito.
    Address,
    Timeout,
    /// O app pediu para parar o que usa a rede.
    Cancelled,
    Other {
        code: Option<i32>,
        message: String,
    },
}

const IDENTITY: &[&str] = &[
    "please tell me who you are",
    "unable to auto-detect email address",
    "empty ident name",
    "no email was given",
    "no name was given",
];
const BLOCKED: &[&str] = &["would be overwritten by"];
/// Do `add`, e não do `commit`, que diz `known to git`.
const GONE: &[&str] = &["did not match any files"];
const REJECTED: &[&str] = &["(fetch first)", "(non-fast-forward)"];
const INDEX_LOCK: &[&str] = &["index.lock': file exists"];
const DENIED: &[&str] = &[
    "authentication failed",
    "permission denied (",
    "denied to",
    "could not read username",
    "could not read password",
    "terminal prompts disabled",
    "returned error: 401",
    "returned error: 403",
    "host key verification failed",
];
const OFFLINE: &[&str] = &[
    "could not resolve host",
    "failed to connect",
    "couldn't connect",
    "connection refused",
    "connection timed out",
    "operation timed out",
    "no route to host",
    "network is unreachable",
];

impl GitError {
    pub(crate) fn from_exit(code: Option<i32>, stderr: &[u8], stdout: &[u8]) -> Self {
        // Poucos comandos explicam a falha na saída normal.
        let bytes = if stderr.trim_ascii().is_empty() {
            stdout
        } else {
            stderr
        };
        let message = without_secrets(String::from_utf8_lossy(bytes).trim());
        let lower = message.to_ascii_lowercase();
        let says = |needles: &[&str]| needles.iter().any(|needle| lower.contains(needle));
        if says(IDENTITY) {
            Self::Identity
        } else if says(BLOCKED) {
            Self::Blocked(listed(&message))
        } else if says(GONE) {
            Self::Blocked(Vec::new())
        } else if says(REJECTED) {
            Self::Rejected
        } else if says(INDEX_LOCK) {
            Self::Busy(Operation::IndexLock)
        } else if says(DENIED) {
            Self::Denied(message)
        } else if says(OFFLINE) {
            Self::Offline
        } else {
            Self::Other { code, message }
        }
    }
}

impl From<std::io::Error> for GitError {
    fn from(error: std::io::Error) -> Self {
        Self::Other {
            code: None,
            message: error.to_string(),
        }
    }
}

/// Os arquivos que o `git` lista, um por linha, recuados com tabulação.
fn listed(message: &str) -> Vec<String> {
    message
        .lines()
        .filter_map(|line| line.strip_prefix('\t'))
        .map(str::to_owned)
        .collect()
}

/// Troca `usuário:senha@` por `…@` em todo endereço do texto.
pub(crate) fn without_secrets(text: &str) -> String {
    let mut parts = text.split("://");
    let mut clean = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let end = part.find(char::is_whitespace).unwrap_or(part.len());
        let (address, rest) = part.split_at(end);
        let (secret, address) = address.split_at(secret_end(address));
        clean.push_str("://");
        if !secret.is_empty() {
            clean.push('…');
        }
        clean.push_str(address);
        clean.push_str(rest);
    }
    clean
}

/// Onde começa o `@` que separa a senha do servidor; zero sem senha.
fn secret_end(address: &str) -> usize {
    let authority = address.split('/').next().unwrap_or_default();
    // Uma `/` na senha corta o endereço antes do `@`. Uma porta só tem números.
    let cut = authority
        .split_once(':')
        .is_some_and(|(_, port)| !port.bytes().all(|byte| byte.is_ascii_digit()));
    let at = authority.rfind('@');
    at.or_else(|| address.rfind('@').filter(|_| cut))
        .unwrap_or(0)
}
