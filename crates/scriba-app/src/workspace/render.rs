//! O desenho da janela: barra de título, trilho, barras laterais e painéis com
//! abas.

use crate::theme::metrics::TextCaption as _;
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::ContextMenuExt as _;
use gpui_kit::component::resizable::{h_resizable, resizable_panel};
use gpui_kit::component::{
    ActiveTheme as _, Icon, Selectable as _, Sizable as _, StyledExt as _, TitleBar,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use std::path::Path;

use super::Workspace;
use super::panels::Placement;
use super::rail::views;
use super::tab_menu::tab_menu;
use super::tabs::{Content, Tab};
use crate::app;
use crate::commands::display_keys;
use crate::commands::shell::{Commands, KEY_CONTEXT};
use crate::i18n::t;
use crate::i18n::tf;

use crate::theme::HEADER_HEIGHT as TAB_BAR_HEIGHT;
use crate::theme::metrics::*;

/// Uma aba sendo arrastada.
#[derive(Clone)]
struct DraggedTab {
    pane: usize,
    index: usize,
    title: SharedString,
}

impl Render for DraggedTab {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .px_3()
            .py_1()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .text_color(theme.popover_foreground)
            .text_sm()
            .child(self.title.clone())
    }
}

/// O atalho de um comando, para mostrar ao lado do texto.
pub(crate) fn shortcut(command: &str, cx: &App) -> Option<String> {
    cx.global::<Commands>()
        .keymap
        .keys_for(command)
        .map(display_keys)
}

impl Workspace {
    fn render_title_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let name = self.vault.read(cx).name();
        let has_vault = name.is_some();
        let standalone = self.vault.read(cx).mode.is_standalone();
        let previous = self
            .previous_vault
            .as_deref()
            .and_then(Path::file_name)
            .map(|name| name.to_string_lossy().into_owned());
        TitleBar::new()
            // No Linux o botão de fechar remove a janela sem passar por
            // `on_window_should_close`: perguntar aqui também.
            .on_close_window(cx.listener(|this, _, window, cx| {
                if this.request_window_close(window, cx) {
                    window.remove_window();
                }
            }))
            .child(
                div()
                    .h_flex()
                    .gap_1()
                    .when(has_vault, |this| {
                        this.child(
                            Button::new("toggle-sidebar")
                                .ghost()
                                .xsmall()
                                .icon(Icon::new(IconName::PanelLeft))
                                .tooltip(t("titlebar.toggle_sidebar"))
                                .on_click(cx.listener(|this, _, _, cx| this.toggle_sidebar(cx))),
                        )
                    })
                    .child(match name {
                        Some(_) if standalone => div()
                            .text_sm()
                            .child(t("titlebar.standalone"))
                            .into_any_element(),
                        Some(name) => Button::new("switch-vault")
                            .ghost()
                            .xsmall()
                            .label(name)
                            .tooltip(t("titlebar.switch_vault"))
                            .on_click(
                                cx.listener(|this, _, window, cx| this.close_vault(window, cx)),
                            )
                            .into_any_element(),
                        None => div().text_sm().child("Scriba").into_any_element(),
                    })
                    .when_some(previous.filter(|_| standalone), |this, previous| {
                        this.child(
                            div().debug_selector(|| "back-to-vault".to_owned()).child(
                                Button::new("back-to-vault")
                                    .ghost()
                                    .xsmall()
                                    .label(tf("titlebar.back_to", &[("vault", &previous)]))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.back_to_vault(window, cx)
                                    })),
                            ),
                        )
                    }),
            )
            .child(div().h_flex().pr_1().when(has_vault, |this| {
                this.child(
                    Button::new("toggle-right-sidebar")
                        .ghost()
                        .xsmall()
                        .icon(Icon::new(IconName::PanelRight))
                        .tooltip(t("titlebar.toggle_right_sidebar"))
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_right_sidebar(cx))),
                )
            }))
    }

    fn render_right(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let specs = views(Placement::Right, cx);
        let current = self
            .right_view
            .or_else(|| specs.first().map(|spec| spec.id));
        let content = current.and_then(|id| self.view(id, window, cx));
        let tabs: Vec<Button> = specs
            .into_iter()
            .map(|spec| {
                Button::new(SharedString::from(format!("right-{}", spec.id)))
                    .ghost()
                    .xsmall()
                    .selected(current == Some(spec.id))
                    .label(t(spec.title_key))
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.open_view(spec.id, window, cx)),
                    )
            })
            .collect();
        let theme = cx.theme();
        div()
            .v_flex()
            .size_full()
            .bg(theme.sidebar)
            .map(|this| match content {
                Some(view) => this
                    .child(div().h_flex().flex_wrap().p_1().gap_1().children(tabs))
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

    fn render_tab(
        &self,
        pane: usize,
        index: usize,
        active: bool,
        tab: &Tab,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = tab.id;
        let title = tab.title(cx);
        let unsaved = tab.shows_unsaved(app::settings(cx).autosave);
        let pinned = self.panes.is_pinned(pane, index);
        let theme = cx.theme();
        let (hover, current) = (theme.accent, theme.background);
        let drag = DraggedTab {
            pane,
            index,
            title: title.clone(),
        };
        div()
            .id(("tab", id as usize))
            .debug_selector(move || format!("tab-{pane}-{index}"))
            .relative()
            .h_flex()
            .flex_none()
            .h_full()
            .max_w(px(220.))
            .gap_1p5()
            .pl_3()
            .pr_1()
            .border_r_1()
            .border_color(theme.border)
            .text_color(theme.muted_foreground)
            .hover(|style| style.bg(hover))
            .when(active, |this| {
                this.bg(current).text_color(theme.foreground).child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .h(px(2.))
                        .bg(theme.primary),
                )
            })
            .child(div().min_w_0().truncate().child(title))
            .when(unsaved, |this| {
                this.child(
                    div()
                        .flex_none()
                        .size(px(7.))
                        .rounded_full()
                        .bg(theme.primary),
                )
            })
            .child(
                Button::new(("tab-close", id as usize))
                    .ghost()
                    .xsmall()
                    .icon(Icon::new(if pinned { IconName::Pin } else { IconName::X }))
                    .tooltip(t(if pinned {
                        "menu.unpin_tab"
                    } else {
                        "menu.close_tab"
                    }))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        if pinned {
                            this.toggle_pin_tab(id, window, cx);
                        } else {
                            this.close_tab(id, window, cx);
                        }
                    })),
            )
            .on_click(
                cx.listener(move |this, _, window, cx| this.activate_tab(pane, index, window, cx)),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(move |this, _, window, cx| {
                    // Senão o clique leva o foco para a janela depois que a
                    // próxima nota o recebeu.
                    window.prevent_default();
                    if !this.is_pinned_tab(id) {
                        this.close_tab(id, window, cx)
                    }
                }),
            )
            .on_drag(drag, |drag, _, _, cx| cx.new(|_| drag.clone()))
            .drag_over::<DraggedTab>(move |style, _, _, _| style.bg(hover))
            .on_drop(cx.listener(move |this, drag: &DraggedTab, window, cx| {
                this.move_tab((drag.pane, drag.index), pane, index, window, cx)
            }))
            .context_menu(tab_menu(cx.weak_entity(), id))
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

    fn render_pane(
        &mut self,
        pane: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(state) = self.panes.panes().get(pane) else {
            return div().into_any_element();
        };
        let active = state.active;
        let count = state.items.len();
        let tabs: Vec<AnyElement> = state
            .items
            .iter()
            .enumerate()
            .map(|(index, tab)| self.render_tab(pane, index, index == active, tab, cx))
            .collect();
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
        let header = self.render_pane_header(pane, cx);
        let theme = cx.theme();
        let hover = theme.accent;
        div()
            .id(("pane", pane))
            .v_flex()
            .size_full()
            .min_w_0()
            .capture_any_mouse_down(
                cx.listener(move |this, _, window, cx| this.focus_pane(pane, window, cx)),
            )
            .when(count > 0, |this| {
                this.child(
                    div()
                        .id(("tab-bar", pane))
                        .h_flex()
                        .flex_none()
                        .w_full()
                        .h(app::zoomed(cx, TAB_BAR_HEIGHT))
                        .overflow_x_scroll()
                        .border_b_1()
                        .border_color(theme.border)
                        .bg(theme.tab_bar)
                        .children(tabs)
                        .child(
                            // Soltar no espaço vazio põe a aba no fim.
                            div()
                                .id(("tab-end", pane))
                                .flex_1()
                                .min_w(px(24.))
                                .h_full()
                                .drag_over::<DraggedTab>(move |style, _, _, _| style.bg(hover))
                                .on_drop(cx.listener(
                                    move |this, drag: &DraggedTab, window, cx| {
                                        let from = (drag.pane, drag.index);
                                        this.move_tab(from, pane, usize::MAX, window, cx)
                                    },
                                )),
                        ),
                )
            })
            .children(header)
            .child(div().flex_1().min_h_0().overflow_hidden().child(content))
            .into_any_element()
    }

    fn render_main(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let count = self.panes.panes().len();
        if count == 1 {
            return self.render_pane(0, window, cx);
        }
        let mut group = h_resizable(("panes", count));
        for pane in 0..count {
            let content = self.render_pane(pane, window, cx);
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
        let main = self.render_main(window, cx);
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
                                .size_range(
                                    app::zoomed(cx, SIDEBAR_MIN)..app::zoomed(cx, SIDEBAR_MAX),
                                )
                                .visible(self.left_open)
                                .child(div().size_full().bg(sidebar).children(left)),
                        )
                        .child(resizable_panel().child(main))
                        .child(
                            resizable_panel()
                                .size(app::zoomed(cx, RIGHT_PANEL_WIDTH))
                                .size_range(
                                    app::zoomed(cx, RIGHT_PANEL_MIN)
                                        ..app::zoomed(cx, RIGHT_PANEL_MAX),
                                )
                                .visible(self.right_open)
                                .child(div().size_full().children(right)),
                        ),
                ),
            )
            .into_any_element()
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let has_vault = self.fs(cx).is_some();
        let title_bar = self.render_title_bar(cx).into_any_element();
        let body = if has_vault {
            self.render_body(window, cx)
        } else {
            self.render_welcome(cx)
        };
        let status = has_vault.then(|| self.render_status(window, cx)).flatten();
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
