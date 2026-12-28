//! O que as configurações pedem ao serviço: gravar escolhas, mudar o
//! repositório e receber ao abrir.

use std::path::Path;

use gpui_kit::component::WindowExt as _;
use gpui_kit::*;
use scriba_core::vault::vault_key;
use scriba_shell::views::host;

use super::{GitService, job, shared, sync};
use crate::choices::Choices;
use crate::{Git, GitError, Mode, warnings};

impl GitService {
    /// Sincroniza o vault recém-aberto, se pedido: depois, com a janela livre.
    pub(super) fn receive_on_open(&self, cx: &mut Context<Self>) {
        let vault = self.vault.as_deref();
        if vault.is_some_and(|vault| Choices::read(cx).receives_on_open(vault)) {
            cx.defer(|cx| {
                host::with_workspace(cx, |workspace, window, cx| {
                    // Como no relógio: com uma pergunta aberta, ela vem primeiro.
                    if !window.has_active_dialog(cx) {
                        sync(workspace, Mode::Automatic, window, cx)
                    }
                });
            });
        }
    }

    /// Muda a configuração do repositório, fora da thread da interface, e relê.
    /// Diz se aceitou: com uma sincronização em curso, não. Com `new_address`,
    /// o que se sabia das sincronizações era do endereço de antes.
    pub(crate) fn configure(
        &mut self,
        new_address: bool,
        change: impl FnOnce(&Git) -> Result<(), GitError> + Send + 'static,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some((vault, find)) = self.ready(cx) else {
            job::tell_later(Some(warnings::not_saved(None)), cx);
            return false;
        };
        let root = vault.clone();
        let work = cx.background_spawn(async move { change(&find(&root)?.git) });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.vault.as_ref() == Some(&vault) {
                    match result {
                        Err(error) => job::tell_later(Some(warnings::not_saved(Some(&error))), cx),
                        Ok(()) if new_address => {
                            (this.stop, this.warned, this.last) = (None, None, None);
                            job::tell_later(None, cx);
                            cx.notify();
                        }
                        Ok(()) => {}
                    }
                }
                this.refresh(cx);
            });
        })
        .detach();
        true
    }
}

/// Grava uma escolha sobre o vault aberto.
pub(crate) fn choose(cx: &mut App, change: impl FnOnce(&mut Choices, String)) {
    let vault = shared(cx).read(cx).vault.clone();
    if let Some(vault) = vault {
        change_choices(&vault, cx, change);
    }
}

pub(crate) fn change_choices(
    vault: &Path,
    cx: &mut App,
    change: impl FnOnce(&mut Choices, String),
) {
    let Some(key) = vault_key(vault) else {
        return;
    };
    let mut choices = Choices::read(cx);
    change(&mut choices, key);
    choices.write(cx);
}
