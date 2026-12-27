//! Os formulários de quem assina e do endereço, pedidos numa sincronização ou
//! nas configurações.

use std::path::{Path, PathBuf};

use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{ActiveTheme as _, StyledExt as _, WindowExt as _};
use gpui_kit::*;
use scriba_shell::app::zoomed;
use scriba_shell::i18n::t;
use scriba_shell::theme::metrics::*;
use scriba_shell::ui::question::button;

use crate::questions::{answer, dismiss, footer, open, title};
use crate::service::Job;
use crate::{Git, GitError, Identity, Mode, shared};

/// Quem assina, pedido nas configurações: grava sem sincronizar.
pub(crate) fn edit_signer(current: Option<Identity>, window: &mut Window, cx: &mut App) {
    let vault = shared(cx).read(cx).vault().map(Path::to_owned);
    if let Some(vault) = vault {
        signer(vault, None, current, window, cx);
    }
}

struct SignerForm {
    vault: PathBuf,
    /// Como sincronizar depois de assinar; nenhum só grava.
    then: Option<Mode>,
    name: Entity<InputState>,
    email: Entity<InputState>,
}

impl SignerForm {
    /// Com os dois campos preenchidos, assina e sincroniza.
    fn submit(&self, cx: &mut App) -> bool {
        let value = |field: &Entity<InputState>| field.read(cx).value().trim().to_owned();
        let identity = Identity {
            name: value(&self.name),
            email: value(&self.email),
        };
        if identity.name.is_empty() || identity.email.is_empty() {
            return false;
        }
        match self.then {
            Some(mode) => answer(&self.vault, mode, Job::Sign(identity), cx),
            None => configure(&self.vault, cx, move |git| {
                git.set_identity(&identity.name, &identity.email)
            }),
        }
        true
    }
}

pub(crate) fn signer(
    vault: PathBuf,
    then: Option<Mode>,
    current: Option<Identity>,
    window: &mut Window,
    cx: &mut App,
) {
    let (name, email) = current.map_or_else(Default::default, |one| (one.name, one.email));
    let name = cx.new(|cx| InputState::new(window, cx).default_value(name));
    let email = cx.new(|cx| InputState::new(window, cx).default_value(email));
    let form = cx.new(|_| SignerForm {
        vault,
        then,
        name: name.clone(),
        email,
    });
    let on_ok = |form: &Entity<SignerForm>, _: &mut Window, cx: &mut App| {
        form.update(cx, |form, cx| form.submit(cx))
    };
    open(form, on_ok, window, cx);
    name.update(cx, |input, cx| input.focus(window, cx));
}

impl Render for SignerForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let field = |label, state, selector| field(label, state, selector, cx);
        let fields = div()
            .h_flex()
            .gap(zoomed(cx, SPACE_3))
            .child(field("git.ask.name", &self.name, "git-signer-name"))
            .child(field("git.ask.email", &self.email, "git-signer-email"));
        let (ok, cancel) = match self.then {
            Some(_) => ("git.ask.continue", "git.ask.later"),
            None => ("git.ask.save", "dialog.cancel"),
        };
        let go = button("git-sign", t(ok), cx)
            .primary()
            .font_semibold()
            .on_click(cx.listener(|this, _, window, cx| {
                if this.submit(cx) {
                    window.close_dialog(cx);
                }
            }));
        let later = dismiss("git-later", cancel, cx);
        div()
            .v_flex()
            .debug_selector(|| "git-ask-signer".to_owned())
            .gap(zoomed(cx, SPACE_3))
            .child(title(t("git.ask.signer"), cx))
            .child(fields)
            .child(footer([later, ("git-sign", go)], cx))
    }
}

/// Um campo com o nome em cima.
fn field(label: &str, state: &Entity<InputState>, selector: &'static str, cx: &App) -> Div {
    div()
        .v_flex()
        .flex_1()
        .gap(zoomed(cx, SPACE_1))
        .debug_selector(move || selector.to_owned())
        .child(
            div()
                .text_size(zoomed(cx, TEXT_SMALL))
                .text_color(cx.theme().secondary_foreground)
                .child(t(label)),
        )
        .child(Input::new(state))
}

/// Muda o repositório, se o vault da pergunta ainda é o aberto.
fn configure(
    vault: &Path,
    cx: &mut App,
    change: impl FnOnce(&Git) -> Result<(), GitError> + Send + 'static,
) {
    let service = shared(cx);
    if service.read(cx).vault() == Some(vault) {
        service.update(cx, |service, cx| service.configure(change, cx));
    }
}

struct AddressForm {
    vault: PathBuf,
    /// O que o campo mostrava ao abrir, sem a senha.
    shown: String,
    address: Entity<InputState>,
}

impl AddressForm {
    /// Grava o endereço, se mudou: o mostrado não tem a senha do que está lá.
    fn submit(&self, cx: &mut App) -> bool {
        let address = self.address.read(cx).value().trim().to_owned();
        if address.is_empty() {
            return false;
        }
        if address != self.shown {
            configure(&self.vault, cx, move |git| git.set_remote(&address));
        }
        true
    }
}

/// Para onde o vault vai, pedido nas configurações.
pub(crate) fn edit_address(current: Option<String>, window: &mut Window, cx: &mut App) {
    let Some(vault) = shared(cx).read(cx).vault().map(Path::to_owned) else {
        return;
    };
    let shown = current.unwrap_or_default();
    let address = cx.new(|cx| InputState::new(window, cx).default_value(shown.clone()));
    let form = cx.new(|_| AddressForm {
        vault,
        shown,
        address: address.clone(),
    });
    let on_ok = |form: &Entity<AddressForm>, _: &mut Window, cx: &mut App| {
        form.update(cx, |form, cx| form.submit(cx))
    };
    open(form, on_ok, window, cx);
    address.update(cx, |input, cx| input.focus(window, cx));
}

impl Render for AddressForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let save = button("git-address-save", t("git.ask.save"), cx)
            .primary()
            .font_semibold()
            .on_click(cx.listener(|this, _, window, cx| {
                if this.submit(cx) {
                    window.close_dialog(cx);
                }
            }));
        let cancel = dismiss("git-later", "dialog.cancel", cx);
        div()
            .v_flex()
            .debug_selector(|| "git-ask-address".to_owned())
            .gap(zoomed(cx, SPACE_3))
            .child(title(t("git.settings.address"), cx))
            .child(field(
                "git.settings.address.help",
                &self.address,
                "git-address-field",
                cx,
            ))
            .child(footer([cancel, ("git-address-save", save)], cx))
    }
}
