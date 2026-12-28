//! Antes de a janela fechar, o app sair ou o vault trocar: os serviços terminam
//! o que precisa da janela, como pôr uma gravação na nota, e só então se grava o
//! que falta. Para sair, quem tem algo a perder pergunta primeiro.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::WindowExt as _;
use gpui_kit::*;

use super::Workspace;
use super::dialogs::ask_first;
use super::tabs::Then;
use crate::plugins::Question;
use crate::views::runtime;

/// Quanto esperar pelos serviços antes de seguir assim mesmo.
const WAIT: Duration = Duration::from_secs(10);

impl Workspace {
    /// Para sair de tudo o que está aberto: espera os serviços, grava as abas,
    /// perguntando se preciso, e roda `then`.
    pub(crate) fn with_all_saved(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: Then,
    ) {
        let pending = runtime::leaving(cx);
        self.save_after(pending, window, cx, then);
    }

    /// Como [`Self::with_all_saved`], para sair do app.
    pub(crate) fn with_all_saved_to_exit(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: Then,
    ) {
        let leave = |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            let pending = runtime::exiting(cx);
            this.save_after(pending, window, cx, then);
        };
        match runtime::question_before_exit(cx) {
            Some(question) => self.ask_to_exit(question, window, cx, Box::new(leave)),
            None => leave(self, window, cx),
        }
    }

    /// Pergunta e, se a resposta for sair, roda `then`. Com outro diálogo aberto,
    /// ele vem antes: nada acontece.
    pub(super) fn ask_to_exit(
        &mut self,
        question: Question,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: Then,
    ) {
        if window.has_active_dialog(cx) {
            return;
        }
        let workspace = cx.weak_entity();
        let then = RefCell::new(Some(then));
        let go = move |window: &mut Window, cx: &mut App| {
            let Some(then) = then.take() else { return };
            let _ = workspace.update(cx, |this, cx| then(this, window, cx));
        };
        let again = runtime::question_before_exit;
        ask_first("exit-ask", question, again, Rc::new(go), window, cx);
    }

    fn save_after(
        &mut self,
        pending: Vec<Task<()>>,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: Then,
    ) {
        let save = |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            this.with_saved(this.tab_ids(), window, cx, then)
        };
        if pending.is_empty() {
            save(self, window, cx);
        } else {
            self.after(pending, window, cx, Box::new(save));
        }
    }

    /// Roda `then` quando `pending` acabar, ou depois de 10 s. O que não acabou
    /// continua.
    pub(crate) fn after(
        &mut self,
        pending: Vec<Task<()>>,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: Then,
    ) {
        let (done, finished) = async_channel::bounded::<()>(1);
        let limit = cx.background_executor().timer(WAIT);
        let late = done.clone();
        cx.spawn(async move |_, _| {
            limit.await;
            let _ = late.try_send(());
        })
        .detach();
        cx.spawn(async move |_, _| {
            for task in pending {
                task.await;
            }
            let _ = done.try_send(());
        })
        .detach();
        cx.spawn_in(window, async move |this, cx| {
            let _ = finished.recv().await;
            let _ = this.update_in(cx, then);
        })
        .detach();
    }
}
