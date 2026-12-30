//! O ciclo de vida das features: cada uma registra o seu [`Service`], e aqui
//! se liga tudo à janela principal, ao vault e ao relógio de um segundo.

use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui_kit::*;
use jiff::Zoned;
use scriba_core::vault::{ExcludedFolders, VaultPath};

use super::{host, tray, vault_scan};
use crate::app::{self, AppState};
use crate::plugins::{self, Question, Registrar};
use crate::workspace::Workspace;
use crate::workspace::index::VaultIndex;
use crate::workspace::panels::VaultModel;
use crate::workspace::store::VaultStore;

const TICK: Duration = Duration::from_secs(1);
/// De quantos em quantos segundos a sessão em andamento dá sinal de vida.
const HEARTBEAT: u32 = 30;

/// O que uma feature faz enquanto o aplicativo vive. Desligar o plugin é, para
/// ela, fechar o Scriba; ligar é abrir.
#[derive(Clone, Copy)]
pub struct Service {
    /// A janela principal ficou pronta.
    pub start: fn(&mut App),
    /// Outro vault. `None` sem vault ou no modo avulso, em que nada é gravado.
    pub vault_changed: fn(Option<&Path>, &mut App),
    /// A cada segundo enquanto algo corre; `true` a cada 30.
    pub tick: fn(&Zoned, bool, &mut App),
    pub running: fn(&App) -> bool,
    /// O computador voltou da suspensão; vem depois do `tick` de todos.
    pub woke: fn(&mut App),
    /// A janela principal voltou a ter o foco.
    pub focused: fn(&mut App),
    /// No vault aberto, uma nota, arquivo ou pasta passou do primeiro caminho
    /// para o segundo. A janela está em uso.
    pub moved: fn(&Path, &VaultPath, &VaultPath, &mut App),
    /// Uma nota foi gravada pelo Scriba no vault aberto.
    pub saved: fn(&VaultPath, &mut App),
    /// Outro computador pode ter mudado o que há em `.scriba/`: quem o guarda na
    /// memória relê.
    pub received: fn(&mut App),
    pub quit: fn(&mut App),
    /// O plugin foi desligado: encerra o que corre. Depois vêm
    /// `vault_changed(None)` e `quit`.
    pub off: fn(&mut App),
    /// A janela vai fechar, o app sair ou o vault trocar: começa a terminar o
    /// que precisa dela. A tarefa acaba quando terminou, e largá-la não
    /// interrompe. `None` se não há nada.
    pub leaving: fn(&mut App) -> Option<Task<()>>,
    /// Como `leaving`, só quando a janela vai fechar ou o app sair.
    pub exiting: fn(&mut App) -> Option<Task<()>>,
    /// O que perguntar antes de a janela fechar ou o app sair; o `exiting` só
    /// vem depois da resposta. `None` se não há nada a perder.
    pub ask_exit: fn(&App) -> Option<Question>,
}

impl Service {
    /// Não faz nada: a base dos outros, com `..Service::IDLE`.
    pub const IDLE: Self = Self {
        start: |_| {},
        vault_changed: |_, _| {},
        tick: |_, _, _| {},
        running: |_| false,
        woke: |_| {},
        focused: |_| {},
        moved: |_, _, _, _| {},
        saved: |_, _| {},
        received: |_| {},
        quit: |_| {},
        off: |_| {},
        leaving: |_| None,
        exiting: |_| None,
        ask_exit: |_| None,
    };
}

#[derive(Default)]
struct Runtime {
    /// Cada um com o dono, na ordem de registro, que é a de cada volta por eles.
    services: Vec<(&'static str, Service)>,
    /// Os donos com serviços no ar; vazio antes de a janela ficar pronta.
    on: Vec<&'static str>,
    root: Option<PathBuf>,
    /// Raiz com rastreio e alarmes: `None` no modo avulso. Mudar só o modo também recarrega.
    persist_root: Option<PathBuf>,
    ticker: Option<Task<()>>,
    tray: bool,
    autostart: bool,
    links: Vec<Subscription>,
    /// O índice da janela ligada, para reler quando os leitores mudam.
    index: Option<Entity<VaultIndex>>,
    /// A última nota em foco: abrir uma vista tira o foco dela.
    last_note: Option<VaultPath>,
}

impl Global for Runtime {}

pub fn register_service(cx: &mut Registrar, service: Service) {
    let owner = cx.owner();
    cx.global_mut::<Runtime>().services.push((owner, service));
}

/// Algo começou ou parou: liga o relógio e refaz a bandeja.
pub fn timing_changed(cx: &mut App) {
    ensure_ticking(cx);
    refresh_tray(cx);
}

/// Se o relógio de um segundo está armado. Para os testes.
pub fn is_ticking(cx: &App) -> bool {
    cx.global::<Runtime>().ticker.is_some()
}

/// A última nota em foco: abrir uma vista tira o foco dela.
pub fn last_note(cx: &App) -> Option<VaultPath> {
    cx.try_global::<Runtime>()?.last_note.clone()
}

/// Uma cópia dos serviços dos donos que `pick` escolhe, para chamar cada um
/// com o `App` livre.
fn services_of(cx: &App, pick: impl Fn(&'static str) -> bool) -> Vec<Service> {
    let services = cx.global::<Runtime>().services.iter();
    services
        .filter(|(owner, _)| pick(owner))
        .map(|(_, service)| *service)
        .collect()
}

/// Os que estão no ar.
fn services(cx: &App) -> Vec<Service> {
    let on = &cx.global::<Runtime>().on;
    services_of(cx, |owner| on.contains(&owner))
}

/// Os donos de serviço que estão ligados agora.
fn owners_on(cx: &App) -> Vec<&'static str> {
    let services = cx.global::<Runtime>().services.iter();
    services
        .map(|(owner, _)| *owner)
        .filter(|owner| plugins::is_on(cx, owner))
        .collect()
}

/// Encerra os serviços de quem saiu e sobe os de quem entrou. Antes de a janela
/// ficar pronta não há o que mudar: quem sobe os primeiros é `connect`.
fn sync_services(cx: &mut App) {
    if cx.global::<Runtime>().index.is_none() {
        return;
    }
    let now = owners_on(cx);
    let before = std::mem::replace(&mut cx.global_mut::<Runtime>().on, now.clone());
    for service in services_of(cx, |owner| before.contains(&owner) && !now.contains(&owner)) {
        (service.off)(cx);
        (service.vault_changed)(None, cx);
        (service.quit)(cx);
    }
    let root = cx.global::<Runtime>().persist_root.clone();
    for service in services_of(cx, |owner| now.contains(&owner) && !before.contains(&owner)) {
        (service.start)(cx);
        (service.vault_changed)(root.as_deref(), cx);
    }
}

/// O que falta terminar antes de sair. Pergunta a todos: quem acabou de ser
/// desligado pode ainda estar terminando.
pub(crate) fn leaving(cx: &mut App) -> Vec<Task<()>> {
    if !cx.has_global::<Runtime>() {
        return Vec::new();
    }
    let services = services_of(cx, |_| true);
    services
        .iter()
        .filter_map(|service| (service.leaving)(cx))
        .collect()
}

/// Como [`leaving`], para quando a janela vai fechar ou o app sair.
pub(crate) fn exiting(cx: &mut App) -> Vec<Task<()>> {
    let mut pending = leaving(cx);
    if cx.has_global::<Runtime>() {
        let services = services_of(cx, |_| true);
        pending.extend(services.iter().filter_map(|service| (service.exiting)(cx)));
    }
    pending
}

/// A primeira pergunta de quem está no ar antes de sair.
pub(crate) fn question_before_exit(cx: &App) -> Option<Question> {
    cx.try_global::<Runtime>()?;
    let services = services(cx);
    services.iter().find_map(|service| (service.ask_exit)(cx))
}

pub(crate) fn focused(cx: &mut App) {
    for service in services(cx) {
        (service.focused)(cx);
    }
}

/// No vault em `root`, `old` agora é `new`.
pub(crate) fn moved(root: &Path, old: &VaultPath, new: &VaultPath, cx: &mut App) {
    if cx.has_global::<Runtime>() {
        for service in services(cx) {
            (service.moved)(root, old, new, cx);
        }
    }
}

pub(crate) fn saved(path: &VaultPath, cx: &mut App) {
    if cx.has_global::<Runtime>() {
        for service in services(cx) {
            (service.saved)(path, cx);
        }
    }
}

pub(crate) fn received(cx: &mut App) {
    for service in services(cx) {
        (service.received)(cx);
    }
}

fn anything_running(cx: &App) -> bool {
    services(cx).iter().any(|service| (service.running)(cx))
}

fn refresh_tray(cx: &mut App) {
    let model = tray::tray_model(cx);
    let available = host::effects(cx).tray(&model, cx);
    cx.global_mut::<Runtime>().tray = available;
}

/// Avança tudo o que depende da hora.
fn tick(cx: &mut App, heartbeat: bool) {
    let now = host::now(cx);
    for service in services(cx) {
        (service.tick)(&now, heartbeat, cx);
    }
}

/// Mantém um relógio de um segundo só enquanto algo corre.
fn ensure_ticking(cx: &mut App) {
    if cx.global::<Runtime>().ticker.is_some() || !anything_running(cx) {
        return;
    }
    let ticker = cx.spawn(async move |cx| {
        let mut seconds = 0u32;
        loop {
            cx.background_executor().timer(TICK).await;
            seconds = (seconds + 1) % HEARTBEAT;
            let go = cx.update(|cx| {
                tick(cx, seconds == 0);
                let go = anything_running(cx);
                if !go {
                    cx.global_mut::<Runtime>().ticker = None;
                }
                go
            });
            if !go {
                break;
            }
        }
    });
    cx.global_mut::<Runtime>().ticker = Some(ticker);
}

fn switch_vault(vault: &Entity<VaultModel>, cx: &mut App) {
    let model = vault.read(cx);
    let fs = model.fs.clone();
    let root = fs.as_ref().map(|fs| fs.root().to_owned());
    // Um arquivo avulso lê tarefas e eventos, mas não ganha rastreio, alarmes nem timers: nada grava na pasta.
    let persist_root = root.clone().filter(|_| !model.mode.is_standalone());
    let active = model.active.clone();
    let runtime = cx.global_mut::<Runtime>();
    if runtime.root == root && runtime.persist_root == persist_root {
        if active.is_some() {
            runtime.last_note = active;
        }
        return;
    }
    runtime.root = root;
    runtime.persist_root = persist_root.clone();
    runtime.last_note = active;
    vault_scan::shared(cx).update(cx, |scan, cx| scan.reset(fs, cx));
    for service in services(cx) {
        (service.vault_changed)(persist_root.as_deref(), cx);
    }
}

fn sync_excluded(store: &Entity<VaultStore>, cx: &mut App) {
    let excluded = ExcludedFolders::new(&store.read(cx).config().excluded_folders);
    vault_scan::shared(cx).update(cx, |scan, cx| scan.set_excluded(excluded, cx));
}

fn sync_scan(index: &Entity<VaultIndex>, cx: &mut App) {
    let index = index.read(cx);
    // Uma lista parcial faria alarmes parecerem apagados.
    if !index.is_ready() || cx.global::<Runtime>().root.is_none() {
        return;
    }
    let notes = index
        .data()
        .files()
        .filter(|path| path.is_note())
        .cloned()
        .collect();
    vault_scan::shared(cx).update(cx, |scan, cx| scan.sync(notes, cx));
}

/// Deixa rodar os leitores de quem está ligado; `true` se o conjunto mudou.
fn sync_readers(cx: &mut App) -> bool {
    let scan = vault_scan::shared(cx);
    let off: Vec<&str> = scan
        .read(cx)
        .owners()
        .filter(|owner| !plugins::is_on(cx, owner))
        .collect();
    scan.update(cx, |scan, cx| {
        scan.set_active(|owner| off.iter().all(|other| *other != owner), cx)
    })
}

/// Numa releitura, o texto das abas por salvar vale mais que o do disco.
fn put_unsaved(cx: &mut App) {
    let Some(workspace) = host::workspace(cx).and_then(|workspace| workspace.upgrade()) else {
        return;
    };
    let unsaved = workspace.read(cx).unsaved_notes();
    vault_scan::shared(cx).update(cx, |scan, cx| {
        for (path, text) in &unsaved {
            scan.put(path, text, cx);
        }
    });
}

/// Fechar a janela: esconde para a bandeja se pedido e possível, senão fecha.
fn should_close(workspace: &WeakEntity<Workspace>, window: &mut Window, cx: &mut App) -> bool {
    let keep = app::settings(cx).run_in_background && cx.global::<Runtime>().tray;
    workspace
        .update(cx, |workspace, cx| {
            if keep {
                if app::settings(cx).autosave {
                    workspace.save_all(window, cx);
                }
                if host::effects(cx).hide_window(window) {
                    return false;
                }
            }
            workspace.request_window_close(window, cx)
        })
        .unwrap_or(true)
}

fn connect(workspace: WeakEntity<Workspace>, window: AnyWindowHandle, cx: &mut App) {
    host::set_main_window(cx, workspace.clone(), window);
    let Some(workspace) = workspace.upgrade() else {
        return;
    };
    cx.global_mut::<Runtime>().on = owners_on(cx);
    for service in services(cx) {
        (service.start)(cx);
    }
    let (vault, index, store) = {
        let workspace = workspace.read(cx);
        (
            workspace.vault().clone(),
            workspace.index().clone(),
            workspace.store().clone(),
        )
    };
    cx.global_mut::<Runtime>().index = Some(index.clone());
    sync_readers(cx);
    switch_vault(&vault, cx);
    sync_excluded(&store, cx);
    sync_scan(&index, cx);
    let links = vec![
        cx.observe(&vault, |vault, cx| switch_vault(&vault, cx)),
        cx.observe(&index, |index, cx| sync_scan(&index, cx)),
        cx.observe(&store, |store, cx| sync_excluded(&store, cx)),
    ];
    cx.global_mut::<Runtime>().links = links;
    // O que venceu com o app fechado (contagens) aparece já.
    tick(cx, false);
    timing_changed(cx);
}

fn settings_changed(cx: &mut App) {
    if sync_readers(cx)
        && let Some(index) = cx.global::<Runtime>().index.clone()
    {
        put_unsaved(cx);
        sync_scan(&index, cx);
    }
    sync_services(cx);
    let wanted = app::settings(cx).start_with_system;
    if cx.global::<Runtime>().autostart != wanted {
        cx.global_mut::<Runtime>().autostart = wanted;
        if let Err(error) = host::effects(cx).set_autostart(wanted) {
            eprintln!("scriba: iniciar com o sistema: {error}");
        }
    }
    timing_changed(cx);
}

/// Prepara o que as features usam para se registrar. Vem antes delas.
pub(crate) fn init(cx: &mut App) {
    host::init(cx);
    vault_scan::init(cx);
    cx.set_global(Runtime::default());
}

/// Liga o ciclo de vida ao aplicativo. Vem depois das features, que registram
/// os leitores de notas e os serviços.
pub(crate) fn register(cx: &mut App) {
    // A bandeja mostra o título da tarefa em curso, que vem da leitura.
    cx.observe(&vault_scan::shared(cx), |_, cx| refresh_tray(cx))
        .detach();
    cx.observe_global::<AppState>(settings_changed).detach();
    cx.on_system_wake(|cx| {
        tick(cx, false);
        for service in services(cx) {
            (service.woke)(cx);
        }
    })
    .detach();
    cx.on_app_quit(|cx| {
        for service in services(cx) {
            (service.quit)(cx);
        }
        async {}
    })
    .detach();

    cx.observe_new::<Workspace>(|_, window, cx| {
        let Some(window) = window else {
            return;
        };
        // Substitui o do shell, que continua a ser chamado quando se fecha.
        let workspace = cx.weak_entity();
        window.on_window_should_close(cx, {
            let workspace = workspace.clone();
            move |window, cx| should_close(&workspace, window, cx)
        });
        let handle = window.window_handle();
        cx.defer(move |cx| connect(workspace, handle, cx));
    })
    .detach();

    cx.defer(|cx| {
        if app::settings(cx).start_with_system {
            settings_changed(cx);
        }
    });
}
