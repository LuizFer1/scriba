//! Os plugins instalados, com o interruptor de cada um.

use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_community::manifest::Texts;
use scriba_community::{LoadError, Origin};
use scriba_shell::app::zoomed;
use scriba_shell::i18n::{language, t, tf};
use scriba_shell::plugins::{is_on, turn_off, turn_on};
use scriba_shell::settings_page::model::{Row, Section, keywords};
use scriba_shell::settings_page::parts;
use scriba_shell::theme::metrics::{
    PLUGIN_NAME_LINE, PLUGIN_ROW_GAP, PLUGIN_ROW_ICON, PLUGIN_SUMMARY_LINE, RADIUS_LG, SPACE_2,
    SPACE_2P5, SPACE_3, SPACE_4, SPACE_5, TEXT_BODY, TEXT_LARGE, TEXT_SMALL,
};

use super::{select, set_allowed};
use crate::access;
use crate::icon::icon;
use crate::install::reason;
use crate::service::{Community, guest_id};

/// O lado da caixa do ícone.
const ICON_BOX: f32 = 36.;

/// O que a linha de um plugin diz.
pub(super) struct Entry {
    pub name: SharedString,
    /// De quem é e a versão; só a versão se ele não carregou.
    pub from: SharedString,
    pub text: SharedString,
    pub icon: IconName,
    /// As permissões, de quem se sabe.
    pub access: Option<Div>,
    /// Se `text` diz o que está errado, ou o que se espera da pessoa.
    pub warns: bool,
    pub from_folder: bool,
    pub words: Vec<SharedString>,
}

pub(super) fn section(community: &Community, selected: Option<&str>, cx: &App) -> Section {
    let ids: Vec<&String> = community.records().plugins.keys().collect();
    let last = ids.len().saturating_sub(1);
    let mut rows: Vec<Row> = ids
        .into_iter()
        .enumerate()
        .map(|(at, id)| {
            let entry = entry(community, id, cx);
            let chosen = selected == Some(id);
            let id = id.clone();
            Row::new(entry.words.clone(), move |_, cx| {
                let on = is_on(cx, &guest_id(&id));
                let loaded = entry.access.is_some();
                let flip = loaded.then(|| switch(id.clone(), on, cx).into_any_element());
                let selector = format!("community-row-{id}");
                rounded(row(selector, entry, chosen, on, flip, cx), at, last)
                    .on_click(move |_, _, cx| select(&id, false, cx))
            })
        })
        .collect();
    if rows.is_empty() {
        rows.push(Row::new(keywords("community.none", None), |_, cx| {
            empty("community-none", t("community.none"), cx)
        }));
    }
    Section::card("community.installed", rows).top(SPACE_5)
}

/// A linha escolhida enche o cartão, que não recorta o fundo dela nos cantos.
pub(super) fn rounded(row: Stateful<Div>, at: usize, last: usize) -> Stateful<Div> {
    row.when(at == 0, |this| this.rounded_t(px(RADIUS_LG - 1.)))
        .when(at == last, |this| this.rounded_b(px(RADIUS_LG - 1.)))
}

pub(super) fn stop_section() -> Section {
    let stop = Row::new(keywords("community.disallow", None), |_, cx| stop(cx));
    Section::bare(None, vec![stop])
}

fn entry(community: &Community, id: &str, cx: &App) -> Entry {
    let record = community.records().plugins.get(id);
    let origin = record.map(|record| &record.origin);
    let from_folder = matches!(origin, Some(Origin::Folder(_)));
    let Some(loaded) = community.loaded(id) else {
        let refused = community.refused(id);
        let text = refused.map_or_else(|| t("community.loading").to_string(), reason);
        let name = SharedString::from(community.name(id));
        return Entry {
            words: vec![name.clone()],
            name,
            from: record.map_or_else(SharedString::default, |it| it.version.to_string().into()),
            // Os erros do manifesto vêm um por linha; o cartão mostra todos.
            text: text.lines().next().unwrap_or_default().to_owned().into(),
            icon: match refused {
                Some(LoadError::Asks(_) | LoadError::Blocked(_)) => IconName::ShieldAlert,
                Some(_) => IconName::TriangleAlert,
                None => IconName::Puzzle,
            },
            access: None,
            warns: true,
            from_folder,
        };
    };
    let manifest = &loaded.package.manifest;
    let waiting = community.waiting(id).map(|manifest| {
        let args = [("version", &*manifest.version.to_string())];
        tf("community.asks_more", &args)
    });
    Entry {
        name: here(&manifest.name),
        from: format!("{} · {}", manifest.author, manifest.version).into(),
        warns: waiting.is_some(),
        text: waiting.unwrap_or_else(|| here(&manifest.summary)),
        icon: icon(&manifest.icon),
        access: Some(access::labels(&manifest.permissions, cx)),
        from_folder,
        words: words([&manifest.name, &manifest.summary]),
    }
}

pub(super) fn here(texts: &Texts) -> SharedString {
    texts.get(language().code()).to_owned().into()
}

/// Os textos no idioma atual e em inglês: a busca acha nos dois.
pub(super) fn words(texts: [&Texts; 2]) -> Vec<SharedString> {
    let both = |texts: &Texts| [language().code(), "en"].map(|code| texts.get(code).to_owned());
    texts.into_iter().flat_map(both).map(Into::into).collect()
}

/// A caixa com o ícone de um plugin.
pub(super) fn icon_box(
    icon: IconName,
    side: f32,
    size: f32,
    color: Hsla,
    back: Hsla,
    cx: &App,
) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(zoomed(cx, side))
        .rounded(px(RADIUS_LG))
        .bg(back)
        .child(Icon::new(icon).size(zoomed(cx, size)).text_color(color))
}

/// `lit` diz se o nome vai em destaque; `right` é o que se faz com o plugin.
pub(super) fn row(
    selector: String,
    entry: Entry,
    selected: bool,
    lit: bool,
    right: Option<AnyElement>,
    cx: &App,
) -> Stateful<Div> {
    let theme = cx.theme();
    let refused = entry.warns && entry.access.is_none();
    let name_color = if lit {
        theme.foreground
    } else {
        theme.secondary_foreground
    };
    let name = div()
        .h_flex()
        .items_baseline()
        .gap(zoomed(cx, SPACE_2))
        .child(
            div()
                .text_size(zoomed(cx, TEXT_LARGE))
                .line_height(zoomed(cx, PLUGIN_NAME_LINE))
                .text_color(name_color)
                .child(entry.name),
        )
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_size(zoomed(cx, TEXT_SMALL))
                .text_color(theme.muted_foreground)
                .child(entry.from),
        );
    let folder = entry
        .from_folder
        .then(|| access::label(IconName::Folder, t("community.label.folder"), cx));
    let labels = div()
        .h_flex()
        .flex_wrap()
        .mt(px(3.))
        .gap_x(zoomed(cx, PLUGIN_ROW_GAP))
        .children(entry.access)
        .children(folder);
    let words = div()
        .v_flex()
        .flex_1()
        .min_w_0()
        .gap(px(2.))
        .child(name)
        .child(
            div()
                .text_size(zoomed(cx, TEXT_SMALL))
                .line_height(zoomed(cx, PLUGIN_SUMMARY_LINE))
                .text_color(if entry.warns {
                    theme.warning
                } else {
                    theme.secondary_foreground
                })
                .child(entry.text),
        )
        .child(labels);
    let icon_color = if refused {
        theme.warning
    } else {
        theme.secondary_foreground
    };
    let back = if selected {
        theme.popover
    } else {
        theme.accent
    };
    div()
        .id(SharedString::from(selector.clone()))
        .debug_selector(move || selector)
        .h_flex()
        .px(zoomed(cx, SPACE_4))
        .py(zoomed(cx, SPACE_3))
        .gap(zoomed(cx, PLUGIN_ROW_GAP))
        .cursor_pointer()
        .when(selected, |this| this.bg(theme.accent))
        .child(icon_box(
            entry.icon,
            ICON_BOX,
            PLUGIN_ROW_ICON,
            icon_color,
            back,
            cx,
        ))
        .child(words)
        .children(right)
}

/// Liga, desliga e escolhe.
fn switch(id: String, on: bool, cx: &App) -> Stateful<Div> {
    let guest = guest_id(&id);
    let selector = format!("community-switch-{id}");
    let flip = move |on: bool, _: &mut Window, cx: &mut App| {
        if on {
            turn_on(cx, &guest);
        } else {
            turn_off(cx, &guest);
        }
        select(&id, false, cx);
    };
    parts::toggle(SharedString::from(selector.clone()), on, flip, cx)
        .debug_selector(move || selector)
}

/// Uma linha que diz por que a lista está vazia.
pub(super) fn empty(selector: &'static str, text: SharedString, cx: &App) -> Div {
    div()
        .debug_selector(move || selector.to_owned())
        .px(zoomed(cx, SPACE_4))
        .py(zoomed(cx, SPACE_5))
        .text_size(zoomed(cx, TEXT_BODY))
        .text_color(cx.theme().secondary_foreground)
        .child(text)
}

/// Volta atrás na liberação.
fn stop(cx: &App) -> Div {
    let label = t("community.disallow");
    let icon = Some(IconName::Power);
    let button = parts::button("community-disallow", label, icon, false, cx)
        .on_click(|_, _, cx| set_allowed(false, cx));
    // O texto do botão fica na linha do cartão.
    let inset = -zoomed(cx, SPACE_2P5);
    div().mt(zoomed(cx, SPACE_4)).ml(inset).h_flex().child(
        div()
            .debug_selector(|| "community-disallow".to_owned())
            .child(button),
    )
}
