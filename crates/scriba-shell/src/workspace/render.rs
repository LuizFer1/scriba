//! O desenho da janela: barra de título, trilho, barras laterais e painéis com
//! abas.

use gpui_kit::assets::IconName;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::resizable::{h_resizable, resizable_panel};
use gpui_kit::component::{ActiveTheme as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::Workspace;
use super::chrome::{icon_button, segmented, segmented_tight};
use super::panels::{self, Placement, ViewSpec, views};
use super::sidebars::first_right;
use super::tabs::Content;
use crate::app;
use crate::commands::display_keys;
use crate::commands::shell::{Commands, KEY_CONTEXT};
use crate::i18n::t;

use crate::theme::metrics::*;

/// O atalho de um comando, para mostrar ao lado do texto.
pub fn shortcut(command: &str, cx: &App) -> Option<String> {
    cx.global::<Commands>()
        .keymap
        .keys_for(command)
        .map(display_keys)
}

impl Workspace {
    fn render_right(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let (guests, specs): (Vec<ViewSpec>, Vec<ViewSpec>) = views(cx, Placement::Right)
            .into_iter()
            .partition(|spec| panels::is_from_guest(cx, spec.id));
        let current = self.right_view.or_else(|| first_right(cx));
        let content = current.and_then(|id| self.view(id, window, cx));
        let selected = specs.iter().position(|spec| Some(spec.id) == current);
        let workspace = cx.weak_entity();
        let ids: Vec<&'static str> = specs.iter().map(|spec| spec.id).collect();
        let items = specs
            .iter()
            .map(|spec| {
                let label = t(&format!("right_panel.tab.{}", spec.id));
                (format!("right-{}", spec.id), label)
            })
            .collect();
        let pick = move |index: usize, window: &mut Window, cx: &mut App| {
            workspace
                .update(cx, |this, cx| this.open_view(ids[index], window, cx))
                .ok();
        };
        let tabs = if guests.is_empty() {
            segmented("right-tabs", items, selected, pick, cx)
        } else {
            segmented_tight("right-tabs", items, selected, pick, cx)
        };
        let tabs = div()
            .id("right-tabs-row")
            .flex()
            .flex_1()
            .min_w_0()
            .overflow_x_scroll()
            .when(!specs.is_empty(), |this| this.child(tabs));
        let more = (!guests.is_empty()).then(|| Self::guest_panels(guests, current, cx));
        let theme = cx.theme();
        div()
            .v_flex()
            .size_full()
            .bg(theme.sidebar)
            .border_l_1()
            .border_color(theme.border)
            .map(|this| match content {
                Some(view) => this
                    .child(
                        div()
                            .h_flex()
                            .flex_none()
                            .h(app::zoomed(cx, crate::theme::HEADER_HEIGHT))
                            .gap(app::zoomed(cx, SPACE_1))
                            .px(app::zoomed(cx, SPACE_2))
                            .child(tabs)
                            .children(more),
                    )
                    .child(div().flex_1().min_h_0().child(view)),
                None => this.child(
                    div()
                        .p_3()
                        .text_color(theme.muted_foreground)
                        .child(t("right_panel.empty")),
                ),
            })
            .into_any_element()
    }

    /// Os painéis dos convidados, num menu: são quantos a pessoa instalar, com
    /// títulos que não caberiam entre as abas.
    fn guest_panels(
        specs: Vec<ViewSpec>,
        current: Option<&'static str>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let workspace = cx.weak_entity();
        let on = specs.iter().any(|spec| Some(spec.id) == current);
        let button = icon_button("right-guests", IconName::Puzzle, ICON_BUTTON, 16., on, cx)
            .tooltip(t("right_panel.guests"))
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                specs.iter().fold(menu, |menu, spec| {
                    let (workspace, id) = (workspace.clone(), spec.id);
                    // Com um ícone, o menu não mostraria a marca do que está aberto.
                    let item = PopupMenuItem::new(t(spec.title_key)).checked(Some(id) == current);
                    menu.item(item.on_click(move |_, window, cx| {
                        workspace
                            .update(cx, |this, cx| this.open_view(id, window, cx))
                            .ok();
                    }))
                })
            });
        div()
            .flex_none()
            .debug_selector(|| "right-guests".to_owned())
            .child(button)
    }

    /// Um painel com abas; `right`, o painel direito, fica sob a barra de abas.
    fn render_pane(
        &mut self,
        pane: usize,
        right: Option<AnyElement>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(state) = self.panes.panes().get(pane) else {
            return div().into_any_element();
        };
        let active = state.active;
        let content = match state.items.get(active).map(|tab| &tab.content) {
            Some(Content::Note(note)) => match &note.custom {
                Some(custom) => custom.view().into_any_element(),
                None => note.view.clone().into_any_element(),
            },
            Some(Content::View(id)) => {
                let id = *id;
                match self.view(id, window, cx) {
                    Some(view) => view.into_any_element(),
                    None => div().into_any_element(),
                }
            }
            None => self.render_empty(cx),
        };
        let tab_bar = self.render_tab_bar(pane, cx);
        let header = self.render_pane_header(pane, cx);
        let column = div()
            .v_flex()
            .size_full()
            .min_w_0()
            .children(header)
            .child(div().flex_1().min_h_0().overflow_hidden().child(content));
        let body = match right {
            None => column.into_any_element(),
            Some(right) => h_resizable(("pane-right", pane))
                .child(resizable_panel().child(column))
                .child(
                    resizable_panel()
                        .size(app::zoomed(cx, RIGHT_PANEL_WIDTH))
                        .fixed()
                        .size_range(
                            app::zoomed(cx, RIGHT_PANEL_MIN)..app::zoomed(cx, RIGHT_PANEL_MAX),
                        )
                        .child(right),
                )
                .into_any_element(),
        };
        div()
            .id(("pane", pane))
            .v_flex()
            .size_full()
            .min_w_0()
            .capture_any_mouse_down(
                cx.listener(move |this, _, window, cx| this.focus_pane(pane, window, cx)),
            )
            .children(tab_bar)
            .child(div().flex_1().min_h_0().child(body))
            .into_any_element()
    }

    /// Os painéis lado a lado; o painel direito vai no último.
    fn render_main(
        &mut self,
        mut right: Option<AnyElement>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let count = self.panes.panes().len();
        if count == 1 {
            return self.render_pane(0, right, window, cx);
        }
        let mut group = h_resizable(("panes", count));
        for pane in 0..count {
            let last = if pane + 1 == count {
                right.take()
            } else {
                None
            };
            let content = self.render_pane(pane, last, window, cx);
            group = group.child(
                resizable_panel().child(
                    div()
                        .size_full()
                        .when(pane > 0, |this| {
                            this.border_l_1().border_color(cx.theme().border)
                        })
                        .child(content),
                ),
            );
        }
        group.into_any_element()
    }

    fn render_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let left = self.view(self.left_view, window, cx);
        let right = self.shows_right(cx).then(|| self.render_right(window, cx));
        let main = self.render_main(right, window, cx);
        let rail = self.render_rail(cx).into_any_element();
        let sidebar = cx.theme().sidebar;
        div()
            .h_flex()
            .items_stretch()
            .flex_1()
            .min_h_0()
            .child(rail)
            .child(
                div().flex_1().min_w_0().h_full().child(
                    h_resizable("body")
                        .child(
                            resizable_panel()
                                .size(app::zoomed(cx, SIDEBAR_WIDTH))
                                .fixed()
                                .size_range(
                                    app::zoomed(cx, SIDEBAR_MIN)..app::zoomed(cx, SIDEBAR_MAX),
                                )
                                .visible(self.left_open)
                                .child(div().size_full().bg(sidebar).children(left)),
                        )
                        .child(resizable_panel().child(main)),
                ),
            )
            .into_any_element()
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let has_vault = self.fs(cx).is_some();
        self.follow_window_width(window);
        self.announce_update(window, cx);
        let title_bar = self.render_title_bar(window, cx).into_any_element();
        let body = if has_vault {
            self.render_body(window, cx)
        } else {
            self.render_without_vault(window, cx)
        };
        let status = has_vault.then(|| self.render_status(window, cx));
        let theme = cx.theme();
        div()
            .v_flex()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .font_family(theme.font_family.clone())
            .text_sm()
            .track_focus(&self.focus)
            .key_context(KEY_CONTEXT)
            .on_action(cx.listener(Self::run_command))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" && this.preview_visible() {
                    this.end_preview(cx);
                    cx.stop_propagation();
                }
            }))
            .on_scroll(cx.listener(|this, _, _, cx| this.end_preview(cx)))
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(|this, _, window, cx| this.nav_back(window, cx)),
            )
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Forward),
                cx.listener(|this, _, window, cx| this.nav_forward(window, cx)),
            )
            .child(title_bar)
            .child(body)
            .children(status)
            .children(self.render_preview(cx))
            .children(super::overlay::render(cx))
    }
}
