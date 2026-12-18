//! A barra de abas de um painel: as abas, nova nota, dividir e o menu da aba ativa.

use gpui_kit::assets::IconName;
use gpui_kit::component::menu::{ContextMenuExt as _, DropdownMenu as _};
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::Workspace;
use super::chrome::icon_button;
use super::tab_menu::tab_menu;
use super::tabs::Tab;
use crate::app;
use crate::commands::shell;
use crate::i18n::t;
use crate::theme::HEADER_HEIGHT;
use crate::theme::metrics::{
    SMALL_ICON_BUTTON, SPACE_1P5, SPACE_2, SPACE_3, TAB_MAX_WIDTH, TREE_TEXT,
};

/// Ícone dos botões da barra.
const ICON: f32 = 15.;
/// Ícone das abas.
const TAB_ICON: f32 = 16.;
/// O X de fechar.
const CLOSE_BUTTON: f32 = 22.;
const CLOSE_ICON: f32 = 13.;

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

impl Workspace {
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
        let icon = tab.icon(cx);
        let unsaved = tab.shows_unsaved(app::settings(cx).autosave);
        let pinned = self.panes.is_pinned(pane, index);
        let theme = cx.theme();
        let (hover, current, line) = (theme.accent, theme.background, theme.ring);
        let (border, primary) = (theme.border, theme.ring);
        let (text, icon_color, close) = if active {
            (
                theme.foreground,
                theme.secondary_foreground,
                theme.secondary_foreground,
            )
        } else {
            (theme.muted_foreground, theme.muted_foreground, theme.input)
        };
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
            .max_w(app::zoomed(cx, TAB_MAX_WIDTH))
            .gap(app::zoomed(cx, SPACE_2))
            .pl(app::zoomed(cx, SPACE_3))
            .pr(app::zoomed(cx, SPACE_2))
            .border_r_1()
            .border_color(border)
            .text_size(app::zoomed(cx, TREE_TEXT))
            .text_color(text)
            .hover(|style| style.bg(hover))
            // A ativa se abre para a nota: cobre a linha de baixo da barra. As
            // outras guardam a linha mesmo com o fundo do hover.
            .map(|this| {
                if active {
                    this.pb(px(1.))
                } else {
                    this.border_b_1()
                }
            })
            .when(active, |this| {
                this.bg(current).child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .h(px(2.))
                        .bg(line),
                )
            })
            .child(
                Icon::new(icon)
                    .size(app::zoomed(cx, TAB_ICON))
                    .text_color(icon_color),
            )
            .child(div().min_w_0().truncate().child(title))
            .when(unsaved, |this| {
                this.child(div().flex_none().size(px(7.)).rounded_full().bg(primary))
            })
            .child(
                icon_button(
                    ("tab-close", id as usize),
                    if pinned { IconName::Pin } else { IconName::X },
                    CLOSE_BUTTON,
                    CLOSE_ICON,
                    false,
                    cx,
                )
                .text_color(close)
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

    /// Um botão da barra que roda um comando.
    fn tab_bar_button(
        id: &'static str,
        icon: IconName,
        command: &'static str,
        tip: &'static str,
        pane: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .debug_selector(move || id.to_owned())
            .child(
                icon_button(id, icon, SMALL_ICON_BUTTON, ICON, false, cx)
                    .tooltip(t(tip))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.focus_pane(pane, window, cx);
                        shell::run(this, command, window, cx)
                    })),
            )
            .into_any_element()
    }

    /// `None` sem abas no painel.
    pub(super) fn render_tab_bar(&self, pane: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.panes.panes().get(pane)?;
        let active = state.items.get(state.active)?.id;
        let tabs: Vec<AnyElement> = state
            .items
            .iter()
            .enumerate()
            .map(|(index, tab)| self.render_tab(pane, index, index == state.active, tab, cx))
            .collect();
        let new_note = Self::tab_bar_button(
            "tab-bar-new",
            IconName::Plus,
            "note.new",
            "cmd.note_new",
            pane,
            cx,
        );
        let split = Self::tab_bar_button(
            "tab-bar-split",
            IconName::Columns2,
            "tab.split",
            "cmd.tab_split",
            pane,
            cx,
        );
        let more = div().debug_selector(|| "tab-bar-more".to_owned()).child(
            icon_button(
                "tab-bar-more",
                IconName::Ellipsis,
                SMALL_ICON_BUTTON,
                ICON,
                false,
                cx,
            )
            .tooltip(t("tab_bar.more"))
            .dropdown_menu(tab_menu(cx.weak_entity(), active)),
        );
        let theme = cx.theme();
        let hover = theme.accent;
        Some(
            div()
                .id(("tab-bar", pane))
                .h_flex()
                .flex_none()
                .w_full()
                .relative()
                .h(app::zoomed(cx, HEADER_HEIGHT))
                .bg(theme.tab_bar)
                // A linha de baixo fica por baixo das abas, para a ativa cobri-la.
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom_0()
                        .h(px(1.))
                        .bg(theme.border),
                )
                .child(
                    div()
                        .id(("tab-strip", pane))
                        .h_flex()
                        .h_full()
                        .min_w_0()
                        .overflow_x_scroll()
                        .children(tabs),
                )
                .child(div().w(app::zoomed(cx, SPACE_1P5)).flex_none())
                .child(new_note)
                .child(
                    // Soltar no espaço vazio põe a aba no fim.
                    div()
                        .id(("tab-end", pane))
                        .flex_1()
                        .min_w(px(24.))
                        .h_full()
                        .drag_over::<DraggedTab>(move |style, _, _, _| style.bg(hover))
                        .on_drop(cx.listener(move |this, drag: &DraggedTab, window, cx| {
                            let from = (drag.pane, drag.index);
                            this.move_tab(from, pane, usize::MAX, window, cx)
                        })),
                )
                .child(split)
                .child(more)
                .child(div().w(app::zoomed(cx, SPACE_1P5)).flex_none())
                .into_any_element(),
        )
    }
}
