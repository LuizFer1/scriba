//! A transcrição e o download de um modelo na barra de status, com a página e a
//! nota fechadas ou não.

use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_shell::app::zoomed;
use scriba_shell::i18n::tf;
use scriba_shell::plugins::Registrar;
use scriba_shell::settings_page::SettingsView;
use scriba_shell::theme::metrics::{RECORD_NOTE_WIDTH, SPACE_2, STATUS_ICON};
use scriba_shell::views::host::{self, StatusItem};

use super::texts;
use crate::labels::{audio_name, tabular};
use crate::settings::TITLE;
use crate::transcribe::{Desk, DownloadError, Stage, State};

pub(crate) fn register(cx: &mut Registrar) {
    let items = [
        (
            "transcription",
            6,
            transcription as fn(&mut Window, &mut App) -> _,
        ),
        ("model-download", 7, download),
    ];
    for (id, order, render) in items {
        host::register_status_item(cx, StatusItem { id, order, render });
    }
}

/// O ícone, o texto e, em destaque, quanto já foi. Clicar leva aonde se
/// acompanha.
fn item(
    id: &'static str,
    icon: IconName,
    color: Hsla,
    (text, percent): (SharedString, Option<String>),
    cx: &App,
) -> Stateful<Div> {
    let theme = cx.theme();
    let shown = format!("{id}-{text}-{}", percent.as_deref().unwrap_or_default());
    div()
        .id(id)
        .debug_selector(move || id.to_owned())
        .role(Role::Button)
        .aria_label(text.clone())
        .h_flex()
        .gap(zoomed(cx, SPACE_2))
        .cursor_pointer()
        .text_color(theme.foreground)
        .child(
            Icon::new(icon)
                .flex_none()
                .size(zoomed(cx, STATUS_ICON))
                .text_color(color),
        )
        .child(
            div()
                .debug_selector(move || shown)
                .max_w(zoomed(cx, RECORD_NOTE_WIDTH))
                .truncate()
                .child(text),
        )
        .children(percent.map(|percent| {
            div()
                .flex_none()
                .font_semibold()
                .font_features(tabular())
                .child(percent)
        }))
}

fn transcription(_: &mut Window, cx: &mut App) -> Option<AnyElement> {
    let desk = Desk::opened(cx)?;
    let queue = desk.queue.read(cx);
    let ticket = queue.active()?;
    let name = audio_name(&ticket.request.file);
    // Sem saber quanto o áudio dura, ainda não há porcentagem.
    let (key, percent) = match ticket.stage {
        Stage::Separating => ("transcribe.status.separating", Some(ticket.percent())),
        Stage::Hearing => ("transcribe.status", Some(ticket.percent())),
        _ => ("transcribe.status.loading", None),
    };
    let text = tf(key, &[("name", &name)]);
    let percent = percent.map(|percent| format!("{percent}%"));
    let waiting = queue.waiting();
    let muted = cx.theme().muted_foreground;
    let icon = IconName::Captions;
    let item = item("status-transcription", icon, muted, (text, percent), cx)
        .when(waiting > 0, |this| {
            let text = tf("transcribe.status.more", &[("count", &waiting.to_string())]);
            let more = div().flex_none().text_color(muted).child(text);
            this.child(more.debug_selector(move || format!("status-waiting-{waiting}")))
        })
        // Depois do clique: dentro dele a janela já está em uso.
        .on_click(|_, _, cx| cx.defer(show_note));
    Some(item.into_any_element())
}

/// A nota do áudio que está sendo transcrito.
fn show_note(cx: &mut App) {
    let Some(desk) = Desk::opened(cx) else {
        return;
    };
    let Some(request) = desk.queue.read(cx).active().map(|one| one.request.clone()) else {
        return;
    };
    let _ = request.window.update(cx, |_, window, cx| {
        request.workspace.update(cx, |workspace, cx| {
            workspace.show_embed(&request.place(), &request.file, window, cx);
        })
    });
}

fn download(_: &mut Window, cx: &mut App) -> Option<AnyElement> {
    let desk = Desk::opened(cx)?;
    let library = desk.library.read(cx);
    let model = library.arriving()?;
    let name = texts::of("name", model);
    let say = |key: &str| tf(key, &[("name", &name)]);
    let theme = cx.theme();
    let (icon, color) = (IconName::Download, theme.muted_foreground);
    let (icon, color, shown) = match library.state(model) {
        State::Downloading { received } => {
            let percent = texts::percent(texts::fraction(received, model));
            let text = say("transcribe.status.download");
            (icon, color, (text, Some(percent)))
        }
        State::Checking => (icon, color, (say("transcribe.status.checking"), None)),
        State::Failed(error) => {
            let text = say(match error {
                DownloadError::Damaged => "transcribe.status.damaged",
                _ => "transcribe.status.failed",
            });
            (IconName::TriangleAlert, theme.warning, (text, None))
        }
        State::Missing { .. } | State::Ready => return None,
    };
    let item =
        item("status-model", icon, color, shown, cx).on_click(|_, _, cx| cx.defer(show_models));
    Some(item.into_any_element())
}

/// A seção das configurações, que diz o que houve com cada download.
fn show_models(cx: &mut App) {
    if let Some(desk) = Desk::opened(cx) {
        desk.library
            .update(cx, |library, cx| library.failure_seen(cx));
    }
    host::with_workspace(cx, |workspace, window, cx| {
        workspace.open_view("settings", window, cx);
        if let Some(view) = workspace.panel::<SettingsView>("settings") {
            view.update(cx, |view, cx| view.show_page(TITLE, window, cx));
        }
    });
}
