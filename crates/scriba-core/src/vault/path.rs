//! Caminhos relativos à raiz do vault.

use std::fmt;

use super::VaultError;

/// Caminho relativo à raiz do vault, sempre com `/` como separador e sem `.`,
/// `..`, raiz ou unidade. É a chave usada pelos índices em qualquer sistema.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct VaultPath(String);

impl VaultPath {
    pub fn new(path: &str) -> Result<Self, VaultError> {
        let invalid = || VaultError::InvalidPath(path.to_owned());
        // No Linux `\` é um caractere de nome como outro qualquer.
        let unified = if cfg!(windows) {
            path.replace('\\', "/")
        } else {
            path.to_owned()
        };
        if unified.starts_with('/') || unified.contains('\0') {
            return Err(invalid());
        }
        let mut parts = Vec::new();
        for part in unified.split('/') {
            match part {
                "" | "." => {}
                ".." => return Err(invalid()),
                // Unidade (`C:`) ou fluxo alternativo do NTFS.
                _ if cfg!(windows) && part.contains(':') => return Err(invalid()),
                // O Windows ignora pontos e espaços finais: `.. ` viraria `..`.
                _ if cfg!(windows) && part.trim_end_matches(['.', ' ']).is_empty() => {
                    return Err(invalid());
                }
                _ => parts.push(part),
            }
        }
        if parts.is_empty() {
            return Err(invalid());
        }
        Ok(Self(parts.join("/")))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Último componente, com extensão.
    pub fn name(&self) -> &str {
        self.0.rsplit('/').next().unwrap_or(&self.0)
    }

    /// Último componente, sem extensão.
    pub fn stem(&self) -> &str {
        let name = self.name();
        match name.rfind('.') {
            Some(dot) if dot > 0 => &name[..dot],
            _ => name,
        }
    }

    pub fn extension(&self) -> Option<&str> {
        let name = self.name();
        match name.rfind('.') {
            Some(dot) if dot > 0 => Some(&name[dot + 1..]),
            _ => None,
        }
    }

    /// Se alguma parte do caminho começa por ponto.
    pub fn is_hidden(&self) -> bool {
        self.0.split('/').any(|part| part.starts_with('.'))
    }

    pub fn is_note(&self) -> bool {
        self.has_extension("md")
    }

    /// Se o nome termina em `.extension`, sem diferenciar maiúsculas. A
    /// extensão vem sem o primeiro ponto e pode ser composta: `a.b.md` tem as
    /// extensões `md` e `b.md`.
    pub fn has_extension(&self, extension: &str) -> bool {
        self.without_extension(extension).is_some()
    }

    /// O nome sem `.extension`, se termina nela e sobra algo antes.
    pub fn without_extension(&self, extension: &str) -> Option<&str> {
        let name = self.name();
        let dot = name.len().checked_sub(extension.len() + 1)?;
        let tail = name.get(dot..)?.strip_prefix('.')?;
        let matches = dot > 0 && tail.eq_ignore_ascii_case(extension);
        name.get(..dot).filter(|_| matches)
    }

    /// O nome e a extensão dele, que pode ser uma das compostas de `known`, como
    /// `excalidraw.md`.
    pub fn split_name(&self, known: &[&'static str]) -> (&str, Option<&str>) {
        let longest = known
            .iter()
            .filter_map(|one| self.without_extension(one))
            .min_by_key(|stem| stem.len());
        match longest {
            Some(stem) => (stem, self.name().get(stem.len() + 1..)),
            None => (self.stem(), self.extension()),
        }
    }

    /// Pasta que contém o caminho; `None` na raiz do vault.
    pub fn parent(&self) -> Option<VaultPath> {
        self.0
            .rsplit_once('/')
            .map(|(parent, _)| Self(parent.to_owned()))
    }

    /// Caminho de `name` dentro da pasta `parent` (`None` é a raiz).
    pub fn child(parent: Option<&VaultPath>, name: &str) -> Result<Self, VaultError> {
        match parent {
            Some(parent) => Self::new(&format!("{}/{name}", parent.0)),
            None => Self::new(name),
        }
    }

    /// Se é `base` ou está dentro dela, sem diferenciar maiúsculas.
    pub fn is_under(&self, base: &Self) -> bool {
        let base = base.0.to_lowercase();
        let path = self.0.to_lowercase();
        path.strip_prefix(&base)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    }

    /// Onde este caminho fica depois que `old`, ele mesmo ou uma pasta acima,
    /// virou `new`. `None` se não muda.
    pub fn moved(&self, old: &Self, new: &Self) -> Option<Self> {
        let rest = self.0.get(old.0.len()..).filter(|_| self.is_under(old))?;
        Self::new(&format!("{new}{rest}")).ok()
    }
}

impl fmt::Display for VaultPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Nome da cópia de conflito de um arquivo.
pub fn conflict_name(stem: &str, label: &str, time: &str, extension: Option<&str>) -> String {
    let name = format!("{stem} ({label} {time})");
    match extension {
        Some(extension) => format!("{name}.{extension}"),
        None => name,
    }
}

/// O nome de [`conflict_name`] na tentativa `number`: a primeira é ele mesmo, as
/// outras o numeram.
pub fn numbered_name(name: &str, number: u32) -> String {
    if number < 2 {
        return name.to_owned();
    }
    // A extensão, que pode ser composta, vem depois do parêntese.
    match name.rsplit_once(").") {
        Some((stem, extension)) => format!("{stem}) {number}.{extension}"),
        None => format!("{name} {number}"),
    }
}

/// Caractere que nenhum nome novo pode ter: controle ou um de `<>:"|?*\/#^[]`.
pub fn is_forbidden_name_char(c: char) -> bool {
    c.is_control() || "<>:\"|?*\\/#^[]".contains(c)
}

/// Recusa nomes novos que não funcionariam no Windows e no Linux, notas que
/// ficariam ocultas e nomes que um wikilink não conseguiria citar (`#^[]|`).
/// Arquivos já existentes não passam por aqui.
pub(super) fn check_new_name(name: &str) -> Result<(), VaultError> {
    const RESERVED: [&str; 4] = ["con", "prn", "aux", "nul"];
    let device = name.split('.').next().unwrap_or("").trim_end();
    let device = device.to_ascii_lowercase();
    let numbered = device.len() == 4
        && (device.starts_with("com") || device.starts_with("lpt"))
        && device.as_bytes()[3].is_ascii_digit();
    // Pastas ocultas (`.scriba`, `.trash`) são usadas pelo app; uma nota oculta
    // sumiria da árvore.
    let hidden_note = name.starts_with('.') && name.to_ascii_lowercase().ends_with(".md");
    let bad = hidden_note
        || name.ends_with(['.', ' '])
        || name.chars().any(is_forbidden_name_char)
        || RESERVED.contains(&device.as_str())
        || numbered;
    if bad {
        Err(VaultError::InvalidName(name.to_owned()))
    } else {
        Ok(())
    }
}
