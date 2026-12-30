//! Um plugin pronto para instalar: uma pasta ou um `.zip` com `manifest.json`,
//! `plugin.wasm` e, se quiser, `README.md`. Só estes três são lidos, pelo nome
//! exato.

use std::fs::File;
use std::io::{self, Read, Seek};
use std::path::Path;
use std::time::Instant;

use scriba_plugin_api::{Answer, Call, Context, Error, ErrorKind, Message, Request};
use serde::Deserialize;
use zip::ZipArchive;
use zip::result::ZipError;

use crate::manifest::{Manifest, Surroundings, runs_here};
use crate::problem::PackageError;
use crate::{Engine, Host, Limits, Stop};

const MANIFEST: &str = "manifest.json";
const WASM: &str = "plugin.wasm";
const README: &str = "README.md";
/// Os arquivos que se leem de uma pasta.
pub const NAMES: &[&str] = &[MANIFEST, WASM, README];

/// O nome e o tamanho máximo de cada arquivo.
const FILES: [(&str, u64); 3] = [(MANIFEST, 256 << 10), (WASM, 10 << 20), (README, 1 << 20)];

#[derive(Clone, Debug)]
pub struct Package {
    pub manifest: Manifest,
    pub wasm: Vec<u8>,
    pub readme: Option<String>,
}

impl Package {
    pub fn from_folder(folder: &Path, around: Surroundings) -> Result<Self, PackageError> {
        Self::read(around, |name, limit| match File::open(folder.join(name)) {
            Ok(file) => take(file, name, limit).map(Some),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        })
    }

    pub fn from_zip(zip: impl Read + Seek, around: Surroundings) -> Result<Self, PackageError> {
        let mut zip = ZipArchive::new(zip).map_err(io::Error::from)?;
        Self::read(around, |name, limit| match zip.by_name(name) {
            Ok(file) => take(file, name, limit).map(Some),
            Err(ZipError::FileNotFound) => Ok(None),
            Err(error) => Err(io::Error::from(error).into()),
        })
    }

    fn read(
        around: Surroundings,
        mut file: impl FnMut(&'static str, u64) -> Result<Option<Vec<u8>>, PackageError>,
    ) -> Result<Self, PackageError> {
        let [manifest, wasm, readme] = FILES.map(|(name, limit)| file(name, limit));
        let manifest = manifest?.ok_or(PackageError::Missing(MANIFEST))?;
        let manifest = parse(&manifest, around)?;
        Ok(Self {
            manifest,
            wasm: wasm?.ok_or(PackageError::Missing(WASM))?,
            readme: readme?.map(|text| String::from_utf8_lossy(&text).into_owned()),
        })
    }

    /// Carrega o WASM e o chama uma vez, com todos os pedidos negados.
    pub fn try_out(&self) -> Result<(), PackageError> {
        let start = Call::new(Message::Start, Context::default());
        Engine::new(
            &self.wasm,
            Box::new(Nobody),
            Limits::default(),
            Stop::default(),
        )
        .and_then(|mut engine| engine.call(&start))
        .map(|_| ())
        .map_err(PackageError::Unfit)
    }
}

/// Lê o manifesto. A API vem antes do resto: o que uma versão mais nova traz de
/// diferente não pode virar um erro que não se entende.
pub(crate) fn parse(json: &[u8], around: Surroundings) -> Result<Manifest, PackageError> {
    #[derive(Deserialize)]
    struct Head {
        api: String,
    }
    let unread = |error: serde_json::Error| PackageError::Manifest(error.to_string());
    let Head { api } = serde_json::from_slice(json).map_err(unread)?;
    if !runs_here(&api) {
        return Err(PackageError::Api(api));
    }
    let manifest: Manifest = serde_json::from_slice(json).map_err(unread)?;
    let problems = manifest.problems(around);
    if problems.is_empty() {
        Ok(manifest)
    } else {
        Err(PackageError::Problems(problems))
    }
}

/// O tamanho que um `.zip` anuncia pode mentir: vale o que se lê.
fn take(file: impl Read, name: &'static str, limit: u64) -> Result<Vec<u8>, PackageError> {
    let mut content = Vec::new();
    file.take(limit + 1).read_to_end(&mut content)?;
    if content.len() as u64 > limit {
        return Err(PackageError::TooLarge(name));
    }
    Ok(content)
}

/// Nega tudo.
struct Nobody;

impl Host for Nobody {
    fn answer(&mut self, _: Request, _: Instant) -> Answer {
        Answer::Error(Error::new(ErrorKind::Denied, ""))
    }
}
