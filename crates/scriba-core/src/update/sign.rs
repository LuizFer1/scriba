//! Assinatura ed25519 dos pacotes (D27).
//!
//! O que se assina é um texto de três linhas, cada uma terminada em `\n`:
//!
//! ```text
//! scriba-update-v1
//! <nome do pacote>
//! <SHA-512 do pacote, em hexadecimal>
//! ```
//!
//! O índice do catálogo de plugins usa a mesma rotina com outra primeira linha
//! ([`Purpose`]), além de outra chave: uma assinatura não serve para a outra
//! coisa.
//!
//! O arquivo `.sig` traz os 64 bytes da assinatura em hexadecimal. Chaves são os
//! 32 bytes em hexadecimal.

use std::io::{self, Read};

use ed25519_dalek::{Signature, Signer as _, SigningKey, VerifyingKey};
use sha2::{Digest as _, Sha512};

use super::Error;

/// O que o arquivo de configuração traz enquanto não há chave.
pub const PLACEHOLDER: &str = "PLACEHOLDER";

/// O que o texto assinado é.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    /// Um pacote de atualização do Scriba.
    Update,
    /// O índice do catálogo de plugins.
    Catalog,
}

impl Purpose {
    fn line(self) -> &'static str {
        match self {
            Self::Update => "scriba-update-v1",
            Self::Catalog => "scriba-catalog-v1",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublicKey(VerifyingKey);

impl PublicKey {
    /// Lê a chave de um texto como o de `packaging/update-public-key.txt`:
    /// linhas com `#` são comentário, a primeira outra é a chave. `None` enquanto
    /// for [`PLACEHOLDER`].
    pub fn from_config(text: &str) -> Result<Option<Self>, Error> {
        let line = text
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty() && !line.starts_with('#'))
            .ok_or(Error::Key)?;
        if line == PLACEHOLDER {
            return Ok(None);
        }
        let bytes: [u8; 32] = from_hex(line).ok_or(Error::Key)?;
        let key = VerifyingKey::from_bytes(&bytes).map_err(|_| Error::Key)?;
        // Uma chave fraca aceitaria assinaturas forjadas.
        if key.is_weak() {
            return Err(Error::Key);
        }
        Ok(Some(Self(key)))
    }

    pub fn to_hex(&self) -> String {
        to_hex(self.0.as_bytes())
    }

    /// Confere `signature` (o texto do `.sig`) para o pacote `name` com o
    /// conteúdo lido de `package`.
    pub fn verify(&self, name: &str, package: impl Read, signature: &str) -> Result<(), Error> {
        self.verify_as(Purpose::Update, name, package, signature)
    }

    /// O mesmo, para o que `purpose` diz.
    pub fn verify_as(
        &self,
        purpose: Purpose,
        name: &str,
        package: impl Read,
        signature: &str,
    ) -> Result<(), Error> {
        let bytes: [u8; 64] = from_hex(signature.trim()).ok_or(Error::Signature)?;
        let message = message(purpose, name, package)?;
        self.0
            .verify_strict(message.as_bytes(), &Signature::from_bytes(&bytes))
            .map_err(|_| Error::Signature)
    }
}

/// A chave privada, usada só para assinar releases.
pub struct SecretKey(SigningKey);

impl SecretKey {
    /// Uma chave nova a partir de 32 bytes aleatórios.
    pub fn from_seed(seed: [u8; 32]) -> Self {
        Self(SigningKey::from_bytes(&seed))
    }

    pub fn from_hex(text: &str) -> Result<Self, Error> {
        from_hex(text.trim()).map(Self::from_seed).ok_or(Error::Key)
    }

    pub fn to_hex(&self) -> String {
        to_hex(&self.0.to_bytes())
    }

    pub fn public(&self) -> PublicKey {
        PublicKey(self.0.verifying_key())
    }

    /// O conteúdo do arquivo `.sig` do pacote `name`.
    pub fn sign(&self, name: &str, package: impl Read) -> Result<String, Error> {
        self.sign_as(Purpose::Update, name, package)
    }

    /// O mesmo, para o que `purpose` diz.
    pub fn sign_as(
        &self,
        purpose: Purpose,
        name: &str,
        package: impl Read,
    ) -> Result<String, Error> {
        let message = message(purpose, name, package)?;
        Ok(format!(
            "{}\n",
            to_hex(&self.0.sign(message.as_bytes()).to_bytes())
        ))
    }
}

fn message(purpose: Purpose, name: &str, mut package: impl Read) -> io::Result<String> {
    let mut digest = Sha512::new();
    let mut buffer = vec![0; 64 * 1024];
    loop {
        match package.read(&mut buffer) {
            Ok(0) => break,
            Ok(count) => digest.update(&buffer[..count]),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    Ok(format!(
        "{}\n{name}\n{}\n",
        purpose.line(),
        to_hex(digest.finalize().as_slice())
    ))
}

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn from_hex<const N: usize>(text: &str) -> Option<[u8; N]> {
    if text.len() != N * 2 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut bytes = [0; N];
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(bytes)
}
