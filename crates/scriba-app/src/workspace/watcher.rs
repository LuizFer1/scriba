//! Vigia a pasta do vault para refletir mudanças externas (D14).

use std::path::Path;
use std::time::Duration;

use gpui_kit::{Context, Task, Window};
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher as _};

use super::Workspace;

/// O vigia de um vault ligado à janela; para quando é descartado.
pub struct Handle {
    _watcher: RecommendedWatcher,
    _task: Task<()>,
}

impl Handle {
    /// Sem vigia o aplicativo funciona, só não percebe mudanças externas.
    pub fn start(root: &Path, window: &mut Window, cx: &mut Context<Workspace>) -> Option<Self> {
        let (watcher, changes) = match watch(root) {
            Ok(started) => started,
            Err(error) => {
                eprintln!("scriba: sem vigia de arquivos: {error}");
                return None;
            }
        };
        let task = cx.spawn_in(window, async move |this, cx| {
            while changes.recv().await.is_ok() {
                // Gravações costumam vir em rajadas (temporário, renomear).
                cx.background_executor()
                    .timer(Duration::from_millis(150))
                    .await;
                while changes.try_recv().is_ok() {}
                let updated =
                    this.update_in(cx, |this, window, cx| this.refresh_from_disk(window, cx));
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

/// Avisa em `changes` sempre que algo visível muda em `root`. O vigia para
/// quando é descartado.
pub fn watch(root: &Path) -> notify::Result<(RecommendedWatcher, async_channel::Receiver<()>)> {
    // Um só aviso pendente basta: quem recebe relê o que precisar.
    let (sender, changes) = async_channel::bounded(1);
    let base = root.to_owned();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        let relevant = match event {
            Ok(event) => {
                event.need_rescan()
                    || (!matches!(event.kind, EventKind::Access(_))
                        && (event.paths.is_empty()
                            || event.paths.iter().any(|path| is_relevant(&base, path))))
            }
            Err(_) => true,
        };
        if relevant {
            let _ = sender.try_send(());
        }
    })?;
    watcher.watch(root, RecursiveMode::Recursive)?;
    Ok((watcher, changes))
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
        let (_watcher, changes) = watch(dir.path()).unwrap();
        std::fs::write(dir.path().join("a.md"), "x").unwrap();
        for _ in 0..100 {
            if changes.try_recv().is_ok() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("nenhum aviso em 5 s");
    }
}
