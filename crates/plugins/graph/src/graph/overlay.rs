//! O que é pintado por cima do bitmap a cada quadro.

use super::*;
use scriba_shell::theme::metrics::GRAPH_LABEL_LINE;

/// O que é pintado a cada quadro: a imagem pronta e, por cima, rótulos,
/// destaques, as curvas das tarefas e a ligação em andamento.
pub(super) struct Overlay {
    pub(super) data: Arc<GraphData>,
    pub(super) positions: Arc<Vec<Spot>>,
    pub(super) camera: Camera,
    pub(super) drawn: Option<Drawn>,
    pub(super) hover: Option<usize>,
    pub(super) active: Option<usize>,
    pub(super) link: Option<(usize, [f32; 2])>,
    pub(super) preview: Option<(usize, LinkPreview)>,
    pub(super) pinned: Vec<bool>,
    pub(super) ink: Ink,
}

/// As cores do tema que a pintura usa.
#[derive(Clone, Copy)]
pub(super) struct Ink {
    pub(super) accent: Hsla,
    pub(super) danger: Hsla,
    pub(super) foreground: Hsla,
    pub(super) secondary: Hsla,
    pub(super) muted: Hsla,
    pub(super) background: Hsla,
}

impl Overlay {
    pub(super) fn paint(&self, area: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let size = [f32::from(area.size.width), f32::from(area.size.height)];
        let place = |screen: [f32; 2]| area.origin + point(px(screen[0]), px(screen[1]));
        let on = |node: usize| {
            self.positions
                .get(node)
                .map(|&p| self.camera.to_screen(p, size))
        };
        let ink = self.ink;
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
        let stroke = |window: &mut Window, a: [f32; 2], b: [f32; 2], color: Hsla, width: f32| {
            let mut path = PathBuilder::stroke(px(width));
            path.move_to(place(a));
            path.line_to(place(b));
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        };
        let radius = |node: usize| (self.data.radius(node) * self.camera.zoom).max(1.5);
        let circle =
            |window: &mut Window, center: [f32; 2], r: f32, fill: Hsla, edge: Hsla, width: f32| {
                window.paint_quad(quad(
                    Bounds::new(
                        place([center[0] - r, center[1] - r]),
                        gpui_kit::size(px(2. * r), px(2. * r)),
                    ),
                    Corners::all(px(r)),
                    fill,
                    Edges::all(px(width)),
                    edge,
                    BorderStyle::default(),
                ));
            };
        // De borda a borda, sem riscar os nós.
        let edge = |window: &mut Window, from: usize, to: usize, color: Hsla, width: f32| {
            let (Some(a), Some(b)) = (on(from), on(to)) else {
                return;
            };
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let length = dx.hypot(dy);
            let (start, end) = (radius(from), radius(to));
            if length > start + end {
                let (ux, uy) = (dx / length, dy / length);
                let from = [a[0] + ux * start, a[1] + uy * start];
                stroke(
                    window,
                    from,
                    [b[0] - ux * end, b[1] - uy * end],
                    color,
                    width,
                );
            }
        };
        self.paint_task_edges(size, &place, window);
        let visible = |center: [f32; 2], reach: f32| {
            center[0] > -reach
                && center[1] > -reach
                && center[0] < size[0] + reach
                && center[1] < size[1] + reach
        };
        // A forma diz o tipo: a etiqueta é um losango e o destino que não
        // existe, um círculo tracejado. O bitmap já tem as notas.
        for (node, info) in self.data.nodes.iter().enumerate() {
            let Some(center) = on(node).filter(|&center| visible(center, 20.)) else {
                continue;
            };
            let r = radius(node);
            match info.kind {
                NodeKind::Tag => {
                    let r = r + 2.;
                    let mut path = PathBuilder::fill();
                    path.add_polygon(
                        &[
                            place([center[0], center[1] - r]),
                            place([center[0] + r, center[1]]),
                            place([center[0], center[1] + r]),
                            place([center[0] - r, center[1]]),
                        ],
                        true,
                    );
                    if let Ok(path) = path.build() {
                        window.paint_path(path, ink.secondary);
                    }
                }
                NodeKind::Ghost => {
                    let mut path = PathBuilder::stroke(px(1.)).dash_array(&[px(3.), px(3.)]);
                    path.move_to(place([center[0] + r, center[1]]));
                    path.arc_to(
                        point(px(r), px(r)),
                        px(0.),
                        false,
                        true,
                        place([center[0] - r, center[1]]),
                    );
                    path.arc_to(
                        point(px(r), px(r)),
                        px(0.),
                        false,
                        true,
                        place([center[0] + r, center[1]]),
                    );
                    if let Ok(path) = path.build() {
                        window.paint_path(path, ink.muted);
                    }
                }
                _ => {}
            }
        }
        // A nota atual, cheia na cor de foco, com as ligações dela.
        if let Some(active) = self.active
            && let Some(center) = on(active)
        {
            for &next in self.data.adjacency[active].iter().take(300) {
                edge(window, active, next as usize, ink.accent, 1.5);
            }
            let r = radius(active);
            circle(window, center, r, ink.accent, ink.accent, 0.);
        }
        // Sob o ponteiro, o nó ganha um anel e as ligações dele acendem.
        let near: &[u32] = self
            .hover
            .and_then(|node| self.data.adjacency.get(node))
            .map_or(&[], Vec::as_slice);
        if let Some(hover) = self.hover.filter(|&node| !self.data.is_card(node))
            && let Some(center) = on(hover)
        {
            for &next in near.iter().take(300) {
                if Some(next as usize) != self.active {
                    edge(window, hover, next as usize, ink.muted, 1.);
                }
            }
            circle(
                window,
                center,
                radius(hover) + 1.,
                transparent_black(),
                ink.foreground,
                2.,
            );
        }
        // Os presos levam um ponto no alto, à direita.
        for node in (0..self.pinned.len()).filter(|&node| self.pinned[node]) {
            if let Some(center) = on(node) {
                let (at, r) = if self.data.is_card(node) {
                    let [hw, hh] = HALF_CARD.map(|half| half * self.camera.zoom);
                    ([center[0] + hw, center[1] - hh], 4.)
                } else {
                    let r = radius(node);
                    (
                        [center[0] + r * 0.75, center[1] - r * 0.75],
                        (r * 0.45).clamp(2.5, 5.),
                    )
                };
                circle(window, at, r, ink.foreground, ink.background, 1.);
            }
        }
        if let Some((node, at)) = self.link
            && let Some(from) = on(node)
        {
            let tone = match self.preview.map(|(_, preview)| preview) {
                None | Some(LinkPreview::Valid) => ink.accent,
                Some(LinkPreview::Cycle) => ink.danger,
                Some(LinkPreview::Present | LinkPreview::Invalid) => ink.muted,
            };
            stroke(window, from, at, tone, 1.5);
        }
        if self
            .data
            .nodes
            .first()
            .is_some_and(|_| !self.data.is_card(0))
        {
            self.paint_labels(size, &place, near, window, cx);
        }
    }

    /// As curvas das tarefas: cheias para "depende de", tracejadas para a
    /// subtarefa, vermelhas num ciclo, com a ponta em quem vem antes (ou na
    /// filha).
    fn paint_task_edges(
        &self,
        size: [f32; 2],
        place: &dyn Fn([f32; 2]) -> Point<Pixels>,
        window: &mut Window,
    ) {
        let width = (1.5 * self.camera.zoom.sqrt()).clamp(0.75, 2.);
        let head = (8. * self.camera.zoom).clamp(4., 12.);
        for edge in self
            .data
            .edges
            .iter()
            .filter(|edge| edge.style != EdgeStyle::Link)
        {
            let (Some(a), Some(b)) = (
                self.positions.get(edge.from as usize),
                self.positions.get(edge.to as usize),
            ) else {
                continue;
            };
            let [start, first, second, end] =
                card_curve(*a, *b, edge.cycle).map(|world| self.camera.to_screen(world, size));
            let color = if edge.cycle {
                self.ink.danger
            } else {
                self.ink.muted
            };
            // A curva para antes da ponta, que fica cheia.
            let tangent = [end[0] - second[0], end[1] - second[1]];
            let tangent = if tangent[0].hypot(tangent[1]) < 0.5 {
                [end[0] - start[0], end[1] - start[1]]
            } else {
                tangent
            };
            let length = tangent[0].hypot(tangent[1]).max(f32::EPSILON);
            let direction = [tangent[0] / length, tangent[1] / length];
            let stop = [end[0] - direction[0] * head, end[1] - direction[1] * head];
            let mut path = PathBuilder::stroke(px(width));
            if edge.style == EdgeStyle::Subtask {
                path = path.dash_array(&[px(5.), px(5.)]);
            }
            path.move_to(place(start));
            path.cubic_bezier_to(place(stop), place(first), place(second));
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
            draw::arrow_head(window, place(end), direction, head, color);
        }
    }

    fn paint_labels(
        &self,
        size: [f32; 2],
        place: &dyn Fn([f32; 2]) -> Point<Pixels>,
        near: &[u32],
        window: &mut Window,
        cx: &mut App,
    ) {
        let on = |node: usize| {
            self.positions
                .get(node)
                .map(|&p| self.camera.to_screen(p, size))
        };
        let radius = |node: usize| (self.data.radius(node) * self.camera.zoom).max(1.5);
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
        let mut rest: Vec<usize> = (0..self.data.nodes.len())
            .filter(|node| !labelled.contains(node) && visible(node))
            .collect();
        // A ordem também decide as colisões, então vale sempre.
        rest.sort_by_key(|&node| (std::cmp::Reverse(self.data.degree(node)), node));
        rest.truncate(label_budget(self.camera.zoom));
        labelled.append(&mut rest);
        let font = window.text_style().font();
        let (mut lines, mut boxes) = (Vec::new(), Vec::new());
        for (order, node) in labelled.into_iter().enumerate() {
            let (Some(center), Some(info)) = (on(node), self.data.nodes.get(node)) else {
                continue;
            };
            // Sob o ponteiro vai o título inteiro.
            let hovered = self.hover == Some(node);
            let mut text: String = if hovered {
                info.label.clone()
            } else {
                short(&info.label)
            };
            if text.is_empty() {
                continue;
            }
            // O centro de muitas ligações ganha o rótulo maior, em negrito.
            let hub = self.data.degree(node) >= HUB_DEGREE || info.kind == NodeKind::Tag;
            let strong = hub || order < important;
            let color = if strong {
                self.ink.foreground
            } else if info.faded || info.kind == NodeKind::Ghost {
                self.ink.muted.opacity(0.7)
            } else {
                self.ink.muted
            };
            let (text_size, line_height) = if strong {
                (13., GRAPH_LABEL_LINE)
            } else {
                (12., 16.)
            };
            let run = TextRun {
                len: text.len(),
                font: if hub {
                    font.clone().bold()
                } else {
                    font.clone()
                },
                color,
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let line = window.text_system().shape_line(
                std::mem::take(&mut text).into(),
                px(text_size),
                &[run],
                None,
            );
            let width = f32::from(line.width);
            // Embaixo do nó; se ocupado, em cima, à direita ou à esquerda.
            // Com uma folga dos lados, para dois nomes não se emendarem.
            let (left, wide) = (center[0] - width / 2. - 2., width + 4.);
            let around = radius(node) + 3.;
            let middle = center[1] - line_height / 2.;
            boxes.push([
                [left, center[1] + around, wide, line_height],
                [left, center[1] - around - line_height, wide, line_height],
                [center[0] + around, middle, wide, line_height],
                [center[0] - around - wide, middle, wide, line_height],
            ]);
            lines.push((line, line_height));
        }
        // Os nós também ocupam lugar: um nome não cobre o disco do vizinho.
        let discs: Vec<[f32; 4]> = (0..self.data.nodes.len())
            .filter(&visible)
            .filter_map(|node| {
                let (center, reach) = (on(node)?, radius(node));
                Some([center[0] - reach, center[1] - reach, reach * 2., reach * 2.])
            })
            .collect();
        let chosen = place_labels(&boxes, &discs, important);
        for (((line, height), boxes), chosen) in lines.iter().zip(&boxes).zip(chosen) {
            let Some([x, y, width, _]) = chosen.map(|at| boxes[at]) else {
                continue;
            };
            // Um fundo, para as arestas não riscarem o texto.
            window.paint_quad(quad(
                Bounds::new(place([x, y]), gpui_kit::size(px(width), px(*height))),
                Corners::all(px(3.)),
                self.ink.background.opacity(0.8),
                Edges::default(),
                transparent_black(),
                BorderStyle::default(),
            ));
            let _ = line.paint(
                place([x + 2., y]),
                px(*height),
                TextAlign::Left,
                None,
                window,
                cx,
            );
        }
    }
}
