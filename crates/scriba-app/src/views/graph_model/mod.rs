//! A parte sem tela do grafo: quais nós e arestas mostrar, a câmera (pan e
//! zoom), o teste de acerto e o formato das posições guardadas.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::Path;

use scriba_core::links::{LinkIndex, Node as LinkedNode, NodeKind as LinkNode};
use scriba_core::vault::{ExcludedFolders, VaultPath};
use scriba_features::tasks::{EdgeKind, Task, build_graph};

use scriba_plugin_tasks::edit::TaskKey;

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
        (3. + (self.degree(node) as f32).sqrt() * 2.).clamp(4., 11.)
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
    /// Pastas que não entram no grafo, nem de notas nem de tarefas.
    pub excluded: ExcludedFolders,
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
            LinkNode::Note => {
                VaultPath::new(&node.id).is_ok_and(|path| !filter.excluded.contains(&path))
            }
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
    // Uma tag só aparece se alguma nota mostrada a tem; com um filtro ou pastas
    // excluídas, o mesmo vale para um destino inexistente.
    let hides = filter.excluded != ExcludedFolders::default();
    let mut cited = vec![false; all.nodes.len()];
    for &(from, to) in &all.edges {
        if keep[from] {
            cited[to] = true;
        }
    }
    for (i, node) in all.nodes.iter().enumerate() {
        if i >= first_tag || ((narrowed || hides) && node.kind == LinkNode::Unresolved) {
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
        let Some(source) = TaskKey::of(task) else {
            continue;
        };
        // Pasta excluída: nem nó nem grupo na legenda; a tarefa ainda bloqueia.
        if filter.excluded.contains(&source.path) {
            continue;
        }
        // O grupo (a cor) não muda com o filtro.
        let next = groups.len() as u32;
        let group = *groups.entry(task.path.as_path()).or_insert_with(|| {
            group_names.push(task.path.to_string_lossy().replace('\\', "/"));
            next
        });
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

mod cards;
pub use cards::{HALF_CARD, card_curve, curve_point, free_spot, layered};
mod space;
pub use space::{
    Camera, MAX_ZOOM, MIN_ZOOM, Positions, Saved, edge_hit, hit, label_budget, place_labels,
};

#[cfg(test)]
mod tests;
