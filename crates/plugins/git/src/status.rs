//! O que mudou no vault desde o último commit, lido de
//! `status --porcelain=v2 -z`.

use std::collections::{BTreeMap, BTreeSet};

use scriba_core::vault::VaultPath;

use crate::command::records;
use crate::error::without_secrets;
use crate::{Git, GitError, Limits, Output};

/// O que o Scriba grava para este computador só: não é guardado nem enviado. Em
/// qualquer caixa, que no Windows dá no mesmo arquivo.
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
    /// Os arquivos do vault já guardados e por enviar; nenhum sem endereço.
    pub unsent: BTreeSet<VaultPath>,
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

impl Status {
    /// O que houve com `path`; nenhum se não está nas mudanças.
    pub fn kind(&self, path: &VaultPath) -> Option<&ChangeKind> {
        let at = self
            .changes
            .binary_search_by(|change| change.path.cmp(path));
        self.changes.get(at.ok()?).map(|change| &change.kind)
    }

    /// O nome que `path` tinha no último commit, se foi renomeado.
    pub(crate) fn renamed_from(&self, path: &VaultPath) -> Option<&VaultPath> {
        match self.kind(path)? {
            ChangeKind::Renamed { from } => Some(from),
            _ => None,
        }
    }
}

impl Changed {
    /// Alguma parte do caminho começa por ponto, como `.scriba`: não é uma
    /// nota.
    pub fn is_settings(&self) -> bool {
        self.path.is_hidden()
    }
}

impl Git {
    /// Ramo, endereço, o que falta enviar e as mudanças do vault.
    pub fn status(&self) -> Result<Status, GitError> {
        let output = self.porcelain()?;
        let (mut status, upstream, ahead) = parse(&output.stdout, &self.prefix);
        let remote = upstream.as_deref().and_then(|name| name.split_once('/'));
        status.remote = self.address(remote.map_or("origin", |(remote, _)| remote))?;
        status.unsent = self.unsent(&status, ahead)?;
        Ok(status)
    }

    /// `ahead` é a distância que o `status` contou; nenhuma se não comparou, e
    /// o ramo de lá ainda pode existir sem ser acompanhado.
    fn unsent(&self, status: &Status, ahead: Option<u32>) -> Result<BTreeSet<VaultPath>, GitError> {
        // Sem ramo atual ou endereço não há o que sincronizar.
        let nowhere = status.branch.is_none() || status.remote.is_none();
        if nowhere || ahead == Some(0) || self.commit_of("HEAD")?.is_none() {
            return Ok(BTreeSet::new());
        }
        // Do ancestral comum: o que só o outro lado andou não é daqui.
        let tracking = self.upstream()?.tracking();
        let base = match self.commit_of(&tracking)? {
            Some(there) => self.found(["merge-base", &there, "HEAD"])?,
            None => None,
        };
        let base = match base {
            Some(base) => base,
            None => self.empty_tree()?,
        };
        let args = [
            "diff-tree",
            "-r",
            "-z",
            "--find-renames",
            "--name-only",
            &base,
            "HEAD",
            "--",
        ];
        let args = args.map(str::to_owned).into_iter();
        let output = self.run(args.chain(self.vault_paths()), Limits::READ)?;
        Ok(self.in_vault(records(&output.stdout)).into_iter().collect())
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
        STATE.iter().map(|path| format!(":(top,glob,icase){path}"))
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
        .map(|path| format!(":(top,exclude,glob,icase){path}"))
}

/// A saída do `status`, o ramo do outro lado e, se o `git` comparou com ele,
/// quantos commits só há aqui. Os caminhos vêm da raiz do repositório e saem
/// contados do vault.
pub(crate) fn parse(output: &[u8], prefix: &str) -> (Status, Option<String>, Option<u32>) {
    let mut status = Status::default();
    let mut upstream = None;
    let mut ahead = None;
    let mut changes = BTreeMap::new();
    let mut records = output.split(|byte| *byte == 0).map(String::from_utf8_lossy);
    while let Some(record) = records.next() {
        let Some((tag, rest)) = record.split_once(' ') else {
            continue;
        };
        if tag == "#" {
            match rest.split_once(' ') {
                Some(("branch.head", name)) if name != "(detached)" => {
                    status.branch = Some(name.to_owned());
                }
                Some(("branch.upstream", name)) => upstream = Some(name.to_owned()),
                Some(("branch.ab", counts)) => ahead = ahead_of(counts),
                _ => {}
            }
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
    (status, upstream, ahead)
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

/// O primeiro número de `+2 -13`.
fn ahead_of(counts: &str) -> Option<u32> {
    counts.split(' ').next()?.strip_prefix('+')?.parse().ok()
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
