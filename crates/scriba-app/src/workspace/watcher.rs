//! Vigia a pasta do vault para refletir mudanças externas (D14).

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui_kit::{Context, Task, Window};
use notify::event::ModifyKind;
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher as _};
use scriba_core::vault::VaultPath;

use super::Workspace;
use super::index::Scope;
use super::panels::VaultMode;

/// O que mudou desde o último aviso lido.
#[derive(Debug, Default)]
pub struct Changes {
    paths: HashSet<PathBuf>,
    /// O sistema perdeu eventos: é preciso olhar tudo.
    rescan: bool,
}

impl Changes {
    /// Esvazia o acumulado, na forma que o índice entende.
    fn take(&mut self, root: &Path) -> Scope {
        let rescan = std::mem::take(&mut self.rescan);
        let paths: Option<HashSet<VaultPath>> = std::mem::take(&mut self.paths)
            .iter()
            .map(|path| {
                let parts: Option<Vec<&str>> = path
                    .strip_prefix(root)
                    .ok()?
                    .components()
                    .map(|part| part.as_os_str().to_str())
                    .collect();
                VaultPath::new(&parts?.join("/")).ok()
            })
            .collect();
        match paths {
            Some(paths) if !rescan => Scope::Paths(paths),
            _ => Scope::All,
        }
    }
}

/// O vigia de um vault ligado à janela; para quando é descartado.
pub struct Handle {
    _watcher: RecommendedWatcher,
    _task: Task<()>,
}

impl Handle {
    /// Sem vigia o aplicativo funciona, só não percebe mudanças externas.
    pub fn start(
        root: &Path,
        mode: VaultMode,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> Option<Self> {
        let (watcher, signals, changes) = match watch(root, mode) {
            Ok(started) => started,
            Err(error) => {
                eprintln!("scriba: sem vigia de arquivos: {error}");
                return None;
            }
        };
        let root = root.to_owned();
        let task = cx.spawn_in(window, async move |this, cx| {
            while signals.recv().await.is_ok() {
                // Gravações costumam vir em rajadas (temporário, renomear).
                cx.background_executor()
                    .timer(Duration::from_millis(150))
                    .await;
                while signals.try_recv().is_ok() {}
                let scope = match changes.lock() {
                    Ok(mut changes) => changes.take(&root),
                    Err(_) => Scope::All,
                };
                let updated =
                    this.update_in(cx, |this, window, cx| this.disk_changed(scope, window, cx));
                if updated.is_err() {
                    break;
                }
            }
        });
        Some(Self {
            _watcher: watcher,
            _task: task,
        })
    }
}

/// Se a mudança em `path` interessa: o que é oculto (`.obsidian`, `.scriba`,
/// temporários) não aparece no aplicativo.
fn is_relevant(root: &Path, path: &Path) -> bool {
    path.strip_prefix(root).map_or(true, |relative| {
        !relative
            .components()
            .any(|part| part.as_os_str().to_string_lossy().starts_with('.'))
    })
}

type Watch = (
    RecommendedWatcher,
    async_channel::Receiver<()>,
    Arc<Mutex<Changes>>,
);

/// Avisa no canal sempre que algo visível muda em `root` e junta o quê em
/// [`Changes`]. O vigia para quando é descartado.
pub fn watch(root: &Path, mode: VaultMode) -> notify::Result<Watch> {
    // Um só aviso pendente basta: o detalhe fica acumulado à parte.
    let (sender, signals) = async_channel::bounded(1);
    let changes: Arc<Mutex<Changes>> = Arc::default();
    let collected = changes.clone();
    let base = root.to_owned();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        let Ok(mut changes) = collected.lock() else {
            return;
        };
        let relevant = match event {
            Ok(event) if matches!(event.kind, EventKind::Access(_)) => false,
            Ok(event) => {
                let rescan = event.need_rescan() || event.paths.is_empty();
                changes.rescan |= rescan;
                // Uma pasta "modificada" só quer dizer que algo dentro dela
                // mudou, e isso é avisado à parte.
                let own_change = matches!(event.kind, EventKind::Modify(kind) if !matches!(kind, ModifyKind::Name(_)));
                let mut relevant = rescan;
                for path in event.paths {
                    if is_relevant(&base, &path) && !(own_change && path.is_dir()) {
                        changes.paths.insert(path);
                        relevant = true;
                    }
                }
                relevant
            }
            Err(_) => {
                changes.rescan = true;
                true
            }
        };
        drop(changes);
        if relevant {
            let _ = sender.try_send(());
        }
    })?;
    let recursion = match mode {
        VaultMode::Normal => RecursiveMode::Recursive,
        VaultMode::Standalone => RecursiveMode::NonRecursive,
    };
    watcher.watch(root, recursion)?;
    Ok((watcher, signals, changes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_files_below_the_root_are_not_relevant() {
        let root = Path::new("/casa/.notas/v");
        assert!(is_relevant(root, &root.join("a.md")));
        assert!(!is_relevant(root, &root.join(".obsidian").join("app.json")));
        assert!(!is_relevant(root, &root.join("p").join(".scriba-1-0.tmp")));
        assert!(is_relevant(root, Path::new("/outro/a.md")));
    }

    #[test]
    fn an_external_write_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        let (_watcher, signals, changes) = watch(dir.path(), VaultMode::Normal).unwrap();
        std::fs::write(dir.path().join("a.md"), "x").unwrap();
        for _ in 0..100 {
            if signals.try_recv().is_ok() {
                let scope = changes.lock().unwrap().take(dir.path());
                assert!(
                    matches!(&scope, Scope::Paths(paths) if paths.iter().any(|p| p.name() == "a.md")),
                    "{scope:?}"
                );
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("nenhum aviso em 5 s");
    }
}
