//! Atualização do aplicativo (D26, D27), sem interface.
//!
//! O caminho de uma atualização:
//!
//! 1. [`stage::Updater::check`] descobre a versão mais nova pelo
//!    redirecionamento de `releases/latest` (sem a API, que tem um limite por
//!    IP), baixa o pacote e a assinatura, confere os dois e deixa o pacote em
//!    `<estado>/staged/`.
//! 2. Na abertura seguinte, [`install::apply`] confere tudo outra vez e troca o
//!    executável, guardando o anterior ao lado.
//! 3. [`install::finish`] abre o executável novo e espera ele avisar que subiu;
//!    se ele morrer antes, o anterior volta e aquela versão não é mais baixada.
//!
//! Nomes dos arquivos de um release (a tag é `v<versão>`):
//!
//! | Plataforma  | Pacote                              | Assinatura            |
//! |-------------|-------------------------------------|-----------------------|
//! | Windows x64 | `scriba-<versão>-windows-x64.zip`   | o mesmo nome + `.sig` |
//! | Linux x64   | `scriba-<versão>-linux-x64.tar.gz`  | o mesmo nome + `.sig` |
//!
//! Dentro do pacote há uma pasta com o nome dele sem a extensão, contendo o
//! arquivo `VERSION` e o executável (`scriba.exe` ou `bin/scriba`).
//!
//! A assinatura é ed25519 sobre o nome do pacote e o SHA-512 do conteúdo (ver
//! [`sign`]). O nome leva a versão e a plataforma, então um pacote antigo, mas
//! bem assinado, não passa por uma versão nova.

pub mod install;
pub mod net;
pub mod package;
pub mod release;
pub mod sign;
pub mod stage;

#[cfg(test)]
mod tests;

use std::fmt;
use std::io;
use std::time::SystemTime;

pub use net::{Fetch, Response};
pub use release::{Platform, RELEASES_URL};
pub use semver::Version;
pub use sign::PublicKey;
pub use stage::{Checked, Updater};

/// Por que uma atualização foi recusada ou não aconteceu.
#[derive(Debug)]
pub enum Error {
    /// Não deu para falar com o servidor.
    Network(io::Error),
    /// O servidor respondeu algo que não é o esperado.
    Response(String),
    /// O servidor não tem o arquivo.
    NotFound,
    /// O servidor limitou as consultas (`limited`) ou está com problema: não
    /// perguntar de novo antes de `until`.
    Busy { until: SystemTime, limited: bool },
    /// Não há assinatura, ela não confere ou é de outra chave ou outro arquivo.
    Signature,
    /// O pacote está bem assinado, mas o conteúdo não é o que o nome diz.
    Package(String),
    /// A chave pública embutida não é uma chave.
    Key,
    /// Arquivos no disco.
    Io(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Network(error) => write!(f, "rede: {error}"),
            Self::Response(what) => write!(f, "resposta inesperada: {what}"),
            Self::NotFound => f.write_str("arquivo não publicado"),
            Self::Busy { limited: true, .. } => f.write_str("o GitHub limitou as consultas"),
            Self::Busy { limited: false, .. } => f.write_str("o GitHub está indisponível"),
            Self::Signature => f.write_str("assinatura ausente ou inválida"),
            Self::Package(what) => write!(f, "pacote inválido: {what}"),
            Self::Key => f.write_str("chave pública inválida"),
            Self::Io(error) => write!(f, "arquivo: {error}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// Se o endereço pode ser consultado: HTTPS, ou HTTP só na própria máquina (o
/// servidor de mentira dos testes).
pub fn allowed_url(url: &str) -> bool {
    if url.starts_with("https://") {
        return true;
    }
    let Some(rest) = url.strip_prefix("http://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    // `usuario@servidor` esconderia o servidor de verdade.
    if authority.contains('@') {
        return false;
    }
    let host = authority.split(':').next().unwrap_or_default();
    matches!(host, "127.0.0.1" | "localhost")
}
