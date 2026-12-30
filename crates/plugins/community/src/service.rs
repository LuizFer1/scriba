//! Os plugins da comunidade no app: lê os instalados ao abrir, entrega cada um
//! ao shell e faz as chamadas, cada plugin na sua thread.

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use gpui_kit::component::{self, ActiveTheme as _};
use gpui_kit::{App, AppContext as _, Entity, Global, Task};
use scriba_community::records::data_file;
use scriba_community::{
    Failure, Fetch, Gate, Limits, LoadError, Log, Net, Package, Record, Records, Store, Worker,
};
use scriba_core::vault::VaultPath;
use scriba_plugin_api::{Call, Context, Message, Reply};
use scriba_shell::app::{self, AppState};
use scriba_shell::guests::{self, Guest, GuestCommand, GuestView, Run, Words};
use scriba_shell::i18n::language;
use scriba_shell::plugins::{Registrar, is_on, turn_off};
use scriba_shell::views::host;
use scriba_shell::views::runtime::{Service, register_service};
use scriba_shell::workspace::index::VaultIndex;
use scriba_shell::workspace::store::VaultStore;
use serde_json::Value;

use crate::check::AROUND;
use crate::context::context;
use crate::icon::icon;
use crate::notes::{Door, serve};
use crate::status::Line;
use crate::undo::Batch;
use crate::{blocks, events, notices, options, panel, status};

/// O que um plugin da comunidade tem na frente do id, para nunca se passar por
/// um do Scriba.
pub(crate) const PREFIX: &str = "community.";
/// Tantas falhas seguidas desligam o plugin.
const FAILURES: u32 = 3;

/// Os plugins instalados e o que cada um está fazendo.
pub struct Community {
    /// A pasta de configuração; nenhuma nos testes que não a pedem.
    folder: Option<PathBuf>,
    records: Records,
    pub(crate) loaded: BTreeMap<String, Loaded>,
    /// Os que não carregaram.
    refused: BTreeMap<String, Rc<LoadError>>,
    pub(crate) store: Option<Entity<VaultStore>>,
    index: Option<Entity<VaultIndex>>,
    loading: Option<Task<()>>,
    /// O que cada plugin mudou, à espera de um "Desfazer".
    pub(crate) changes: BTreeMap<String, Batch>,
    /// Quem está gravando agora é um plugin, ou o "Desfazer" de um.
    pub(crate) writing: bool,
    /// Recebe o id de quem falhou demais.
    broken: async_channel::Sender<String>,
}

pub struct Loaded {
    pub package: Rc<Package>,
    pub log: Log,
    /// Só existe com o plugin ligado, a partir da primeira chamada.
    running: OnceCell<Running>,
    /// Quantas vezes ele pediu para ser desenhado de novo.
    refreshed: u64,
    pub(crate) status: Line,
    /// As notas gravadas de que ele ainda não soube.
    pub(crate) saved: BTreeSet<VaultPath>,
    /// Se alguém já está contando a ele.
    pub(crate) telling: bool,
}

struct Running {
    worker: Worker,
    health: Arc<Health>,
    /// Responde aos pedidos dele. Sai junto: nenhum pedido fica para depois.
    _asks: Task<()>,
}

/// Conta as falhas de um plugin e as deixa no registro dele. Anda na thread do
/// plugin.
struct Health {
    id: String,
    log: Log,
    in_a_row: AtomicU32,
    broken: async_channel::Sender<String>,
}

impl Health {
    fn note(&self, result: &Result<Reply, Failure>) {
        match result {
            Ok(reply) => {
                self.in_a_row.store(0, Ordering::Relaxed);
                if let Some(why) = &reply.error {
                    self.log.write(why);
                }
            }
            // Fomos nós que o paramos.
            Err(Failure::Stopped) => {}
            Err(failure) => {
                self.log.write(&failure.to_string());
                if self.in_a_row.fetch_add(1, Ordering::Relaxed) + 1 == FAILURES {
                    self.broken.try_send(self.id.clone()).ok();
                }
            }
        }
    }
}

struct Installed(Entity<Community>);

impl Global for Installed {}

/// Em vez da pasta de configuração, para os testes.
struct Folder(PathBuf);

impl Global for Folder {}

pub fn use_folder(folder: PathBuf, cx: &mut App) {
    cx.set_global(Folder(folder));
}

/// Em vez da internet, para os testes.
struct Network(fn() -> Box<dyn Fetch>);

impl Global for Network {}

pub fn use_network(network: fn() -> Box<dyn Fetch>, cx: &mut App) {
    cx.set_global(Network(network));
}

pub fn community(cx: &App) -> Option<Entity<Community>> {
    Some(cx.try_global::<Installed>()?.0.clone())
}

pub fn register(cx: &mut Registrar) {
    let service = Service {
        start,
        vault_changed,
        saved: events::saved,
        quit: |cx| {
            change(cx, |community, _| community.loaded.clear());
        },
        ..Service::IDLE
    };
    register_service(cx, service);
    blocks::register(cx);
    status::register(cx);
    options::register(cx);
}

/// Muda o que há aqui; nada, se o serviço ainda não subiu.
pub(crate) fn change<R>(
    cx: &mut App,
    change: impl FnOnce(&mut Community, &mut gpui_kit::Context<Community>) -> R,
) -> Option<R> {
    let community = community(cx)?;
    Some(community.update(cx, change))
}

/// Roda `write` sem que as gravações dele cheguem aos plugins.
pub(crate) fn quietly<R>(cx: &mut App, write: impl FnOnce(&mut App) -> R) -> R {
    change(cx, |community, _| community.writing = true);
    let result = write(cx);
    // O aviso de cada gravação também fica para depois, e entrou na fila antes.
    cx.defer(|cx| {
        change(cx, |community, _| community.writing = false);
    });
    result
}

fn start(cx: &mut App) {
    let set = cx.try_global::<Folder>().map(|folder| folder.0.clone());
    let folder = set.or_else(|| app::config_folder(cx));
    let workspace = host::workspace(cx).and_then(|workspace| workspace.upgrade());
    let store = workspace.as_ref();
    let store = store.map(|workspace| workspace.read(cx).store().clone());
    let index = workspace.map(|workspace| workspace.read(cx).index().clone());
    let (broken, failing) = async_channel::unbounded::<String>();
    let community = cx.new(|cx| {
        cx.observe_global::<AppState>(Community::sync).detach();
        cx.spawn(async move |_, cx| {
            while let Ok(id) = failing.recv().await {
                cx.update(|cx| {
                    turn_off(cx, &guest_id(&id));
                    notices::turned_off(&id, cx);
                });
            }
        })
        .detach();
        Community {
            records: folder.as_deref().map(Records::load).unwrap_or_default(),
            folder,
            loaded: BTreeMap::new(),
            refused: BTreeMap::new(),
            store,
            index,
            loading: None,
            changes: BTreeMap::new(),
            writing: false,
            broken,
        }
    });
    cx.set_global(Installed(community.clone()));
    community.update(cx, |community, cx| community.load(cx));
}

fn vault_changed(_: Option<&Path>, cx: &mut App) {
    change(cx, |community, cx| {
        // Uma memória nova: o que ele fazia era do vault de antes.
        for loaded in community.loaded.values_mut() {
            loaded.running.take();
            loaded.saved.clear();
        }
        community.sync(cx);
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
                    refreshed: 0,
                    status: Line::default(),
                    saved: BTreeSet::new(),
                    telling: false,
                };
                self.loaded.insert(id, loaded);
                self.sync(cx);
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

    /// Guarda a escolha da pessoa; a que é igual ao padrão não precisa, e segue
    /// o de uma versão nova.
    pub(crate) fn set_option(
        &mut self,
        id: &str,
        option: &str,
        value: Value,
        cx: &mut gpui_kit::Context<Self>,
    ) {
        let options = self.loaded.get(id).into_iter();
        let mut options = options.flat_map(|it| &it.package.manifest.contributes.options);
        let Some(spec) = options.find(|spec| spec.id == option && spec.accepts(&value)) else {
            return;
        };
        let Some(record) = self.records.plugins.get_mut(id) else {
            return;
        };
        if value == spec.default {
            record.options.remove(option);
        } else {
            record.options.insert(option.to_owned(), value);
        }
        self.save();
        cx.notify();
        // A página de opções não sabe deste serviço.
        cx.refresh_windows();
    }

    fn save(&self) {
        if let Some(folder) = &self.folder
            && let Err(error) = self.records.save(folder)
        {
            eprintln!("scriba: não foi possível gravar os plugins da comunidade: {error}");
        }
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
        if let Some(Running { worker, health, .. }) = self.running(id, cx) {
            let health = health.clone();
            worker.call(Call::new(message, context), move |result| {
                health.note(&result);
                tell.try_send(result.map(then)).ok();
            });
        }
        Answered(told)
    }

    /// Chama o plugin com o que há agora em volta dele.
    pub(crate) fn tell(&self, id: &str, message: Message, cx: &App) -> Option<Answered<Reply>> {
        let context = self.context(id, None, cx.theme(), cx)?;
        Some(self.call(id, message, context, |reply| reply, cx))
    }

    /// O plugin pediu para ser desenhado de novo.
    pub(crate) fn refresh(&mut self, id: &str, cx: &mut gpui_kit::Context<Self>) {
        if let Some(loaded) = self.loaded.get_mut(id) {
            loaded.refreshed += 1;
            cx.notify();
        }
    }

    pub(crate) fn refreshed(&self, id: &str) -> u64 {
        self.loaded.get(id).map_or(0, |loaded| loaded.refreshed)
    }

    /// Muda com as notas, para quem pode lê-las; para os outros é sempre 0.
    pub(crate) fn notes_revision(&self, id: &str, cx: &App) -> u64 {
        let loaded = self.loaded.get(id);
        let reads = loaded.is_some_and(|loaded| loaded.package.manifest.reads_notes());
        let index = self.index.as_ref().filter(|_| reads);
        index.map_or(0, |index| index.read(cx).revision())
    }

    fn running(&self, id: &str, cx: &App) -> Option<&Running> {
        if !is_on(cx, &guest_id(id)) {
            return None;
        }
        let loaded = self.loaded.get(id)?;
        let folder = self.folder.as_deref()?;
        Some(loaded.running.get_or_init(|| {
            let (asks, asked) = async_channel::unbounded();
            let web = match cx.try_global::<Network>() {
                Some(network) => network.0(),
                None => Box::new(Net::new()),
            };
            let gate = Gate::new(
                loaded.package.manifest.permissions.clone(),
                Store::new(data_file(folder, id)),
                loaded.log.clone(),
                web,
                Box::new(Door::new(asks)),
            );
            let wasm = loaded.package.wasm.clone();
            Running {
                worker: Worker::start(wasm, Box::new(gate), Limits::default()),
                _asks: serve(id.to_owned(), asked, cx),
                health: Arc::new(Health {
                    id: id.to_owned(),
                    log: loaded.log.clone(),
                    in_a_row: AtomicU32::new(0),
                    broken: self.broken.clone(),
                }),
            }
        }))
    }

    /// Encerra quem foi desligado e inicia quem foi ligado.
    fn sync(&mut self, cx: &mut gpui_kit::Context<Self>) {
        let mut starting = Vec::new();
        for (id, loaded) in &mut self.loaded {
            match (is_on(cx, &guest_id(id)), loaded.is_running()) {
                (false, true) => {
                    loaded.running.take();
                    loaded.status = Line::default();
                }
                (true, false) => starting.push(id.clone()),
                _ => {}
            }
        }
        for id in starting {
            self.tell(&id, Message::Start, cx);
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
        let run: Run = Rc::new(move |_, _, cx| events::command(plugin.clone(), id.clone(), cx));
        GuestCommand {
            id: command.id.clone(),
            title: words(&command.title),
            keys: command.keys.clone(),
            run,
        }
    });
    let views = manifest.contributes.panels.iter().map(|spec| GuestView {
        id: spec.id.clone(),
        title: words(&spec.title),
        icon: icon(&manifest.icon),
        placement: panel::placement(spec.place),
        build: panel::build,
    });
    Guest {
        id: guest_id(&manifest.id),
        title: words(&manifest.name),
        commands: commands.collect(),
        views: views.collect(),
    }
}
