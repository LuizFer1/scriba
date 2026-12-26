//! O trilho de ícones à esquerda: atalhos para as vistas.

use gpui_kit::component::menu::ContextMenuExt as _;
use gpui_kit::component::{ActiveTheme as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::Workspace;
use super::bar_menu::{Items, bar_menu};
use super::chrome::icon_button;
use super::panels::{Placement, ViewSpec, views};
use super::render::shortcut;
use super::tabs::Content;
use crate::app;
use crate::commands::shell::{self, Commands};
use crate::i18n::t;
use crate::settings::bars::{Bar, arrange};
use crate::update;

use crate::theme::metrics::{
    RADIUS_LG, RAIL_BAR_HEIGHT, RAIL_BAR_RADIUS, RAIL_BAR_WIDTH, RAIL_BUTTON, RAIL_DOT,
    RAIL_ICON_SIZE, RAIL_WIDTH, SPACE_0P5, SPACE_1P5, UPDATE_DOT,
};

/// Todas as vistas que podem ter botão no trilho, na ordem do registro.
pub(crate) fn rail_items(cx: &App) -> Items {
    let right = views(cx, Placement::Right)
        .into_iter()
        .filter(|spec| spec.rail);
    views(cx, Placement::Left)
        .into_iter()
        .chain(views(cx, Placement::Main))
        .chain(right)
        .map(|spec| (spec.id, spec.title_key))
        .collect()
}

/// As vistas na ordem e com os itens configurados para a ribbon.
fn arranged(specs: Vec<ViewSpec>, configured: Option<&[String]>) -> Vec<ViewSpec> {
    let ids: Vec<&'static str> = specs.iter().map(|spec| spec.id).collect();
    arrange(configured, &ids)
        .into_iter()
        .filter_map(|id| specs.iter().find(|spec| spec.id == id).copied())
        .collect()
}

/// A vista que fica sozinha embaixo do trilho.
const SETTINGS: &str = "settings";

impl Workspace {
    /// Marcado fica o painel da barra lateral ou a vista da aba ativa; uma
    /// vista aberta à direita já aparece marcada nas abas de lá.
    fn rail_selected(&self, spec: ViewSpec) -> bool {
        match spec.placement {
            Placement::Left => self.left_open && self.left_view == spec.id,
            Placement::Right => false,
            _ => self
                .panes
                .active()
                .is_some_and(|tab| matches!(tab.content, Content::View(id) if id == spec.id)),
        }
    }

    /// A vista está numa aba que não é a ativa.
    fn rail_elsewhere(&self, spec: ViewSpec) -> bool {
        spec.placement == Placement::Main
            && !self.rail_selected(spec)
            && self
                .panes
                .iter()
                .any(|tab| matches!(tab.content, Content::View(id) if id == spec.id))
    }

    fn rail_button(&self, spec: ViewSpec, items: &Items, cx: &mut Context<Self>) -> AnyElement {
        let name = format!("rail-{}", spec.id);
        let selected = self.rail_selected(spec);
        let panel_open = selected && spec.placement != Placement::Main;
        let elsewhere = self.rail_elsewhere(spec);
        let update = spec.id == SETTINGS && matches!(update::status(cx), update::Status::Ready(_));
        let label = t(spec.title_key);
        let keys = rail_shortcut(spec.id, cx);
        let theme = cx.theme();
        let (marker, dot, sidebar) = (theme.ring, theme.muted_foreground, theme.sidebar);
        let selector = |suffix: &'static str| {
            let name = format!("{name}{suffix}");
            move || name.clone()
        };
        div()
            .relative()
            .h_flex()
            .w(app::zoomed(cx, RAIL_WIDTH))
            .h(app::zoomed(cx, RAIL_BUTTON + 2.))
            .flex_none()
            .justify_center()
            .debug_selector(selector(""))
            .id(SharedString::from(format!("{name}-menu")))
            .context_menu(bar_menu(Bar::Ribbon, items.clone(), Some(spec.id)))
            .child(
                icon_button(
                    SharedString::from(name.clone()),
                    spec.icon,
                    RAIL_BUTTON,
                    RAIL_ICON_SIZE,
                    selected,
                    cx,
                )
                .rounded(px(RADIUS_LG))
                .tooltip(match &keys {
                    Some(keys) => format!("{label}  {keys}").into(),
                    None => label.clone(),
                })
                .on_click(cx.listener(move |this, _, window, cx| {
                    if spec.placement == Placement::Left
                        && this.left_open
                        && this.left_view == spec.id
                    {
                        this.toggle_sidebar(cx);
                    } else if spec.placement == Placement::Right
                        && this.right_open
                        && this.right_view == Some(spec.id)
                    {
                        this.toggle_right_sidebar(cx);
                    } else {
                        this.show_from_rail(spec.id, window, cx);
                    }
                })),
            )
            .when(panel_open, |this| {
                this.child(
                    div()
                        .absolute()
                        .left_0()
                        .top(app::zoomed(cx, (RAIL_BUTTON + 2. - RAIL_BAR_HEIGHT) / 2.))
                        .debug_selector(selector("-open"))
                        .w(px(RAIL_BAR_WIDTH))
                        .h(app::zoomed(cx, RAIL_BAR_HEIGHT))
                        .rounded_r(px(RAIL_BAR_RADIUS))
                        .bg(marker),
                )
            })
            .when(elsewhere, |this| {
                this.child(
                    div()
                        .absolute()
                        .right(px(7.))
                        .bottom(px(5.))
                        .debug_selector(selector("-elsewhere"))
                        .size(px(RAIL_DOT))
                        .rounded_full()
                        .bg(dot),
                )
            })
            .when(update, |this| {
                this.child(
                    div()
                        .absolute()
                        .right(px(8.))
                        .top(px(6.))
                        .debug_selector(selector("-update"))
                        .size(px(UPDATE_DOT + 4.))
                        .rounded_full()
                        .border_2()
                        .border_color(sidebar)
                        .bg(marker),
                )
            })
            .into_any_element()
    }

    /// Com um comando `view.<id>`, o botão faz o que o atalho faz (pode pôr
    /// o cursor num campo); sem ele, só mostra a vista.
    fn show_from_rail(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let command = format!("view.{id}");
        if cx.global::<Commands>().registry.get(&command).is_some() {
            shell::run(self, &command, window, cx);
        } else {
            self.open_view(id, window, cx);
        }
    }

    pub(super) fn render_rail(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let items = rail_items(cx);
        let configured = app::settings(cx).ribbon.clone();
        let order = configured.as_deref();
        let mut specs = views(cx, Placement::Left);
        specs.extend(views(cx, Placement::Main));
        specs.extend(
            views(cx, Placement::Right)
                .into_iter()
                .filter(|spec| spec.rail),
        );
        let (bottom, top): (Vec<ViewSpec>, Vec<ViewSpec>) = arranged(specs, order)
            .into_iter()
            .partition(|spec| spec.id == SETTINGS);
        let border = cx.theme().border;
        let mut column: Vec<AnyElement> = Vec::new();
        for (index, spec) in top.iter().enumerate() {
            let left = |at: usize| top.get(at).map(|spec| spec.placement == Placement::Left);
            // Uma linha entre as vistas da barra lateral e as que abrem em aba.
            if index > 0 && left(index - 1) != left(index) {
                column.push(
                    div()
                        .w(px(24.))
                        .h(px(1.))
                        .my(app::zoomed(cx, SPACE_1P5))
                        .flex_none()
                        .bg(border)
                        .into_any_element(),
                );
            }
            column.push(self.rail_button(*spec, &items, cx));
        }
        let bottom: Vec<AnyElement> = bottom
            .into_iter()
            .map(|spec| self.rail_button(spec, &items, cx))
            .collect();
        let theme = cx.theme();
        div()
            .id("rail")
            .context_menu(bar_menu(Bar::Ribbon, items.clone(), None))
            .v_flex()
            .flex_none()
            .w(app::zoomed(cx, RAIL_WIDTH))
            .h_full()
            .items_center()
            .py(app::zoomed(cx, SPACE_1P5))
            .gap(app::zoomed(cx, SPACE_0P5))
            .border_r_1()
            .border_color(theme.border)
            .bg(theme.sidebar)
            .children(column)
            .child(div().flex_1())
            .children(bottom)
    }
}

/// O atalho do comando que abre a vista, se houver: `view.<id>` ou `<id>.open`.
fn rail_shortcut(id: &str, cx: &App) -> Option<String> {
    shortcut(&format!("view.{id}"), cx).or_else(|| shortcut(&format!("{id}.open"), cx))
}
