//! O que mudou no vault desde o último commit, lido de
//! `status --porcelain=v2 -z`.

use std::collections::BTreeMap;

use scriba_core::vault::VaultPath;

use crate::error::without_secrets;
use crate::{Git, GitError, Limits, Output};

/// O que o Scriba grava para este computador só: não é guardado nem enviado.
const STATE: [&str; 6] = [
    "**/.scriba/session.json",
    "**/.scriba/graph/**",
    "**/.scriba/time/running",
    "**/.scriba/**/*.tmp",
    "**/.scriba/**/*.bak",
    "**/.scriba-*.tmp",
];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Status {
    /// Nenhum quando não há ramo atual.
    pub branch: Option<String>,
    /// O endereço para onde o vault vai, sem a senha.
    pub remote: Option<String>,
    /// Os commits por enviar; sem um ramo de lá com que comparar, todos.
    pub ahead: u32,
    pub behind: u32,
    /// Em ordem de caminho.
    pub changes: Vec<Changed>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Changed {
    pub path: VaultPath,
    pub kind: ChangeKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChangeKind {
    Edited,
    New,
    Deleted,
    Renamed { from: VaultPath },
}

impl Changed {
    /// Alguma parte do caminho começa por ponto, como `.scriba`: não é uma
    /// nota.
    pub fn is_settings(&self) -> bool {
        self.path.is_hidden()
    }
}

impl Git {
    /// Ramo, endereço, distância do outro lado e mudanças do vault.
    pub fn status(&self) -> Result<Status, GitError> {
        let output = self.porcelain()?;
        let (mut status, upstream, compared) = parse(&output.stdout, &self.prefix);
        let remote = upstream.as_deref().and_then(|name| name.split_once('/'));
        status.remote = self.address(remote.map_or("origin", |(remote, _)| remote))?;
        let there = if compared {
            Some("@{upstream}".to_owned())
        } else {
            self.count_unsent(&mut status)?
        };
        // À frente só no estado de um computador não há o que enviar (veja
        // `sync`). Contado do ancestral comum: o que só o outro lado andou não é
        // daqui.
        if status.ahead > 0
            && let Some(there) = there
            && let Some(base) = self.found(["merge-base", &there, "HEAD"])?
            && self.differing(&base, "HEAD")?.is_empty()
        {
            status.ahead = 0;
        }
        Ok(status)
    }

    /// O que falta enviar quando o `status` não compara: o ramo de lá pode
    /// existir sem ser acompanhado. Devolve a referência dele, se há uma.
    fn count_unsent(&self, status: &mut Status) -> Result<Option<String>, GitError> {
        // Sem ramo atual não há o que sincronizar.
        if status.branch.is_none() || status.remote.is_none() || self.commit_of("HEAD")?.is_none() {
            return Ok(None);
        }
        let tracking = self.upstream()?.tracking();
        let there = self.commit_of(&tracking)?.map(|_| tracking);
        let range = match &there {
            Some(there) => format!("{there}..HEAD"),
            None => "HEAD".to_owned(),
        };
        let count = self.line(["rev-list", "--count", &range])?;
        status.ahead = count.parse().unwrap_or(0);
        Ok(there)
    }

    fn porcelain(&self) -> Result<Output, GitError> {
        let args = [
            "status",
            "--porcelain=v2",
            "-z",
            "--branch",
            "--untracked-files=all",
            // Com `copies` na configuração da pessoa, uma cópia sairia como
            // renomeação de uma nota que continua no lugar.
            "--renames",
            "--",
        ];
        let args = args
            .map(str::to_owned)
            .into_iter()
            .chain(self.vault_paths());
        self.run(args, Limits::READ)
    }

    /// Os arquivos em que o `status` acusa algo, contados da raiz do repositório
    /// e terminados por NUL. Os repositórios dentro do vault ficam de fora.
    pub(crate) fn touched(&self) -> Result<Vec<u8>, GitError> {
        Ok(touched(&self.porcelain()?.stdout))
    }

    /// Os caminhos do vault que o Git guarda: a pasta dele, menos o estado
    /// deste computador.
    pub(crate) fn vault_paths(&self) -> impl Iterator<Item = String> {
        let vault = format!(":(top,literal){}", self.prefix);
        std::iter::once(vault).chain(without_state())
    }

    /// O estado deste computador, em qualquer pasta do repositório.
    pub(crate) fn state_paths(&self) -> impl Iterator<Item = String> {
        STATE.iter().map(|path| format!(":(top,glob){path}"))
    }

    /// O endereço de um `remote`, sem a senha; nenhum se não há um com o nome.
    pub(crate) fn address(&self, remote: &str) -> Result<Option<String>, GitError> {
        match self.run(["remote", "get-url", remote], Limits::READ) {
            Ok(output) => {
                let url = String::from_utf8_lossy(&output.stdout);
                Ok(Some(without_secrets(url.trim())))
            }
            // Não há um com esse nome.
            Err(GitError::Other { code: Some(2), .. }) => Ok(None),
            Err(error) => Err(error),
        }
    }
}

/// O que tira de um comando o estado deste computador.
pub(crate) fn without_state() -> impl Iterator<Item = String> {
    STATE
        .iter()
        .map(|path| format!(":(top,exclude,glob){path}"))
}

/// A saída do `status`, o ramo do outro lado e se o `git` comparou com ele. Os
/// caminhos vêm da raiz do repositório e saem contados do vault.
pub(crate) fn parse(output: &[u8], prefix: &str) -> (Status, Option<String>, bool) {
    let mut status = Status::default();
    let mut upstream = None;
    let mut compared = false;
    let mut changes = BTreeMap::new();
    let mut records = output.split(|byte| *byte == 0).map(String::from_utf8_lossy);
    while let Some(record) = records.next() {
        let Some((tag, rest)) = record.split_once(' ') else {
            continue;
        };
        if tag == "#" {
            compared |= rest.starts_with("branch.ab ");
            header(rest, &mut status, &mut upstream);
            continue;
        }
        // O nome antigo vem no registro seguinte.
        let from = (tag == "2").then(|| records.next()).flatten();
        let from = from.and_then(|from| relative(&from, prefix));
        let Some((path, kind)) = entry(tag, rest, from, prefix) else {
            continue;
        };
        // Tirado do índice e ainda no disco aparece duas vezes.
        if changes.insert(path.clone(), kind).is_some() {
            changes.insert(path, ChangeKind::Edited);
        }
    }
    recreated(&mut changes);
    status.changes = changes
        .into_iter()
        .map(|(path, kind)| Changed { path, kind })
        .collect();
    (status, upstream, compared)
}

/// Em bytes: no Linux, um nome pode não ser UTF-8.
fn touched(output: &[u8]) -> Vec<u8> {
    let mut list = Vec::new();
    let mut records = output.split(|byte| *byte == 0);
    while let Some(record) = records.next() {
        let fields = match record.first() {
            Some(b'?') => 2,
            Some(b'1') => 9,
            Some(b'2') => 10,
            Some(b'u') => 11,
            _ => continue,
        };
        let from = record.starts_with(b"2").then(|| records.next()).flatten();
        // `1 <XY> S...`: um submódulo, que também é outro repositório.
        let submodule = fields > 2 && record.get(5) == Some(&b'S');
        let path = record.splitn(fields, |byte| *byte == b' ').last();
        let path = path.filter(|path| !submodule && !path.ends_with(b"/"));
        for path in path.into_iter().chain(from) {
            list.extend(path);
            list.push(0);
        }
    }
    list
}

/// Renomeada, com outra criada no nome antigo: esse nome está no `HEAD`, e o
/// novo é que não está.
fn recreated(changes: &mut BTreeMap<VaultPath, ChangeKind>) {
    let pairs: Vec<_> = changes
        .iter()
        .filter_map(|(path, kind)| match kind {
            ChangeKind::Renamed { from } if changes.get(from) == Some(&ChangeKind::New) => {
                Some((path.clone(), from.clone()))
            }
            _ => None,
        })
        .collect();
    for (path, from) in pairs {
        changes.insert(path, ChangeKind::New);
        changes.insert(from, ChangeKind::Edited);
    }
}

pub(crate) fn relative(path: &str, prefix: &str) -> Option<VaultPath> {
    VaultPath::new(path.strip_prefix(prefix)?).ok()
}

/// O caminho e o que houve com ele, de um registro de mudança. `from` é o nome
/// antigo de um renomeado.
fn entry(
    tag: &str,
    rest: &str,
    from: Option<VaultPath>,
    prefix: &str,
) -> Option<(VaultPath, ChangeKind)> {
    // O caminho é o último campo, e pode ter espaços.
    let path = |fields| relative(rest.splitn(fields, ' ').nth(fields - 1)?, prefix);
    // Um submódulo é outro repositório, rastreado: também não é uma nota.
    let submodule = || {
        rest.split(' ')
            .nth(1)
            .is_some_and(|sub| sub.starts_with('S'))
    };
    match tag {
        "1" | "2" | "u" if submodule() => None,
        // Terminado em `/` é outro repositório dentro do vault, não uma nota.
        "?" if rest.ends_with('/') => None,
        "?" => Some((relative(rest, prefix)?, ChangeKind::New)),
        "1" => Some((path(8)?, edited(rest.get(..2)?)?)),
        // Renomeado e apagado em seguida: quem sumiu foi o nome antigo.
        "2" if rest.get(..2)?.ends_with('D') => Some((from?, ChangeKind::Deleted)),
        "2" => Some((path(9)?, ChangeKind::Renamed { from: from? })),
        "u" => Some((path(10)?, ChangeKind::Edited)),
        _ => None,
    }
}

fn header(line: &str, status: &mut Status, upstream: &mut Option<String>) {
    match line.split_once(' ') {
        Some(("branch.head", name)) if name != "(detached)" => {
            status.branch = Some(name.to_owned());
        }
        Some(("branch.upstream", name)) => *upstream = Some(name.to_owned()),
        Some(("branch.ab", counts)) => {
            let mut counts = counts
                .split(' ')
                .map(|count| count.get(1..).and_then(|n| n.parse().ok()).unwrap_or(0));
            status.ahead = counts.next().unwrap_or(0);
            status.behind = counts.next().unwrap_or(0);
        }
        _ => {}
    }
}

/// O que as duas letras, do índice e do disco, dizem em relação ao `HEAD`.
fn edited(codes: &str) -> Option<ChangeKind> {
    match codes {
        // Só anunciado, com `add -N`: o `HEAD` não o tem.
        ".A" => return Some(ChangeKind::New),
        // Tirado do índice e anunciado de novo: o `HEAD` o tem.
        "DA" => return Some(ChangeKind::Edited),
        _ => {}
    }
    match (codes.starts_with('A'), codes.ends_with('D')) {
        // Preparada e apagada antes de entrar num commit.
        (true, true) => None,
        (true, false) => Some(ChangeKind::New),
        (false, true) => Some(ChangeKind::Deleted),
        _ if codes.starts_with('D') => Some(ChangeKind::Deleted),
        _ => Some(ChangeKind::Edited),
    }
}
