//! A janela aberta quando um plugin liga ou desliga. O que se lê dos registros
//! a cada desenho (trilho, abas da direita, barra de status) se refaz sozinho;
//! aqui fica o que a janela já tinha montado.

use gpui_kit::*;

use super::Workspace;
use super::blocks::{self, BlockContext};
use super::disabled_file::DisabledFile;
use super::file_kinds::{file_kinds, own_view};
use super::note_view::NoteMode;
use super::panels;
use super::tabs::{Content, Tab};
use crate::guests;

impl Workspace {
    /// Chamado quando a preferência de plugins muda.
    pub(super) fn plugins_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.drop_views(window, cx);
        // Antes dos blocos: o que um embed mostra depende de quem está ligado.
        self.refresh_resolvers(cx);
        self.rebuild_blocks(cx);
        self.rebuild_file_views(window, cx);
        self.after_tab_change(window, cx);
    }

    /// Solta as vistas de convidados: a versão que as construiu pode ter saído.
    pub(super) fn forget_guests(&mut self, cx: &App) {
        let ours = |id: &str| panels::owner(cx, id).is_some_and(|own| !guests::is_guest(cx, own));
        self.views.retain(|id, _| ours(id));
        self.view_focus.retain(|id, _| ours(id));
    }

    /// Troca os hóspedes de blocos e faz as notas abertas se desenharem com
    /// eles. Os desenhos antigos saem dos editores: eles seguram os hóspedes.
    fn rebuild_blocks(&mut self, cx: &mut Context<Self>) {
        let context = BlockContext {
            panel: self.panel_context(cx),
            focus: self.block_focus.clone(),
        };
        self.blocks = blocks::hosts(&context, cx);
        self.block_focus.update(cx, |focus, _| focus.clear());
        for (id, note) in self
            .panes
            .iter()
            .filter_map(|tab| Some((tab.id, tab.note()?)))
        {
            let editor = note.view.read(cx).editor().clone();
            editor.update(cx, |editor, _| editor.clear_renderers());
            for host in &self.blocks {
                host.install(id, &editor, cx);
            }
            editor.update(cx, |editor, cx| editor.refresh_code_views(cx));
        }
    }

    /// Troca a vista própria das abas de tipo registrado cujo plugin ligou ou
    /// desligou. O texto e o que falta salvar são da aba e ficam como estão.
    fn rebuild_file_views(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A vista que vai sair entrega antes o que tem.
        for id in self.tab_ids() {
            self.flush_and_schedule(id, window, cx);
        }
        let kinds = file_kinds(cx);
        let context = self.panel_context(cx);
        for tab in self.panes.iter_mut() {
            let Tab {
                content: Content::Note(note),
                ..
            } = tab
            else {
                continue;
            };
            // Se a aba mostra o aviso, e se deveria; `None` é uma nota.
            let notice = note
                .custom
                .as_ref()
                .map(|custom| custom.view().downcast::<DisabledFile>().is_ok());
            let wanted = kinds
                .of(&note.path)
                .map(|_| kinds.owner_off(&note.path).is_some());
            if notice != wanted {
                if kinds.only_source(&note.path) {
                    note.view
                        .update(cx, |view, cx| view.set_mode(NoteMode::Source, cx));
                }
                note.custom = own_view(&kinds, &note.path, &note.view, &context, window, cx);
            }
        }
    }

    /// Solta as vistas que saíram: a escolha das barras laterais, o que foi
    /// construído e as abas. O foco que estava numa delas volta para a nota.
    fn drop_views(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if panels::view(cx, self.left_view).is_none() {
            self.left_view = "files";
        }
        if self
            .right_view
            .is_some_and(|id| panels::view(cx, id).is_none())
        {
            self.right_view = super::sidebars::first_right(cx);
        }
        self.views.retain(|id, _| panels::view(cx, id).is_some());
        self.view_focus
            .retain(|id, _| panels::view(cx, id).is_some());
        let tabs: Vec<u64> = self
            .panes
            .iter()
            .filter(
                |tab| matches!(tab.content, Content::View(id) if panels::view(cx, id).is_none()),
            )
            .map(|tab| tab.id)
            .collect();
        self.drop_tabs(&tabs, window, cx);
    }
}
