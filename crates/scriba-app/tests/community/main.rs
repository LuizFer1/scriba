//! Os plugins da comunidade no aplicativo, com os plugins de prova de
//! `examples/plugins` compilados de verdade.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{App, Entity, TestAppContext, VisualTestContext};
use scriba_app::settings::Settings;
use scriba_community::{Failure, Origin, Package, Record, Records};
use scriba_plugin_api::{Message, Reply};
use scriba_plugin_community::{AROUND, Community, community, use_folder, use_network};
use scriba_shell::testing::{self, *};
use tempfile::TempDir;

#[path = "../../../scriba-community/tests/support/mod.rs"]
mod wasm;

mod blocks;
mod catalog;
mod check;
mod events;
mod explore;
mod loading;
mod notes;
mod options;
mod panels;
mod published;
mod tab;
mod web;

thread_local! {
    /// A pasta de configuração do teste, que `Init` não tem como receber. Vive
    /// até o fim dele: um plugin cuja pasta some deixa de funcionar.
    static CONFIG: RefCell<Option<Rc<TempDir>>> = const { RefCell::new(None) };
}

fn init(cx: &mut App, settings: Settings, dir: Option<PathBuf>) {
    scriba_app::init(cx, settings, dir);
    let config = CONFIG.with_borrow(Clone::clone).unwrap();
    use_folder(config.path().to_owned(), cx);
    // Nenhum teste sai para a internet.
    use_network(web::network, cx);
}

/// Uma pasta de configuração com os plugins de prova `ids` aceitos.
struct Config {
    dir: Rc<TempDir>,
    records: Records,
    on: BTreeMap<String, bool>,
}

impl Config {
    fn with(ids: &[&str]) -> Self {
        let mut config = Self {
            dir: Rc::new(tempfile::tempdir().unwrap()),
            records: Records {
                allowed: true,
                ..Records::default()
            },
            on: BTreeMap::new(),
        };
        for id in ids {
            write_example(id, &config.folder(id));
            config.accept(id);
        }
        config
    }

    /// Aceita o plugin escrito na pasta dele, e o liga.
    fn accept(&mut self, id: &str) {
        let folder = self.folder(id);
        let package = Package::from_folder(&folder, AROUND).unwrap();
        let record = Record::accepted(&package.manifest, Origin::Folder(folder));
        self.records.plugins.insert(id.to_owned(), record);
        self.on.insert(format!("community.{id}"), true);
    }

    fn folder(&self, id: &str) -> PathBuf {
        self.dir.path().join("dev").join(id)
    }

    fn settings(&self) -> Settings {
        self.records.save(self.dir.path()).unwrap();
        CONFIG.set(Some(self.dir.clone()));
        Settings {
            plugins: self.on.clone(),
            ..pt_br_settings()
        }
    }

    /// O aplicativo aberto em `vault`, já com os plugins lidos.
    fn open<'a>(
        &self,
        cx: &'a mut TestAppContext,
        vault: &Path,
    ) -> (Shell, &'a mut VisualTestContext) {
        let (shell, cx) = testing::open(cx, init, self.settings(), vault);
        settle(cx);
        (shell, cx)
    }
}

/// O plugin de prova `id`, compilado, em `folder`.
fn write_example(id: &str, folder: &Path) {
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/plugins");
    std::fs::create_dir_all(folder).unwrap();
    let manifest = example.join(id).join("manifest.json");
    std::fs::copy(manifest, folder.join("manifest.json")).unwrap();
    write_wasm(&format!("scriba-example-{id}"), folder);
}

fn write_wasm(package: &str, folder: &Path) {
    std::fs::write(folder.join("plugin.wasm"), wasm::wasm(package)).unwrap();
}

fn plugins(cx: &mut VisualTestContext) -> Entity<Community> {
    cx.update(|_, cx| community(cx)).unwrap()
}

/// Espera `ready`, que depende da thread de um plugin.
fn until(cx: &mut VisualTestContext, ready: impl FnMut(&mut VisualTestContext) -> bool) {
    assert!(happens(cx, ready), "não aconteceu");
}

fn happens(
    cx: &mut VisualTestContext,
    mut ready: impl FnMut(&mut VisualTestContext) -> bool,
) -> bool {
    for _ in 0..500 {
        settle(cx);
        if ready(cx) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

/// Chama o plugin direto e espera a resposta.
fn call(cx: &mut VisualTestContext, id: &str, message: Message) -> Result<Reply, Failure> {
    let community = plugins(cx);
    let answered = cx.update(|_, cx| {
        let community = community.read(cx);
        let context = community.context(id, None, cx.theme(), cx);
        community.call(id, message, context.unwrap_or_default(), |reply| reply, cx)
    });
    let answer = Rc::new(RefCell::new(None));
    let slot = answer.clone();
    cx.update(|_, cx| {
        cx.spawn(async move |_| *slot.borrow_mut() = Some(answered.wait().await))
            .detach();
    });
    until(cx, |_| answer.borrow().is_some());
    answer.take().unwrap()
}
