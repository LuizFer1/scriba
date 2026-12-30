//! Peças repetidas do casco: o botão quadrado só com ícone, o controle
//! segmentado e o contorno tracejado.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Icon};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app;
use crate::theme::metrics::{
    DASH, DASH_GAP, FINE_BORDER, RADIO_RING, SEGMENT_HEIGHT, SEGMENT_PADDING,
    SEGMENT_PADDING_TIGHT, SEGMENT_RADIUS, SEGMENT_TEXT, SWITCH_HEIGHT, SWITCH_KNOB, SWITCH_WIDTH,
};

/// Um botão de `size` px com o ícone de `icon_size`; ligado, fica com o fundo
/// de "sob o mouse" e o texto cheio, como no canvas.
pub fn icon_button(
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

/// O círculo de uma escolha, de `size` px: anel grosso na cor de foco quando
/// marcado.
pub fn radio(on: bool, size: f32, cx: &App) -> Div {
    let theme = cx.theme();
    let size = app::zoomed(cx, size);
    div().size(size).flex_none().rounded_full().map(|this| {
        if on {
            this.border(app::zoomed(cx, RADIO_RING))
                .border_color(theme.ring)
        } else {
            this.border(app::zoomed(cx, FINE_BORDER))
                .border_color(theme.muted_foreground)
        }
    })
}

/// A borda de um cartão de escolha: 2 px na cor de foco quando marcado; senão,
/// 1 px e a folga que mantém o tamanho.
pub fn choice_frame<T: Styled>(card: T, on: bool, cx: &App) -> T {
    let theme = cx.theme();
    if on {
        card.border_2().border_color(theme.ring)
    } else {
        card.m(px(1.)).border_1().border_color(theme.input)
    }
}

/// Controle segmentado: os itens `(seletor, rótulo)` numa caixa de superfície,
/// o escolhido no tom de selecionado. `on_select` recebe o índice clicado.
pub fn segmented(
    id: impl Into<ElementId>,
    items: Vec<(String, SharedString)>,
    selected: Option<usize>,
    on_select: impl Fn(usize, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Stateful<Div> {
    let size = (SEGMENT_HEIGHT, SEGMENT_TEXT, SEGMENT_PADDING);
    segments(id, items, selected, on_select, size, cx)
}

/// `segmented` com menos margem em cada segmento, para uma linha dividida com
/// um botão.
pub fn segmented_tight(
    id: impl Into<ElementId>,
    items: Vec<(String, SharedString)>,
    selected: Option<usize>,
    on_select: impl Fn(usize, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Stateful<Div> {
    let size = (SEGMENT_HEIGHT, SEGMENT_TEXT, SEGMENT_PADDING_TIGHT);
    segments(id, items, selected, on_select, size, cx)
}

/// `segmented` com segmentos de outra `(altura, texto)` (o dos diálogos).
pub fn segmented_sized(
    id: impl Into<ElementId>,
    items: Vec<(String, SharedString)>,
    selected: Option<usize>,
    on_select: impl Fn(usize, &mut Window, &mut App) + 'static,
    (height, text): (f32, f32),
    cx: &App,
) -> Stateful<Div> {
    let size = (height, text, SEGMENT_PADDING);
    segments(id, items, selected, on_select, size, cx)
}

fn segments(
    id: impl Into<ElementId>,
    items: Vec<(String, SharedString)>,
    selected: Option<usize>,
    on_select: impl Fn(usize, &mut Window, &mut App) + 'static,
    (height, text, padding): (f32, f32, f32),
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
                .px(app::zoomed(cx, padding))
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
pub fn switch(on: bool, cx: &App) -> Div {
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

/// Contorno de 1 px tracejado como o do navegador, traços de 3 px e vãos de
/// 2: o `border_dashed` do GPUI faz traços de 2 e vãos de 1, quase contínuos.
pub fn dashed_outline(color: Hsla, radius: Pixels) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            // O traço centrado no meio do pixel da borda.
            let half = px(0.5);
            let (left, top) = (bounds.left() + half, bounds.top() + half);
            let (right, bottom) = (bounds.right() - half, bounds.bottom() - half);
            let r = radius - half;
            let corner = point(r, r);
            let mut path = PathBuilder::stroke(px(1.)).dash_array(&[px(DASH), px(DASH_GAP)]);
            path.move_to(point(left + r, top));
            path.line_to(point(right - r, top));
            path.arc_to(corner, px(0.), false, true, point(right, top + r));
            path.line_to(point(right, bottom - r));
            path.arc_to(corner, px(0.), false, true, point(right - r, bottom));
            path.line_to(point(left + r, bottom));
            path.arc_to(corner, px(0.), false, true, point(left, bottom - r));
            path.line_to(point(left, top + r));
            path.arc_to(corner, px(0.), false, true, point(left + r, top));
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}
