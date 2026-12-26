//! As peças das páginas de configurações, nas medidas do canvas: título de
//! seção, cartão, linha de opção, cartão de resumo, aviso e os controles.

use std::ops::Range;
use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::zoomed;
use crate::theme::metrics::{
    HELP_LINE_HEIGHT, RADIUS_LG, RADIUS_MD, RADIUS_SM, SETTINGS_BUTTON_PAD, SETTINGS_CONTROL,
    SETTINGS_ROW, SETTINGS_SUMMARY_ROW, SNIPPET_LINE_HEIGHT, SPACE_0P5, SPACE_1P5, SPACE_2,
    SPACE_2P5, SPACE_3, SPACE_4, SPACE_6, STEPPER_BUTTON, STEPPER_VALUE, TEXT_BODY, TEXT_CAPTION,
    TEXT_LARGE, TEXT_SMALL,
};
use crate::workspace::chrome::{icon_button, switch};

/// O título de uma seção, acima do cartão, com `top` de margem em cima.
pub(super) fn section_title(title: SharedString, top: f32, cx: &App) -> Div {
    let theme = cx.theme();
    div()
        .h_flex()
        .gap(zoomed(cx, SPACE_2P5))
        .mt(zoomed(cx, top))
        .mb(zoomed(cx, SPACE_2))
        .text_size(zoomed(cx, TEXT_BODY))
        .font_semibold()
        .text_color(theme.secondary_foreground)
        .child(title)
}

/// O título de um bloco da coluna da direita ("Prévia", "Resumo").
pub fn aside_title(title: SharedString, cx: &App) -> Div {
    div()
        .text_size(zoomed(cx, TEXT_BODY))
        .font_semibold()
        .text_color(cx.theme().secondary_foreground)
        .child(title)
}

/// Uma nota curta sob um bloco da coluna da direita.
pub fn caption(text: impl IntoElement, cx: &App) -> Div {
    div()
        .text_size(zoomed(cx, TEXT_SMALL))
        .line_height(relative(SNIPPET_LINE_HEIGHT))
        .text_color(cx.theme().muted_foreground)
        .child(text)
}

/// A caixa dos cartões: borda, canto de 8 px e o fundo da barra lateral.
pub(super) fn frame(cx: &App) -> Div {
    let theme = cx.theme();
    div()
        .v_flex()
        .overflow_hidden()
        .rounded(px(RADIUS_LG))
        .border_1()
        .border_color(theme.border)
        .bg(theme.sidebar)
}

/// Um cartão com as linhas separadas por um divisor.
pub(super) fn card(rows: impl IntoIterator<Item = AnyElement>, cx: &App) -> Div {
    let border = cx.theme().border;
    frame(cx).children(rows.into_iter().enumerate().map(|(index, row)| {
        div()
            .when(index > 0, |this| this.border_t_1().border_color(border))
            .child(row)
    }))
}

/// A ajuda de uma linha: para que serve o ajuste.
pub fn help(text: impl IntoElement, cx: &App) -> Div {
    div()
        .text_size(zoomed(cx, TEXT_SMALL))
        .line_height(relative(HELP_LINE_HEIGHT))
        .text_color(cx.theme().muted_foreground)
        .child(text)
}

/// Rótulo e ajuda à esquerda, o controle encostado à direita da coluna.
pub fn option_row(
    title: SharedString,
    help: Option<AnyElement>,
    control: AnyElement,
    cx: &App,
) -> Div {
    div()
        .h_flex()
        .min_h(zoomed(cx, SETTINGS_ROW))
        .px(zoomed(cx, SPACE_4))
        .py(zoomed(cx, SPACE_3))
        .gap(zoomed(cx, SPACE_6))
        .child(
            div()
                .v_flex()
                .flex_1()
                .min_w_0()
                .gap(zoomed(cx, SPACE_0P5))
                .child(div().text_size(zoomed(cx, TEXT_LARGE)).child(title))
                .children(help),
        )
        .child(div().flex_none().child(control))
}

/// Um cartão de resumo: o título e linhas de rótulo e valor.
pub fn summary(
    title: Option<SharedString>,
    rows: impl IntoIterator<Item = (AnyElement, AnyElement)>,
    cx: &App,
) -> Div {
    let theme = cx.theme();
    let (muted, border) = (theme.muted_foreground, theme.border);
    let lines = rows.into_iter().enumerate().map(|(index, (label, value))| {
        div()
            .h_flex()
            .gap(zoomed(cx, SPACE_3))
            .min_h(zoomed(cx, SETTINGS_SUMMARY_ROW))
            .px(zoomed(cx, SPACE_4))
            .when(title.is_some() || index > 0, |this| {
                this.border_t_1().border_color(border)
            })
            .text_size(zoomed(cx, TEXT_BODY))
            .child(div().flex_none().text_color(muted).child(label))
            .child(div().h_flex().flex_1().min_w_0().justify_end().child(value))
    });
    frame(cx)
        .when_some(title.clone(), |this, title| {
            this.child(
                aside_title(title, cx)
                    .px(zoomed(cx, SPACE_4))
                    .pt(zoomed(cx, 14.))
                    .pb(zoomed(cx, SPACE_2P5)),
            )
        })
        .children(lines)
}

/// Texto em fonte mono (caminhos, formatos).
pub fn mono(text: impl Into<SharedString>, size: f32, cx: &App) -> Div {
    div()
        .font_family(cx.theme().mono_font_family.clone())
        .text_size(zoomed(cx, size))
        .child(text.into())
}

/// `text` sem as crases, e onde ficaram os trechos que estavam entre elas. Uma
/// crase sem par fica como texto.
fn split_code(text: &str) -> (String, Vec<Range<usize>>) {
    let mut plain = String::new();
    let mut code = Vec::new();
    let mut rest = text;
    while let Some((before, open)) = rest.split_once('`')
        && let Some((inside, after)) = open.split_once('`')
    {
        plain.push_str(before);
        let start = plain.len();
        plain.push_str(inside);
        code.push(start..plain.len());
        rest = after;
    }
    plain.push_str(rest);
    (plain, code)
}

/// Um texto em que os trechos entre crases saem como código.
pub(super) fn rich(text: &str, cx: &App) -> StyledText {
    let (plain, code) = split_code(text);
    let theme = cx.theme();
    let style = HighlightStyle {
        color: Some(theme.foreground),
        background_color: Some(theme.accent),
        ..HighlightStyle::default()
    };
    let mono = theme.mono_font_family.clone();
    let highlights: Vec<_> = code.iter().map(|range| (range.clone(), style)).collect();
    StyledText::new(plain)
        .with_highlights(highlights)
        .with_font_family_overrides(code.into_iter().map(|range| (range, mono.clone())))
}

/// Um código ou atalho como etiqueta ("DD", "Ctrl+S").
pub fn chip(text: impl Into<SharedString>, cx: &App) -> Div {
    let theme = cx.theme();
    mono(text, TEXT_CAPTION, cx)
        .px(zoomed(cx, SPACE_1P5))
        .py(zoomed(cx, SPACE_0P5))
        .rounded(px(RADIUS_SM))
        .border_1()
        .border_color(theme.input)
        .bg(theme.popover)
        .text_color(theme.foreground)
}

/// O interruptor com o clique.
pub(super) fn toggle(
    id: impl Into<ElementId>,
    on: bool,
    flip: impl Fn(bool, &mut App) + 'static,
    cx: &App,
) -> Stateful<Div> {
    div()
        .id(id)
        .cursor_pointer()
        .child(switch(on, cx))
        .on_click(move |_, _, cx| flip(!on, cx))
}

/// A caixa de campo dos controles: fundo de superfície e borda de campo.
fn control_box(cx: &App) -> Div {
    let theme = cx.theme();
    div()
        .h_flex()
        .h(zoomed(cx, SETTINGS_CONTROL))
        .rounded(px(RADIUS_MD))
        .bg(theme.popover)
        .border_1()
        .border_color(theme.input)
}

/// Um seletor de `width` px que abre a lista de `choices` `(valor, rótulo)`.
pub(super) fn select(
    id: impl Into<ElementId>,
    width: f32,
    choices: Vec<(SharedString, SharedString)>,
    current: SharedString,
    pick: impl Fn(SharedString, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let label = choices
        .iter()
        .find(|(value, _)| *value == current)
        .map_or(current.clone(), |(_, label)| label.clone());
    let pick = Rc::new(pick);
    Button::new(id)
        .outline()
        .w(zoomed(cx, width))
        .h(zoomed(cx, SETTINGS_CONTROL))
        .pl(zoomed(cx, SPACE_3))
        .pr(zoomed(cx, SPACE_2P5))
        .rounded(px(RADIUS_MD))
        .bg(theme.popover)
        .border_color(theme.input)
        .text_size(zoomed(cx, TEXT_BODY))
        .text_color(theme.foreground)
        .child(
            div()
                .h_flex()
                .w_full()
                .justify_between()
                .gap(zoomed(cx, SPACE_2))
                .child(div().min_w_0().truncate().child(label))
                .child(
                    Icon::new(IconName::ChevronDown)
                        .size(zoomed(cx, 14.))
                        .text_color(theme.muted_foreground),
                ),
        )
        .dropdown_menu(move |menu, _, _| {
            let menu = choices.iter().fold(menu, |menu, (value, label)| {
                let (value, pick) = (value.clone(), pick.clone());
                menu.item(
                    PopupMenuItem::new(label.clone())
                        .checked(value == current)
                        .on_click(move |_, _, cx| pick(value.clone(), cx)),
                )
            });
            menu.scrollable(true)
        })
        .into_any_element()
}

/// Menos, o valor e mais; `step` recebe -1 ou 1.
pub(super) fn stepper(
    id: &'static str,
    value: impl Into<SharedString>,
    step: impl Fn(i8, &mut App) + 'static,
    cx: &App,
) -> Div {
    let step = Rc::new(step);
    let button = |suffix: &'static str, icon, by: i8| {
        let step = step.clone();
        icon_button(
            SharedString::from(format!("{id}-{suffix}")),
            icon,
            STEPPER_BUTTON,
            14.,
            false,
            cx,
        )
        .on_click(move |_, _, cx| step(by, cx))
    };
    control_box(cx)
        .flex_none()
        .debug_selector(move || id.to_owned())
        .child(button("less", IconName::Minus, -1))
        .child(
            div()
                .w(zoomed(cx, STEPPER_VALUE))
                .text_center()
                .text_size(zoomed(cx, TEXT_BODY))
                .child(value.into()),
        )
        .child(button("more", IconName::Plus, 1))
}

/// Um botão de 32 px: o de contorno das linhas ou o discreto das barras.
pub(super) fn button(
    id: impl Into<ElementId>,
    label: SharedString,
    icon: Option<IconName>,
    outline: bool,
    cx: &App,
) -> Button {
    let theme = cx.theme();
    let base = Button::new(id)
        .h(zoomed(cx, SETTINGS_CONTROL))
        .rounded(px(RADIUS_MD))
        .text_size(zoomed(cx, TEXT_BODY));
    let base = if outline {
        base.outline()
            .px(zoomed(cx, SETTINGS_BUTTON_PAD))
            .bg(theme.popover)
            .border_color(theme.input)
            .text_color(theme.foreground)
    } else {
        base.ghost()
            .px(zoomed(cx, SPACE_2P5))
            .text_color(theme.secondary_foreground)
    };
    base.child(
        div()
            .h_flex()
            .gap(zoomed(cx, SPACE_2))
            .when_some(icon, |this, icon| {
                this.child(Icon::new(icon).size(zoomed(cx, 15.)))
            })
            .child(label),
    )
}

/// O estado de um campo de texto ligado a uma opção, guardado na janela por
/// `id`. O campo segue o valor quando ele muda por fora.
pub fn text_state(
    id: impl Into<SharedString>,
    value: SharedString,
    placeholder: SharedString,
    changed: impl Fn(SharedString, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Entity<InputState> {
    struct Field {
        input: Entity<InputState>,
        _subscription: Subscription,
    }
    let start = value.clone();
    let field = window.use_keyed_state(id.into(), cx, move |window, cx| {
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(placeholder)
                .default_value(start)
        });
        let _subscription = cx.subscribe(&input, move |_, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                changed(input.read(cx).value(), cx);
            }
        });
        Field {
            input,
            _subscription,
        }
    });
    let input = field.read(cx).input.clone();
    if input.read(cx).value() != value {
        input.update(cx, |input, cx| input.set_value(value, window, cx));
    }
    input
}

/// O halo de um campo em foco: 2 px na cor de foco, bem fraca.
pub(super) fn focus_ring(cx: &App) -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: crate::theme::found(cx),
        offset: point(px(0.), px(0.)),
        blur_radius: px(0.),
        spread_radius: px(2.),
        inset: false,
    }]
}

#[cfg(test)]
mod tests {
    use super::split_code;

    #[test]
    fn backticks_mark_code_and_a_lone_one_is_text() {
        let (plain, code) = split_code("Aceita `tag:` e `-palavra`.");
        assert_eq!(plain, "Aceita tag: e -palavra.");
        let marked: Vec<&str> = code.into_iter().map(|range| &plain[range]).collect();
        assert_eq!(marked, ["tag:", "-palavra"]);

        assert_eq!(split_code("um ` só"), ("um ` só".to_owned(), vec![]));
        let (plain, code) = split_code("`a` e ` só");
        assert_eq!(plain, "a e ` só");
        assert_eq!((code.len(), code.first()), (1, Some(&(0..1))));
    }
}
