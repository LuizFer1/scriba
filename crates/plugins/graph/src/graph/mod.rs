//! A vista do grafo (D20, D45): notas e links, ou tarefas e dependências.
//!
//! O layout roda fora da thread da interface, aos pedaços. Arestas e nós são
//! desenhados num bitmap, também fora dela: arrastar e aproximar só movem a
//! última imagem pronta enquanto a nova não chega. Rótulos, destaque e o fio da
//! ligação em andamento são pintados por cima.

use std::cell::Cell;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_core::links::LinkKind;
use scriba_core::vault::{ExcludedFolders, VaultPath};
use scriba_features::graph::{Layout, Params, Point as Spot};
use scriba_features::tasks::{Task as TaskData, TaskError, add_dependency};

mod build;
mod cards;
mod draw;
mod input;
mod layout;
mod overlay;
mod panel;
mod render;
mod toolbar;

use self::draw::{
    GROUP_COLORS, HUB_DEGREE, Paint, arrow_sample, diamond_sample, group_colors, note_ink,
};
use self::overlay::{Ink, Overlay};
use super::graph_model::{
    Camera, ColorBy, EdgeStyle, Filter, GraphData, HALF_CARD, NodeKind, NodeSource, Positions,
    Saved, card_curve, curve_point, edge_hit, free_spot, hit, label_budget, layered, match_nodes,
    notes_graph, place_labels, rewired, stable_slot, task_graph,
};
use super::graph_raster::{Color, Raster};
use scriba_plugin_tasks::edit::{EditError, TaskKey, link_tasks, unlink_tasks};
use scriba_plugin_tasks::task_facts;
use scriba_shell::app::AppState;
use scriba_shell::commands::shell::register_command_after;
use scriba_shell::i18n::{t, tf, tn};
use scriba_shell::plugins::{Registrar, is_on};
use scriba_shell::views::vault_scan::{self, VaultScan};
use scriba_shell::workspace::Workspace;
use scriba_shell::workspace::index::VaultIndex;
use scriba_shell::workspace::panels::{
    PanelContext, Placement, VaultModel, ViewSpec, register_view,
};
use scriba_shell::workspace::store::VaultStore;

pub const GRAPH_VIEW: &str = "graph";

pub const KEY_CONTEXT: &str = "Graph";
/// A vista toda, com a barra de filtros: só o Escape vale aqui.
const VIEW_CONTEXT: &str = "GraphView";

actions!(
    graph,
    [
        ZoomIn,
        ZoomOut,
        Fit,
        PanLeft,
        PanRight,
        PanUp,
        PanDown,
        ToggleLocal,
        Release,
        ShowNotes,
        ShowTasks,
        FocusGraph
    ]
);

/// A vista e os atalhos.
pub(super) fn register(cx: &mut Registrar) {
    register_view(
        cx,
        ViewSpec {
            id: GRAPH_VIEW,
            title_key: "graph.title",
            icon: IconName::Network,
            placement: Placement::Main,
            rail: false,
            build: |context, window, cx| cx.new(|cx| GraphView::new(context, window, cx)).into(),
        },
    );
    bind_keys(cx);
}

pub(super) fn register_commands(cx: &mut Registrar) {
    // Antes de "novo evento", que já está registrado.
    register_command_after(
        cx,
        "calendar.open",
        // `Command` sozinho é o do layout, abaixo.
        scriba_shell::commands::Command {
            id: "graph.open",
            title_key: "graph.cmd.open",
            default_keys: &["ctrl-shift-g"],
            run: |workspace, window, cx| workspace.open_view(GRAPH_VIEW, window, cx),
        },
    );
}

pub fn bind_keys(cx: &mut App) {
    let context = Some(KEY_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("+", ZoomIn, context),
        KeyBinding::new("=", ZoomIn, context),
        KeyBinding::new("-", ZoomOut, context),
        KeyBinding::new("0", Fit, context),
        KeyBinding::new("left", PanLeft, context),
        KeyBinding::new("right", PanRight, context),
        KeyBinding::new("up", PanUp, context),
        KeyBinding::new("down", PanDown, context),
        KeyBinding::new("l", ToggleLocal, context),
        KeyBinding::new("u", Release, context),
        KeyBinding::new("n", ShowNotes, context),
        KeyBinding::new("t", ShowTasks, context),
        // Também depois de um campo, que deixa o Escape passar.
        KeyBinding::new("escape", FocusGraph, Some(VIEW_CONTEXT)),
    ]);
}

/// Sem o plugin Tarefas não há modo Tarefas.
fn has_task_mode(cx: &App) -> bool {
    is_on(cx, "tasks")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Notes,
    Tasks,
}

impl Mode {
    fn file(self) -> &'static str {
        match self {
            Self::Notes => "notes.json",
            // Os pontos antigos eram bolinhas: os cartões começam do arranjo.
            Self::Tasks => "task-cards.json",
        }
    }
}

/// A partir deste zoom todos os nós visíveis ganham rótulo.
/// Quantos grupos a legenda lista.
const LEGEND_LIMIT: usize = 12;
/// Quanto tempo o "Desfazer" fica no rodapé.
const NOTICE_TIME: Duration = Duration::from_secs(8);
/// Quanto a câmera precisa ficar parada para o grafo ser redesenhado.
const SETTLE: Duration = Duration::from_millis(100);
/// Quanto a imagem passa de cada borda, para o deslocamento não mostrar vazio.
const MARGIN: f32 = 0.15;
/// Maior lado da imagem, em pixels do dispositivo.
const MAX_SIDE: f32 = 4096.;
/// Quanto o layout roda antes de mostrar onde está.
const CHUNK: Duration = Duration::from_millis(50);
const PAN_STEP: f32 = 80.;

/// O que o botão apertado está fazendo.
#[derive(Clone, Copy, PartialEq)]
enum Drag {
    Pan {
        last: [f32; 2],
        moved: bool,
    },
    Node {
        node: usize,
        start: [f32; 2],
        moved: bool,
        at: [f32; 2],
        /// Com Shift, no grafo de tarefas: o arrasto cria uma dependência.
        link: bool,
        /// Calor do layout antes do arrasto, para o nó ficar onde for solto.
        alpha: f32,
    },
}

/// O que soltar um arrasto de ligação sobre o nó vai fazer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkPreview {
    Valid,
    Cycle,
    /// A dependência já existe.
    Present,
    /// Não dá (o `id` do destino está repetido, por exemplo).
    Invalid,
}

/// O que fazer com um ponto no layout.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Command {
    Hold(Spot),
    Release,
    /// Solta e devolve o layout ao calor que tinha.
    Drop(f32),
}

/// O que um item do menu faz.
type MenuRun = Box<dyn Fn(&mut GraphView, &mut Window, &mut Context<GraphView>)>;

/// O que o botão direito acertou.
#[derive(Clone, Copy)]
enum MenuTarget {
    Node(usize),
    Edge(usize),
}

/// O aviso no rodapé.
enum Notice {
    Error(SharedString),
    /// Uma dependência recém-criada, que ainda dá para desfazer.
    Linked {
        text: SharedString,
        from: TaskKey,
        to: TaskKey,
    },
}

/// A última imagem pronta e a que ela corresponde.
#[derive(Clone)]
struct Drawn {
    image: Arc<RenderImage>,
    camera: Camera,
    /// Área coberta, em pixels lógicos, sem a margem.
    size: [f32; 2],
    revision: u64,
}

pub struct GraphView {
    workspace: WeakEntity<Workspace>,
    vault: Entity<VaultModel>,
    index: Entity<VaultIndex>,
    store: Entity<VaultStore>,
    scan: Entity<VaultScan>,
    mode: Mode,
    text: Entity<InputState>,
    tag: Entity<InputState>,
    folder: Entity<InputState>,
    /// O painel de exibição está aberto.
    panel: bool,
    ghosts: bool,
    tags: bool,
    properties: bool,
    color_by: ColorBy,
    /// O agrupamento mudou: os nós precisam se mover.
    regroup: bool,
    done: bool,
    local: bool,
    hops: usize,
    /// A última nota em foco: a vista toma o foco ao ser aberta.
    active: Option<VaultPath>,
    data: Arc<GraphData>,
    positions: Arc<Vec<Spot>>,
    pinned: Vec<bool>,
    /// O grafo precisa ser remontado no próximo quadro (escondida, não custa).
    stale: bool,
    /// Posições guardadas do vault e modo em `loaded`.
    saved: Positions,
    loaded: Option<(PathBuf, Mode)>,
    written: String,
    writes: u64,
    /// Parado, à disposição; enquanto roda, está com `running`.
    layout: Option<Layout>,
    running: Option<Task<()>>,
    /// Muda a cada layout novo.
    generation: u64,
    /// Quantas vezes o grafo foi montado.
    builds: u64,
    /// O próximo desenho começa do zero, menos nos pontos presos.
    reset: bool,
    /// Calor do layout em curso, para o próximo não parar no meio.
    alpha: f32,
    /// A raiz do vault mostrado.
    root: Option<PathBuf>,
    /// Prender ou soltar pontos, aplicado entre um pedaço e outro.
    commands: Vec<(usize, Command)>,
    camera: Camera,
    /// Enquadrar sozinho até o usuário mexer na câmera.
    follow: bool,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    drawn: Option<Drawn>,
    drawing: Option<Task<()>>,
    /// A câmera se moveu e o desenho espera ela parar: para onde, e o
    /// cronômetro (`None` depois que ele dispara).
    waiting: Option<(Camera, Option<Task<()>>)>,
    revision: u64,
    /// Quantas imagens ficaram prontas.
    images: u64,
    /// Imagens substituídas, a tirar do atlas.
    retired: Vec<Arc<RenderImage>>,
    paint: Option<Paint>,
    drag: Option<Drag>,
    hover: Option<usize>,
    notice: Option<Notice>,
    /// Apaga o aviso de uma dependência criada.
    notice_timer: Option<Task<()>>,
    /// Todas as tarefas, enquanto um arrasto de ligação está no ar.
    link_tasks: Vec<TaskData>,
    /// O que soltar sobre o nó sob o ponteiro faria.
    preview: Option<(usize, LinkPreview)>,
    /// O que o botão direito acertou, para o menu.
    menu_target: Option<MenuTarget>,
    focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl Focusable for GraphView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl GraphView {
    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn data(&self) -> &GraphData {
        &self.data
    }

    pub fn positions(&self) -> &[Spot] {
        &self.positions
    }

    pub fn camera(&self) -> Camera {
        self.camera
    }

    /// Mostrando só a vizinhança da nota em foco.
    pub fn local(&self) -> bool {
        self.local
    }

    /// Os campos de busca, etiqueta e pasta, para testes.
    pub fn filter_fields(&self) -> [Entity<InputState>; 3] {
        [self.text.clone(), self.tag.clone(), self.folder.clone()]
    }

    /// O layout parou e a imagem mostrada corresponde ao que há.
    pub fn is_idle(&self) -> bool {
        !self.stale
            && self.running.is_none()
            && self.drawing.is_none()
            && self.waiting.is_none()
            && self
                .drawn
                .as_ref()
                .is_some_and(|d| d.revision == self.revision)
    }

    /// Quantas imagens do grafo já ficaram prontas, para medições.
    pub fn images(&self) -> u64 {
        self.images
    }

    /// Quantas vezes o grafo foi montado, para testes e medições.
    pub fn builds(&self) -> u64 {
        self.builds
    }

    pub fn notice(&self) -> Option<&SharedString> {
        self.notice.as_ref().map(|notice| match notice {
            Notice::Error(text) | Notice::Linked { text, .. } => text,
        })
    }

    pub fn link_preview(&self) -> Option<LinkPreview> {
        self.preview.map(|(_, preview)| preview)
    }

    pub fn is_pinned(&self, node: usize) -> bool {
        self.pinned.get(node).copied().unwrap_or(false)
    }

    /// Posição de um nó na janela, para testes.
    pub fn node_on_screen(&self, node: usize) -> Option<gpui_kit::Point<Pixels>> {
        let bounds = self.bounds.get();
        let size = [f32::from(bounds.size.width), f32::from(bounds.size.height)];
        let [x, y] = self.camera.to_screen(*self.positions.get(node)?, size);
        Some(bounds.origin + point(px(x), px(y)))
    }

    /// O meio da curva de uma dependência na janela, para testes.
    pub fn edge_middle(&self, edge: usize) -> Option<gpui_kit::Point<Pixels>> {
        let edge = self.data.edges.get(edge)?;
        let (a, b) = (
            self.positions.get(edge.from as usize)?,
            self.positions.get(edge.to as usize)?,
        );
        let middle = curve_point(&card_curve(*a, *b, edge.cycle), 0.5);
        let bounds = self.bounds.get();
        let size = [f32::from(bounds.size.width), f32::from(bounds.size.height)];
        let [x, y] = self.camera.to_screen(middle, size);
        Some(bounds.origin + point(px(x), px(y)))
    }

    pub fn set_mode(&mut self, mode: Mode, cx: &mut Context<Self>) {
        if self.mode != mode && (mode == Mode::Notes || has_task_mode(cx)) {
            self.save_positions(cx);
            self.mode = mode;
            self.notice = None;
            // O outro modo não aproveita nós nem posições deste.
            self.data = Arc::default();
            self.positions = Arc::default();
            self.refilter(cx);
        }
    }

    pub fn set_local(&mut self, local: bool, hops: usize, cx: &mut Context<Self>) {
        self.save_positions(cx);
        self.local = local;
        self.hops = hops.max(1);
        self.data = Arc::default();
        self.positions = Arc::default();
        self.refilter(cx);
    }

    /// O filtro mudou: remonta e volta a enquadrar.
    /// Um nó por tag, ligado às notas que a têm.
    pub fn set_tags(&mut self, tags: bool, cx: &mut Context<Self>) {
        self.tags = tags;
        self.invalidate(cx);
    }

    pub fn set_color_by(&mut self, by: ColorBy, cx: &mut Context<Self>) {
        self.regroup |= self.color_by != by;
        self.color_by = by;
        self.invalidate(cx);
    }

    fn refilter(&mut self, cx: &mut Context<Self>) {
        self.follow = true;
        self.invalidate(cx);
    }

    fn invalidate(&mut self, cx: &mut Context<Self>) {
        self.stale = true;
        cx.notify();
    }

    fn filter(&self, cx: &App) -> Filter {
        let value = |input: &Entity<InputState>| input.read(cx).value().to_string();
        Filter {
            text: value(&self.text),
            tag: value(&self.tag),
            folder: value(&self.folder),
            ghosts: self.ghosts,
            tags: self.tags,
            properties: self.properties,
            color_by: self.color_by,
            done: self.done,
            excluded: ExcludedFolders::new(&self.store.read(cx).config().excluded_folders),
        }
    }

    /// Grafo local não lê nem grava posições: o recorte tem o próprio desenho.
    fn is_local(&self) -> bool {
        self.local && self.mode == Mode::Notes
    }
}

/// Um rótulo curto o bastante para o rodapé e o menu.
pub(super) fn short(label: &str) -> String {
    let mut text: String = label.chars().take(28).collect();
    if label.chars().count() > 28 {
        text.push('…');
    }
    text
}

/// Como o índice junta os destinos que não existem: sem maiúsculas nem `.md`.
pub(super) fn ghost_key(target: &str) -> String {
    let target = target.to_lowercase();
    match target.strip_suffix(".md") {
        Some(name) => name.to_owned(),
        None => target,
    }
}
