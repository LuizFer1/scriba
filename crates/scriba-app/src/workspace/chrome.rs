//! Peças repetidas do casco: o botão quadrado só com ícone e o controle segmentado.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Icon};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app;
use crate::theme::metrics::{
    SEGMENT_HEIGHT, SEGMENT_PADDING, SEGMENT_RADIUS, SEGMENT_TEXT, SWITCH_HEIGHT, SWITCH_KNOB,
    SWITCH_WIDTH,
};

/// Um botão de `size` px com o ícone de `icon_size`; ligado, fica com o fundo
/// de "sob o mouse" e o texto cheio, como no canvas.
pub(crate) fn icon_button(
    id: impl Into<ElementId>,
    icon: IconName,
    size: f32,
    icon_size: f32,
    on: bool,
    cx: &App,
) -> Button {
    let theme = cx.theme();
    let (color, background) = if on {
        (theme.foreground, theme.accent)
    } else {
        (theme.muted_foreground, theme.transparent)
    };
    Button::new(id)
        .ghost()
        .size(app::zoomed(cx, size))
        .px_0()
        .when(on, |this| this.bg(background))
        .text_color(color)
        .child(Icon::new(icon).size(app::zoomed(cx, icon_size)))
}

/// Controle segmentado: os itens `(seletor, rótulo)` numa caixa de superfície,
/// o escolhido no tom de selecionado. `on_select` recebe o índice clicado.
pub(crate) fn segmented(
    id: impl Into<ElementId>,
    items: Vec<(String, SharedString)>,
    selected: Option<usize>,
    on_select: impl Fn(usize, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Stateful<Div> {
    let size = (SEGMENT_HEIGHT, SEGMENT_TEXT);
    segmented_sized(id, items, selected, on_select, size, cx)
}

/// `segmented` com segmentos de outra `(altura, texto)` (o dos diálogos).
pub(crate) fn segmented_sized(
    id: impl Into<ElementId>,
    items: Vec<(String, SharedString)>,
    selected: Option<usize>,
    on_select: impl Fn(usize, &mut Window, &mut App) + 'static,
    (height, text): (f32, f32),
    cx: &App,
) -> Stateful<Div> {
    let theme = cx.theme();
    let (on_bg, on_fg, off_fg) = (
        theme.tab_active,
        theme.foreground,
        theme.secondary_foreground,
    );
    let on_select = std::rc::Rc::new(on_select);
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(2.))
        .p(px(2.))
        .rounded(px(SEGMENT_RADIUS))
        .border_1()
        .border_color(theme.border)
        .bg(theme.popover)
        .children(items.into_iter().enumerate().map(|(index, (name, label))| {
            let on = selected == Some(index);
            let on_select = on_select.clone();
            div()
                .id(SharedString::from(name.clone()))
                .debug_selector(move || name.clone())
                .flex()
                .items_center()
                .h(app::zoomed(cx, height))
                .px(app::zoomed(cx, SEGMENT_PADDING))
                .rounded(px(SEGMENT_RADIUS - 2.))
                .text_size(app::zoomed(cx, text))
                .cursor_pointer()
                .map(|this| {
                    if on {
                        this.bg(on_bg)
                            .text_color(on_fg)
                            .font_weight(FontWeight::SEMIBOLD)
                    } else {
                        this.text_color(off_fg)
                            .hover(move |style| style.text_color(on_fg))
                    }
                })
                .child(label)
                .on_click(move |_, window, cx| on_select(index, window, cx))
        }))
}

/// Interruptor de 38x22 do desenho: ligado na cor de foco com o botão
/// escuro, desligado no tom de selecionado com o botão claro. Quem usa põe o
/// clique na linha inteira, com o rótulo.
pub(crate) fn switch(on: bool, cx: &App) -> Div {
    let theme = cx.theme();
    let (track, edge, knob) = if on {
        (theme.ring, theme.ring, theme.background)
    } else {
        (
            crate::theme::selected(cx),
            theme.input,
            theme.secondary_foreground,
        )
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .when(on, |track| track.justify_end())
        .w(app::zoomed(cx, SWITCH_WIDTH))
        .h(app::zoomed(cx, SWITCH_HEIGHT))
        .px(px(2.))
        .rounded_full()
        .bg(track)
        .border_1()
        .border_color(edge)
        .child(
            div()
                .size(app::zoomed(cx, SWITCH_KNOB))
                .rounded_full()
                .bg(knob),
        )
}
