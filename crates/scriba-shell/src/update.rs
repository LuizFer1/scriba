//! A atualização no aplicativo (D26): quando verificar, o que mostrar e a troca
//! na abertura. A verificação, o download e a troca ficam em
//! `scriba_core::update`.
//!
//! Sem chave pública em `packaging/update-public-key.txt` nada é consultado nem
//! baixado: o estado é "não configurado". O mesmo vale para execuções de
//! desenvolvimento (ver [`releases_url`]).

use std::io::{self, Read as _, Write};
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

use gpui_kit::*;
use scriba_core::update::install::{self, Applied, Disk, Verdict};
use scriba_core::update::net::{MAX_WAIT, MIN_WAIT};
use scriba_core::update::stage::{self, State};
use scriba_core::update::{
    Checked, Error, Fetch, Platform, PublicKey, RELEASES_URL, Response, Updater, Version,
};

use crate::app::{self, AppState};
use crate::i18n::{t, tf};
use crate::settings::{CONFIG_DIR_VAR, local_dir};

/// D26: ao abrir e a cada 6 horas.
pub const CHECK_EVERY: Duration = MAX_WAIT;
/// Folga depois do prazo pedido pelo servidor.
const RETRY_MARGIN: Duration = Duration::from_secs(5);
/// Quanto a versão recém-instalada precisa ficar de pé para valer.
const STARTED_AFTER: Duration = Duration::from_secs(3);
/// Marca, no processo aberto por uma troca, a versão que ele deve ser.
pub const TRIAL_VAR: &str = "SCRIBA_UPDATE_TRIAL";
/// Troca a página de releases (testes com um servidor local). A assinatura
/// continua sendo exigida.
pub const URL_VAR: &str = "SCRIBA_UPDATE_URL";
/// Com qualquer valor que não seja vazio ou `0`, nada é consultado, baixado nem
/// trocado.
pub const DISABLE_VAR: &str = "SCRIBA_DISABLE_UPDATES";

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
    local_dir().join("update")
}

/// A rede de verdade.
pub struct Http(ureq::Agent);

impl Http {
    /// Se `url` é HTTPS, nada sai dele.
    pub fn new(url: &str, user_agent: &str) -> Self {
        let tls = ureq::tls::TlsConfig::builder()
            .root_certs(ureq::tls::RootCerts::PlatformVerifier)
            .build();
        let config = ureq::Agent::config_builder()
            // Um release não pode levar o download para fora do HTTPS.
            .https_only(url.starts_with("https://"))
            .timeout_connect(Some(Duration::from_secs(20)))
            .timeout_global(Some(Duration::from_secs(15 * 60)))
            // Um status de erro é lido, com os cabeçalhos, por quem pediu.
            .http_status_as_error(false)
            .user_agent(user_agent)
            .tls_config(tls)
            .build();
        Self(config.into())
    }
}

/// O status e os cabeçalhos de `response` que interessam à atualização.
fn answer<B>(response: &ureq::http::Response<B>) -> Response {
    let header = |name: &str| {
        let value = response.headers().get(name)?.to_str().ok()?;
        Some(value.to_owned())
    };
    Response {
        status: response.status().as_u16(),
        location: header("location"),
        retry_after: header("retry-after"),
        limit_remaining: header("x-ratelimit-remaining"),
        limit_reset: header("x-ratelimit-reset"),
    }
}

impl Fetch for Http {
    fn ask(&self, url: &str) -> io::Result<Response> {
        let request = self
            .0
            .get(url)
            .config()
            .max_redirects(0)
            .max_redirects_will_error(false)
            .build();
        let response = request.call().map_err(io::Error::other)?;
        Ok(answer(&response))
    }

    fn get(&self, url: &str, limit: u64, out: &mut dyn Write) -> io::Result<Response> {
        let mut response = self.0.get(url).call().map_err(io::Error::other)?;
        let head = answer(&response);
        if head.status != 200 {
            return Ok(head);
        }
        let mut reader = response
            .body_mut()
            .as_reader()
            .take(limit.saturating_add(1));
        if io::copy(&mut reader, out)? > limit {
            let why = "a resposta passou do tamanho esperado";
            return Err(io::Error::new(io::ErrorKind::FileTooLarge, why));
        }
        Ok(head)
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
    /// O servidor limitou as consultas (`limited`) ou está com problema; nada é
    /// perguntado antes de `until`. `retries`: haverá uma verificação sozinha.
    Waiting {
        until: SystemTime,
        limited: bool,
        retries: bool,
    },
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
        Status::Waiting {
            until,
            limited,
            retries,
        } => {
            let key = match (limited, retries) {
                (true, true) => "update.limited",
                (true, false) => "update.limited_manual",
                (false, true) => "update.unavailable",
                (false, false) => "update.unavailable_manual",
            };
            tf(key, &[("time", &clock(*until))])
        }
        Status::Failed(why) => tf("update.failed", &[("error", why)]),
    }
}

/// `HH:MM` no fuso do computador, arredondado para o minuto seguinte.
pub fn clock(time: SystemTime) -> String {
    let up = time + Duration::from_secs(59);
    jiff::Timestamp::try_from(up).map_or_else(
        |_| "--:--".to_owned(),
        |time| {
            let local = time.to_zoned(jiff::tz::TimeZone::system());
            local.strftime("%H:%M").to_string()
        },
    )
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
    /// Quando a última verificação terminou, nesta execução.
    checked_at: Option<SystemTime>,
}

impl Global for Updates {}

/// Quando a última verificação terminou; `None` antes da primeira.
pub fn last_check(cx: &App) -> Option<SystemTime> {
    cx.try_global::<Updates>()
        .and_then(|updates| updates.checked_at)
}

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
        checked_at: None,
    });
    follow_setting(cx);
    cx.observe_global::<AppState>(follow_setting).detach();
}

/// A página de releases a consultar nesta execução. `None`: nada de rede nem de
/// troca. É o caso com [`DISABLE_VAR`] e, sem [`URL_VAR`], nas execuções de
/// desenvolvimento: compilação de depuração ou configurações isoladas com
/// [`CONFIG_DIR_VAR`].
fn releases_url(var: impl Fn(&str) -> Option<String>, debug: bool) -> Option<String> {
    address(URL_VAR, RELEASES_URL, var, debug)
}

/// O mesmo para outro endereço do projeto: `default`, trocado por `url_var`.
pub fn server(url_var: &str, default: &str) -> Option<String> {
    let var = |name: &str| std::env::var(name).ok();
    address(url_var, default, var, cfg!(debug_assertions))
}

fn address(
    url_var: &str,
    default: &str,
    var: impl Fn(&str) -> Option<String>,
    debug: bool,
) -> Option<String> {
    let set = |name: &str| var(name).filter(|value| !value.is_empty());
    if set(DISABLE_VAR).is_some_and(|value| value != "0") {
        return None;
    }
    if let Some(url) = set(url_var) {
        return Some(url);
    }
    let development = debug || set(CONFIG_DIR_VAR).is_some();
    (!development).then(|| default.to_owned())
}

/// [`releases_url`] deste processo.
fn configured_url() -> Option<String> {
    releases_url(|name| std::env::var(name).ok(), cfg!(debug_assertions))
}

/// A fonte de verdade, se há chave e pacote para esta plataforma.
pub fn real_source() -> Option<Source> {
    let releases_url = configured_url()?;
    let key = key()?;
    let platform = Platform::current()?;
    let dir = state_dir();
    let check_dir = dir.clone();
    Some(Source {
        check: Arc::new(move || {
            Updater {
                dir: check_dir.clone(),
                current: version(),
                platform,
                key: key.clone(),
                fetch: Http::new(&releases_url, &format!("scriba/{}", version())),
                releases_url: releases_url.clone(),
                now: SystemTime::now(),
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
    let updates = cx.global_mut::<Updates>();
    updates.automatic = wanted;
    updates.timer = None;
    if wanted {
        check_now(cx).detach();
        return;
    }
    // Desligado: o que estava baixado também não é aplicado.
    if let Err(error) = stage::discard_staged(&dir) {
        eprintln!("scriba: {error}");
    }
    let status = match status(cx) {
        Status::Ready(_) => Status::Idle,
        Status::Waiting { until, limited, .. } => Status::Waiting {
            until,
            limited,
            retries: false,
        },
        _ => return,
    };
    set_status(cx, status);
}

/// A próxima verificação automática, no lugar da que estava marcada.
fn schedule(cx: &mut App, after: Duration) {
    if !cx.global::<Updates>().automatic {
        return;
    }
    let timer = cx.spawn(async move |cx| {
        cx.background_executor().timer(after).await;
        cx.update(|cx| check_now(cx).detach());
    });
    cx.global_mut::<Updates>().timer = Some(timer);
}

/// Quanto esperar até a próxima: o prazo do servidor, se ele deu um, ou o
/// intervalo normal.
fn next_check(retry: Option<SystemTime>) -> Duration {
    retry.map_or(CHECK_EVERY, |until| {
        let left = until.duration_since(SystemTime::now()).unwrap_or_default();
        (left + RETRY_MARGIN).clamp(MIN_WAIT, CHECK_EVERY)
    })
}

/// Verifica agora, em segundo plano. A tarefa dá o estado final. Durante uma
/// espera pedida pelo servidor, a verificação responde sem usar a rede.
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
            let updates = cx.global::<Updates>();
            let blocked = updates.blocked.clone();
            let retries = updates.automatic;
            let mut retry = None;
            let status = match (result, blocked) {
                (Ok(Checked::Ready(_)), Some(why)) => Status::Failed(why),
                (Ok(Checked::Ready(version)), None) => Status::Ready(version),
                (Ok(Checked::UpToDate), _) => Status::UpToDate,
                (Ok(Checked::Skipped(version)), _) => Status::Skipped(version),
                (Err(error), _) => {
                    eprintln!("scriba: atualização: {error}");
                    let failed = match error {
                        Error::Busy { until, limited } => {
                            retry = Some(until);
                            Status::Waiting {
                                until,
                                limited,
                                retries,
                            }
                        }
                        other => Status::Failed(other.to_string()),
                    };
                    // O que já foi baixado continua pronto para reiniciar.
                    match current {
                        Status::Ready(version) => Status::Ready(version),
                        _ => failed,
                    }
                }
            };
            cx.global_mut::<Updates>().checked_at = Some(SystemTime::now());
            set_status(cx, status.clone());
            schedule(cx, next_check(retry));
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
    // Numa execução sem atualizações, nem o que já foi baixado é aplicado.
    if trial().is_some() || configured_url().is_none() {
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
    use std::io::{BufRead as _, BufReader, Write as _};
    use std::net::TcpListener;
    use std::time::SystemTime;

    use scriba_core::update::{Checked, Platform, RELEASES_URL, Updater, Version};

    use super::{CONFIG_DIR_VAR, DISABLE_VAR, Fetch as _, Http, URL_VAR, key, releases_url};

    /// Atende um pedido por resposta, na ordem, e dá o endereço e os caminhos
    /// pedidos.
    fn serve(replies: Vec<&'static str>) -> (String, std::thread::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let mut asked = Vec::new();
            for reply in replies {
                let (mut stream, _) = listener.accept().unwrap();
                let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
                let first = lines.next().unwrap().unwrap();
                asked.push(first.split(' ').nth(1).unwrap().to_owned());
                while !lines.next().unwrap().unwrap().is_empty() {}
                stream.write_all(reply.as_bytes()).unwrap();
            }
            asked
        });
        (base, server)
    }

    #[test]
    fn the_client_reads_a_redirect_without_following_it() {
        let (base, server) = serve(vec![
            "HTTP/1.1 302 Found\r\nLocation: https://example.invalid/tag/v9\r\n\
             Content-Length: 0\r\nConnection: close\r\n\r\n",
        ]);
        let answer = Http::new(&base, "test")
            .ask(&format!("{base}/latest"))
            .unwrap();
        assert_eq!(answer.status, 302);
        assert_eq!(
            answer.location.as_deref(),
            Some("https://example.invalid/tag/v9")
        );
        assert_eq!(server.join().unwrap(), ["/latest"]);
    }

    #[test]
    fn downloads_follow_redirects() {
        let (base, server) = serve(vec![
            "HTTP/1.1 302 Found\r\nLocation: /elsewhere\r\n\
             Content-Length: 0\r\nConnection: close\r\n\r\n",
            "HTTP/1.1 200 OK\r\nContent-Length: 3\r\nConnection: close\r\n\r\nabc",
        ]);
        let mut body = Vec::new();
        let answer = Http::new(&base, "test")
            .get(&format!("{base}/file"), 16, &mut body)
            .unwrap();
        assert_eq!((answer.status, body.as_slice()), (200, &b"abc"[..]));
        assert_eq!(server.join().unwrap(), ["/file", "/elsewhere"]);
    }

    #[test]
    fn an_error_status_gives_its_headers_and_no_content() {
        let (base, server) = serve(vec![
            "HTTP/1.1 429 Too Many Requests\r\nRetry-After: 90\r\n\
             X-RateLimit-Remaining: 0\r\nX-RateLimit-Reset: 1800000000\r\n\
             Content-Length: 4\r\nConnection: close\r\n\r\nnope",
            "HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\n\
             Connection: close\r\n\r\n",
        ]);
        let http = Http::new(&base, "test");
        let mut body = Vec::new();
        let answer = http.get(&format!("{base}/a"), 16, &mut body).unwrap();
        assert_eq!(answer.status, 429);
        assert_eq!(answer.retry_after.as_deref(), Some("90"));
        assert_eq!(answer.limit_remaining.as_deref(), Some("0"));
        assert_eq!(answer.limit_reset.as_deref(), Some("1800000000"));
        assert!(body.is_empty());
        assert_eq!(http.ask(&format!("{base}/b")).unwrap().status, 503);
        server.join().unwrap();
    }

    #[test]
    fn a_cut_or_oversized_download_is_an_error() {
        let (base, server) = serve(vec![
            "HTTP/1.1 200 OK\r\nContent-Length: 10\r\nConnection: close\r\n\r\nabc",
            "HTTP/1.1 200 OK\r\nContent-Length: 10\r\nConnection: close\r\n\r\n0123456789",
        ]);
        let http = Http::new(&base, "test");
        let url = format!("{base}/file");
        assert!(http.get(&url, 16, &mut Vec::new()).is_err());
        let larger = http.get(&url, 5, &mut Vec::new()).unwrap_err();
        assert_eq!(larger.kind(), std::io::ErrorKind::FileTooLarge);
        server.join().unwrap();
    }

    #[test]
    fn development_runs_never_get_the_real_releases() {
        let with = |set: &'static [(&str, &str)], debug| {
            releases_url(
                |name| {
                    let found = set.iter().find(|(key, _)| *key == name);
                    found.map(|(_, value)| (*value).to_owned())
                },
                debug,
            )
        };
        assert_eq!(with(&[], false).as_deref(), Some(RELEASES_URL));
        assert_eq!(
            with(&[(DISABLE_VAR, "0")], false).as_deref(),
            Some(RELEASES_URL)
        );
        assert_eq!(with(&[(DISABLE_VAR, "1")], false), None);
        assert_eq!(with(&[], true), None);
        assert_eq!(with(&[(CONFIG_DIR_VAR, "/tmp/x")], false), None);
        // Um servidor de teste vale em depuração, mas não contra o desligamento.
        let local: &[(&str, &str)] = &[(URL_VAR, "http://127.0.0.1:1")];
        assert_eq!(with(local, true).as_deref(), Some("http://127.0.0.1:1"));
        let off: &[(&str, &str)] = &[(URL_VAR, "http://127.0.0.1:1"), (DISABLE_VAR, "1")];
        assert_eq!(with(off, false), None);
    }

    /// Usa a rede, sem a API: `cargo test -p scriba-shell --lib -- --ignored
    /// real_release`. Acha o último release publicado, baixa o pacote para uma
    /// pasta temporária e confere a assinatura com a chave embutida.
    #[test]
    #[ignore = "usa a rede"]
    fn the_real_release_is_found_downloaded_and_verified() {
        let dir = tempfile::tempdir().unwrap();
        let checked = Updater {
            dir: dir.path().to_owned(),
            current: Version::new(0, 0, 1),
            platform: Platform::current().unwrap(),
            key: key().unwrap(),
            releases_url: RELEASES_URL.to_owned(),
            fetch: Http::new(RELEASES_URL, "build-check"),
            now: SystemTime::now(),
        }
        .check()
        .unwrap();
        let Checked::Ready(found) = checked else {
            panic!("{checked:?}");
        };
        println!("baixada e conferida: {found}");
    }
}
