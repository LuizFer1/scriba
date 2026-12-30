//! Vigia alguns arquivos de uma pasta, sem descer nas subpastas.

use std::path::Path;
use std::time::Duration;

use gpui_kit::AsyncApp;
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher as _};

/// Espera curta para juntar a rajada de eventos de uma gravação.
const SETTLE: Duration = Duration::from_millis(100);

/// Para de vigiar quando é descartado.
pub struct Changes {
    signals: async_channel::Receiver<()>,
    _watcher: RecommendedWatcher,
}

/// Vigia em `dir` os arquivos de nome `names`.
pub fn files(dir: &Path, names: &'static [&'static str]) -> notify::Result<Changes> {
    let named = move |path: &Path| {
        let name = path.file_name();
        name.is_some_and(|name| names.iter().any(|one| name == *one))
    };
    let (sender, signals) = async_channel::bounded(1);
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        let relevant = match event {
            Ok(event) => {
                !matches!(event.kind, EventKind::Access(_))
                    && (event.need_rescan() || event.paths.iter().any(|path| named(path)))
            }
            Err(_) => true,
        };
        if relevant {
            let _ = sender.try_send(());
        }
    })?;
    watcher.watch(dir, RecursiveMode::NonRecursive)?;
    Ok(Changes {
        signals,
        _watcher: watcher,
    })
}

impl Changes {
    /// Espera a próxima mudança, e que ela acabe; falso se não há mais vigia.
    pub async fn next(&self, cx: &AsyncApp) -> bool {
        if self.signals.recv().await.is_err() {
            return false;
        }
        // Reinicia a espera a cada evento novo, até haver uma pausa.
        loop {
            cx.background_executor().timer(SETTLE).await;
            if self.signals.try_recv().is_err() {
                return true;
            }
            while self.signals.try_recv().is_ok() {}
        }
    }
}
