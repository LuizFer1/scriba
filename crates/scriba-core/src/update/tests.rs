//! Tudo sem rede: um servidor de mentira e um par de chaves descartável.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fs;
use std::io::{self, Cursor, Write};
use std::path::{Path, PathBuf};

use semver::Version;
use tempfile::TempDir;

use super::install::{self, Applied, Child, Disk, Files, Verdict};
use super::release::{self, API_URL};
use super::sign::SecretKey;
use super::stage::{Checked, Fetch, State, Updater};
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

/// Um servidor de releases de mentira.
#[derive(Default)]
struct Server {
    pages: RefCell<HashMap<String, Vec<u8>>>,
    /// Endereços que caem no meio, depois de entregar a metade.
    broken: RefCell<Vec<String>>,
    releases: RefCell<Vec<serde_json::Value>>,
    asked: RefCell<Vec<String>>,
}

impl Server {
    fn asset(&self, name: &str, content: Vec<u8>) -> serde_json::Value {
        let url = format!("https://example.invalid/{name}");
        let size = content.len();
        self.pages.borrow_mut().insert(url.clone(), content);
        serde_json::json!({"name": name, "browser_download_url": url, "size": size})
    }

    fn publish(&self, tag: &str, draft: bool, prerelease: bool, files: Vec<(String, Vec<u8>)>) {
        let assets: Vec<_> = files
            .into_iter()
            .map(|(name, content)| self.asset(&name, content))
            .collect();
        self.releases.borrow_mut().push(serde_json::json!({
            "tag_name": tag, "draft": draft, "prerelease": prerelease, "assets": assets,
        }));
        let list = serde_json::to_vec(&*self.releases.borrow()).unwrap();
        self.pages.borrow_mut().insert(API_URL.to_owned(), list);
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

    fn page(&self, name: &str) -> Vec<u8> {
        self.pages.borrow()[&format!("https://example.invalid/{name}")].clone()
    }

    fn set_page(&self, name: &str, content: Vec<u8>) {
        let url = format!("https://example.invalid/{name}");
        self.pages.borrow_mut().insert(url, content);
    }
}

impl Fetch for &Server {
    fn get(&self, url: &str, limit: u64, out: &mut dyn Write) -> io::Result<()> {
        self.asked.borrow_mut().push(url.to_owned());
        let pages = self.pages.borrow();
        let content = pages.get(url).ok_or(io::ErrorKind::NotFound)?;
        if content.len() as u64 > limit {
            return Err(io::Error::other("passou do limite"));
        }
        if self.broken.borrow().iter().any(|broken| broken == url) {
            out.write_all(&content[..content.len() / 2])?;
            return Err(io::ErrorKind::ConnectionReset.into());
        }
        out.write_all(content)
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
        Updater {
            dir: self.state(),
            current: version(current),
            platform: self.platform,
            key: secret().public(),
            api_url: API_URL.to_owned(),
            fetch: &self.server,
        }
        .check()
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
        install::apply(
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

#[test]
fn the_newest_stable_release_with_both_files_is_chosen() {
    let server = Server::default();
    let key = secret();
    for platform in PLATFORMS {
        assert_eq!(release::latest(b"[]", platform).unwrap(), None);
    }
    server.release("0.9.0", &key, b"x");
    server.release("0.10.0", &key, b"x");
    let name = |v: &str| Platform::WindowsX64.asset(&version(v));
    let files = |v: &str| vec![(name(v), vec![1]), (format!("{}.sig", name(v)), vec![2])];
    server.publish("v2.0.0", true, false, files("2.0.0"));
    server.publish("v3.0.0", false, true, files("3.0.0"));
    server.publish("v4.0.0-rc.1", false, false, files("4.0.0-rc.1"));
    // Sem assinatura publicada, o release não serve.
    server.publish("v5.0.0", false, false, vec![(name("5.0.0"), vec![1])]);
    server.publish("sem-versao", false, false, Vec::new());
    let list = server.pages.borrow()[API_URL].clone();
    for platform in PLATFORMS {
        let found = release::latest(&list, platform).unwrap().unwrap();
        assert_eq!(found.version, version("0.10.0"));
        assert_eq!(found.package.name, platform.asset(&found.version));
        assert_eq!(found.signature.name, format!("{}.sig", found.package.name));
    }
    assert_eq!(
        Platform::WindowsX64.asset(&version("1.2.3")),
        "scriba-1.2.3-windows-x64.zip"
    );
    assert_eq!(
        Platform::LinuxX64.asset(&version("1.2.3")),
        "scriba-1.2.3-linux-x64.tar.gz"
    );
    assert!(matches!(
        release::latest(b"{\"message\":\"rate limit\"}", Platform::LinuxX64),
        Err(Error::Response(_))
    ));
}

#[test]
fn the_placeholder_is_no_key_and_garbage_is_an_error() {
    let config = "# comentário\n\nPLACEHOLDER\n";
    assert_eq!(PublicKey::from_config(config).unwrap(), None);
    let hex = secret().public().to_hex();
    let key = PublicKey::from_config(&format!("# chave\n{hex}\n")).unwrap();
    assert_eq!(key, Some(secret().public()));
    for bad in ["", "# só comentário", "abc", "ç", &"0".repeat(64)] {
        assert!(PublicKey::from_config(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn only_https_or_this_machine_is_asked() {
    for url in [
        "https://api.github.com/x",
        "http://127.0.0.1:8080/x",
        "http://localhost/x",
    ] {
        assert!(allowed_url(url), "{url}");
    }
    for url in [
        "http://example.com/x",
        "http://127.0.0.1.example.com/x",
        "http://127.0.0.1:80@example.com/x",
        "http://localhost@example.com",
        "file:///etc/passwd",
        "ftp://127.0.0.1/x",
    ] {
        assert!(!allowed_url(url), "{url}");
    }
}

#[test]
fn a_newer_signed_release_is_staged_and_applied_on_each_platform() {
    for platform in PLATFORMS {
        let setup = Setup::new(platform);
        setup.server.release("0.2.0", &secret(), b"new");
        assert_eq!(
            setup.check("0.1.0").unwrap(),
            Checked::Ready(version("0.2.0"))
        );
        // Verificar de novo não baixa outra vez.
        let asked = setup.server.asked.borrow().len();
        assert_eq!(
            setup.check("0.1.0").unwrap(),
            Checked::Ready(version("0.2.0"))
        );
        assert_eq!(setup.server.asked.borrow().len(), asked + 1);

        let exe = setup.installed();
        let applied = setup.apply("0.1.0", &exe, &Disk).unwrap().unwrap();
        assert_eq!(applied.version, version("0.2.0"));
        assert_eq!(read(&exe), "new");
        assert_eq!(read(&applied.previous), "old");
    }
}

#[test]
fn equal_and_older_versions_are_not_downloaded() {
    let setup = Setup::new(Platform::WindowsX64);
    setup.server.release("0.2.0", &secret(), b"new");
    for current in ["0.2.0", "0.3.0", "1.0.0"] {
        assert_eq!(setup.check(current).unwrap(), Checked::UpToDate);
    }
    assert!(setup.nothing_staged());
    assert!(setup.server.asked.borrow().iter().all(|url| url == API_URL));
}

#[test]
fn a_tampered_package_a_wrong_key_and_a_missing_signature_are_refused() {
    for platform in PLATFORMS {
        let name = platform.asset(&version("0.2.0"));

        let setup = Setup::new(platform);
        setup.server.release("0.2.0", &secret(), b"new");
        let mut tampered = setup.server.page(&name);
        let middle = tampered.len() / 2;
        tampered[middle] ^= 1;
        setup.server.set_page(&name, tampered);
        assert!(matches!(setup.check("0.1.0"), Err(Error::Signature)));
        assert!(setup.nothing_staged());

        let setup = Setup::new(platform);
        let other = SecretKey::from_seed([8; 32]);
        setup.server.release("0.2.0", &other, b"new");
        assert!(matches!(setup.check("0.1.0"), Err(Error::Signature)));
        assert!(setup.nothing_staged());

        for garbage in [&b""[..], b"zz", &[0xff; 128]] {
            let setup = Setup::new(platform);
            setup.server.release("0.2.0", &secret(), b"new");
            setup
                .server
                .set_page(&format!("{name}.sig"), garbage.to_vec());
            assert!(matches!(setup.check("0.1.0"), Err(Error::Signature)));
            assert!(setup.nothing_staged());
        }
    }
}

#[test]
fn an_old_signed_package_cannot_pose_as_a_newer_version() {
    let setup = Setup::new(Platform::WindowsX64);
    let key = secret();
    // A assinatura verdadeira da 0.1.0, republicada como 0.2.0.
    let old_name = setup.platform.asset(&version("0.1.0"));
    let old = package(setup.platform, "0.1.0", "0.1.0", b"old");
    let old_signature = key.sign(&old_name, old.as_slice()).unwrap();
    let name = setup.platform.asset(&version("0.2.0"));
    setup.server.publish(
        "v0.2.0",
        false,
        false,
        vec![
            (name.clone(), old),
            (format!("{name}.sig"), old_signature.into_bytes()),
        ],
    );
    assert!(matches!(setup.check("0.1.5"), Err(Error::Signature)));
    assert!(setup.nothing_staged());
}

#[test]
fn a_package_whose_contents_are_another_version_is_refused() {
    for platform in PLATFORMS {
        let setup = Setup::new(platform);
        let name = platform.asset(&version("0.2.0"));
        let content = package(platform, "0.2.0", "0.1.0", b"old");
        let signature = secret().sign(&name, content.as_slice()).unwrap();
        setup.server.publish(
            "v0.2.0",
            false,
            false,
            vec![
                (name.clone(), content),
                (format!("{name}.sig"), signature.into_bytes()),
            ],
        );
        assert!(matches!(setup.check("0.1.0"), Err(Error::Package(_))));
        assert!(setup.nothing_staged());
    }
}

#[test]
fn an_interrupted_download_leaves_nothing_and_the_next_check_retries() {
    let setup = Setup::new(Platform::LinuxX64);
    setup.server.release("0.2.0", &secret(), &[5; 4096]);
    let name = setup.platform.asset(&version("0.2.0"));
    let url = format!("https://example.invalid/{name}");
    setup.server.broken.borrow_mut().push(url);
    assert!(matches!(setup.check("0.1.0"), Err(Error::Network(_))));
    assert!(setup.nothing_staged());
    assert!(!setup.state().join("download").exists());

    setup.server.broken.borrow_mut().clear();
    assert_eq!(
        setup.check("0.1.0").unwrap(),
        Checked::Ready(version("0.2.0"))
    );
}

#[test]
fn a_shorter_file_than_announced_is_incomplete() {
    let setup = Setup::new(Platform::WindowsX64);
    setup.server.release("0.2.0", &secret(), b"new");
    let name = setup.platform.asset(&version("0.2.0"));
    let mut short = setup.server.page(&name);
    short.truncate(short.len() - 3);
    setup.server.set_page(&name, short);
    assert!(matches!(setup.check("0.1.0"), Err(Error::Incomplete)));
    assert!(setup.nothing_staged());
}

#[test]
fn what_was_staged_is_checked_again_before_replacing_anything() {
    let setup = Setup::new(Platform::WindowsX64);
    setup.server.release("0.2.0", &secret(), b"new");
    setup.check("0.1.0").unwrap();
    let staged = setup
        .state()
        .join("staged")
        .join(setup.platform.asset(&version("0.2.0")));
    let mut bytes = fs::read(&staged).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    fs::write(&staged, bytes).unwrap();

    let exe = setup.installed();
    assert!(matches!(
        setup.apply("0.1.0", &exe, &Disk),
        Err(Error::Signature)
    ));
    assert_eq!(read(&exe), "old");
    assert!(setup.nothing_staged());
}

#[test]
fn an_already_installed_staged_version_is_dropped() {
    let setup = Setup::new(Platform::WindowsX64);
    setup.server.release("0.2.0", &secret(), b"new");
    setup.check("0.1.0").unwrap();
    let exe = setup.installed();
    // Instalada por fora, pelo instalador, por exemplo.
    assert_eq!(setup.apply("0.2.0", &exe, &Disk).unwrap(), None);
    assert_eq!(read(&exe), "old");
    assert!(setup.nothing_staged());
}

/// Falha o enésimo `rename`.
struct Faulty {
    calls: Cell<usize>,
    fail_at: usize,
}

impl Files for Faulty {
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.calls.set(self.calls.get() + 1);
        if self.calls.get() == self.fail_at {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        fs::rename(from, to)
    }
}

#[test]
fn a_swap_that_fails_halfway_leaves_the_old_executable_in_place() {
    for fail_at in [1, 2] {
        let setup = Setup::new(Platform::WindowsX64);
        setup.server.release("0.2.0", &secret(), b"new");
        setup.check("0.1.0").unwrap();
        let exe = setup.installed();
        let files = Faulty {
            calls: Cell::new(0),
            fail_at,
        };
        assert!(matches!(
            setup.apply("0.1.0", &exe, &files),
            Err(Error::Io(_))
        ));
        assert_eq!(read(&exe), "old", "falha no rename {fail_at}");
        assert!(!setup.dir.path().join("scriba.exe.new").exists());
        // Falha de disco não descarta o download: tenta na próxima abertura.
        assert!(!setup.nothing_staged());
    }
}

/// Um processo que roda `polls` olhadas e termina com `ok`, avisando (ou não)
/// que subiu.
struct Fake {
    polls: usize,
    ok: Option<bool>,
    report: Option<(PathBuf, Version)>,
    killed: std::rc::Rc<Cell<bool>>,
}

impl Child for Fake {
    fn exit(&mut self) -> io::Result<Option<bool>> {
        if self.polls > 0 {
            self.polls -= 1;
            return Ok(None);
        }
        if let Some((dir, version)) = self.report.take() {
            install::report_started(&dir, &version)?;
            return Ok(None);
        }
        Ok(self.ok)
    }

    fn kill(&mut self) {
        self.killed.set(true);
    }
}

fn swapped() -> (Setup, Applied) {
    let setup = Setup::new(Platform::WindowsX64);
    setup.server.release("0.2.0", &secret(), b"new");
    setup.check("0.1.0").unwrap();
    let exe = setup.installed();
    let applied = setup.apply("0.1.0", &exe, &Disk).unwrap().unwrap();
    (setup, applied)
}

fn watch(setup: &Setup, applied: &Applied, child: io::Result<Fake>) -> Verdict {
    install::finish(
        &setup.state(),
        applied,
        |_| child.map(|child| Box::new(child) as Box<dyn Child>),
        &Disk,
        |_| {},
    )
    .unwrap()
}

#[test]
fn the_new_version_stays_once_it_reports_that_it_started() {
    let (setup, applied) = swapped();
    let child = Fake {
        polls: 3,
        ok: None,
        report: Some((setup.state(), applied.version.clone())),
        killed: Default::default(),
    };
    assert_eq!(watch(&setup, &applied, Ok(child)), Verdict::Started);
    assert_eq!(read(&applied.exe), "new");
    assert!(setup.nothing_staged());
    install::clean_leftovers(&applied.exe);
    assert!(!applied.previous.exists());
}

#[test]
fn a_new_version_that_does_not_start_is_rolled_back_and_not_taken_again() {
    let crashed = |ok| Fake {
        polls: 2,
        ok: Some(ok),
        report: None,
        killed: Default::default(),
    };
    let killed: std::rc::Rc<Cell<bool>> = Default::default();
    let hung = Fake {
        polls: 0,
        ok: None,
        report: None,
        killed: killed.clone(),
    };
    let cases = [
        Ok(crashed(false)),
        // Sair "bem" sem avisar também não conta.
        Ok(crashed(true)),
        Ok(hung),
        Err(io::ErrorKind::NotFound.into()),
    ];
    for child in cases {
        let (setup, applied) = swapped();
        assert_eq!(watch(&setup, &applied, child), Verdict::RolledBack);
        assert_eq!(read(&applied.exe), "old");
        assert!(!applied.previous.exists());
        assert!(setup.nothing_staged());
        assert_eq!(
            setup.check("0.1.0").unwrap(),
            Checked::Skipped(version("0.2.0"))
        );
        // Uma versão ainda mais nova volta a valer.
        setup.server.release("0.2.1", &secret(), b"fixed");
        assert_eq!(
            setup.check("0.1.0").unwrap(),
            Checked::Ready(version("0.2.1"))
        );
    }
    assert!(killed.get());
}
