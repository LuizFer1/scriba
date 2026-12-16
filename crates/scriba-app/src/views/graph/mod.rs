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
use scriba_core::vault::{ExcludedFolders, VaultPath};

mod draw;
mod input;
mod layout;
mod overlay;
mod toolbar;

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
use crate::workspace::store::VaultStore;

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
    store: Entity<VaultStore>,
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
            cx.observe(&context.store, |this, _, cx| this.invalidate(cx)),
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
            store: context.store.clone(),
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
                    .id("graph-area")
                    .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                        if !*hovered {
                            this.leave_area(cx);
                        }
                    }))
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
