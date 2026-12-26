//! A tela de escolha: dois cartões, cada um com uma miniatura do Scriba como
//! ele começa, "Continuar" e "Escolher um a um".

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _, ThemeStyled as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::super::Workspace;
use super::super::chrome::{choice_frame, radio};
use super::super::welcome::{LOGO, opening_screen};
use crate::app::zoomed;
use crate::i18n::t;
use crate::theme::metrics::*;
use crate::views::header::labeled;

impl Workspace {
    pub(super) fn render_choice(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        // Os cartões lado a lado; sem largura para os dois, um sob o outro.
        let cards = div()
            .id("first-run-choices")
            .role(Role::RadioGroup)
            .aria_label(t("first_run.title"))
            .flex()
            .flex_wrap()
            .items_stretch()
            .gap(zoomed(cx, SPACE_6))
            .mt(zoomed(cx, FIRST_RUN_CARDS_TOP))
            .child(self.choice_card(false, window, cx))
            .child(self.choice_card(true, window, cx));
        let column = div()
            .v_flex()
            .w_full()
            .max_w(zoomed(cx, FIRST_RUN_WIDTH))
            .child(heading(cx))
            .child(cards)
            .child(actions(cx));
        let content = div()
            .flex()
            .justify_center()
            .px(zoomed(cx, SPACE_6))
            .pb(zoomed(cx, SPACE_8))
            .child(column);
        opening_screen("first-run", FIRST_RUN_TOP, content, cx)
    }

    /// Um cartão. A caixa de fora guarda o lugar: marcar não muda o tamanho.
    fn choice_card(&self, full: bool, window: &Window, cx: &mut Context<Self>) -> Div {
        let (selector, key) = if full {
            ("first-run-full", "first_run.full")
        } else {
            ("first-run-notes", "first_run.notes")
        };
        let text = |part: &str| t(&format!("{key}.{part}"));
        let (title, summary, list) = (text("title"), text("summary"), text("list"));
        let on = self.first_run.full == full;
        let focus = self.first_run.card(full);
        let ring = focus.is_focused(window) && window.last_input_was_keyboard();
        let toggled = if on { Toggled::True } else { Toggled::False };
        let card =
            div()
                .id(selector)
                .role(Role::RadioButton)
                .aria_toggled(toggled)
                .aria_label(title.clone())
                .aria_description(format!("{summary} {list}"))
                .track_focus(focus)
                .v_flex()
                .flex_1()
                .rounded(px(CHOICE_RADIUS))
                .bg(cx.theme().sidebar)
                .cursor_pointer()
                .map(|card| choice_frame(card, on, cx))
                .child(miniature(full, cx))
                .child(description(on, title, summary, list, cx))
                .when(ring, |card| card.focus_ring_style(window, cx))
                .on_click(cx.listener(move |this, _, window, cx| this.pick_start(full, window, cx)))
                .on_key_down(cx.listener(move |this, event, window, cx| {
                    this.choice_key(full, event, window, cx)
                }));
        div()
            .debug_selector(move || selector.to_owned())
            .flex()
            .flex_col()
            .flex_auto()
            .flex_basis(zoomed(cx, CHOICE_MIN))
            .min_w_0()
            .child(card)
    }

    /// As setas passam à outra escolha; Enter continua com a do cartão em foco.
    fn choice_key(
        &mut self,
        full: bool,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.keystroke.modifiers.modified() {
            return;
        }
        match event.keystroke.key.as_str() {
            "left" | "right" | "up" | "down" => self.pick_start(!full, window, cx),
            "enter" => {
                self.pick_start(full, window, cx);
                self.finish_first_run(cx);
            }
            _ => return,
        }
        cx.stop_propagation();
    }
}

/// O ícone, a pergunta e o lembrete de que dá para mudar depois.
fn heading(cx: &App) -> Div {
    let question = div()
        .text_size(zoomed(cx, FIRST_RUN_TITLE))
        .line_height(zoomed(cx, FIRST_RUN_TITLE_LINE))
        .font_semibold()
        .child(t("first_run.title"));
    let hint = div()
        .text_size(zoomed(cx, FIRST_RUN_TEXT))
        .text_color(cx.theme().secondary_foreground)
        .child(t("first_run.subtitle"));
    div()
        .h_flex()
        .gap(zoomed(cx, SPACE_5))
        .child(img(LOGO.clone()).size(zoomed(cx, WELCOME_LOGO)).flex_none())
        .child(
            div()
                .v_flex()
                .flex_1()
                .min_w_0()
                .gap(zoomed(cx, SPACE_1))
                .child(question)
                .child(hint),
        )
}

/// "Continuar" e o link para escolher plugin a plugin.
fn actions(cx: &mut Context<Workspace>) -> Div {
    let button = Button::new("first-run-continue")
        .primary()
        .h(zoomed(cx, WELCOME_BUTTON))
        .px(zoomed(cx, SPACE_3))
        .font_semibold();
    let go = labeled(button, t("first_run.continue"), cx)
        .on_click(cx.listener(|this, _, _, cx| this.finish_first_run(cx)));
    let link = Button::new("first-run-one-by-one").link();
    div()
        .h_flex()
        .mt(zoomed(cx, SPACE_8))
        .gap(zoomed(cx, SPACE_5))
        .child(
            div()
                .debug_selector(|| "first-run-continue".to_owned())
                .child(go),
        )
        .child(labeled(link, t("first_run.one_by_one"), cx))
}

/// O botão de escolha, o nome, a frase e o que vem ligado.
fn description(
    on: bool,
    title: SharedString,
    summary: SharedString,
    list: SharedString,
    cx: &App,
) -> Div {
    let theme = cx.theme();
    let texts = div()
        .v_flex()
        .flex_1()
        .min_w_0()
        .gap(zoomed(cx, SPACE_1P5))
        .child(
            div()
                .text_size(zoomed(cx, TEXT_HEADING))
                .line_height(zoomed(cx, CHOICE_TITLE_LINE))
                .font_semibold()
                .child(title),
        )
        .child(
            div()
                .text_size(zoomed(cx, TEXT_BODY))
                .line_height(relative(SNIPPET_LINE_HEIGHT))
                .text_color(theme.secondary_foreground)
                .child(summary),
        )
        .child(
            div()
                .text_size(zoomed(cx, TEXT_SMALL))
                .line_height(relative(CHOICE_LIST_LINE_HEIGHT))
                .text_color(theme.muted_foreground)
                .child(list),
        );
    div()
        .h_flex()
        .items_start()
        .gap(zoomed(cx, CHOICE_GAP))
        .pt(zoomed(cx, CHOICE_PADDING_TOP))
        .px(zoomed(cx, SPACE_5))
        .pb(zoomed(cx, SPACE_5))
        .child(radio(on, CHOICE_RADIO, cx).bg(theme.background))
        .child(texts)
}

/// O Scriba em miniatura: o trilho, a árvore, a nota e, com tudo, o painel do
/// dia. Só o painel tem texto, que não vai ao leitor de tela.
fn miniature(full: bool, cx: &App) -> Div {
    let theme = cx.theme();
    div()
        .flex()
        .h(zoomed(cx, MINIATURE_HEIGHT))
        .border_b_1()
        .border_color(theme.border)
        .child(strip(full, cx))
        .child(tree(cx))
        .child(page(full, cx))
        .when(full, |this| this.child(day_panel(cx)))
}

/// Os ícones do trilho; o primeiro, marcado.
fn strip(full: bool, cx: &App) -> Div {
    let theme = cx.theme();
    let notes = [IconName::Files, IconName::Search, IconName::Tag];
    let more = [
        IconName::ListChecks,
        IconName::CalendarDays,
        IconName::Network,
        IconName::ChartColumn,
        IconName::Timer,
    ];
    let icons = notes
        .into_iter()
        .chain(more.into_iter().filter(|_| full))
        .enumerate()
        .map(|(index, icon)| {
            let selected = index == 0;
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(zoomed(cx, MINIATURE_ICON_BOX))
                .rounded(px(MINIATURE_ICON_RADIUS))
                .text_color(theme.muted_foreground)
                .when(selected, |this| {
                    this.text_color(theme.foreground).bg(theme.accent)
                })
                .child(Icon::new(icon).size(zoomed(cx, MINIATURE_ICON)))
        });
    div()
        .v_flex()
        .flex_none()
        .items_center()
        .w(zoomed(cx, MINIATURE_STRIP))
        .py(zoomed(cx, SPACE_1P5))
        .gap(zoomed(cx, SPACE_0P5))
        .border_r_1()
        .border_color(theme.border)
        .children(icons)
}

/// Uma linha de texto da miniatura, com `width` da largura.
fn line(width: f32, cx: &App) -> Div {
    div()
        .h(zoomed(cx, MINIATURE_LINE))
        .w(relative(width))
        .rounded_full()
        .bg(cx.theme().input)
}

/// A árvore de arquivos.
fn tree(cx: &App) -> Div {
    div()
        .v_flex()
        .flex_none()
        .w(zoomed(cx, MINIATURE_TREE))
        .py(zoomed(cx, SPACE_3))
        .px(zoomed(cx, SPACE_2P5))
        .gap(zoomed(cx, MINIATURE_GAP))
        .border_r_1()
        .border_color(cx.theme().border)
        .children([0.7, 0.85, 0.6, 0.78, 0.5].map(|width| line(width, cx)))
}

/// A nota aberta.
fn page(full: bool, cx: &App) -> Div {
    let theme = cx.theme();
    div()
        .v_flex()
        .flex_1()
        .min_w_0()
        .py(zoomed(cx, CHOICE_GAP))
        .px(zoomed(cx, SPACE_4))
        .gap(zoomed(cx, MINIATURE_GAP))
        .bg(theme.background)
        // O fundo não é cortado pelo canto do cartão: sem o painel, ele chega lá.
        .when(!full, |this| this.rounded_tr(px(CHOICE_RADIUS - 2.)))
        .child(
            div()
                .h(zoomed(cx, MINIATURE_HEADING))
                .w(relative(0.45))
                .rounded(px(RADIUS_SM))
                .bg(theme.muted_foreground),
        )
        .children([0.94, 0.88, 0.91, 0.4].map(|width| line(width, cx)))
}

/// O painel do dia: três tarefas e um relógio correndo.
fn day_panel(cx: &App) -> Div {
    let theme = cx.theme();
    let (muted, late) = (theme.muted_foreground, theme.danger);
    let tasks = [
        ("first_run.mini.bill", "first_run.mini.bill_due", late),
        ("first_run.mini.plants", "first_run.mini.plants_due", muted),
        ("first_run.mini.report", "first_run.mini.report_due", muted),
    ];
    let rows = tasks.map(|(name, due, color)| {
        div()
            .h_flex()
            .gap(zoomed(cx, MINIATURE_ROW_GAP))
            .child(
                div()
                    .flex_none()
                    .size(zoomed(cx, MINIATURE_CHECK))
                    .rounded(px(MINIATURE_CHECK_RADIUS))
                    .border_1()
                    .border_color(muted),
            )
            .child(div().flex_1().min_w_0().truncate().child(t(name)))
            .child(div().text_color(color).child(t(due)))
    });
    let clock = div()
        .h_flex()
        .gap(zoomed(cx, MINIATURE_ROW_GAP))
        .mt(zoomed(cx, SPACE_1))
        .py(zoomed(cx, MINIATURE_ROW_GAP))
        .px(zoomed(cx, SPACE_2))
        .rounded(px(RADIUS_MD))
        .bg(theme.accent)
        .text_size(zoomed(cx, TEXT_CAPTION))
        .text_color(theme.foreground)
        .child(
            Icon::new(IconName::Timer)
                .size(zoomed(cx, MINIATURE_ICON))
                .text_color(theme.link),
        )
        .child("24:10");
    div()
        .v_flex()
        .flex_none()
        .w(zoomed(cx, MINIATURE_PANEL))
        .p(zoomed(cx, SPACE_3))
        .gap(zoomed(cx, MINIATURE_GAP))
        .border_l_1()
        .border_color(theme.border)
        .text_size(zoomed(cx, MINIATURE_TEXT))
        .text_color(theme.secondary_foreground)
        .child(div().font_semibold().child(t("first_run.mini.today")))
        .children(rows)
        .child(clock)
}
