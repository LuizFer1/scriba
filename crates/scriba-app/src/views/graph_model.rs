//! A parte sem tela do grafo: quais nós e arestas mostrar, a câmera (pan e
//! zoom), o teste de acerto e o formato das posições guardadas.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::Path;

use scriba_core::links::{LinkIndex, Node as LinkedNode, NodeKind as LinkNode};
use scriba_core::tasks::{EdgeKind, Task, build_graph};
use scriba_core::vault::VaultPath;
use serde::{Deserialize, Serialize};

use super::edit::TaskKey;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    Note,
    /// Destino de um link que não existe.
    Ghost,
    Tag,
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
    /// Nome da tag, sem `#`.
    Tag(String),
    Task(TaskKey),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    /// Identifica o nó nas posições guardadas.
    pub key: String,
    pub label: String,
    pub source: NodeSource,
    pub kind: NodeKind,
    /// Nota de origem, no grafo de tarefas: índice em [`GraphData::groups`].
    pub group: u32,
    /// Outras chaves pelas quais o nó pode ser reconhecido quando `key` muda
    /// (uma tarefa ganha um `id`, ou o texto dela é editado).
    pub alt: Vec<String>,
    /// Não passa no filtro: está ali para ligar o centro a quem passa.
    pub faded: bool,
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
    /// Nome de cada grupo, na ordem dos índices; é dele que sai a cor.
    pub groups: Vec<String>,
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
            groups: Vec::new(),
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

/// O que agrupa (e colore) as notas.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColorBy {
    #[default]
    None,
    /// A pasta de primeiro nível.
    Folder,
    /// A primeira tag da nota.
    Tag,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filter {
    pub text: String,
    pub tag: String,
    pub folder: String,
    /// Grafo de notas: mostrar os destinos que não existem.
    pub ghosts: bool,
    /// Grafo de notas: um nó por tag, ligado às notas que a têm.
    pub tags: bool,
    /// Grafo de notas: ligar a nota às notas citadas nas propriedades dela.
    pub properties: bool,
    /// Grafo de notas: como agrupar.
    pub color_by: ColorBy,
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

/// A busca casa com o nome da nota ou um apelido, não com a pasta nem com a
/// extensão (a pasta tem campo próprio).
fn name_matches(links: &LinkIndex, id: &str, text: &str) -> bool {
    if note_label(id).to_lowercase().contains(text) {
        return true;
    }
    let note = VaultPath::new(id).ok().and_then(|path| links.note(&path));
    note.is_some_and(|note| {
        note.aliases
            .iter()
            .any(|alias| alias.to_lowercase().contains(text))
    })
}

/// O grafo de notas. `local` limita aos nós a até `hops` ligações do centro.
pub fn notes_graph(
    links: &LinkIndex,
    filter: &Filter,
    local: Option<(&VaultPath, usize)>,
) -> GraphData {
    let mut all = links.graph();
    // Os nós de tag vêm depois dos do índice: do índice `first_tag` em diante.
    let first_tag = all.nodes.len();
    if filter.properties || filter.tags {
        let ids: HashMap<String, usize> = all
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| node.kind == LinkNode::Note)
            .map(|(i, node)| (node.id.clone(), i))
            .collect();
        if filter.properties {
            for (from, to) in links.property_links() {
                if let (Some(&from), Some(&to)) = (ids.get(from.as_str()), ids.get(to.as_str())) {
                    all.edges.push((from, to));
                }
            }
        }
        if filter.tags {
            let mut tags: HashMap<String, usize> = HashMap::new();
            let mut notes: Vec<(&String, &usize)> = ids.iter().collect();
            notes.sort_unstable();
            for (id, &from) in notes {
                let path = VaultPath::new(id).ok();
                let Some(note) = path.and_then(|path| links.note(&path)) else {
                    continue;
                };
                for tag in note.all_tags() {
                    let to = *tags.entry(tag.to_lowercase()).or_insert_with(|| {
                        all.nodes.push(LinkedNode {
                            id: tag.clone(),
                            kind: LinkNode::File,
                        });
                        all.nodes.len() - 1
                    });
                    all.edges.push((from, to));
                }
            }
        }
    }
    // Anexos ficam de fora; os inexistentes, só se pedidos.
    let usable: Vec<bool> = all
        .nodes
        .iter()
        .enumerate()
        .map(|(i, node)| match node.kind {
            _ if i >= first_tag => true,
            LinkNode::Note => true,
            LinkNode::Unresolved => filter.ghosts,
            LinkNode::File => false,
        })
        .collect();

    // Por nó alcançado, o anterior no caminho mais curto até o centro.
    let mut parent = vec![None; all.nodes.len()];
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
                    parent[next] = Some(node);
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
            (text.is_empty() || name_matches(links, &node.id, &text))
                && tagged.as_ref().is_none_or(|set| set.contains(&node.id))
                && folder_matches(&node.id, &filter.folder)
        })
        .collect();
    // Uma tag só aparece se alguma nota mostrada a tem; com um filtro, o mesmo
    // vale para um destino inexistente.
    let mut cited = vec![false; all.nodes.len()];
    for &(from, to) in &all.edges {
        if keep[from] {
            cited[to] = true;
        }
    }
    for (i, node) in all.nodes.iter().enumerate() {
        if i >= first_tag || (narrowed && node.kind == LinkNode::Unresolved) {
            keep[i] &= cited[i];
        }
    }

    // No grafo local, quem o filtro tirou mas está no caminho até um nó
    // mostrado fica, apagado: sem ele o nó ficaria solto.
    let mut faded = vec![false; all.nodes.len()];
    if narrowed && reached.is_some() {
        for node in 0..all.nodes.len() {
            if !keep[node] || faded[node] {
                continue;
            }
            let mut at = node;
            while let Some(previous) = parent[at] {
                if !keep[previous] {
                    keep[previous] = true;
                    faded[previous] = true;
                }
                at = previous;
            }
        }
    }

    let mut index = vec![u32::MAX; all.nodes.len()];
    let mut nodes = Vec::new();
    for (i, node) in all.nodes.iter().enumerate() {
        if !keep[i] {
            continue;
        }
        let (key, label, source, kind) = if i >= first_tag {
            (
                // `*` também não aparece num caminho do Windows.
                format!("*{}", node.id.to_lowercase()),
                format!("#{}", node.id),
                NodeSource::Tag(node.id.clone()),
                NodeKind::Tag,
            )
        } else if node.kind == LinkNode::Note {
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
            alt: Vec::new(),
            faded: faded[i],
        });
    }
    let groups = group_notes(links, &mut nodes, filter.color_by);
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
    GraphData {
        groups,
        ..GraphData::new(nodes, edges)
    }
}

/// Põe em `Node::group` o grupo de cada nó e devolve os nomes. Quem não tem
/// grupo fica com um só seu, depois dos nomeados: assim ninguém o atrai e ele
/// fica com a cor padrão.
fn group_notes(links: &LinkIndex, nodes: &mut [Node], by: ColorBy) -> Vec<String> {
    if by == ColorBy::None {
        return Vec::new();
    }
    let names: Vec<Option<String>> = nodes
        .iter()
        .map(|node| match (&node.source, by) {
            (NodeSource::Note(path), ColorBy::Folder) => {
                let (folder, _) = path.as_str().split_once('/')?;
                Some(folder.to_owned())
            }
            (NodeSource::Note(path), ColorBy::Tag) => {
                links.note(path)?.all_tags().into_iter().next()
            }
            _ => None,
        })
        .collect();
    let mut named: BTreeMap<String, &String> = BTreeMap::new();
    for name in names.iter().flatten() {
        named.entry(name.to_lowercase()).or_insert(name);
    }
    let ids: HashMap<&String, u32> = named.keys().zip(0..).collect();
    let mut alone = named.len() as u32;
    for (node, name) in nodes.iter_mut().zip(&names) {
        // O nó de uma tag fica no grupo dela, se houver.
        let name = match &node.source {
            NodeSource::Tag(tag) if by == ColorBy::Tag => Some(tag),
            _ => name.as_ref(),
        };
        node.group = match name.and_then(|name| ids.get(&name.to_lowercase())) {
            Some(&group) => group,
            None => {
                alone += 1;
                alone - 1
            }
        };
    }
    named.values().map(|name| (*name).clone()).collect()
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
    let mut group_names: Vec<String> = Vec::new();
    let mut index = vec![u32::MAX; tasks.len()];
    let mut keys: HashMap<String, u32> = HashMap::new();
    let mut nodes = Vec::new();
    for (i, task) in tasks.iter().enumerate() {
        // O grupo (a cor) não muda com o filtro.
        let next = groups.len() as u32;
        let group = *groups.entry(task.path.as_path()).or_insert_with(|| {
            group_names.push(task.path.to_string_lossy().replace('\\', "/"));
            next
        });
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
        let by_text = format!("{path}\u{1f}{}", task.description);
        let by_line = format!("{path}\u{1e}{}", task.line);
        let (base, alt) = match &task.fields.id {
            Some(id) => (format!("#{id}"), vec![by_text, by_line]),
            None => (by_text, vec![by_line]),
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
            alt,
            faded: false,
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
    GraphData {
        groups: group_names,
        ..GraphData::new(nodes, edges)
    }
}

/// Posição de `name` entre `slots` cores. Depende só do nome (FNV-1a), então a
/// cor de um grupo não muda quando outros aparecem ou somem.
pub fn stable_slot(name: &str, slots: usize) -> usize {
    let hash = name
        .to_lowercase()
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
        });
    (hash % slots.max(1) as u64) as usize
}

/// Para cada nó de `new`, o nó de `old` que ele era: pela chave e, quando a
/// chave mudou, pelas alternativas.
pub fn match_nodes(old: &GraphData, new: &GraphData) -> Vec<Option<usize>> {
    let by_key: HashMap<&str, usize> = old
        .nodes
        .iter()
        .enumerate()
        .map(|(i, node)| (node.key.as_str(), i))
        .collect();
    let mut by_alt: HashMap<&str, usize> = HashMap::new();
    for (i, node) in old.nodes.iter().enumerate() {
        for alt in &node.alt {
            by_alt.entry(alt).or_insert(i);
        }
    }
    let mut taken = vec![false; old.nodes.len()];
    let mut matched: Vec<Option<usize>> = new
        .nodes
        .iter()
        .map(|node| {
            let found = by_key.get(node.key.as_str()).copied();
            if let Some(found) = found {
                taken[found] = true;
            }
            found
        })
        .collect();
    for (node, matched) in new.nodes.iter().zip(&mut matched) {
        if matched.is_some() {
            continue;
        }
        *matched = node.alt.iter().find_map(|alt| {
            let found = *by_key
                .get(alt.as_str())
                .or_else(|| by_alt.get(alt.as_str()))?;
            (!std::mem::replace(&mut taken[found], true)).then_some(found)
        });
    }
    matched
}

/// Se, entre os nós que já existiam, apareceu ou sumiu alguma ligação.
pub fn rewired(old: &GraphData, new: &GraphData, matched: &[Option<usize>]) -> bool {
    let mut kept = vec![false; old.nodes.len()];
    for &node in matched.iter().flatten() {
        kept[node] = true;
    }
    let before: HashSet<(usize, usize)> = old
        .edges
        .iter()
        .map(|edge| (edge.from as usize, edge.to as usize))
        .filter(|&(from, to)| kept[from] && kept[to])
        .collect();
    let after: HashSet<(usize, usize)> = new
        .edges
        .iter()
        .filter_map(|edge| Some((matched[edge.from as usize]?, matched[edge.to as usize]?)))
        .collect();
    before != after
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
            let along = [b[0] - a[0], b[1] - a[1]];
            let length = along[0] * along[0] + along[1] * along[1];
            let at = ((world[0] - a[0]) * along[0] + (world[1] - a[1]) * along[1])
                / length.max(f32::EPSILON);
            let at = at.clamp(0., 1.);
            let distance = (a[0] + along[0] * at - world[0]).hypot(a[1] + along[1] * at - world[1]);
            (distance <= slack).then_some((i, distance))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// Deste zoom para cima os rótulos valem para quase todos os nós.
pub const LABEL_ZOOM: f32 = 0.8;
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
/// caixa que não cobre nenhuma das já aceitas, ou `None` para escondê-lo.
pub fn place_labels(candidates: &[[[f32; 4]; 2]]) -> Vec<Option<usize>> {
    let mut kept: Vec<[f32; 4]> = Vec::with_capacity(candidates.len());
    candidates
        .iter()
        .map(|boxes| {
            let free = |&[x, y, width, height]: &[f32; 4]| {
                kept.iter().all(|&[kx, ky, kw, kh]| {
                    x >= kx + kw || kx >= x + width || y >= ky + kh || ky >= y + height
                })
            };
            let at = boxes.iter().position(free);
            if let Some(at) = at {
                kept.push(boxes[at]);
            }
            at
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
            ..Filter::default()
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
        // `b` não passa no filtro, mas liga o centro a `c`.
        let data = notes_graph(&links, &filter, Some((&center, 2)));
        assert_eq!(labels(&data), ["a", "b", "c"]);
    }

    #[test]
    fn the_search_matches_names_and_aliases_not_paths() {
        let mut links = vault();
        links.update_note(&path("pasta/e.md"), "---\naliases: [Apelido]\n---\n");
        let search = |text: &str| {
            let filter = Filter {
                text: text.into(),
                ..Filter::default()
            };
            let data = notes_graph(&links, &filter, None);
            labels(&data).join(",")
        };
        assert_eq!(search("md"), "");
        assert_eq!(search("pasta"), "");
        assert_eq!(search("apeli"), "e");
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
    fn properties_and_tags_connect_notes_that_have_no_links() {
        let mut links = LinkIndex::default();
        for (name, content) in [
            (
                "dia.md",
                "---\ntags: [Relatorio]\nProjetos: [Connectsys]\n---\n",
            ),
            ("outro.md", "---\ntags: [relatorio]\n---\n#extra"),
            ("Connectsys.md", ""),
        ] {
            links.update_note(&path(name), content);
        }
        let shown = |tags: bool, properties: bool, text: &str| {
            let filter = Filter {
                tags,
                properties,
                text: text.to_owned(),
                ..Filter::default()
            };
            let data = notes_graph(&links, &filter, None);
            let labels: Vec<String> = data.nodes.iter().map(|n| n.label.clone()).collect();
            (labels.join(" "), data.edges.len())
        };
        assert_eq!(
            shown(false, false, ""),
            ("Connectsys dia outro".to_owned(), 0)
        );
        assert_eq!(
            shown(false, true, ""),
            ("Connectsys dia outro".to_owned(), 1)
        );
        assert_eq!(
            shown(true, true, ""),
            ("Connectsys dia outro #Relatorio #extra".to_owned(), 4)
        );
        // Com um filtro, só as tags das notas mostradas.
        assert_eq!(shown(true, true, "dia"), ("dia #Relatorio".to_owned(), 1));

        // No grafo local, as propriedades e as tags contam como ligações.
        let filter = Filter {
            tags: true,
            properties: true,
            ..Filter::default()
        };
        let local = notes_graph(&links, &filter, Some((&path("Connectsys.md"), 2)));
        let labels: Vec<&str> = local.nodes.iter().map(|n| n.label.as_str()).collect();
        assert_eq!(labels, ["Connectsys", "dia", "#Relatorio"]);
    }

    #[test]
    fn a_layout_saved_by_an_older_version_keeps_only_pinned_points() {
        let old = r#"{"nodes":{"a":{"x":1.0,"y":2.0},"b":{"x":3.0,"y":4.0,"pinned":true}}}"#;
        let positions = Positions::parse(old);
        assert_eq!(positions.nodes.keys().collect::<Vec<_>>(), ["b"]);
        assert_eq!(Positions::parse(&positions.to_json()), positions);
    }

    #[test]
    fn notes_are_grouped_by_first_folder_or_first_tag() {
        let mut links = LinkIndex::default();
        for (name, content) in [
            ("Projetos/a/x.md", "---\ntags: [Casa, outra]\n---\n"),
            ("Projetos/y.md", "#obra"),
            ("solta.md", ""),
            ("sozinha.md", ""),
        ] {
            links.update_note(&path(name), content);
        }
        let grouped = |color_by| {
            let filter = Filter {
                color_by,
                tags: true,
                ..Filter::default()
            };
            let data = notes_graph(&links, &filter, None);
            let names: Vec<(String, Option<String>)> = data
                .nodes
                .iter()
                .map(|node| {
                    let group = data.groups.get(node.group as usize).cloned();
                    (node.label.clone(), group)
                })
                .collect();
            let mut ids: Vec<u32> = data.nodes.iter().map(|node| node.group).collect();
            ids.sort_unstable();
            ids.dedup();
            (data.groups, names, ids.len())
        };
        let own = |names: &[(String, Option<String>)], label: &str| {
            names.iter().find(|(l, _)| l == label).unwrap().1.clone()
        };

        let (groups, names, ids) = grouped(ColorBy::Folder);
        assert_eq!(groups, ["Projetos"]);
        assert_eq!(own(&names, "y"), Some("Projetos".into()));
        assert_eq!(own(&names, "x"), Some("Projetos".into()));
        assert_eq!(own(&names, "solta"), None);
        // `Projetos` e um grupo para cada um dos outros nós.
        assert_eq!(ids, names.len() - 1);

        let (groups, names, _) = grouped(ColorBy::Tag);
        assert_eq!(groups, ["Casa", "obra"]);
        assert_eq!(own(&names, "x"), Some("Casa".into()));
        assert_eq!(own(&names, "#Casa"), Some("Casa".into()));
        assert_eq!(own(&names, "#outra"), None);
        assert!(grouped(ColorBy::None).0.is_empty());
    }

    #[test]
    fn more_labels_appear_as_the_graph_gets_closer() {
        let budgets: Vec<usize> = [0., 0.1, 0.4, 0.79, 0.8, 2.]
            .into_iter()
            .map(label_budget)
            .collect();
        assert_eq!(budgets, [4, 8, 22, 39, 250, 250]);
    }

    #[test]
    fn a_group_color_depends_only_on_its_name() {
        // O valor fixo garante que a cor não muda de uma versão para outra.
        assert_eq!(stable_slot("Projetos", 9), stable_slot("projetos", 9));
        let slots: Vec<usize> = ["Projetos", "Tasks", "Relatorios", "Repositorios"]
            .iter()
            .map(|name| stable_slot(name, 9))
            .collect();
        assert!(slots.iter().any(|slot| *slot != slots[0]));
    }

    #[test]
    fn a_colliding_label_tries_its_other_place_and_then_yields() {
        let only = |b: [f32; 4]| [b, b];
        let labels = [
            only([0., 0., 50., 14.]),
            // Cobre o primeiro: some.
            only([40., 5., 50., 14.]),
            // Só cobria o que sumiu: aparece.
            only([60., 5., 50., 14.]),
            // Encostado não é sobreposto.
            only([0., 14., 50., 14.]),
            // A primeira posição está ocupada; a segunda, livre.
            [[10., 2., 20., 14.], [10., -14., 20., 14.]],
        ];
        assert_eq!(
            place_labels(&labels),
            [Some(0), None, Some(0), Some(0), Some(1)]
        );
        assert!(place_labels(&[]).is_empty());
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
