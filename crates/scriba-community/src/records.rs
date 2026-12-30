//! O que a pessoa instalou e o que permitiu, em `community.json`. Fica fora do
//! pacote: um manifesto que muda não ganha permissão sozinho.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};

use scriba_core::atomic::write_atomic;
use semver::Version;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::manifest::{Manifest, Texts};
use crate::{Package, PackageError, Permission, Surroundings};

const FILE: &str = "community.json";
const PACKAGES: &str = "plugins";
const DATA: &str = "plugin-data";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Records {
    /// Se a pessoa liberou plugins da comunidade. Sem isso, nenhum carrega.
    pub allowed: bool,
    pub plugins: BTreeMap<String, Record>,
}

/// Um plugin instalado.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Record {
    /// O nome dele, para quando o pacote não carrega.
    #[serde(default)]
    pub name: Texts,
    pub version: Version,
    pub origin: Origin,
    /// O que a pessoa aceitou.
    pub permissions: BTreeSet<Permission>,
    /// As linguagens de bloco da versão que ela aceitou.
    #[serde(default)]
    pub blocks: BTreeSet<String>,
    /// O que ela mudou nas opções.
    #[serde(default)]
    pub options: BTreeMap<String, Value>,
}

/// O que uma versão alcança além do que a pessoa aceitou.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct More {
    pub permissions: BTreeSet<Permission>,
    /// Os blocos cujo texto passaria a poder sair pela internet.
    pub blocks: BTreeSet<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Origin {
    Catalog,
    /// De quem está escrevendo o plugin: lido de onde está, a cada carga.
    Folder(PathBuf),
}

/// Por que um plugin instalado não carrega.
#[derive(Debug)]
pub enum LoadError {
    Package(PackageError),
    /// A pasta agora tem outro plugin.
    OtherPlugin(String),
    /// O arquivo do catálogo não é o da versão instalada.
    OtherVersion(Version),
    /// Pede mais do que a pessoa aceitou.
    Asks(More),
    /// O catálogo bloqueou esta versão, por este motivo.
    Blocked(Texts),
}

impl Records {
    /// Sem arquivo, ou com um que não se lê, nada está instalado. O que não se
    /// lê fica ao lado, para não se perder.
    pub fn load(dir: &Path) -> Self {
        let path = dir.join(FILE);
        let Ok(bytes) = std::fs::read(&path) else {
            return Self::default();
        };
        serde_json::from_slice(&bytes).unwrap_or_else(|error| {
            eprintln!("scriba: {}: {error}", path.display());
            std::fs::rename(&path, path.with_extension("json.bak")).ok();
            Self::default()
        })
    }

    pub fn save(&self, dir: &Path) -> io::Result<()> {
        std::fs::create_dir_all(dir)?;
        write_atomic(&dir.join(FILE), &serde_json::to_vec_pretty(self)?)
    }
}

impl Record {
    /// O registro de quem acabou de aceitar tudo o que `manifest` pede.
    pub fn accepted(manifest: &Manifest, origin: Origin) -> Self {
        Self {
            name: manifest.name.clone(),
            version: manifest.version.clone(),
            origin,
            permissions: manifest.permissions.clone(),
            blocks: manifest.contributes.blocks.iter().cloned().collect(),
            options: BTreeMap::new(),
        }
    }

    /// Lê o plugin `id` e confere que ainda é o que a pessoa aceitou.
    pub fn open(&self, id: &str, dir: &Path, around: Surroundings) -> Result<Package, LoadError> {
        let package = match &self.origin {
            Origin::Catalog => File::open(package_file(dir, id, &self.version))
                .map_err(PackageError::Io)
                .and_then(|zip| Package::from_zip(zip, around)),
            Origin::Folder(folder) => Package::from_folder(folder, around),
        };
        let package = package.map_err(LoadError::Package)?;
        let manifest = &package.manifest;
        if manifest.id != id {
            return Err(LoadError::OtherPlugin(manifest.id.clone()));
        }
        if self.origin == Origin::Catalog && manifest.version != self.version {
            return Err(LoadError::OtherVersion(manifest.version.clone()));
        }
        let more = self.not_accepted(manifest);
        if more != More::default() {
            return Err(LoadError::Asks(more));
        }
        Ok(package)
    }

    /// Apaga os pacotes das outras versões de `id`.
    pub fn clean(&self, id: &str, dir: &Path) {
        let used = package_file(dir, id, &self.version);
        let files = std::fs::read_dir(package_dir(dir, id))
            .into_iter()
            .flatten();
        for file in files.flatten().map(|file| file.path()) {
            if file != used {
                std::fs::remove_file(file).ok();
            }
        }
    }

    /// O que `manifest` pede e a pessoa ainda não aceitou.
    pub fn not_accepted(&self, manifest: &Manifest) -> More {
        let writes = self.permissions.contains(&Permission::WriteNotes);
        let permissions = manifest.permissions.difference(&self.permissions);
        let permissions = permissions.filter(|asked| !(writes && **asked == Permission::ReadNotes));
        let blocks = manifest.sent_blocks().iter();
        let blocks = blocks.filter(|language| !self.blocks.contains(*language));
        More {
            permissions: permissions.cloned().collect(),
            blocks: blocks.cloned().collect(),
        }
    }

    /// As opções em uso: o que a pessoa escolheu, se ainda serve, ou o padrão.
    pub fn options(&self, manifest: &Manifest) -> BTreeMap<String, Value> {
        let specs = manifest.contributes.options.iter();
        specs
            .map(|spec| {
                let chosen = self.options.get(&spec.id);
                let value = chosen.filter(|value| spec.accepts(value));
                (spec.id.clone(), value.unwrap_or(&spec.default).clone())
            })
            .collect()
    }
}

/// Onde ficam os pacotes de um plugin do catálogo.
pub fn package_dir(dir: &Path, id: &str) -> PathBuf {
    dir.join(PACKAGES).join(id)
}

/// O pacote de uma versão. Cada uma tem o seu arquivo, para a nova só valer
/// quando o registro mudar.
pub fn package_file(dir: &Path, id: &str, version: &Version) -> PathBuf {
    package_dir(dir, id).join(format!("{version}.zip"))
}

/// Onde fica o que o plugin guarda.
pub fn data_file(dir: &Path, id: &str) -> PathBuf {
    dir.join(DATA).join(format!("{id}.json"))
}
