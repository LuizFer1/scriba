//! O menu da bandeja: "Abrir", "Sair" e o que as features registram.

use gpui_kit::*;

use super::host::{self, RunTray, TrayEntry, TrayItem, TrayModel};
use crate::i18n::t;
use crate::plugins::Registrar;

/// Liga o menu da bandeja e registra "Abrir" e "Sair".
pub(crate) fn register(cx: &mut Registrar) {
    let entries = [
        TrayEntry {
            id: host::TRAY_OPEN,
            order: 0,
            label: |_| Some((t("time.tray.open"), true)),
            run: host::show_main_window,
            tooltip: |_| None,
        },
        TrayEntry {
            id: host::TRAY_QUIT,
            order: 100,
            label: |_| Some((t("time.tray.quit"), true)),
            run: host::quit,
            tooltip: |_| None,
        },
    ];
    for entry in entries {
        host::register_tray_entry(cx, entry);
    }
    cx.on_action(|action: &RunTray, cx| {
        let entry = host::tray_entries(cx)
            .into_iter()
            .find(|entry| entry.id == action.id.as_ref());
        // Adiado: a ação pode chegar com a janela já em atualização.
        if let Some(entry) = entry {
            cx.defer(entry.run);
        }
    });
}

/// Traz a janela de volta, com a vista `id` à mostra.
pub fn show_view(cx: &mut App, id: &'static str) {
    host::show_main_window(cx);
    host::with_workspace(cx, |workspace, window, cx| {
        workspace.open_view(id, window, cx);
    });
}

/// O que a bandeja mostra agora.
pub fn tray_model(cx: &App) -> TrayModel {
    let mut tooltip = "Scriba".to_owned();
    let items = host::tray_entries(cx)
        .into_iter()
        .filter_map(|entry| {
            let (label, enabled) = (entry.label)(cx)?;
            if let Some(more) = (entry.tooltip)(cx) {
                tooltip = format!("{tooltip} — {more}");
            }
            Some(TrayItem {
                id: entry.id,
                label: label.into(),
                enabled,
            })
        })
        .collect();
    TrayModel { tooltip, items }
}
