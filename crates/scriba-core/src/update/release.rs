//! Os releases do GitHub: os endereços e o nome dos arquivos de cada
//! plataforma.
//!
//! A API (`api.github.com`) não é usada: sem autenticação ela aceita 60 pedidos
//! por hora por IP, divididos com tudo na mesma rede. A versão mais nova sai do
//! redirecionamento de `<releases>/latest` para `<releases>/tag/v<versão>`.

use semver::Version;

use super::Error;

/// A página de releases do projeto.
pub const RELEASES_URL: &str = "https://github.com/LuizFer1/scriba/releases";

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

/// O endereço do arquivo `name` do release de `version`.
pub fn asset_url(releases_url: &str, version: &Version, name: &str) -> String {
    format!("{releases_url}/download/v{version}/{name}")
}

/// A versão para onde `<releases>/latest` redirecionou. `None`: o projeto não
/// tem release estável (o destino é a própria página de releases). Qualquer
/// destino que não seja exatamente uma tag `v<versão estável>` deste projeto é
/// recusado.
///
/// O GitHub não dá o rótulo "latest" a rascunhos nem a pré-lançamentos; a versão
/// com sufixo é recusada aqui de qualquer forma.
pub fn tagged_version(location: &str, releases_url: &str) -> Result<Option<Version>, Error> {
    if location == releases_url {
        return Ok(None);
    }
    location
        .strip_prefix(releases_url)
        .and_then(|rest| rest.strip_prefix("/tag/v"))
        .and_then(|tag| Version::parse(tag).ok())
        .filter(|version| version.pre.is_empty() && version.build.is_empty())
        .map(Some)
        .ok_or_else(|| Error::Response(format!("destino recusado: {location}")))
}
