//! Os plugins da comunidade no app: lê os instalados ao abrir, entrega cada um
//! ao shell e faz as chamadas, cada plugin na sua thread.

use std::cell::OnceCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit::component::{self, ActiveTheme as _};
use gpui_kit::{App, AppContext as _, Entity, Global, Task};
use scriba_community::records::data_file;
use scriba_community::{
    Failure, Gate, Limits, LoadError, Log, Package, Record, Records, Store, Worker,
};
use scriba_core::vault::VaultPath;
use scriba_plugin_api::{Call, Context, Message, Reply};
use scriba_shell::app::{self, AppState};
use scriba_shell::guests::{self, Guest, GuestCommand, Run, Words};
use scriba_shell::i18n::language;
use scriba_shell::plugins::{Registrar, is_on};
use scriba_shell::views::host;
use scriba_shell::views::runtime::{Service, register_service};
use scriba_shell::workspace::store::VaultStore;

use crate::blocks;
use crate::check::AROUND;
use crate::context::context;
use crate::notes::{Door, serve};
use crate::undo::Batch;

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
    /// O que cada plugin mudou, à espera de um "Desfazer".
    pub(crate) changes: BTreeMap<String, Batch>,
}

pub struct Loaded {
    pub package: Rc<Package>,
    pub log: Log,
    /// Só existe com o plugin ligado, a partir da primeira chamada.
    running: OnceCell<Running>,
}

struct Running {
    worker: Worker,
    /// Responde aos pedidos dele. Sai junto: nenhum pedido fica para depois.
    _asks: Task<()>,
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
    blocks::register(cx);
}

fn with(cx: &mut App, change: impl FnOnce(&mut Community, &mut gpui_kit::Context<Community>)) {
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
            changes: BTreeMap::new(),
        }
    });
    cx.set_global(Installed(community.clone()));
    community.update(cx, |community, cx| community.load(cx));
}

fn vault_changed(_: Option<&Path>, cx: &mut App) {
    with(cx, |community, cx| {
        // Uma memória nova: o que ele fazia era do vault de antes.
        let stop = |(id, loaded): (&String, &mut Loaded)| loaded.running.take().map(|_| id.clone());
        let stopped: Vec<String> = community.loaded.iter_mut().filter_map(stop).collect();
        for id in stopped {
            community.tell(&id, Message::Start, cx);
        }
    });
}

/// A resposta de uma chamada, que ainda vem.
pub struct Answered<T>(async_channel::Receiver<Result<T, Failure>>);

impl<T> Answered<T> {
    pub async fn wait(self) -> Result<T, Failure> {
        // Sem quem responda, o canal já está fechado.
        self.0.recv().await.unwrap_or(Err(Failure::Stopped))
    }

    /// Fora da thread da interface.
    pub(crate) fn block(self) -> Result<T, Failure> {
        self.0.recv_blocking().unwrap_or(Err(Failure::Stopped))
    }
}

impl Loaded {
    pub fn is_running(&self) -> bool {
        self.running.get().is_some()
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
    pub fn load(&mut self, cx: &mut gpui_kit::Context<Self>) {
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

    fn receive(
        &mut self,
        id: String,
        package: Result<Package, LoadError>,
        cx: &mut gpui_kit::Context<Self>,
    ) {
        match package {
            Ok(package) => {
                guests::join(cx, guest(&package));
                let loaded = Loaded {
                    package: Rc::new(package),
                    log: Log::default(),
                    running: OnceCell::new(),
                };
                self.loaded.insert(id, loaded);
            }
            Err(why) => {
                self.refused.insert(id, Rc::new(why));
            }
        }
    }

    /// Os plugins ligados com as linguagens de bloco de cada um. De uma que dois
    /// desenham, fica o primeiro.
    pub(crate) fn languages(&self, cx: &App) -> BTreeMap<String, String> {
        let mut languages = BTreeMap::new();
        for (id, loaded) in &self.loaded {
            if is_on(cx, &guest_id(id)) {
                for language in &loaded.package.manifest.contributes.blocks {
                    let first = languages.entry(language.clone());
                    first.or_insert_with(|| id.clone());
                }
            }
        }
        languages
    }

    /// O nome do plugin no idioma em uso.
    pub(crate) fn name(&self, id: &str) -> String {
        let loaded = self.loaded.get(id);
        let name = loaded.map(|loaded| loaded.package.manifest.name.get(language().code()));
        name.unwrap_or(id).to_owned()
    }

    /// O que o plugin sabe agora, com as cores de `look`. `note` é a nota do
    /// bloco, se é um bloco.
    pub fn context(
        &self,
        id: &str,
        note: Option<&VaultPath>,
        look: &component::Theme,
        cx: &App,
    ) -> Option<Context> {
        let manifest = &self.loaded.get(id)?.package.manifest;
        let store = self.store.as_ref()?.read(cx);
        let mut context = context(&manifest.permissions, note, store, look, cx);
        context.options = self.records.plugins.get(id)?.options(manifest);
        Some(context)
    }

    /// Chama o plugin, se está ligado. O que `then` faz com a resposta roda na
    /// thread dele: demorar ali só atrasa a ele.
    pub fn call<T: Send + 'static>(
        &self,
        id: &str,
        message: Message,
        context: Context,
        then: impl FnOnce(Reply) -> T + Send + 'static,
        cx: &App,
    ) -> Answered<T> {
        let (tell, told) = async_channel::bounded(1);
        if let Some(worker) = self.worker(id, cx) {
            worker.call(Call { message, context }, move |result| {
                tell.try_send(result.map(then)).ok();
            });
        }
        Answered(told)
    }

    /// Chama o plugin sem esperar nada dele.
    fn tell(&self, id: &str, message: Message, cx: &App) {
        if let Some(context) = self.context(id, None, cx.theme(), cx) {
            self.call(id, message, context, drop, cx);
        }
    }

    fn worker(&self, id: &str, cx: &App) -> Option<&Worker> {
        if !is_on(cx, &guest_id(id)) {
            return None;
        }
        let loaded = self.loaded.get(id)?;
        let folder = self.folder.as_deref()?;
        let running = loaded.running.get_or_init(|| {
            let (asks, asked) = async_channel::unbounded();
            let gate = Gate::new(
                loaded.package.manifest.permissions.clone(),
                Store::new(data_file(folder, id)),
                loaded.log.clone(),
                Box::new(Door::new(asks)),
            );
            let wasm = loaded.package.wasm.clone();
            Running {
                worker: Worker::start(wasm, Box::new(gate), Limits::default()),
                _asks: serve(id.to_owned(), asked, cx),
            }
        });
        Some(&running.worker)
    }

    /// Encerra a thread de quem foi desligado.
    fn rest(&mut self, cx: &mut gpui_kit::Context<Self>) {
        for (id, loaded) in &mut self.loaded {
            if loaded.is_running() && !is_on(cx, &guest_id(id)) {
                loaded.running.take();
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
                community.tell(&plugin, message, cx);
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
