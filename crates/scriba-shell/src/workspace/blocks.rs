//! Blocos de código desenhados pelo aplicativo: quem os desenha se registra, e
//! cada janela monta os seus hóspedes.

use std::collections::HashMap;
use std::rc::Rc;

use gpui_kit::*;
use scriba_core::blocks::BlockResult;
use scriba_core::vault::VaultPath;

use super::Workspace;
use super::block_focus::BlockFocus;
use super::panels::PanelContext;
use crate::editor::{CodeBlock, CodeRenderer, MarkdownEditor};
use crate::i18n::t;
use crate::plugins::{Registrar, is_on};

/// O que um hóspede recebe, um por janela.
#[derive(Clone)]
pub struct BlockContext {
    pub panel: PanelContext,
    /// O foco do teclado entre os itens dos blocos, comum a todos.
    pub focus: Entity<BlockFocus>,
}

/// Quem desenha blocos de código de certas linguagens numa janela.
pub trait BlockHost {
    /// Liga o desenho ao editor da aba `tab`.
    fn install(&self, tab: u64, editor: &Entity<MarkdownEditor>, cx: &mut App);
    /// As extensões dos arquivos embutidos que este hóspede desenha.
    fn extensions(&self) -> &'static [&'static str] {
        &[]
    }
    /// As abas que ainda existem.
    fn keep_tabs(&self, _tabs: &[u64], _cx: &mut App) {}
    /// A nota da aba `from` deu lugar a outra, na aba `to`: a aba não fechou.
    fn tab_replaced(&self, _from: u64, _to: u64, _cx: &mut App) {}
    /// O texto da aba mudou.
    fn text_changed(&self, _tab: u64, _text: &str, _cx: &mut App) {}
    /// Para exportar: cada linguagem com quem calcula o resultado de agora.
    fn exporters<'a>(&self, cx: &'a App) -> Vec<(&'static str, BlockExporter<'a>)>;
    /// O estado, para os testes o acharem pelo tipo.
    fn entity(&self) -> AnyEntity;
}

/// O resultado de um bloco com este corpo, da nota em que ele está.
pub type BlockExporter<'a> = Box<dyn Fn(&str, &VaultPath) -> BlockResult + 'a>;

type Build = fn(&BlockContext, &mut App) -> Box<dyn BlockHost>;

/// Cada hóspede com o plugin que o trouxe.
#[derive(Default)]
struct BlockRegistry(Vec<(&'static str, Build)>);

impl Global for BlockRegistry {}

pub fn register_blocks(cx: &mut Registrar, build: Build) {
    let owner = cx.owner();
    cx.default_global::<BlockRegistry>().0.push((owner, build));
}

/// Os hóspedes de uma janela nova, na ordem de registro. Sem o hóspede de um
/// plugin desligado, os blocos dele aparecem como código.
pub(super) fn hosts(context: &BlockContext, cx: &mut App) -> Vec<Box<dyn BlockHost>> {
    let registry = cx.try_global::<BlockRegistry>();
    let builders: Vec<Build> = registry
        .into_iter()
        .flat_map(|registry| &registry.0)
        .filter(|(owner, _)| is_on(cx, owner))
        .map(|(_, build)| *build)
        .collect();
    builders
        .into_iter()
        .map(|build| build(context, cx))
        .collect()
}

/// Faz `view`, com o estado do hóspede, desenhar os blocos `language` do editor.
pub fn set_renderer<T: 'static>(
    editor: &mut MarkdownEditor,
    language: &str,
    state: &Entity<T>,
    view: impl Fn(&mut T, &CodeBlock, &mut Window, &mut Context<T>) -> AnyElement + 'static,
) {
    editor.set_code_renderer(language, bind(state, view));
}

/// Como [`set_renderer`], com o desenho também embaixo do bloco que está sendo
/// editado.
pub fn set_live_renderer<T: 'static>(
    editor: &mut MarkdownEditor,
    language: &str,
    state: &Entity<T>,
    view: impl Fn(&mut T, &CodeBlock, &mut Window, &mut Context<T>) -> AnyElement + 'static,
) {
    editor.set_live_code_renderer(language, bind(state, view));
}

fn bind<T: 'static>(
    state: &Entity<T>,
    view: impl Fn(&mut T, &CodeBlock, &mut Window, &mut Context<T>) -> AnyElement + 'static,
) -> CodeRenderer {
    let state = state.clone();
    Rc::new(
        move |block: &CodeBlock, window: &mut Window, cx: &mut App| {
            state.update(cx, |state, cx| view(state, block, window, cx))
        },
    )
}

/// O resultado de um bloco que ainda não pode ser calculado.
pub fn unavailable() -> BlockResult {
    BlockResult::Unavailable(t("export.unavailable").to_string())
}

impl Workspace {
    /// O estado do hóspede do tipo `T`.
    pub fn block_host<T: 'static>(&self) -> Option<Entity<T>> {
        self.blocks
            .iter()
            .find_map(|host| host.entity().downcast().ok())
    }

    /// Quem calcula o resultado de cada linguagem, para exportar.
    pub fn block_exporters<'a>(&self, cx: &'a App) -> HashMap<&'static str, BlockExporter<'a>> {
        self.blocks
            .iter()
            .flat_map(|host| host.exporters(cx))
            .collect()
    }

    /// Leva o foco do teclado ao primeiro resultado de um bloco de consulta da
    /// nota em foco.
    pub fn focus_query_results(&mut self, cx: &mut Context<Self>) {
        self.block_focus
            .update(cx, |focus, cx| focus.focus_results(cx));
        if let Some(editor) = self.active_editor(cx) {
            editor.update(cx, |editor, cx| editor.refresh_code_views(cx));
        }
    }
}
