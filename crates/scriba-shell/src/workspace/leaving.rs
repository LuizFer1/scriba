//! Antes de a janela fechar, o app sair ou o vault trocar: os serviços terminam
//! o que precisa da janela, como pôr uma gravação na nota, e só então se grava o
//! que falta.

use std::time::Duration;

use gpui_kit::*;

use super::Workspace;
use super::tabs::Then;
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
        let pending = runtime::exiting(cx);
        self.save_after(pending, window, cx, then);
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
