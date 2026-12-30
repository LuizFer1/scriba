//! O menu das configurações e a moldura da página: título, coluna de opções
//! e coluna de resumo.

use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Escape, InputState};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::model::{Page, Section};
use super::registry::Group;
use super::{SettingsView, parts};
use crate::app::zoomed;
use crate::i18n::{t, tf};
use crate::theme::metrics::{
    CANVAS_LINE_HEIGHT, EMPTY_ICON, EMPTY_ICON_BOX, RADIUS_LG, RADIUS_MD, SETTINGS_ASIDE_GAP,
    SETTINGS_ASIDE_MIN, SETTINGS_COLUMN, SETTINGS_COLUMN_MIN, SETTINGS_MENU, SETTINGS_MENU_ITEM,
    SETTINGS_NARROW, SETTINGS_PAGE_X, SETTINGS_PAGE_Y, SETTINGS_STRIP_SEARCH, SETTINGS_TITLE_LINE,
    SPACE_0P5, SPACE_1, SPACE_1P5, SPACE_2, SPACE_2P5, SPACE_3, SPACE_4, TEXT_CAPTION, TEXT_LARGE,
    TEXT_TITLE, UPDATE_DOT,
};
use crate::update;
use crate::workspace::panel_parts::field;

/// Uma página no menu.
pub(super) struct Entry {
    pub index: usize,
    pub group: Group,
    pub title_key: &'static str,
    pub icon: IconName,
    pub dot: bool,
    pub active: bool,
}

pub(super) fn render(
    search: &Entity<InputState>,
    menu: Vec<Entry>,
    page: Option<Page>,
    narrow: bool,
    window: &mut Window,
    cx: &mut Context<SettingsView>,
) -> impl IntoElement + use<> {
    // Uma rolagem por página: cada uma abre no topo.
    let scroll = ElementId::from(page.as_ref().map_or("settings-page", |page| page.title_key));
    let page = match page {
        Some(page) => page_view(page, narrow, window, cx).into_any_element(),
        None => no_results(cx).into_any_element(),
    };
    let menu = if narrow {
        strip(search, menu, cx)
    } else {
        sidebar(search, menu, cx)
    };
    let theme = cx.theme();
    div()
        .relative()
        .flex()
        .when(narrow, |this| this.flex_col())
        .size_full()
        .bg(theme.background)
        .text_color(theme.foreground)
        .text_size(zoomed(cx, TEXT_LARGE))
        .line_height(relative(CANVAS_LINE_HEIGHT))
        .child(width_watch(narrow, cx))
        .child(menu)
        .child(
            div()
                .id(scroll)
                .debug_selector(|| "settings-page".to_owned())
                .flex_1()
                .min_w_0()
                .min_h_0()
                .overflow_y_scroll()
                .child(page),
        )
}

/// Mede a vista e a refaz quando ela passa a ser estreita ou deixa de ser.
fn width_watch(narrow: bool, cx: &mut Context<SettingsView>) -> impl IntoElement + use<> {
    let (view, limit) = (cx.weak_entity(), zoomed(cx, SETTINGS_NARROW));
    canvas(
        move |bounds, window, cx| {
            let now = bounds.size.width < limit;
            if now != narrow {
                window.defer(cx, move |_, cx| {
                    view.update(cx, |this, cx| this.set_narrow(now, cx)).ok();
                });
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_full()
}

/// O campo de busca do menu; Esc o limpa.
fn search_field(search: &Entity<InputState>, cx: &App) -> Div {
    let clear = search.clone();
    div()
        .on_action(move |_: &Escape, window, cx| {
            if clear.read(cx).value().is_empty() {
                cx.propagate();
                return;
            }
            clear.update(cx, |input, cx| input.set_value("", window, cx));
        })
        .child(field(search, IconName::Search, SETTINGS_MENU_ITEM, cx).rounded(px(RADIUS_MD)))
}

/// O menu de uma vista estreita, sobre a página: a busca e um ícone por página.
fn strip(search: &Entity<InputState>, menu: Vec<Entry>, cx: &mut Context<SettingsView>) -> Div {
    let icons: Vec<_> = menu.iter().map(|entry| icon_item(entry, cx)).collect();
    div()
        .h_flex()
        .flex_wrap()
        .flex_none()
        .px(zoomed(cx, SPACE_4))
        .py(zoomed(cx, SPACE_2P5))
        .gap(zoomed(cx, SPACE_2))
        .border_b_1()
        .border_color(cx.theme().border)
        .child(
            search_field(search, cx)
                .flex_1()
                .flex_basis(zoomed(cx, SETTINGS_STRIP_SEARCH)),
        )
        .child(
            div()
                .h_flex()
                .flex_wrap()
                .gap(zoomed(cx, SPACE_0P5))
                .children(icons),
        )
}

fn sidebar(search: &Entity<InputState>, menu: Vec<Entry>, cx: &mut Context<SettingsView>) -> Div {
    let theme = cx.theme();
    let (muted, border) = (theme.muted_foreground, theme.border);
    let heading = |key: &str, cx: &App| {
        div()
            .text_size(zoomed(cx, TEXT_CAPTION))
            .text_color(muted)
            .px(zoomed(cx, SPACE_2P5))
            .pt(zoomed(cx, SPACE_3))
            .pb(zoomed(cx, SPACE_1))
            .child(t(key))
    };
    let mut groups = Vec::new();
    for group in Group::ALL {
        let items: Vec<_> = menu
            .iter()
            .filter(|entry| entry.group == group)
            .map(|entry| item(entry, cx).into_any_element())
            .collect();
        if !items.is_empty() {
            groups.push(heading(group.title_key(), cx).into_any_element());
            groups.extend(items);
        }
    }
    div()
        .v_flex()
        .flex_none()
        .h_full()
        .w(zoomed(cx, SETTINGS_MENU))
        .py(zoomed(cx, SPACE_4))
        .px(zoomed(cx, SPACE_2P5))
        .gap(zoomed(cx, SPACE_0P5))
        .border_r_1()
        .border_color(border)
        .child(search_field(search, cx))
        .child(div().h(zoomed(cx, SPACE_1P5)))
        .children(groups)
        .child(div().flex_1())
        .child(
            div()
                .px(zoomed(cx, SPACE_2P5))
                .text_size(zoomed(cx, TEXT_CAPTION))
                .text_color(muted)
                .child(tf(
                    "settings.version",
                    &[("version", &update::version().to_string())],
                )),
        )
}

/// O que é igual nos dois menus: a altura, a cor de fundo, o ícone e o clique.
fn entry_frame(entry: &Entry, cx: &mut Context<SettingsView>) -> Stateful<Div> {
    let theme = cx.theme();
    let index = entry.index;
    let icon = if entry.active {
        theme.link
    } else {
        theme.muted_foreground
    };
    div()
        .id(("settings-menu", index))
        .debug_selector(move || format!("settings-menu-{index}"))
        .h_flex()
        .h(zoomed(cx, SETTINGS_MENU_ITEM))
        .rounded(px(RADIUS_MD))
        .cursor_pointer()
        .map(|this| {
            let fill = theme.accent;
            if entry.active {
                this.bg(fill)
            } else {
                this.hover(move |style| style.bg(fill))
            }
        })
        .child(Icon::new(entry.icon).size(zoomed(cx, 16.)).text_color(icon))
        .on_click(cx.listener(move |this, _, _, cx| this.select(index, cx)))
}

/// O ponto de uma atualização pronta.
fn update_dot(cx: &App) -> Div {
    div()
        .debug_selector(|| "settings-update-dot".to_owned())
        .size(zoomed(cx, UPDATE_DOT))
        .rounded_full()
        .bg(cx.theme().ring)
}

fn item(entry: &Entry, cx: &mut Context<SettingsView>) -> Stateful<Div> {
    let frame = entry_frame(entry, cx);
    let theme = cx.theme();
    let color = if entry.active {
        theme.foreground
    } else {
        theme.secondary_foreground
    };
    frame
        .gap(zoomed(cx, SPACE_2P5))
        .px(zoomed(cx, SPACE_2P5))
        .text_color(color)
        .when(entry.active, |this| this.font_semibold())
        .child(div().flex_1().child(t(entry.title_key)))
        .when(entry.dot, |this| this.child(update_dot(cx)))
}

/// Uma página na faixa: só o ícone, com o nome na dica.
fn icon_item(entry: &Entry, cx: &mut Context<SettingsView>) -> Stateful<Div> {
    let title = t(entry.title_key);
    let corner = zoomed(cx, SPACE_1P5);
    entry_frame(entry, cx)
        .relative()
        .justify_center()
        .w(zoomed(cx, SETTINGS_MENU_ITEM))
        .role(Role::Button)
        .aria_label(title.clone())
        .tooltip(move |window, cx| Tooltip::new(title.clone()).build(window, cx))
        .when(entry.dot, |this| {
            this.child(update_dot(cx).absolute().top(corner).right(corner))
        })
}

fn section(section: Section, window: &mut Window, cx: &mut App) -> Div {
    let Section {
        title_key,
        badge,
        help_key,
        note_key,
        rows,
        framed,
        top,
    } = section;
    let rows: Vec<AnyElement> = rows
        .into_iter()
        .map(|row| (row.build)(window, cx))
        .collect();
    let badge = badge.map(|badge| badge(window, cx));
    div()
        .v_flex()
        .when_some(title_key, |this, key| {
            let title = parts::section_title(t(key), top, cx).children(badge);
            this.child(title.when(help_key.is_some(), |title| title.mb(zoomed(cx, SPACE_1))))
        })
        .when_some(help_key, |this, key| {
            this.child(parts::caption(t(key), cx).mb(zoomed(cx, SPACE_2P5)))
        })
        .map(|this| {
            if framed {
                this.child(parts::card(rows, cx))
            } else {
                this.children(rows)
            }
        })
        .when_some(note_key, |this, key| {
            this.child(parts::caption(t(key), cx).mt(zoomed(cx, SPACE_2P5)))
        })
}

fn page_view(page: Page, narrow: bool, window: &mut Window, cx: &mut App) -> Div {
    let Page {
        title_key,
        header,
        lead,
        sections,
        aside,
        wide,
        ..
    } = page;
    let header = header.map(|header| header(window, cx));
    let lead = lead.map(|lead| lead(window, cx));
    let sections: Vec<Div> = sections
        .into_iter()
        .map(|one| section(one, window, cx))
        .collect();
    let aside = aside.map(|(top, aside)| (top, aside(window, cx)));
    let side = if narrow { SPACE_4 } else { SETTINGS_PAGE_X };
    div()
        .h_flex()
        .items_start()
        .flex_wrap()
        .px(zoomed(cx, side))
        .py(zoomed(cx, SETTINGS_PAGE_Y))
        .gap_x(zoomed(cx, SETTINGS_ASIDE_GAP))
        .child(
            div()
                .v_flex()
                .min_w_0()
                .map(|this| {
                    if wide {
                        this.flex_1()
                    } else {
                        // Cresce antes da coluna da direita, até a largura cheia.
                        this.flex_grow(1000.)
                            .flex_basis(zoomed(cx, SETTINGS_COLUMN_MIN))
                            .max_w(zoomed(cx, SETTINGS_COLUMN))
                    }
                })
                .child(title_line(title_key, header, cx))
                .children(lead)
                .children(sections),
        )
        .when_some(aside, |this, (top, aside)| {
            this.child(
                // Sem espaço ao lado, desce para baixo das opções.
                div()
                    .debug_selector(|| "settings-aside".to_owned())
                    .v_flex()
                    .flex_grow(1.)
                    .flex_basis(zoomed(cx, SETTINGS_ASIDE_MIN))
                    .min_w_0()
                    .mt(zoomed(cx, top))
                    .gap(zoomed(cx, SPACE_2))
                    .child(aside),
            )
        })
}

/// O título e o que há ao lado dele, os dois na primeira linha se o segundo tiver
/// mais de uma.
fn title_line(title_key: &str, header: Option<AnyElement>, cx: &App) -> Div {
    let line = zoomed(cx, SETTINGS_TITLE_LINE);
    div()
        .h_flex()
        .items_start()
        .gap(zoomed(cx, SPACE_4))
        .child(
            div()
                .text_size(zoomed(cx, TEXT_TITLE))
                .line_height(line)
                .font_semibold()
                .child(t(title_key)),
        )
        .children(header.map(|header| {
            let header = div().flex_1().min_w_0().child(header);
            div().h_flex().flex_1().min_w_0().min_h(line).child(header)
        }))
}

fn no_results(cx: &App) -> Div {
    let theme = cx.theme();
    div()
        .debug_selector(|| "settings-no-results".to_owned())
        .v_flex()
        .items_center()
        .gap(zoomed(cx, SPACE_3))
        .pt(zoomed(cx, 120.))
        .text_color(theme.muted_foreground)
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(zoomed(cx, EMPTY_ICON_BOX))
                .rounded(px(RADIUS_LG))
                .bg(theme.popover)
                .child(Icon::new(IconName::Search).size(zoomed(cx, EMPTY_ICON))),
        )
        .child(t("settings.no_results"))
}
