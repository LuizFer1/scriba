//! Estado pequeno em texto (`chave=valor`) que a interface guarda fora do vault.

use std::collections::HashMap;
use std::str::FromStr;

use super::TimeError;

/// Protege barras, tabulações e quebras de linha para caberem numa linha.
pub(super) fn escape(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
        .replace('\t', "\\t")
}

pub(super) fn unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

/// Monta um estado: cabeçalho e um par por linha.
#[derive(Debug)]
pub(super) struct Writer(String);

impl Writer {
    pub fn new(header: &str) -> Self {
        Self(format!("{header}\n"))
    }

    pub fn put(&mut self, key: &str, value: impl ToString) {
        self.0.push_str(key);
        self.0.push('=');
        self.0.push_str(&escape(&value.to_string()));
        self.0.push('\n');
    }

    pub fn put_some(&mut self, key: &str, value: Option<impl ToString>) {
        if let Some(value) = value {
            self.put(key, value);
        }
    }

    pub fn finish(self) -> String {
        self.0
    }
}

#[derive(Debug)]
pub(super) struct Reader(HashMap<String, String>);

impl Reader {
    pub fn new(header: &str, text: &str) -> Result<Self, TimeError> {
        let mut lines = text.lines();
        if lines.next() != Some(header) {
            return Err(TimeError::InvalidState);
        }
        let pairs = lines
            .filter_map(|line| line.split_once('='))
            .map(|(key, value)| (key.to_owned(), unescape(value)))
            .collect();
        Ok(Self(pairs))
    }

    pub fn text(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned()
    }

    /// Valor opcional; presente e ilegível é erro.
    pub fn optional<T: FromStr>(&self, key: &str) -> Result<Option<T>, TimeError> {
        self.0
            .get(key)
            .map(|value| value.parse().map_err(|_| TimeError::InvalidState))
            .transpose()
    }

    pub fn required<T: FromStr>(&self, key: &str) -> Result<T, TimeError> {
        self.optional(key)?.ok_or(TimeError::InvalidState)
    }
}
