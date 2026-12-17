//! O desenho da janela: barra de título, trilho, barras laterais e painéis com
//! abas.

use crate::theme::metrics::TextCaption as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::resizable::{h_resizable, resizable_panel};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::Workspace;
use super::chrome::segmented;
use super::panels::Placement;
use super::rail::views;
use super::tabs::Content;
use crate::app;
use crate::commands::display_keys;
use crate::commands::shell::{Commands, KEY_CONTEXT};
use crate::i18n::t;

use crate::theme::metrics::*;

/// O atalho de um comando, para mostrar ao lado do texto.
pub(crate) fn shortcut(command: &str, cx: &App) -> Option<String> {
    cx.global::<Commands>()
        .keymap
        .keys_for(command)
        .map(display_keys)
}

impl Workspace {
    fn render_right(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let specs = views(Placement::Right, cx);
        let current = self
            .right_view
            .or_else(|| specs.first().map(|spec| spec.id));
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
        let tabs = segmented(
            "right-tabs",
            items,
            selected,
            move |index, window, cx| {
                workspace
                    .update(cx, |this, cx| this.open_view(ids[index], window, cx))
                    .ok();
            },
            cx,
        );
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
                            .px(app::zoomed(cx, SPACE_2))
                            .child(tabs),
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

    fn render_empty(&self, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let actions = [
            ("empty-new", "note.new", "cmd.note_new"),
            ("empty-open", "note.quick_open", "cmd.quick_open"),
            ("empty-daily", "note.daily", "cmd.daily"),
            ("empty-palette", "palette.open", "cmd.palette"),
        ]
        .map(|(id, command, label)| {
            let button = Button::new(id)
                .ghost()
                .small()
                .w_full()
                .justify_start()
                .child(div().flex_1().text_left().child(t(label)))
                .children(
                    shortcut(command, cx)
                        .map(|keys| div().pl_2().text_caption().text_color(muted).child(keys)),
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    crate::commands::shell::run(this, command, window, cx)
                }));
            div()
                .w_full()
                .debug_selector(move || id.to_owned())
                .child(button)
        });
        div()
            .size_full()
            .child(
                div()
                    .v_flex()
                    .w(app::zoomed(cx, EMPTY_COLUMN_WIDTH))
                    .max_w_full()
                    .mx_auto()
                    .mt(relative(0.15))
                    .gap_1()
                    .child(div().text_lg().font_semibold().child(t("empty.title")))
                    .child(div().pb_3().text_color(muted).child(t("empty.subtitle")))
                    .children(actions),
            )
            .into_any_element()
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
            Some(Content::Note(note)) => match &note.base {
                Some(base) => base.clone().into_any_element(),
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
        let right = self.right_open.then(|| self.render_right(window, cx));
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
            self.render_welcome(cx)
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
    }
}
