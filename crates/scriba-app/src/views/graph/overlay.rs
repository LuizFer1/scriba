//! O que é pintado por cima do bitmap a cada quadro.

use super::*;

/// O que é pintado a cada quadro: a imagem pronta e, por cima, rótulos,
/// destaques e a ligação em andamento.
pub(super) struct Overlay {
    pub(super) data: Arc<GraphData>,
    pub(super) positions: Arc<Vec<Spot>>,
    pub(super) camera: Camera,
    pub(super) drawn: Option<Drawn>,
    pub(super) hover: Option<usize>,
    pub(super) active: Option<usize>,
    pub(super) link: Option<(usize, [f32; 2])>,
    pub(super) preview: Option<(usize, LinkPreview)>,
    pub(super) danger: Hsla,
    pub(super) pinned: Vec<bool>,
    pub(super) primary: Hsla,
    pub(super) foreground: Hsla,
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
        // Os vizinhos só acendem sob o ponteiro: acesos o tempo todo pela
        // nota ativa, escondem o resto.
        let focus = self.hover;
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
        let dot = |window: &mut Window, center: [f32; 2], r: f32, ink: Hsla, edge: Hsla| {
            let bounds = Bounds::new(
                place([center[0] - r, center[1] - r]),
                gpui_kit::size(px(2. * r), px(2. * r)),
            );
            window.paint_quad(quad(
                bounds,
                Corners::all(px(r)),
                ink,
                Edges::all(px(1.)),
                edge,
                BorderStyle::default(),
            ));
        };
        // A nota em foco é cheia, na cor de destaque.
        if let Some(active) = self.active
            && let Some(center) = on(active)
        {
            dot(
                window,
                center,
                radius(active) + 1.,
                self.primary,
                self.primary,
            );
        }
        // A forma diz o tipo: a tarefa é um cartão (vermelho num ciclo) e a
        // etiqueta, um losango. Notas e fantasmas seguem círculos.
        for (node, info) in self.data.nodes.iter().enumerate() {
            let Some(center) = on(node) else { continue };
            if center[0] < -20.
                || center[1] < -20.
                || center[0] > size[0] + 20.
                || center[1] > size[1] + 20.
            {
                continue;
            }
            let reach = radius(node) + 3.;
            match info.kind {
                NodeKind::Task { cycle, done, .. } => {
                    let ink = if cycle {
                        self.danger
                    } else if done {
                        self.muted.opacity(0.4)
                    } else {
                        self.muted
                    };
                    window.paint_quad(quad(
                        Bounds::new(
                            place([center[0] - reach, center[1] - reach]),
                            gpui_kit::size(px(2. * reach), px(2. * reach)),
                        ),
                        Corners::all(px(4.)),
                        transparent_black(),
                        Edges::all(px(if cycle { 1.5 } else { 1. })),
                        ink,
                        BorderStyle::default(),
                    ));
                }
                NodeKind::Tag => {
                    let mut path = PathBuilder::stroke(px(1.));
                    let r = reach + 1.;
                    path.move_to(place([center[0], center[1] - r]));
                    path.line_to(place([center[0] + r, center[1]]));
                    path.line_to(place([center[0], center[1] + r]));
                    path.line_to(place([center[0] - r, center[1]]));
                    path.close();
                    if let Ok(path) = path.build() {
                        window.paint_path(path, self.muted);
                    }
                }
                _ => {}
            }
        }
        // Os presos levam um ponto no alto, à direita.
        for node in (0..self.pinned.len()).filter(|&node| self.pinned[node]) {
            if let Some(center) = on(node) {
                let r = radius(node);
                let at = [center[0] + r * 0.75, center[1] - r * 0.75];
                dot(
                    window,
                    at,
                    (r * 0.45).clamp(2.5, 5.),
                    self.foreground,
                    self.background,
                );
            }
        }
        if let Some((node, at)) = self.link
            && let Some(from) = on(node)
        {
            let ink = |preview: LinkPreview| match preview {
                LinkPreview::Valid => self.primary,
                LinkPreview::Cycle => self.danger,
                LinkPreview::Present | LinkPreview::Invalid => self.muted,
            };
            let tone = self
                .preview
                .map_or(self.primary, |(_, preview)| ink(preview));
            stroke(window, from, at, tone);
            ring(window, node, self.primary, 2.);
            if let Some((target, preview)) = self.preview {
                ring(window, target, ink(preview), 3.);
            }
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
        let near_enough = self.camera.zoom >= LABEL_ZOOM;
        let mut rest: Vec<usize> = (0..self.data.nodes.len())
            // De longe, um nó solto não diz nada.
            .filter(|&node| near_enough || self.data.degree(node) > 0)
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
            // Sob o ponteiro vai o título inteiro e, numa tarefa, a nota dela.
            let hovered = self.hover == Some(node);
            let mut text: String = if hovered {
                info.label.clone()
            } else {
                info.label.chars().take(28).collect()
            };
            if !hovered && info.label.chars().count() > 28 {
                text.push('…');
            }
            if hovered
                && matches!(info.kind, NodeKind::Task { .. })
                && let Some(note) = self.data.groups.get(info.group as usize)
            {
                text.push_str(" · ");
                text.push_str(note_label(note));
            }
            if text.is_empty() {
                continue;
            }
            let done = matches!(info.kind, NodeKind::Task { done: true, .. });
            let ink = if order < important {
                self.foreground
            } else if done || info.faded || info.kind == NodeKind::Ghost {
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
            // Embaixo do nó e, se ocupado, em cima. Com uma folga dos lados,
            // para dois nomes não se emendarem.
            let left = center[0] - width / 2. - 2.;
            let around = radius(node) + 3.;
            boxes.push(
                [center[1] + around, center[1] - around - 14.]
                    .map(|top| [left, top, width + 4., 14.]),
            );
            lines.push(line);
        }
        for ((line, boxes), chosen) in lines.iter().zip(&boxes).zip(place_labels(&boxes)) {
            let Some([x, y, width, height]) = chosen.map(|at| boxes[at]) else {
                continue;
            };
            // Um fundo, para as arestas não riscarem o texto.
            window.paint_quad(quad(
                Bounds::new(place([x, y]), gpui_kit::size(px(width), px(height))),
                Corners::all(px(3.)),
                self.background.opacity(0.8),
                Edges::default(),
                transparent_black(),
                BorderStyle::default(),
            ));
            let _ = line.paint(
                place([x + 2., y]),
                px(14.),
                TextAlign::Left,
                None,
                window,
                cx,
            );
        }
    }
}
