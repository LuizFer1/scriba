//! O cabeçalho do painel: o caminho da nota, o modo, a estrela e o menu.

use gpui_kit::assets::IconName;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::chrome::{icon_button, segmented_sized};
use super::file_kinds::{FileView, file_kinds};
use super::note_view::NoteMode;
use super::tabs::OpenNote;
use super::{Workspace, disabled_file};
use crate::app;
use crate::commands::shell::{self, Commands};
use crate::i18n::t;
use crate::theme::HEADER_HEIGHT;
use crate::theme::metrics::{
    CRUMB_CHEVRON, ICON_BUTTON, SEGMENT_HEIGHT, SEGMENT_TEXT, SPACE_0P5, SPACE_1, SPACE_1P5,
    SPACE_2, SPACE_3, SPACE_5, STANDALONE_NAV, STANDALONE_NAV_ICON, STANDALONE_SEGMENT,
    STANDALONE_SEGMENT_TEXT,
};
use scriba_core::vault::VaultPath;

/// A seta entre as partes do caminho.
fn crumb_chevron(cx: &App) -> AnyElement {
    Icon::new(IconName::ChevronRight)
        .size(app::zoomed(cx, CRUMB_CHEVRON))
        .into_any_element()
}

fn mode_slug(mode: NoteMode) -> &'static str {
    match mode {
        NoteMode::Live => "live",
        NoteMode::Source => "source",
        NoteMode::Reading => "reading",
    }
}

/// Os itens da base no menu ⋯: comando e chave do título.
const BASE_ACTIONS: [(&str, &str); 5] = [
    ("note.rename", "cmd.note_rename"),
    ("note.move", "cmd.note_move"),
    ("note.favorite", "cmd.favorite"),
    ("note.reveal", "cmd.note_reveal"),
    ("note.copy_path", "cmd.note_copy_path"),
];

/// O menu ⋯ de agora: as ações da base e os comandos que pedem para entrar nele.
pub fn note_menu(cx: &App) -> Vec<(&'static str, &'static str)> {
    let commands = cx.global::<Commands>().registry.iter();
    let asked = commands
        .filter(|command| command.in_note_menu)
        .map(|command| (command.id, command.title_key));
    BASE_ACTIONS.into_iter().chain(asked).collect()
}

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

    /// A vista própria da aba ativa de `pane`, se ela traz o seletor e está no
    /// lugar do texto: os modos e a exportação da nota não se aplicam a ela.
    fn own_view(&self, pane: usize, cx: &App) -> Option<&dyn FileView> {
        let state = self.panes.panes().get(pane)?;
        let note = state.items.get(state.active)?.note()?;
        let custom = note.custom.as_deref()?;
        (custom.source_switch().is_some() && !custom.shows_text(cx)).then_some(custom)
    }

    /// `None` quando a aba ativa do painel não é uma nota.
    pub(super) fn render_pane_header(
        &self,
        pane: usize,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let state = self.panes.panes().get(pane)?;
        let note = state.items.get(state.active)?.note()?;
        let current = note.view.read(cx).mode();
        let path = note.path.clone();
        let favorite = self.store.read(cx).is_favorite(&path);
        // No modo avulso o caminho começa na pasta do arquivo, voltar e avançar
        // vêm para cá (a barra de título não os tem) e não há favoritos.
        let vault = self.vault.read(cx);
        let folder = vault.name().filter(|_| vault.mode.is_standalone());
        let standalone = folder.is_some();
        let nav =
            standalone.then(|| self.nav_buttons(pane, (STANDALONE_NAV, STANDALONE_NAV_ICON), cx));
        let mut crumbs = Self::path_crumbs(&path, cx);
        if let Some(folder) = folder {
            crumbs.splice(
                0..0,
                [
                    div().flex_none().child(folder).into_any_element(),
                    crumb_chevron(cx),
                ],
            );
        }
        let segment = if standalone {
            (STANDALONE_SEGMENT, STANDALONE_SEGMENT_TEXT)
        } else {
            (SEGMENT_HEIGHT, SEGMENT_TEXT)
        };
        let covered = disabled_file::covers(note, cx);
        let replaced = self.own_view(pane, cx).is_some();
        let modes = (!covered && !replaced).then(|| Self::mode_switch(current, pane, segment, cx));
        let source = Self::source_switch(note, pane, segment, cx);
        let star = (!standalone).then(|| Self::favorite_button(favorite, pane, cx));
        // O avulso segue o canvas: botões menores e mais juntos, até a borda.
        let (more_size, gap, right) = if standalone {
            ((STANDALONE_NAV, STANDALONE_NAV_ICON), SPACE_0P5, SPACE_1P5)
        } else {
            ((ICON_BUTTON, 16.), SPACE_2, SPACE_3)
        };
        let more = Self::more_menu(pane, more_size, cx);
        let theme = cx.theme();
        let (muted, border) = (theme.muted_foreground, theme.border);
        let left = if standalone { SPACE_2 } else { SPACE_5 };

        Some(
            div()
                .debug_selector(|| "pane-header".to_owned())
                .h_flex()
                .flex_none()
                .w_full()
                .h(app::zoomed(cx, HEADER_HEIGHT))
                .pl(app::zoomed(cx, left))
                .pr(app::zoomed(cx, right))
                .gap(app::zoomed(cx, gap))
                .border_b_1()
                .border_color(border)
                .text_sm()
                .text_color(muted)
                .children(nav.map(|nav| {
                    div()
                        .h_flex()
                        .flex_none()
                        .gap(app::zoomed(cx, SPACE_0P5))
                        // O espaço do canvas depois de avançar, mais a folga do caminho.
                        .mr(app::zoomed(cx, SPACE_3 + SPACE_0P5))
                        .children(nav)
                }))
                .child(
                    div()
                        .h_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(app::zoomed(cx, SPACE_2))
                        .children(crumbs),
                )
                .children(modes)
                .children(source)
                .children(star)
                .child(more.when(standalone, |more| more.ml(app::zoomed(cx, SPACE_1))))
                .into_any_element(),
        )
    }

    /// As pastas do caminho, cada uma revela-se na árvore, e o nome da nota.
    fn path_crumbs(path: &VaultPath, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let foreground = cx.theme().foreground;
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
                    .id(("header-crumb", index))
                    .debug_selector(move || selector.clone())
                    .flex_none()
                    .cursor_pointer()
                    .hover(move |style| style.text_color(foreground))
                    .child(name)
                    .tooltip(|window, cx| Tooltip::new(t("header.reveal")).build(window, cx))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.reveal_folder(&folder, window, cx)
                    }))
                    .into_any_element(),
            );
            crumbs.push(crumb_chevron(cx));
        }
        let stem = file_kinds(cx).display_name(path).to_owned();
        let selector = format!("header-crumb-{stem}");
        crumbs.push(
            div()
                .debug_selector(move || selector.clone())
                .min_w_0()
                .truncate()
                .text_color(foreground)
                .child(stem)
                .into_any_element(),
        );
        crumbs
    }

    /// Os modos da nota como controle segmentado, com o atual preenchido.
    fn mode_switch(
        current: NoteMode,
        pane: usize,
        size: (f32, f32),
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let workspace = cx.weak_entity();
        let items = NoteMode::ALL
            .into_iter()
            .map(|mode| {
                (
                    format!("header-mode-{}", mode_slug(mode)),
                    t(mode.title_key()),
                )
            })
            .collect();
        let selected = NoteMode::ALL.iter().position(|mode| *mode == current);
        segmented_sized(
            ("header-modes", pane),
            items,
            selected,
            move |index, window, cx| {
                let mode = NoteMode::ALL[index];
                workspace
                    .update(cx, |this, cx| {
                        this.focus_pane(pane, window, cx);
                        this.set_mode(mode, window, cx)
                    })
                    .ok();
            },
            size,
            cx,
        )
    }

    /// A vista própria ou o texto do arquivo, se a vista pede o seletor.
    fn source_switch(
        note: &OpenNote,
        pane: usize,
        size: (f32, f32),
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let custom = note.custom.as_ref()?;
        let (own, text) = custom.source_switch()?;
        let current = usize::from(custom.shows_text(cx));
        let workspace = cx.weak_entity();
        let items = vec![
            ("header-source-own".to_owned(), own),
            ("header-source-text".to_owned(), text),
        ];
        Some(segmented_sized(
            ("header-source", pane),
            items,
            Some(current),
            move |index, window, cx| {
                if index == current {
                    return;
                }
                workspace
                    .update(cx, |this, cx| {
                        this.focus_pane(pane, window, cx);
                        this.toggle_file_source(window, cx)
                    })
                    .ok();
            },
            size,
            cx,
        ))
    }

    /// A estrela: favorita ou desfavorita a nota.
    fn favorite_button(favorite: bool, pane: usize, cx: &mut Context<Self>) -> Div {
        let icon = if favorite {
            IconName::StarFill
        } else {
            IconName::Star
        };
        div().debug_selector(|| "header-favorite".to_owned()).child(
            icon_button("header-favorite", icon, ICON_BUTTON, 16., favorite, cx)
                .tooltip(t("cmd.favorite"))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.focus_pane(pane, window, cx);
                    shell::run(this, "note.favorite", window, cx)
                })),
        )
    }

    /// O botão ⋯ com as ações da nota, ou com as da vista própria.
    fn more_menu(pane: usize, (button, icon): (f32, f32), cx: &mut Context<Self>) -> Div {
        let workspace = cx.weak_entity();
        div().debug_selector(|| "header-more".to_owned()).child(
            icon_button(
                "header-more-button",
                IconName::Ellipsis,
                button,
                icon,
                false,
                cx,
            )
            .tooltip(t("header.more"))
            .dropdown_menu(move |menu, _, cx| {
                let owner = workspace.upgrade();
                let own = owner
                    .as_ref()
                    .and_then(|this| this.read(cx).own_view(pane, cx));
                let actions = match own {
                    Some(_) => BASE_ACTIONS.to_vec(),
                    None => note_menu(cx),
                };
                let menu = actions.into_iter().fold(menu, |menu, (id, title)| {
                    let workspace = workspace.clone();
                    menu.item(PopupMenuItem::new(t(title)).on_click(move |_, window, cx| {
                        workspace
                            .update(cx, |this, cx| {
                                this.focus_pane(pane, window, cx);
                                shell::run(this, id, window, cx)
                            })
                            .ok();
                    }))
                });
                match own {
                    Some(own) => own.tab_menu(menu, cx),
                    None => menu,
                }
            }),
        )
    }
}
