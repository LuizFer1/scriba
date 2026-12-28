//! O menu do elemento (canvas `Quadro-estados`), no botão direito. Cada item é a
//! ação do comando, que também mostra o atalho dele.

use gpui_kit::component::menu::PopupMenu;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_shell::commands::shell::{Commands, RunCommand};
use scriba_shell::i18n::t;

use super::Board;
use super::clipboard::Copy;
use super::view::LinkElement;

fn command(id: &'static str, cx: &App) -> Box<dyn Action> {
    Box::new(RunCommand {
        id: id.into(),
        generation: cx.global::<Commands>().generation,
    })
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
            menu.action_context(board.focus.clone())
                .menu(t("draw.export.copy"), Box::new(Copy))
                .menu(
                    t("draw.command.duplicate"),
                    command("draw.board.duplicate", cx),
                )
                .menu(
                    t("draw.command.copy_png"),
                    command("draw.board.copy_png", cx),
                )
                .separator()
                .when(selected.len() == 1, |menu| {
                    menu.menu(t("draw.command.link"), Box::new(LinkElement))
                })
                .menu(t("draw.command.group"), command("draw.board.group", cx))
                .when(grouped, |menu| {
                    menu.menu(t("draw.command.ungroup"), command("draw.board.ungroup", cx))
                })
                .menu(t("draw.command.lock"), command("draw.board.lock", cx))
                .separator()
                .menu(t("draw.style.layer.front"), command("draw.board.front", cx))
                .menu(t("draw.style.layer.back"), command("draw.board.back", cx))
                .separator()
                .menu(t("draw.command.delete"), command("draw.board.delete", cx))
        }
    }
}
