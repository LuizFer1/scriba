//! Diálogo de evento e as mudanças em notas de evento: criar, editar a série
//! e abrir a nota. O formulário fica em [`form`].

use crate::theme::metrics::{
    EVENT_DIALOG_TOP, EVENT_DIALOG_WIDTH, FIELD_ERROR_ICON, RADIUS_XL, TextCaption as _,
};
use gpui_kit::assets::IconName;
use gpui_kit::component::input::Input;
use gpui_kit::component::{ActiveTheme as _, Icon, WindowExt as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_core::vault::VaultPath;
use scriba_features::time::events::Event;

use super::{Services, host, notice};
use crate::i18n::t;
use crate::workspace::Workspace;

mod form;
pub use form::EventForm;

/// Muda a nota de um evento a partir do texto atual dela (aba ou arquivo).
/// `change` recebe o evento como está agora. Erros são chaves de `locales/`.
pub fn change_event(
    workspace: &mut Workspace,
    path: &VaultPath,
    change: impl FnOnce(&Event) -> Option<Event>,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> Result<(), &'static str> {
    let mut outcome = Err("calendar.error.unreadable");
    let mut written = None;
    workspace
        .edit_note(
            path,
            |source| {
                let Ok(Some(current)) = Event::from_note(source) else {
                    return source.to_owned();
                };
                match change(&current) {
                    Some(next) => {
                        outcome = Ok(());
                        let text = next.apply_to(source);
                        written = Some(text.clone());
                        text
                    }
                    None => {
                        outcome = Err("calendar.error.invalid");
                        source.to_owned()
                    }
                }
            },
            window,
            cx,
        )
        .map_err(|_| "calendar.error.write")?;
    if let Some(text) = written {
        // No salvamento manual o arquivo não muda ainda; as vistas, sim.
        let scan = cx.global::<Services>().scan.clone();
        scan.update(cx, |scan, cx| scan.put(path, &text, cx));
    }
    outcome
}

/// O que o diálogo edita.
pub enum Target {
    /// Um evento que ainda não tem nota.
    New(Event),
    Existing(VaultPath),
}

/// A mensagem de erro de um campo: ícone e texto em danger.
pub fn field_error(key: &str, selector: &'static str, cx: &App) -> Div {
    let danger = cx.theme().danger;
    h_flex()
        .debug_selector(move || selector.to_owned())
        .gap_1()
        .items_center()
        .text_color(danger)
        // O círculo de alerta de 13 px dos erros de campo no desenho.
        .child(Icon::new(IconName::CircleAlert).size(px(FIELD_ERROR_ICON)))
        .child(div().text_caption().child(t(key)))
}

/// A borda danger num campo errado; sem o anel de foco, que a cobriria.
pub fn marked(input: Input, invalid: bool, cx: &App) -> Input {
    input.when(invalid, |input| {
        input.border_color(cx.theme().danger).focus_bordered(false)
    })
}

/// A borda danger de um campo com erro.
pub fn invalid_border(field: Div, invalid: bool, cx: &App) -> Div {
    field.when(invalid, |field| {
        field
            .border_1()
            .border_color(cx.theme().danger)
            .rounded_md()
    })
}

/// Abre o diálogo. Devolve o formulário, para quem quiser observá-lo.
pub fn open_event_dialog(
    target: Target,
    window: &mut Window,
    cx: &mut App,
) -> Option<Entity<EventForm>> {
    let workspace = host::workspace(cx)?.upgrade()?;
    let (path, base) = match target {
        Target::New(event) => (None, event),
        Target::Existing(path) => {
            let read = workspace.read(cx).read_note(&path, cx);
            let event = read.ok().and_then(|text| Event::from_note(&text).ok()?);
            let Some(event) = event else {
                notice(window, cx, "calendar.error.unreadable");
                workspace.update(cx, |workspace, cx| {
                    workspace.open_at(&path, None, window, cx);
                });
                return None;
            };
            (Some(path), event)
        }
    };
    let form = cx.new(|cx| EventForm::new(path, base, window, cx));
    let shown = form.clone();
    window.open_dialog(cx, move |dialog, _, cx| {
        let (form, submit) = (shown.clone(), shown.clone());
        let theme = cx.theme();
        // Cabeçalho, corpo e rodapé são do formulário, com as divisórias do
        // desenho; a caixa do kit fica sem recuo e sem o botão de fechar.
        dialog
            .w(px(EVENT_DIALOG_WIDTH))
            .margin_top(px(EVENT_DIALOG_TOP))
            .p_0()
            .close_button(false)
            .bg(theme.popover)
            .border_color(theme.input)
            .rounded(px(RADIUS_XL))
            .content(move |content, _, _| content.child(form.clone()))
            .on_ok(move |_, window, cx| submit.update(cx, |form, cx| form.confirm(window, cx)))
    });
    Some(form)
}
