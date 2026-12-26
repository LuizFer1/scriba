//! Os itens da barra de estado: os da base e os que os plugins registram sobre
//! a nota em foco.

use gpui_kit::{AnyElement, App, Global};
use scriba_core::vault::VaultPath;

use super::panels::PanelContext;
use crate::plugins::{Registrar, is_on};

/// Os itens da base: id e chave do nome.
const BASE_ITEMS: [(&str, &str); 6] = [
    ("saved", "status.item.saved"),
    ("workspace", "status.item.workspace"),
    ("indicators", "status.item.indicators"),
    ("cursor", "status.item.cursor"),
    ("words", "status.item.words"),
    ("reading_time", "status.item.reading_time"),
];

/// Um item da barra de status sobre a nota em foco. Entra à direita, depois dos da base.
#[derive(Clone, Copy)]
pub struct NoteStatus {
    /// O nome dele em `status_bar`, nas configurações.
    pub id: &'static str,
    pub title_key: &'static str,
    pub render: fn(&VaultPath, &PanelContext, &mut App) -> Option<AnyElement>,
}

/// Cada item com o plugin que o trouxe, na ordem de registro.
#[derive(Default)]
struct NoteStatusRegistry(Vec<(&'static str, NoteStatus)>);

impl Global for NoteStatusRegistry {}

pub fn register_note_status(cx: &mut Registrar, item: NoteStatus) {
    let owner = cx.owner();
    cx.default_global::<NoteStatusRegistry>()
        .0
        .push((owner, item));
}

fn registered(cx: &App) -> impl Iterator<Item = &(&'static str, NoteStatus)> {
    let registry = cx.try_global::<NoteStatusRegistry>();
    registry.into_iter().flat_map(|registry| &registry.0)
}

/// Os registrados por plugins ligados.
pub(super) fn note_status(cx: &App) -> Vec<NoteStatus> {
    registered(cx)
        .filter(|(owner, _)| is_on(cx, owner))
        .map(|(_, item)| *item)
        .collect()
}

/// Todos os itens da barra: id e chave do nome.
pub(crate) fn status_items(cx: &App) -> Vec<(&'static str, &'static str)> {
    let notes = registered(cx).map(|(_, item)| (item.id, item.title_key));
    BASE_ITEMS.into_iter().chain(notes).collect()
}
