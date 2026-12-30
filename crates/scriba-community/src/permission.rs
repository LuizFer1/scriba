//! O que um plugin pode pedir para alcançar.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// No manifesto: `notes:read`, `notes:write` ou `network:api.exemplo.com`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum Permission {
    ReadNotes,
    /// Inclui ler.
    WriteNotes,
    /// Este endereço, e nenhum abaixo dele.
    Network(String),
}

impl FromStr for Permission {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        match text.split_once(':') {
            Some(("notes", "read")) => Ok(Self::ReadNotes),
            Some(("notes", "write")) => Ok(Self::WriteNotes),
            Some(("network", host)) if is_public_name(host) => Ok(Self::Network(host.to_owned())),
            _ => Err(format!("unknown permission `{text}`")),
        }
    }
}

impl TryFrom<String> for Permission {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        text.parse()
    }
}

impl From<Permission> for String {
    fn from(permission: Permission) -> Self {
        permission.to_string()
    }
}

impl fmt::Display for Permission {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ReadNotes => f.write_str("notes:read"),
            Self::WriteNotes => f.write_str("notes:write"),
            Self::Network(host) => write!(f, "network:{host}"),
        }
    }
}

/// Um nome de domínio, em minúsculas e ASCII: nem número de IP, nem nome de
/// rede local, nem porta, nem `*`.
pub(crate) fn is_public_name(host: &str) -> bool {
    let labels: Vec<&str> = host.split('.').collect();
    let letters = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    let valid = |label: &&str| {
        (1..=63).contains(&label.len())
            && label.chars().all(letters)
            && !label.starts_with('-')
            && !label.ends_with('-')
    };
    let last = labels.last().copied().unwrap_or_default();
    host.len() <= 253
        && labels.len() >= 2
        && labels.iter().all(valid)
        && last.starts_with(|c: char| c.is_ascii_lowercase())
        && !["local", "localhost", "internal", "lan", "home", "arpa"].contains(&last)
}
