//! O que está errado num pacote.

use std::io;

use crate::Failure;

/// Um erro no manifesto: onde (`contributes.blocks[0]`) e qual.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub at: String,
    pub what: What,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    Missing,
    Invalid,
    TooLong,
    Repeated,
    /// Já é do Scriba.
    Taken,
}

/// Por que um pacote não serve.
#[derive(Debug)]
pub enum PackageError {
    /// Falta um arquivo.
    Missing(&'static str),
    /// Um arquivo passa do tamanho.
    TooLarge(&'static str),
    /// O manifesto não se lê: o que o leitor de JSON disse.
    Manifest(String),
    /// Escrito para uma API que este Scriba não tem.
    Api(String),
    Problems(Vec<Problem>),
    /// O WASM não roda.
    Unfit(Failure),
    /// O arquivo ou a pasta não se abre.
    Io(io::Error),
}

impl From<io::Error> for PackageError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}
