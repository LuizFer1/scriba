//! Leitura dos links `scriba://` (`open`, `new` e `task`).
//!
//! Só interpreta e valida; quem recebe o pedido decide o que fazer com ele.

use std::fmt;

use crate::links::percent_decode_strict;
use crate::vault::VaultPath;

/// Tamanho máximo do link inteiro.
pub const MAX_LINK_BYTES: usize = 64 * 1024;

const SCHEME: &str = "scriba://";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkRequest {
    pub vault: String,
    pub action: LinkAction,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkAction {
    Open {
        file: VaultPath,
    },
    New {
        name: VaultPath,
        content: Option<String>,
    },
    Task {
        text: String,
        note: Option<VaultPath>,
        due: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UriError {
    TooLong,
    BadScheme,
    UnknownAction(String),
    BadEncoding(String),
    Repeated(String),
    Unknown(String),
    Missing(&'static str),
    InvalidValue(&'static str),
}

impl fmt::Display for UriError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLong => write!(f, "link larger than {MAX_LINK_BYTES} bytes"),
            Self::BadScheme => write!(f, "not a scriba:// link"),
            Self::UnknownAction(action) => write!(f, "unknown action `{action}`"),
            Self::BadEncoding(part) => write!(f, "invalid encoding in `{part}`"),
            Self::Repeated(key) => write!(f, "repeated parameter `{key}`"),
            Self::Unknown(key) => write!(f, "unknown parameter `{key}`"),
            Self::Missing(key) => write!(f, "missing parameter `{key}`"),
            Self::InvalidValue(key) => write!(f, "invalid value for `{key}`"),
        }
    }
}

impl std::error::Error for UriError {}

/// Os parâmetros já decodificados, na ordem em que apareceram.
struct Params(Vec<(String, String)>);

impl Params {
    fn parse(query: &str) -> Result<Self, UriError> {
        let mut pairs: Vec<(String, String)> = Vec::new();
        for part in query.split('&').filter(|part| !part.is_empty()) {
            let (key, value) = part.split_once('=').unwrap_or((part, ""));
            let decode = |text: &str| {
                percent_decode_strict(text).ok_or_else(|| UriError::BadEncoding(part.to_owned()))
            };
            let (key, value) = (decode(key)?, decode(value)?);
            if pairs.iter().any(|(known, _)| *known == key) {
                return Err(UriError::Repeated(key));
            }
            pairs.push((key, value));
        }
        Ok(Self(pairs))
    }

    /// Recusa o que não está em `allowed`.
    fn only(&self, allowed: &[&str]) -> Result<(), UriError> {
        match self
            .0
            .iter()
            .find(|(key, _)| !allowed.contains(&key.as_str()))
        {
            Some((key, _)) => Err(UriError::Unknown(key.clone())),
            None => Ok(()),
        }
    }

    fn get(&self, key: &str) -> Option<&str> {
        let found = self.0.iter().find(|(known, _)| known == key);
        found.map(|(_, value)| value.as_str())
    }

    fn required(&self, key: &'static str) -> Result<&str, UriError> {
        self.get(key)
            .filter(|value| !value.is_empty())
            .ok_or(UriError::Missing(key))
    }
}

pub fn parse(link: &str) -> Result<LinkRequest, UriError> {
    if link.len() > MAX_LINK_BYTES {
        return Err(UriError::TooLong);
    }
    let head = link.get(..SCHEME.len()).ok_or(UriError::BadScheme)?;
    if !head.eq_ignore_ascii_case(SCHEME) {
        return Err(UriError::BadScheme);
    }
    let rest = link.get(SCHEME.len()..).ok_or(UriError::BadScheme)?;
    let (action, query) = rest.split_once('?').unwrap_or((rest, ""));
    let params = Params::parse(query)?;
    reject_nul(&params)?;
    let action = match action.to_ascii_lowercase().as_str() {
        "open" => {
            params.only(&["vault", "file"])?;
            LinkAction::Open {
                file: path(&params, "file")?,
            }
        }
        "new" => {
            params.only(&["vault", "name", "content"])?;
            LinkAction::New {
                name: path(&params, "name")?,
                content: params.get("content").map(str::to_owned),
            }
        }
        "task" => {
            params.only(&["vault", "text", "note", "due"])?;
            LinkAction::Task {
                text: params.required("text")?.to_owned(),
                note: optional_path(&params, "note")?,
                due: params.get("due").map(str::to_owned),
            }
        }
        _ => return Err(UriError::UnknownAction(action.to_owned())),
    };
    let vault = params.required("vault")?;
    if vault.contains(['/', '\\', ':']) || vault.trim_matches(['.', ' ']).is_empty() {
        return Err(UriError::InvalidValue("vault"));
    }
    Ok(LinkRequest {
        vault: vault.to_owned(),
        action,
    })
}

fn reject_nul(params: &Params) -> Result<(), UriError> {
    match params.0.iter().find(|(_, value)| value.contains('\0')) {
        Some((key, _)) => Err(UriError::BadEncoding(key.clone())),
        None => Ok(()),
    }
}

fn path(params: &Params, key: &'static str) -> Result<VaultPath, UriError> {
    let value = params.required(key)?;
    // `:` vale em qualquer sistema: unidade (`C:`) nunca é um caminho do vault.
    if value.contains(':') {
        return Err(UriError::InvalidValue(key));
    }
    VaultPath::new(value).map_err(|_| UriError::InvalidValue(key))
}

fn optional_path(params: &Params, key: &'static str) -> Result<Option<VaultPath>, UriError> {
    match params.get(key) {
        None => Ok(None),
        Some("") => Err(UriError::InvalidValue(key)),
        Some(_) => path(params, key).map(Some),
    }
}

#[cfg(test)]
mod tests;
