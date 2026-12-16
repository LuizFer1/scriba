//! O cabeçalho do painel: voltar e avançar, o caminho da nota e o modo.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Selectable as _, Sizable as _, StyledExt as _,
};
use gpui_kit::*;

use super::Workspace;
use super::note_view::NoteMode;
use crate::app;
use crate::commands::shell;
use crate::i18n::t;
use crate::theme::HEADER_HEIGHT;
use scriba_core::vault::VaultPath;

fn mode_slug(mode: NoteMode) -> &'static str {
    match mode {
        NoteMode::Live => "live",
        NoteMode::Source => "source",
        NoteMode::Reading => "reading",
    }
}

/// Os itens do menu ⋯: comando e chave do título.
const ACTIONS: [(&str, &str); 5] = [
    ("note.rename", "cmd.note_rename"),
    ("note.move", "cmd.note_move"),
    ("note.favorite", "cmd.favorite"),
    ("note.reveal", "cmd.note_reveal"),
    ("note.copy_path", "cmd.note_copy_path"),
];

impl Workspace {
    /// Marca as pastas como abertas e mostra a vista de arquivos.
    pub(super) fn reveal_folder(
        &mut self,
        folder: &VaultPath,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.expand(folder, cx);
        self.open_view("files", window, cx);
        self.expanded_changed(cx);
    }

    /// `None` quando a aba ativa do painel não é uma nota.
    pub(super) fn render_pane_header(
        &self,
        pane: usize,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let state = self.panes.panes().get(pane)?;
        let note = state.items.get(state.active)?.note()?;
        let (can_back, can_forward) = (state.history.can_back(), state.history.can_forward());
        let current = note.view.read(cx).mode();
        let path = note.path.clone();
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let (border, foreground) = (theme.border, theme.foreground);

        let (back_entries, forward_entries) = (
            state.history.back_entries(),
            state.history.forward_entries(),
        );
        let nav = |id: &'static str,
                   icon,
                   tip,
                   enabled: bool,
                   forward: bool,
                   entries: Vec<(usize, VaultPath)>,
                   cx: &mut Context<Self>| {
            let workspace = cx.weak_entity();
            div()
                .id(id)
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
                    Button::new(id)
                        .ghost()
                        .xsmall()
                        .icon(Icon::new(icon))
                        .tooltip(t(tip))
                        .disabled(!enabled)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.focus_pane(pane, window, cx);
                            if forward {
                                this.nav_forward(window, cx)
                            } else {
                                this.nav_back(window, cx)
                            }
                        })),
                )
        };
        let back = nav(
            "header-back",
            IconName::ArrowLeft,
            "header.back",
            can_back,
            false,
            back_entries,
            cx,
        );
        let forward = nav(
            "header-forward",
            IconName::ArrowRight,
            "header.forward",
            can_forward,
            true,
            forward_entries,
            cx,
        );

        let mut crumbs: Vec<AnyElement> = Vec::new();
        let mut folder = path.parent();
        let mut folders = Vec::new();
        while let Some(current) = folder {
            folder = current.parent();
            folders.push(current);
        }
        for (index, folder) in folders.into_iter().rev().enumerate() {
            let name = folder.name().to_owned();
            let selector = format!("header-crumb-{name}");
            crumbs.push(
                div()
                    .debug_selector(move || selector.clone())
                    .child(
                        Button::new(("header-crumb", index))
                            .ghost()
                            .xsmall()
                            .label(name)
                            .tooltip(t("header.reveal"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.reveal_folder(&folder, window, cx)
                            })),
                    )
                    .into_any_element(),
            );
            crumbs.push(div().child("›").into_any_element());
        }
        let stem = path.stem().to_owned();
        let selector = format!("header-crumb-{stem}");
        crumbs.push(
            div()
                .debug_selector(move || selector.clone())
                .px_1()
                .text_color(foreground)
                .child(stem)
                .into_any_element(),
        );

        let modes = NoteMode::ALL.map(|mode| {
            div()
                .debug_selector(move || format!("header-mode-{}", mode_slug(mode)))
                .child(
                    Button::new(mode.title_key())
                        .ghost()
                        .xsmall()
                        .selected(mode == current)
                        .label(t(mode.title_key()))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.focus_pane(pane, window, cx);
                            this.set_mode(mode, window, cx)
                        })),
                )
        });

        let workspace = cx.weak_entity();
        let more = div().debug_selector(|| "header-more".to_owned()).child(
            Button::new("header-more-button")
                .ghost()
                .xsmall()
                .icon(Icon::new(IconName::Ellipsis))
                .tooltip(t("header.more"))
                .dropdown_menu(move |menu, _, _| {
                    ACTIONS.iter().fold(menu, |menu, (id, title)| {
                        let workspace = workspace.clone();
                        menu.item(PopupMenuItem::new(t(title)).on_click(move |_, window, cx| {
                            workspace
                                .update(cx, |this, cx| {
                                    this.focus_pane(pane, window, cx);
                                    shell::run(this, id, window, cx)
                                })
                                .ok();
                        }))
                    })
                }),
        );

        Some(
            div()
                .debug_selector(|| "pane-header".to_owned())
                .h_flex()
                .flex_none()
                .w_full()
                .h(app::zoomed(cx, HEADER_HEIGHT))
                .px_2()
                .gap_1()
                .border_b_1()
                .border_color(border)
                .text_xs()
                .text_color(muted)
                .child(div().h_flex().gap_0p5().child(back).child(forward))
                .child(div().h_flex().flex_1().min_w_0().gap_0p5().children(crumbs))
                .child(div().h_flex().gap_0p5().children(modes))
                .child(more)
                .into_any_element(),
        )
    }
}
