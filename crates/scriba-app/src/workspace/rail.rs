//! O trilho de ícones à esquerda: atalhos para as vistas.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Icon, Selectable as _, StyledExt as _};
use gpui_kit::*;

use super::Workspace;
use super::panels::{Placement, ViewRegistry, ViewSpec};
use super::tabs::Content;
use crate::app;
use crate::i18n::t;

const RAIL_WIDTH: f32 = 44.;

pub(super) fn views(placement: Placement, cx: &App) -> Vec<ViewSpec> {
    cx.global::<ViewRegistry>().placed(placement).collect()
}

impl Workspace {
    pub(super) fn render_rail(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let button = |spec: ViewSpec, selected: bool, cx: &mut Context<Self>| {
            let name = format!("rail-{}", spec.id);
            let marked = div().debug_selector({
                let name = name.clone();
                move || name.clone()
            });
            marked.child(
                Button::new(SharedString::from(name))
                    .ghost()
                    .selected(selected)
                    .icon(Icon::new(spec.icon))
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
        };
        let top: Vec<Div> = views(Placement::Left, cx)
            .into_iter()
            .map(|spec| {
                let selected = self.left_open && self.left_view == spec.id;
                button(spec, selected, cx)
            })
            .collect();
        let mut bottom: Vec<Div> = views(Placement::Main, cx)
            .into_iter()
            .map(|spec| {
                let selected = self
                    .panes
                    .active()
                    .is_some_and(|tab| matches!(tab.content, Content::View(id) if id == spec.id));
                button(spec, selected, cx)
            })
            .collect();
        let right_rail = views(Placement::Right, cx).into_iter().filter(|s| s.rail);
        for spec in right_rail {
            let selected = self.right_open && self.right_view == Some(spec.id);
            bottom.push(button(spec, selected, cx));
        }
        let theme = cx.theme();
        div()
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
