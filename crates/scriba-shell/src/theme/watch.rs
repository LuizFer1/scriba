//! Vigia o `theme.json` na pasta de configuração e reaplica as cores ao salvar.

use std::path::Path;

use gpui_kit::App;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::notification::Notification;

use super::tokens::FILE_NAME;
use crate::{app, watch};

/// Começa a vigiar `dir`; só o `theme.json` conta, pois o `settings.json` é
/// regravado ali o tempo todo. Sem vigia o aplicativo funciona, só não percebe
/// edições.
pub fn start(dir: &Path, cx: &mut App) {
    let changes = match watch::files(dir, &[FILE_NAME]) {
        Ok(changes) => changes,
        Err(error) => {
            eprintln!("scriba: sem vigia do {FILE_NAME}: {error}");
            return;
        }
    };
    let dir = dir.to_owned();
    cx.spawn(async move |cx| {
        let mut shown = cx.update(|cx| super::file_warnings(cx).to_vec());
        while changes.next(cx).await {
            cx.update(|cx| reload(&dir, &mut shown, cx));
        }
    })
    .detach();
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
