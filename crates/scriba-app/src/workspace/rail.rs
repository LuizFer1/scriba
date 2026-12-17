//! O trilho de ícones à esquerda: atalhos para as vistas.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::ContextMenuExt as _;
use gpui_kit::component::{ActiveTheme as _, Icon, Selectable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::Workspace;
use super::bar_menu::{Items, bar_menu};
use super::panels::{Placement, ViewRegistry, ViewSpec};
use super::tabs::Content;
use crate::app;
use crate::i18n::t;
use crate::settings::bars::{Bar, arrange};

use crate::theme::metrics::{
    RAIL_BAR_HEIGHT, RAIL_BAR_RADIUS, RAIL_BAR_WIDTH, RAIL_ICON_SIZE, RAIL_WIDTH,
};

pub(super) fn views(placement: Placement, cx: &App) -> Vec<ViewSpec> {
    cx.global::<ViewRegistry>().placed(placement).collect()
}

/// Todas as vistas que podem ter botão no trilho, na ordem do registro.
pub(crate) fn rail_items(cx: &App) -> Items {
    let right = views(Placement::Right, cx)
        .into_iter()
        .filter(|spec| spec.rail);
    views(Placement::Left, cx)
        .into_iter()
        .chain(views(Placement::Main, cx))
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

impl Workspace {
    fn rail_selected(&self, spec: ViewSpec) -> bool {
        match spec.placement {
            Placement::Left => self.left_open && self.left_view == spec.id,
            Placement::Right => self.right_open && self.right_view == Some(spec.id),
            _ => self
                .panes
                .active()
                .is_some_and(|tab| matches!(tab.content, Content::View(id) if id == spec.id)),
        }
    }

    pub(super) fn render_rail(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let items = rail_items(cx);
        let button = |spec: ViewSpec, selected: bool, cx: &mut Context<Self>| {
            let name = format!("rail-{}", spec.id);
            let panel_open = selected && spec.placement != Placement::Main;
            let marker = cx.theme().primary;
            let marked = div()
                .relative()
                .h_flex()
                .w(app::zoomed(cx, RAIL_WIDTH))
                .justify_center()
                .items_center()
                .debug_selector({
                    let name = name.clone();
                    move || name.clone()
                })
                .id(SharedString::from(format!("{name}-menu")))
                .context_menu(bar_menu(Bar::Ribbon, items.clone(), Some(spec.id)));
            marked
                .child(
                    Button::new(SharedString::from(name.clone()))
                        .ghost()
                        .selected(selected)
                        .icon(Icon::new(spec.icon).size(app::zoomed(cx, RAIL_ICON_SIZE)))
                        .tooltip(t(spec.title_key))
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
                                this.open_view(spec.id, window, cx);
                            }
                        })),
                )
                .when(panel_open, |this| {
                    this.child(
                        div()
                            .absolute()
                            .left_0()
                            .top_0()
                            .bottom_0()
                            .flex()
                            .items_center()
                            .child(
                                div()
                                    .debug_selector({
                                        let name = format!("{name}-open");
                                        move || name.clone()
                                    })
                                    .w(px(RAIL_BAR_WIDTH))
                                    .h(app::zoomed(cx, RAIL_BAR_HEIGHT))
                                    .rounded_r(px(RAIL_BAR_RADIUS))
                                    .bg(marker),
                            ),
                    )
                })
                .into_any_element()
        };
        let configured = app::settings(cx).ribbon.clone();
        let order = configured.as_deref();
        let top: Vec<AnyElement> = arranged(views(Placement::Left, cx), order)
            .into_iter()
            .map(|spec| button(spec, self.rail_selected(spec), cx))
            .collect();
        let mut bottom = views(Placement::Main, cx);
        bottom.extend(views(Placement::Right, cx).into_iter().filter(|s| s.rail));
        let bottom: Vec<AnyElement> = arranged(bottom, order)
            .into_iter()
            .map(|spec| button(spec, self.rail_selected(spec), cx))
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
            .py_2()
            .gap_1()
            .border_r_1()
            .border_color(theme.border)
            .bg(theme.sidebar)
            .children(top)
            .child(div().flex_1())
            .children(bottom)
    }
}
