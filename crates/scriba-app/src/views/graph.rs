//! A vista do grafo (D20, D45): notas e links, ou tarefas e dependências.
//!
//! O layout roda fora da thread da interface, aos pedaços. Arestas e nós são
//! desenhados num bitmap, também fora dela: arrastar e aproximar só movem a
//! última imagem pronta enquanto a nova não chega. Rótulos, destaque e o fio da
//! ligação em andamento são pintados por cima.

use std::cell::Cell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{
    ActiveTheme as _, IconName, Selectable as _, Sizable as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_core::graph::{Layout, Params, Point as Spot};
use scriba_core::tasks::TaskError;
use scriba_core::vault::VaultPath;

use super::Services;
use super::edit::{EditError, link_tasks};
use super::graph_model::{
    Camera, EdgeStyle, Filter, GraphData, NodeKind, NodeSource, Positions, Saved, hit, notes_graph,
    task_graph, visible_labels,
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
const LABEL_ZOOM: f32 = 0.8;
const LABEL_LIMIT: usize = 250;
/// Quanto a imagem passa de cada borda, para o deslocamento não mostrar vazio.
const MARGIN: f32 = 0.15;
/// Maior lado da imagem, em pixels do dispositivo.
const MAX_SIDE: f32 = 4096.;
/// Quanto o layout roda antes de mostrar onde está.
const CHUNK: Duration = Duration::from_millis(50);
const PAN_STEP: f32 = 80.;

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
        /// Onde o ponteiro está, na área.
        at: [f32; 2],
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

/// Cores do bitmap, tiradas do tema.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Paint {
    edge: Color,
    depends: Color,
    cycle: Color,
    note: Color,
    ghost: Color,
    background: Color,
    groups: [Color; 5],
}

fn color(hsla: Hsla, alpha: f32) -> Color {
    let rgba: Rgba = hsla.into();
    let byte = |value: f32| (value.clamp(0., 1.) * 255.) as u8;
    Color {
        r: byte(rgba.r),
        g: byte(rgba.g),
        b: byte(rgba.b),
        a: byte(rgba.a * alpha),
    }
}

/// Tudo o que o desenho do bitmap precisa; vai para outra thread.
struct Scene {
    data: Arc<GraphData>,
    positions: Arc<Vec<Spot>>,
    camera: Camera,
    /// Área em pixels lógicos, sem a margem.
    size: [f32; 2],
    scale: f32,
    paint: Paint,
}

fn draw(scene: &Scene) -> Option<Arc<RenderImage>> {
    let Scene {
        data,
        positions,
        camera,
        size,
        scale,
        paint,
    } = scene;
    let full = [size[0] * (1. + 2. * MARGIN), size[1] * (1. + 2. * MARGIN)];
    let scale = scale.min(MAX_SIDE / full[0].max(full[1]).max(1.));
    let (width, height) = ((full[0] * scale) as u32, (full[1] * scale) as u32);
    if width == 0 || height == 0 {
        return None;
    }
    let mut raster = Raster::new(width, height);
    let points: Vec<(f32, f32)> = positions
        .iter()
        .map(|&p| {
            let [x, y] = camera.to_screen(p, full);
            (x * scale, y * scale)
        })
        .collect();
    let zoom = camera.zoom * scale;
    let inside = |low: (f32, f32), high: (f32, f32)| {
        high.0 >= 0. && high.1 >= 0. && low.0 <= width as f32 && low.1 <= height as f32
    };
    let line = (camera.zoom.sqrt() * 1.2).clamp(0.6, 2.) * scale;
    for edge in &data.edges {
        let (Some(&a), Some(&b)) = (points.get(edge.from as usize), points.get(edge.to as usize))
        else {
            continue;
        };
        if !inside((a.0.min(b.0), a.1.min(b.1)), (a.0.max(b.0), a.1.max(b.1))) {
            continue;
        }
        let (ink, dash) = match edge.style {
            EdgeStyle::Link => (paint.edge, None),
            EdgeStyle::Depends if edge.cycle => (paint.cycle, None),
            EdgeStyle::Depends => (paint.depends, None),
            EdgeStyle::Subtask => (paint.depends, Some((5. * scale, 4. * scale))),
        };
        raster.line(a, b, line, ink, dash);
        // A seta fica em quem é preciso fazer antes.
        let head = 9. * zoom.max(0.6 * scale);
        if edge.style == EdgeStyle::Depends && camera.zoom >= 0.35 {
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let length = dx.hypot(dy);
            if length > 1. {
                let (ux, uy) = (dx / length, dy / length);
                let back = data.radius(edge.to as usize) * zoom;
                let tip = (b.0 - ux * back, b.1 - uy * back);
                for side in [-1.0f32, 1.] {
                    let wing = (
                        tip.0 - ux * head + side * uy * head * 0.5,
                        tip.1 - uy * head - side * ux * head * 0.5,
                    );
                    raster.line(tip, wing, line, ink, None);
                }
            }
        }
    }
    for (i, (node, &center)) in data.nodes.iter().zip(&points).enumerate() {
        let radius = (data.radius(i) * zoom).max(1.5 * scale);
        let reach = radius + 3. * scale;
        if !inside(
            (center.0 - reach, center.1 - reach),
            (center.0 + reach, center.1 + reach),
        ) {
            continue;
        }
        let ring = (2. * zoom).clamp(1., 3.) * scale;
        let (fill, ring) = match node.kind {
            NodeKind::Note => (paint.note, None),
            NodeKind::Ghost => (paint.background, Some((paint.ghost, ring))),
            NodeKind::Task {
                done,
                blocked,
                cycle,
            } => {
                let own = paint.groups[node.group as usize % paint.groups.len()];
                let faded = Color {
                    a: own.a / 3,
                    ..own
                };
                if cycle {
                    (own, Some((paint.cycle, ring)))
                } else if done {
                    (faded, None)
                } else if blocked {
                    // Oco: espera outra tarefa.
                    (paint.background, Some((own, ring)))
                } else {
                    (own, None)
                }
            }
        };
        match ring {
            Some((_, width)) => raster.disc(center, (radius - width).max(0.5), fill, ring),
            None => raster.disc(center, radius, fill, None),
        }
    }
    let (width, height) = raster.size();
    let buffer = image::RgbaImage::from_raw(width, height, raster.into_pixels())?;
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(buffer)])))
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
    /// Prender ou soltar pontos, aplicado entre um pedaço e outro.
    commands: Vec<(usize, Option<Spot>)>,
    camera: Camera,
    /// Enquadrar sozinho até o usuário mexer na câmera.
    follow: bool,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    drawn: Option<Drawn>,
    drawing: Option<Task<()>>,
    revision: u64,
    /// Quantas imagens ficaram prontas.
    images: u64,
    /// Imagens substituídas, a tirar do atlas.
    retired: Vec<Arc<RenderImage>>,
    paint: Option<Paint>,
    drag: Option<Drag>,
    hover: Option<usize>,
    notice: Option<SharedString>,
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
                let active = vault.read(cx).active.clone();
                if active.is_some() && active != this.active {
                    this.active = active;
                    if this.local {
                        this.refilter(cx);
                    }
                }
                this.invalidate(cx);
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
            commands: Vec::new(),
            camera: Camera::default(),
            follow: true,
            bounds: Rc::default(),
            drawn: None,
            drawing: None,
            revision: 0,
            images: 0,
            retired: Vec::new(),
            paint: None,
            drag: None,
            hover: None,
            notice: None,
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
            && self
                .drawn
                .as_ref()
                .is_some_and(|d| d.revision == self.revision)
    }

    /// Quantas imagens do grafo já ficaram prontas, para medições.
    pub fn images(&self) -> u64 {
        self.images
    }

    pub fn notice(&self) -> Option<&SharedString> {
        self.notice.as_ref()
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
        for (i, (node, p)) in self
            .data
            .nodes
            .iter()
            .zip(self.positions.iter())
            .enumerate()
        {
            let pinned = self.pinned.get(i).copied().unwrap_or(false);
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
        let data = self.build(cx);
        if data == *self.data {
            // Pode ter mudado só a nota em foco.
            cx.notify();
            return;
        }
        let local = self.is_local();
        // O que já está na tela vale mais que o guardado.
        let shown: HashMap<&str, (Spot, bool)> = self
            .data
            .nodes
            .iter()
            .zip(self.positions.iter())
            .enumerate()
            .map(|(i, (node, &p))| (node.key.as_str(), (p, self.is_pinned(i))))
            .collect();
        let known: Vec<Option<(Spot, bool)>> = data
            .nodes
            .iter()
            .map(|node| {
                shown.get(node.key.as_str()).copied().or_else(|| {
                    let saved = self.saved.nodes.get(&node.key).filter(|_| !local)?;
                    Some(([saved.x, saved.y], saved.pinned))
                })
            })
            .collect();
        let edges: Vec<(usize, usize)> = data
            .edges
            .iter()
            .map(|edge| (edge.from as usize, edge.to as usize))
            .collect();
        let groups: Vec<u32> = match self.mode {
            Mode::Notes => Vec::new(),
            Mode::Tasks => data.nodes.iter().map(|node| node.group).collect(),
        };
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
        for (node, spot) in self.commands.drain(..) {
            match spot {
                Some(spot) => {
                    layout.pin(node, spot);
                    layout.reheat(0.1);
                }
                None => {
                    layout.unpin(node);
                    layout.reheat(0.3);
                }
            }
        }
        if layout.settled() {
            self.layout = Some(layout);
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
        let mut positions = layout.positions().to_vec();
        // O ponto que está na mão fica onde o ponteiro o pôs.
        if let Some(Drag::Node {
            node, moved: true, ..
        }) = self.drag
            && let (Some(spot), Some(held)) = (positions.get_mut(node), self.positions.get(node))
            && self.mode == Mode::Notes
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

    fn command(&mut self, node: usize, spot: Option<Spot>, cx: &mut Context<Self>) {
        if let Some(pinned) = self.pinned.get_mut(node) {
            *pinned = spot.is_some();
        }
        self.commands.push((node, spot));
        self.run_layout(cx);
        cx.notify();
    }

    fn release_all(&mut self, cx: &mut Context<Self>) {
        for node in 0..self.pinned.len() {
            if self.pinned[node] {
                self.pinned[node] = false;
                self.commands.push((node, None));
            }
        }
        self.run_layout(cx);
        self.save_positions(cx);
        cx.notify();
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
        self.notice = None;
        match self.node_at(at) {
            // Botão direito solta um ponto preso.
            Some(node) if event.button == MouseButton::Right => {
                self.command(node, None, cx);
                self.save_positions(cx);
            }
            Some(node) => {
                self.drag = Some(Drag::Node {
                    node,
                    start: at,
                    moved: false,
                    at,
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

    fn mouse_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let at = self.local_point(event.position);
        // O botão foi solto fora da área.
        if event.pressed_button.is_none() && self.drag.take().is_some() {
            cx.notify();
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
                node, start, moved, ..
            }) => {
                let moved = moved || (at[0] - start[0]).hypot(at[1] - start[1]) > 3.;
                self.drag = Some(Drag::Node {
                    node,
                    start,
                    moved,
                    at,
                });
                if moved {
                    self.follow = false;
                    if self.mode == Mode::Notes {
                        let spot = self.camera.to_world(at, self.size());
                        let mut positions = (*self.positions).clone();
                        if let Some(p) = positions.get_mut(node) {
                            *p = spot;
                        }
                        self.positions = Arc::new(positions);
                        self.revision += 1;
                        self.command(node, Some(spot), cx);
                    } else {
                        // No grafo de tarefas o arrasto pode ser uma ligação.
                        self.hover = self.node_at(at).filter(|&over| over != node);
                        cx.notify();
                    }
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

    fn mouse_up(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        let at = self.local_point(event.position);
        match self.drag.take() {
            Some(Drag::Node {
                node, moved: false, ..
            }) => self.open(node, window, cx),
            Some(Drag::Node { node, .. }) => {
                let target = (self.mode == Mode::Tasks)
                    .then(|| self.node_at(at))
                    .flatten()
                    .filter(|&over| over != node);
                match target {
                    Some(target) => self.link(node, target, window, cx),
                    None => {
                        let spot = self.camera.to_world(at, self.size());
                        let mut positions = (*self.positions).clone();
                        if let Some(p) = positions.get_mut(node) {
                            *p = spot;
                        }
                        self.positions = Arc::new(positions);
                        self.revision += 1;
                        self.command(node, Some(spot), cx);
                        self.save_positions(cx);
                    }
                }
                self.hover = None;
            }
            _ => {}
        }
        cx.notify();
    }

    /// Abre a nota do nó, ou a tarefa na sua linha.
    fn open(&mut self, node: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(node) = self.data.nodes.get(node) else {
            return;
        };
        let source = node.source.clone();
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
                    // Não há nota para abrir.
                    NodeSource::Ghost(_) => {}
                })
                .ok();
        });
    }

    /// `from` passa a depender de `to`.
    fn link(&mut self, from: usize, to: usize, window: &mut Window, cx: &mut Context<Self>) {
        let key = |node: usize| match &self.data.nodes.get(node)?.source {
            NodeSource::Task(key) => Some(key.clone()),
            _ => None,
        };
        let (Some(from), Some(to)) = (key(from), key(to)) else {
            return;
        };
        let (workspace, view) = (self.workspace.clone(), cx.entity());
        window.defer(cx, move |window, cx| {
            let outcome = workspace.update(cx, |workspace, cx| {
                link_tasks(workspace, &from, &to, window, cx)
            });
            view.update(cx, |this, cx| {
                this.notice = match outcome {
                    Ok(Ok(())) => None,
                    Ok(Err(EditError::Task(TaskError::WouldCycle))) => Some(t("graph.error.cycle")),
                    Ok(Err(EditError::Task(TaskError::AmbiguousId))) => {
                        Some(t("graph.error.ambiguous"))
                    }
                    Ok(Err(error)) => Some(t(error.key())),
                    Err(_) => None,
                };
                cx.notify();
            });
        });
    }

    /// Remonta o grafo e o bitmap quando preciso. Chamado a cada quadro.
    fn prepare(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for image in self.retired.drain(..) {
            let _ = window.drop_image(image);
        }
        if self.stale {
            self.rebuild(cx);
        }
        let size = self.size();
        if size[0] < 1. || size[1] < 1. {
            return;
        }
        if self.follow && self.drag.is_none() {
            self.camera = Camera::fit(&self.positions, size);
        }
        let theme = cx.theme();
        let paint = Paint {
            edge: color(theme.muted_foreground, 0.35),
            depends: color(theme.muted_foreground, 0.8),
            cycle: color(theme.danger, 1.),
            note: color(theme.muted_foreground, 1.),
            ghost: color(theme.muted_foreground, 0.7),
            background: color(theme.background, 1.),
            // O vermelho fica para os ciclos.
            groups: [
                theme.blue,
                theme.green,
                theme.magenta,
                theme.yellow,
                theme.cyan,
            ]
            .map(|c| color(c, 1.)),
        };
        if self.paint != Some(paint) {
            self.paint = Some(paint);
            self.revision += 1;
        }
        let current = self.drawn.as_ref().is_some_and(|drawn| {
            drawn.revision == self.revision && drawn.camera == self.camera && drawn.size == size
        });
        // Um desenho por vez: o seguinte parte do estado mais novo.
        if current || self.drawing.is_some() {
            return;
        }
        let scene = Scene {
            data: self.data.clone(),
            positions: self.positions.clone(),
            camera: self.camera,
            size,
            scale: window.scale_factor(),
            paint,
        };
        let revision = self.revision;
        self.drawing = Some(cx.spawn(async move |this, cx| {
            let (image, scene) = cx
                .background_spawn(async move { (draw(&scene), scene) })
                .await;
            this.update(cx, |this, cx| {
                this.drawing = None;
                if let Some(image) = image {
                    let drawn = Drawn {
                        image,
                        camera: scene.camera,
                        size: scene.size,
                        revision,
                    };
                    this.images += 1;
                    if let Some(old) = this.drawn.replace(drawn) {
                        this.retired.push(old.image);
                    }
                }
                cx.notify();
            })
            .ok();
        }));
    }

    fn canvas(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let overlay = Overlay {
            data: self.data.clone(),
            positions: self.positions.clone(),
            camera: self.camera,
            drawn: self.drawn.clone(),
            hover: self.hover,
            active: self
                .active
                .as_ref()
                .filter(|_| self.mode == Mode::Notes)
                .and_then(|path| self.data.find(path.as_str())),
            link: match self.drag {
                Some(Drag::Node {
                    node,
                    moved: true,
                    at,
                    ..
                }) if self.mode == Mode::Tasks => Some((node, at)),
                _ => None,
            },
            primary: theme.primary,
            foreground: theme.foreground,
            muted: theme.muted_foreground,
        };
        let bounds = self.bounds.clone();
        let view = cx.entity();
        canvas(
            move |area, window, cx| {
                if bounds.replace(area) != area {
                    // O tamanho só é conhecido agora; o próximo quadro desenha.
                    window.defer(cx, move |_, cx| view.update(cx, |_, cx| cx.notify()));
                }
            },
            move |area, (), window, cx| {
                window.with_content_mask(Some(ContentMask { bounds: area }), |window| {
                    overlay.paint(area, window, cx);
                });
            },
        )
        .size_full()
    }

    fn toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mode = |id: &'static str, key: &str, mode: Mode, cx: &mut Context<Self>| {
            Button::new(id)
                .debug_selector(move || id.to_owned())
                .ghost()
                .xsmall()
                .label(t(key))
                .selected(self.mode == mode)
                .on_click(cx.listener(move |this, _, _, cx| this.set_mode(mode, cx)))
        };
        let toggle = |id: &'static str, key: &str, on: bool| {
            Button::new(id)
                .debug_selector(move || id.to_owned())
                .ghost()
                .xsmall()
                .label(t(key))
                .selected(on)
        };
        let field = |id: &'static str, input: &Entity<InputState>, width: f32| {
            div()
                .debug_selector(move || id.to_owned())
                .w(px(width))
                .child(Input::new(input).xsmall())
        };
        let mut bar = h_flex()
            .flex_wrap()
            .gap_1()
            .px_3()
            .py_1p5()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(mode("graph-notes", "graph.mode.notes", Mode::Notes, cx))
            .child(mode("graph-tasks", "graph.mode.tasks", Mode::Tasks, cx))
            .child(div().w_2())
            .child(field("graph-field-search", &self.text, 150.))
            .child(field("graph-field-tag", &self.tag, 100.))
            .child(field("graph-field-folder", &self.folder, 100.));
        bar = match self.mode {
            Mode::Notes => bar
                .child(
                    toggle("graph-ghosts", "graph.ghosts", self.ghosts).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.ghosts = !this.ghosts;
                            this.invalidate(cx);
                        },
                    )),
                )
                .child(toggle("graph-local", "graph.local", self.local).on_click(
                    cx.listener(|this, _, _, cx| this.set_local(!this.local, this.hops, cx)),
                ))
                .children(self.local.then(|| {
                    h_flex().children([1, 2, 3].map(|hops| {
                        let id: &'static str =
                            ["graph-hops-1", "graph-hops-2", "graph-hops-3"][hops - 1];
                        Button::new(id)
                            .debug_selector(move || id.to_owned())
                            .ghost()
                            .xsmall()
                            .label(SharedString::from(hops.to_string()))
                            .selected(self.hops == hops)
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.set_local(true, hops, cx)),
                            )
                    }))
                })),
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
                Button::new("graph-fit")
                    .debug_selector(|| "graph-fit".into())
                    .ghost()
                    .xsmall()
                    .icon(IconName::Maximize)
                    .tooltip(t("graph.fit"))
                    .on_click(cx.listener(|this, _, _, cx| this.refilter(cx))),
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
            .child(counts)
            .child(match &self.notice {
                Some(notice) => div()
                    .debug_selector(|| "graph-notice".into())
                    .truncate()
                    .text_color(theme.danger)
                    .child(notice.clone()),
                None => div().truncate().child(t(hint)),
            })
    }

    fn empty_message(&self) -> Option<SharedString> {
        if !self.data.nodes.is_empty() {
            return None;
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

/// O que é pintado a cada quadro: a imagem pronta e, por cima, rótulos,
/// destaques e a ligação em andamento.
struct Overlay {
    data: Arc<GraphData>,
    positions: Arc<Vec<Spot>>,
    camera: Camera,
    drawn: Option<Drawn>,
    hover: Option<usize>,
    active: Option<usize>,
    link: Option<(usize, [f32; 2])>,
    primary: Hsla,
    foreground: Hsla,
    muted: Hsla,
}

impl Overlay {
    fn paint(&self, area: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let size = [f32::from(area.size.width), f32::from(area.size.height)];
        let place = |screen: [f32; 2]| area.origin + point(px(screen[0]), px(screen[1]));
        let on = |node: usize| {
            self.positions
                .get(node)
                .map(|&p| self.camera.to_screen(p, size))
        };
        if let Some(drawn) = &self.drawn {
            // O canto da imagem (com a margem) no mundo, e daí na tela atual.
            let corner = drawn.camera.to_world(
                [-drawn.size[0] * MARGIN, -drawn.size[1] * MARGIN],
                drawn.size,
            );
            let origin = self.camera.to_screen(corner, size);
            let grow = self.camera.zoom / drawn.camera.zoom * (1. + 2. * MARGIN);
            let bounds = Bounds::new(
                place(origin),
                gpui_kit::size(px(drawn.size[0] * grow), px(drawn.size[1] * grow)),
            );
            let _ = window.paint_image(
                bounds,
                bounds,
                Corners::default(),
                drawn.image.clone(),
                0,
                false,
            );
        }
        let focus = self.hover.or(self.active);
        let near: &[u32] = focus
            .and_then(|node| self.data.adjacency.get(node))
            .map_or(&[], Vec::as_slice);
        let stroke = |window: &mut Window, a: [f32; 2], b: [f32; 2], ink: Hsla| {
            let mut path = PathBuilder::stroke(px(1.5));
            path.move_to(place(a));
            path.line_to(place(b));
            if let Ok(path) = path.build() {
                window.paint_path(path, ink);
            }
        };
        let radius = |node: usize| (self.data.radius(node) * self.camera.zoom).max(1.5);
        let ring = |window: &mut Window, node: usize, ink: Hsla, width: f32| {
            let Some(center) = on(node) else { return };
            let r = radius(node) + 2.;
            let bounds = Bounds::new(
                place([center[0] - r, center[1] - r]),
                gpui_kit::size(px(2. * r), px(2. * r)),
            );
            window.paint_quad(quad(
                bounds,
                Corners::all(px(r)),
                transparent_black(),
                Edges::all(px(width)),
                ink,
                BorderStyle::default(),
            ));
        };
        if let Some(focus) = focus
            && let Some(from) = on(focus)
        {
            for &next in near.iter().take(300) {
                if let Some(to) = on(next as usize) {
                    // De borda a borda, sem riscar os nós.
                    let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
                    let length = dx.hypot(dy);
                    let (start, end) = (radius(focus) + 2., radius(next as usize) + 2.);
                    if length > start + end {
                        let (ux, uy) = (dx / length, dy / length);
                        stroke(
                            window,
                            [from[0] + ux * start, from[1] + uy * start],
                            [to[0] - ux * end, to[1] - uy * end],
                            self.primary.opacity(0.8),
                        );
                    }
                    ring(window, next as usize, self.primary.opacity(0.8), 1.);
                }
            }
            ring(window, focus, self.primary, 2.);
        }
        if let Some(active) = self.active {
            ring(window, active, self.primary, 3.);
        }
        if let Some((node, at)) = self.link
            && let Some(from) = on(node)
        {
            stroke(window, from, at, self.primary);
            ring(window, node, self.primary, 2.);
        }

        // Em ordem de prioridade: o nó sob o ponteiro, o ativo, os vizinhos
        // do foco e, de perto, o resto por grau. Numa colisão vence o primeiro.
        let visible = |node: &usize| {
            on(*node).is_some_and(|p| {
                p[0] > -60. && p[1] > -20. && p[0] < size[0] + 60. && p[1] < size[1] + 20.
            })
        };
        let mut labelled: Vec<usize> = Vec::new();
        for node in self
            .hover
            .into_iter()
            .chain(self.link.map(|(node, _)| node))
            .chain(self.active)
            .chain(near.iter().map(|&n| n as usize).take(40))
            .filter(&visible)
        {
            if !labelled.contains(&node) {
                labelled.push(node);
            }
        }
        let important = labelled.len();
        if self.camera.zoom >= LABEL_ZOOM {
            let mut rest: Vec<usize> = (0..self.data.nodes.len())
                .filter(|node| !labelled.contains(node) && visible(node))
                .collect();
            // A ordem também decide as colisões, então vale sempre.
            rest.sort_by_key(|&node| (std::cmp::Reverse(self.data.degree(node)), node));
            rest.truncate(LABEL_LIMIT);
            labelled.append(&mut rest);
        }
        let font = window.text_style().font();
        let (mut lines, mut boxes) = (Vec::new(), Vec::new());
        for (order, node) in labelled.into_iter().enumerate() {
            let (Some(center), Some(info)) = (on(node), self.data.nodes.get(node)) else {
                continue;
            };
            let mut text: String = info.label.chars().take(28).collect();
            if info.label.chars().count() > 28 {
                text.push('…');
            }
            if text.is_empty() {
                continue;
            }
            let done = matches!(info.kind, NodeKind::Task { done: true, .. });
            let ink = if order < important {
                self.foreground
            } else if done || info.kind == NodeKind::Ghost {
                self.muted.opacity(0.7)
            } else {
                self.muted
            };
            let run = TextRun {
                len: text.len(),
                font: font.clone(),
                color: ink,
                background_color: None,
                underline: None,
                strikethrough: done.then(|| StrikethroughStyle {
                    thickness: px(1.),
                    color: Some(ink),
                }),
            };
            let line = window
                .text_system()
                .shape_line(text.into(), px(11.), &[run], None);
            let width = f32::from(line.width);
            let corner = [center[0] - width / 2., center[1] + radius(node) + 3.];
            // Com uma folga dos lados, para dois nomes não se emendarem.
            boxes.push([corner[0] - 2., corner[1], width + 4., 14.]);
            lines.push((line, place(corner)));
        }
        for ((line, origin), shown) in lines.into_iter().zip(visible_labels(&boxes)) {
            if shown {
                let _ = line.paint(origin, px(14.), TextAlign::Left, None, window, cx);
            }
        }
    }
}

impl Render for GraphView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.prepare(window, cx);
        let empty = self.empty_message();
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
                    .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                        let delta = event.delta.pixel_delta(px(20.));
                        let factor = (f32::from(delta.y) * 0.004).exp();
                        let at = this.local_point(event.position);
                        this.zoom(factor, Some(at), cx);
                    }))
                    .child(self.canvas(cx))
                    .children(empty.map(|message| {
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(muted)
                            .child(message)
                    })),
            )
            .child(self.footer(cx))
    }
}
