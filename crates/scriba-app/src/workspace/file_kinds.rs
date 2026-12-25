//! Tipos de arquivo além da nota: quem sabe abrir um se registra, e a janela
//! só consulta a lista.

use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::*;
use scriba_core::vault::VaultPath;

use super::Workspace;
use super::note_view::NoteView;
use super::panels::PanelContext;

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

/// Os tipos registrados, baratos de clonar e de levar para um resolvedor.
#[derive(Clone, Default)]
pub struct FileKinds(Rc<[FileKind]>);

impl Global for FileKinds {}

impl FileKinds {
    pub fn of(&self, path: &VaultPath) -> Option<FileKind> {
        self.0
            .iter()
            .find(|kind| path.has_extension(kind.extension))
            .copied()
    }

    pub fn extensions(&self) -> Vec<&'static str> {
        self.0.iter().map(|kind| kind.extension).collect()
    }

    /// O ícone do arquivo: o do tipo dele, ou o de nota.
    pub fn icon(&self, path: &VaultPath) -> IconName {
        self.of(path).map_or(IconName::FileText, |kind| kind.icon)
    }
}

pub fn register_file_kind(cx: &mut App, kind: FileKind) {
    let kinds = cx.default_global::<FileKinds>();
    kinds.0 = kinds.0.iter().copied().chain([kind]).collect();
}

pub fn file_kinds(cx: &App) -> FileKinds {
    cx.try_global::<FileKinds>().cloned().unwrap_or_default()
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
