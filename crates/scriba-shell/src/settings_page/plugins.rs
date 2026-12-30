//! A página Plugins: à esquerda, a lista em grupos, com o interruptor de cada
//! um, filtrada pelo nome e pelo resumo; à direita, o cartão do escolhido.

use gpui_kit::assets::IconName;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::model::{Page, Row, Section, keywords, matches, titled};
use super::{parts, registry};
use crate::app::zoomed;
use crate::i18n::{t, tf};
use crate::keycaps::keycaps;
use crate::plugins::{About, Brings, Group, With, is_new, is_on, listed, mark_seen, needs, title};
use crate::theme::metrics::{
    PLUGIN_BADGE, PLUGIN_BRINGS_ICON, PLUGIN_ICON, PLUGIN_ICON_BOX, PLUGIN_NAME_LINE, PLUGIN_NEW,
    PLUGIN_NEW_PADDING, PLUGIN_OFF_LINE_HEIGHT, PLUGIN_ROW, PLUGIN_ROW_GAP, PLUGIN_ROW_ICON,
    PLUGIN_SUMMARY_LINE, PLUGINS_ASIDE_TOP, PLUGINS_FILTER, PLUGINS_FILTER_MIN, RADIUS_LG,
    RADIUS_MD, SETTINGS_MENU_ITEM, SETTINGS_SUMMARY_ROW, SETTINGS_TITLE_LINE, SNIPPET_LINE_HEIGHT,
    SPACE_1, SPACE_2, SPACE_2P5, SPACE_3, SPACE_4, SPACE_5, SPACE_6, TEXT_BODY, TEXT_CAPTION,
    TEXT_HEADING, TEXT_LARGE, TEXT_SMALL,
};
use crate::workspace::chrome::segmented;
use crate::workspace::panel_parts::field;
use crate::workspace::{shortcut, switch_plugin};

/// A chave do título da página.
pub(super) const TITLE: &str = "settings.plugins";

/// O título de cada grupo da lista.
pub(crate) const GROUPS: [(Group, &str); 3] = [
    (Group::Notes, "settings.plugins.notes"),
    (Group::Time, "settings.plugins.time"),
    (Group::Outside, "settings.plugins.outside"),
];

/// Uma linha que passou pelo filtro: o plugin, o ícone e as palavras da busca.
type Found = (&'static str, IconName, Vec<SharedString>);

/// O que a página guarda: a aba, o filtro e o plugin do cartão.
pub(super) struct PluginsPage {
    /// Na aba dos que não são do Scriba.
    community: bool,
    filter: Entity<InputState>,
    selected: &'static str,
    _subscription: Subscription,
}

impl PluginsPage {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let filter =
            cx.new(|cx| InputState::new(window, cx).placeholder(t("settings.plugins.filter")));
        Self {
            community: false,
            selected: listed(cx).first().map_or("", |&(id, _)| id),
            _subscription: cx.subscribe(&filter, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
            filter,
        }
    }

    pub fn show_community(&mut self, community: bool, cx: &mut Context<Self>) {
        self.community = community;
        cx.notify();
    }

    fn select(&mut self, id: &'static str, cx: &mut Context<Self>) {
        self.selected = id;
        cx.notify();
    }
}

/// Chamada a cada quadro com a página à vista. O primeiro quadro sem ela (outra
/// página, outra aba, a aba fechada) solta o estado, e os novos passam a vistos.
pub(super) fn watch_visit(window: &mut Window, cx: &mut App) {
    struct Visit;
    window.use_keyed_state("plugins-visit", cx, |_, cx| {
        cx.on_release(|_, cx| mark_seen(cx)).detach();
        cx.on_app_quit(|_, cx| {
            mark_seen(cx);
            async {}
        })
        .detach();
        Visit
    });
}

/// O texto `part` do plugin (`summary`, `about`, `off`).
fn key(id: &str, part: &str) -> String {
    format!("plugin.{id}.{part}")
}

/// A página na aba escolhida. Se a busca do menu não acha nada na da comunidade,
/// vale a dos oficiais.
pub(super) fn page(state: &Entity<PluginsPage>, search: &str, cx: &App) -> Page {
    let Some(tab) = registry::plugins_tab(cx) else {
        return official(state, search, cx);
    };
    let community = Page {
        title_key: TITLE,
        icon: IconName::Blocks,
        ..tab(cx)
    };
    let shown = state.read(cx).community && community.finds(search);
    let mut page = if shown {
        community
    } else {
        official(state, search, cx)
    };
    let (header, state) = (page.header.take(), state.clone());
    page.header(move |window, cx| {
        div()
            .h_flex()
            // Sem lugar ao lado da aba, o resto vai para a linha de baixo.
            .flex_wrap()
            .gap_x(zoomed(cx, SPACE_4))
            .gap_y(zoomed(cx, SPACE_1))
            .child(
                div()
                    .h_flex()
                    .h(zoomed(cx, SETTINGS_TITLE_LINE))
                    .child(tabs(&state, shown, cx)),
            )
            .children(header.map(|header| div().flex_1().child(header(window, cx))))
    })
}

fn tabs(state: &Entity<PluginsPage>, community: bool, cx: &App) -> Stateful<Div> {
    let names = ["official", "community"];
    let tabs = names.map(|name| {
        let selector = format!("plugins-tab-{name}");
        (selector, t(&format!("settings.plugins.{name}")))
    });
    let state = state.clone();
    let pick = move |tab, _: &mut Window, cx: &mut App| {
        state.update(cx, |this, cx| this.show_community(tab == 1, cx));
    };
    let chosen = Some(usize::from(community));
    segmented("plugins-tabs", tabs.to_vec(), chosen, pick, cx)
}

/// `search` é a busca do menu. Ela entra já aqui, junto do filtro, para a
/// página saber o que sobra: qual linha é a primeira e a última, e se nenhuma.
fn official(state: &Entity<PluginsPage>, search: &str, cx: &App) -> Page {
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
    let page_titled = titled(TITLE, search);
    let mut sections: Vec<Section> = GROUPS
        .iter()
        .filter_map(|&(group, heading)| {
            let whole = page_titled || titled(heading, search);
            let shown: Vec<Found> = all
                .iter()
                .filter(|(_, about)| about.group == group)
                .map(|&(id, about)| (id, about.icon, words(id)))
                .filter(|(_, _, words)| matches(words, &query) && (whole || matches(words, search)))
                .collect();
            (!shown.is_empty()).then(|| section(state, heading, selected, shown))
        })
        .collect();
    if sections.is_empty() {
        // Com as palavras de todos, a busca do menu não tira a página da vista.
        let every = all.iter().flat_map(|&(id, _)| words(id));
        let headings = GROUPS
            .iter()
            .flat_map(|&(_, heading)| keywords(heading, None));
        let row = Row::new(every.chain(headings).collect(), move |_, cx| {
            no_match(&query, cx)
        });
        sections = vec![Section::bare(None, vec![row])];
    }
    let page = Page::new(TITLE, IconName::Blocks, sections)
        .header(move |_, cx| header(&filter, on, total, cx));
    match all.into_iter().find(|(id, _)| *id == selected) {
        Some((id, about)) => page.aside(PLUGINS_ASIDE_TOP, move |_, cx| card(id, about, cx)),
        None => page,
    }
}

/// O cartão de um grupo, com o título acima.
fn section(
    state: &Entity<PluginsPage>,
    heading: &'static str,
    selected: &'static str,
    shown: Vec<Found>,
) -> Section {
    let last = shown.len().saturating_sub(1);
    let rows = shown
        .into_iter()
        .enumerate()
        .map(|(at, (id, icon, words))| {
            let state = state.clone();
            Row::new(words, move |_, cx| {
                row(&state, id, icon, id == selected, cx)
                    // O divisor de cima conta na altura da linha.
                    .when(at > 0, |this| this.h(zoomed(cx, PLUGIN_ROW) - px(1.)))
                    .when(id == selected, |this| this.bg(cx.theme().accent))
                    // O fundo não é recortado pelos cantos do cartão.
                    .when(at == 0, |this| this.rounded_t(px(RADIUS_LG - 1.)))
                    .when(at == last, |this| this.rounded_b(px(RADIUS_LG - 1.)))
            })
        })
        .collect();
    Section::card(heading, rows).top(SPACE_4)
}

/// Ao lado do título: quantos estão ligados e o campo do filtro.
fn header(filter: &Entity<InputState>, on: usize, total: usize, cx: &App) -> Div {
    div()
        .h_flex()
        .gap(zoomed(cx, SPACE_4))
        .child(count(on, total, cx).text_size(zoomed(cx, TEXT_SMALL)))
        .child(
            div()
                .debug_selector(|| "plugins-filter".to_owned())
                .flex_1()
                .min_w(zoomed(cx, PLUGINS_FILTER_MIN))
                .max_w(zoomed(cx, PLUGINS_FILTER))
                .ml_auto()
                .child(
                    field(filter, IconName::Search, SETTINGS_MENU_ITEM, cx).rounded(px(RADIUS_MD)),
                ),
        )
}

/// Quantos dos plugins estão ligados.
pub(crate) fn count(on: usize, total: usize, cx: &App) -> Div {
    let text = tf(
        "settings.plugins.count",
        &[("on", &on.to_string()), ("total", &total.to_string())],
    );
    div()
        .debug_selector(move || format!("plugins-count-{on}-{total}"))
        .flex_none()
        .text_color(cx.theme().muted_foreground)
        .child(text)
}

/// A linha da página: clicar escolhe; o interruptor liga, desliga e escolhe.
fn row(
    state: &Entity<PluginsPage>,
    id: &'static str,
    icon: IconName,
    selected: bool,
    cx: &App,
) -> Stateful<Div> {
    let theme = cx.theme();
    // A linha escolhida já tem a cor da etiqueta, que leva o fundo do cartão.
    let badge = if selected {
        theme.sidebar
    } else {
        theme.accent
    };
    let on = is_on(cx, id);
    let (pick, flip) = (state.clone(), state.clone());
    let switch = plugin_switch(
        id,
        on,
        move |on, window, cx| {
            switch_plugin(id, on, window, cx);
            flip.update(cx, |this, cx| this.select(id, cx));
        },
        cx,
    );
    plugin_row(id, icon, on, is_new(cx, id), badge, switch, cx)
        .cursor_pointer()
        .on_click(move |_, _, cx| pick.update(cx, |this, cx| this.select(id, cx)))
}

/// O interruptor de um plugin.
pub(crate) fn plugin_switch(
    id: &'static str,
    on: bool,
    flip: impl Fn(bool, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Stateful<Div> {
    parts::toggle(
        SharedString::from(format!("plugin-switch-{id}")),
        on,
        flip,
        cx,
    )
    .debug_selector(move || format!("plugin-switch-{id}"))
}

/// A linha de um plugin, na página Plugins e na primeira abertura: o ícone, o
/// nome (com "Novo", se `new`) e o resumo, de quem ele precisa (etiqueta no fundo `badge`) e o
/// interruptor.
pub(crate) fn plugin_row(
    id: &'static str,
    icon: IconName,
    on: bool,
    new: bool,
    badge: Hsla,
    switch: Stateful<Div>,
    cx: &App,
) -> Stateful<Div> {
    let theme = cx.theme();
    let (icon_color, name_color) = if on {
        (theme.secondary_foreground, theme.foreground)
    } else {
        (theme.muted_foreground, theme.secondary_foreground)
    };
    let name = div()
        .h_flex()
        .gap(zoomed(cx, SPACE_2))
        .text_size(zoomed(cx, TEXT_LARGE))
        .line_height(zoomed(cx, PLUGIN_NAME_LINE))
        .text_color(name_color)
        .child(title(id))
        .when(new, |this| this.child(new_label(id, cx)));
    let summary = div()
        .text_size(zoomed(cx, TEXT_SMALL))
        .line_height(zoomed(cx, PLUGIN_SUMMARY_LINE))
        .text_color(theme.muted_foreground)
        .truncate()
        .child(t(&key(id, "summary")));
    div()
        .id(SharedString::from(format!("plugin-row-{id}")))
        .debug_selector(move || format!("plugin-row-{id}"))
        .h_flex()
        .h(zoomed(cx, PLUGIN_ROW))
        .px(zoomed(cx, SPACE_4))
        .gap(zoomed(cx, PLUGIN_ROW_GAP))
        .child(
            Icon::new(icon)
                .size(zoomed(cx, PLUGIN_ROW_ICON))
                .text_color(icon_color),
        )
        .child(div().v_flex().flex_1().min_w_0().child(name).child(summary))
        .children(
            needs(cx, id)
                .iter()
                .map(|need| needs_label(id, need, badge, cx)),
        )
        .child(switch)
}

/// A etiqueta de quem chegou numa atualização. No claro o fundo é opaco e mais
/// fraco: sobre a linha escolhida, os 18% do escuro tirariam o contraste do texto.
fn new_label(id: &'static str, cx: &App) -> Div {
    let theme = cx.theme();
    let background = if theme.is_dark() {
        theme.ring.opacity(0.18)
    } else {
        theme.background.blend(theme.ring.opacity(0.08))
    };
    div()
        .debug_selector(move || format!("plugin-new-{id}"))
        .h_flex()
        .flex_none()
        .h(zoomed(cx, PLUGIN_NEW))
        .px(zoomed(cx, PLUGIN_NEW_PADDING))
        .rounded_full()
        .text_size(zoomed(cx, TEXT_CAPTION))
        .font_semibold()
        .bg(background)
        .text_color(theme.link)
        .child(t("settings.plugins.new"))
}

/// A etiqueta de quem não funciona sem outro.
fn needs_label(id: &'static str, need: &str, background: Hsla, cx: &App) -> Div {
    div()
        .debug_selector(move || format!("plugin-needs-{id}"))
        .h_flex()
        .flex_none()
        .h(zoomed(cx, PLUGIN_BADGE))
        .px(zoomed(cx, SPACE_2))
        .rounded_full()
        .whitespace_nowrap()
        .text_size(zoomed(cx, TEXT_CAPTION))
        .bg(background)
        .text_color(cx.theme().secondary_foreground)
        .child(tf("settings.plugins.needs", &[("name", &title(need))]))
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

/// O cartão do escolhido: o que é, o que traz, as relações e, ligado, o que
/// muda sem ele.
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
    let all = listed(cx);
    let relations: Vec<AnyElement> = about
        .with
        .iter()
        .filter_map(|with| {
            let (_, other) = all.iter().find(|(id, _)| *id == with.id)?;
            Some(relation_row(with, other.icon, cx).into_any_element())
        })
        .collect();
    div()
        .v_flex()
        .debug_selector(move || format!("plugin-card-{id}"))
        .child(parts::card(rows, cx))
        .when(!relations.is_empty(), |this| {
            let heading = t("settings.plugins.with");
            this.child(parts::section_title(heading, SPACE_6, cx))
                .child(parts::card(relations, cx))
        })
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

/// A moldura das linhas do cartão: o ícone e, ao lado, o que a linha diz.
fn card_row(icon: IconName, cx: &App) -> Div {
    div()
        .h_flex()
        // O divisor de cima conta na altura da linha.
        .min_h(zoomed(cx, SETTINGS_SUMMARY_ROW) - px(1.))
        .px(zoomed(cx, SPACE_4))
        .py(zoomed(cx, SPACE_2))
        .gap(zoomed(cx, SPACE_3))
        .text_size(zoomed(cx, TEXT_BODY))
        .child(
            Icon::new(icon)
                .size(zoomed(cx, PLUGIN_BRINGS_ICON))
                .text_color(cx.theme().muted_foreground),
        )
}

/// Uma coisa que o plugin acrescenta, com o atalho do comando. Desligado, o
/// comando não tem atalho.
fn brought_row(item: &Brings, cx: &App) -> Div {
    let keys = item.command.and_then(|command| shortcut(command, cx));
    card_row(item.icon, cx)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(parts::rich(&t(item.key), cx)),
        )
        .children(keys.map(|keys| keycaps(&keys, cx)))
}

/// Um outro plugin, o que os dois fazem juntos e se ele está ligado.
fn relation_row(with: &With, icon: IconName, cx: &App) -> Div {
    let other = with.id;
    let (state, state_key) = if is_on(cx, other) {
        ("on", "settings.plugins.state.on")
    } else {
        ("off", "settings.plugins.state.off")
    };
    let text = div()
        .v_flex()
        .flex_1()
        .min_w_0()
        .gap(px(1.))
        .child(title(other))
        .child(parts::help(t(with.key), cx));
    card_row(icon, cx).child(text).child(
        div()
            .debug_selector(move || format!("plugin-with-{other}-{state}"))
            .flex_none()
            .text_size(zoomed(cx, TEXT_SMALL))
            .text_color(cx.theme().secondary_foreground)
            .child(t(state_key)),
    )
}
