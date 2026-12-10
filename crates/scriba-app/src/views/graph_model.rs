//! A parte sem tela do grafo: quais nós e arestas mostrar, a câmera (pan e
//! zoom), o teste de acerto e o formato das posições guardadas.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::Path;

use scriba_core::links::{LinkIndex, NodeKind as LinkNode};
use scriba_core::tasks::{EdgeKind, Task, build_graph};
use scriba_core::vault::VaultPath;
use serde::{Deserialize, Serialize};

use super::edit::TaskKey;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    Note,
    /// Destino de um link que não existe.
    Ghost,
    Task {
        done: bool,
        blocked: bool,
        cycle: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NodeSource {
    Note(VaultPath),
    Ghost(String),
    Task(TaskKey),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    /// Identifica o nó nas posições guardadas.
    pub key: String,
    pub label: String,
    pub source: NodeSource,
    pub kind: NodeKind,
    /// Nota de origem, no grafo de tarefas.
    pub group: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdgeStyle {
    Link,
    /// `from` depende de `to`.
    Depends,
    /// `to` é subtarefa de `from`.
    Subtask,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Edge {
    pub from: u32,
    pub to: u32,
    pub style: EdgeStyle,
    pub cycle: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GraphData {
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    pub adjacency: Vec<Vec<u32>>,
}

impl GraphData {
    pub fn new(nodes: Vec<Node>, edges: Vec<Edge>) -> Self {
        let mut adjacency = vec![Vec::new(); nodes.len()];
        for edge in &edges {
            adjacency[edge.from as usize].push(edge.to);
            adjacency[edge.to as usize].push(edge.from);
        }
        for list in &mut adjacency {
            list.sort_unstable();
            list.dedup();
        }
        Self {
            nodes,
            edges,
            adjacency,
        }
    }

    pub fn degree(&self, node: usize) -> usize {
        self.adjacency.get(node).map_or(0, Vec::len)
    }

    /// Raio do nó, nas unidades do layout.
    pub fn radius(&self, node: usize) -> f32 {
        (5. + (self.degree(node) as f32).sqrt() * 1.5).min(16.)
    }

    pub fn find(&self, key: &str) -> Option<usize> {
        self.nodes.iter().position(|node| node.key == key)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filter {
    pub text: String,
    pub tag: String,
    pub folder: String,
    /// Grafo de notas: mostrar os destinos que não existem.
    pub ghosts: bool,
    /// Grafo de tarefas: mostrar as concluídas e canceladas.
    pub done: bool,
}

fn folder_matches(path: &str, folder: &str) -> bool {
    let folder = folder.trim().trim_matches('/').to_lowercase();
    if folder.is_empty() {
        return true;
    }
    path.rsplit_once('/')
        .is_some_and(|(parent, _)| parent.to_lowercase().starts_with(&folder))
}

fn tag_query(tag: &str) -> String {
    tag.trim().trim_start_matches('#').to_lowercase()
}

/// Nome de uma nota sem pasta nem extensão.
pub fn note_label(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.strip_suffix(".md").unwrap_or(name)
}

/// O grafo de notas. `local` limita aos nós a até `hops` ligações do centro.
pub fn notes_graph(
    links: &LinkIndex,
    filter: &Filter,
    local: Option<(&VaultPath, usize)>,
) -> GraphData {
    let all = links.graph();
    // Anexos ficam de fora; os inexistentes, só se pedidos.
    let usable: Vec<bool> = all
        .nodes
        .iter()
        .map(|node| match node.kind {
            LinkNode::Note => true,
            LinkNode::Unresolved => filter.ghosts,
            LinkNode::File => false,
        })
        .collect();

    let reached: Option<Vec<bool>> = local.map(|(center, hops)| {
        let mut adjacency = vec![Vec::new(); all.nodes.len()];
        for &(from, to) in &all.edges {
            if usable[from] && usable[to] {
                adjacency[from].push(to);
                adjacency[to].push(from);
            }
        }
        let mut reached = vec![false; all.nodes.len()];
        let mut queue = VecDeque::new();
        if let Some(start) = all
            .nodes
            .iter()
            .position(|node| node.kind == LinkNode::Note && node.id == center.as_str())
        {
            reached[start] = true;
            queue.push_back((start, 0));
        }
        while let Some((node, depth)) = queue.pop_front() {
            if depth == hops {
                continue;
            }
            for &next in &adjacency[node] {
                if !reached[next] {
                    reached[next] = true;
                    queue.push_back((next, depth + 1));
                }
            }
        }
        reached
    });

    let text = filter.text.trim().to_lowercase();
    let tag = tag_query(&filter.tag);
    let tagged: Option<HashSet<String>> = (!tag.is_empty()).then(|| {
        links
            .tags()
            .iter()
            .filter(|count| count.name.to_lowercase().starts_with(&tag))
            .flat_map(|count| links.notes_with_tag(&count.name))
            .map(|path| path.to_string())
            .collect()
    });
    let narrowed = !text.is_empty() || tagged.is_some() || !filter.folder.trim().is_empty();

    let center = local.map(|(center, _)| center.as_str());
    let mut keep: Vec<bool> = all
        .nodes
        .iter()
        .enumerate()
        .map(|(i, node)| {
            if !usable[i] || reached.as_ref().is_some_and(|reached| !reached[i]) {
                return false;
            }
            if node.kind != LinkNode::Note || center == Some(node.id.as_str()) {
                return true;
            }
            (text.is_empty() || node.id.to_lowercase().contains(&text))
                && tagged.as_ref().is_none_or(|set| set.contains(&node.id))
                && folder_matches(&node.id, &filter.folder)
        })
        .collect();
    // Um inexistente só aparece se alguma nota mostrada aponta para ele (ou se o
    // texto buscado é o dele).
    if narrowed {
        let mut cited = vec![false; all.nodes.len()];
        for &(from, to) in &all.edges {
            if keep[from] {
                cited[to] = true;
            }
        }
        for (i, node) in all.nodes.iter().enumerate() {
            if node.kind == LinkNode::Unresolved {
                keep[i] &= cited[i];
            }
        }
    }

    let mut index = vec![u32::MAX; all.nodes.len()];
    let mut nodes = Vec::new();
    for (i, node) in all.nodes.iter().enumerate() {
        if !keep[i] {
            continue;
        }
        let (key, label, source, kind) = if node.kind == LinkNode::Note {
            let Ok(path) = VaultPath::new(&node.id) else {
                continue;
            };
            (
                node.id.clone(),
                note_label(&node.id).to_owned(),
                NodeSource::Note(path),
                NodeKind::Note,
            )
        } else {
            (
                // `?` não pode aparecer num caminho do Windows: não colide.
                format!("?{}", node.id.to_lowercase()),
                node.id.clone(),
                NodeSource::Ghost(node.id.clone()),
                NodeKind::Ghost,
            )
        };
        index[i] = nodes.len() as u32;
        nodes.push(Node {
            key,
            label,
            source,
            kind,
            group: 0,
        });
    }
    let mut seen = HashSet::new();
    let edges = all
        .edges
        .iter()
        .filter_map(|&(from, to)| {
            let (from, to) = (index[from], index[to]);
            if from == u32::MAX || to == u32::MAX {
                return None;
            }
            // Ida e volta são uma linha só.
            seen.insert((from.min(to), from.max(to))).then_some(Edge {
                from,
                to,
                style: EdgeStyle::Link,
                cycle: false,
            })
        })
        .collect();
    GraphData::new(nodes, edges)
}

/// O grafo de tarefas, agrupado pela nota de origem.
pub fn task_graph(tasks: &[Task], filter: &Filter) -> GraphData {
    let graph = build_graph(tasks);
    let mut cycle_of = vec![None; tasks.len()];
    for (number, cycle) in graph.cycles.iter().enumerate() {
        for &task in cycle {
            cycle_of[task] = Some(number);
        }
    }
    let text = filter.text.trim().to_lowercase();
    let tag = tag_query(&filter.tag);
    let mut groups: HashMap<&Path, u32> = HashMap::new();
    let mut index = vec![u32::MAX; tasks.len()];
    let mut keys: HashMap<String, u32> = HashMap::new();
    let mut nodes = Vec::new();
    for (i, task) in tasks.iter().enumerate() {
        // O grupo (a cor) não muda com o filtro.
        let next = groups.len() as u32;
        let group = *groups.entry(task.path.as_path()).or_insert(next);
        let Some(source) = TaskKey::of(task) else {
            continue;
        };
        let done = !task.status.is_open();
        let path = source.path.as_str();
        if (done && !filter.done)
            || !(text.is_empty()
                || task.description.to_lowercase().contains(&text)
                || path.to_lowercase().contains(&text))
            || !(tag.is_empty()
                || task
                    .tags
                    .iter()
                    .any(|own| own.trim_start_matches('#').to_lowercase().starts_with(&tag)))
            || !folder_matches(path, &filter.folder)
        {
            continue;
        }
        let base = match &task.fields.id {
            Some(id) => format!("#{id}"),
            None => format!("{path}\u{1f}{}", task.description),
        };
        let repeated = keys.entry(base.clone()).or_default();
        let key = if *repeated == 0 {
            base
        } else {
            format!("{base}\u{1f}{repeated}")
        };
        *repeated += 1;
        index[i] = nodes.len() as u32;
        nodes.push(Node {
            key,
            label: task.description.clone(),
            source: NodeSource::Task(source),
            kind: NodeKind::Task {
                done,
                blocked: graph.blocked.get(i).copied().unwrap_or(false),
                cycle: cycle_of[i].is_some(),
            },
            group,
        });
    }
    let mut seen = HashSet::new();
    let edges = graph
        .edges
        .iter()
        .filter_map(|edge| {
            let (from, to) = (index[edge.from], index[edge.to]);
            if from == u32::MAX || to == u32::MAX || from == to {
                return None;
            }
            let style = match edge.kind {
                EdgeKind::DependsOn => EdgeStyle::Depends,
                EdgeKind::Subtask => EdgeStyle::Subtask,
            };
            let cycle = style == EdgeStyle::Depends
                && cycle_of[edge.from].is_some()
                && cycle_of[edge.from] == cycle_of[edge.to];
            seen.insert((from, to, edge.kind == EdgeKind::Subtask))
                .then_some(Edge {
                    from,
                    to,
                    style,
                    cycle,
                })
        })
        .collect();
    GraphData::new(nodes, edges)
}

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

    /// Enquadra todos os pontos, sem ampliar além de 1,5.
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
            zoom: zoom[0].min(zoom[1]).clamp(MIN_ZOOM, 1.5),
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
            (distance <= data.radius(i) + slack).then_some((i, distance))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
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
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Positions {
    #[serde(default)]
    pub nodes: BTreeMap<String, Saved>,
}

impl Positions {
    /// Um arquivo ilegível vale como vazio: é só um cache.
    pub fn parse(text: &str) -> Self {
        serde_json::from_str(text).unwrap_or_default()
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
}

/// Quais rótulos mostrar quando há colisão. As caixas (`[esquerda, topo,
/// largura, altura]`) vêm em ordem de prioridade: cada uma só aparece se não
/// cobre nenhuma das já aceitas.
pub fn visible_labels(boxes: &[[f32; 4]]) -> Vec<bool> {
    let mut kept: Vec<[f32; 4]> = Vec::with_capacity(boxes.len());
    boxes
        .iter()
        .map(|&[x, y, width, height]| {
            let free = kept.iter().all(|&[kx, ky, kw, kh]| {
                x >= kx + kw || kx >= x + width || y >= ky + kh || ky >= y + height
            });
            if free {
                kept.push([x, y, width, height]);
            }
            free
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use scriba_core::links::LinkIndex;
    use scriba_core::tasks::parse_note;
    use scriba_core::vault::VaultPath;

    use super::*;

    fn path(path: &str) -> VaultPath {
        VaultPath::new(path).unwrap()
    }

    fn vault() -> LinkIndex {
        let mut links = LinkIndex::default();
        for (name, content) in [
            ("a.md", "#projeto [[b]] [[sumida]] ![[foto.png]]"),
            ("pasta/b.md", "[[a]] [[c]]"),
            ("c.md", "[[d]]"),
            ("d.md", ""),
            ("solta.md", "#outra"),
        ] {
            links.update_note(&path(name), content);
        }
        links.add_file(&path("foto.png"));
        links
    }

    fn labels(data: &GraphData) -> Vec<&str> {
        let mut labels: Vec<&str> = data.nodes.iter().map(|node| node.label.as_str()).collect();
        labels.sort_unstable();
        labels
    }

    #[test]
    fn notes_and_ghosts_without_attachments() {
        let all = notes_graph(
            &vault(),
            &Filter {
                ghosts: true,
                ..Filter::default()
            },
            None,
        );
        assert_eq!(labels(&all), ["a", "b", "c", "d", "solta", "sumida"]);
        // a<->b é uma aresta só.
        assert_eq!(all.edges.len(), 4);
        let plain = notes_graph(&vault(), &Filter::default(), None);
        assert_eq!(labels(&plain), ["a", "b", "c", "d", "solta"]);
        assert_eq!(plain.edges.len(), 3);
    }

    #[test]
    fn filters_by_text_tag_and_folder() {
        let links = vault();
        let only = |filter: Filter| {
            let data = notes_graph(&links, &filter, None);
            labels(&data)
                .into_iter()
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        let filter = |text: &str, tag: &str, folder: &str| Filter {
            text: text.into(),
            tag: tag.into(),
            folder: folder.into(),
            ghosts: true,
            done: true,
        };
        assert_eq!(only(filter("SOL", "", "")), ["solta"]);
        assert_eq!(only(filter("", "#proj", "")), ["a", "sumida"]);
        assert_eq!(only(filter("", "", "pasta/")), ["b"]);
        assert!(only(filter("", "naotem", "")).is_empty());
    }

    #[test]
    fn local_graph_goes_n_hops_from_the_center() {
        let links = vault();
        let center = path("a.md");
        let hops = |n| {
            let data = notes_graph(&links, &Filter::default(), Some((&center, n)));
            labels(&data).join(",")
        };
        assert_eq!(hops(0), "a");
        assert_eq!(hops(1), "a,b");
        assert_eq!(hops(2), "a,b,c");
        assert_eq!(hops(3), "a,b,c,d");
        // O centro fica mesmo que o filtro não o aceite.
        let filter = Filter {
            text: "c".into(),
            ..Filter::default()
        };
        let data = notes_graph(&links, &filter, Some((&center, 2)));
        assert_eq!(labels(&data), ["a", "c"]);
    }

    #[test]
    fn task_graph_has_both_edge_kinds_state_and_groups() {
        let mut tasks = parse_note(
            Path::new("p/a.md"),
            "- [ ] pai #casa\n  - [x] filho\n- [ ] espera [dependsOn:: z]\n",
        );
        tasks.extend(parse_note(
            Path::new("b.md"),
            "- [ ] base [id:: z]\n- [ ] x [id:: x] [dependsOn:: y]\n- [ ] y [id:: y] [dependsOn:: x]\n",
        ));
        let all = task_graph(
            &tasks,
            &Filter {
                done: true,
                ..Filter::default()
            },
        );
        assert_eq!(all.nodes.len(), 6);
        let node = |label: &str| {
            all.nodes
                .iter()
                .position(|node| node.label.starts_with(label))
                .unwrap() as u32
        };
        let edge = |from, to| {
            all.edges
                .iter()
                .find(|edge| edge.from == node(from) && edge.to == node(to))
                .copied()
                .unwrap()
        };
        assert_eq!(edge("pai", "filho").style, EdgeStyle::Subtask);
        assert_eq!(edge("espera", "base").style, EdgeStyle::Depends);
        assert!(edge("x", "y").cycle && edge("y", "x").cycle);
        assert!(!edge("espera", "base").cycle);
        let kind = |label| all.nodes[node(label) as usize].kind;
        assert_eq!(
            kind("espera"),
            NodeKind::Task {
                done: false,
                blocked: true,
                cycle: false
            }
        );
        assert!(matches!(kind("filho"), NodeKind::Task { done: true, .. }));
        assert_ne!(
            all.nodes[node("pai") as usize].group,
            all.nodes[node("base") as usize].group
        );
        assert_eq!(all.nodes[node("base") as usize].key, "#z");

        let open = task_graph(&tasks, &Filter::default());
        assert_eq!(open.nodes.len(), 5);
        let tagged = task_graph(
            &tasks,
            &Filter {
                tag: "casa".into(),
                ..Filter::default()
            },
        );
        assert_eq!(tagged.nodes.len(), 1);
        assert!(tagged.edges.is_empty());
    }

    #[test]
    fn camera_zoom_keeps_the_point_under_the_cursor() {
        let size = [800., 600.];
        let mut camera = Camera::default();
        camera.pan([50., -20.]);
        let before = camera.to_world([100., 200.], size);
        camera.zoom_at(2.5, [100., 200.], size);
        let after = camera.to_world([100., 200.], size);
        assert!((before[0] - after[0]).abs() < 1e-3 && (before[1] - after[1]).abs() < 1e-3);
        camera.zoom_at(1e9, [0., 0.], size);
        assert_eq!(camera.zoom, MAX_ZOOM);

        let fit = Camera::fit(&[[-1000., 0.], [1000., 100.]], size);
        let left = fit.to_screen([-1000., 0.], size);
        let right = fit.to_screen([1000., 100.], size);
        assert!(left[0] >= 0. && right[0] <= 800. && fit.center == [0., 50.]);
        assert_eq!(Camera::fit(&[], size), Camera::default());
    }

    #[test]
    fn a_colliding_label_yields_to_the_one_before_it() {
        let boxes = [
            [0., 0., 50., 14.],
            // Cobre o primeiro: some.
            [40., 5., 50., 14.],
            // Só cobria o que sumiu: aparece.
            [60., 5., 50., 14.],
            // Encostado não é sobreposto.
            [0., 14., 50., 14.],
        ];
        assert_eq!(visible_labels(&boxes), [true, false, true, true]);
        assert!(visible_labels(&[]).is_empty());
    }

    #[test]
    fn positions_round_trip_and_garbage_is_empty() {
        let mut positions = Positions::default();
        positions.nodes.insert(
            "ação.md".into(),
            Saved {
                x: 1.5,
                y: -2.,
                pinned: false,
            },
        );
        positions.nodes.insert(
            "b.md".into(),
            Saved {
                x: 0.,
                y: 0.,
                pinned: true,
            },
        );
        assert_eq!(Positions::parse(&positions.to_json()), positions);
        assert_eq!(Positions::parse("{{{"), Positions::default());
    }
}
