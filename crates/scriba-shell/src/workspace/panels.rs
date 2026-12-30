//! Registro de vistas e painéis: por onde as próximas fases (tarefas,
//! calendário, grafo, timers, outline, backlinks) entram na janela principal.
//!
//! ```ignore
//! // `cx` é o `Registrar` do plugin, que assina a vista com o id dele.
//! register_view(cx, ViewSpec {
//!     id: "tasks",
//!     title_key: TASKS_TITLE, // chave em `locales/`
//!     icon: IconName::ListChecks,
//!     placement: Placement::Main,
//!     rail: false,
//!     build: |context, window, cx| cx.new(|cx| TasksView::new(context, window, cx)).into(),
//! });
//! ```
//!
//! * `Left`: botão no trilho; a vista ocupa a barra lateral esquerda.
//! * `Right`: aba no painel direito (outline, backlinks); a de um convidado fica
//!   num menu ao lado delas.
//! * `Main`: botão no trilho; abre como aba na área principal.
//! * `Tab`: só a aba, sem botão; outra vista é que a abre.
//!
//! # O que uma vista pode fazer
//!
//! * **Abrir uma nota numa posição:** [`Workspace::open_at`], com o intervalo em
//!   bytes do texto (o dos índices), de dentro de um evento:
//!   `context.workspace.update(cx, |w, cx| w.open_at(&path, Some(range), window, cx))`.
//! * **Ler e mudar uma nota:** [`Workspace::read_note`] e
//!   [`Workspace::edit_note`], que mantêm as abas abertas e os índices em dia.
//!   Não grave arquivos do vault por fora deles.
//! * **Saber que o vault mudou:** `cx.observe(&context.index, …)` avisa quando
//!   uma nota é criada, gravada, renomeada ou apagada, também por fora do app
//!   (`index.is_ready()` é falso na primeira leitura); `context.vault`, quando
//!   mudam a árvore, a nota em foco ou o próprio vault; `context.store`, os
//!   favoritos e a configuração do vault. Guarde a `Subscription` na vista.
//!
//! A vista é construída uma vez por janela, quando aparece pela primeira vez.
//! Ela observa [`VaultModel`] para saber do vault e fala com a janela pelo
//! [`PanelContext::workspace`] (só dentro de eventos, nunca dentro de `build`).

use std::collections::BTreeSet;

use gpui_kit::assets::IconName;
use gpui_kit::{AnyView, App, Entity, Global, WeakEntity, Window};
use scriba_core::vault::VaultPath;

use super::Workspace;
use super::fs::{Node, VaultFs};
use super::index::VaultIndex;
use super::store::VaultStore;
use crate::guests;
use crate::plugins::{Registrar, is_on};

/// O que se sabe do vault aberto. A janela atualiza; as vistas observam.
#[derive(Default)]
pub struct VaultModel {
    pub fs: Option<VaultFs>,
    pub tree: Vec<Node>,
    /// A nota da aba em foco.
    pub active: Option<VaultPath>,
    /// Pastas abertas na árvore.
    pub expanded: BTreeSet<VaultPath>,
    pub mode: VaultMode,
}

/// Como a pasta foi aberta.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VaultMode {
    #[default]
    Normal,
    /// Aberta só para ver um arquivo (A5): vê só a pasta, sem subpastas, e não
    /// grava nada nela além da própria nota; não entra nos recentes.
    Standalone,
}

impl VaultMode {
    pub fn is_standalone(self) -> bool {
        self == Self::Standalone
    }
}

impl VaultModel {
    /// Nome da pasta do vault.
    pub fn name(&self) -> Option<String> {
        let root = self.fs.as_ref()?.root();
        Some(
            root.file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| root.display().to_string()),
        )
    }

    /// Todas as pastas, na ordem da árvore.
    pub fn folders(&self) -> Vec<VaultPath> {
        fn collect(nodes: &[Node], out: &mut Vec<VaultPath>) {
            for node in nodes.iter().filter(|node| node.is_dir) {
                out.push(node.path.clone());
                collect(&node.children, out);
            }
        }
        let mut out = Vec::new();
        collect(&self.tree, &mut out);
        out
    }

    /// Todas as notas, na ordem da árvore.
    pub fn notes(&self) -> Vec<VaultPath> {
        fn collect(nodes: &[Node], out: &mut Vec<VaultPath>) {
            for node in nodes {
                if node.is_dir {
                    collect(&node.children, out);
                } else {
                    out.push(node.path.clone());
                }
            }
        }
        let mut out = Vec::new();
        collect(&self.tree, &mut out);
        out
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    Left,
    Right,
    Main,
    Tab,
}

/// O que uma vista recebe ao ser construída.
#[derive(Clone)]
pub struct PanelContext {
    /// O id da vista em construção; vazio fora dela.
    pub view: &'static str,
    pub workspace: WeakEntity<Workspace>,
    pub vault: Entity<VaultModel>,
    /// Links, tags e busca do vault; muda quando algo é indexado.
    pub index: Entity<VaultIndex>,
    /// Favoritos e configurações do vault (`.scriba/`).
    pub store: Entity<VaultStore>,
}

#[derive(Clone, Copy)]
pub struct ViewSpec {
    pub id: &'static str,
    /// Chave do título em `locales/`.
    pub title_key: &'static str,
    pub icon: IconName,
    pub placement: Placement,
    /// Só para `Right`: também ganha um botão no trilho, que abre ou fecha o painel.
    pub rail: bool,
    pub build: fn(&PanelContext, &mut Window, &mut App) -> AnyView,
}

/// Cada vista com o plugin que a trouxe, na ordem de registro.
#[derive(Default)]
struct ViewRegistry {
    views: Vec<(&'static str, ViewSpec)>,
}

impl Global for ViewRegistry {}

/// Registra uma vista para todas as janelas; um id repetido é recusado.
pub fn register_view(cx: &mut Registrar, spec: ViewSpec) -> bool {
    let owner = cx.owner();
    let views = &mut cx.default_global::<ViewRegistry>().views;
    if views.iter().any(|(_, view)| view.id == spec.id) {
        return false;
    }
    views.push((owner, spec));
    true
}

/// Tira as vistas de `owner`.
pub(crate) fn unregister(cx: &mut App, owner: &str) {
    let views = &mut cx.default_global::<ViewRegistry>().views;
    views.retain(|(known, _)| *known != owner);
}

/// Todas as vistas registradas, cada uma com o estado do plugin dela.
fn registered(cx: &App) -> impl Iterator<Item = (bool, ViewSpec)> {
    cx.global::<ViewRegistry>()
        .views
        .iter()
        .map(|(owner, view)| (is_on(cx, owner), *view))
}

/// De quem é a vista `id`.
pub(super) fn owner(cx: &App, id: &str) -> Option<&'static str> {
    let views = &cx.global::<ViewRegistry>().views;
    let (owner, _) = views.iter().find(|(_, view)| view.id == id)?;
    Some(owner)
}

/// A vista `id` é de um plugin que entrou com o app aberto.
pub(super) fn is_from_guest(cx: &App, id: &str) -> bool {
    owner(cx, id).is_some_and(|owner| guests::is_guest(cx, owner))
}

/// As vistas dos plugins ligados.
fn enabled(cx: &App) -> impl Iterator<Item = ViewSpec> {
    registered(cx).filter(|(on, _)| *on).map(|(_, view)| view)
}

/// A vista `id`, se o plugin dela está ligado.
pub fn view(cx: &App, id: &str) -> Option<ViewSpec> {
    enabled(cx).find(|view| view.id == id)
}

/// Todas as vistas de um lugar, também as de plugins desligados.
pub(super) fn all_views(cx: &App, placement: Placement) -> impl Iterator<Item = (bool, ViewSpec)> {
    registered(cx).filter(move |(_, view)| view.placement == placement)
}

/// As vistas ligadas de um lugar, na ordem de registro.
pub fn views(cx: &App, placement: Placement) -> Vec<ViewSpec> {
    enabled(cx)
        .filter(|view| view.placement == placement)
        .collect()
}
