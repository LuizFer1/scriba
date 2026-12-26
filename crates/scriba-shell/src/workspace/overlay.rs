//! Avisos que uma feature desenha por cima da janela.

use gpui_kit::{AnyElement, App, Global};

use crate::plugins::{Registrar, enabled};

/// Desenha o aviso de agora, se houver.
type Overlay = fn(&App) -> Option<AnyElement>;

#[derive(Default)]
struct Overlays(Vec<(&'static str, Overlay)>);

impl Global for Overlays {}

pub fn register_overlay(cx: &mut Registrar, render: Overlay) {
    let owner = cx.owner();
    cx.default_global::<Overlays>().0.push((owner, render));
}

/// Os avisos abertos dos donos ligados, na ordem de registro.
pub(super) fn render(cx: &App) -> Vec<AnyElement> {
    cx.try_global::<Overlays>()
        .into_iter()
        .flat_map(|overlays| enabled(cx, &overlays.0))
        .filter_map(|render| render(cx))
        .collect()
}
