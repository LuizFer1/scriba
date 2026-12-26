//! Avisos que uma feature desenha por cima da janela.

use gpui_kit::{AnyElement, App, Global};

/// Desenha o aviso de agora, se houver.
type Overlay = fn(&App) -> Option<AnyElement>;

#[derive(Default)]
struct Overlays(Vec<Overlay>);

impl Global for Overlays {}

pub fn register_overlay(cx: &mut App, render: Overlay) {
    cx.default_global::<Overlays>().0.push(render);
}

/// Os avisos abertos, na ordem de registro.
pub(super) fn render(cx: &App) -> Vec<AnyElement> {
    cx.try_global::<Overlays>()
        .into_iter()
        .flat_map(|overlays| &overlays.0)
        .filter_map(|render| render(cx))
        .collect()
}
