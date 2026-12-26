//! O grafo de tarefas em cartões: o arranjo em colunas, a curva de cada
//! aresta e o acerto num cartão.

use scriba_shell::theme::metrics::{GRAPH_CARD, GRAPH_COLUMN, GRAPH_ROW};

use super::{EdgeStyle, GraphData, NodeKind};

/// Metade do cartão, nas unidades do layout (pixels a 100%).
pub const HALF_CARD: [f32; 2] = [GRAPH_CARD[0] / 2., GRAPH_CARD[1] / 2.];
/// Quantos cartões soltos (sem ligação) por linha, embaixo do resto.
const LOOSE_PER_ROW: usize = 4;
/// Quanto as duas setas de um ciclo se afastam do meio do cartão.
const CYCLE_LANE: f32 = 12.;
/// Voltas da ordenação das linhas pela média dos vizinhos.
const SWEEPS: usize = 4;

/// Se `world` cai no cartão centrado em `center`, com `slack` de folga.
pub fn in_card(center: [f32; 2], world: [f32; 2], slack: f32) -> bool {
    (0..2).all(|axis| (world[axis] - center[axis]).abs() <= HALF_CARD[axis] + slack)
}

/// A curva de `a` até `b` (centros): de lado a lado quando os cartões estão
/// na mesma linha, de baixo de um para cima do outro na mesma coluna, e de
/// baixo (ou de cima) para o lado do outro no resto. Num ciclo, as duas
/// direções correm afastadas, para não se cobrirem. Devolve início, dois
/// controles e a ponta.
pub fn card_curve(a: [f32; 2], b: [f32; 2], cycle: bool) -> [[f32; 2]; 4] {
    let [hw, hh] = HALF_CARD;
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let side = dx.signum();
    let down = dy.signum();
    if dy.abs() < hh {
        let lane = if cycle { -side * CYCLE_LANE } else { 0. };
        let start = [a[0] + side * hw, a[1] + lane];
        let end = [b[0] - side * hw, b[1] + lane];
        return [start, start, end, end];
    }
    if dx.abs() < 2. * hw {
        let lane = if cycle { down * CYCLE_LANE } else { 0. };
        let start = [a[0] + lane, a[1] + down * hh];
        let end = [b[0] + lane, b[1] - down * hh];
        let middle = (start[1] + end[1]) / 2.;
        return [start, [start[0], middle], [end[0], middle], end];
    }
    let start = [a[0], a[1] + down * hh];
    let end = [b[0] - side * hw, b[1]];
    let bend = [start[0], start[1] + (end[1] - start[1]) * 0.9];
    let reach = [end[0] + (start[0] - end[0]) * 0.4, end[1]];
    [start, bend, reach, end]
}

/// O primeiro lugar, de `spot` para baixo, onde um cartão não cobre nenhum
/// dos de `taken`.
pub fn free_spot(mut spot: [f32; 2], taken: &[[f32; 2]]) -> [f32; 2] {
    let covers = |spot: [f32; 2]| {
        taken
            .iter()
            .any(|other| (0..2).all(|axis| (spot[axis] - other[axis]).abs() < 2. * HALF_CARD[axis]))
    };
    for _ in 0..taken.len() {
        if !covers(spot) {
            break;
        }
        spot[1] += GRAPH_ROW;
    }
    spot
}

/// Um ponto da curva, com `t` de 0 a 1.
pub fn curve_point(curve: &[[f32; 2]; 4], t: f32) -> [f32; 2] {
    let u = 1. - t;
    let weights = [u * u * u, 3. * u * u * t, 3. * u * t * t, t * t * t];
    [0, 1].map(|axis| (0..4).map(|i| weights[i] * curve[i][axis]).sum())
}

/// Posição inicial de cada cartão: quem precisa ser feito antes fica à
/// esquerda de quem depende dele, e a subtarefa à direita da mãe. Cada grupo
/// ligado ocupa uma faixa; os cartões soltos vão embaixo, em linhas.
pub fn layered(data: &GraphData) -> Vec<[f32; 2]> {
    let n = data.nodes.len();
    let column = columns(data);
    let mut positions = vec![[0.; 2]; n];
    let mut seen = vec![false; n];
    let mut top = 0.;
    let mut loose = Vec::new();
    for start in 0..n {
        if seen[start] {
            continue;
        }
        seen[start] = true;
        if data.degree(start) == 0 {
            loose.push(start);
            continue;
        }
        // O grupo ligado, na ordem em que é encontrado.
        let mut group = vec![start];
        let mut next = 0;
        while let Some(&node) = group.get(next) {
            next += 1;
            for &other in &data.adjacency[node] {
                if !std::mem::replace(&mut seen[other as usize], true) {
                    group.push(other as usize);
                }
            }
        }
        // A subtarefa fica abaixo da mãe, para a seta descer até ela.
        let mut row = vec![0usize; n];
        let mut tallest = 0;
        for nodes in ordered_rows(data, &group, &column) {
            let mut free = 0;
            for node in nodes {
                let below = data
                    .edges
                    .iter()
                    .filter(|edge| edge.style == EdgeStyle::Subtask && edge.to as usize == node)
                    .map(|edge| edge.from as usize)
                    .filter(|&parent| column[parent] < column[node])
                    .map(|parent| row[parent] + 1)
                    .max()
                    .unwrap_or(0);
                row[node] = free.max(below);
                free = row[node] + 1;
                tallest = tallest.max(free);
                positions[node] = [
                    column[node] as f32 * GRAPH_COLUMN,
                    top + row[node] as f32 * GRAPH_ROW,
                ];
            }
        }
        top += (tallest as f32 + 0.5) * GRAPH_ROW;
    }
    for (i, node) in loose.into_iter().enumerate() {
        let (row, col) = (i / LOOSE_PER_ROW, i % LOOSE_PER_ROW);
        positions[node] = [col as f32 * GRAPH_COLUMN, top + row as f32 * GRAPH_ROW];
    }
    positions
}

/// A coluna de cada cartão. Num ciclo vale só a direção do menor índice para
/// o maior, que basta para pôr os dois lado a lado sem empurrar para sempre.
fn columns(data: &GraphData) -> Vec<usize> {
    let n = data.nodes.len();
    // `(antes, depois, dependência)`: a coluna de `depois` passa a de `antes`.
    let order: Vec<(usize, usize, bool)> = data
        .edges
        .iter()
        .filter(|edge| !edge.cycle || edge.from < edge.to)
        .map(|edge| {
            let (from, to) = (edge.from as usize, edge.to as usize);
            let depends = edge.style == EdgeStyle::Depends;
            match depends && !edge.cycle {
                true => (to, from, true),
                false => (from, to, depends),
            }
        })
        .collect();
    let mut column = vec![0usize; n];
    let push = |column: &mut Vec<usize>| {
        for _ in 0..n.min(64) {
            let mut moved = false;
            for &(before, after, _) in &order {
                if column[after] <= column[before] {
                    column[after] = column[before] + 1;
                    moved = true;
                }
            }
            if !moved {
                break;
            }
        }
    };
    push(&mut column);
    // Quem não espera ninguém vai para junto de quem depende dele; as
    // subtarefas o seguem.
    let waits: Vec<bool> = (0..n)
        .map(|node| order.iter().any(|&(_, after, _)| after == node))
        .collect();
    for node in (0..n).filter(|&node| !waits[node]) {
        let nearest = order
            .iter()
            .filter(|&&(before, _, depends)| before == node && depends)
            .map(|&(_, after, _)| column[after])
            .min();
        if let Some(nearest) = nearest {
            column[node] = nearest.saturating_sub(1);
        }
    }
    push(&mut column);
    column
}

/// Os cartões de um grupo por coluna, cada coluna ordenada pela linha média
/// dos vizinhos nas colunas ao lado, para as setas cruzarem menos.
fn ordered_rows(data: &GraphData, group: &[usize], column: &[usize]) -> Vec<Vec<usize>> {
    let width = group.iter().map(|&node| column[node]).max().unwrap_or(0) + 1;
    let mut rows: Vec<Vec<usize>> = vec![Vec::new(); width];
    for &node in group {
        rows[column[node]].push(node);
    }
    let mut row_of = vec![0.; data.nodes.len()];
    let place = |rows: &Vec<Vec<usize>>, row_of: &mut Vec<f32>| {
        for nodes in rows {
            for (row, &node) in nodes.iter().enumerate() {
                row_of[node] = row as f32;
            }
        }
    };
    place(&rows, &mut row_of);
    for sweep in 0..SWEEPS {
        let forward = sweep % 2 == 0;
        for col in 0..width {
            let col = if forward { col } else { width - 1 - col };
            let side = if forward {
                col.checked_sub(1)
            } else {
                Some(col + 1)
            };
            let Some(side) = side.filter(|&side| side < width) else {
                continue;
            };
            let mean = |node: usize| {
                let near: Vec<f32> = data.adjacency[node]
                    .iter()
                    .map(|&other| other as usize)
                    .filter(|&other| column[other] == side)
                    .map(|other| row_of[other])
                    .collect();
                if near.is_empty() {
                    row_of[node]
                } else {
                    near.iter().sum::<f32>() / near.len() as f32
                }
            };
            let mut keyed: Vec<(f32, usize)> =
                rows[col].iter().map(|&node| (mean(node), node)).collect();
            keyed.sort_by(|a, b| a.0.total_cmp(&b.0));
            rows[col] = keyed.into_iter().map(|(_, node)| node).collect();
            place(&rows, &mut row_of);
        }
    }
    rows
}

impl GraphData {
    /// O nó é desenhado como cartão (uma tarefa).
    pub fn is_card(&self, node: usize) -> bool {
        self.nodes
            .get(node)
            .is_some_and(|node| matches!(node.kind, NodeKind::Task { .. }))
    }
}
