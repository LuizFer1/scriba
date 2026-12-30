//! O que está instalado: ler, ler de novo, instalar de uma pasta, aceitar mais
//! permissões e desinstalar.

use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui_kit::{App, AppContext as _, AsyncApp, Context, PathPromptOptions};
use scriba_community::package::NAMES;
use scriba_community::records::{data_file, package_dir};
use scriba_community::{LoadError, Log, Manifest, Origin, Package, PackageError, Record};
use scriba_shell::guests;
use scriba_shell::i18n::{language, t, tf};
use scriba_shell::plugins::{turn_off, turn_on};
use scriba_shell::views::host;
use scriba_shell::watch;

use crate::ask;
use crate::check::{AROUND, explain};
use crate::service::{Community, Loaded, community, guest, guest_id};

impl Community {
    /// Libera ou não os plugins da comunidade. Sem a liberação, nada carrega,
    /// e o que está instalado espera.
    pub fn allow(&mut self, allowed: bool, cx: &mut Context<Self>) {
        self.records.allowed = allowed;
        self.save();
        self.load(cx);
    }

    /// Lê de novo tudo o que está instalado.
    pub fn load(&mut self, cx: &mut Context<Self>) {
        for (id, _) in std::mem::take(&mut self.loaded) {
            guests::leave(cx, &guest_id(&id));
        }
        self.refused.clear();
        self.reading.clear();
        self.watches.clear();
        cx.notify();
        if !self.records.allowed {
            return;
        }
        // Do catálogo, só depois de saber o que ele bloqueou.
        let remembered = self.uses_catalog().then(|| self.remembered()).flatten();
        let Some(remembered) = remembered else {
            self.read_all(cx);
            return;
        };
        let remembering = cx.spawn(async move |this, cx| {
            let saved = cx.background_spawn(async move { remembered() }).await;
            this.update(cx, |this, cx| {
                this.remember(saved);
                this.read_all(cx);
            })
            .ok();
        });
        self.remembering = Some(remembering);
    }

    fn read_all(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<_> = self.records.plugins.keys().cloned().collect();
        for id in ids {
            self.read(&id, cx);
        }
    }

    /// Lê o plugin de onde ele está. O que está carregado continua até o novo
    /// chegar.
    pub(crate) fn read(&mut self, id: &str, cx: &mut Context<Self>) {
        let record = self.records.plugins.get(id).cloned();
        let (Some(record), Some(folder)) = (record, self.folder.clone()) else {
            return;
        };
        if !self.records.allowed {
            return;
        }
        if let Some(why) = self.blocked(id) {
            self.refuse(id, why, cx);
            return;
        }
        let (id, name) = (id.to_owned(), id.to_owned());
        let opening = cx.background_spawn(async move {
            let started = Instant::now();
            let package = record.open(&name, &folder, AROUND);
            (package, started.elapsed())
        });
        let plugin = id.clone();
        let reading = cx.spawn(async move |this, cx| {
            let (package, took) = opening.await;
            this.update(cx, |this, cx| this.receive(plugin, package, took, cx))
                .ok();
        });
        self.reading.insert(id, reading);
    }

    fn receive(
        &mut self,
        id: String,
        package: Result<Package, LoadError>,
        took: Duration,
        cx: &mut Context<Self>,
    ) {
        let log = self.logs.entry(id.clone()).or_default().clone();
        let again = self.refused.remove(&id).is_some() | self.loaded.remove(&id).is_some();
        match package {
            Ok(package) => {
                tell_loaded(&log, &package.manifest, again, took);
                guests::join(cx, guest(&package));
                self.loaded.insert(id.clone(), Loaded::new(package, log));
                self.sync(cx);
            }
            Err(why) => self.refuse(&id, why, cx),
        }
        self.watch(&id, cx);
        cx.notify();
    }

    /// O plugin não carrega, ou para, por causa de `why`.
    pub(crate) fn refuse(&mut self, id: &str, why: LoadError, cx: &mut Context<Self>) {
        self.reading.remove(id);
        // Sem ele, a thread do plugin para no meio do que estiver fazendo.
        self.loaded.remove(id);
        let log = self.logs.entry(id.to_owned()).or_default();
        log.problem(&reason(&why));
        guests::leave(cx, &guest_id(id));
        self.refused.insert(id.to_owned(), Rc::new(why));
        cx.notify();
    }

    /// Lê de novo, sozinho, quando um arquivo muda na pasta de quem escreve o
    /// plugin.
    fn watch(&mut self, id: &str, cx: &mut Context<Self>) {
        let record = self.records.plugins.get(id);
        let Some(Origin::Folder(folder)) = record.map(|record| &record.origin) else {
            return;
        };
        if self.watches.contains_key(id) {
            return;
        }
        // Uma pasta que sumiu não se vigia: "Recarregar" tenta de novo.
        let Ok(changes) = watch::files(folder, NAMES) else {
            return;
        };
        let plugin = id.to_owned();
        let watching = cx.spawn(async move |this, cx: &mut AsyncApp| {
            while changes.next(cx).await {
                if this.update(cx, |this, cx| this.read(&plugin, cx)).is_err() {
                    return;
                }
            }
        });
        self.watches.insert(id.to_owned(), watching);
    }

    /// Instala o que a pessoa acabou de aceitar, já ligado. No lugar do mesmo
    /// plugin, as opções dela continuam.
    pub(crate) fn install(&mut self, manifest: &Manifest, origin: Origin, cx: &mut Context<Self>) {
        let mut record = Record::accepted(manifest, origin);
        let id = &manifest.id;
        if let Some(before) = self.records.plugins.remove(id) {
            record.options = before.options;
        }
        self.records.plugins.insert(id.clone(), record);
        self.save_and_clean(id);
        self.watches.remove(id);
        turn_on(cx, &guest_id(id));
        self.read(id, cx);
    }

    /// Aceita o que a versão de agora pede.
    pub(crate) fn permit(&mut self, manifest: &Manifest, cx: &mut Context<Self>) {
        if let Some(record) = self.records.plugins.get_mut(&manifest.id) {
            record.permissions.clone_from(&manifest.permissions);
            record.blocks = manifest.contributes.blocks.iter().cloned().collect();
            record.version = manifest.version.clone();
            record.name = manifest.name.clone();
            self.save_and_clean(&manifest.id);
            self.read(&manifest.id, cx);
        }
    }

    /// Os pacotes das outras versões só saem quando o disco já não aponta para
    /// eles.
    fn save_and_clean(&self, id: &str) {
        let record = self.records.plugins.get(id);
        if self.save()
            && let (Some(record), Some(folder)) = (record, &self.folder)
        {
            record.clean(id, folder);
        }
    }

    /// Tira o plugin, o que ele guardava e as opções dele. A pasta de quem o
    /// escreve não é do Scriba e fica como está.
    pub fn uninstall(&mut self, id: &str, cx: &mut Context<Self>) {
        self.reading.remove(id);
        self.watches.remove(id);
        self.loaded.remove(id);
        self.refused.remove(id);
        self.logs.remove(id);
        self.records.plugins.remove(id);
        self.save();
        turn_off(cx, &guest_id(id));
        guests::leave(cx, &guest_id(id));
        if let Some(folder) = &self.folder {
            std::fs::remove_file(data_file(folder, id)).ok();
            std::fs::remove_dir_all(package_dir(folder, id)).ok();
        }
        cx.notify();
    }
}

fn tell_loaded(log: &Log, manifest: &Manifest, again: bool, took: Duration) {
    let key = if again {
        "community.log.reloaded"
    } else {
        "community.log.loaded"
    };
    let took = took.as_millis().to_string();
    log.write(&tf(key, &[("time", &took)]));
    for command in &manifest.contributes.commands {
        log.write(&tf("community.log.command", &[("id", &command.id)]));
    }
}

/// Por que um plugin instalado não carrega.
pub(crate) fn reason(why: &LoadError) -> String {
    match why {
        LoadError::Package(error) => explain(error),
        LoadError::OtherPlugin(id) => tf("community.refused.other", &[("id", id)]).to_string(),
        LoadError::OtherVersion(version) => {
            let version = version.to_string();
            tf("community.refused.version", &[("version", &version)]).to_string()
        }
        LoadError::Asks(_) => t("community.refused.asks").to_string(),
        LoadError::Blocked(why) => match why.get(language().code()) {
            "" => t("community.refused.blocked").to_string(),
            why => tf("community.refused.blocked_for", &[("why", why)]).to_string(),
        },
    }
}

/// Pede uma pasta ao sistema e instala o plugin dela.
pub(crate) fn pick_folder(cx: &mut App) {
    let paths = cx.prompt_for_paths(PathPromptOptions {
        files: false,
        directories: true,
        multiple: false,
        prompt: Some(t("community.install.pick")),
    });
    cx.spawn(async move |cx| {
        if let Ok(Ok(Some(paths))) = paths.await
            && let Some(folder) = paths.into_iter().next()
        {
            cx.update(|cx| install_from(folder, cx));
        }
    })
    .detach();
}

/// Lê e experimenta o plugin da pasta, e pergunta se a pessoa quer instalá-lo.
pub fn install_from(folder: PathBuf, cx: &mut App) {
    let from = folder.clone();
    let read = move || {
        let package = Package::from_folder(&from, AROUND)?;
        package.try_out()?;
        Ok(package)
    };
    then_ask(read, cx, move |package, cx| {
        ask::install(package.manifest, Origin::Folder(folder), cx);
    });
}

/// Mostra o que a versão de agora pede além do que a pessoa já aceitou.
pub(crate) fn review(id: &str, cx: &mut App) {
    let Some(community) = community(cx) else {
        return;
    };
    let community = community.read(cx);
    match community.records().plugins.get(id).map(|it| &it.origin) {
        Some(Origin::Folder(folder)) => {
            let folder = folder.clone();
            let read = move || Package::from_folder(&folder, AROUND);
            then_ask(read, cx, |package, cx| ask::more(package.manifest, cx));
        }
        Some(Origin::Catalog) => {
            if let Some(manifest) = community.waiting(id).cloned() {
                // O clique ainda está atualizando a janela da pergunta.
                cx.defer(|cx| ask::more(manifest, cx));
            }
        }
        None => {}
    }
}

/// Lê um pacote fora da interface; se não serve, diz por quê.
fn then_ask(
    read: impl FnOnce() -> Result<Package, PackageError> + Send + 'static,
    cx: &mut App,
    ask: impl FnOnce(Package, &mut App) + 'static,
) {
    let read = cx.background_spawn(async move { read() });
    cx.spawn(async move |cx| {
        let package = read.await;
        cx.update(|cx| match package {
            Ok(package) => ask(package, cx),
            Err(error) => {
                host::with_workspace(cx, |_, window, cx| {
                    ask::not_installed(explain(&error).into(), window, cx);
                });
            }
        });
    })
    .detach();
}
