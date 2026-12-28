//! O menu do elemento (canvas `Quadro-estados`), no botão direito. Cada item é a
//! ação do comando, que também mostra o atalho dele.

use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_shell::commands::shell::{Commands, RunCommand};
use scriba_shell::i18n::t;

use super::Board;
use super::clipboard::Copy;
use super::view::LinkElement;

fn item(label: &str, icon: IconName, action: impl Action) -> PopupMenuItem {
    PopupMenuItem::new(t(label))
        .icon(Icon::new(icon))
        .action(Box::new(action))
}

impl Board {
    /// Há um desenho à vista, e não o texto ou o erro.
    pub(crate) fn drawing(&self) -> bool {
        !self.shows_text && matches!(self.sheet, Some(Ok(_)))
    }

    /// O botão direito desceu: escolhe o que está sob o ponteiro.
    pub(super) fn pick(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus.clone(), cx);
        self.commit_text(window, cx);
        let at = self.scene_point(event.position);
        if let Some(Ok(sheet)) = &mut self.sheet {
            sheet.editor.pick(at, self.camera.zoom);
            cx.notify();
        }
    }

    /// Sem nada escolhido, o menu fica vazio e não aparece.
    pub(super) fn element_menu(
        &self,
        cx: &mut Context<Self>,
    ) -> impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + use<> {
        let board = cx.weak_entity();
        move |menu, _, cx| {
            let Some(board) = board.upgrade() else {
                return menu;
            };
            let board = board.read(cx);
            let Some(Ok(sheet)) = &board.sheet else {
                return menu;
            };
            let selected: Vec<_> = sheet.editor.selected().collect();
            if selected.is_empty() {
                return menu;
            }
            let grouped = selected.iter().any(|one| !one.group_ids.is_empty());
            let generation = cx.global::<Commands>().generation;
            let run = |id: &'static str| RunCommand {
                id: id.into(),
                generation,
            };
            menu.action_context(board.focus.clone())
                .item(item("draw.export.copy", IconName::Copy, Copy))
                .item(item(
                    "draw.command.duplicate",
                    IconName::CopyPlus,
                    run("draw.board.duplicate"),
                ))
                .item(item(
                    "draw.command.copy_png",
                    IconName::ImageDown,
                    run("draw.board.copy_png"),
                ))
                .separator()
                .when(selected.len() == 1, |menu| {
                    menu.item(item("draw.command.link", IconName::Link, LinkElement))
                })
                .item(item(
                    "draw.command.group",
                    IconName::Group,
                    run("draw.board.group"),
                ))
                .when(grouped, |menu| {
                    menu.item(item(
                        "draw.command.ungroup",
                        IconName::Ungroup,
                        run("draw.board.ungroup"),
                    ))
                })
                .item(item(
                    "draw.command.lock",
                    IconName::Lock,
                    run("draw.board.lock"),
                ))
                .separator()
                .item(item(
                    "draw.style.layer.front",
                    IconName::BringToFront,
                    run("draw.board.front"),
                ))
                .item(item(
                    "draw.style.layer.back",
                    IconName::SendToBack,
                    run("draw.board.back"),
                ))
                .separator()
                .item(
                    item(
                        "draw.command.delete",
                        IconName::Trash,
                        run("draw.board.delete"),
                    )
                    .danger(),
                )
        }
    }
}
