//! Tudo sem rede: um servidor de mentira e um par de chaves descartável.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fs;
use std::io::{self, Cursor, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use semver::Version;
use tempfile::TempDir;

use super::install::{Applied, Child, Disk, Files, Verdict};
use super::net::{Fetch, Response};
use super::release::{self, RELEASES_URL};
use super::sign::SecretKey;
use super::stage::{Checked, State, Updater};
use super::{Error, Platform, PublicKey, allowed_url};

const PLATFORMS: [Platform; 2] = [Platform::WindowsX64, Platform::LinuxX64];

fn version(text: &str) -> Version {
    Version::parse(text).unwrap()
}

fn secret() -> SecretKey {
    SecretKey::from_seed([7; 32])
}

/// Um pacote como o que `packaging/` produz.
fn package(platform: Platform, name_version: &str, inner_version: &str, binary: &[u8]) -> Vec<u8> {
    let version = version(name_version);
    let entries = [
        (
            format!("{}/VERSION", platform.root(&version)),
            inner_version.as_bytes(),
        ),
        (platform.binary(&version), binary),
    ];
    match platform {
        Platform::WindowsX64 => {
            let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
            for (name, content) in entries {
                zip.start_file(name, zip::write::SimpleFileOptions::default())
                    .unwrap();
                zip.write_all(content).unwrap();
            }
            zip.finish().unwrap().into_inner()
        }
        Platform::LinuxX64 => {
            let gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
            let mut tar = tar::Builder::new(gz);
            for (name, content) in entries {
                let mut header = tar::Header::new_gnu();
                header.set_size(content.len() as u64);
                header.set_mode(0o755);
                header.set_cksum();
                tar.append_data(&mut header, name, content).unwrap();
            }
            tar.into_inner().unwrap().finish().unwrap()
        }
    }
}

/// A hora dos testes.
fn noon() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_800_000_000)
}

fn latest_url() -> String {
    format!("{RELEASES_URL}/latest")
}

fn download_url(tag: &str, name: &str) -> String {
    format!("{RELEASES_URL}/download/{tag}/{name}")
}

/// Um servidor de releases de mentira, com os endereços do GitHub.
#[derive(Default)]
struct Server {
    pages: RefCell<HashMap<String, Vec<u8>>>,
    /// Endereços que caem no meio, depois de entregar a metade.
    broken: RefCell<Vec<String>>,
    /// Endereços que respondem outra coisa que não o conteúdo.
    answers: RefCell<HashMap<String, Response>>,
    /// Para onde `latest` redireciona.
    latest: RefCell<Option<String>>,
    asked: RefCell<Vec<String>>,
}

impl Server {
    fn point_latest(&self, location: &str) {
        *self.latest.borrow_mut() = Some(location.to_owned());
    }

    /// Publica `tag`. Como o GitHub, não dá o "latest" a rascunho nem a
    /// pré-lançamento.
    fn publish(&self, tag: &str, draft: bool, prerelease: bool, files: Vec<(String, Vec<u8>)>) {
        for (name, content) in files {
            self.pages
                .borrow_mut()
                .insert(download_url(tag, &name), content);
        }
        if !draft && !prerelease {
            self.point_latest(&format!("{RELEASES_URL}/tag/{tag}"));
        }
    }

    /// Publica `v<version>` com pacote assinado por `key`, para as duas
    /// plataformas.
    fn release(&self, text: &str, key: &SecretKey, binary: &[u8]) {
        let version = version(text);
        let mut files = Vec::new();
        for platform in PLATFORMS {
            let name = platform.asset(&version);
            let content = package(platform, text, text, binary);
            let signature = key.sign(&name, content.as_slice()).unwrap();
            files.push((format!("{name}.sig"), signature.into_bytes()));
            files.push((name, content));
        }
        self.publish(&format!("v{text}"), false, false, files);
    }

    fn answer(&self, url: &str, status: u16, headers: &[(&str, &str)]) {
        let header = |wanted: &str| {
            let found = headers.iter().find(|(name, _)| *name == wanted);
            found.map(|(_, value)| (*value).to_owned())
        };
        let response = Response {
            status,
            location: header("location"),
            retry_after: header("retry-after"),
            limit_remaining: header("x-ratelimit-remaining"),
            limit_reset: header("x-ratelimit-reset"),
        };
        self.answers.borrow_mut().insert(url.to_owned(), response);
    }

    fn page(&self, tag: &str, name: &str) -> Vec<u8> {
        self.pages.borrow()[&download_url(tag, name)].clone()
    }

    fn set_page(&self, tag: &str, name: &str, content: Vec<u8>) {
        let url = download_url(tag, name);
        self.pages.borrow_mut().insert(url, content);
    }

    fn asked(&self) -> usize {
        self.asked.borrow().len()
    }
}

impl Fetch for &Server {
    fn ask(&self, url: &str) -> io::Result<Response> {
        self.asked.borrow_mut().push(url.to_owned());
        if let Some(answer) = self.answers.borrow().get(url) {
            return Ok(answer.clone());
        }
        assert_eq!(url, latest_url(), "só `latest` é pedido sem seguir");
        // Sem release estável, o GitHub volta para a própria página.
        let location = self.latest.borrow().clone();
        Ok(Response {
            status: 302,
            location: Some(location.unwrap_or_else(|| RELEASES_URL.to_owned())),
            ..Response::default()
        })
    }

    fn get(&self, url: &str, limit: u64, out: &mut dyn Write) -> io::Result<Response> {
        self.asked.borrow_mut().push(url.to_owned());
        if let Some(answer) = self.answers.borrow().get(url) {
            return Ok(answer.clone());
        }
        let status = |status| Response {
            status,
            ..Response::default()
        };
        let pages = self.pages.borrow();
        let Some(content) = pages.get(url) else {
            return Ok(status(404));
        };
        if content.len() as u64 > limit {
            return Err(io::Error::other("passou do limite"));
        }
        if self.broken.borrow().iter().any(|broken| broken == url) {
            out.write_all(&content[..content.len() / 2])?;
            return Err(io::ErrorKind::ConnectionReset.into());
        }
        out.write_all(content)?;
        Ok(status(200))
    }
}

struct Setup {
    dir: TempDir,
    server: Server,
    platform: Platform,
}

impl Setup {
    fn new(platform: Platform) -> Self {
        Self {
            dir: tempfile::tempdir().unwrap(),
            server: Server::default(),
            platform,
        }
    }

    fn state(&self) -> PathBuf {
        self.dir.path().join("update")
    }

    fn check(&self, current: &str) -> Result<Checked, Error> {
        self.check_at(current, noon())
    }

    fn check_at(&self, current: &str, now: SystemTime) -> Result<Checked, Error> {
        Updater {
            dir: self.state(),
            current: version(current),
            platform: self.platform,
            key: secret().public(),
            releases_url: RELEASES_URL.to_owned(),
            fetch: &self.server,
            now,
        }
        .check()
    }

    /// Verifica em `now` e dá a espera pedida, em segundos a partir de `now`.
    fn wait_at(&self, now: SystemTime) -> (u64, bool) {
        match self.check_at("0.1.0", now) {
            Err(Error::Busy { until, limited }) => {
                (until.duration_since(now).unwrap().as_secs(), limited)
            }
            other => panic!("esperava uma espera, veio {other:?}"),
        }
    }

    /// O executável instalado, com o conteúdo `old`.
    fn installed(&self) -> PathBuf {
        let exe = self.dir.path().join("scriba.exe");
        fs::write(&exe, "old").unwrap();
        exe
    }

    fn apply(
        &self,
        current: &str,
        exe: &Path,
        files: &dyn Files,
    ) -> Result<Option<Applied>, Error> {
        let key = secret().public();
        super::install::apply(
            &self.state(),
            &version(current),
            self.platform,
            &key,
            exe,
            files,
        )
    }

    fn nothing_staged(&self) -> bool {
        State::load(&self.state()).staged.is_none()
            && fs::read_dir(self.state().join("staged"))
                .map_or(true, |mut entries| entries.next().is_none())
    }
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap()
}

mod check;
mod install;
mod stage;
