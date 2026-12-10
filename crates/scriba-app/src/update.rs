//! A atualização no aplicativo (D26): quando verificar, o que mostrar e a troca
//! na abertura. A verificação, o download e a troca ficam em
//! `scriba_core::update`.
//!
//! Sem chave pública em `packaging/update-public-key.txt` nada é consultado nem
//! baixado: o estado é "não configurado".

use std::io::{self, Read as _, Write};
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use gpui_kit::*;
use scriba_core::update::install::{self, Applied, Disk, Verdict};
use scriba_core::update::release::API_URL;
use scriba_core::update::stage::{self, State};
use scriba_core::update::{Checked, Error, Fetch, Platform, PublicKey, Updater, Version};

use crate::app::{self, AppState};
use crate::i18n::{t, tf};
use crate::settings::{CONFIG_DIR_VAR, config_dir};

/// D26: ao abrir e a cada 6 horas.
pub const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
/// Quanto a versão recém-instalada precisa ficar de pé para valer.
const STARTED_AFTER: Duration = Duration::from_secs(3);
/// Marca, no processo aberto por uma troca, a versão que ele deve ser.
pub const TRIAL_VAR: &str = "SCRIBA_UPDATE_TRIAL";
/// Troca o endereço da lista de releases (testes com um servidor local). A
/// assinatura continua sendo exigida.
pub const URL_VAR: &str = "SCRIBA_UPDATE_URL";

/// A chave embutida. A variável de compilação existe para os testes.
const KEY_CONFIG: &str = match option_env!("SCRIBA_UPDATE_PUBLIC_KEY") {
    Some(key) => key,
    None => include_str!("../../../packaging/update-public-key.txt"),
};

/// A versão deste executável.
pub fn version() -> Version {
    // A variável de compilação serve para os testes gerarem uma versão "nova".
    let text = option_env!("SCRIBA_BUILD_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"));
    Version::parse(text).unwrap_or_else(|_| Version::new(0, 0, 0))
}

fn key() -> Option<PublicKey> {
    PublicKey::from_config(KEY_CONFIG).unwrap_or_else(|error| {
        eprintln!("scriba: atualizações desligadas: {error}");
        None
    })
}

/// Onde ficam os downloads e o estado da atualização: fora da instalação e, no
/// Windows, fora do perfil que é sincronizado.
fn state_dir() -> PathBuf {
    let var = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());
    if var(CONFIG_DIR_VAR).is_none() {
        let cache = if cfg!(windows) {
            var("LOCALAPPDATA").map(PathBuf::from)
        } else {
            var("XDG_CACHE_HOME")
                .map(PathBuf::from)
                .or_else(|| var("HOME").map(|home| PathBuf::from(home).join(".cache")))
        };
        if let Some(cache) = cache {
            let name = if cfg!(windows) { "Scriba" } else { "scriba" };
            return cache.join(name).join("update");
        }
    }
    config_dir().join("update")
}

/// A rede de verdade.
struct Http(ureq::Agent);

impl Http {
    fn new(api_url: &str, user_agent: &str) -> Self {
        let tls = ureq::tls::TlsConfig::builder()
            .root_certs(ureq::tls::RootCerts::PlatformVerifier)
            .build();
        let config = ureq::Agent::config_builder()
            // Um release não pode levar o download para fora do HTTPS.
            .https_only(api_url.starts_with("https://"))
            .timeout_connect(Some(Duration::from_secs(20)))
            .timeout_global(Some(Duration::from_secs(15 * 60)))
            .user_agent(user_agent)
            .tls_config(tls)
            .build();
        Self(config.into())
    }
}

impl Fetch for Http {
    fn get(&self, url: &str, limit: u64, out: &mut dyn Write) -> io::Result<()> {
        let mut response = self.0.get(url).call().map_err(io::Error::other)?;
        let mut reader = response
            .body_mut()
            .as_reader()
            .take(limit.saturating_add(1));
        if io::copy(&mut reader, out)? > limit {
            return Err(io::Error::other("a resposta passou do tamanho esperado"));
        }
        Ok(())
    }
}

/// O que a interface mostra.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// Sem chave pública, ou sem pacote para esta plataforma.
    NotConfigured,
    Idle,
    Checking,
    UpToDate,
    /// Baixada: reiniciar aplica.
    Ready(Version),
    /// A versão nova já falhou ao abrir nesta máquina.
    Skipped(Version),
    Failed(String),
}

/// O estado em uma frase.
pub fn describe(status: &Status) -> SharedString {
    match status {
        Status::NotConfigured => t("update.not_configured"),
        Status::Idle => t("update.idle"),
        Status::Checking => t("update.checking"),
        Status::UpToDate => t("update.up_to_date"),
        Status::Ready(version) => tf("update.ready", &[("version", &version.to_string())]),
        Status::Skipped(version) => tf("update.skipped", &[("version", &version.to_string())]),
        Status::Failed(why) => tf("update.failed", &[("error", why)]),
    }
}

/// Uma verificação completa, trocada nos testes.
pub type Check = Arc<dyn Fn() -> Result<Checked, Error> + Send + Sync>;

/// De onde vêm as versões novas e onde o que foi baixado fica.
pub struct Source {
    pub check: Check,
    pub state_dir: PathBuf,
}

pub struct Updates {
    status: Status,
    source: Option<Source>,
    /// Por que a troca não pôde ser feita nesta execução.
    blocked: Option<String>,
    automatic: bool,
    timer: Option<Task<()>>,
}

impl Global for Updates {}

pub fn status(cx: &App) -> Status {
    cx.try_global::<Updates>()
        .map_or(Status::NotConfigured, |updates| updates.status.clone())
}

/// Prepara o estado. Sem `source` (testes e builds sem chave) nada é consultado.
pub fn init(cx: &mut App, source: Option<Source>) {
    let status = if source.is_some() {
        Status::Idle
    } else {
        Status::NotConfigured
    };
    cx.set_global(Updates {
        status,
        source,
        blocked: BLOCKED.lock().ok().and_then(|mut slot| slot.take()),
        automatic: false,
        timer: None,
    });
    follow_setting(cx);
    cx.observe_global::<AppState>(follow_setting).detach();
}

/// A fonte de verdade, se há chave e pacote para esta plataforma.
pub fn real_source() -> Option<Source> {
    let key = key()?;
    let platform = Platform::current()?;
    let api_url = std::env::var(URL_VAR).unwrap_or_else(|_| API_URL.to_owned());
    let dir = state_dir();
    let check_dir = dir.clone();
    Some(Source {
        check: Arc::new(move || {
            Updater {
                dir: check_dir.clone(),
                current: version(),
                platform,
                key: key.clone(),
                fetch: Http::new(&api_url, &format!("scriba/{}", version())),
                api_url: api_url.clone(),
            }
            .check()
        }),
        state_dir: dir,
    })
}

/// Liga ou desliga as verificações automáticas conforme as configurações.
fn follow_setting(cx: &mut App) {
    let wanted = app::settings(cx).auto_update;
    let updates = cx.global::<Updates>();
    let Some(source) = &updates.source else {
        return;
    };
    if updates.automatic == wanted {
        return;
    }
    let dir = source.state_dir.clone();
    let timer = wanted.then(|| {
        cx.spawn(async move |cx| {
            loop {
                cx.update(|cx| check_now(cx).detach());
                cx.background_executor().timer(CHECK_EVERY).await;
            }
        })
    });
    if !wanted {
        // Desligado: o que estava baixado também não é aplicado.
        if let Err(error) = stage::discard_staged(&dir) {
            eprintln!("scriba: {error}");
        }
    }
    let updates = cx.global_mut::<Updates>();
    updates.automatic = wanted;
    updates.timer = timer;
    if !wanted && matches!(updates.status, Status::Ready(_)) {
        updates.status = Status::Idle;
        cx.refresh_windows();
    }
}

/// Verifica agora, em segundo plano. A tarefa dá o estado final.
pub fn check_now(cx: &mut App) -> Task<Status> {
    let current = status(cx);
    let check = cx
        .try_global::<Updates>()
        .and_then(|updates| updates.source.as_ref())
        .map(|source| source.check.clone());
    let (Some(check), false) = (check, current == Status::Checking) else {
        return Task::ready(current);
    };
    set_status(cx, Status::Checking);
    let work = cx.background_executor().spawn(async move { check() });
    cx.spawn(async move |cx| {
        let result = work.await;
        cx.update(|cx| {
            let blocked = cx.global::<Updates>().blocked.clone();
            let status = match (result, blocked) {
                (Ok(Checked::Ready(_)), Some(why)) => Status::Failed(why),
                (Ok(Checked::Ready(version)), None) => Status::Ready(version),
                (Ok(Checked::UpToDate), _) => Status::UpToDate,
                (Ok(Checked::Skipped(version)), _) => Status::Skipped(version),
                (Err(error), _) => {
                    eprintln!("scriba: atualização: {error}");
                    Status::Failed(error.to_string())
                }
            };
            set_status(cx, status.clone());
            status
        })
    })
}

fn set_status(cx: &mut App, status: Status) {
    cx.global_mut::<Updates>().status = status;
    cx.refresh_windows();
}

// ----- A abertura -----

static BLOCKED: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
static RELAUNCH: AtomicBool = AtomicBool::new(false);

/// A versão que este processo veio experimentar, se foi aberto por uma troca.
fn trial() -> Option<Version> {
    Version::parse(&std::env::var(TRIAL_VAR).ok()?).ok()
}

/// Na abertura da instância principal: troca o executável se há uma versão
/// baixada. `None` segue a abertura normal.
pub fn apply_staged(auto_update: bool) -> Option<Applied> {
    if trial().is_some() {
        return None;
    }
    let exe = std::env::current_exe().ok()?;
    install::clean_leftovers(&exe);
    let (key, platform) = (key()?, Platform::current()?);
    let dir = state_dir();
    // Desligada à mão no arquivo de configurações, com algo já baixado.
    if !auto_update {
        let _ = stage::discard_staged(&dir);
        return None;
    }
    install::apply(&dir, &version(), platform, &key, &exe, &Disk).unwrap_or_else(|error| {
        eprintln!("scriba: atualização não aplicada: {error}");
        if let Ok(mut blocked) = BLOCKED.lock() {
            *blocked = Some(error.to_string());
        }
        None
    })
}

/// Abre o executável trocado e espera ele subir. `true`: ele está rodando e este
/// processo deve sair. `false`: não subiu, o anterior voltou, siga com este.
///
/// Solte a trava de instância única antes de chamar.
pub fn hand_over(applied: &Applied) -> bool {
    let launch = |exe: &std::path::Path| {
        let child = Command::new(exe)
            .args(std::env::args_os().skip(1))
            .env(TRIAL_VAR, applied.version.to_string())
            .spawn()?;
        Ok(Box::new(child) as Box<dyn install::Child>)
    };
    match install::finish(&state_dir(), applied, launch, &Disk, std::thread::sleep) {
        Ok(Verdict::Started) => true,
        Ok(Verdict::RolledBack) => {
            eprintln!(
                "scriba: a versão {} não abriu; a anterior foi mantida",
                applied.version
            );
            false
        }
        Err(error) => {
            eprintln!("scriba: atualização: {error}");
            false
        }
    }
}

/// Avisa quem fez a troca de que esta versão subiu. Sem efeito numa abertura
/// comum.
pub fn report_started() {
    let Some(expected) = trial() else {
        return;
    };
    let dir = state_dir();
    // Um pacote com o executável errado não pode ser aplicado sem parar.
    if version() < expected {
        let mut state = State::load(&dir);
        if !state.failed.contains(&expected) {
            state.failed.push(expected.clone());
            if let Err(error) = state.save(&dir) {
                eprintln!("scriba: {error}");
            }
        }
    }
    if let Err(error) = install::report_started(&dir, &expected) {
        eprintln!("scriba: atualização: {error}");
    }
}

/// Com a janela aberta: a versão recém-instalada avisa que subiu depois de um
/// instante de pé, ou ao ser fechada antes disso.
pub fn confirm_start(cx: &mut App) {
    if trial().is_none() {
        return;
    }
    cx.spawn(async move |cx| {
        cx.background_executor().timer(STARTED_AFTER).await;
        report_started();
    })
    .detach();
    cx.on_app_quit(|_| {
        report_started();
        async {}
    })
    .detach();
}

/// Pede para abrir outra vez quando o aplicativo terminar de sair.
pub fn relaunch_on_exit() {
    RELAUNCH.store(true, Ordering::SeqCst);
}

/// Depois de o aplicativo sair, com a trava já solta.
pub fn relaunch_if_asked() {
    if !RELAUNCH.load(Ordering::SeqCst) {
        return;
    }
    let started = std::env::current_exe().and_then(|exe| {
        Command::new(exe)
            .args(std::env::args_os().skip(1))
            .env_remove(TRIAL_VAR)
            .spawn()
    });
    if let Err(error) = started {
        eprintln!("scriba: não foi possível reabrir: {error}");
    }
}

#[cfg(test)]
mod tests {
    // Sem `*`: o `gpui_kit::test` tomaria o lugar do `#[test]`.
    use super::{Fetch as _, Http};

    /// Usa a rede: `cargo test -p scriba-app --lib -- --ignored https`. Os
    /// outros testes falam com um servidor de mentira, sem TLS.
    #[test]
    #[ignore = "usa a rede"]
    fn the_real_client_speaks_https() {
        let url = "https://api.github.com/repos/rust-lang/rust/releases?per_page=1";
        let mut body = Vec::new();
        Http::new(url, "build-check")
            .get(url, 4 * 1024 * 1024, &mut body)
            .unwrap();
        assert!(body.starts_with(b"["));
    }
}
