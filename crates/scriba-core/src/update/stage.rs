//! Verificar se há versão nova, baixar e deixar pronta para a próxima abertura.

use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use semver::Version;
use serde::{Deserialize, Serialize};

use super::net::{self, Fetch, MAX_WAIT, MIN_WAIT, Response};
use super::{Error, Platform, PublicKey, allowed_url, package, release};

/// Teto do pacote.
const MAX_PACKAGE: u64 = 500 * 1024 * 1024;
/// Teto do arquivo de assinatura.
const MAX_SIGNATURE: u64 = 1024;

/// O que se guarda entre uma execução e outra, em `<estado>/state.json`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    /// Versão baixada e conferida, à espera da próxima abertura.
    pub staged: Option<Version>,
    /// Versões que não abriram: não são baixadas outra vez.
    pub failed: Vec<Version>,
    /// O servidor mandou esperar. Vale também depois de fechar e abrir.
    pub retry: Option<Retry>,
}

/// Até quando não perguntar de novo.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Retry {
    /// Em segundos desde 1970.
    pub until: u64,
    /// Recusas seguidas.
    pub attempts: u32,
    /// Limite de consultas (403, 429); senão, falha do servidor.
    pub limited: bool,
}

impl Retry {
    /// Quando acaba a espera, se ainda não acabou. Uma espera maior que
    /// [`MAX_WAIT`] (o relógio andou para trás) não vale.
    fn pending(&self, now: SystemTime) -> Option<SystemTime> {
        let until = UNIX_EPOCH.checked_add(Duration::from_secs(self.until))?;
        let left = until.duration_since(now).ok()?;
        (!left.is_zero() && left <= MAX_WAIT).then_some(until)
    }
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
    /// A página de releases; ver [`release::RELEASES_URL`].
    pub releases_url: String,
    pub fetch: F,
    /// A hora da verificação.
    pub now: SystemTime,
}

impl<F: Fetch> Updater<F> {
    /// Procura uma versão mais nova que a atual e a deixa pronta. Nada sem
    /// assinatura válida chega a `staged/`. Enquanto durar uma espera pedida
    /// pelo servidor, nada é consultado.
    pub fn check(&self) -> Result<Checked, Error> {
        if let Some(retry) = State::load(&self.dir).retry
            && let Some(until) = retry.pending(self.now)
        {
            return Err(Error::Busy {
                until,
                limited: retry.limited,
            });
        }
        let result = match self.look() {
            // Um release sem os dois arquivos desta plataforma não serve.
            Err(Error::NotFound) => Ok(Checked::UpToDate),
            other => other,
        };
        if result.is_ok() {
            let mut state = State::load(&self.dir);
            if state.retry.take().is_some() {
                state.save(&self.dir)?;
            }
        }
        result
    }

    fn look(&self) -> Result<Checked, Error> {
        let Some(version) = self.latest()? else {
            return Ok(Checked::UpToDate);
        };
        if version <= self.current {
            return Ok(Checked::UpToDate);
        }
        let state = State::load(&self.dir);
        if state.failed.contains(&version) {
            return Ok(Checked::Skipped(version));
        }
        if state.staged.as_ref() == Some(&version)
            && verify_staged(&self.dir, self.platform, &version, &self.key).is_ok()
        {
            return Ok(Checked::Ready(version));
        }
        self.stage(&version)?;
        Ok(Checked::Ready(version))
    }

    fn releases_url(&self) -> &str {
        self.releases_url.trim_end_matches('/')
    }

    /// A versão estável mais nova, pelo redirecionamento de `latest`.
    fn latest(&self) -> Result<Option<Version>, Error> {
        let url = format!("{}/latest", self.releases_url());
        allow(&url)?;
        let response = self.fetch.ask(&url).map_err(Error::Network)?;
        if !matches!(response.status, 301 | 302 | 303 | 307 | 308) {
            return Err(match self.refused(&response) {
                Error::NotFound => Error::Response("status 404".into()),
                other => other,
            });
        }
        let location = response
            .location
            .ok_or_else(|| Error::Response("redirecionamento sem destino".into()))?;
        release::tagged_version(&location, self.releases_url())
    }

    /// O erro de uma resposta que não serve. Um limite ou uma falha do servidor
    /// fica anotado para ninguém perguntar de novo antes da hora.
    fn refused(&self, response: &Response) -> Error {
        let limited = matches!(response.status, 403 | 429);
        match response.status {
            404 => return Error::NotFound,
            403 | 429 | 500..=599 => {}
            status => return Error::Response(format!("status {status}")),
        }
        let mut state = State::load(&self.dir);
        let attempts = state.retry.as_ref().map_or(0, |retry| retry.attempts);
        let attempts = attempts.saturating_add(1);
        let wait = net::asked_wait(response, self.now)
            .unwrap_or_else(|| net::backoff(attempts))
            .clamp(MIN_WAIT, MAX_WAIT);
        let until = net::unix_seconds(self.now) + wait.as_secs();
        state.retry = Some(Retry {
            until,
            attempts,
            limited,
        });
        if let Err(error) = state.save(&self.dir) {
            return Error::Io(error);
        }
        Error::Busy {
            until: UNIX_EPOCH + Duration::from_secs(until),
            limited,
        }
    }

    fn get(&self, url: &str, limit: u64, out: &mut dyn Write) -> Result<(), Error> {
        allow(url)?;
        let response = self.fetch.get(url, limit, out).map_err(Error::Network)?;
        match response.status {
            200 => Ok(()),
            _ => Err(self.refused(&response)),
        }
    }

    fn stage(&self, version: &Version) -> Result<(), Error> {
        let downloads = self.dir.join("download");
        // Sobras de um download interrompido.
        let _ = fs::remove_dir_all(&downloads);
        fs::create_dir_all(&downloads)?;
        let result = self.stage_in(version, &downloads);
        let _ = fs::remove_dir_all(&downloads);
        result
    }

    fn stage_in(&self, version: &Version, downloads: &Path) -> Result<(), Error> {
        let name = self.platform.asset(version);
        let url = release::asset_url(self.releases_url(), version, &name);
        let package = downloads.join(&name);
        let mut signature = Vec::new();
        self.get(&format!("{url}.sig"), MAX_SIGNATURE, &mut signature)?;
        let signature = String::from_utf8(signature).map_err(|_| Error::Signature)?;
        let mut file = BufWriter::new(File::create(&package)?);
        self.get(&url, MAX_PACKAGE, &mut file)?;
        file.flush()?;
        drop(file);
        // Antes de abrir o pacote: a assinatura. Ela também pega um arquivo
        // cortado.
        self.key.verify(&name, File::open(&package)?, &signature)?;
        let binary = downloads.join("binary");
        package::extract_binary(&package, self.platform, version, &binary)?;

        discard_staged(&self.dir)?;
        let staged = staged_package(&self.dir, self.platform, version);
        fs::create_dir_all(self.dir.join("staged"))?;
        fs::write(signature_path(&staged), signature)?;
        fs::rename(&package, &staged)?;
        let mut state = State::load(&self.dir);
        state.staged = Some(version.clone());
        state.save(&self.dir)?;
        Ok(())
    }
}

fn allow(url: &str) -> Result<(), Error> {
    if allowed_url(url) {
        Ok(())
    } else {
        Err(Error::Response(format!("endereço recusado: {url}")))
    }
}
