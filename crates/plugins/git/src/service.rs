//! O Git no app: um serviço para o vault aberto. Relê o estado depois de uma
//! gravação e ao voltar o foco, faz uma operação por vez em cada vault, fora da
//! thread da interface, e sincroniza sozinho se pedido.
//!
//! Um repositório pode mandar o `git` executar programas: sem a autorização do
//! vault, guardada neste computador, nada é chamado.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::WindowExt as _;
use gpui_kit::*;
use scriba_core::vault::VaultPath;
use scriba_shell::commands::Command;
use scriba_shell::commands::shell::{Handler, register_command};
use scriba_shell::i18n::{Lang, Locales, language};
use scriba_shell::plugins::{About, Brings, Group, Plugin, Profile, Registrar};
use scriba_shell::views::host;
use scriba_shell::views::runtime::{Service, register_service};
use scriba_shell::workspace::Workspace;

mod configure;
mod job;

pub(crate) use configure::{change_choices, choose};
pub use job::sync;
pub(crate) use job::{Job, run};

use crate::choices::Choices;
use crate::{
    ChangeKind, Diff, Found, GitError, Identity, Language, Mode, Status, Step, Stop, diff_view,
    find, has_repository, panel, settings, status_bar,
};

/// Quanto esperar depois da última gravação para reler o estado.
const SETTLE: Duration = Duration::from_secs(2);
/// De quanto em quanto ver se é hora de sincronizar sozinho.
const AUTO_CHECK: Duration = Duration::from_secs(5);
/// Sozinho, só depois de tanto tempo sem escrever.
const IDLE_SECONDS: i64 = 30;
/// Quanto fechar o app espera pela sincronização antes de encerrar o `git`.
const EXIT_WAIT: Duration = Duration::from_secs(5);
const EXIT_POLL: Duration = Duration::from_millis(100);
pub const PLUGIN: Plugin = Plugin {
    id: "git",
    // Usa a rede com o conteúdo das notas: só ligado à mão.
    profile: Profile::Manual,
    locales: Locales {
        pt_br: include_str!("../locales/pt-BR.json"),
        en: include_str!("../locales/en.json"),
    },
    register,
    about: Some(About {
        icon: IconName::GitBranch,
        group: Group::Outside,
        order: 0,
        brings: &[
            Brings {
                icon: IconName::GitBranch,
                key: "plugin.git.panel",
                command: Some("git.panel"),
            },
            Brings {
                icon: IconName::FileDiff,
                key: "plugin.git.diff",
                command: Some("git.diff"),
            },
            Brings {
                icon: IconName::RefreshCw,
                key: "plugin.git.sync",
                command: Some("git.sync"),
            },
        ],
        with: &[],
    }),
    needs: &[],
    ask: None,
    arrives_off: true,
};

/// Como achar o `git` de um vault. Bloqueia, e num repositório o chama.
pub type Finder = Arc<dyn Fn(&Path) -> Result<Found, GitError> + Send + Sync>;

struct Installed(Finder);

impl Global for Installed {}

static SYSTEM_GIT: AtomicBool = AtomicBool::new(false);

/// Passa a chamar o `git` instalado. Só o app de verdade chama.
pub fn use_system_git() {
    SYSTEM_GIT.store(true, Ordering::Relaxed);
}

/// Usa `finder` no lugar do `git` instalado.
pub fn install_git(finder: Finder, cx: &mut App) {
    cx.set_global(Installed(finder));
}

fn finder(cx: &App) -> Option<Finder> {
    if let Some(installed) = cx.try_global::<Installed>() {
        return Some(installed.0.clone());
    }
    let system = SYSTEM_GIT.load(Ordering::Relaxed);
    system.then(|| Arc::new(find) as Finder)
}

/// O que há do Git no vault aberto.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Repository {
    /// Ainda não lido, sem vault ou num arquivo avulso.
    #[default]
    Unknown,
    /// O vault não está num repositório.
    Missing,
    /// Está, sem autorização: o `git` não é chamado.
    Unauthorized,
    Ready(Status),
    Failed(GitError),
}

#[derive(Default)]
pub struct GitService {
    /// A raiz do vault aberto, se o Git pode guardá-lo.
    vault: Option<PathBuf>,
    repository: Repository,
    step: Option<Step>,
    stop: Option<Stop>,
    /// Como a última sincronização foi pedida.
    mode: Option<Mode>,
    /// O outro lado avançou e a sincronização em curso começou de novo.
    retrying: bool,
    /// O que o último aviso disse: sozinho, o mesmo não é dito de novo.
    warned: Option<Stop>,
    /// Quantos arquivos foram guardados e ainda não enviados: antes da
    /// sincronização em curso, e com ela.
    unsent: (usize, usize),
    /// O vault é uma pasta de um repositório maior.
    nested: bool,
    /// Quem assina no vault aberto, lido com o estado.
    identity: Option<Identity>,
    /// Quando o vault foi aberto ou sincronizado, para o intervalo.
    since: Option<jiff::Timestamp>,
    /// Quando a última sincronização do vault aberto terminou bem.
    last: Option<jiff::Zoned>,
    /// O comando pediu o painel: ele pega o teclado ao ser desenhado.
    focus_panel: bool,
    /// A nota da aba da diferença, e o que foi lido dela.
    diffed: Option<VaultPath>,
    diff: Option<Result<Diff, GitError>>,
    /// A criação do repositório em curso.
    creating: Option<Task<()>>,
    /// As operações em curso, também de vaults já fechados, cada uma com o que a
    /// manda largar a rede.
    running: BTreeMap<PathBuf, Arc<AtomicBool>>,
    /// A leitura do estado em curso.
    reading: Option<Task<()>>,
    /// A espera para reler depois das gravações.
    settling: Option<Task<()>>,
    clock: Option<Task<()>>,
    /// Avisam de cada gravação no vault.
    links: Vec<Subscription>,
}

struct Shared(Entity<GitService>);

impl Global for Shared {}

/// O serviço do app. Quem mostra o Git o observa.
pub fn shared(cx: &mut App) -> Entity<GitService> {
    if let Some(shared) = cx.try_global::<Shared>() {
        return shared.0.clone();
    }
    let service = cx.new(|_| GitService::default());
    cx.set_global(Shared(service.clone()));
    service
}

/// O serviço, se já existe.
pub(crate) fn existing(cx: &App) -> Option<Entity<GitService>> {
    cx.try_global::<Shared>().map(|shared| shared.0.clone())
}

impl GitService {
    pub fn repository(&self) -> &Repository {
        &self.repository
    }

    /// Se há uma sincronização do vault aberto em curso.
    pub fn is_syncing(&self) -> bool {
        self.vault
            .as_ref()
            .is_some_and(|vault| self.running.contains_key(vault))
    }

    /// O passo da sincronização em curso.
    pub fn step(&self) -> Option<Step> {
        self.step
    }

    /// Por que a última sincronização parou.
    pub fn stop(&self) -> Option<&Stop> {
        self.stop.as_ref()
    }

    /// O vault aberto, se o Git pode guardá-lo.
    pub(crate) fn vault(&self) -> Option<&Path> {
        self.vault.as_deref()
    }

    /// Como juntar o que a última sincronização deixou por responder.
    pub(crate) fn answer_mode(&self) -> Mode {
        match self.mode {
            Some(Mode::JoinHistories) => Mode::JoinHistories,
            _ => Mode::Asked,
        }
    }

    pub fn retrying(&self) -> bool {
        self.retrying
    }

    pub(crate) fn identity(&self) -> Option<&Identity> {
        self.identity.as_ref()
    }

    pub(crate) fn nested(&self) -> bool {
        self.nested
    }

    pub fn last_sync(&self) -> Option<&jiff::Zoned> {
        self.last.as_ref()
    }

    /// A nota cuja diferença é mostrada.
    pub fn diffed(&self) -> Option<&VaultPath> {
        self.diffed.as_ref()
    }

    /// A diferença lida; nenhuma enquanto se lê.
    pub fn diff(&self) -> Option<&Result<Diff, GitError>> {
        self.diff.as_ref()
    }

    /// O que houve com `path`; nenhum se não está nas alterações.
    pub(crate) fn kind(&self, path: &VaultPath) -> Option<&ChangeKind> {
        match &self.repository {
            Repository::Ready(status) => status.kind(path),
            _ => None,
        }
    }

    pub(crate) fn set_diffed(&mut self, path: VaultPath, cx: &mut Context<Self>) {
        if self.diffed.as_ref() != Some(&path) {
            (self.diffed, self.diff) = (Some(path), None);
            cx.notify();
        }
        self.refresh(cx);
    }

    pub(crate) fn take_focus_request(&mut self) -> bool {
        std::mem::take(&mut self.focus_panel)
    }

    fn open(&mut self, vault: Option<PathBuf>, cx: &mut Context<Self>) {
        self.vault = vault;
        self.repository = Repository::Unknown;
        self.step = None;
        self.stop = None;
        self.mode = None;
        self.warned = None;
        self.unsent = (0, 0);
        self.nested = false;
        self.identity = None;
        self.last = None;
        (self.diffed, self.diff) = (None, None);
        self.creating = None;
        self.since = Some(host::now(cx).timestamp());
        self.settling = None;
        // O aviso era do vault de antes.
        job::tell_later(None, cx);
        self.refresh(cx);
        self.receive_on_open(cx);
        cx.notify();
    }

    fn show(&mut self, repository: Repository, cx: &mut Context<Self>) {
        if self.repository != repository {
            self.repository = repository;
            cx.notify();
        }
    }

    /// O vault aberto e como achar o `git` dele, se dá para chamá-lo agora.
    pub(crate) fn ready(&mut self, cx: &mut Context<Self>) -> Option<(PathBuf, Finder)> {
        let vault = self.vault.clone()?;
        if self.running.contains_key(&vault) {
            return None;
        }
        if !has_repository(&vault) {
            self.show(Repository::Missing, cx);
        } else if !Choices::read(cx).authorized(&vault) {
            self.show(Repository::Unauthorized, cx);
        } else {
            return Some((vault, finder(cx)?));
        }
        None
    }

    /// Relê o estado agora; a leitura nova toma o lugar da que ainda corre.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.reading = Some(cx.spawn(async move |this, cx| {
            let Ok(Some((vault, find, diffed))) = this.update(cx, |this, cx| {
                let (vault, find) = this.ready(cx)?;
                Some((vault, find, this.diffed.clone()))
            }) else {
                return;
            };
            let read = cx.background_spawn(async move {
                let git = find(&vault)?.git;
                git.check_idle()?;
                let status = git.status()?;
                let diff = diffed.map(|path| git.diff(&path, status.renamed_from(&path)));
                let identity = git.identity()?;
                Ok((status, diff, !git.prefix.is_empty(), identity))
            });
            let (repository, diff, nested, identity) = match read.await {
                Ok((status, diff, nested, identity)) => {
                    (Repository::Ready(status), diff, nested, identity)
                }
                Err(error) => (Repository::Failed(error), None, false, None),
            };
            let _ = this.update(cx, |this, cx| {
                this.show(repository, cx);
                if this.nested != nested {
                    this.nested = nested;
                    cx.notify();
                }
                if this.identity != identity {
                    this.identity = identity;
                    cx.notify();
                }
                if this.diff != diff {
                    this.diff = diff;
                    cx.notify();
                }
            });
        }));
    }

    /// Relê quando as gravações pararem.
    fn refresh_later(&mut self, cx: &mut Context<Self>) {
        self.settling = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SETTLE).await;
            let _ = this.update(cx, Self::refresh);
        }));
    }

    fn create(&mut self, cx: &mut Context<Self>) {
        let (Some(vault), Some(find)) = (self.vault.clone(), finder(cx)) else {
            return;
        };
        // Um repositório que já existe é caso de autorizar, não de criar.
        if self.creating.is_some() || has_repository(&vault) {
            return;
        }
        let language = commit_language();
        let root = vault.clone();
        let work = cx.background_spawn(async move {
            let mut git = find(&root)?.git;
            git.language = language;
            git.new_repository()?;
            // Daqui em diante o repositório é do Scriba, com ou sem o commit.
            Ok::<_, GitError>(git.save().err())
        });
        self.creating = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            // Um repositório que apareceu entre o clique e o `init` não é do
            // Scriba: só o que o `init` dele criou é autorizado.
            if result.is_ok() {
                cx.update(|cx| set_authorized(&vault, true, cx));
            }
            let _ = this.update(cx, |this, cx| {
                this.creating = None;
                match result {
                    // Sem quem assine, o primeiro `sync` guarda.
                    Ok(failed) => {
                        let failed = failed.filter(|error| *error != GitError::Identity);
                        this.stop = failed.map(Stop::Error);
                        cx.notify();
                    }
                    Err(error) if !has_repository(&vault) => {
                        this.show(Repository::Failed(error), cx)
                    }
                    Err(_) => this.refresh(cx),
                }
            });
        }));
    }

    /// Se é hora de sincronizar sozinho.
    fn due(&self, cx: &App) -> bool {
        let Some(vault) = &self.vault else {
            return false;
        };
        let Some(every) = Choices::read(cx).interval(vault) else {
            return false;
        };
        let now = host::now(cx).timestamp();
        let past = |at: jiff::Timestamp, seconds| now.duration_since(at).as_secs() >= seconds;
        let workspace = host::workspace(cx).and_then(|workspace| workspace.upgrade());
        let typed = workspace.and_then(|workspace| workspace.read(cx).edited_at());
        !self.is_syncing()
            && self
                .since
                .is_some_and(|at| past(at, every.as_secs() as i64))
            && typed.is_none_or(|at| past(at, IDLE_SECONDS))
    }

    /// Manda as operações em curso largarem a rede.
    fn cancel(&self) {
        for cancel in self.running.values() {
            cancel.store(true, Ordering::Relaxed);
        }
    }
}

fn commit_language() -> Language {
    match language() {
        Lang::PtBr => Language::Portuguese,
        Lang::En => Language::English,
    }
}

/// Autoriza o Git no vault aberto, ou tira a autorização sem apagar nada.
pub fn authorize(allowed: bool, cx: &mut App) {
    let vault = shared(cx).read(cx).vault.clone();
    if let Some(vault) = vault {
        set_authorized(&vault, allowed, cx);
    }
}

/// Cria o repositório do vault aberto, que não está em nenhum, e o autoriza.
pub fn create(cx: &mut App) {
    shared(cx).update(cx, GitService::create);
}

fn set_authorized(vault: &Path, allowed: bool, cx: &mut App) {
    change_choices(vault, cx, |choices, key| {
        choices.set_authorized(key, allowed)
    });
    shared(cx).update(cx, |service, cx| {
        if !allowed {
            service.cancel();
            service.stop = None;
            service.diff = None;
            service.warned = None;
            job::tell_later(None, cx);
        }
        service.refresh(cx);
    });
}

/// Passa a ouvir as gravações da janela e a contar o intervalo.
fn start(cx: &mut App) {
    let Some(workspace) = host::workspace(cx).and_then(|workspace| workspace.upgrade()) else {
        return;
    };
    let workspace = workspace.read(cx);
    let (index, store) = (workspace.index().clone(), workspace.store().clone());
    shared(cx).update(cx, |service, cx| {
        service.links = vec![
            cx.observe(&index, |this, _, cx| this.refresh_later(cx)),
            cx.observe(&store, |this, _, cx| this.refresh_later(cx)),
        ];
        service.clock = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(AUTO_CHECK).await;
                let Ok(due) = this.update(cx, |this, cx| this.due(cx)) else {
                    break;
                };
                if due {
                    cx.update(|cx| {
                        host::with_workspace(cx, |workspace, window, cx| {
                            // Com uma pergunta aberta, a resposta vem primeiro.
                            if !window.has_active_dialog(cx) {
                                sync(workspace, Mode::Automatic, window, cx)
                            }
                        })
                    });
                }
            }
        }));
    });
}

/// Espera a sincronização um pouco; depois encerra o que usa a rede. O que foi
/// guardado está no commit.
fn exiting(cx: &mut App) -> Option<Task<()>> {
    let service = shared(cx);
    if service.read(cx).running.is_empty() {
        return None;
    }
    Some(cx.spawn(async move |cx| {
        let mut waited = Duration::ZERO;
        while !cx.update(|cx| service.read(cx).running.is_empty()) {
            if waited >= EXIT_WAIT {
                cx.update(|cx| service.read(cx).cancel());
            }
            cx.background_executor().timer(EXIT_POLL).await;
            waited += EXIT_POLL;
        }
    }))
}

fn sync_asked(workspace: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    sync(workspace, Mode::Asked, window, cx);
}

fn open_panel(workspace: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    workspace.open_view(panel::VIEW, window, cx);
    shared(cx).update(cx, |service, cx| {
        service.focus_panel = true;
        cx.notify();
    });
    shared(cx).update(cx, GitService::refresh);
}

/// A diferença da nota em foco.
fn diff_active(workspace: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    if let Some(path) = workspace.active_path() {
        diff_view::show(workspace, path, window, cx);
    }
}

fn register(cx: &mut Registrar) {
    let service = Service {
        start,
        vault_changed: |root, cx| {
            let root = root.map(Path::to_owned);
            shared(cx).update(cx, |service, cx| service.open(root, cx));
        },
        focused: |cx| shared(cx).update(cx, GitService::refresh),
        off: |cx| {
            shared(cx).update(cx, |service, _| {
                // Nada mais é enviado nem recebido.
                service.cancel();
                service.links.clear();
                service.clock = None;
            });
        },
        quit: |cx| shared(cx).read(cx).cancel(),
        exiting,
        ..Service::IDLE
    };
    register_service(cx, service);
    panel::register(cx);
    status_bar::register(cx);
    diff_view::register(cx);
    settings::register(cx);
    let commands: [(&str, &str, Handler); 3] = [
        ("git.sync", "cmd.git_sync", sync_asked),
        ("git.panel", "cmd.git_panel", open_panel),
        ("git.diff", "cmd.git_diff", diff_active),
    ];
    for (id, title, run) in commands {
        let mut command = Command::new(id, title, &[], run);
        command.standalone = false;
        command.group = Some("files");
        register_command(cx, command);
    }
}
