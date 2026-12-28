//! Tipos de arquivo além da nota: quem sabe abrir um se registra, e a janela
//! só consulta a lista.

use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::menu::PopupMenu;
use gpui_kit::*;
use scriba_core::vault::VaultPath;

use super::note_view::NoteView;
use super::panels::PanelContext;
use super::{Workspace, disabled_file};
use crate::plugins::{Registrar, is_on};

/// Um tipo de arquivo, além da nota, que o Scriba sabe abrir.
#[derive(Clone, Copy)]
pub struct FileKind {
    /// O fim do nome, sem o primeiro ponto: `base`, ou composto como
    /// `excalidraw.md`. O que termina em `.md` continua a ser nota.
    pub suffix: &'static str,
    pub icon: IconName,
    /// A vista que toma o lugar do editor na aba.
    pub open: fn(&Entity<NoteView>, &PanelContext, &mut Window, &mut App) -> Box<dyn FileView>,
    /// O Markdown que um embed do arquivo mostra.
    pub embed: fn(&str) -> String,
    /// O que há num arquivo novo, como a nota que um link sem destino cria.
    pub empty: &'static str,
    /// Sem o plugin, o embed mostra o que está escrito na nota, e não o
    /// conteúdo: para o que não se lê como texto.
    pub named_when_off: bool,
}

/// `content` num bloco de código de `language`, com a cerca mais longa que as
/// de dentro dele: o `embed` de um tipo desenhado por um bloco.
pub fn fenced(language: &str, content: &str) -> String {
    let ticks = content
        .split(|c| c != '`')
        .map(str::len)
        .max()
        .unwrap_or(0)
        .max(2)
        + 1;
    let fence = "`".repeat(ticks);
    format!("{fence}{language}\n{}\n{fence}", content.trim_end())
}

/// A vista própria de um arquivo numa aba; o texto dele fica no [`NoteView`].
pub trait FileView {
    fn view(&self) -> AnyView;
    /// O texto está à vista, no lugar da vista própria.
    fn shows_text(&self, cx: &App) -> bool;
    fn toggle_source(&self, cx: &mut App);
    /// Os nomes da vista própria e do texto, para quem põe o seletor entre os
    /// dois na barra da aba.
    fn source_switch(&self) -> Option<(SharedString, SharedString)> {
        None
    }
    fn focus(&self, window: &mut Window, cx: &mut App);
    /// Os itens da vista própria na barra de estado, no lugar dos do texto,
    /// enquanto ele não está à vista.
    fn status(&self, _: &App) -> Vec<SharedString> {
        Vec::new()
    }
    /// Os itens da vista no menu da aba dela, depois dos da janela.
    fn tab_menu(&self, menu: PopupMenu, _: &App) -> PopupMenu {
        menu
    }
    /// Escreve no [`NoteView`] que a vista recebeu o que ela ainda não
    /// escreveu; sem nada pendente, não mexe no texto. É chamado no meio de uma
    /// atualização do [`Workspace`]: não pode chamar de volta a ele.
    ///
    /// Fora daqui a vista muda o texto com [`NoteView::edit_text`] ou
    /// [`Workspace::edit_note`]: o `set_text` não avisa a janela, e a mudança
    /// não seria gravada.
    fn flush(&self, _: &mut App) {}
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
    /// O tipo de `path`: entre dois que servem, o do sufixo mais longo.
    fn entry(&self, path: &VaultPath) -> Option<(FileKind, Option<&'static str>)> {
        self.0
            .iter()
            .filter(|(kind, _)| path.has_extension(kind.suffix))
            .max_by_key(|(kind, _)| kind.suffix.len())
            .copied()
    }

    /// O tipo registrado de `path`, mesmo com o plugin dele desligado.
    pub fn of(&self, path: &VaultPath) -> Option<FileKind> {
        self.entry(path).map(|(kind, _)| kind)
    }

    /// O arquivo só aparece como texto: os tipos registrados não são Markdown.
    /// Sem o plugin, o que termina em `.md` volta a ser nota.
    pub fn only_source(&self, path: &VaultPath) -> bool {
        self.entry(path)
            .is_some_and(|(_, off)| off.is_none() || !path.is_note())
    }

    /// O plugin desligado que é dono do tipo de `path`.
    pub fn owner_off(&self, path: &VaultPath) -> Option<&'static str> {
        self.entry(path)?.1
    }

    /// Todos os sufixos registrados: um arquivo não some da árvore porque o
    /// plugin foi desligado.
    pub fn extensions(&self) -> Vec<&'static str> {
        self.0.iter().map(|(kind, _)| kind.suffix).collect()
    }

    /// O nome do arquivo sem o sufixo do tipo; sem tipo, sem a extensão.
    pub fn display_name<'a>(&self, path: &'a VaultPath) -> &'a str {
        self.of(path)
            .and_then(|kind| path.without_extension(kind.suffix))
            .unwrap_or_else(|| path.stem())
    }

    /// O nome numa lista de arquivos: a nota sem o sufixo, o resto com a
    /// extensão.
    pub fn listed_name<'a>(&self, path: &'a VaultPath) -> &'a str {
        if path.is_note() {
            self.display_name(path)
        } else {
            path.name()
        }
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
        if let Some(id) = self.active_tab_id() {
            self.flush_and_schedule(id, window, cx);
        }
        let Some(custom) = self.active_note().and_then(|note| note.custom.as_ref()) else {
            return;
        };
        custom.toggle_source(cx);
        self.focus_active(window, cx);
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::assets::IconName;
    use scriba_core::vault::VaultPath;

    use super::{FileKind, FileKinds, disabled_file};
    use crate::workspace::fs::Node;

    #[test]
    fn the_tree_hides_the_suffix_of_a_note_only() {
        let kind = |suffix| {
            let kind = FileKind {
                suffix,
                icon: IconName::File,
                open: |note, _, _, cx| disabled_file::open(note, "bases", cx),
                embed: str::to_owned,
                empty: "",
                named_when_off: false,
            };
            (kind, None)
        };
        let kinds = FileKinds([kind("xyz.md"), kind("base")].into());
        let label = |path: &str| {
            let node = Node {
                path: VaultPath::new(path).unwrap(),
                is_dir: false,
                children: Vec::new(),
            };
            node.label(&kinds).to_owned()
        };
        assert_eq!(label("p/a.xyz.md"), "a");
        assert_eq!(label("p/a.md"), "a");
        assert_eq!(label("p/a.base"), "a.base");
    }

    #[test]
    fn without_the_plugin_a_compound_note_is_read_as_a_note() {
        let kinds = |off: Option<&'static str>| {
            let kind = |suffix| FileKind {
                suffix,
                icon: IconName::File,
                open: |note, _, _, cx| disabled_file::open(note, "bases", cx),
                embed: str::to_owned,
                empty: "",
                named_when_off: false,
            };
            FileKinds([(kind("xyz.md"), off), (kind("base"), off)].into())
        };
        let source = |off, path: &str| kinds(off).only_source(&VaultPath::new(path).unwrap());
        assert!(source(None, "a.xyz.md") && source(None, "a.base"));
        assert!(!source(Some("bases"), "a.xyz.md") && source(Some("bases"), "a.base"));
        assert!(!source(None, "a.md"));
    }
}
