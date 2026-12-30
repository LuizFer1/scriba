//! O que o repositório do catálogo guarda: um `plugins/<id>.json` por plugin,
//! que diz só onde está o código, e o `blocked.json`.

use std::collections::BTreeMap;
use std::path::Path;

use semver::Version;
use serde::{Deserialize, Serialize};

/// Onde está o código de um plugin. Estes textos viram argumentos do `git` no
/// CI: só passa o que não tem como ser outra coisa.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Listing {
    /// `https://github.com/<dono>/<repositório>`.
    pub repository: String,
    /// O commit inteiro: uma tag ou um branch mudam de lugar.
    pub commit: String,
    /// A pasta do plugin dentro do repositório; vazia, é a raiz.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub folder: String,
}

#[derive(Clone, Debug, Default)]
pub struct Listings {
    pub(crate) plugins: BTreeMap<String, Listing>,
    pub(crate) blocked: Vec<Blocked>,
}

/// Uma versão que não deve rodar em lugar nenhum. Um campo com o nome errado
/// bloquearia o que não se quis.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Blocked {
    id: String,
    /// Vazio, são todas.
    #[serde(default)]
    versions: Vec<Version>,
    #[serde(default)]
    why: BTreeMap<String, String>,
}

impl Listings {
    pub fn read(repo: &Path) -> Result<Self, String> {
        let folder = repo.join("plugins");
        let failed = |error| format!("{}: {error}", folder.display());
        let mut plugins = BTreeMap::new();
        for file in std::fs::read_dir(&folder).map_err(failed)? {
            let path = file.map_err(failed)?.path();
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            if name == ".gitkeep" {
                continue;
            }
            let id = name.strip_suffix(".json").filter(|id| is_id(id));
            let id = id.ok_or_else(|| format!("{name}: o nome tem de ser <id>.json"))?;
            let listing: Listing = json(&path)?;
            listing.check().map_err(|why| format!("{name}: {why}"))?;
            plugins.insert(id.to_owned(), listing);
        }
        let blocked = json(&repo.join("blocked.json"))?;
        Ok(Self { plugins, blocked })
    }
}

impl Listing {
    fn check(&self) -> Result<(), String> {
        let path = self.repository.strip_prefix("https://github.com/");
        let parts = path.and_then(|path| path.split_once('/'));
        if !parts.is_some_and(|(owner, name)| is_name(owner) && is_name(name)) {
            return Err("repository tem de ser https://github.com/<dono>/<repositório>".into());
        }
        let digit = |c: u8| matches!(c, b'0'..=b'9' | b'a'..=b'f');
        if self.commit.len() != 40 || !self.commit.bytes().all(digit) {
            return Err("commit tem de ser o hash inteiro, com 40 dígitos".into());
        }
        if !self.folder.is_empty() && !self.folder.split('/').all(is_name) {
            return Err("folder tem de ser uma pasta de dentro do repositório".into());
        }
        Ok(())
    }

    /// Onde ler o código, ou o que mudou nele desde `before`.
    pub(crate) fn review(&self, before: Option<&Self>) -> String {
        let Self {
            repository, commit, ..
        } = self;
        match before.filter(|before| before.repository == *repository) {
            Some(before) => format!("{repository}/compare/{}...{commit}", before.commit),
            None if self.folder.is_empty() => format!("{repository}/tree/{commit}"),
            None => format!("{repository}/tree/{commit}/{}", self.folder),
        }
    }
}

fn is_id(text: &str) -> bool {
    let letter = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    !text.is_empty() && !text.starts_with('-') && text.chars().all(letter)
}

/// O nome de um dono, de um repositório ou de uma pasta.
fn is_name(text: &str) -> bool {
    let letter = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.');
    text.starts_with(|c: char| c.is_ascii_alphanumeric()) && text.chars().all(letter)
}

fn json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, String> {
    let failed = |error: &dyn std::fmt::Display| format!("{}: {error}", path.display());
    let text = std::fs::read(path).map_err(|error| failed(&error))?;
    serde_json::from_slice(&text).map_err(|error| failed(&error))
}
