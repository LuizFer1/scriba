//! As peças das páginas de configurações, nas medidas do canvas: título de
//! seção, cartão, linha de opção, cartão de resumo, aviso e os controles.

use std::rc::Rc;

use crate::views::header::content;
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::zoomed;
use crate::theme::metrics::{
    CODE_LABEL_LINE, CODE_LABEL_PAD, HELP_LINE_HEIGHT, RADIUS_LG, RADIUS_MD, RADIUS_SM,
    SETTINGS_BUTTON_PAD, SETTINGS_CONTROL, SETTINGS_ROW, SETTINGS_SUMMARY_ROW, SNIPPET_LINE_HEIGHT,
    SPACE_0P5, SPACE_1P5, SPACE_2, SPACE_2P5, SPACE_3, SPACE_4, SPACE_6, STEPPER_BUTTON,
    STEPPER_VALUE, TEXT_BODY, TEXT_CAPTION, TEXT_LARGE, TEXT_SMALL,
};
use crate::workspace::chrome::{icon_button, switch};

/// O título de uma seção, acima do cartão, com `top` de margem em cima.
pub fn section_title(title: SharedString, top: f32, cx: &App) -> Div {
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
pub fn frame(cx: &App) -> Div {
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
pub fn card(rows: impl IntoIterator<Item = AnyElement>, cx: &App) -> Div {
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
        .child(div().flex_none().max_w_full().ml_auto().child(control))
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

/// `text` em palavras, cada uma nos seus pedaços; `true` marca o que estava
/// entre crases, que fica junto da pontuação ao lado. Uma crase sem par fica.
fn split_words<'a>(text: &'a str) -> Vec<Vec<(&'a str, bool)>> {
    let mut words = vec![Vec::new()];
    let mut push = |part: &'a str, code: bool| {
        if let Some(word) = words.last_mut() {
            word.push((part, code));
        }
        if !code && part.ends_with(' ') {
            words.push(Vec::new());
        }
    };
    let mut rest = text;
    while let Some((before, open)) = rest.split_once('`')
        && let Some((code, after)) = open.split_once('`')
    {
        before
            .split_inclusive(' ')
            .for_each(|part| push(part, false));
        push(code, true);
        rest = after;
    }
    rest.split_inclusive(' ').for_each(|part| push(part, false));
    words
}

/// Um texto corrido em que `inline` desenha os trechos entre crases.
pub(super) fn flow(text: &str, inline: impl Fn(&str) -> AnyElement) -> Div {
    let words = split_words(text).into_iter().map(|word| {
        let parts = word.into_iter().map(|(part, code)| {
            if code {
                inline(part)
            } else {
                part.to_owned().into_any_element()
            }
        });
        div()
            .flex()
            .items_baseline()
            .whitespace_nowrap()
            .children(parts)
    });
    // Um código sozinho na sua palavra é mais baixo que o texto ao lado.
    div().flex().flex_wrap().items_baseline().children(words)
}

/// Um texto em que os trechos entre crases saem como etiqueta de código.
pub(super) fn rich(text: &str, cx: &App) -> Div {
    let theme = cx.theme();
    flow(text, |code| {
        mono(code.to_owned(), TEXT_SMALL, cx)
            .px(zoomed(cx, CODE_LABEL_PAD))
            .py(px(1.))
            .rounded(px(RADIUS_SM))
            .line_height(relative(CODE_LABEL_LINE))
            .bg(theme.accent)
            .text_color(theme.foreground)
            .into_any_element()
    })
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
pub fn toggle(
    id: impl Into<ElementId>,
    on: bool,
    flip: impl Fn(bool, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Stateful<Div> {
    div()
        .id(id)
        .cursor_pointer()
        .child(switch(on, cx))
        .on_click(move |_, window, cx| flip(!on, window, cx))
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

/// A caixa fechada de um seletor, com o rótulo da opção atual.
fn select_box(id: ElementId, width: f32, label: SharedString, cx: &App) -> Button {
    let theme = cx.theme();
    Button::new(id)
        .outline()
        .w(zoomed(cx, width))
        .h(zoomed(cx, SETTINGS_CONTROL))
        .pl(zoomed(cx, SPACE_3))
        .pr(zoomed(cx, SPACE_2P5))
        .rounded(px(RADIUS_MD))
        .bg(theme.popover)
        .border_color(theme.input)
        .text_color(theme.foreground)
        .child(
            div()
                .h_flex()
                .w_full()
                .text_size(zoomed(cx, TEXT_BODY))
                .justify_between()
                .gap(zoomed(cx, SPACE_2))
                .child(div().min_w_0().truncate().child(label))
                .child(
                    Icon::new(IconName::ChevronDown)
                        .size(zoomed(cx, 14.))
                        .text_color(theme.muted_foreground),
                ),
        )
}

fn label_of(choices: &[(SharedString, SharedString)], current: &SharedString) -> SharedString {
    choices
        .iter()
        .find(|(value, _)| value == current)
        .map_or(current.clone(), |(_, label)| label.clone())
}

/// Como [`select`], enquanto as opções são lidas: não abre, porque um menu
/// aberto não ganha as opções que chegam depois.
pub fn select_waiting(
    id: impl Into<ElementId>,
    width: f32,
    choices: &[(SharedString, SharedString)],
    current: &SharedString,
    cx: &App,
) -> AnyElement {
    select_box(id.into(), width, label_of(choices, current), cx)
        .disabled(true)
        .into_any_element()
}

/// Um seletor de `width` px que abre a lista de `choices` `(valor, rótulo)`.
pub fn select(
    id: impl Into<ElementId>,
    width: f32,
    choices: Vec<(SharedString, SharedString)>,
    current: SharedString,
    pick: impl Fn(SharedString, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let label = label_of(&choices, &current);
    let pick = Rc::new(pick);
    select_box(id.into(), width, label, cx)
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
pub fn button(
    id: impl Into<ElementId>,
    label: SharedString,
    icon: Option<IconName>,
    outline: bool,
    cx: &App,
) -> Button {
    content(button_box(id, outline, cx), icon, label, TEXT_BODY, cx)
}

/// O `button` com contorno do que apaga algo. O vermelho é do rótulo: no botão, a
/// cor de quando o mouse passa o cobriria.
pub fn danger_button(id: impl Into<ElementId>, label: SharedString, cx: &App) -> Button {
    let text = div()
        .text_size(zoomed(cx, TEXT_BODY))
        .text_color(cx.theme().danger)
        .child(label.clone());
    button_box(id, true, cx)
        .accessibility_label(label)
        .child(text)
}

/// O `button` discreto e baixo, de 28 px com texto de 13 ("Procurar agora").
pub fn small_button(
    id: impl Into<ElementId>,
    label: SharedString,
    icon: IconName,
    cx: &App,
) -> Button {
    let base = button_box(id, false, cx).h(zoomed(cx, 28.));
    content(base, Some(icon), label, TEXT_SMALL, cx)
}

/// A caixa do `button`, para um conteúdo que não é só um rótulo.
pub fn button_box(id: impl Into<ElementId>, outline: bool, cx: &App) -> Button {
    let theme = cx.theme();
    let base = Button::new(id)
        .h(zoomed(cx, SETTINGS_CONTROL))
        .rounded(px(RADIUS_MD));
    if outline {
        base.outline()
            .px(zoomed(cx, SETTINGS_BUTTON_PAD))
            .bg(theme.popover)
            .border_color(theme.input)
            .text_color(theme.foreground)
    } else {
        base.ghost()
            .px(zoomed(cx, SPACE_2P5))
            .text_color(theme.secondary_foreground)
    }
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
pub(crate) fn focus_ring(cx: &App) -> Vec<BoxShadow> {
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
    use super::split_words;

    #[test]
    fn backticks_mark_code_and_a_lone_one_is_text() {
        let words = split_words("Aceita `tag:`, `- [ ]` e ` só");
        let expected: [&[(&str, bool)]; 6] = [
            &[("Aceita ", false)],
            &[("tag:", true), (", ", false)],
            &[("- [ ]", true), (" ", false)],
            &[("e ", false)],
            &[("` ", false)],
            &[("só", false)],
        ];
        assert_eq!(words, expected);
    }
}
