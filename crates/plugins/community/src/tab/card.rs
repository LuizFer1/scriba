//! O cartão do plugin escolhido: de quem é, o que alcança, a pasta de onde vem,
//! o README e o registro.

use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_community::content::fit;
use scriba_community::{LoadError, Manifest, Origin};
use scriba_plugin_api::{Content, Part};
use scriba_shell::app::zoomed;
use scriba_shell::i18n::{language, t, tf};
use scriba_shell::settings_page::parts;
use scriba_shell::theme::metrics::{
    CANVAS_LINE_HEIGHT, PLUGIN_BRINGS_ICON, PLUGIN_ICON, PLUGIN_ICON_BOX, PLUGIN_NAME_LINE,
    PLUGIN_ROW_GAP, SNIPPET_LINE_HEIGHT, SPACE_1, SPACE_1P5, SPACE_2, SPACE_2P5, SPACE_3, SPACE_4,
    SPACE_5, SPACE_6, TEXT_BODY, TEXT_HEADING, TEXT_SMALL,
};
use scriba_shell::workspace::note_view::still_text;

use super::list::icon_box;
use super::{explore, log, tab};
use crate::access;
use crate::ask;
use crate::icon::icon;
use crate::install::{reason, review};
use crate::service::{change, community};

/// A largura do caminho da pasta que ainda deixa o botão ao lado.
const PLACE: f32 = 220.;
/// A margem de cima e de baixo do README.
const README_Y: f32 = 18.;

pub(super) fn card(id: &str, window: &mut Window, cx: &mut App) -> Div {
    let Some(community) = community(cx) else {
        return div();
    };
    let community = community.read(cx);
    let Some(record) = community.records().plugins.get(id) else {
        return explore::card(id, window, cx);
    };
    let version = record.version.to_string();
    let folder = match &record.origin {
        Origin::Folder(folder) => Some(SharedString::from(folder.display().to_string())),
        Origin::Catalog => None,
    };
    let package = community.loaded(id).map(|loaded| loaded.package.clone());
    let problem = community.refused(id).map(|why| {
        let shield = matches!(why, LoadError::Asks(_) | LoadError::Blocked(_));
        (SharedString::from(reason(why)), shield)
    });
    let name = community.name(id);
    let messages = community.log(id);
    let waiting = community.waiting(id).map(|manifest| {
        let args = [("version", &*manifest.version.to_string())];
        tf("community.asks_more", &args)
    });
    let asks = matches!(community.refused(id), Some(LoadError::Asks(_)));
    let readme = package.as_deref().and_then(|package| {
        let readme = package.readme.as_ref()?;
        Some(readme_view(id, readme, window, cx))
    });
    let with_log = folder.is_some() || tab(cx).read(cx).log;
    let selector = format!("community-card-{id}");
    let head = match package.as_deref() {
        Some(package) => known(
            &package.manifest,
            waiting.map(|text| wants_more(id, text, cx)),
            cx,
        ),
        None => {
            let review = asks || waiting.is_some();
            parts::card([unknown(id, (name, version), problem, review, cx)], cx)
        }
    };
    div()
        .v_flex()
        .debug_selector(move || selector)
        .child(head)
        .children(folder.map(|folder| {
            div()
                .v_flex()
                .child(parts::section_title(t("community.folder"), SPACE_6, cx))
                .child(parts::card([place(id, folder, cx)], cx))
        }))
        .children(readme.map(|readme| {
            div()
                .v_flex()
                .child(parts::section_title(t("community.readme"), SPACE_6, cx))
                .child(readme)
        }))
        .when(with_log, |this| {
            this.child(parts::section_title(t("community.log"), SPACE_6, cx))
                .child(log::view(id, messages, window, cx))
        })
        .child(actions(id, with_log, cx))
}

/// O nome e, embaixo, de quem é e o código.
pub(super) fn known(manifest: &Manifest, waiting: Option<AnyElement>, cx: &App) -> Div {
    let theme = cx.theme();
    let address = manifest.repository.clone();
    let code = div()
        .id("community-code")
        .h_flex()
        .gap(zoomed(cx, SPACE_1P5))
        .cursor_pointer()
        .text_size(zoomed(cx, TEXT_SMALL))
        .text_color(theme.link)
        .hover(|style| style.underline())
        .child(t("community.code"))
        .child(Icon::new(IconName::ExternalLink).size(zoomed(cx, TEXT_SMALL)))
        .on_click(move |_, _, cx| cx.open_url(&address));
    let words = div()
        .v_flex()
        .flex_1()
        .min_w_0()
        .items_start()
        .gap(zoomed(cx, SPACE_1))
        .child(heading(manifest.name.get(language().code()).to_owned(), cx))
        .child(parts::caption(ask::about(manifest), cx))
        .child(code);
    let (color, back) = (theme.foreground, theme.accent);
    let icon = icon_box(
        icon(&manifest.icon),
        PLUGIN_ICON_BOX,
        PLUGIN_ICON,
        color,
        back,
        cx,
    );
    let head = head(icon, words, cx).into_any_element();
    let access = access::all(manifest).into_iter().map(|line| line.draw(cx));
    parts::card(std::iter::once(head).chain(waiting).chain(access), cx)
}

/// A versão publicada espera a pessoa; a instalada continua.
fn wants_more(id: &str, text: SharedString, cx: &App) -> AnyElement {
    let warning = cx.theme().warning;
    // Como as linhas do que ele alcança, que vêm embaixo.
    let icon = Icon::new(IconName::ShieldAlert)
        .flex_none()
        .mt(px(2.))
        .size(zoomed(cx, PLUGIN_BRINGS_ICON))
        .text_color(warning);
    let words = div()
        .v_flex()
        .flex_1()
        .min_w_0()
        .items_start()
        .gap(zoomed(cx, SPACE_2))
        .text_size(zoomed(cx, TEXT_BODY))
        .line_height(zoomed(cx, PLUGIN_NAME_LINE))
        .child(div().text_color(warning).child(text))
        .child(review_button(id, cx));
    div()
        .h_flex()
        .items_start()
        .px(zoomed(cx, SPACE_4))
        .py(zoomed(cx, SPACE_2P5))
        .gap(zoomed(cx, SPACE_3))
        .child(icon)
        .child(words)
        .into_any_element()
}

fn review_button(id: &str, cx: &App) -> Div {
    let plugin = id.to_owned();
    let button = parts::button("community-review", t("community.review"), None, true, cx)
        .on_click(move |_, _, cx| review(&plugin, cx));
    div()
        .debug_selector(|| "community-review".to_owned())
        .flex_none()
        .child(button)
}

fn heading(name: String, cx: &App) -> Div {
    div()
        .text_size(zoomed(cx, TEXT_HEADING))
        .line_height(relative(CANVAS_LINE_HEIGHT))
        .font_semibold()
        .child(name)
}

fn head(icon: Div, words: Div, cx: &App) -> Div {
    div()
        .h_flex()
        .items_start()
        .p(zoomed(cx, SPACE_5))
        .gap(zoomed(cx, PLUGIN_ROW_GAP))
        .child(icon)
        .child(words)
}

/// Quem não carregou: por quê, e como seguir.
fn unknown(
    id: &str,
    (name, version): (String, String),
    problem: Option<(SharedString, bool)>,
    review: bool,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let (why, shield) = problem.unwrap_or_else(|| (t("community.loading"), false));
    let review = review.then(|| review_button(id, cx).mt(zoomed(cx, SPACE_1P5)));
    let words = div()
        .v_flex()
        .flex_1()
        .min_w_0()
        .items_start()
        .gap(zoomed(cx, SPACE_1))
        .child(heading(name, cx))
        .child(parts::caption(
            tf("community.version", &[("version", &version)]),
            cx,
        ))
        .child(
            div()
                .w_full()
                .text_size(zoomed(cx, TEXT_BODY))
                .line_height(relative(SNIPPET_LINE_HEIGHT))
                .text_color(theme.secondary_foreground)
                .child(why),
        )
        .children(review);
    let icon = if shield {
        IconName::ShieldAlert
    } else {
        IconName::TriangleAlert
    };
    let (color, back) = (theme.warning, theme.accent);
    let icon = icon_box(icon, PLUGIN_ICON_BOX, PLUGIN_ICON, color, back, cx);
    head(icon, words, cx).into_any_element()
}

/// A pasta de quem escreve o plugin, e o botão que a lê de novo.
fn place(id: &str, folder: SharedString, cx: &App) -> AnyElement {
    let id = id.to_owned();
    let label = t("community.reload");
    let icon = Some(IconName::RefreshCw);
    let reload =
        parts::button("community-reload", label, icon, true, cx).on_click(move |_, _, cx| {
            change(cx, |community, cx| community.read(&id, cx));
        });
    div()
        .h_flex()
        // Numa coluna estreita o botão desce.
        .flex_wrap()
        .px(zoomed(cx, SPACE_4))
        .py(zoomed(cx, SPACE_2P5))
        .gap(zoomed(cx, SPACE_3))
        .child(
            parts::mono(folder, TEXT_SMALL, cx)
                .flex_grow(1.)
                .flex_basis(zoomed(cx, PLACE))
                .min_w_0()
                .text_color(cx.theme().muted_foreground),
        )
        .child(
            div()
                .debug_selector(|| "community-reload".to_owned())
                .flex_none()
                .child(reload),
        )
        .into_any_element()
}

/// O começo do README, se é longo demais para desenhar de uma vez.
fn shortened(text: &str) -> String {
    let (content, _) = fit(Content::markdown(text));
    match content.parts.into_iter().next() {
        Some(Part::Markdown { text }) => text,
        _ => String::new(),
    }
}

/// O README, só para ler: nenhuma imagem da internet nem bloco de plugin.
pub(super) fn readme_view(id: &str, text: &str, window: &mut Window, cx: &mut App) -> Div {
    let key = SharedString::from(format!("community-readme-{id}"));
    let text = shortened(text);
    let text = text.trim_end();
    let start = text.to_owned();
    let view = window.use_keyed_state(key, cx, move |_, cx| {
        let view = still_text(&start, Some(TEXT_BODY), cx);
        view.update(cx, |view, cx| view.set_compact(true, cx));
        view
    });
    let view = view.read(cx).clone();
    if view.read(cx).text() != text {
        view.update(cx, |view, cx| view.set_text(text, cx));
    }
    parts::frame(cx)
        .debug_selector(|| "community-readme".to_owned())
        .px(zoomed(cx, SPACE_5))
        .py(zoomed(cx, README_Y))
        .text_color(cx.theme().secondary_foreground)
        .child(view)
}

fn actions(id: &str, with_log: bool, cx: &App) -> Div {
    let (gone, plugin) = (id.to_owned(), id.to_owned());
    let label = t("community.uninstall");
    let uninstall = parts::danger_button("community-uninstall", label, cx)
        .on_click(move |_, window, cx| ask::uninstall(&gone, window, cx));
    let label = t("community.log.show");
    let show = parts::button("community-show-log", label, None, true, cx)
        .on_click(move |_, _, cx| super::select(&plugin, true, cx));
    div()
        .h_flex()
        .mt(zoomed(cx, SPACE_4))
        .gap(zoomed(cx, SPACE_2))
        .child(
            div()
                .debug_selector(|| "community-uninstall".to_owned())
                .child(uninstall),
        )
        .when(!with_log, |this| {
            this.child(
                div()
                    .debug_selector(|| "community-show-log".to_owned())
                    .child(show),
            )
        })
}

#[cfg(test)]
mod tests {
    use scriba_community::content::MAX_LINES;

    use super::shortened;

    #[test]
    fn a_long_readme_shows_only_its_start() {
        assert_eq!(shortened("# a\n\nb\n"), "# a\n\nb\n");
        assert_eq!(shortened(""), "");
        assert_eq!(
            shortened(&"a\n".repeat(MAX_LINES * 9)).lines().count(),
            MAX_LINES
        );
    }
}
