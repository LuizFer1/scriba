//! Tipos de arquivo além da nota: quem sabe abrir um se registra, e a janela
//! só consulta a lista.

use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::*;
use scriba_core::vault::VaultPath;

use super::note_view::NoteView;
use super::panels::PanelContext;
use super::{Workspace, disabled_file};
use crate::plugins::{Registrar, is_on};

/// Um tipo de arquivo, além da nota, que o Scriba sabe abrir.
#[derive(Clone, Copy)]
pub struct FileKind {
    pub extension: &'static str,
    pub icon: IconName,
    /// A vista que toma o lugar do editor na aba.
    pub open: fn(&Entity<NoteView>, &PanelContext, &mut Window, &mut App) -> Box<dyn FileView>,
    /// O Markdown que um embed do arquivo mostra.
    pub embed: fn(&str) -> String,
}

/// A vista própria de um arquivo numa aba; o texto dele fica no [`NoteView`].
pub trait FileView {
    fn view(&self) -> AnyView;
    /// O texto está à vista, no lugar da vista própria.
    fn shows_text(&self, cx: &App) -> bool;
    fn toggle_source(&self, cx: &mut App);
    fn focus(&self, window: &mut Window, cx: &mut App);
}

/// Cada tipo com o plugin que o trouxe.
#[derive(Default)]
struct KindRegistry(Vec<(&'static str, FileKind)>);

impl Global for KindRegistry {}

/// Os tipos registrados, cada um com o seu plugin se ele está desligado; barato
/// de clonar e de levar para um resolvedor.
#[derive(Clone, Default)]
pub struct FileKinds(Rc<[(FileKind, Option<&'static str>)]>);

impl FileKinds {
    fn entry(&self, path: &VaultPath) -> Option<(FileKind, Option<&'static str>)> {
        self.0
            .iter()
            .find(|(kind, _)| path.has_extension(kind.extension))
            .copied()
    }

    /// O tipo registrado de `path`, mesmo com o plugin dele desligado.
    pub fn of(&self, path: &VaultPath) -> Option<FileKind> {
        self.entry(path).map(|(kind, _)| kind)
    }

    /// O plugin desligado que é dono do tipo de `path`.
    pub fn owner_off(&self, path: &VaultPath) -> Option<&'static str> {
        self.entry(path)?.1
    }

    /// Todas as extensões registradas: um arquivo não some da árvore porque o
    /// plugin foi desligado.
    pub fn extensions(&self) -> Vec<&'static str> {
        self.0.iter().map(|(kind, _)| kind.extension).collect()
    }

    /// O ícone: o do tipo, o de nota, ou o de arquivo comum se o plugin está
    /// desligado.
    pub fn icon(&self, path: &VaultPath) -> IconName {
        match self.entry(path) {
            Some((kind, None)) => kind.icon,
            Some(_) => IconName::File,
            None => IconName::FileText,
        }
    }
}

pub fn register_file_kind(cx: &mut Registrar, kind: FileKind) {
    let owner = cx.owner();
    cx.default_global::<KindRegistry>().0.push((owner, kind));
}

pub fn file_kinds(cx: &App) -> FileKinds {
    let registry = cx.try_global::<KindRegistry>();
    let kinds = registry.into_iter().flat_map(|registry| &registry.0);
    FileKinds(
        kinds
            .map(|&(owner, kind)| (kind, (!is_on(cx, owner)).then_some(owner)))
            .collect(),
    )
}

/// A vista própria de `path` numa aba: a do tipo, o aviso se o plugin dele está
/// desligado, ou nenhuma para uma nota.
pub(super) fn own_view(
    kinds: &FileKinds,
    path: &VaultPath,
    note: &Entity<NoteView>,
    context: &PanelContext,
    window: &mut Window,
    cx: &mut App,
) -> Option<Box<dyn FileView>> {
    if let Some(owner) = kinds.owner_off(path) {
        return Some(disabled_file::open(note, owner, cx));
    }
    Some((kinds.of(path)?.open)(note, context, window, cx))
}

impl Workspace {
    /// A vista própria da aba em foco, se for do tipo `T`.
    pub fn active_custom<T: 'static>(&self) -> Option<Entity<T>> {
        let custom = self.active_note()?.custom.as_ref()?;
        custom.view().downcast().ok()
    }

    /// Alterna o arquivo em foco entre a vista própria e o texto.
    pub fn toggle_file_source(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(custom) = self.active_note().and_then(|note| note.custom.as_ref()) else {
            return;
        };
        custom.toggle_source(cx);
        self.focus_active(window, cx);
    }
}
