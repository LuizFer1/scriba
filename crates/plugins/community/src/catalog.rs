//! O catálogo no aplicativo: quando consultar, e o que muda no que está
//! instalado. Baixar e conferir fica em `scriba_community::catalog`.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::{App, AppContext as _, Context, Global, Task};
use scriba_community::catalog::Ready;
use scriba_community::records::package_dir;
use scriba_community::{Catalog, CatalogError, Entry, LoadError, Manifest, More, Origin, Source};
use scriba_core::update::PublicKey;
use scriba_shell::i18n::{t, tf};
use scriba_shell::update::{self, Http};

use crate::check::{AROUND, explain};
use crate::service::{Community, community};
use crate::{ask, notices};

/// Com um plugin do catálogo instalado, ao abrir e a cada 6 horas.
const EVERY: Duration = Duration::from_secs(6 * 60 * 60);
/// Voltar à aba antes disto não consulta de novo.
const RECENT: Duration = Duration::from_secs(5 * 60);
/// Troca o endereço do catálogo (testes com um servidor local). A assinatura
/// continua sendo exigida.
const URL_VAR: &str = "SCRIBA_CATALOG_URL";
const URL: &str = "https://github.com/LuizFer1/scriba-plugins/releases/download/catalog";
/// A chave embutida. A variável de compilação existe para os testes.
const KEY_CONFIG: &str = match option_env!("SCRIBA_CATALOG_PUBLIC_KEY") {
    Some(key) => key,
    None => include_str!("../../../../packaging/catalog-public-key.txt"),
};

type Remote = Arc<Source<Http>>;

struct Chosen(Remote);

impl Global for Chosen {}

/// Em vez do catálogo de verdade, para os testes.
pub fn use_catalog(url: String, key: PublicKey, cx: &mut App) {
    cx.set_global(Chosen(remote(url, key)));
}

fn remote(url: String, key: PublicKey) -> Remote {
    let fetch = Http::new(&url, &format!("scriba/{}", update::version()));
    Arc::new(Source {
        url,
        key,
        fetch,
        around: AROUND,
    })
}

/// O que se sabe do catálogo.
#[derive(Default)]
pub(crate) struct Shelf {
    /// Nenhum sem chave, e nas execuções de desenvolvimento.
    source: Option<Remote>,
    catalog: Option<Arc<Catalog>>,
    /// Por que a última consulta não deu certo.
    trouble: Option<CatalogError>,
    looked: Option<Instant>,
    looking: Option<Task<()>>,
    /// Os pacotes que estão sendo baixados, pelo id.
    fetching: BTreeMap<String, Task<()>>,
    /// Os README já pedidos, por id e versão.
    readmes: BTreeMap<String, Readme>,
    clock: Option<Task<()>>,
}

/// O README de um plugin publicado.
pub(crate) enum Readme {
    Getting(#[expect(dead_code, reason = "largar a tarefa a cancela")] Task<()>),
    Here(String),
    /// Por que não veio.
    Failed(String),
}

impl Shelf {
    pub(crate) fn new(cx: &App) -> Self {
        let chosen = cx.try_global::<Chosen>().map(|chosen| chosen.0.clone());
        let configured = || {
            let url = update::server(URL_VAR, URL)?;
            let key = PublicKey::from_config(KEY_CONFIG).ok()??;
            Some(remote(url, key))
        };
        Self {
            source: chosen.or_else(configured),
            ..Self::default()
        }
    }
}

/// O que se faz com um pacote que chegou.
#[derive(Clone, Copy, PartialEq)]
enum Why {
    Install,
    Update,
}

/// Pergunta se a pessoa quer instalar o plugin publicado `id`.
pub fn install_published(id: &str, cx: &mut App) {
    let Some(entry) = published(id, cx) else {
        return;
    };
    // Quem clica está dentro da atualização da janela, que a pergunta também usa.
    cx.defer(|cx| ask::install(entry.manifest, Origin::Catalog, cx));
}

fn published(id: &str, cx: &App) -> Option<Entry> {
    let catalog = community(cx)?.read(cx).catalog()?.clone();
    catalog.plugins.get(id).cloned()
}

impl Community {
    pub fn catalog(&self) -> Option<&Arc<Catalog>> {
        self.shelf.catalog.as_ref()
    }

    /// Se há um catálogo para consultar.
    pub(crate) fn has_catalog(&self) -> bool {
        self.shelf.source.is_some()
    }

    /// Por que o que se sabe do catálogo pode não ser o de agora.
    pub(crate) fn trouble(&self) -> Option<String> {
        let expired = || {
            let expired = self.catalog().is_some() && !self.installs();
            expired.then_some(&CatalogError::Expired)
        };
        self.shelf.trouble.as_ref().or_else(expired).map(trouble)
    }

    /// Se o índice ainda vale para instalar.
    pub(crate) fn installs(&self) -> bool {
        let now = jiff::Timestamp::now();
        self.catalog().is_some_and(|catalog| catalog.is_fresh(now))
    }

    pub(crate) fn readme(&self, manifest: &Manifest) -> Option<&Readme> {
        self.shelf.readmes.get(&readme_key(manifest))
    }

    /// Busca o README do plugin publicado `id`, uma vez por versão.
    pub(crate) fn get_readme(&mut self, id: &str, cx: &mut Context<Self>) {
        let entry = self.catalog().and_then(|it| it.plugins.get(id)).cloned();
        let Some((entry, source)) = entry.zip(self.shelf.source.clone()) else {
            return;
        };
        let key = readme_key(&entry.manifest);
        if !entry.has_readme() || self.shelf.readmes.contains_key(&key) {
            return;
        }
        let getting = cx.background_spawn(async move { source.readme(&entry) });
        let place = key.clone();
        let getting = cx.spawn(async move |this, cx| {
            let readme = match getting.await {
                Ok(text) => Readme::Here(text),
                Err(why) => Readme::Failed(trouble(&why)),
            };
            this.update(cx, |this, cx| {
                this.shelf.readmes.insert(place, readme);
                cx.notify();
            })
            .ok();
        });
        self.shelf.readmes.insert(key, Readme::Getting(getting));
    }

    pub fn is_looking(&self) -> bool {
        self.shelf.looking.is_some()
    }

    pub fn is_fetching(&self, id: &str) -> bool {
        self.shelf.fetching.contains_key(id)
    }

    pub(crate) fn uses_catalog(&self) -> bool {
        let mut installed = self.records.plugins.values();
        self.records.allowed && installed.any(|record| record.origin == Origin::Catalog)
    }

    /// O que a pessoa vê ao abrir a aba.
    pub(crate) fn look_if_old(&mut self, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let recent = |looked: Instant| now.duration_since(looked) < RECENT;
        if !self.shelf.looked.is_some_and(recent) {
            self.look(cx);
        }
    }

    /// Consulta o catálogo ao abrir, e de tempos em tempos, por quem tem algo
    /// dele instalado.
    pub(crate) fn keep_looking(&mut self, cx: &mut Context<Self>) {
        if self.shelf.source.is_none() {
            return;
        }
        self.shelf.clock = Some(cx.spawn(async move |this, cx| {
            loop {
                let looked = this.update(cx, |this, cx| {
                    if this.uses_catalog() {
                        this.look(cx);
                    }
                });
                if looked.is_err() {
                    return;
                }
                cx.background_executor().timer(EVERY).await;
            }
        }));
    }

    /// O último índice aceito, para saber dos bloqueios antes de carregar e sem
    /// depender da internet.
    pub(crate) fn remembered(&self) -> Option<impl FnOnce() -> Option<Catalog> + Send + use<>> {
        let (source, folder) = (self.shelf.source.clone()?, self.folder.clone()?);
        self.shelf
            .catalog
            .is_none()
            .then_some(move || source.saved(&folder))
    }

    pub(crate) fn remember(&mut self, catalog: Option<Catalog>) {
        if self.shelf.catalog.is_none() {
            self.shelf.catalog = catalog.map(Arc::new);
        }
    }

    /// Consulta o catálogo agora.
    pub fn look(&mut self, cx: &mut Context<Self>) {
        let source = self.shelf.source.clone().zip(self.folder.clone());
        let Some((source, folder)) = source.filter(|_| self.records.allowed) else {
            return;
        };
        if self.is_looking() {
            return;
        }
        let remembered = self.remembered();
        self.shelf.looking = Some(cx.spawn(async move |this, cx| {
            // O que já se sabe aparece antes da resposta.
            if let Some(remembered) = remembered {
                let saved = cx.background_spawn(async move { remembered() }).await;
                let shown = this.update(cx, |this, cx| {
                    this.remember(saved);
                    cx.notify();
                });
                if shown.is_err() {
                    return;
                }
            }
            let found = cx.background_spawn(async move { source.refresh(&folder) });
            let found = found.await;
            this.update(cx, |this, cx| {
                this.shelf.looking = None;
                this.shelf.looked = Some(cx.background_executor().now());
                match found {
                    Ok(catalog) => {
                        this.shelf.catalog = Some(Arc::new(catalog));
                        this.shelf.trouble = None;
                        // O que não veio antes pode vir agora.
                        let failed = |readme: &Readme| matches!(readme, Readme::Failed(_));
                        this.shelf.readmes.retain(|_, readme| !failed(readme));
                        this.obey(cx);
                    }
                    Err(why) => {
                        eprintln!("scriba: catálogo de plugins: {why:?}");
                        this.shelf.trouble = Some(why);
                    }
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// Por que a versão instalada de `id` foi bloqueada, se foi.
    pub(crate) fn blocked(&self, id: &str) -> Option<LoadError> {
        let record = self.records.plugins.get(id)?;
        let from_catalog = record.origin == Origin::Catalog;
        let catalog = self.catalog().filter(|_| from_catalog)?;
        let why = catalog.blocked(id, &record.version)?;
        Some(LoadError::Blocked(why.clone()))
    }

    /// A versão publicada que espera a pessoa aceitar mais permissões.
    pub fn waiting(&self, id: &str) -> Option<&Manifest> {
        let record = self.records.plugins.get(id)?;
        let manifest = self.newer(id)?;
        (record.not_accepted(manifest) != More::default()).then_some(manifest)
    }

    /// A versão publicada, se serve no lugar da instalada.
    fn newer(&self, id: &str) -> Option<&Manifest> {
        let record = self.records.plugins.get(id)?;
        if record.origin != Origin::Catalog {
            return None;
        }
        let catalog = self.catalog()?;
        let manifest = &catalog.plugins.get(id)?.manifest;
        // O pacote que sumiu ou se estragou no disco volta na mesma versão.
        let broken = matches!(
            self.refused.get(id).map(AsRef::as_ref),
            Some(LoadError::Package(_))
        );
        let serves =
            manifest.version > record.version || broken && manifest.version == record.version;
        let blocked = catalog.blocked(id, &manifest.version).is_some();
        (serves && !blocked).then_some(manifest)
    }

    /// Faz valer o índice que chegou: bloqueia, libera e atualiza.
    fn obey(&mut self, cx: &mut Context<Self>) {
        // A pessoa pode ter desligado tudo durante a consulta.
        if !self.records.allowed {
            return;
        }
        let ids: Vec<String> = self.records.plugins.keys().cloned().collect();
        for id in ids {
            let was_blocked = matches!(self.refused(&id), Some(LoadError::Blocked(_)));
            match self.blocked(&id) {
                Some(why) if !was_blocked => self.block(&id, why, cx),
                None if was_blocked => self.read(&id, cx),
                _ => {}
            }
            let accepted = self.waiting(&id).is_none();
            if accepted && self.newer(&id).is_some() {
                self.fetch(&id, Why::Update, cx);
            }
        }
    }

    fn block(&mut self, id: &str, why: LoadError, cx: &mut Context<Self>) {
        let name = self.name(id);
        let version = self.records.plugins.get(id);
        let version = version.map(|record| record.version.clone());
        self.refuse(id, why, cx);
        if let Some(version) = version {
            let id = id.to_owned();
            cx.defer(move |cx| notices::blocked(&id, &name, &version, cx));
        }
    }

    /// Baixa e instala o que a pessoa acabou de aceitar.
    pub(crate) fn install_from_catalog(&mut self, manifest: &Manifest, cx: &mut Context<Self>) {
        let entry = self.catalog().and_then(|it| it.plugins.get(&manifest.id));
        // O índice mudou enquanto a pergunta estava na tela.
        if entry.is_none_or(|entry| entry.manifest != *manifest) {
            self.failed(&manifest.id, &CatalogError::Altered, Why::Install, cx);
            return;
        }
        self.fetch(&manifest.id, Why::Install, cx);
    }

    /// Baixa a versão que a pessoa aceitou, com as permissões a mais.
    pub(crate) fn update_from_catalog(&mut self, manifest: &Manifest, cx: &mut Context<Self>) {
        if self.waiting(&manifest.id) == Some(manifest) {
            self.fetch(&manifest.id, Why::Update, cx);
        }
    }

    fn fetch(&mut self, id: &str, why: Why, cx: &mut Context<Self>) {
        let known = self.shelf.source.clone().zip(self.catalog().cloned());
        let Some(((source, catalog), folder)) = known.zip(self.folder.clone()) else {
            return;
        };
        if self.is_fetching(id) {
            return;
        }
        let (id, name) = (id.to_owned(), id.to_owned());
        let getting =
            cx.background_spawn(async move { download(&source, &catalog, &name, folder) });
        let plugin = id.clone();
        let fetching = cx.spawn(async move |this, cx| {
            let ready = getting.await;
            this.update(cx, |this, cx| {
                this.shelf.fetching.remove(&plugin);
                match ready {
                    Ok(ready) => this.settle(&ready.package.manifest, why, cx),
                    Err(error) => this.failed(&plugin, &error, why, cx),
                }
                cx.notify();
            })
            .ok();
        });
        self.shelf.fetching.insert(id, fetching);
        cx.notify();
    }

    /// O pacote já está no disco: agora o registro passa a apontar para ele.
    fn settle(&mut self, manifest: &Manifest, why: Why, cx: &mut Context<Self>) {
        if why == Why::Install {
            self.install(manifest, Origin::Catalog, cx);
        } else {
            // Pode ter sido desinstalado enquanto baixava.
            let record = self.records.plugins.get(&manifest.id);
            if record.is_none_or(|record| record.origin != Origin::Catalog) {
                if let Some(folder) = &self.folder {
                    std::fs::remove_dir_all(package_dir(folder, &manifest.id)).ok();
                }
                return;
            }
            self.permit(manifest, cx);
        }
    }

    fn failed(&mut self, id: &str, error: &CatalogError, why: Why, cx: &mut Context<Self>) {
        let text = trouble(error);
        eprintln!("scriba: {id}: {error:?}");
        if why == Why::Update {
            self.log(id).problem(&text);
            return;
        }
        let (id, name) = (id.to_owned(), self.name(id));
        cx.defer(move |cx| notices::not_from_catalog(&id, &name, text, cx));
    }
}

fn readme_key(manifest: &Manifest) -> String {
    format!("{}-{}", manifest.id, manifest.version)
}

/// Por que o catálogo não atendeu.
pub(crate) fn trouble(why: &CatalogError) -> String {
    let key = match why {
        CatalogError::Offline(_) => "community.catalog.offline",
        CatalogError::Status(_) | CatalogError::NotFound => "community.catalog.no_answer",
        CatalogError::Signature => "community.catalog.signature",
        CatalogError::Unread(_) => "community.catalog.unread",
        CatalogError::Older => "community.catalog.older",
        CatalogError::Expired => "community.catalog.expired",
        CatalogError::Blocked => "community.refused.blocked",
        CatalogError::Altered => "community.catalog.altered",
        CatalogError::Package(error) => return explain(error),
        CatalogError::Io(error) => {
            let error = error.to_string();
            return tf("community.catalog.disk", &[("error", &error)]).to_string();
        }
    };
    t(key).to_string()
}

fn download(
    source: &Source<Http>,
    catalog: &Catalog,
    id: &str,
    folder: PathBuf,
) -> Result<Ready, CatalogError> {
    let ready = source.download(catalog, id, jiff::Timestamp::now())?;
    ready.keep(&folder).map_err(CatalogError::Io)?;
    Ok(ready)
}
