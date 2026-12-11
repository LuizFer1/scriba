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
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{ActiveTheme as _, Icon, Selectable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_core::graph::{Layout, Params, Point as Spot};
use scriba_core::links::LinkKind;
use scriba_core::tasks::{Task as TaskData, TaskError, add_dependency};
use scriba_core::vault::VaultPath;

mod draw;
mod overlay;

use self::draw::{GROUP_COLORS, Paint, Sample, group_colors};
use self::overlay::Overlay;
use super::Services;
use super::edit::{EditError, TaskKey, link_tasks, unlink_tasks};
use super::graph_model::{
    Camera, ColorBy, EdgeStyle, Filter, GraphData, LABEL_ZOOM, NodeKind, NodeSource, Positions,
    Saved, edge_hit, hit, label_budget, match_nodes, note_label, notes_graph, place_labels,
    rewired, stable_slot, task_graph,
};
use super::graph_raster::{Color, Raster};
use crate::i18n::{t, tf};
use crate::workspace::Workspace;
use crate::workspace::index::VaultIndex;
use crate::workspace::panels::{PanelContext, VaultModel};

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Notes,
    Tasks,
}

impl Mode {
    fn file(self) -> &'static str {
        match self {
            Self::Notes => "notes.json",
            Self::Tasks => "tasks.json",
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
    services: Services,
    mode: Mode,
    text: Entity<InputState>,
    tag: Entity<InputState>,
    folder: Entity<InputState>,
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
    pub fn new(context: &PanelContext, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let services = cx.global::<Services>().clone();
        let mut input = |key: &str, cx: &mut Context<Self>| {
            let placeholder = t(key);
            cx.new(|cx| InputState::new(window, cx).placeholder(placeholder))
        };
        let text = input("graph.search", cx);
        let tag = input("graph.tag", cx);
        let folder = input("graph.folder", cx);
        let on_input = |this: &mut Self,
                        _: &Entity<InputState>,
                        event: &InputEvent,
                        _: &mut Window,
                        cx: &mut Context<Self>| {
            if matches!(event, InputEvent::Change) {
                this.refilter(cx);
            }
        };
        let subscriptions = vec![
            cx.subscribe_in(&text, window, on_input),
            cx.subscribe_in(&tag, window, on_input),
            cx.subscribe_in(&folder, window, on_input),
            cx.observe(&context.index, |this, _, cx| {
                if this.mode == Mode::Notes {
                    this.invalidate(cx);
                }
            }),
            cx.observe(&services.scan, |this, _, cx| {
                if this.mode == Mode::Tasks {
                    this.invalidate(cx);
                }
            }),
            cx.observe(&context.vault, |this, vault, cx| {
                // O modelo avisa a cada aba, pasta aberta ou arquivo: o grafo
                // vem do índice e do scan, e daqui só o vault e a nota em foco.
                let vault = vault.read(cx);
                let root = vault.fs.as_ref().map(|fs| fs.root().to_owned());
                let active = vault.active.clone();
                if root != this.root {
                    this.root = root;
                    this.data = Arc::default();
                    this.positions = Arc::default();
                    this.invalidate(cx);
                }
                if active.is_some() && active != this.active {
                    this.active = active;
                    if this.local && this.mode == Mode::Notes {
                        this.refilter(cx);
                    } else {
                        // Só o anel da nota em foco muda.
                        cx.notify();
                    }
                }
            }),
        ];
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        cx.on_release_in(window, |this, window, _| {
            let last = this.drawn.take().map(|drawn| drawn.image);
            for image in this.retired.drain(..).chain(last) {
                let _ = window.drop_image(image);
            }
        })
        .detach();
        Self {
            workspace: context.workspace.clone(),
            vault: context.vault.clone(),
            index: context.index.clone(),
            services,
            mode: Mode::Notes,
            text,
            tag,
            folder,
            ghosts: true,
            tags: false,
            properties: true,
            color_by: ColorBy::None,
            regroup: false,
            done: true,
            local: false,
            hops: 1,
            active: context
                .vault
                .read(cx)
                .active
                .clone()
                .or_else(|| super::last_note(cx)),
            data: Arc::default(),
            positions: Arc::default(),
            pinned: Vec::new(),
            stale: true,
            saved: Positions::default(),
            loaded: None,
            written: String::new(),
            writes: 0,
            layout: None,
            running: None,
            generation: 0,
            builds: 0,
            reset: false,
            alpha: 0.,
            root: context
                .vault
                .read(cx)
                .fs
                .as_ref()
                .map(|fs| fs.root().to_owned()),
            commands: Vec::new(),
            camera: Camera::default(),
            follow: true,
            bounds: Rc::default(),
            drawn: None,
            drawing: None,
            waiting: None,
            revision: 0,
            images: 0,
            retired: Vec::new(),
            paint: None,
            drag: None,
            hover: None,
            notice: None,
            notice_timer: None,
            link_tasks: Vec::new(),
            preview: None,
            menu_target: None,
            focus,
            _subscriptions: subscriptions,
        }
    }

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

    pub fn set_mode(&mut self, mode: Mode, cx: &mut Context<Self>) {
        if self.mode != mode {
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
        }
    }

    /// Grafo local não lê nem grava posições: o recorte tem o próprio desenho.
    fn is_local(&self) -> bool {
        self.local && self.mode == Mode::Notes
    }

    fn cache_file(&self, cx: &App) -> Option<PathBuf> {
        let vault = self.vault.read(cx);
        // Um arquivo avulso não ganha pasta `.scriba`.
        if vault.adhoc {
            return None;
        }
        let root = vault.fs.as_ref()?.root();
        Some(root.join(".scriba").join("graph").join(self.mode.file()))
    }

    fn load_positions(&mut self, cx: &App) {
        let root = self
            .vault
            .read(cx)
            .fs
            .as_ref()
            .map(|fs| fs.root().to_owned());
        let Some(root) = root else {
            self.saved = Positions::default();
            self.loaded = None;
            return;
        };
        let wanted = Some((root, self.mode));
        if self.loaded == wanted {
            return;
        }
        self.written = self
            .cache_file(cx)
            .and_then(|file| std::fs::read_to_string(file).ok())
            .unwrap_or_default();
        self.saved = Positions::parse(&self.written);
        self.loaded = wanted;
    }

    /// Junta as posições atuais às guardadas e grava, se algo mudou.
    fn save_positions(&mut self, cx: &mut Context<Self>) {
        if self.is_local() {
            return;
        }
        let loaded_here = self
            .loaded
            .as_ref()
            .is_some_and(|(_, mode)| *mode == self.mode);
        if !loaded_here {
            return;
        }
        // Um desenho pela metade não é guardado: na volta ele ficaria assim.
        // Os pontos presos têm lugar certo e vão sempre.
        let settled = self.is_settled();
        for (i, (node, p)) in self
            .data
            .nodes
            .iter()
            .zip(self.positions.iter())
            .enumerate()
        {
            let pinned = self.pinned.get(i).copied().unwrap_or(false);
            if !(settled || pinned) {
                if let Some(saved) = self.saved.nodes.get_mut(&node.key) {
                    saved.pinned = false;
                }
                continue;
            }
            // Uma casa decimal: o arquivo fica menor e muda menos.
            let round = |v: f32| (v * 10.).round() / 10.;
            self.saved.nodes.insert(
                node.key.clone(),
                Saved {
                    x: round(p[0]),
                    y: round(p[1]),
                    pinned,
                },
            );
        }
        // Com o grafo inteiro à vista, o que não está nele não existe mais.
        if settled && self.shows_everything(cx) {
            let present: HashSet<&str> = self.data.nodes.iter().map(|n| n.key.as_str()).collect();
            // Com os nós de tag escondidos, o lugar deles continua guardado.
            let hidden_tags = self.mode == Mode::Notes && !self.tags;
            self.saved.nodes.retain(|key, _| {
                present.contains(key.as_str()) || (hidden_tags && key.starts_with('*'))
            });
        }
        let json = self.saved.to_json();
        let Some(file) = self.cache_file(cx) else {
            return;
        };
        if json == self.written || self.saved.nodes.is_empty() {
            return;
        }
        self.written.clone_from(&json);
        self.writes += 1;
        let temporary = file.with_extension(format!("tmp{}", self.writes));
        cx.background_spawn(async move {
            // É um cache: se não der para gravar, o layout é refeito depois.
            let Some(folder) = file.parent() else {
                return;
            };
            if std::fs::create_dir_all(folder).is_ok()
                && std::fs::write(&temporary, json).is_ok()
                && std::fs::rename(&temporary, &file).is_err()
            {
                let _ = std::fs::remove_file(&temporary);
            }
        })
        .detach();
    }

    /// Sem layout rodando nem comando esperando por ele.
    fn is_settled(&self) -> bool {
        self.running.is_none()
            && self.commands.is_empty()
            && self.layout.as_ref().is_none_or(Layout::settled)
    }

    /// O grafo montado é o completo deste modo.
    fn shows_everything(&self, cx: &App) -> bool {
        let unfiltered = !self.has_filter(cx);
        let complete = match self.mode {
            Mode::Notes => self.ghosts && !self.local && self.index.read(cx).is_ready(),
            Mode::Tasks => self.done && self.services.scan.read(cx).is_ready(),
        };
        !self.stale && unfiltered && complete
    }

    fn build(&self, cx: &App) -> GraphData {
        let filter = self.filter(cx);
        match self.mode {
            Mode::Notes => {
                let index = self.index.read(cx);
                let data = index.data();
                let local = match (&self.active, self.local) {
                    (Some(active), true) => Some((active, self.hops)),
                    _ => None,
                };
                notes_graph(&data.links, &filter, local)
            }
            Mode::Tasks => {
                let tasks: Vec<_> = self.services.scan.read(cx).tasks().cloned().collect();
                task_graph(&tasks, &filter)
            }
        }
    }

    fn rebuild(&mut self, cx: &mut Context<Self>) {
        self.stale = false;
        self.load_positions(cx);
        self.builds += 1;
        let data = self.build(cx);
        let reset = std::mem::take(&mut self.reset);
        if !reset && data == *self.data {
            // Pode ter mudado só a nota em foco.
            cx.notify();
            return;
        }
        let local = self.is_local();
        // O que já está na tela vale mais que o guardado.
        let previous = match_nodes(&self.data, &data);
        let known: Vec<Option<(Spot, bool)>> = data
            .nodes
            .iter()
            .zip(&previous)
            .map(|(node, &old)| {
                old.and_then(|old| Some((*self.positions.get(old)?, self.is_pinned(old))))
                    .or_else(|| {
                        let saved = std::iter::once(&node.key)
                            .chain(&node.alt)
                            .find_map(|key| self.saved.nodes.get(key))
                            .filter(|_| !local)?;
                        Some(([saved.x, saved.y], saved.pinned))
                    })
                    .filter(|&(_, pinned)| pinned || !reset)
            })
            .collect();
        let heat = if self.is_settled() { 0. } else { self.alpha };
        let changed = rewired(&self.data, &data, &previous);
        let edges: Vec<(usize, usize)> = data
            .edges
            .iter()
            .map(|edge| (edge.from as usize, edge.to as usize))
            .collect();
        let groups: Vec<u32> = match self.mode {
            Mode::Notes if self.color_by == ColorBy::None => Vec::new(),
            _ => data.nodes.iter().map(|node| node.group).collect(),
        };
        let regroup = std::mem::take(&mut self.regroup);
        let initial: Vec<Option<Spot>> = known.iter().map(|k| k.map(|(p, _)| p)).collect();
        let params = match self.mode {
            Mode::Notes => Params::default(),
            // Os rótulos das tarefas são frases: pedem mais espaço.
            Mode::Tasks => Params {
                repulsion: 400.,
                link_distance: 110.,
                ..Params::default()
            },
        };
        let mut layout = Layout::new(data.nodes.len(), &edges, &groups, &initial, params);
        // Um layout em curso continua no novo, e uma ligação nova move os nós.
        layout.reheat(if reset { 1. } else { heat });
        if changed || regroup {
            layout.reheat(0.3);
        }
        self.alpha = layout.alpha();
        let pinned: Vec<bool> = known
            .iter()
            .map(|k| k.is_some_and(|(_, pin)| pin))
            .collect();
        for (i, k) in known.iter().enumerate() {
            if let Some((p, true)) = k {
                layout.pin(i, *p);
            }
        }
        self.positions = Arc::new(layout.positions().to_vec());
        self.pinned = pinned;
        self.data = Arc::new(data);
        self.hover = None;
        self.drag = None;
        self.preview = None;
        self.menu_target = None;
        self.commands.clear();
        self.generation += 1;
        self.running = None;
        self.layout = Some(layout);
        self.revision += 1;
        self.run_layout(cx);
    }

    fn run_layout(&mut self, cx: &mut Context<Self>) {
        if self.running.is_some() {
            return;
        }
        let Some(mut layout) = self.layout.take() else {
            return;
        };
        let commanded = !self.commands.is_empty();
        for (node, command) in self.commands.drain(..) {
            match command {
                Command::Hold(spot) => {
                    layout.pin(node, spot);
                    layout.reheat(0.1);
                }
                Command::Release => {
                    layout.unpin(node);
                    layout.reheat(0.3);
                }
                Command::Drop(alpha) => {
                    layout.unpin(node);
                    layout.set_alpha(alpha);
                }
            }
        }
        if layout.settled() {
            self.alpha = layout.alpha();
            let positions = layout.positions().to_vec();
            self.layout = Some(layout);
            // Parou com um ponto fora de onde a tela o mostra.
            if commanded {
                self.positions = Arc::new(positions);
                self.revision += 1;
                self.save_positions(cx);
                cx.notify();
            }
            return;
        }
        let generation = self.generation;
        self.running = Some(cx.spawn(async move |this, cx| {
            let layout = cx
                .background_spawn(async move {
                    let start = Instant::now();
                    while layout.step() && start.elapsed() < CHUNK {}
                    layout
                })
                .await;
            this.update(cx, |this, cx| this.advanced(generation, layout, cx))
                .ok();
        }));
    }

    fn advanced(&mut self, generation: u64, layout: Layout, cx: &mut Context<Self>) {
        if generation != self.generation {
            return;
        }
        self.running = None;
        self.alpha = layout.alpha();
        let mut positions = layout.positions().to_vec();
        // O ponto que está na mão fica onde o ponteiro o pôs.
        if let Some(Drag::Node {
            node,
            moved: true,
            link: false,
            ..
        }) = self.drag
            && let (Some(spot), Some(held)) = (positions.get_mut(node), self.positions.get(node))
        {
            *spot = *held;
        }
        self.positions = Arc::new(positions);
        self.revision += 1;
        let settled = layout.settled() && self.commands.is_empty();
        self.layout = Some(layout);
        if settled {
            self.save_positions(cx);
        } else {
            self.run_layout(cx);
        }
        cx.notify();
    }

    fn command(&mut self, node: usize, command: Command, cx: &mut Context<Self>) {
        self.commands.push((node, command));
        self.run_layout(cx);
        cx.notify();
    }

    /// Prende o nó onde está, ou o solta. Pelo menu do botão direito.
    fn set_pinned(&mut self, node: usize, pinned: bool, cx: &mut Context<Self>) {
        let Some(&spot) = self.positions.get(node) else {
            return;
        };
        if let Some(flag) = self.pinned.get_mut(node) {
            *flag = pinned;
        }
        let command = if pinned {
            Command::Hold(spot)
        } else {
            Command::Release
        };
        self.command(node, command, cx);
        self.save_positions(cx);
    }

    /// Põe o nó arrastado sob o ponteiro.
    fn place(&mut self, node: usize, at: [f32; 2], cx: &mut Context<Self>) -> Spot {
        let spot = self.camera.to_world(at, self.size());
        let mut positions = (*self.positions).clone();
        if let Some(p) = positions.get_mut(node) {
            *p = spot;
        }
        self.positions = Arc::new(positions);
        self.revision += 1;
        self.command(node, Command::Hold(spot), cx);
        spot
    }

    fn release_all(&mut self, cx: &mut Context<Self>) {
        for node in 0..self.pinned.len() {
            if self.pinned[node] {
                self.pinned[node] = false;
                self.commands.push((node, Command::Release));
            }
        }
        self.run_layout(cx);
        self.save_positions(cx);
        cx.notify();
    }

    /// Desenha o grafo de novo. Os pontos presos ficam onde estão.
    fn reorganize(&mut self, cx: &mut Context<Self>) {
        for (i, node) in self.data.nodes.iter().enumerate() {
            if !self.pinned.get(i).copied().unwrap_or(false) {
                self.saved.nodes.remove(&node.key);
            }
        }
        self.reset = true;
        self.refilter(cx);
    }

    fn size(&self) -> [f32; 2] {
        let size = self.bounds.get().size;
        [f32::from(size.width), f32::from(size.height)]
    }

    /// Posição do ponteiro dentro da área.
    fn local_point(&self, position: gpui_kit::Point<Pixels>) -> [f32; 2] {
        let origin = self.bounds.get().origin;
        [
            f32::from(position.x - origin.x),
            f32::from(position.y - origin.y),
        ]
    }

    fn node_at(&self, at: [f32; 2]) -> Option<usize> {
        let world = self.camera.to_world(at, self.size());
        hit(&self.data, &self.positions, world, 4. / self.camera.zoom)
    }

    fn zoom(&mut self, factor: f32, at: Option<[f32; 2]>, cx: &mut Context<Self>) {
        let size = self.size();
        let at = at.unwrap_or([size[0] / 2., size[1] / 2.]);
        self.follow = false;
        self.camera.zoom_at(factor, at, size);
        cx.notify();
    }

    fn pan(&mut self, delta: [f32; 2], cx: &mut Context<Self>) {
        self.follow = false;
        self.camera.pan(delta);
        cx.notify();
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
        let at = self.local_point(event.position);
        self.clear_notice();
        // O menu do kit é montado depois deste clique e lê o alvo daqui.
        if event.button == MouseButton::Right {
            self.drag = None;
            self.menu_target = match self.node_at(at) {
                Some(node) => Some(MenuTarget::Node(node)),
                None => self.edge_at(at).map(MenuTarget::Edge),
            };
            cx.notify();
            return;
        }
        match self.node_at(at) {
            Some(node) => {
                let link = self.mode == Mode::Tasks && event.modifiers.shift;
                self.link_tasks = if link {
                    self.services.scan.read(cx).tasks().cloned().collect()
                } else {
                    Vec::new()
                };
                self.preview = None;
                self.drag = Some(Drag::Node {
                    node,
                    start: at,
                    moved: false,
                    at,
                    link,
                    alpha: self.alpha,
                });
            }
            None => {
                self.drag = Some(Drag::Pan {
                    last: at,
                    moved: false,
                });
            }
        }
        cx.notify();
    }

    /// A aresta de dependência sob o ponteiro.
    fn edge_at(&self, at: [f32; 2]) -> Option<usize> {
        let world = self.camera.to_world(at, self.size());
        edge_hit(&self.data, &self.positions, world, 5. / self.camera.zoom)
    }

    fn mouse_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let at = self.local_point(event.position);
        // O botão foi solto sem que a área visse.
        if event.pressed_button.is_none() {
            self.abandon_drag(cx);
        }
        match self.drag {
            Some(Drag::Pan { last, .. }) => {
                self.drag = Some(Drag::Pan {
                    last: at,
                    moved: true,
                });
                self.pan([at[0] - last[0], at[1] - last[1]], cx);
            }
            Some(Drag::Node {
                node,
                start,
                moved,
                link,
                alpha,
                ..
            }) => {
                let moved = moved || (at[0] - start[0]).hypot(at[1] - start[1]) > 3.;
                self.drag = Some(Drag::Node {
                    node,
                    start,
                    moved,
                    at,
                    link,
                    alpha,
                });
                if !moved {
                    return;
                }
                self.follow = false;
                if link {
                    let over = self.node_at(at).filter(|&over| over != node);
                    if over != self.hover {
                        self.hover = over;
                        self.preview = over.map(|over| (over, self.preview_link(node, over)));
                    }
                    cx.notify();
                } else {
                    self.place(node, at, cx);
                }
            }
            None => {
                let hover = self.node_at(at);
                if hover != self.hover {
                    self.hover = hover;
                    cx.notify();
                }
            }
        }
    }

    /// Fim de um arrasto que moveu `node`. Um nó preso fica preso no lugar
    /// novo; os outros só mudam de lugar.
    fn let_go(&mut self, node: usize, alpha: f32, cx: &mut Context<Self>) {
        if !self.is_pinned(node) {
            self.command(node, Command::Drop(alpha), cx);
        }
        self.save_positions(cx);
        self.hover = None;
    }

    /// Encerra um arrasto cujo botão subiu fora da área: o nó fica onde estava
    /// por último e nenhuma ligação é criada.
    fn abandon_drag(&mut self, cx: &mut Context<Self>) {
        let Some(drag) = self.drag.take() else {
            return;
        };
        if let Drag::Node {
            node,
            moved: true,
            link,
            alpha,
            ..
        } = drag
        {
            if link {
                self.hover = None;
            } else {
                self.let_go(node, alpha, cx);
            }
        }
        self.preview = None;
        self.link_tasks = Vec::new();
        cx.notify();
    }

    /// A tarefa de um nó.
    fn task_key(&self, node: usize) -> Option<TaskKey> {
        match &self.data.nodes.get(node)?.source {
            NodeSource::Task(key) => Some(key.clone()),
            _ => None,
        }
    }

    /// Olha todas as tarefas, e não só as do grafo filtrado: um ciclo pode
    /// passar por uma que não está à vista.
    fn preview_link(&self, from: usize, to: usize) -> LinkPreview {
        let position = |node: usize| {
            let key = self.task_key(node)?;
            self.link_tasks
                .iter()
                .position(|task| task.line == key.line && task.path == Path::new(key.path.as_str()))
        };
        let (Some(from), Some(to)) = (position(from), position(to)) else {
            return LinkPreview::Invalid;
        };
        match add_dependency(&self.link_tasks, from, to) {
            Ok(edits) if edits.is_empty() => LinkPreview::Present,
            Ok(_) => LinkPreview::Valid,
            Err(TaskError::WouldCycle) => LinkPreview::Cycle,
            Err(_) => LinkPreview::Invalid,
        }
    }

    fn mouse_up(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        let at = self.local_point(event.position);
        match self.drag.take() {
            Some(Drag::Node {
                node, moved: false, ..
            }) => self.open(node, window, cx),
            Some(Drag::Node {
                node, link: true, ..
            }) => {
                if let Some(target) = self.node_at(at).filter(|&over| over != node) {
                    self.link(node, target, window, cx);
                }
                self.hover = None;
            }
            Some(Drag::Node { node, alpha, .. }) => {
                self.place(node, at, cx);
                self.let_go(node, alpha, cx);
            }
            _ => {}
        }
        self.preview = None;
        self.link_tasks = Vec::new();
        cx.notify();
    }

    /// Abre a nota do nó, ou a tarefa na sua linha.
    fn open(&mut self, node: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(node) = self.data.nodes.get(node) else {
            return;
        };
        let source = node.source.clone();
        if let NodeSource::Tag(name) = &source {
            let name = name.clone();
            self.tag
                .update(cx, |input, cx| input.set_value(name, window, cx));
            self.refilter(cx);
            return;
        }
        let workspace = self.workspace.clone();
        // Adiado: abrir a aba mexe nesta vista enquanto ela trata o clique.
        window.defer(cx, move |window, cx| {
            workspace
                .update(cx, |workspace, cx| match &source {
                    NodeSource::Note(path) => workspace.open_note(path, false, window, cx),
                    NodeSource::Task(key) => {
                        let found = key.raw.trim_start();
                        workspace.open_line(&key.path, key.line, Some(found), window, cx);
                    }
                    // Uma tag vira o filtro; o clique vem logo abaixo.
                    NodeSource::Tag(_) => {}
                    // Como no Obsidian, o clique cria a nota que falta.
                    NodeSource::Ghost(target) => {
                        let origin = {
                            let index = workspace.index().read(cx);
                            let data = index.data();
                            let wanted = ghost_key(target);
                            data.links
                                .unresolved()
                                .into_iter()
                                .find(|found| ghost_key(&found.link.target) == wanted)
                                .map(|found| {
                                    (found.source.clone(), found.link.kind == LinkKind::Wiki)
                                })
                        };
                        if let Some((source, wiki)) = origin {
                            workspace.create_missing(&source, target, wiki, window, cx);
                        }
                    }
                })
                .ok();
        });
    }

    fn clear_notice(&mut self) {
        self.notice = None;
        self.notice_timer = None;
    }

    /// Mostra o que um edit de dependência deu.
    fn report(&mut self, error: &EditError, cx: &mut Context<Self>) {
        self.notice_timer = None;
        self.notice = Some(Notice::Error(match error {
            EditError::Task(TaskError::WouldCycle) => t("graph.error.cycle"),
            EditError::Task(TaskError::AmbiguousId) => t("graph.error.ambiguous"),
            error => t(error.key()),
        }));
        cx.notify();
    }

    /// `from` passa a depender de `to`.
    fn link(&mut self, from: usize, to: usize, window: &mut Window, cx: &mut Context<Self>) {
        let label = |node: usize| short(self.data.nodes.get(node).map_or("", |n| &n.label));
        let text = tf(
            "graph.linked",
            &[("from", &label(from)), ("to", &label(to))],
        );
        let (Some(from), Some(to)) = (self.task_key(from), self.task_key(to)) else {
            return;
        };
        let (workspace, view) = (self.workspace.clone(), cx.entity());
        window.defer(cx, move |window, cx| {
            let outcome = workspace.update(cx, |workspace, cx| {
                link_tasks(workspace, &from, &to, window, cx)
            });
            view.update(cx, |this, cx| match outcome {
                Ok(Ok(Some((from, to)))) => {
                    this.notice = Some(Notice::Linked { text, from, to });
                    this.notice_timer = Some(cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(NOTICE_TIME).await;
                        this.update(cx, |this, cx| {
                            this.notice = None;
                            cx.notify();
                        })
                        .ok();
                    }));
                    cx.notify();
                }
                Ok(Err(error)) => this.report(&error, cx),
                Ok(Ok(None)) | Err(_) => {}
            });
        });
    }

    /// Tira a dependência de `from` em `to`.
    fn unlink(&mut self, from: TaskKey, to: TaskKey, window: &mut Window, cx: &mut Context<Self>) {
        self.clear_notice();
        let (workspace, view) = (self.workspace.clone(), cx.entity());
        window.defer(cx, move |window, cx| {
            let outcome = workspace.update(cx, |workspace, cx| {
                unlink_tasks(workspace, &from, &to, window, cx)
            });
            if let Ok(Err(error)) = outcome {
                view.update(cx, |this, cx| this.report(&error, cx));
            }
        });
        cx.notify();
    }

    fn undo_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Notice::Linked { from, to, .. }) = self.notice.take() {
            self.unlink(from, to, window, cx);
        }
    }

    /// Os itens do menu do botão direito, para o que foi clicado.
    fn context_menu(&self, menu: PopupMenu, view: &Entity<Self>) -> PopupMenu {
        let Some(target) = self.menu_target else {
            return menu;
        };
        let item = |label: SharedString, run: MenuRun| {
            let view = view.downgrade();
            PopupMenuItem::new(label).on_click(move |_, window, cx| {
                view.update(cx, |this, cx| run(this, window, cx)).ok();
            })
        };
        let mut menu = menu;
        if let MenuTarget::Node(node) = target {
            let pinned = self.is_pinned(node);
            let label = if pinned { "graph.unpin" } else { "graph.pin" };
            // Pela chave: o grafo pode ser remontado com o menu aberto.
            if let Some(key) = self.data.nodes.get(node).map(|n| n.key.clone()) {
                menu = menu.item(item(
                    t(label),
                    Box::new(move |this, _, cx| {
                        if let Some(node) = this.data.find(&key) {
                            this.set_pinned(node, !pinned, cx);
                        }
                    }),
                ));
            }
        }
        let edges = self.data.edges.iter().enumerate().filter(|(i, edge)| {
            edge.style == EdgeStyle::Depends
                && match target {
                    MenuTarget::Edge(at) => at == *i,
                    MenuTarget::Node(node) => {
                        edge.from as usize == node || edge.to as usize == node
                    }
                }
        });
        for (_, edge) in edges {
            let (from, to) = (edge.from as usize, edge.to as usize);
            let (Some(from_key), Some(to_key)) = (self.task_key(from), self.task_key(to)) else {
                continue;
            };
            let name = |node: usize| short(self.data.nodes.get(node).map_or("", |n| &n.label));
            let label = tf("graph.unlink", &[("from", &name(from)), ("to", &name(to))]);
            menu = menu.item(item(
                label,
                Box::new(move |this, window, cx| {
                    this.unlink(from_key.clone(), to_key.clone(), window, cx);
                }),
            ));
        }
        menu
    }

    fn toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let primary = cx.theme().primary;
        let muted = cx.theme().muted_foreground;
        // Ligado tem contorno: só o fundo mal se distingue no tema escuro.
        let toggle = |id: &'static str, key: &str, on: bool| {
            Button::new(id)
                .debug_selector(move || id.to_owned())
                .ghost()
                .xsmall()
                .label(t(key))
                .selected(on)
                .border_1()
                .border_color(if on {
                    primary.opacity(0.7)
                } else {
                    transparent_black()
                })
        };
        let field = |id: &'static str, input: &Entity<InputState>, width: f32, icon: IconName| {
            div()
                .debug_selector(move || id.to_owned())
                .w(px(width))
                .child(
                    Input::new(input)
                        .xsmall()
                        .prefix(Icon::new(icon).xsmall().text_color(muted))
                        .cleanable(true),
                )
        };
        let caption = |key: &str| div().px_1().text_xs().text_color(muted).child(t(key));
        let tab = |id: &'static str, label: SharedString| {
            Tab::new()
                .debug_selector(move || id.to_owned())
                .label(label)
        };
        let view = cx.entity().downgrade();

        let modes = TabBar::new("graph-mode")
            .segmented()
            .xsmall()
            .selected_index(usize::from(self.mode == Mode::Tasks))
            .child(tab("graph-notes", t("graph.mode.notes")))
            .child(tab("graph-tasks", t("graph.mode.tasks")))
            .on_click({
                let view = view.clone();
                move |index, _, cx| {
                    let mode = [Mode::Notes, Mode::Tasks][(*index).min(1)];
                    view.update(cx, |this, cx| this.set_mode(mode, cx)).ok();
                }
            });
        let mut bar = h_flex()
            .flex_wrap()
            .gap_1()
            .px_3()
            .py_1p5()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(div().flex_none().child(modes))
            .child(div().w_2())
            .child(field(
                "graph-field-search",
                &self.text,
                170.,
                IconName::Search,
            ))
            .child(field("graph-field-tag", &self.tag, 120., IconName::Tag))
            .child(field(
                "graph-field-folder",
                &self.folder,
                120.,
                IconName::Folder,
            ));
        bar = match self.mode {
            Mode::Notes => {
                const COLORS: [ColorBy; 3] = [ColorBy::None, ColorBy::Folder, ColorBy::Tag];
                let colors = TabBar::new("graph-color")
                    .segmented()
                    .xsmall()
                    .selected_index(
                        COLORS
                            .iter()
                            .position(|&by| by == self.color_by)
                            .unwrap_or(0),
                    )
                    .child(tab("graph-color-none", t("graph.color.none")))
                    .child(tab("graph-color-folder", t("graph.color.folder")))
                    .child(tab("graph-color-tag", t("graph.color.tag")))
                    .on_click({
                        let view = view.clone();
                        move |index, _, cx| {
                            let by = COLORS[(*index).min(2)];
                            view.update(cx, |this, cx| this.set_color_by(by, cx)).ok();
                        }
                    });
                let depth = self.local.then(|| {
                    let hops = TabBar::new("graph-hops")
                        .segmented()
                        .xsmall()
                        .selected_index(self.hops.clamp(1, 3) - 1)
                        .child(tab("graph-hops-1", "1".into()))
                        .child(tab("graph-hops-2", "2".into()))
                        .child(tab("graph-hops-3", "3".into()))
                        .on_click({
                            let view = view.clone();
                            move |index, _, cx| {
                                let hops = *index + 1;
                                view.update(cx, |this, cx| this.set_local(true, hops, cx))
                                    .ok();
                            }
                        });
                    h_flex()
                        .flex_none()
                        .child(caption("graph.depth"))
                        .child(hops)
                });
                bar.child(
                    toggle("graph-ghosts", "graph.ghosts", self.ghosts).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.ghosts = !this.ghosts;
                            this.invalidate(cx);
                        },
                    )),
                )
                .child(
                    toggle("graph-tags", "graph.tags", self.tags)
                        .on_click(cx.listener(|this, _, _, cx| this.set_tags(!this.tags, cx))),
                )
                .child(
                    toggle("graph-properties", "graph.properties", self.properties).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.properties = !this.properties;
                            this.invalidate(cx);
                        }),
                    ),
                )
                .child(toggle("graph-local", "graph.local", self.local).on_click(
                    cx.listener(|this, _, _, cx| this.set_local(!this.local, this.hops, cx)),
                ))
                .children(depth)
                .child(
                    h_flex()
                        .flex_none()
                        .child(caption("graph.color"))
                        .child(colors),
                )
            }
            Mode::Tasks => bar.child(toggle("graph-done", "graph.done", self.done).on_click(
                cx.listener(|this, _, _, cx| {
                    this.done = !this.done;
                    this.invalidate(cx);
                }),
            )),
        };
        bar.child(div().flex_1())
            .children(self.pinned.contains(&true).then(|| {
                Button::new("graph-release")
                    .debug_selector(|| "graph-release".into())
                    .ghost()
                    .xsmall()
                    .label(t("graph.release"))
                    .on_click(cx.listener(|this, _, _, cx| this.release_all(cx)))
            }))
            .child(
                Button::new("graph-reorganize")
                    .debug_selector(|| "graph-reorganize".into())
                    .ghost()
                    .xsmall()
                    .label(t("graph.reorganize"))
                    .on_click(cx.listener(|this, _, _, cx| this.reorganize(cx))),
            )
            .child(
                Button::new("graph-fit")
                    .debug_selector(|| "graph-fit".into())
                    .ghost()
                    .xsmall()
                    .icon(IconName::Maximize)
                    .tooltip(t("graph.fit"))
                    .on_click(cx.listener(|this, _, _, cx| this.refilter(cx))),
            )
    }

    /// A legenda no canto: os grupos das notas, ou os desenhos das tarefas.
    fn legend(&self, cx: &App) -> Option<AnyElement> {
        if self.data.nodes.is_empty() {
            return None;
        }
        let theme = cx.theme();
        let panel = v_flex()
            .debug_selector(|| "graph-legend".into())
            .absolute()
            .left_2()
            .bottom_2()
            .max_w(px(300.))
            .gap_0p5()
            .px_2()
            .py_1()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.background.opacity(0.9))
            .text_xs()
            .text_color(theme.muted_foreground);
        let row = |mark: AnyElement, text: SharedString| {
            h_flex()
                .gap_1p5()
                .child(mark)
                .child(div().truncate().child(text))
        };
        if self.mode == Mode::Tasks {
            let (ink, danger) = (theme.muted_foreground, theme.danger);
            let rows = [
                (Sample::Depends, "graph.legend.depends"),
                (Sample::Subtask, "graph.legend.subtask"),
                (Sample::Blocked, "graph.legend.blocked"),
                (Sample::Cycle, "graph.legend.cycle"),
                (Sample::Done, "graph.legend.done"),
            ];
            return Some(
                panel
                    .children(rows.map(|(sample, key)| row(sample.draw(ink, danger), t(key))))
                    .into_any_element(),
            );
        }
        if self.data.groups.is_empty() {
            return None;
        }
        let colors = group_colors(theme);
        let hidden = self.data.groups.len().saturating_sub(LEGEND_LIMIT);
        Some(
            panel
                .children(self.data.groups.iter().take(LEGEND_LIMIT).map(|name| {
                    let swatch = div()
                        .size_2()
                        .flex_none()
                        .rounded_full()
                        .bg(colors[stable_slot(name, GROUP_COLORS)]);
                    row(swatch.into_any_element(), name.clone().into())
                }))
                .children((hidden > 0).then(|| SharedString::from(format!("+{hidden}"))))
                .into_any_element(),
        )
    }

    fn footer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let counts = tf(
            "graph.counts",
            &[
                ("nodes", &self.data.nodes.len().to_string()),
                ("edges", &self.data.edges.len().to_string()),
            ],
        );
        let hint = match self.mode {
            Mode::Notes => "graph.hint.notes",
            Mode::Tasks => "graph.hint.tasks",
        };
        h_flex()
            .gap_3()
            .px_3()
            .py_1()
            .border_t_1()
            .border_color(theme.border)
            .text_xs()
            .text_color(theme.muted_foreground)
            .child(div().flex_none().text_color(theme.foreground).child(counts))
            // Contagem de um lado, instruções do outro.
            .child(div().flex_1())
            .child(match &self.notice {
                Some(Notice::Error(text)) => div()
                    .debug_selector(|| "graph-notice".into())
                    .truncate()
                    .text_color(theme.danger)
                    .child(text.clone())
                    .into_any_element(),
                Some(Notice::Linked { text, .. }) => h_flex()
                    .debug_selector(|| "graph-notice".into())
                    .gap_2()
                    .min_w_0()
                    .text_color(theme.foreground)
                    .child(div().truncate().child(text.clone()))
                    .child(
                        Button::new("graph-undo")
                            .debug_selector(|| "graph-undo".into())
                            .ghost()
                            .xsmall()
                            .label(t("graph.undo"))
                            .on_click(
                                cx.listener(|this, _, window, cx| this.undo_link(window, cx)),
                            ),
                    )
                    .into_any_element(),
                None => div().truncate().child(t(hint)).into_any_element(),
            })
    }

    fn has_filter(&self, cx: &App) -> bool {
        let filter = self.filter(cx);
        [&filter.text, &filter.tag, &filter.folder]
            .iter()
            .any(|value| !value.trim().is_empty())
    }

    fn clear_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for input in [&self.text, &self.tag, &self.folder] {
            input.update(cx, |input, cx| input.set_value("", window, cx));
        }
        self.refilter(cx);
    }

    fn empty_message(&self, cx: &App) -> Option<SharedString> {
        if !self.data.nodes.is_empty() {
            return None;
        }
        let ready = match self.mode {
            Mode::Notes => self.index.read(cx).is_ready(),
            Mode::Tasks => self.services.scan.read(cx).is_ready(),
        };
        if !ready {
            return Some(t("graph.loading"));
        }
        if self.has_filter(cx) {
            return Some(t("graph.empty.filtered"));
        }
        Some(t(match self.mode {
            _ if self.local && self.mode == Mode::Notes && self.active.is_none() => {
                "graph.empty.local"
            }
            Mode::Notes => "graph.empty.notes",
            Mode::Tasks => "graph.empty.tasks",
        }))
    }
}

/// Um rótulo curto o bastante para o rodapé e o menu.
fn short(label: &str) -> String {
    let mut text: String = label.chars().take(28).collect();
    if label.chars().count() > 28 {
        text.push('…');
    }
    text
}

/// Como o índice junta os destinos que não existem: sem maiúsculas nem `.md`.
fn ghost_key(target: &str) -> String {
    let target = target.to_lowercase();
    match target.strip_suffix(".md") {
        Some(name) => name.to_owned(),
        None => target,
    }
}

impl Render for GraphView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.prepare(window, cx);
        let view = cx.entity().downgrade();
        let empty = self.empty_message(cx);
        let clear = (empty.is_some() && self.has_filter(cx)).then(|| {
            Button::new("graph-clear-filters")
                .debug_selector(|| "graph-clear-filters".into())
                .outline()
                .xsmall()
                .label(t("graph.clear_filters"))
                .on_click(cx.listener(|this, _, window, cx| this.clear_filters(window, cx)))
        });
        let muted = cx.theme().muted_foreground;
        let on_node = self.hover.is_some() || matches!(self.drag, Some(Drag::Node { .. }));
        v_flex()
            .size_full()
            // Um clique fora dos campos e botões devolve o foco ao grafo.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    if !window.default_prevented() {
                        this.focus.focus(window, cx);
                        window.prevent_default();
                    }
                }),
            )
            .key_context(VIEW_CONTEXT)
            .on_action(cx.listener(|this, _: &FocusGraph, window, cx| this.focus.focus(window, cx)))
            .child(self.toolbar(cx))
            .child(
                div()
                    .debug_selector(|| "graph-area".into())
                    // Os atalhos de uma tecla valem só com o foco aqui: um
                    // contexto na raiz também tomaria as teclas dos campos.
                    .key_context(KEY_CONTEXT)
                    .track_focus(&self.focus)
                    .on_action(cx.listener(|this, _: &ZoomIn, _, cx| this.zoom(1.25, None, cx)))
                    .on_action(cx.listener(|this, _: &ZoomOut, _, cx| this.zoom(0.8, None, cx)))
                    .on_action(cx.listener(|this, _: &Fit, _, cx| this.refilter(cx)))
                    .on_action(cx.listener(|this, _: &PanLeft, _, cx| this.pan([PAN_STEP, 0.], cx)))
                    .on_action(
                        cx.listener(|this, _: &PanRight, _, cx| this.pan([-PAN_STEP, 0.], cx)),
                    )
                    .on_action(cx.listener(|this, _: &PanUp, _, cx| this.pan([0., PAN_STEP], cx)))
                    .on_action(
                        cx.listener(|this, _: &PanDown, _, cx| this.pan([0., -PAN_STEP], cx)),
                    )
                    .on_action(cx.listener(|this, _: &ToggleLocal, _, cx| {
                        this.set_local(!this.local, this.hops, cx)
                    }))
                    .on_action(cx.listener(|this, _: &Release, _, cx| this.release_all(cx)))
                    .on_action(
                        cx.listener(|this, _: &ShowNotes, _, cx| this.set_mode(Mode::Notes, cx)),
                    )
                    .on_action(
                        cx.listener(|this, _: &ShowTasks, _, cx| this.set_mode(Mode::Tasks, cx)),
                    )
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .when(on_node, |area| area.cursor_pointer())
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
                    .on_mouse_down(MouseButton::Right, cx.listener(Self::mouse_down))
                    .on_mouse_move(cx.listener(|this, event, _, cx| this.mouse_move(event, cx)))
                    .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
                    .on_mouse_up_out(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| this.abandon_drag(cx)),
                    )
                    .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                        let delta = event.delta.pixel_delta(px(20.));
                        let factor = (f32::from(delta.y) * 0.004).exp();
                        let at = this.local_point(event.position);
                        this.zoom(factor, Some(at), cx);
                    }))
                    .child(self.canvas(cx))
                    .children(self.legend(cx))
                    .children(empty.map(|message| {
                        v_flex()
                            .absolute()
                            .inset_0()
                            .gap_2()
                            .items_center()
                            .justify_center()
                            .text_color(muted)
                            .child(message)
                            .children(clear)
                    }))
                    // Por último: o resto da área tem de ser montado antes.
                    .context_menu(move |menu, _, cx| match view.upgrade() {
                        Some(view) => view.read(cx).context_menu(menu, &view),
                        None => menu,
                    }),
            )
            .child(self.footer(cx))
    }
}
