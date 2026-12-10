//! Trocar o executável na abertura, com volta atrás se o novo não subir.
//!
//! No Windows um executável em uso não pode ser apagado, mas pode ser
//! renomeado: o atual vira `<nome>.old` e o novo toma o nome dele. Quem fez a
//! troca (ainda rodando a partir do `.old`) abre o novo e espera o arquivo
//! `<estado>/started` aparecer com a versão. Se o processo novo terminar antes
//! disso, ou não aparecer a tempo, o `.old` volta ao lugar.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use semver::Version;

use super::stage::{self, State};
use super::{Error, Platform, PublicKey, package};

/// Quanto esperar o executável novo avisar que subiu.
pub const START_TIMEOUT: Duration = Duration::from_secs(90);
const POLL: Duration = Duration::from_millis(200);

/// As operações em disco da troca, trocadas nos testes para fazê-las falhar.
pub trait Files {
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        fs::rename(from, to)
    }

    fn remove(&self, path: &Path) -> io::Result<()> {
        fs::remove_file(path)
    }

    fn make_executable(&self, path: &Path) -> io::Result<()> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
        }
        #[cfg(not(unix))]
        let _ = path;
        Ok(())
    }
}

/// O disco de verdade.
pub struct Disk;

impl Files for Disk {}

/// Uma troca feita, que ainda pode ser desfeita.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Applied {
    pub version: Version,
    /// O caminho do executável, agora o novo.
    pub exe: PathBuf,
    /// Onde o anterior ficou.
    pub previous: PathBuf,
}

fn sibling(exe: &Path, suffix: &str) -> PathBuf {
    let mut name: OsString = exe.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

/// Troca `exe` pela versão pronta em `dir`, se houver uma mais nova que
/// `current`. A assinatura e o conteúdo são conferidos outra vez aqui. Se algo
/// falhar, `exe` fica como estava.
pub fn apply(
    dir: &Path,
    current: &Version,
    platform: Platform,
    key: &PublicKey,
    exe: &Path,
    files: &dyn Files,
) -> Result<Option<Applied>, Error> {
    let state = State::load(dir);
    let Some(version) = state.staged else {
        return Ok(None);
    };
    if version <= *current || state.failed.contains(&version) {
        stage::discard_staged(dir)?;
        return Ok(None);
    }
    let new = sibling(exe, ".new");
    let previous = sibling(exe, ".old");
    let prepared = stage::verify_staged(dir, platform, &version, key).and_then(|archive| {
        package::extract_binary(&archive, platform, &version, &new)?;
        files.make_executable(&new)?;
        Ok(())
    });
    if let Err(error) = prepared {
        let _ = files.remove(&new);
        // Um pacote que não confere não ganha outra chance; falta de permissão
        // na pasta, sim.
        if !matches!(error, Error::Io(_)) {
            stage::discard_staged(dir)?;
        }
        return Err(error);
    }
    let _ = files.remove(&previous);
    if let Err(error) = files.rename(exe, &previous) {
        let _ = files.remove(&new);
        return Err(error.into());
    }
    if let Err(error) = files.rename(&new, exe) {
        // Volta o nome: sem isso não haveria executável.
        files.rename(&previous, exe)?;
        let _ = files.remove(&new);
        return Err(error.into());
    }
    Ok(Some(Applied {
        version,
        exe: exe.to_owned(),
        previous,
    }))
}

/// Põe o executável anterior de volta.
pub fn rollback(applied: &Applied, files: &dyn Files) -> io::Result<()> {
    let failed = sibling(&applied.exe, ".failed");
    let _ = files.remove(&failed);
    // Renomear funciona mesmo que o novo ainda esteja terminando.
    match files.rename(&applied.exe, &failed) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    files.rename(&applied.previous, &applied.exe)?;
    let _ = files.remove(&failed);
    Ok(())
}

/// O executável novo em execução.
pub trait Child {
    /// `None` enquanto roda; depois, se terminou bem.
    fn exit(&mut self) -> io::Result<Option<bool>>;
    fn kill(&mut self);
}

impl Child for std::process::Child {
    fn exit(&mut self) -> io::Result<Option<bool>> {
        Ok(self.try_wait()?.map(|status| status.success()))
    }

    fn kill(&mut self) {
        let _ = std::process::Child::kill(self);
        let _ = self.wait();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// O executável novo avisou que subiu.
    Started,
    /// Não subiu; o anterior voltou.
    RolledBack,
}

fn marker(dir: &Path) -> PathBuf {
    dir.join("started")
}

/// Chamado pela versão nova quando já está de pé.
pub fn report_started(dir: &Path, version: &Version) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    fs::write(marker(dir), version.to_string())
}

fn has_started(dir: &Path, version: &Version) -> bool {
    fs::read_to_string(marker(dir)).is_ok_and(|text| text.trim() == version.to_string())
}

/// Abre o executável trocado com `launch` e decide se a troca fica. `sleep`
/// espera entre uma olhada e outra.
pub fn finish(
    dir: &Path,
    applied: &Applied,
    launch: impl FnOnce(&Path) -> io::Result<Box<dyn Child>>,
    files: &dyn Files,
    mut sleep: impl FnMut(Duration),
) -> Result<Verdict, Error> {
    let _ = fs::remove_file(marker(dir));
    let started = match launch(&applied.exe) {
        Err(_) => false,
        Ok(mut child) => {
            let mut waited = Duration::ZERO;
            loop {
                if has_started(dir, &applied.version) {
                    break true;
                }
                // Terminou sem avisar: vale o aviso gravado logo antes de sair.
                if child.exit()?.is_some() {
                    break has_started(dir, &applied.version);
                }
                if waited >= START_TIMEOUT {
                    child.kill();
                    break false;
                }
                sleep(POLL);
                waited += POLL;
            }
        }
    };
    let _ = fs::remove_file(marker(dir));
    if started {
        stage::discard_staged(dir)?;
        return Ok(Verdict::Started);
    }
    rollback(applied, files)?;
    let mut state = State::load(dir);
    state.failed.push(applied.version.clone());
    state.save(dir)?;
    stage::discard_staged(dir)?;
    Ok(Verdict::RolledBack)
}

/// Apaga o que sobrou de trocas anteriores ao lado de `exe`. Chame numa
/// abertura comum, nunca na que ainda está sendo observada.
pub fn clean_leftovers(exe: &Path) {
    for suffix in [".old", ".new", ".failed"] {
        let _ = fs::remove_file(sibling(exe, suffix));
    }
}
