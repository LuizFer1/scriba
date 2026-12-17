//! Leitura dos pacotes. Só os dois arquivos esperados são lidos, pelo nome
//! exato: nada é extraído para onde o pacote mandar.

use std::fs::File;
use std::io::{self, BufReader, Read, Write as _};
use std::path::Path;

use semver::Version;

use super::{Error, Platform};

/// Teto do executável, contra um pacote que se expande sem fim.
const MAX_BINARY: u64 = 600 * 1024 * 1024;

/// Confere que o pacote em `archive` é o da versão `version` e grava o
/// executável dele em `dest`.
///
/// Chame só depois de conferir a assinatura.
pub fn extract_binary(
    archive: &Path,
    platform: Platform,
    version: &Version,
    dest: &Path,
) -> Result<(), Error> {
    let version_entry = format!("{}/VERSION", platform.root(version));
    let binary_entry = platform.binary(version);
    let mut found_version = None;
    let mut found_binary = false;
    let mut take = |name: &str, content: &mut dyn Read| -> Result<(), Error> {
        if name == version_entry {
            let mut text = String::new();
            content.take(64).read_to_string(&mut text).map_err(broken)?;
            found_version = Some(text);
        } else if name == binary_entry {
            let mut file = File::create(dest)?;
            let copied = io::copy(&mut content.take(MAX_BINARY + 1), &mut file).map_err(broken)?;
            if copied > MAX_BINARY {
                return Err(Error::Package("executável grande demais".into()));
            }
            file.flush()?;
            file.sync_all()?;
            found_binary = true;
        }
        Ok(())
    };

    let reader = BufReader::new(File::open(archive)?);
    match platform {
        Platform::WindowsX64 => {
            let mut zip = zip::ZipArchive::new(reader).map_err(broken)?;
            for name in [&version_entry, &binary_entry] {
                match zip.by_name(name) {
                    Ok(mut entry) => take(name, &mut entry)?,
                    Err(zip::result::ZipError::FileNotFound) => {}
                    Err(error) => return Err(broken(error)),
                }
            }
        }
        Platform::LinuxX64 => {
            let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(reader));
            for entry in tar.entries().map_err(broken)? {
                let mut entry = entry.map_err(broken)?;
                if !entry.header().entry_type().is_file() {
                    continue;
                }
                let name = entry.path().map_err(broken)?.to_string_lossy().into_owned();
                take(name.trim_start_matches("./"), &mut entry)?;
            }
        }
    }

    let found = found_version.ok_or_else(|| Error::Package("falta o arquivo VERSION".into()))?;
    if found.trim() != version.to_string() {
        return Err(Error::Package(format!(
            "o pacote diz ser a versão {}, não a {version}",
            found.trim()
        )));
    }
    if !found_binary {
        return Err(Error::Package("falta o executável".into()));
    }
    Ok(())
}

fn broken(error: impl std::fmt::Display) -> Error {
    Error::Package(error.to_string())
}
