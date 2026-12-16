//! Vigia o `theme.json` na pasta de configuração e reaplica as cores ao salvar.

use std::path::Path;
use std::time::Duration;

use gpui_kit::App;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::notification::Notification;
use notify::{EventKind, RecursiveMode, Watcher as _};

use super::tokens::FILE_NAME;
use crate::app;

/// Espera curta para juntar a rajada de eventos de uma gravação.
const SETTLE: Duration = Duration::from_millis(100);

/// Começa a vigiar `dir` (sem descer nas subpastas); só o `theme.json` conta, pois
/// o `settings.json` é regravado ali o tempo todo. Sem vigia o aplicativo funciona,
/// só não percebe edições.
pub fn start(dir: &Path, cx: &mut App) {
    let (sender, signals) = async_channel::bounded(1);
    let started = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        let relevant = match event {
            Ok(event) => {
                !matches!(event.kind, EventKind::Access(_))
                    && (event.need_rescan() || event.paths.iter().any(|path| is_theme_file(path)))
            }
            Err(_) => true,
        };
        if relevant {
            let _ = sender.try_send(());
        }
    })
    .and_then(|mut watcher| {
        watcher.watch(dir, RecursiveMode::NonRecursive)?;
        Ok(watcher)
    });
    let watcher = match started {
        Ok(watcher) => watcher,
        Err(error) => {
            eprintln!("scriba: sem vigia do {FILE_NAME}: {error}");
            return;
        }
    };
    let dir = dir.to_owned();
    cx.spawn(async move |cx| {
        // O vigia vive enquanto a tarefa.
        let _watcher = watcher;
        let mut shown = cx.update(|cx| super::file_warnings(cx).to_vec());
        while signals.recv().await.is_ok() {
            // Reinicia a espera a cada evento novo, até haver uma pausa.
            loop {
                cx.background_executor().timer(SETTLE).await;
                if signals.try_recv().is_err() {
                    break;
                }
                while signals.try_recv().is_ok() {}
            }
            cx.update(|cx| reload(&dir, &mut shown, cx));
        }
    })
    .detach();
}

fn is_theme_file(path: &Path) -> bool {
    path.file_name().is_some_and(|name| name == FILE_NAME)
}

/// Relê o arquivo, reaplica as cores e avisa dos problemas, sem repetir `shown`.
fn reload(dir: &Path, shown: &mut Vec<String>, cx: &mut App) {
    super::load_tokens(Some(dir), cx);
    app::apply_appearance(None, cx);
    let warnings = super::file_warnings(cx).to_vec();
    if warnings != *shown && !warnings.is_empty() {
        toast(warnings.join("\n"), cx);
    }
    *shown = warnings;
}

fn toast(message: String, cx: &mut App) {
    let Some(window) = cx.windows().first().copied() else {
        return;
    };
    let _ = window.update(cx, |_, window, cx| {
        window.push_notification(Notification::new().message(message).autohide(false), cx);
    });
}
