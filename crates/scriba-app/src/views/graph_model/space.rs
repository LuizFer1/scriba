//! O espaço da tela do grafo: câmera, acerto, rótulos e posições salvas.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::cards::{card_curve, curve_point, in_card};
use super::{EdgeStyle, GraphData};

/// Pan e zoom: `center` é o ponto do layout no meio da área.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub center: [f32; 2],
    pub zoom: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            center: [0., 0.],
            zoom: 1.,
        }
    }
}

pub const MIN_ZOOM: f32 = 0.02;
pub const MAX_ZOOM: f32 = 4.;

impl Camera {
    /// Ponto do layout para pixels dentro de uma área de tamanho `size`.
    pub fn to_screen(self, point: [f32; 2], size: [f32; 2]) -> [f32; 2] {
        [
            (point[0] - self.center[0]) * self.zoom + size[0] / 2.,
            (point[1] - self.center[1]) * self.zoom + size[1] / 2.,
        ]
    }

    pub fn to_world(self, screen: [f32; 2], size: [f32; 2]) -> [f32; 2] {
        [
            (screen[0] - size[0] / 2.) / self.zoom + self.center[0],
            (screen[1] - size[1] / 2.) / self.zoom + self.center[1],
        ]
    }

    /// Arrasta a imagem `delta` pixels.
    pub fn pan(&mut self, delta: [f32; 2]) {
        self.center[0] -= delta[0] / self.zoom;
        self.center[1] -= delta[1] / self.zoom;
    }

    /// Aproxima mantendo parado o que está sob `at`.
    pub fn zoom_at(&mut self, factor: f32, at: [f32; 2], size: [f32; 2]) {
        let fixed = self.to_world(at, size);
        self.zoom = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        let moved = self.to_world(at, size);
        self.center[0] += fixed[0] - moved[0];
        self.center[1] += fixed[1] - moved[1];
    }

    /// Enquadra todos os pontos, sem ampliar além de 100%.
    pub fn fit(points: &[[f32; 2]], size: [f32; 2]) -> Self {
        let mut low = [f32::MAX; 2];
        let mut high = [f32::MIN; 2];
        for point in points {
            for axis in 0..2 {
                low[axis] = low[axis].min(point[axis]);
                high[axis] = high[axis].max(point[axis]);
            }
        }
        if points.is_empty() {
            return Self::default();
        }
        let margin = 80.;
        let zoom =
            [0, 1].map(|axis| (size[axis] - margin).max(50.) / (high[axis] - low[axis]).max(1.));
        Self {
            center: [(low[0] + high[0]) / 2., (low[1] + high[1]) / 2.],
            zoom: zoom[0].min(zoom[1]).clamp(MIN_ZOOM, 1.),
        }
    }
}

/// O nó mais perto de `world`, se ele está sobre o ponto (com `slack` de folga).
pub fn hit(data: &GraphData, positions: &[[f32; 2]], world: [f32; 2], slack: f32) -> Option<usize> {
    positions
        .iter()
        .take(data.nodes.len())
        .enumerate()
        .filter_map(|(i, p)| {
            let distance = (p[0] - world[0]).hypot(p[1] - world[1]);
            let over = if data.is_card(i) {
                in_card(*p, world, slack)
            } else {
                distance <= data.radius(i) + slack
            };
            over.then_some((i, distance))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// A aresta de dependência que passa a menos de `slack` de `world`.
pub fn edge_hit(
    data: &GraphData,
    positions: &[[f32; 2]],
    world: [f32; 2],
    slack: f32,
) -> Option<usize> {
    data.edges
        .iter()
        .enumerate()
        .filter(|(_, edge)| edge.style == EdgeStyle::Depends)
        .filter_map(|(i, edge)| {
            let a = positions.get(edge.from as usize)?;
            let b = positions.get(edge.to as usize)?;
            // A curva desenhada, em pedaços retos.
            let curve = card_curve(*a, *b, edge.cycle);
            let points: Vec<[f32; 2]> = (0..=SEGMENTS)
                .map(|step| curve_point(&curve, step as f32 / SEGMENTS as f32))
                .collect();
            let distance = points
                .windows(2)
                .map(|pair| to_segment(world, pair[0], pair[1]))
                .fold(f32::MAX, f32::min);
            (distance <= slack).then_some((i, distance))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// Em quantos pedaços retos a curva de uma dependência é testada.
const SEGMENTS: usize = 16;

/// Distância de `world` ao segmento de `a` a `b`.
fn to_segment(world: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let along = [b[0] - a[0], b[1] - a[1]];
    let length = along[0] * along[0] + along[1] * along[1];
    let at =
        ((world[0] - a[0]) * along[0] + (world[1] - a[1]) * along[1]) / length.max(f32::EPSILON);
    let at = at.clamp(0., 1.);
    (a[0] + along[0] * at - world[0]).hypot(a[1] + along[1] * at - world[1])
}

/// Deste zoom para cima os rótulos valem para quase todos os nós.
const LABEL_ZOOM: f32 = 0.8;
/// Teto de rótulos de perto: a colisão já esconde o excesso.
const LABEL_LIMIT: usize = 250;

/// Quantos nós, por grau, concorrem a um rótulo neste zoom: poucos de longe,
/// mais ao aproximar.
pub fn label_budget(zoom: f32) -> usize {
    if zoom >= LABEL_ZOOM {
        LABEL_LIMIT
    } else {
        4 + (36. * (zoom / LABEL_ZOOM).max(0.)) as usize
    }
}

/// Posição guardada de um nó.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Saved {
    pub x: f32,
    pub y: f32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pinned: bool,
}

/// O conteúdo de `.scriba/graph/*.json`. Um mapa ordenado: o arquivo só muda
/// quando uma posição muda.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Positions {
    /// Ver [`POSITIONS_VERSION`].
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub nodes: BTreeMap<String, Saved>,
}

/// Muda quando as posições guardadas deixam de servir: o desenho anterior à
/// versão 2 não conhecia as ligações por propriedade e podia estar incompleto.
const POSITIONS_VERSION: u32 = 2;

impl Default for Positions {
    fn default() -> Self {
        Self {
            version: POSITIONS_VERSION,
            nodes: BTreeMap::new(),
        }
    }
}

impl Positions {
    /// Um arquivo ilegível vale como vazio: é só um cache.
    pub fn parse(text: &str) -> Self {
        let mut positions: Self = serde_json::from_str(text).unwrap_or_default();
        // De um desenho antigo só valem os pontos presos.
        if positions.version < POSITIONS_VERSION {
            positions.nodes.retain(|_, saved| saved.pinned);
            positions.version = POSITIONS_VERSION;
        }
        positions
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
}

/// Onde mostrar cada rótulo, quando há colisão. De cada um vêm as caixas
/// (`[esquerda, topo, largura, altura]`) que ele aceita, em ordem de
/// preferência; os rótulos vêm em ordem de prioridade. Devolve a primeira
/// caixa que não cobre nenhuma das já aceitas nem um dos `obstacles`, ou
/// `None` para escondê-lo. Os `forced` primeiros aparecem sempre: sem lugar
/// livre, ficam na primeira caixa.
pub fn place_labels(
    candidates: &[[[f32; 4]; 4]],
    obstacles: &[[f32; 4]],
    forced: usize,
) -> Vec<Option<usize>> {
    let overlap = |[x, y, width, height]: [f32; 4], [kx, ky, kw, kh]: [f32; 4]| {
        x < kx + kw && kx < x + width && y < ky + kh && ky < y + height
    };
    let mut kept: Vec<[f32; 4]> = Vec::with_capacity(candidates.len());
    candidates
        .iter()
        .enumerate()
        .map(|(order, boxes)| {
            let free =
                |&b: &[f32; 4]| !kept.iter().chain(obstacles).any(|&other| overlap(b, other));
            let at = boxes
                .iter()
                .position(free)
                .or((order < forced).then_some(0));
            if let Some(at) = at {
                kept.push(boxes[at]);
            }
            at
        })
        .collect()
}
