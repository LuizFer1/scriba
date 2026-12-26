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

/// Uma seta da legenda das tarefas, cheia (depende de) ou tracejada (subtarefa).
pub(super) fn arrow_sample(dashed: bool, ink: Hsla) -> AnyElement {
    canvas(
        |_, _, _| (),
        move |area: Bounds<Pixels>, (), window, _| {
            let middle = area.origin.y + area.size.height / 2.;
            let at = |x: f32, y: f32| point(area.origin.x + px(x), middle + px(y));
            let mut path = PathBuilder::stroke(px(1.5));
            if dashed {
                path = path.dash_array(&[px(3.), px(3.)]);
            }
            path.move_to(at(1., 0.));
            path.line_to(at(16., 0.));
            if let Ok(path) = path.build() {
                window.paint_path(path, ink);
            }
            arrow_head(window, at(21., 0.), [1., 0.], 6., ink);
        },
    )
    .w(px(22.))
    .h(px(12.))
    .flex_none()
    .into_any_element()
}

/// O losango da tag, para a legenda.
pub(super) fn diamond_sample(ink: Hsla) -> AnyElement {
    canvas(
        |_, _, _| (),
        move |area: Bounds<Pixels>, (), window, _| {
            let center = area.center();
            let r = area.size.width / 2.;
            let mut path = PathBuilder::fill();
            path.add_polygon(
                &[
                    point(center.x, center.y - r),
                    point(center.x + r, center.y),
                    point(center.x, center.y + r),
                    point(center.x - r, center.y),
                ],
                true,
            );
            if let Ok(path) = path.build() {
                window.paint_path(path, ink);
            }
        },
    )
    .size(px(12.))
    .flex_none()
    .into_any_element()
}

/// Ponta de seta cheia em `tip`, apontando para `direction` (unitária).
pub(super) fn arrow_head(
    window: &mut Window,
    tip: Point<Pixels>,
    direction: [f32; 2],
    length: f32,
    ink: Hsla,
) {
    let [ux, uy] = direction;
    let back = |side: f32| {
        point(
            tip.x - px(ux * length - side * uy * length * 0.5),
            tip.y - px(uy * length + side * ux * length * 0.5),
        )
    };
    let mut path = PathBuilder::fill();
    path.add_polygon(&[tip, back(1.), back(-1.)], true);
    if let Ok(path) = path.build() {
        window.paint_path(path, ink);
    }
}

/// Deste número de ligações para cima a nota é desenhada maior e mais clara.
pub(super) const HUB_DEGREE: usize = 3;

/// A cor de uma nota: a folha entre o cinza do texto e o fundo, o centro
/// entre o cinza e o texto secundário.
pub(super) fn note_ink(theme: &gpui_kit::component::Theme, hub: bool) -> Hsla {
    if hub {
        blend(theme.secondary_foreground, theme.muted_foreground, 0.5)
    } else {
        blend(theme.muted_foreground, theme.background, 0.73)
    }
}

/// Cores do bitmap, tiradas do tema.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Paint {
    edge: Color,
    note: Color,
    /// O nó com muitas ligações, mais claro.
    hub: Color,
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
    let line = camera.zoom.sqrt().clamp(0.6, 2.) * scale;
    // As tarefas, cartões e curvas, são pintadas por cima, a cada quadro.
    for edge in data
        .edges
        .iter()
        .filter(|edge| edge.style == EdgeStyle::Link)
    {
        let (Some(&a), Some(&b)) = (points.get(edge.from as usize), points.get(edge.to as usize))
        else {
            continue;
        };
        if !inside((a.0.min(b.0), a.1.min(b.1)), (a.0.max(b.0), a.1.max(b.1))) {
            continue;
        }
        raster.line(a, b, line, paint.edge, None);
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
        let fade = |color: Color| if node.faded { dim(color) } else { color };
        // Nas notas, quem não tem grupo fica com a cor do seu tipo.
        let grouped = slots
            .get(node.group as usize)
            .map(|&slot| paint.groups[slot]);
        let own = if data.degree(i) >= HUB_DEGREE {
            paint.hub
        } else {
            paint.note
        };
        // O fantasma e a tag ganham o contorno e o losango por cima.
        let fill = match node.kind {
            NodeKind::Note => fade(grouped.unwrap_or(own)),
            NodeKind::Ghost => paint.background,
            NodeKind::Tag | NodeKind::Task { .. } => continue,
        };
        raster.disc(center, radius, fill, None);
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
            // O modo pode ter mudado: a busca diz o que procura.
            let search = t(match self.mode {
                Mode::Notes => "graph.search.notes",
                Mode::Tasks => "graph.search.tasks",
            });
            self.text
                .update(cx, |input, cx| input.set_placeholder(search, window, cx));
            self.rebuild(cx);
        }
        let size = self.size();
        if size[0] < 1. || size[1] < 1. {
            return;
        }
        if self.follow && self.drag.is_none() {
            // Os cartões passam do centro: cabem por inteiro.
            let room = match self.mode {
                Mode::Notes => size,
                Mode::Tasks => [0, 1].map(|axis| size[axis] - 2. * HALF_CARD[axis]),
            };
            self.camera = Camera::fit(&self.positions, room);
        }
        let theme = cx.theme();
        let paint = Paint {
            edge: color(theme.input, 1.),
            // Mais escuro que o texto, para as folhas não pesarem.
            note: color(note_ink(theme, false), 1.),
            hub: color(note_ink(theme, true), 1.),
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
            pinned: self.pinned.clone(),
            ink: Ink {
                accent: theme.ring,
                danger: theme.danger,
                foreground: theme.foreground,
                secondary: theme.secondary_foreground,
                muted: theme.muted_foreground,
                background: theme.background,
            },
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
