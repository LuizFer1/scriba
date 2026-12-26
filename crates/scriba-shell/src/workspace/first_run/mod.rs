//! A primeira abertura: antes das boas-vindas, quem nunca abriu o Scriba
//! escolhe com o que começar.

mod choice;

use gpui_kit::*;

use super::Workspace;
use crate::{app, plugins};

/// A pergunta da primeira abertura nesta janela.
pub(super) struct FirstRun {
    /// A escolha marcada: tudo ou, se falso, só notas.
    full: bool,
    notes_card: FocusHandle,
    full_card: FocusHandle,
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
        // vazio), e o teclado vai para o cartão marcado.
        if self.focus.is_focused(window) {
            let card = self.first_run.card(self.first_run.full).clone();
            window.defer(cx, move |window, cx| window.focus(&card, cx));
        }
        self.render_choice(window, cx)
    }

    /// Marca a escolha e leva o foco ao cartão dela.
    fn pick_start(&mut self, full: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.first_run.full = full;
        window.focus(self.first_run.card(full), cx);
        cx.notify();
    }

    /// Grava a escolha marcada; a janela se refaz com as boas-vindas.
    fn finish_first_run(&mut self, cx: &mut Context<Self>) {
        let choices = plugins::profile(cx, self.first_run.full);
        plugins::choose(cx, &choices);
    }
}
