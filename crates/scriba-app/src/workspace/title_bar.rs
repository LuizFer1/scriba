//! A barra de título: barra lateral, troca de vault, voltar e avançar, o campo
//! que abre a paleta e o painel direito.

use std::path::{Path, PathBuf};

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName as ComponentIcon, Sizable as _,
    StyledExt as _, TitleBar,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_core::vault::VaultPath;

use super::Workspace;
use super::chrome::icon_button;
use super::panels::VaultMode;
use super::render::shortcut;
use crate::app;
use crate::commands::shell;
use crate::i18n::{t, tf};
use crate::keycaps::keycaps;
use crate::theme::HEADER_HEIGHT;
use crate::theme::metrics::{
    COMMAND_FIELD_HEIGHT, COMMAND_FIELD_WIDTH, ICON_BUTTON, RADIUS_MD, SMALL_ICON_BUTTON, SPACE_1,
    SPACE_1P5, SPACE_2, SPACE_2P5, STANDALONE_ICON, TextCaption as _, WINDOW_BUTTON_WIDTH,
};

/// Ícone dos botões da barra.
const ICON: f32 = 16.;
/// Entre os itens da barra, como no canvas: o painel direito e os botões da janela.
const BAR_GAP: f32 = 4.;

/// Ícone dos botões da janela.
const WINDOW_ICON: f32 = 15.;

/// No Windows os botões da janela são nossos, na largura do canvas: os do kit
/// têm a largura fixa da barra dele.
const OWN_CONTROLS: bool = cfg!(target_os = "windows");

/// Minimizar, maximizar ou restaurar e fechar. Quem age é o sistema, pela área
/// de cada botão; fechar passa por `on_window_should_close`. Ficam fora da
/// barra do kit, cuja área inteira é de arrastar e venceria a deles.
fn window_controls(window: &Window, cx: &App) -> Div {
    let theme = cx.theme();
    let (hover, danger, on_danger) = (theme.accent, theme.danger, theme.danger_foreground);
    let icon_color = theme.secondary_foreground;
    let maximize = if window.is_maximized() {
        Icon::new(ComponentIcon::WindowRestore)
    } else {
        Icon::new(IconName::Square)
    };
    let buttons = [
        (
            "window-minimize",
            Icon::new(IconName::Minus),
            WindowControlArea::Min,
        ),
        ("window-maximize", maximize, WindowControlArea::Max),
        (
            "window-close",
            Icon::new(IconName::X),
            WindowControlArea::Close,
        ),
    ];
    div()
        .h_flex()
        .flex_none()
        .h_full()
        .gap(app::zoomed(cx, BAR_GAP))
        .children(buttons.map(|(id, icon, area)| {
            let close = area == WindowControlArea::Close;
            div()
                .id(id)
                .h_full()
                .w(app::zoomed(cx, WINDOW_BUTTON_WIDTH))
                .flex()
                .items_center()
                .justify_center()
                .text_color(icon_color)
                .window_control_area(area)
                .hover(move |style| {
                    if close {
                        style.bg(danger).text_color(on_danger)
                    } else {
                        style.bg(hover)
                    }
                })
                .child(icon.size(app::zoomed(cx, WINDOW_ICON)))
        }))
}

/// Um controle da barra. No Windows a barra do kit é área de arrasto: o
/// clique nela entra no laço de mover a janela, que engole o soltar, e o
/// controle não recebe o clique. Bloquear o hit test o deixa como cliente.
fn control() -> Div {
    div().occlude()
}

/// O nome de uma pasta de vault, para mostrar.
fn folder_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// Os dois botões de navegação do histórico.
#[derive(Clone, Copy)]
enum Nav {
    Back,
    Forward,
}

impl Nav {
    /// Id, ícone e chave da dica.
    fn parts(self) -> (&'static str, IconName, &'static str) {
        match self {
            Nav::Back => ("header-back", IconName::ArrowLeft, "header.back"),
            Nav::Forward => ("header-forward", IconName::ArrowRight, "header.forward"),
        }
    }
}

impl Workspace {
    pub(super) fn render_title_bar(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let name = self.vault.read(cx).name();
        let has_vault = name.is_some();
        let standalone = self.vault.read(cx).mode.is_standalone();
        let previous = self
            .previous_vault
            .as_deref()
            .filter(|_| standalone)
            .map(folder_name);
        let theme = cx.theme();
        let (bar, border) = (theme.title_bar, theme.border);
        let (muted, secondary) = (theme.muted_foreground, theme.secondary_foreground);
        let (surface, input) = (theme.popover, theme.input);
        let left = div()
            .h_flex()
            .flex_1()
            .min_w_0()
            .pl(app::zoomed(cx, SPACE_2))
            // O canvas do modo avulso afasta um pouco mais o rótulo e o botão.
            .gap(app::zoomed(
                cx,
                if standalone { SPACE_1P5 } else { SPACE_1 },
            ))
            .when(has_vault, |this| {
                this.child(
                    control().child(
                        icon_button(
                            "toggle-sidebar",
                            IconName::PanelLeft,
                            ICON_BUTTON,
                            ICON,
                            self.left_open,
                            cx,
                        )
                        .tooltip(t("titlebar.toggle_sidebar"))
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_sidebar(cx))),
                    ),
                )
            })
            .child(match name {
                Some(_) if standalone => div()
                    .h_flex()
                    .gap(app::zoomed(cx, SPACE_1P5))
                    .px(app::zoomed(cx, SPACE_1P5))
                    .text_sm()
                    .font_semibold()
                    .child(
                        Icon::new(IconName::FileText)
                            .size(app::zoomed(cx, STANDALONE_ICON))
                            .text_color(muted),
                    )
                    .child(t("titlebar.standalone"))
                    .into_any_element(),
                Some(name) => self.vault_switcher(name, cx),
                None => div()
                    .px(app::zoomed(cx, SPACE_2))
                    .text_sm()
                    .child("Scriba")
                    .into_any_element(),
            })
            .when_some(previous, |this, previous| {
                this.child(
                    control()
                        .debug_selector(|| "back-to-vault".to_owned())
                        .child(
                            Button::new("back-to-vault")
                                .outline()
                                .h(app::zoomed(cx, SMALL_ICON_BUTTON))
                                .px(app::zoomed(cx, SPACE_2P5))
                                .rounded(px(RADIUS_MD))
                                .bg(surface)
                                .border_color(input)
                                .text_sm()
                                .child(
                                    div()
                                        .h_flex()
                                        .gap(app::zoomed(cx, SPACE_1P5))
                                        .child(
                                            Icon::new(IconName::ArrowLeft)
                                                .size(app::zoomed(cx, STANDALONE_ICON))
                                                .text_color(secondary),
                                        )
                                        .child(tf("titlebar.back_to", &[("vault", &previous)])),
                                )
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.back_to_vault(window, cx)
                                })),
                        ),
                )
            })
            // No modo avulso voltar e avançar ficam no cabeçalho da nota.
            .when(has_vault && !standalone, |this| {
                this.child(
                    div()
                        .w(px(1.))
                        .h(px(16.))
                        .mx(app::zoomed(cx, SPACE_1))
                        .bg(border),
                )
                .children(self.nav_buttons(
                    self.panes.active_pane(),
                    (ICON_BUTTON, ICON),
                    cx,
                ))
            });
        let right =
            div()
                .h_flex()
                .h_full()
                .flex_1()
                .justify_end()
                .when(has_vault && !standalone, |this| {
                    this.child(
                        control().child(
                            icon_button(
                                "toggle-right-sidebar",
                                IconName::PanelRight,
                                ICON_BUTTON,
                                ICON,
                                self.right_open,
                                cx,
                            )
                            .tooltip(t("titlebar.toggle_right_sidebar"))
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_right_sidebar(cx))),
                        ),
                    )
                });
        let height = app::zoomed(cx, HEADER_HEIGHT);
        let title_bar = TitleBar::new()
            .window_controls(!OWN_CONTROLS)
            .h(height)
            .pl_0()
            .pr(app::zoomed(cx, BAR_GAP))
            .border_b_0()
            .bg(bar)
            // No Linux o botão de fechar remove a janela sem passar por
            // `on_window_should_close`: perguntar aqui também.
            .on_close_window(cx.listener(|this, _, window, cx| {
                if this.request_window_close(window, cx) {
                    window.remove_window();
                }
            }))
            .child(left)
            .child(right);
        // O campo fica no centro da janela, por cima da barra: sem os botões
        // da janela dentro dela, o centro da barra não é o da janela.
        let field = has_vault.then(|| {
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .child(self.command_field(cx))
        });
        div()
            .relative()
            .flex()
            .flex_none()
            .h(height)
            .border_b_1()
            .border_color(border)
            .bg(bar)
            // A raiz do kit não cresce: a coluna estica a barra até os botões.
            .child(div().flex_1().min_w_0().flex().flex_col().child(title_bar))
            .when(OWN_CONTROLS, |this| this.child(window_controls(window, cx)))
            .children(field)
    }

    /// "Vault ▾": os vaults recentes, abrir outro e fechar este.
    fn vault_switcher(&self, name: String, cx: &mut Context<Self>) -> AnyElement {
        let current = self
            .vault
            .read(cx)
            .fs
            .as_ref()
            .map(|fs| fs.root().to_owned());
        let recent: Vec<PathBuf> = app::settings(cx)
            .recent_vaults
            .iter()
            .filter(|path| Some(*path) != current.as_ref())
            .cloned()
            .collect();
        let workspace = cx.weak_entity();
        let (text, muted) = (cx.theme().foreground, cx.theme().muted_foreground);
        control()
            .debug_selector(|| "switch-vault".to_owned())
            .child(
                Button::new("switch-vault")
                    .ghost()
                    .small()
                    .px(app::zoomed(cx, SPACE_2))
                    // O espaço do canvas entre o nome e a seta; o do kit é em rem.
                    .child(
                        div()
                            .h_flex()
                            .gap(app::zoomed(cx, SPACE_1P5))
                            .child(div().text_sm().font_semibold().text_color(text).child(name))
                            .child(
                                Icon::new(IconName::ChevronDown)
                                    .size(app::zoomed(cx, 13.))
                                    .text_color(muted),
                            ),
                    )
                    .tooltip(t("titlebar.switch_vault"))
                    .dropdown_menu(move |menu, _, _| {
                        let run = |label: SharedString, command: &'static str| {
                            let workspace = workspace.clone();
                            PopupMenuItem::new(label).on_click(move |_, window, cx| {
                                workspace
                                    .update(cx, |this, cx| shell::run(this, command, window, cx))
                                    .ok();
                            })
                        };
                        let menu = recent.iter().fold(menu, |menu, path| {
                            let (workspace, root) = (workspace.clone(), path.clone());
                            menu.item(PopupMenuItem::new(folder_name(path)).on_click(
                                move |_, window, cx| {
                                    let root = root.clone();
                                    workspace
                                        .update(cx, |this, cx| {
                                            this.switch_vault(
                                                root,
                                                VaultMode::Normal,
                                                None,
                                                window,
                                                cx,
                                            )
                                        })
                                        .ok();
                                },
                            ))
                        });
                        menu.when(!recent.is_empty(), |menu| menu.separator())
                            .item(run(t("cmd.vault_open"), "vault.open"))
                            .item(run(t("cmd.vault_close"), "vault.close"))
                    }),
            )
            .into_any_element()
    }

    /// Voltar e avançar no histórico do painel ativo, com o botão e o ícone
    /// neste tamanho; o clique direito lista o histórico.
    pub(super) fn nav_buttons(
        &self,
        pane: usize,
        size: (f32, f32),
        cx: &mut Context<Self>,
    ) -> [AnyElement; 2] {
        [Nav::Back, Nav::Forward].map(|kind| self.nav_button(kind, pane, size, cx))
    }

    fn nav_button(
        &self,
        kind: Nav,
        pane: usize,
        (button, icon_size): (f32, f32),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let history = self.panes.panes().get(pane).map(|state| &state.history);
        let (enabled, entries) = match (kind, history) {
            (Nav::Back, Some(history)) => (history.can_back(), history.back_entries()),
            (Nav::Forward, Some(history)) => (history.can_forward(), history.forward_entries()),
            (_, None) => (false, Vec::<(usize, VaultPath)>::new()),
        };
        let (id, icon, tip) = kind.parts();
        let workspace = cx.weak_entity();
        let off = cx.theme().input;
        div()
            .id(id)
            .occlude()
            .debug_selector(move || id.to_owned())
            .context_menu(move |menu, _, _| {
                entries.iter().fold(menu, |menu, (index, path)| {
                    let (workspace, index) = (workspace.clone(), *index);
                    menu.item(PopupMenuItem::new(path.stem().to_owned()).on_click(
                        move |_, window, cx| {
                            workspace
                                .update(cx, |this, cx| {
                                    this.focus_pane(pane, window, cx);
                                    this.nav_jump(index, window, cx)
                                })
                                .ok();
                        },
                    ))
                })
            })
            .child(
                icon_button(id, icon, button, icon_size, false, cx)
                    .tooltip(t(tip))
                    .disabled(!enabled)
                    .when(!enabled, |this| this.text_color(off))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.focus_pane(pane, window, cx);
                        match kind {
                            Nav::Back => this.nav_back(window, cx),
                            Nav::Forward => this.nav_forward(window, cx),
                        }
                    })),
            )
            .into_any_element()
    }

    /// O campo "Abrir nota ou executar comando": um botão que abre a paleta.
    fn command_field(&self, cx: &mut Context<Self>) -> AnyElement {
        let keys = shortcut("palette.open", cx);
        let theme = cx.theme();
        let (surface, border, muted) = (theme.popover, theme.border, theme.muted_foreground);
        control()
            .debug_selector(|| "command-field".to_owned())
            .flex_none()
            .child(
                Button::new("command-field")
                    .ghost()
                    .w(app::zoomed(cx, COMMAND_FIELD_WIDTH))
                    .h(app::zoomed(cx, COMMAND_FIELD_HEIGHT))
                    .pl(app::zoomed(cx, SPACE_2P5))
                    .pr(app::zoomed(cx, SPACE_2))
                    .border_1()
                    .border_color(border)
                    .bg(surface)
                    .text_color(muted)
                    .child(
                        div()
                            .h_flex()
                            .size_full()
                            .gap(app::zoomed(cx, SPACE_2))
                            .child(Icon::new(IconName::Search).size(app::zoomed(cx, 14.)))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_sm()
                                    .child(t("titlebar.command_field")),
                            )
                            .children(keys.map(|keys| keycaps(&keys, cx).text_caption())),
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        shell::run(this, "palette.open", window, cx)
                    })),
            )
            .into_any_element()
    }
}
