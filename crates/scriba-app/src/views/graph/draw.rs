//! Desenho do bitmap do grafo, fora da thread da interface.

use super::*;

/// `a` sobre `b`: `part` é quanto de `a` fica. Opaca.
pub(super) fn blend(a: Hsla, b: Hsla, part: f32) -> Hsla {
    let (a, b): (Rgba, Rgba) = (a.into(), b.into());
    let at = |a: f32, b: f32| b + (a - b) * part;
    Hsla::from(Rgba {
        r: at(a.r, b.r),
        g: at(a.g, b.g),
        b: at(a.b, b.b),
        a: 1.,
    })
}

/// Os matizes dos grupos, em graus, afastados entre si; nenhum vermelho, que é
/// dos ciclos.
pub(super) const GROUP_HUES: [f32; 8] = [28., 52., 95., 150., 185., 215., 265., 315.];
/// Cada matiz em dois tons, para dois nomes caírem menos na mesma cor.
pub(super) const GROUP_COLORS: usize = 2 * GROUP_HUES.len();

/// As cores dos grupos, com a saturação e a luz do azul do tema. O segundo tom
/// se afasta do fundo.
pub(super) fn group_colors(theme: &gpui_kit::component::Theme) -> [Hsla; GROUP_COLORS] {
    let base = theme.blue;
    let away = if theme.mode.is_dark() { 0.17 } else { -0.17 };
    std::array::from_fn(|i| {
        let tone = if i < GROUP_HUES.len() { 0. } else { away };
        let hue = GROUP_HUES[i % GROUP_HUES.len()];
        let light = (base.l + tone).clamp(0.25, 0.85);
        hsla(hue / 360., base.s.max(0.5), light, 1.)
    })
}

/// Um desenho da legenda das tarefas, como o do grafo.
#[derive(Clone, Copy)]
pub(super) enum Sample {
    Depends,
    Subtask,
    Blocked,
    Cycle,
    Done,
}

impl Sample {
    pub(super) fn draw(self, ink: Hsla, danger: Hsla) -> AnyElement {
        canvas(
            |_, _, _| (),
            move |area: Bounds<Pixels>, (), window, _| {
                let middle = area.origin.y + area.size.height / 2.;
                let at = |x: f32, y: f32| point(area.origin.x + px(x), middle + px(y));
                let mut line = |from: Point<Pixels>, to: Point<Pixels>| {
                    let mut path = PathBuilder::stroke(px(1.2));
                    path.move_to(from);
                    path.line_to(to);
                    if let Ok(path) = path.build() {
                        window.paint_path(path, ink);
                    }
                };
                match self {
                    Sample::Depends | Sample::Subtask => {
                        if matches!(self, Sample::Depends) {
                            line(at(1., 0.), at(19., 0.));
                        } else {
                            for start in [1., 8., 15.] {
                                line(at(start, 0.), at(start + 4., 0.));
                            }
                        }
                        line(at(21., 0.), at(16., -3.));
                        line(at(21., 0.), at(16., 3.));
                    }
                    Sample::Blocked | Sample::Cycle | Sample::Done => {
                        let (fill, edge) = match self {
                            Sample::Blocked => (transparent_black(), ink),
                            Sample::Cycle => (ink, danger),
                            _ => (ink.opacity(0.33), transparent_black()),
                        };
                        window.paint_quad(quad(
                            Bounds::new(at(6., -5.), gpui_kit::size(px(10.), px(10.))),
                            Corners::all(px(5.)),
                            fill,
                            Edges::all(px(2.)),
                            edge,
                            BorderStyle::default(),
                        ));
                    }
                }
            },
        )
        .w(px(22.))
        .h(px(12.))
        .flex_none()
        .into_any_element()
    }
}

/// Cores do bitmap, tiradas do tema.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Paint {
    edge: Color,
    depends: Color,
    cycle: Color,
    note: Color,
    ghost: Color,
    tag: Color,
    background: Color,
    groups: [Color; GROUP_COLORS],
}

pub(super) fn color(hsla: Hsla, alpha: f32) -> Color {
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
pub(super) struct Scene {
    data: Arc<GraphData>,
    positions: Arc<Vec<Spot>>,
    camera: Camera,
    /// Área em pixels lógicos, sem a margem.
    size: [f32; 2],
    scale: f32,
    paint: Paint,
}

pub(super) fn draw(scene: &Scene) -> Option<Arc<RenderImage>> {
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
        // Numa subtarefa, na filha.
        if edge.style != EdgeStyle::Link && camera.zoom >= 0.35 {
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
    let slots: Vec<usize> = data
        .groups
        .iter()
        .map(|name| stable_slot(name, GROUP_COLORS))
        .collect();
    let dim = |color: Color| Color {
        a: color.a / 3,
        ..color
    };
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
        let fade = |color: Color| if node.faded { dim(color) } else { color };
        // Nas notas, quem não tem grupo fica com a cor do seu tipo.
        let grouped = slots
            .get(node.group as usize)
            .map(|&slot| paint.groups[slot]);
        let (fill, ring) = match node.kind {
            NodeKind::Note => (fade(grouped.unwrap_or(paint.note)), None),
            NodeKind::Ghost => (paint.background, Some((fade(paint.ghost), ring))),
            NodeKind::Tag => (fade(grouped.unwrap_or(paint.tag)), None),
            NodeKind::Task {
                done,
                blocked,
                cycle,
            } => {
                let slot = slots.get(node.group as usize).copied().unwrap_or(0);
                let own = paint.groups[slot];
                let faded = dim(own);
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

/// Se a imagem desenhada para `drawn`, com a margem em volta, ainda cobre a
/// área vista por `camera` (no mesmo zoom).
pub(super) fn covers(drawn: Camera, camera: Camera, size: [f32; 2]) -> bool {
    [0, 1].iter().all(|&axis| {
        let moved = (camera.center[axis] - drawn.center[axis]) * camera.zoom;
        moved.abs() <= size[axis] * MARGIN
    })
}

impl GraphView {
    /// Se a câmera está onde está há [`SETTLE`]; se não, marca a hora.
    pub(super) fn camera_stopped(&mut self, cx: &mut Context<Self>) -> bool {
        if let Some((camera, timer)) = &self.waiting
            && *camera == self.camera
        {
            return timer.is_none();
        }
        let timer = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SETTLE).await;
            this.update(cx, |this, cx| {
                if let Some((_, timer)) = &mut this.waiting {
                    *timer = None;
                }
                cx.notify();
            })
            .ok();
        });
        self.waiting = Some((self.camera, Some(timer)));
        false
    }

    /// Remonta o grafo e o bitmap quando preciso. Chamado a cada quadro.
    pub(super) fn prepare(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
            // Mais claro que o texto, para os nós não pesarem.
            note: color(blend(theme.muted_foreground, theme.background, 0.7), 1.),
            ghost: color(theme.muted_foreground, 0.7),
            tag: color(theme.green, 1.),
            background: color(theme.background, 1.),
            groups: group_colors(theme).map(|c| color(c, 1.)),
        };
        if self.paint != Some(paint) {
            self.paint = Some(paint);
            self.revision += 1;
        }
        let same = self
            .drawn
            .as_ref()
            .filter(|drawn| drawn.revision == self.revision && drawn.size == size);
        if same.is_some_and(|drawn| drawn.camera == self.camera) {
            self.waiting = None;
            return;
        }
        // Só a câmera mudou: a imagem pronta é movida ou ampliada na tela, e o
        // desenho novo espera. Menos quando um deslocamento já passou da margem.
        let can_wait = same.is_some_and(|drawn| {
            drawn.camera.zoom != self.camera.zoom || covers(drawn.camera, self.camera, size)
        });
        if can_wait && !self.camera_stopped(cx) {
            return;
        }
        // Um desenho por vez: o seguinte parte do estado mais novo.
        if self.drawing.is_some() {
            return;
        }
        self.waiting = None;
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

    pub(super) fn canvas(&self, cx: &mut Context<Self>) -> impl IntoElement {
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
                    link: true,
                    ..
                }) => Some((node, at)),
                _ => None,
            },
            preview: self.preview,
            danger: theme.danger,
            pinned: self.pinned.clone(),
            primary: theme.primary,
            foreground: theme.foreground,
            muted: theme.muted_foreground,
            background: theme.background,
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
}
