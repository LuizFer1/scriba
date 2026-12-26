//! A primeira abertura: antes das boas-vindas, quem nunca abriu o Scriba
//! escolhe com o que começar.

mod choice;
mod one_by_one;

use std::collections::BTreeMap;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, StyledExt as _};
use gpui_kit::*;

use super::Workspace;
use super::welcome::opening_screen;
use crate::app::{self, zoomed};
use crate::i18n::t;
use crate::plugins;
use crate::theme::metrics::*;
use crate::views::header::labeled;

/// A pergunta da primeira abertura nesta janela.
pub(super) struct FirstRun {
    /// A escolha marcada: tudo ou, se falso, só notas.
    full: bool,
    notes_card: FocusHandle,
    full_card: FocusHandle,
    /// A escolha plugin a plugin, ainda sem gravar; com ela, a tela é a de um
    /// a um.
    draft: Option<BTreeMap<String, bool>>,
    /// O foco da tela de um a um, de onde o Tab parte.
    each: FocusHandle,
    /// A janela abriu para atender um pedido: a pergunta fica para a próxima
    /// abertura.
    postponed: bool,
}

impl FirstRun {
    pub(super) fn new(cx: &App) -> Self {
        let card = || cx.focus_handle().tab_stop(true);
        Self {
            full: true,
            notes_card: card(),
            full_card: card(),
            draft: None,
            each: cx.focus_handle(),
            postponed: false,
        }
    }

    pub(super) fn postpone(&mut self) {
        self.postponed = true;
    }

    fn card(&self, full: bool) -> &FocusHandle {
        if full {
            &self.full_card
        } else {
            &self.notes_card
        }
    }
}

impl Workspace {
    /// A tela sem vault: a pergunta da primeira abertura ou, respondida, as
    /// boas-vindas.
    pub(super) fn render_without_vault(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.first_run.postponed || !app::settings(cx).choose_plugins {
            return self.render_welcome(cx);
        }
        // Só a raiz com o foco: a tela acabou de aparecer (ou o clique foi no
        // vazio), e o teclado vai para o cartão marcado ou para a tela de um a
        // um.
        if self.focus.is_focused(window) {
            let target = match self.first_run.draft {
                Some(_) => self.first_run.each.clone(),
                None => self.first_run.card(self.first_run.full).clone(),
            };
            window.defer(cx, move |window, cx| window.focus(&target, cx));
        }
        match &self.first_run.draft {
            Some(draft) => self.render_one_by_one(draft, cx),
            None => self.render_choice(window, cx),
        }
    }

    /// Marca a escolha e leva o foco ao cartão dela.
    fn pick_start(&mut self, full: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.first_run.full = full;
        window.focus(self.first_run.card(full), cx);
        cx.notify();
    }

    /// Passa à tela de um a um, a partir da escolha marcada.
    fn open_one_by_one(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.first_run.draft = Some(plugins::profile(cx, self.first_run.full));
        window.focus(&self.first_run.each, cx);
        cx.notify();
    }

    /// Liga ou desliga um plugin só no rascunho.
    fn mark_plugin(&mut self, id: &str, on: bool, cx: &mut Context<Self>) {
        if let Some(draft) = &mut self.first_run.draft {
            plugins::mark(cx, draft, id, on);
            cx.notify();
        }
    }

    /// Volta aos cartões, sem gravar o rascunho.
    fn back_to_choice(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.first_run.draft = None;
        self.pick_start(self.first_run.full, window, cx);
    }

    /// Grava o rascunho ou, sem ele, a escolha marcada; a janela se refaz com
    /// as boas-vindas.
    fn finish_first_run(&mut self, cx: &mut Context<Self>) {
        let draft = self.first_run.draft.take();
        let choices = draft.unwrap_or_else(|| plugins::profile(cx, self.first_run.full));
        plugins::choose(cx, &choices);
    }
}

/// A moldura das duas telas: a coluna centrada e, sob ela, os botões. Sem
/// altura para tudo, o espaço de cima encolhe e a coluna rola; os botões ficam
/// sempre à vista.
fn screen(id: &'static str, column: Div, actions: Div, cx: &App) -> AnyElement {
    let centered = |child: Div| {
        div()
            .flex()
            .justify_center()
            .px(zoomed(cx, SPACE_6))
            .child(child.w_full().max_w(zoomed(cx, FIRST_RUN_WIDTH)))
    };
    let top = div()
        .h(zoomed(cx, FIRST_RUN_TOP))
        .min_h(zoomed(cx, SPACE_6))
        .flex_shrink(1000.);
    let scroll = div()
        .id(id)
        .debug_selector(move || id.to_owned())
        .min_h_0()
        .overflow_y_scroll()
        .child(centered(column.v_flex()).pb(zoomed(cx, SPACE_4)));
    let actions = centered(actions.h_flex())
        .flex_none()
        .py(zoomed(cx, SPACE_4));
    opening_screen(div().child(top).child(scroll).child(actions), cx)
}

/// O título de uma das telas e, sob ele, a frase.
fn title_and_hint(title: SharedString, hint: SharedString, cx: &App) -> Div {
    let title = div()
        .text_size(zoomed(cx, FIRST_RUN_TITLE))
        .line_height(zoomed(cx, FIRST_RUN_TITLE_LINE))
        .font_semibold()
        .child(title);
    let hint = div()
        .text_size(zoomed(cx, FIRST_RUN_TEXT))
        .text_color(cx.theme().secondary_foreground)
        .child(hint);
    div()
        .v_flex()
        .flex_1()
        .min_w_0()
        .gap(zoomed(cx, SPACE_1))
        .child(title)
        .child(hint)
}

/// "Continuar", que grava o que a tela mostra.
fn continue_button(cx: &mut Context<Workspace>) -> Div {
    let button = Button::new("first-run-continue")
        .primary()
        .h(zoomed(cx, WELCOME_BUTTON))
        .px(zoomed(cx, SPACE_3))
        .font_semibold();
    let button = labeled(button, t("first_run.continue"), cx)
        .on_click(cx.listener(|this, _, _, cx| this.finish_first_run(cx)));
    div()
        .debug_selector(|| "first-run-continue".to_owned())
        .child(button)
}
