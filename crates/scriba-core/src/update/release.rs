//! Os releases do GitHub e o nome dos arquivos de cada plataforma.

use semver::Version;
use serde::Deserialize;

use super::Error;

pub const REPOSITORY: &str = "LuizFer1/scriba";

/// A lista de releases, do mais recente para o mais antigo.
pub const API_URL: &str = "https://api.github.com/repos/LuizFer1/scriba/releases?per_page=30";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    WindowsX64,
    LinuxX64,
}

impl Platform {
    /// A plataforma em que este programa foi compilado, se há pacote para ela.
    pub fn current() -> Option<Self> {
        match (std::env::consts::OS, std::env::consts::ARCH) {
            ("windows", "x86_64") => Some(Self::WindowsX64),
            ("linux", "x86_64") => Some(Self::LinuxX64),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::WindowsX64 => "windows-x64",
            Self::LinuxX64 => "linux-x64",
        }
    }

    /// A pasta de dentro do pacote: `scriba-<versão>-<plataforma>`.
    pub fn root(self, version: &Version) -> String {
        format!("scriba-{version}-{}", self.name())
    }

    /// O nome do pacote no release.
    pub fn asset(self, version: &Version) -> String {
        let extension = match self {
            Self::WindowsX64 => "zip",
            Self::LinuxX64 => "tar.gz",
        };
        format!("{}.{extension}", self.root(version))
    }

    /// Onde o executável fica dentro do pacote.
    pub fn binary(self, version: &Version) -> String {
        match self {
            Self::WindowsX64 => format!("{}/scriba.exe", self.root(version)),
            Self::LinuxX64 => format!("{}/bin/scriba", self.root(version)),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Asset {
    pub name: String,
    #[serde(rename = "browser_download_url")]
    pub url: String,
    pub size: u64,
}

/// Um release que serve para a plataforma.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    pub package: Asset,
    pub signature: Asset,
}

#[derive(Deserialize)]
struct ApiRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<Asset>,
}

/// A maior versão estável publicada que tem pacote e assinatura para
/// `platform`. Rascunhos, pré-lançamentos e releases sem os dois arquivos são
/// ignorados.
pub fn latest(json: &[u8], platform: Platform) -> Result<Option<Release>, Error> {
    let releases: Vec<ApiRelease> =
        serde_json::from_slice(json).map_err(|error| Error::Response(error.to_string()))?;
    Ok(releases
        .into_iter()
        .filter(|release| !release.draft && !release.prerelease)
        .filter_map(|release| {
            let tag = release.tag_name.strip_prefix('v')?;
            let version = Version::parse(tag).ok().filter(|v| v.pre.is_empty())?;
            let name = platform.asset(&version);
            let signature = format!("{name}.sig");
            let find = |wanted: &str| release.assets.iter().find(|a| a.name == wanted).cloned();
            Some(Release {
                package: find(&name)?,
                signature: find(&signature)?,
                version,
            })
        })
        .max_by(|a, b| a.version.cmp(&b.version)))
}
