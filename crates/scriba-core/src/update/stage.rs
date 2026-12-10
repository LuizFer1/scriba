//! Verificar se há versão nova, baixar e deixar pronta para a próxima abertura.

use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};

use semver::Version;
use serde::{Deserialize, Serialize};

use super::release::{self, Asset};
use super::{Error, Platform, PublicKey, Release, allowed_url, package};

/// Teto do pacote.
const MAX_PACKAGE: u64 = 500 * 1024 * 1024;
/// Teto da lista de releases.
const MAX_LIST: u64 = 8 * 1024 * 1024;
/// Teto do arquivo de assinatura.
const MAX_SIGNATURE: u64 = 1024;

/// A rede, trocada por um servidor de mentira nos testes.
pub trait Fetch {
    /// Copia o conteúdo de `url` para `out`, sem passar de `limit` bytes.
    fn get(&self, url: &str, limit: u64, out: &mut dyn Write) -> io::Result<()>;
}

/// O que se guarda entre uma execução e outra, em `<estado>/state.json`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    /// Versão baixada e conferida, à espera da próxima abertura.
    pub staged: Option<Version>,
    /// Versões que não abriram: não são baixadas outra vez.
    pub failed: Vec<Version>,
}

impl State {
    pub fn load(dir: &Path) -> Self {
        fs::read(dir.join("state.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, dir: &Path) -> io::Result<()> {
        fs::create_dir_all(dir)?;
        let temp = dir.join("state.json.new");
        fs::write(&temp, serde_json::to_vec_pretty(self)?)?;
        fs::rename(temp, dir.join("state.json"))
    }
}

/// Onde o pacote pronto de `version` fica.
pub(super) fn staged_package(dir: &Path, platform: Platform, version: &Version) -> PathBuf {
    dir.join("staged").join(platform.asset(version))
}

pub(super) fn signature_path(package: &Path) -> PathBuf {
    let mut name = package.as_os_str().to_owned();
    name.push(".sig");
    PathBuf::from(name)
}

/// Confere o pacote pronto contra a assinatura guardada com ele.
pub(super) fn verify_staged(
    dir: &Path,
    platform: Platform,
    version: &Version,
    key: &PublicKey,
) -> Result<PathBuf, Error> {
    let path = staged_package(dir, platform, version);
    let signature = fs::read_to_string(signature_path(&path))?;
    key.verify(&platform.asset(version), File::open(&path)?, &signature)?;
    Ok(path)
}

/// Esquece o que estava baixado.
pub fn discard_staged(dir: &Path) -> io::Result<()> {
    let _ = fs::remove_dir_all(dir.join("staged"));
    let mut state = State::load(dir);
    if state.staged.take().is_some() {
        state.save(dir)?;
    }
    Ok(())
}

/// O resultado de uma verificação.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Checked {
    UpToDate,
    /// Baixada e conferida: vale na próxima abertura.
    Ready(Version),
    /// Há uma versão nova que já falhou ao abrir nesta máquina.
    Skipped(Version),
}

pub struct Updater<F> {
    /// Pasta do estado e dos downloads, fora da pasta de instalação.
    pub dir: PathBuf,
    /// A versão em execução.
    pub current: Version,
    pub platform: Platform,
    pub key: PublicKey,
    pub api_url: String,
    pub fetch: F,
}

impl<F: Fetch> Updater<F> {
    /// Procura uma versão mais nova que a atual e a deixa pronta. Nada sem
    /// assinatura válida chega a `staged/`.
    pub fn check(&self) -> Result<Checked, Error> {
        let mut list = Vec::new();
        self.get(&self.api_url, MAX_LIST, &mut list)?;
        let Some(release) = release::latest(&list, self.platform)? else {
            return Ok(Checked::UpToDate);
        };
        if release.version <= self.current {
            return Ok(Checked::UpToDate);
        }
        let state = State::load(&self.dir);
        if state.failed.contains(&release.version) {
            return Ok(Checked::Skipped(release.version));
        }
        if state.staged.as_ref() == Some(&release.version)
            && verify_staged(&self.dir, self.platform, &release.version, &self.key).is_ok()
        {
            return Ok(Checked::Ready(release.version));
        }
        self.stage(&release)?;
        Ok(Checked::Ready(release.version))
    }

    fn get(&self, url: &str, limit: u64, out: &mut dyn Write) -> Result<(), Error> {
        if !allowed_url(url) {
            return Err(Error::Response(format!("endereço recusado: {url}")));
        }
        self.fetch.get(url, limit, out).map_err(Error::Network)
    }

    fn download(&self, asset: &Asset, dest: &Path) -> Result<(), Error> {
        if asset.size > MAX_PACKAGE {
            return Err(Error::Response("pacote grande demais".into()));
        }
        let mut file = BufWriter::new(File::create(dest)?);
        self.get(&asset.url, asset.size, &mut file)?;
        file.flush()?;
        if fs::metadata(dest)?.len() != asset.size {
            return Err(Error::Incomplete);
        }
        Ok(())
    }

    fn stage(&self, release: &Release) -> Result<(), Error> {
        let downloads = self.dir.join("download");
        // Sobras de um download interrompido.
        let _ = fs::remove_dir_all(&downloads);
        fs::create_dir_all(&downloads)?;
        let result = self.stage_in(release, &downloads);
        let _ = fs::remove_dir_all(&downloads);
        result
    }

    fn stage_in(&self, release: &Release, downloads: &Path) -> Result<(), Error> {
        let name = self.platform.asset(&release.version);
        let package = downloads.join(&name);
        let mut signature = Vec::new();
        self.get(&release.signature.url, MAX_SIGNATURE, &mut signature)?;
        let signature = String::from_utf8(signature).map_err(|_| Error::Signature)?;
        self.download(&release.package, &package)?;
        // Antes de abrir o pacote: a assinatura.
        self.key.verify(&name, File::open(&package)?, &signature)?;
        let binary = downloads.join("binary");
        package::extract_binary(&package, self.platform, &release.version, &binary)?;

        discard_staged(&self.dir)?;
        let staged = staged_package(&self.dir, self.platform, &release.version);
        fs::create_dir_all(self.dir.join("staged"))?;
        fs::write(signature_path(&staged), signature)?;
        fs::rename(&package, &staged)?;
        let mut state = State::load(&self.dir);
        state.staged = Some(release.version.clone());
        state.save(&self.dir)?;
        Ok(())
    }
}
