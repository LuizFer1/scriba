//! Uma pergunta em diálogo: título, texto com um trecho em destaque e os botões
//! à direita.

use std::rc::Rc;

use gpui_kit::component::button::Button;
use gpui_kit::component::dialog::DialogTitle;
use gpui_kit::component::{ActiveTheme as _, StyledExt as _, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::zoomed;
use crate::plugins::Question;
use crate::theme::metrics::*;
use crate::views::header::labeled;

/// Abre a pergunta. `buttons` faz os botões, da esquerda para a direita, cada um
/// com o seu id; `selector` é o do texto nos testes. Enter faz `on_ok`, que diz se
/// o diálogo fecha.
pub fn ask(
    selector: &'static str,
    question: Question,
    buttons: impl Fn(&App) -> Vec<(&'static str, Button)> + 'static,
    on_ok: impl Fn(&mut Window, &mut App) -> bool + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    ask_with(selector, question, None, buttons, on_ok, window, cx);
}

/// Como [`ask`], com `middle` entre o texto, que pode faltar, e os botões.
pub fn ask_with(
    selector: &'static str,
    question: Question,
    middle: Option<AnyView>,
    buttons: impl Fn(&App) -> Vec<(&'static str, Button)> + 'static,
    on_ok: impl Fn(&mut Window, &mut App) -> bool + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let question = Rc::new(question);
    let buttons = Rc::new(buttons);
    let on_ok = Rc::new(on_ok);
    window.open_dialog(cx, move |dialog, _, cx| {
        let (question, buttons, on_ok) = (question.clone(), buttons.clone(), on_ok.clone());
        let middle = middle.clone();
        let wide = middle.is_some() || buttons(cx).len() > 2;
        let width = if wide { QUESTION_WIDE } else { QUESTION_WIDTH };
        dialog
            .w(zoomed(cx, width))
            .p(zoomed(cx, SPACE_5))
            .rounded(px(QUESTION_RADIUS))
            .bg(cx.theme().popover)
            .border_color(cx.theme().input)
            .close_button(false)
            .content(move |content, _, cx| {
                content.child(body(selector, &question, middle.clone(), buttons(cx), cx))
            })
            .on_ok(move |_, window, cx| on_ok(window, cx))
    });
}

/// Um botão de pergunta; a variante e a ação ficam com quem pergunta.
pub fn button(id: &'static str, label: SharedString, cx: &App) -> Button {
    let button = Button::new(id)
        .h(zoomed(cx, BUTTON_HEIGHT))
        .px(zoomed(cx, SPACE_3))
        .rounded(px(RADIUS_MD));
    labeled(button, label, cx)
}

fn body(
    selector: &'static str,
    question: &Question,
    middle: Option<AnyView>,
    buttons: Vec<(&'static str, Button)>,
    cx: &App,
) -> Div {
    let theme = cx.theme();
    let strong = question.strong.as_ref().and_then(|strong| {
        let start = question.text.find(strong.as_ref())?;
        let style = HighlightStyle {
            color: Some(theme.foreground),
            font_weight: Some(FontWeight::SEMIBOLD),
            ..HighlightStyle::default()
        };
        Some((start..start + strong.len(), style))
    });
    let buttons = buttons
        .into_iter()
        .map(|(id, button)| div().debug_selector(move || id.to_owned()).child(button));
    div()
        .v_flex()
        .debug_selector(move || selector.to_owned())
        .gap(zoomed(cx, SPACE_3))
        .child(
            DialogTitle::new()
                .text_size(zoomed(cx, TEXT_HEADING))
                .line_height(relative(CANVAS_LINE_HEIGHT))
                .child(question.title.clone()),
        )
        .when(!question.text.is_empty(), |this| {
            this.child(
                div()
                    .text_size(zoomed(cx, TEXT_BODY))
                    .line_height(relative(PLUGIN_OFF_LINE_HEIGHT))
                    .text_color(theme.secondary_foreground)
                    .child(StyledText::new(question.text.clone()).with_highlights(strong)),
            )
        })
        .children(middle)
        .child(
            div()
                .h_flex()
                .justify_end()
                .gap(zoomed(cx, SPACE_2))
                .mt(zoomed(cx, SPACE_2))
                .children(buttons),
        )
}
