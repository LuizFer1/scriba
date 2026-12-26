//! A página Plugins: à esquerda, a lista com o interruptor de cada um, filtrada
//! pelo nome e pelo resumo; à direita, o cartão do escolhido.

use gpui_kit::assets::IconName;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::model::{Page, Row, Section, keywords, matches, titled};
use super::parts;
use crate::app::zoomed;
use crate::i18n::{t, tf};
use crate::keycaps::keycaps;
use crate::plugins::{About, Brings, is_on, listed, title, turn_off, turn_on};
use crate::theme::metrics::{
    PLUGIN_BRINGS_ICON, PLUGIN_ICON, PLUGIN_ICON_BOX, PLUGIN_NAME_LINE, PLUGIN_OFF_LINE_HEIGHT,
    PLUGIN_ROW, PLUGIN_ROW_GAP, PLUGIN_ROW_ICON, PLUGIN_SUMMARY_LINE, PLUGINS_ASIDE_TOP,
    PLUGINS_FILTER, RADIUS_LG, RADIUS_MD, SETTINGS_MENU_ITEM, SETTINGS_SUMMARY_ROW,
    SNIPPET_LINE_HEIGHT, SPACE_1, SPACE_2, SPACE_2P5, SPACE_3, SPACE_4, SPACE_5, SPACE_6,
    TEXT_BODY, TEXT_HEADING, TEXT_LARGE, TEXT_SMALL,
};
use crate::workspace::panel_parts::field;
use crate::workspace::shortcut;

/// O que a página guarda: o filtro e o plugin do cartão.
pub(super) struct PluginsPage {
    filter: Entity<InputState>,
    selected: &'static str,
    _subscription: Subscription,
}

impl PluginsPage {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let filter =
            cx.new(|cx| InputState::new(window, cx).placeholder(t("settings.plugins.filter")));
        Self {
            selected: listed(cx).first().map_or("", |&(id, _)| id),
            _subscription: cx.subscribe(&filter, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
            filter,
        }
    }

    fn select(&mut self, id: &'static str, cx: &mut Context<Self>) {
        self.selected = id;
        cx.notify();
    }
}

/// O texto `part` do plugin (`summary`, `about`, `off`).
fn key(id: &str, part: &str) -> String {
    format!("plugin.{id}.{part}")
}

/// `search` é a busca do menu. Ela entra já aqui, junto do filtro, para a
/// página saber o que sobra: qual linha é a primeira e a última, e se nenhuma.
pub(super) fn page(state: &Entity<PluginsPage>, search: &str, cx: &App) -> Page {
    let this = state.read(cx);
    let (filter, selected) = (this.filter.clone(), this.selected);
    let query = filter.read(cx).value();
    let all = listed(cx);
    let (on, total) = (
        all.iter().filter(|(id, _)| is_on(cx, id)).count(),
        all.len(),
    );
    let words = |id| keywords(&key(id, "title"), Some(&key(id, "summary")));
    // Achada pelo título, a página ou a seção fica inteira, como em `Page::filtered`.
    let whole = ["settings.plugins", "settings.plugins.notes"]
        .iter()
        .any(|key| titled(key, search));
    let shown: Vec<_> = all
        .iter()
        .map(|&(id, about)| (id, about.icon, words(id)))
        .filter(|(_, _, words)| matches(words, &query) && (whole || matches(words, search)))
        .collect();
    let last = shown.len().saturating_sub(1);
    let rows: Vec<Row> = shown
        .into_iter()
        .enumerate()
        .map(|(at, (id, icon, words))| {
            let state = state.clone();
            Row::new(words, move |_, cx| {
                row(&state, id, icon, cx)
                    // O divisor de cima conta na altura da linha.
                    .when(at > 0, |this| this.h(zoomed(cx, PLUGIN_ROW) - px(1.)))
                    .when(id == selected, |this| this.bg(cx.theme().accent))
                    // O fundo não é recortado pelos cantos do cartão.
                    .when(at == 0, |this| this.rounded_t(px(RADIUS_LG - 1.)))
                    .when(at == last, |this| this.rounded_b(px(RADIUS_LG - 1.)))
            })
        })
        .collect();
    let section = if rows.is_empty() {
        // Com as palavras de todos, a busca do menu não tira a página da vista.
        let every = all.iter().flat_map(|&(id, _)| words(id));
        let words = every.chain(keywords("settings.plugins.notes", None));
        let row = Row::new(words.collect(), move |_, cx| no_match(&query, cx));
        Section::bare(None, vec![row])
    } else {
        Section::card("settings.plugins.notes", rows).top(SPACE_4)
    };
    let page = Page::new("settings.plugins", IconName::Blocks, vec![section])
        .header(move |_, cx| header(&filter, on, total, cx));
    match all.into_iter().find(|(id, _)| *id == selected) {
        Some((id, about)) => page.aside(PLUGINS_ASIDE_TOP, move |_, cx| card(id, about, cx)),
        None => page,
    }
}

/// Ao lado do título: quantos estão ligados e o campo do filtro.
fn header(filter: &Entity<InputState>, on: usize, total: usize, cx: &App) -> Div {
    let count = tf(
        "settings.plugins.count",
        &[("on", &on.to_string()), ("total", &total.to_string())],
    );
    div()
        .h_flex()
        .gap(zoomed(cx, SPACE_4))
        .child(
            div()
                .debug_selector(move || format!("plugins-count-{on}-{total}"))
                .flex_none()
                .text_size(zoomed(cx, TEXT_SMALL))
                .text_color(cx.theme().muted_foreground)
                .child(count),
        )
        .child(
            div()
                .debug_selector(|| "plugins-filter".to_owned())
                .flex_1()
                .min_w_0()
                .max_w(zoomed(cx, PLUGINS_FILTER))
                .ml_auto()
                .child(
                    field(filter, IconName::Search, SETTINGS_MENU_ITEM, cx).rounded(px(RADIUS_MD)),
                ),
        )
}

/// A linha de um plugin: clicar escolhe; o interruptor liga, desliga e escolhe.
fn row(state: &Entity<PluginsPage>, id: &'static str, icon: IconName, cx: &App) -> Stateful<Div> {
    let theme = cx.theme();
    let on = is_on(cx, id);
    let (icon_color, name_color) = if on {
        (theme.secondary_foreground, theme.foreground)
    } else {
        (theme.muted_foreground, theme.secondary_foreground)
    };
    let name = div()
        .text_size(zoomed(cx, TEXT_LARGE))
        .line_height(zoomed(cx, PLUGIN_NAME_LINE))
        .text_color(name_color)
        .child(title(id));
    let summary = div()
        .text_size(zoomed(cx, TEXT_SMALL))
        .line_height(zoomed(cx, PLUGIN_SUMMARY_LINE))
        .text_color(theme.muted_foreground)
        .truncate()
        .child(t(&key(id, "summary")));
    let (pick, flip) = (state.clone(), state.clone());
    let switch = parts::toggle(
        SharedString::from(format!("plugin-switch-{id}")),
        on,
        move |on, cx| {
            if on {
                turn_on(cx, id);
            } else {
                turn_off(cx, id);
            }
            flip.update(cx, |this, cx| this.select(id, cx));
        },
        cx,
    )
    .debug_selector(move || format!("plugin-switch-{id}"));
    div()
        .id(SharedString::from(format!("plugin-row-{id}")))
        .debug_selector(move || format!("plugin-row-{id}"))
        .h_flex()
        .h(zoomed(cx, PLUGIN_ROW))
        .px(zoomed(cx, SPACE_4))
        .gap(zoomed(cx, PLUGIN_ROW_GAP))
        .cursor_pointer()
        .child(
            Icon::new(icon)
                .size(zoomed(cx, PLUGIN_ROW_ICON))
                .text_color(icon_color),
        )
        .child(div().v_flex().flex_1().min_w_0().child(name).child(summary))
        .child(switch)
        .on_click(move |_, _, cx| pick.update(cx, |this, cx| this.select(id, cx)))
}

fn no_match(query: &str, cx: &App) -> Div {
    parts::frame(cx)
        .debug_selector(|| "plugins-empty".to_owned())
        .mt(zoomed(cx, SPACE_2P5))
        .px(zoomed(cx, SPACE_4))
        .py(zoomed(cx, SPACE_5))
        .text_size(zoomed(cx, TEXT_BODY))
        .text_color(cx.theme().secondary_foreground)
        .child(tf("settings.plugins.none", &[("query", query)]))
}

/// O cartão do escolhido: o que é, o que traz e, ligado, o que muda sem ele.
fn card(id: &'static str, about: About, cx: &App) -> Div {
    let icon = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(zoomed(cx, PLUGIN_ICON_BOX))
        .rounded(px(RADIUS_LG))
        .bg(cx.theme().accent)
        .child(Icon::new(about.icon).size(zoomed(cx, PLUGIN_ICON)));
    let text = div()
        .v_flex()
        .flex_1()
        .min_w_0()
        .gap(zoomed(cx, SPACE_1))
        .child(
            div()
                .text_size(zoomed(cx, TEXT_HEADING))
                .font_semibold()
                .child(title(id)),
        )
        .child(paragraph(&key(id, "about"), SNIPPET_LINE_HEIGHT, cx));
    let head = div()
        .h_flex()
        .items_start()
        .p(zoomed(cx, SPACE_5))
        .gap(zoomed(cx, PLUGIN_ROW_GAP))
        .child(icon)
        .child(text);
    let brought = about
        .brings
        .iter()
        .map(|item| brought_row(item, cx).into_any_element());
    let rows = std::iter::once(head.into_any_element()).chain(brought);
    div()
        .v_flex()
        .debug_selector(move || format!("plugin-card-{id}"))
        .child(parts::card(rows, cx))
        .when(is_on(cx, id), |this| {
            this.child(parts::section_title(t("settings.plugins.off"), SPACE_6, cx))
                .child(
                    paragraph(&key(id, "off"), PLUGIN_OFF_LINE_HEIGHT, cx)
                        .debug_selector(|| "plugin-off-note".to_owned()),
                )
        })
}

/// Um texto corrido do cartão, com os trechos de código.
fn paragraph(key: &str, line_height: f32, cx: &App) -> Div {
    div()
        .text_size(zoomed(cx, TEXT_BODY))
        .line_height(relative(line_height))
        .text_color(cx.theme().secondary_foreground)
        .child(parts::rich(&t(key), cx))
}

/// Uma coisa que o plugin acrescenta, com o atalho do comando. Desligado, o
/// comando não tem atalho.
fn brought_row(item: &Brings, cx: &App) -> Div {
    let keys = item.command.and_then(|command| shortcut(command, cx));
    div()
        .h_flex()
        // O divisor de cima conta na altura da linha.
        .min_h(zoomed(cx, SETTINGS_SUMMARY_ROW) - px(1.))
        .px(zoomed(cx, SPACE_4))
        .py(zoomed(cx, SPACE_2))
        .gap(zoomed(cx, SPACE_3))
        .text_size(zoomed(cx, TEXT_BODY))
        .child(
            Icon::new(item.icon)
                .size(zoomed(cx, PLUGIN_BRINGS_ICON))
                .text_color(cx.theme().muted_foreground),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(parts::rich(&t(item.key), cx)),
        )
        .children(keys.map(|keys| keycaps(&keys, cx)))
}
