//! Layout de grafo por forças, sem interface (D20, D45).
//!
//! Repulsão entre todos os pontos (aproximada por quadtree de Barnes-Hut),
//! molas nas arestas, uma gravidade fraca que mantém juntos os componentes soltos
//! e, se houver grupos, uma atração ao centro do grupo. A "temperatura" cai a
//! cada passo até o layout assentar. O resultado depende só das entradas e da
//! semente: nenhuma iteração passa por mapas de hash.

#[cfg(test)]
mod tests;

/// Posição de um ponto no plano do layout.
pub type Point = [f32; 2];

const EMPTY: u32 = u32::MAX;
/// Abaixo desta largura o quadtree para de dividir (pontos quase coincidentes).
const MAX_DEPTH: u32 = 24;
const THETA: f32 = 0.9;
const VELOCITY_KEEP: f32 = 0.6;
const ALPHA_MIN: f32 = 0.001;
/// Leva `alpha` de 1 a `ALPHA_MIN` em cerca de 300 passos.
const ALPHA_DECAY: f32 = 0.0228;
/// Ângulo áureo, em radianos: espalha os pontos sem posição inicial.
const GOLDEN_ANGLE: f32 = 2.399_963;
/// Um ponto sem ligações não tem mola que o segure: a gravidade o puxa com
/// esta força a mais, para ele ficar logo fora dos ligados, não na borda.
const LOOSE_PULL: f32 = 1.8;

#[derive(Clone, Copy, Debug)]
pub struct Params {
    pub seed: u64,
    /// Força de afastamento entre dois pontos.
    pub repulsion: f32,
    /// Comprimento de repouso de uma aresta.
    pub link_distance: f32,
    /// Puxão fraco para a origem.
    pub gravity: f32,
    /// Puxão para o centro do grupo do ponto.
    pub group_strength: f32,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            seed: 0x5C71_BA11,
            repulsion: 120.,
            link_distance: 50.,
            gravity: 0.05,
            group_strength: 0.15,
        }
    }
}

/// Célula do quadtree: um quadrado com o centro de massa do que contém.
#[derive(Clone, Copy)]
struct Cell {
    center: Point,
    half: f32,
    mass: f32,
    sum: Point,
    /// Primeiro de quatro filhos consecutivos, ou `EMPTY`.
    children: u32,
    /// Ponto guardado numa folha, ou `EMPTY`.
    body: u32,
}

impl Cell {
    fn new(center: Point, half: f32) -> Self {
        Self {
            center,
            half,
            mass: 0.,
            sum: [0., 0.],
            children: EMPTY,
            body: EMPTY,
        }
    }

    fn quadrant(&self, point: Point) -> u32 {
        u32::from(point[0] >= self.center[0]) | (u32::from(point[1] >= self.center[1]) << 1)
    }
}

pub struct Layout {
    positions: Vec<Point>,
    velocities: Vec<Point>,
    pinned: Vec<bool>,
    edges: Vec<(u32, u32)>,
    degree: Vec<u32>,
    /// Grupo de cada ponto; vazio quando não há grupos.
    groups: Vec<u32>,
    alpha: f32,
    params: Params,
    cells: Vec<Cell>,
    stack: Vec<u32>,
}

/// SplitMix64: gerador pequeno e determinístico.
fn random(state: &mut u64) -> f32 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((z ^ (z >> 31)) >> 40) as f32 / (1u64 << 24) as f32
}

impl Layout {
    /// `initial[i]` é a posição guardada do ponto `i`, se houver. Arestas fora do
    /// intervalo e laços são ignorados. `groups` pode ficar vazio.
    pub fn new(
        count: usize,
        edges: &[(usize, usize)],
        groups: &[u32],
        initial: &[Option<Point>],
        params: Params,
    ) -> Self {
        let edges: Vec<(u32, u32)> = edges
            .iter()
            .filter(|&&(from, to)| from < count && to < count && from != to)
            .map(|&(from, to)| (from as u32, to as u32))
            .collect();
        let mut degree = vec![0u32; count];
        for &(from, to) in &edges {
            degree[from as usize] += 1;
            degree[to as usize] += 1;
        }
        let known: Vec<Option<Point>> = (0..count)
            .map(|i| {
                initial
                    .get(i)
                    .copied()
                    .flatten()
                    .filter(|p| p[0].is_finite() && p[1].is_finite())
            })
            .collect();
        let placed = known.iter().filter(|p| p.is_some()).count();

        // Um ponto novo ligado a pontos já posicionados nasce perto deles.
        let mut near = vec![([0.0f32; 2], 0u32); count];
        for &(from, to) in &edges {
            for (a, b) in [(from, to), (to, from)] {
                if let Some(p) = known[b as usize] {
                    let entry = &mut near[a as usize];
                    entry.0[0] += p[0];
                    entry.0[1] += p[1];
                    entry.1 += 1;
                }
            }
        }
        let mut state = params.seed;
        let turn = random(&mut state) * std::f32::consts::TAU;
        let positions: Vec<Point> = (0..count)
            .map(|i| {
                let jitter = [random(&mut state) - 0.5, random(&mut state) - 0.5];
                if let Some(p) = known[i] {
                    return p;
                }
                let (sum, n) = near[i];
                if n > 0 {
                    return [
                        sum[0] / n as f32 + jitter[0] * params.link_distance,
                        sum[1] / n as f32 + jitter[1] * params.link_distance,
                    ];
                }
                let radius = params.link_distance * 0.5 * (i as f32 + 0.5).sqrt();
                let angle = turn + i as f32 * GOLDEN_ANGLE;
                [
                    radius * angle.cos() + jitter[0],
                    radius * angle.sin() + jitter[1],
                ]
            })
            .collect();
        // Com tudo guardado não há o que fazer; com quase tudo, só um ajuste.
        let alpha = if count < 2 || placed == count {
            0.
        } else if placed * 2 > count {
            0.2
        } else {
            1.
        };
        Self {
            velocities: vec![[0., 0.]; count],
            pinned: vec![false; count],
            positions,
            edges,
            degree,
            groups: if groups.len() == count {
                groups.to_vec()
            } else {
                Vec::new()
            },
            alpha,
            params,
            cells: Vec::new(),
            stack: Vec::new(),
        }
    }

    pub fn len(&self) -> usize {
        self.positions.len()
    }

    pub fn is_empty(&self) -> bool {
        self.positions.is_empty()
    }

    pub fn positions(&self) -> &[Point] {
        &self.positions
    }

    pub fn settled(&self) -> bool {
        self.alpha < ALPHA_MIN
    }

    /// Quanto o layout ainda está quente, de 0 a 1.
    pub fn alpha(&self) -> f32 {
        self.alpha
    }

    /// Impõe o calor; 0 para tudo onde está.
    pub fn set_alpha(&mut self, alpha: f32) {
        self.alpha = alpha.clamp(0., 1.);
    }

    pub fn is_pinned(&self, node: usize) -> bool {
        self.pinned.get(node).copied().unwrap_or(false)
    }

    /// Prende o ponto em `position`; ele deixa de ser movido pelas forças.
    pub fn pin(&mut self, node: usize, position: Point) {
        if node < self.len() && position[0].is_finite() && position[1].is_finite() {
            self.positions[node] = position;
            self.velocities[node] = [0., 0.];
            self.pinned[node] = true;
        }
    }

    pub fn unpin(&mut self, node: usize) {
        if let Some(pinned) = self.pinned.get_mut(node) {
            *pinned = false;
        }
    }

    /// Volta a aquecer, por exemplo depois de arrastar um ponto.
    pub fn reheat(&mut self, alpha: f32) {
        if self.len() > 1 {
            self.alpha = self.alpha.max(alpha.clamp(0., 1.));
        }
    }

    /// Um passo. Devolve `false` quando o layout já assentou.
    pub fn step(&mut self) -> bool {
        if self.settled() {
            return false;
        }
        self.alpha -= self.alpha * ALPHA_DECAY;
        self.apply_links();
        self.apply_groups();
        self.apply_repulsion();
        let (alpha, gravity) = (self.alpha, self.params.gravity);
        // Limita o deslocamento para um começo apertado não arremessar pontos.
        let limit = self.params.link_distance;
        for i in 0..self.positions.len() {
            let position = &mut self.positions[i];
            let velocity = &mut self.velocities[i];
            if self.pinned[i] {
                *velocity = [0., 0.];
                continue;
            }
            let pull = if self.degree[i] == 0 { LOOSE_PULL } else { 1. };
            for axis in 0..2 {
                velocity[axis] -= position[axis] * gravity * pull * alpha;
                velocity[axis] = (velocity[axis] * VELOCITY_KEEP).clamp(-limit, limit);
                position[axis] += velocity[axis];
            }
        }
        !self.settled()
    }

    /// Até `steps` passos; devolve `false` quando assentou.
    pub fn run(&mut self, steps: usize) -> bool {
        for _ in 0..steps {
            if !self.step() {
                return false;
            }
        }
        !self.settled()
    }

    fn apply_links(&mut self) {
        for &(from, to) in &self.edges {
            let (from, to) = (from as usize, to as usize);
            let (a, b) = (self.positions[from], self.positions[to]);
            let (va, vb) = (self.velocities[from], self.velocities[to]);
            let mut dx = b[0] + vb[0] - a[0] - va[0];
            let mut dy = b[1] + vb[1] - a[1] - va[1];
            let mut distance = (dx * dx + dy * dy).sqrt();
            if distance < 1e-3 {
                (dx, dy, distance) = (1e-3, 0., 1e-3);
            }
            let (da, db) = (self.degree[from] as f32, self.degree[to] as f32);
            // Quem tem muitas ligações se mexe menos.
            let strength = 1. / da.min(db);
            let force = (distance - self.params.link_distance) / distance * self.alpha * strength;
            let bias = da / (da + db);
            self.velocities[to][0] -= dx * force * bias;
            self.velocities[to][1] -= dy * force * bias;
            self.velocities[from][0] += dx * force * (1. - bias);
            self.velocities[from][1] += dy * force * (1. - bias);
        }
    }

    fn apply_groups(&mut self) {
        let Some(&last) = self.groups.iter().max() else {
            return;
        };
        let mut centers = vec![([0.0f32; 2], 0u32); last as usize + 1];
        for (position, &group) in self.positions.iter().zip(&self.groups) {
            let center = &mut centers[group as usize];
            center.0[0] += position[0];
            center.0[1] += position[1];
            center.1 += 1;
        }
        let strength = self.params.group_strength * self.alpha;
        for ((velocity, position), &group) in self
            .velocities
            .iter_mut()
            .zip(&self.positions)
            .zip(&self.groups)
        {
            let (sum, n) = centers[group as usize];
            for axis in 0..2 {
                velocity[axis] += (sum[axis] / n as f32 - position[axis]) * strength;
            }
        }
    }

    fn build_tree(&mut self) {
        let mut low = [f32::MAX; 2];
        let mut high = [f32::MIN; 2];
        for p in &self.positions {
            for axis in 0..2 {
                low[axis] = low[axis].min(p[axis]);
                high[axis] = high[axis].max(p[axis]);
            }
        }
        let center = [(low[0] + high[0]) / 2., (low[1] + high[1]) / 2.];
        let half = ((high[0] - low[0]).max(high[1] - low[1]) / 2.).max(1.) * 1.01;
        self.cells.clear();
        self.cells.push(Cell::new(center, half));
        for body in 0..self.positions.len() {
            self.insert(body as u32);
        }
        for cell in &mut self.cells {
            if cell.mass > 0. {
                cell.center = [cell.sum[0] / cell.mass, cell.sum[1] / cell.mass];
            }
        }
    }

    fn insert(&mut self, body: u32) {
        let point = self.positions[body as usize];
        let mut index = 0;
        let mut depth = 0;
        loop {
            let cell = &mut self.cells[index];
            let occupied = cell.mass > 0.;
            cell.mass += 1.;
            cell.sum[0] += point[0];
            cell.sum[1] += point[1];
            if cell.children == EMPTY {
                if !occupied {
                    cell.body = body;
                    return;
                }
                // Fundo demais: os pontos ficam somados na mesma folha.
                if depth >= MAX_DEPTH {
                    return;
                }
                self.split(index);
            }
            let cell = &self.cells[index];
            index = (cell.children + cell.quadrant(point)) as usize;
            depth += 1;
        }
    }

    /// Divide uma folha e desce o ponto que ela guardava. Os centros dos filhos
    /// ainda são os geométricos: `build_tree` os troca pelo de massa no fim.
    fn split(&mut self, index: usize) {
        let first = self.cells.len() as u32;
        let (center, half, body) = {
            let cell = &mut self.cells[index];
            cell.children = first;
            (
                cell.center,
                cell.half / 2.,
                std::mem::replace(&mut cell.body, EMPTY),
            )
        };
        for quadrant in 0..4u32 {
            let dx = if quadrant & 1 == 0 { -half } else { half };
            let dy = if quadrant & 2 == 0 { -half } else { half };
            self.cells
                .push(Cell::new([center[0] + dx, center[1] + dy], half));
        }
        let point = self.positions[body as usize];
        let child = (first + self.cells[index].quadrant(point)) as usize;
        let child = &mut self.cells[child];
        child.mass = 1.;
        child.sum = point;
        child.body = body;
    }

    fn apply_repulsion(&mut self) {
        self.build_tree();
        let strength = self.params.repulsion * self.alpha;
        for i in 0..self.positions.len() {
            let p = self.positions[i];
            let mut push = [0.0f32; 2];
            self.stack.clear();
            self.stack.push(0);
            while let Some(index) = self.stack.pop() {
                let cell = &self.cells[index as usize];
                let mut mass = cell.mass;
                if mass == 0. || (cell.body == i as u32 && mass == 1.) {
                    continue;
                }
                let mut dx = p[0] - cell.center[0];
                let mut dy = p[1] - cell.center[1];
                let mut d2 = dx * dx + dy * dy;
                let width = cell.half * 2.;
                if cell.children != EMPTY && width * width >= THETA * THETA * d2 {
                    self.stack.extend(cell.children..cell.children + 4);
                    continue;
                }
                if cell.body == i as u32 {
                    mass -= 1.;
                }
                if d2 < 1e-6 {
                    // Coincidentes: cada um sai numa direção própria.
                    let angle = i as f32 * GOLDEN_ANGLE;
                    (dx, dy, d2) = (angle.cos(), angle.sin(), 1.);
                }
                // Perto demais a força é limitada.
                let force = strength * mass / d2.max(25.);
                push[0] += dx * force;
                push[1] += dy * force;
            }
            self.velocities[i][0] += push[0];
            self.velocities[i][1] += push[1];
        }
    }
}
