//! A seção "Transcrição" da página "Notas de áudio": os dois modelos com o que
//! cada um gasta, a língua do áudio, o jeito de escrever e quem fala.

use gpui_kit::assets::IconName;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, StyledExt as _, ThemeStyled as _, WindowExt as _,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_shell::app::{self, zoomed};
use scriba_shell::i18n::{t, tf};
use scriba_shell::settings_page::model::{Row, Section, keywords};
use scriba_shell::settings_page::parts;
use scriba_shell::theme::metrics::{
    AUDIO_NOTICE_ICON, HELP_LINE_HEIGHT, MODEL_ACTIONS, MODEL_BUTTON, MODEL_ROW_Y, MODEL_STAT,
    PLUGIN_OFF_LINE_HEIGHT, RADIUS_MD, SETTINGS_SELECT, SPACE_0P5, SPACE_1, SPACE_1P5, SPACE_2,
    SPACE_2P5, SPACE_3, SPACE_4, STATUS_ICON, TEXT_BODY, TEXT_CAPTION, TEXT_SMALL,
};

use super::parts::{bar, choice, heading, once, ringed, small};
use super::texts;
use crate::labels::tabular;
use crate::transcribe::{
    Desk, DownloadError, LANGUAGES, Library, Model, State, choose, separate, spoken,
};

const TITLE: &str = "settings.audio.transcription";
const HELP: &str = "settings.audio.transcription.help";
const SEPARATE: &str = "settings.audio.separate";
const SEPARATE_HELP: &str = "settings.audio.separate.help";
const NOTE: &str = "settings.audio.transcription.note";

/// `None` se este app não transcreve (os testes que não instalam nada).
pub(crate) fn section(cx: &App) -> Option<Section> {
    let desk = Desk::opened(cx)?;
    if !desk.able {
        let warning = Row::new(keywords(TITLE, None), |_, cx| unable(cx));
        return Some(Section::card(TITLE, vec![warning]).explained(HELP, None));
    }
    let models = desk.library.read(cx).models;
    let mut rows: Vec<Row> = models.iter().map(|model| model_row(&desk, model)).collect();
    rows.push(Row::option(
        "settings.audio.language",
        Some("settings.audio.language.help"),
        |_, cx| language(cx),
    ));
    rows.push(Row::option(
        "settings.audio.clean",
        Some("settings.audio.clean.help"),
        |_, cx| clean(cx),
    ));
    rows.push(voices_row(&desk));
    Some(Section::card(TITLE, rows).explained(HELP, Some(NOTE)))
}

/// O aviso de que este computador não transcreve.
fn unable(cx: &App) -> Div {
    let theme = cx.theme();
    div()
        .debug_selector(|| "transcribe-unable".to_owned())
        .flex()
        .gap(zoomed(cx, SPACE_3))
        .px(zoomed(cx, SPACE_4))
        .py(zoomed(cx, MODEL_ROW_Y))
        .text_size(zoomed(cx, TEXT_BODY))
        .line_height(relative(PLUGIN_OFF_LINE_HEIGHT))
        .text_color(theme.secondary_foreground)
        .child(
            Icon::new(IconName::TriangleAlert)
                .flex_none()
                .mt(zoomed(cx, SPACE_0P5))
                .size(zoomed(cx, AUDIO_NOTICE_ICON))
                .text_color(theme.warning),
        )
        .child(div().flex_1().min_w_0().child(t("transcribe.no_avx2")))
}

/// Separar quem fala, com o modelo que faz isso.
fn voices_row(desk: &Desk) -> Row {
    let desk = desk.clone();
    let words = keywords(SEPARATE, Some(SEPARATE_HELP));
    Row::new(words, move |_, cx| draw_voices(&desk, cx))
}

fn draw_voices(desk: &Desk, cx: &App) -> Div {
    let library = desk.library.read(cx);
    let model = library.voices;
    let state = library.state(model);
    let missing = matches!(
        state,
        State::Missing { received: 0 } | State::Failed(DownloadError::NoSpace { .. })
    );
    let costs = || {
        div()
            .mt(zoomed(cx, SPACE_2))
            .child(t("settings.audio.separate.costs"))
    };
    let help = parts::help(t(SEPARATE_HELP), cx)
        .v_flex()
        .when(missing, |this| this.child(costs()))
        .children(progress(library, model, cx))
        .when(missing, |this| {
            this.child(source(model, cx).mt(zoomed(cx, SPACE_0P5)))
        });
    let control = div()
        .h_flex()
        .gap(zoomed(cx, SPACE_3))
        .children(actions(desk, model, state, cx))
        .when(state == State::Ready, |this| this.child(separates(cx)));
    let row = parts::option_row(
        t(SEPARATE),
        Some(help.into_any_element()),
        control.into_any_element(),
        cx,
    );
    row.debug_selector(move || format!("model-{}-{}", model.id, state_name(state)))
        .items_start()
}

fn model_row(desk: &Desk, model: &'static Model) -> Row {
    let mut words = keywords(TITLE, None);
    words.extend(["name", "fit"].map(|part| texts::of(part, model)));
    words.push(model.name.into());
    let desk = desk.clone();
    Row::new(words, move |window, cx| {
        draw_model(&desk, model, window, cx)
    })
}

fn draw_model(desk: &Desk, model: &'static Model, window: &mut Window, cx: &mut App) -> Div {
    let library = desk.library.clone();
    let focus = window
        .use_keyed_state(model.id, cx, |_, cx| {
            // A página abriu: outro Scriba pode ter baixado ou apagado.
            cx.defer(move |cx| library.update(cx, Library::refresh));
            cx.focus_handle().tab_stop(true)
        })
        .read(cx)
        .clone();
    let library = desk.library.read(cx);
    let state = library.state(model);
    let on = library.chosen(cx) == model;
    let recommended = library.models[0].id == model.id;
    let muted = cx.theme().muted_foreground;
    let body = div()
        .v_flex()
        .child(heading(model, recommended, cx))
        .child(
            div()
                .text_size(zoomed(cx, TEXT_SMALL))
                .line_height(relative(HELP_LINE_HEIGHT))
                .text_color(muted)
                .child(texts::of("fit", model)),
        )
        .child(stats(model, cx))
        .children(progress(library, model, cx))
        .child(source(model, cx));
    let selector = format!("model-{}", model.id);
    let ring = ringed(&focus, window);
    let area = choice(selector, texts::spoken(model), on, &focus, body, cx)
        .rounded(px(RADIUS_MD))
        .when(ring, |this| this.focus_ring_style(window, cx))
        .on_click(move |_, _, cx| choose(model, cx));
    div()
        .debug_selector(move || format!("model-{}-{}", model.id, state_name(state)))
        .flex()
        .items_start()
        .gap(zoomed(cx, SPACE_3))
        .px(zoomed(cx, SPACE_4))
        .py(zoomed(cx, MODEL_ROW_Y))
        .child(area)
        .child(
            div()
                .flex()
                .flex_col()
                .flex_none()
                .items_end()
                .gap(zoomed(cx, SPACE_1))
                // Em outra língua, ou com outra fonte, o botão pode ser maior.
                .min_w(zoomed(cx, MODEL_ACTIONS))
                .children(actions(desk, model, state, cx)),
        )
}

/// O estado no seletor dos testes.
fn state_name(state: State) -> &'static str {
    match state {
        State::Missing { received: 0 } => "missing",
        State::Missing { .. } => "stopped",
        State::Downloading { .. } => "downloading",
        State::Checking => "checking",
        State::Ready => "ready",
        State::Failed(DownloadError::NoSpace { .. }) => "no-space",
        State::Failed(DownloadError::Damaged) => "damaged",
        State::Failed(_) => "failed",
    }
}

/// Quanto o modelo gasta e quanto erra, lado a lado.
fn stats(model: &Model, cx: &App) -> Div {
    let stat = |part: &str, label: &str| {
        div()
            .flex_1()
            .flex_basis(zoomed(cx, MODEL_STAT))
            .min_w_0()
            .v_flex()
            .child(
                div()
                    .text_size(zoomed(cx, TEXT_BODY))
                    .font_semibold()
                    .whitespace_nowrap()
                    .child(texts::of(part, model)),
            )
            .child(
                div()
                    .text_size(zoomed(cx, TEXT_CAPTION))
                    .text_color(cx.theme().muted_foreground)
                    .child(t(label)),
            )
    };
    div()
        .flex()
        .flex_wrap()
        .gap_x(zoomed(cx, SPACE_4))
        .gap_y(zoomed(cx, SPACE_1))
        .mt(zoomed(cx, SPACE_2))
        .child(stat("memory", "transcribe.stat.memory"))
        .child(stat("time", "transcribe.stat.time"))
        .child(stat("errors", "transcribe.stat.errors"))
}

/// O download, sob as medidas; `None` se não há o que contar.
fn progress(library: &Library, model: &Model, cx: &App) -> Option<Div> {
    let theme = cx.theme();
    let part = |received| texts::fraction(received, model);
    let muted = theme.muted_foreground;
    let (fill, text, color) = match library.state(model) {
        State::Missing { received: 0 } => return None,
        State::Missing { received } => {
            let so_far = texts::so_far(received, model.bytes);
            let text = tf("transcribe.download.stopped", &[("so_far", &so_far)]);
            (Some(part(received)), text, muted)
        }
        State::Downloading { received } => {
            let so_far = texts::so_far(received, model.bytes);
            let text = format!("{so_far} · {}", texts::percent(part(received)));
            (Some(part(received)), text.into(), muted)
        }
        State::Checking => (Some(1.), t("transcribe.checking"), muted),
        State::Ready => {
            let size = texts::size(model.bytes);
            (None, tf("transcribe.ready", &[("size", &size)]), muted)
        }
        State::Failed(error) => {
            let fill = matches!(error, DownloadError::Interrupted)
                .then(|| part(model.received(library.folder())));
            (fill, texts::problem(error, model, library), theme.warning)
        }
    };
    let ready = library.state(model) == State::Ready;
    let shown = format!("model-text-{text}");
    let line = div()
        .debug_selector(move || shown)
        .h_flex()
        .gap(zoomed(cx, SPACE_1P5))
        .text_size(zoomed(cx, TEXT_SMALL))
        .line_height(relative(HELP_LINE_HEIGHT))
        .font_features(tabular())
        .text_color(color)
        .when(ready, |this| {
            let check = Icon::new(IconName::Check).flex_none();
            this.child(
                check
                    .mt(zoomed(cx, SPACE_0P5))
                    .size(zoomed(cx, STATUS_ICON))
                    .text_color(theme.success),
            )
        })
        .child(div().min_w_0().child(text));
    Some(
        div()
            .v_flex()
            .gap(zoomed(cx, SPACE_1P5))
            .mt(zoomed(cx, SPACE_2P5))
            .children(fill.map(|fill| bar(fill, cx)))
            .child(line),
    )
}

/// De quem é o modelo, e a página dele.
fn source(model: &'static Model, cx: &App) -> Div {
    let theme = cx.theme();
    let id = format!("model-page-{}", model.id);
    let link = div()
        .id(SharedString::from(id.clone()))
        .debug_selector(move || id)
        .role(Role::Link)
        .aria_label(t("transcribe.page"))
        .flex_none()
        .cursor_pointer()
        .text_color(theme.link)
        .hover(|style| style.underline())
        .child(t("transcribe.page"))
        .on_click(|_, _, cx| {
            // Só abre a página: o modelo escolhido não muda.
            cx.stop_propagation();
            cx.open_url(model.page);
        });
    div()
        .flex()
        .flex_wrap()
        .mt(zoomed(cx, SPACE_2))
        .text_size(zoomed(cx, TEXT_SMALL))
        .text_color(theme.muted_foreground)
        .child(format!("{} · {} ·\u{a0}", model.name, model.license))
        .child(link)
}

/// Os botões à direita, conforme o que falta para o modelo poder ser usado.
fn actions(desk: &Desk, model: &'static Model, state: State, cx: &App) -> Vec<AnyElement> {
    let button = |part: &str, label: SharedString, icon: Option<IconName>, outline: bool| {
        let selector = format!("model-{part}-{}", model.id);
        small(
            selector,
            label,
            icon,
            (MODEL_BUTTON, TEXT_BODY),
            outline,
            cx,
        )
    };
    let download = |label: SharedString, icon: Option<IconName>| {
        let library = desk.library.clone();
        let start = once(move |_, cx| {
            wanted(&library, model, true, cx);
            library.update(cx, |library, cx| library.download(model, cx));
        });
        button("download", label, icon, true).on_click(start)
    };
    let erase = |outline: bool| {
        let library = desk.library.clone();
        let busy = desk.queue.read(cx).needs(model);
        button("erase", t("transcribe.erase"), None, outline)
            .disabled(busy)
            .when(busy, |button| button.tooltip(t("transcribe.in_use")))
            .on_click(once(move |window, cx| {
                let erased = library.update(cx, |library, cx| library.remove(model, cx));
                if erased.is_ok() {
                    wanted(&library, model, false, cx);
                } else {
                    let message = Notification::error(t("transcribe.erase.failed"));
                    window.push_notification(message.title(t("error.title")), cx);
                }
            }))
    };
    let whole = || {
        let size = texts::size(model.bytes);
        let label = tf("transcribe.download", &[("size", &size)]);
        download(label, Some(IconName::Download)).into_any_element()
    };
    match state {
        State::Missing { received: 0 } | State::Failed(DownloadError::NoSpace { .. }) => {
            vec![whole()]
        }
        State::Missing { .. } => vec![
            download(t("transcribe.resume"), Some(IconName::Download)).into_any_element(),
            erase(false).into_any_element(),
        ],
        State::Downloading { .. } => {
            let library = desk.library.clone();
            let cancel =
                button("cancel", t("dialog.cancel"), None, false).on_click(once(move |_, cx| {
                    wanted(&library, model, false, cx);
                    library.read(cx).cancel(model);
                }));
            vec![cancel.into_any_element()]
        }
        State::Checking => Vec::new(),
        State::Ready => vec![erase(true).into_any_element()],
        State::Failed(DownloadError::Damaged) => {
            vec![download(t("transcribe.again"), None).into_any_element()]
        }
        State::Failed(_) => vec![download(t("transcribe.retry"), None).into_any_element()],
    }
}

/// Baixar o modelo de vozes liga a separação; desistir dele, ou apagá-lo,
/// desliga.
fn wanted(library: &Entity<Library>, model: &Model, on: bool, cx: &mut App) {
    if library.read(cx).voices == model {
        separate(on, cx);
    }
}

fn separates(cx: &App) -> Div {
    let on = app::settings(cx).audio.transcription.separate == Some(true);
    let id = "transcribe-separate";
    div().debug_selector(|| id.to_owned()).child(parts::toggle(
        id,
        on,
        |on, _, cx| separate(on, cx),
        cx,
    ))
}

fn language(cx: &mut App) -> Div {
    let choices = LANGUAGES
        .map(|code| {
            (
                SharedString::from(code),
                t(&format!("transcribe.language.{code}")),
            )
        })
        .to_vec();
    let id = "transcribe-language";
    let pick = |code: SharedString, cx: &mut App| {
        app::update_settings(cx, |settings| {
            settings.audio.transcription.language = Some(code.to_string());
        });
    };
    let select = parts::select(id, SETTINGS_SELECT, choices, spoken(cx).into(), pick, cx);
    div().debug_selector(|| id.to_owned()).child(select)
}

fn clean(cx: &mut App) -> Div {
    let on = app::settings(cx).audio.transcription.clean;
    let id = "transcribe-clean";
    let flip = |on, _: &mut Window, cx: &mut App| {
        app::update_settings(cx, |settings| settings.audio.transcription.clean = on);
    };
    div()
        .debug_selector(|| id.to_owned())
        .child(parts::toggle(id, on, flip, cx))
}
