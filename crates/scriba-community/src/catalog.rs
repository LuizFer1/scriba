//! O catálogo: a lista assinada dos plugins publicados e dos bloqueados.
//!
//! `index.signed` traz a assinatura na primeira linha e, embaixo, o JSON que ela
//! assina: num arquivo só, os dois são sempre da mesma publicação. Ao lado dele
//! ficam `<id>-<versão>.zip` e `<id>-<versão>.md`, que valem pelo tamanho e pelo
//! SHA-256 escritos no índice.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use jiff::{Timestamp, ToSpan as _};
use scriba_core::atomic::write_atomic;
use scriba_core::update::sign::Purpose;
use scriba_core::update::{Fetch, PublicKey, allowed_url};
use semver::Version;
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest as _, Sha256};

use crate::manifest::{Manifest, Texts};
use crate::package::parse;
use crate::records::package_file;
use crate::{Package, PackageError, Surroundings};

/// O nome do índice, no servidor e na pasta de configuração.
const INDEX: &str = "index.signed";
const KEPT: &str = "catalog.signed";
/// O que a assinatura diz que o texto é.
pub const SIGNED_NAME: &str = "index";
const MAX_INDEX: u64 = 8 << 20;
const MAX_PACKAGE: u64 = 12 << 20;
const MAX_README: u64 = 1 << 20;
/// Um prazo mais longe que isto não vale: a validade existe para acabar.
const LONGEST_DAYS: i64 = 45;

#[derive(Debug)]
pub enum CatalogError {
    /// Não deu para falar com o servidor.
    Offline(io::Error),
    /// O servidor respondeu com um erro.
    Status(u16),
    /// O servidor, ou o índice, não tem o que se pediu.
    NotFound,
    /// O índice não é do catálogo do Scriba.
    Signature,
    /// Bem assinado, mas não se lê.
    Unread(String),
    /// Mais antigo que um já visto.
    Older,
    /// O índice venceu: não se sabe o que foi bloqueado depois.
    Expired,
    Blocked,
    /// O arquivo não é o que o índice descreve.
    Altered,
    Package(PackageError),
    Io(io::Error),
}

#[derive(Clone, Debug)]
pub struct Catalog {
    /// Só cresce, a cada publicação.
    pub number: u64,
    expires: Timestamp,
    pub plugins: BTreeMap<String, Entry>,
    /// Os que pedem um Scriba mais novo que este.
    pub newer: Vec<Newer>,
    blocked: Vec<Blocked>,
}

/// Um plugin publicado, na versão mais nova dele.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub manifest: Manifest,
    package: Asset,
    readme: Option<Asset>,
}

impl Entry {
    pub fn has_readme(&self) -> bool {
        self.readme.is_some()
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
struct Asset {
    size: u64,
    sha256: String,
}

/// O que dá para ler do manifesto de um plugin que este Scriba não roda.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Newer {
    pub id: String,
    pub api: String,
    #[serde(default)]
    pub name: Texts,
    #[serde(default)]
    pub summary: Texts,
    #[serde(default)]
    pub author: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
struct Blocked {
    id: String,
    /// Vazio, são todas.
    #[serde(default)]
    versions: Vec<Version>,
    #[serde(default)]
    why: Texts,
}

/// O índice como vem escrito. Uma entrada que não se lê não esconde as outras,
/// mas um bloqueio que não se lê recusa o índice todo.
#[derive(Deserialize)]
struct Written {
    number: u64,
    /// `2027-02-01T00:00:00Z`.
    expires: String,
    #[serde(default)]
    plugins: Vec<Value>,
    #[serde(default)]
    blocked: Vec<Blocked>,
}

#[derive(Deserialize)]
struct WrittenEntry {
    manifest: Value,
    package: Asset,
    readme: Option<Asset>,
}

impl Catalog {
    pub fn read(
        signed: &[u8],
        key: &PublicKey,
        around: Surroundings,
    ) -> Result<Self, CatalogError> {
        let end = signed.iter().position(|byte| *byte == b'\n');
        let (signature, text) = signed.split_at(end.map_or(signed.len(), |end| end + 1));
        let signature = str::from_utf8(signature).map_err(|_| CatalogError::Signature)?;
        key.verify_as(Purpose::Catalog, SIGNED_NAME, text, signature)
            .map_err(|_| CatalogError::Signature)?;
        let written: Written = serde_json::from_slice(text)
            .map_err(|error| CatalogError::Unread(error.to_string()))?;
        let expires = written.expires.parse();
        let expires = expires.map_err(|_| CatalogError::Unread(written.expires))?;
        let mut catalog = Self {
            number: written.number,
            expires,
            plugins: BTreeMap::new(),
            newer: Vec::new(),
            blocked: written.blocked,
        };
        for entry in written.plugins {
            catalog.list(entry, around);
        }
        Ok(catalog)
    }

    fn list(&mut self, entry: Value, around: Surroundings) {
        let Ok(entry) = serde_json::from_value::<WrittenEntry>(entry) else {
            return;
        };
        match parse(entry.manifest.to_string().as_bytes(), around) {
            Ok(manifest) => {
                let entry = Entry {
                    manifest,
                    package: entry.package,
                    readme: entry.readme,
                };
                self.plugins.insert(entry.manifest.id.clone(), entry);
            }
            Err(PackageError::Api(_)) => {
                self.newer.extend(serde_json::from_value(entry.manifest));
            }
            Err(_) => {}
        }
    }

    /// Se ainda se pode instalar por ele. Os bloqueios valem sempre.
    pub fn is_fresh(&self, now: Timestamp) -> bool {
        let latest = now + (24 * LONGEST_DAYS).hours();
        now < self.expires && self.expires <= latest
    }

    /// Por que esta versão foi bloqueada, se foi.
    pub fn blocked(&self, id: &str, version: &Version) -> Option<&Texts> {
        let mut blocked = self.blocked.iter();
        let here = |it: &&Blocked| it.versions.is_empty() || it.versions.contains(version);
        let found = blocked.find(|it| it.id == id && here(it));
        found.map(|blocked| &blocked.why)
    }
}

/// De onde o catálogo vem.
#[derive(Clone)]
pub struct Source<F> {
    /// O endereço da pasta dos arquivos.
    pub url: String,
    pub key: PublicKey,
    pub fetch: F,
    pub around: Surroundings,
}

/// Um pacote baixado, conferido e experimentado, ainda sem gravar.
#[derive(Clone, Debug)]
pub struct Ready {
    pub package: Package,
    zip: Vec<u8>,
}

impl<F: Fetch> Source<F> {
    /// O último índice aceito, conferido outra vez.
    pub fn saved(&self, dir: &Path) -> Option<Catalog> {
        let signed = std::fs::read(kept(dir)).ok()?;
        Catalog::read(&signed, &self.key, self.around).ok()
    }

    /// Busca o índice e o guarda no lugar do anterior.
    pub fn refresh(&self, dir: &Path) -> Result<Catalog, CatalogError> {
        let signed = self.get(INDEX, MAX_INDEX)?;
        let catalog = Catalog::read(&signed, &self.key, self.around)?;
        if self
            .saved(dir)
            .is_some_and(|saved| catalog.number < saved.number)
        {
            return Err(CatalogError::Older);
        }
        std::fs::create_dir_all(dir).map_err(CatalogError::Io)?;
        write_atomic(&kept(dir), &signed).map_err(CatalogError::Io)?;
        Ok(catalog)
    }

    pub fn readme(&self, entry: &Entry) -> Result<String, CatalogError> {
        let readme = entry.readme.as_ref().ok_or(CatalogError::NotFound)?;
        let text = self.asset(&entry.manifest, "md", readme, MAX_README)?;
        Ok(String::from_utf8_lossy(&text).into_owned())
    }

    /// Baixa a versão publicada de `id`. Só devolve um pacote que é o do índice
    /// e que roda.
    pub fn download(
        &self,
        catalog: &Catalog,
        id: &str,
        now: Timestamp,
    ) -> Result<Ready, CatalogError> {
        if !catalog.is_fresh(now) {
            return Err(CatalogError::Expired);
        }
        let entry = catalog.plugins.get(id).ok_or(CatalogError::NotFound)?;
        if catalog.blocked(id, &entry.manifest.version).is_some() {
            return Err(CatalogError::Blocked);
        }
        let zip = self.asset(&entry.manifest, "zip", &entry.package, MAX_PACKAGE)?;
        let package = Package::from_zip(io::Cursor::new(&zip), self.around);
        let package = package.map_err(CatalogError::Package)?;
        // As permissões que a pessoa viu são as do índice.
        if package.manifest != entry.manifest {
            return Err(CatalogError::Altered);
        }
        package.try_out().map_err(CatalogError::Package)?;
        Ok(Ready { package, zip })
    }

    fn asset(
        &self,
        manifest: &Manifest,
        kind: &str,
        asset: &Asset,
        limit: u64,
    ) -> Result<Vec<u8>, CatalogError> {
        let name = format!("{}-{}.{kind}", manifest.id, manifest.version);
        let content = self.get(&name, asset.size.min(limit))?;
        let same = content.len() as u64 == asset.size && hash(&content) == asset.sha256;
        same.then_some(content).ok_or(CatalogError::Altered)
    }

    fn get(&self, name: &str, limit: u64) -> Result<Vec<u8>, CatalogError> {
        let url = format!("{}/{name}", self.url.trim_end_matches('/'));
        if !allowed_url(&url) {
            return Err(CatalogError::Offline(io::ErrorKind::InvalidInput.into()));
        }
        let mut content = Vec::new();
        let response = self.fetch.get(&url, limit, &mut content);
        let response = response.map_err(|error| match error.kind() {
            io::ErrorKind::FileTooLarge => CatalogError::Altered,
            _ => CatalogError::Offline(error),
        });
        match response?.status {
            200 => Ok(content),
            404 => Err(CatalogError::NotFound),
            status => Err(CatalogError::Status(status)),
        }
    }
}

impl Ready {
    /// Grava o pacote ao lado da versão em uso, que continua até o registro
    /// mudar.
    pub fn keep(&self, dir: &Path) -> io::Result<()> {
        let manifest = &self.package.manifest;
        let file = package_file(dir, &manifest.id, &manifest.version);
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder)?;
        }
        write_atomic(&file, &self.zip)
    }
}

fn kept(dir: &Path) -> PathBuf {
    dir.join(KEPT)
}

/// O SHA-256 em hexadecimal, como o índice o escreve.
pub fn hash(content: &[u8]) -> String {
    let hash = Sha256::digest(content);
    hash.iter().map(|byte| format!("{byte:02x}")).collect()
}
