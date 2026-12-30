//! Os plugins da comunidade no app: lê os instalados ao abrir, entrega cada um
//! ao shell e faz as chamadas, cada plugin na sua thread.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit::*;
use scriba_community::records::data_file;
use scriba_community::{
    Failure, Gate, Host, Limits, LoadError, Log, Package, Record, Records, Store, Worker,
};
use scriba_core::vault::VaultPath;
use scriba_plugin_api::{Answer, Call, Error, ErrorKind, Message, Reply, Request};
use scriba_shell::app::{self, AppState};
use scriba_shell::guests::{self, Guest, GuestCommand, Run, Words};
use scriba_shell::plugins::{Registrar, is_on};
use scriba_shell::views::host;
use scriba_shell::views::runtime::{Service, register_service};
use scriba_shell::workspace::store::VaultStore;

use crate::check::AROUND;
use crate::context::context;

/// O que um plugin da comunidade tem na frente do id, para nunca se passar por
/// um do Scriba.
const PREFIX: &str = "community.";

/// Os plugins instalados e o que cada um está fazendo.
pub struct Community {
    /// A pasta de configuração; nenhuma nos testes que não a pedem.
    folder: Option<PathBuf>,
    records: Records,
    loaded: BTreeMap<String, Loaded>,
    /// Os que não carregaram.
    refused: BTreeMap<String, Rc<LoadError>>,
    store: Option<Entity<VaultStore>>,
    loading: Option<Task<()>>,
}

pub struct Loaded {
    pub package: Rc<Package>,
    pub log: Log,
    /// Só existe com o plugin ligado, a partir da primeira chamada.
    worker: Option<Worker>,
}

struct Installed(Entity<Community>);

impl Global for Installed {}

/// Em vez da pasta de configuração, para os testes.
struct Folder(PathBuf);

impl Global for Folder {}

pub fn use_folder(folder: PathBuf, cx: &mut App) {
    cx.set_global(Folder(folder));
}

pub fn community(cx: &App) -> Option<Entity<Community>> {
    Some(cx.try_global::<Installed>()?.0.clone())
}

pub fn register(cx: &mut Registrar) {
    let service = Service {
        start,
        vault_changed,
        quit: |cx| with(cx, |community, _| community.loaded.clear()),
        ..Service::IDLE
    };
    register_service(cx, service);
}

fn with(cx: &mut App, change: impl FnOnce(&mut Community, &mut Context<Community>)) {
    if let Some(community) = community(cx) {
        community.update(cx, change);
    }
}

fn start(cx: &mut App) {
    let set = cx.try_global::<Folder>().map(|folder| folder.0.clone());
    let folder = set.or_else(|| app::config_folder(cx));
    let workspace = host::workspace(cx).and_then(|workspace| workspace.upgrade());
    let store = workspace.map(|workspace| workspace.read(cx).store().clone());
    let community = cx.new(|cx| {
        cx.observe_global::<AppState>(Community::rest).detach();
        Community {
            records: folder.as_deref().map(Records::load).unwrap_or_default(),
            folder,
            loaded: BTreeMap::new(),
            refused: BTreeMap::new(),
            store,
            loading: None,
        }
    });
    cx.set_global(Installed(community.clone()));
    community.update(cx, |community, cx| community.load(cx));
}

fn vault_changed(_: Option<&Path>, cx: &mut App) {
    with(cx, |community, cx| {
        let running = community.loaded.iter();
        let running = running.filter(|(_, loaded)| loaded.is_running());
        for id in running.map(|(id, _)| id.clone()).collect::<Vec<_>>() {
            community.call(&id, Message::Start, None, cx).detach();
        }
    });
}

impl Loaded {
    pub fn is_running(&self) -> bool {
        self.worker.is_some()
    }
}

impl Community {
    pub fn records(&self) -> &Records {
        &self.records
    }

    pub fn loaded(&self, id: &str) -> Option<&Loaded> {
        self.loaded.get(id)
    }

    /// Por que o plugin instalado não carregou.
    pub fn refused(&self, id: &str) -> Option<&LoadError> {
        self.refused.get(id).map(Rc::as_ref)
    }

    /// Lê de novo tudo o que está instalado. Sem a liberação, nada carrega.
    pub fn load(&mut self, cx: &mut Context<Self>) {
        for (id, _) in std::mem::take(&mut self.loaded) {
            guests::leave(cx, &guest_id(&id));
        }
        self.refused.clear();
        cx.notify();
        let Some(folder) = self.folder.clone() else {
            return;
        };
        if !self.records.allowed || self.records.plugins.is_empty() {
            return;
        }
        let records = self.records.plugins.clone();
        let read = cx.background_executor().spawn(async move {
            let open = |(id, record): (String, Record)| {
                let package = record.open(&id, &folder, AROUND);
                (id, package)
            };
            records.into_iter().map(open).collect::<Vec<_>>()
        });
        self.loading = Some(cx.spawn(async move |this, cx| {
            let packages = read.await;
            this.update(cx, |this, cx| {
                for (id, package) in packages {
                    this.receive(id, package, cx);
                }
                cx.notify();
            })
            .ok();
        }));
    }

    fn receive(&mut self, id: String, package: Result<Package, LoadError>, cx: &mut Context<Self>) {
        match package {
            Ok(package) => {
                guests::join(cx, guest(&package));
                let loaded = Loaded {
                    package: Rc::new(package),
                    log: Log::default(),
                    worker: None,
                };
                self.loaded.insert(id, loaded);
            }
            Err(why) => {
                self.refused.insert(id, Rc::new(why));
            }
        }
    }

    /// Chama o plugin, se está ligado. `note` é a nota do bloco, se é um bloco.
    pub fn call(
        &mut self,
        id: &str,
        message: Message,
        note: Option<&VaultPath>,
        cx: &mut Context<Self>,
    ) -> Task<Result<Reply, Failure>> {
        let (tell, told) = async_channel::bounded(1);
        if let Some((call, worker)) = self.prepare(id, message, note, cx) {
            worker.call(call, move |result| {
                tell.try_send(result).ok();
            });
        }
        // Sem quem responda, o canal já está fechado.
        cx.background_executor()
            .spawn(async move { told.recv().await.unwrap_or(Err(Failure::Stopped)) })
    }

    fn prepare(
        &mut self,
        id: &str,
        message: Message,
        note: Option<&VaultPath>,
        cx: &App,
    ) -> Option<(Call, &Worker)> {
        if !is_on(cx, &guest_id(id)) {
            return None;
        }
        let record = self.records.plugins.get(id)?;
        let loaded = self.loaded.get_mut(id)?;
        let manifest = &loaded.package.manifest;
        let store = self.store.as_ref()?.read(cx);
        let mut context = context(&manifest.permissions, note, store, cx);
        context.options = record.options(manifest);
        let folder = self.folder.as_deref()?;
        let worker = loaded.worker.get_or_insert_with(|| {
            let gate = Gate::new(
                manifest.permissions.clone(),
                Store::new(data_file(folder, id)),
                loaded.log.clone(),
                Box::new(Window),
            );
            Worker::start(
                loaded.package.wasm.clone(),
                Box::new(gate),
                Limits::default(),
            )
        });
        Some((Call { message, context }, worker))
    }

    /// Encerra a thread de quem foi desligado.
    fn rest(&mut self, cx: &mut Context<Self>) {
        for (id, loaded) in &mut self.loaded {
            if loaded.is_running() && !is_on(cx, &guest_id(id)) {
                loaded.worker = None;
            }
        }
    }
}

/// O id do plugin entre os do Scriba, o que as configurações guardam.
pub fn guest_id(id: &str) -> String {
    format!("{PREFIX}{id}")
}

fn guest(package: &Package) -> Guest {
    let manifest = &package.manifest;
    let words = |texts: &scriba_community::manifest::Texts| Words {
        pt_br: texts.get("pt-BR").to_owned(),
        en: texts.get("en").to_owned(),
    };
    let commands = manifest.contributes.commands.iter().map(|command| {
        let (plugin, id) = (manifest.id.clone(), command.id.clone());
        let run: Run = Rc::new(move |_, _, cx| {
            let message = Message::Command { id: id.clone() };
            with(cx, |community, cx| {
                community.call(&plugin, message, None, cx).detach();
            });
        });
        GuestCommand {
            id: command.id.clone(),
            title: words(&command.title),
            keys: command.keys.clone(),
            run,
        }
    });
    Guest {
        id: guest_id(&manifest.id),
        title: words(&manifest.name),
        commands: commands.collect(),
        views: Vec::new(),
    }
}

/// O que depende das notas e da janela.
struct Window;

impl Host for Window {
    fn answer(&mut self, _: Request, _: std::time::Instant) -> Answer {
        Answer::Error(Error::new(ErrorKind::Unsupported, ""))
    }
}
