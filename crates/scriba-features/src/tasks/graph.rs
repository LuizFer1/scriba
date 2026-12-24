//! Grafo de tarefas do vault (D45): dependências por `id` e subtarefas.
//!
//! Os nós são as próprias tarefas, identificadas pelo índice na fatia recebida.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use super::model::{LineEdit, Task, TaskError};
use super::write::{FieldEdit, set_fields};
use scriba_core::ids::new_id;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdgeKind {
    /// `from` depende de `to`.
    DependsOn,
    /// `to` é subtarefa de `from`.
    Subtask,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Edge {
    pub from: usize,
    pub to: usize,
    pub kind: EdgeKind,
}

/// Dependência para um `id` que nenhuma tarefa tem.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dangling {
    pub task: usize,
    pub id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DuplicateId {
    pub id: String,
    pub tasks: Vec<usize>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Graph {
    pub edges: Vec<Edge>,
    /// Por tarefa: aberta e com alguma dependência ainda aberta.
    pub blocked: Vec<bool>,
    /// Grupos de tarefas que dependem umas das outras, em ordem de índice.
    pub cycles: Vec<Vec<usize>>,
    pub dangling: Vec<Dangling>,
    pub duplicate_ids: Vec<DuplicateId>,
}

fn ids_of(tasks: &[Task]) -> HashMap<&str, Vec<usize>> {
    let mut ids: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, task) in tasks.iter().enumerate() {
        if let Some(id) = &task.fields.id {
            ids.entry(id).or_default().push(i);
        }
    }
    ids
}

/// Para cada tarefa, as tarefas de que ela depende.
fn dependencies(tasks: &[Task], ids: &HashMap<&str, Vec<usize>>) -> Vec<Vec<usize>> {
    tasks
        .iter()
        .map(|task| {
            task.fields
                .depends_on
                .iter()
                .filter_map(|id| ids.get(id.as_str()))
                .flatten()
                .copied()
                .collect()
        })
        .collect()
}

pub fn build_graph(tasks: &[Task]) -> Graph {
    let ids = ids_of(tasks);
    let deps = dependencies(tasks, &ids);
    let mut graph = Graph::default();

    let lines: HashMap<(&Path, usize), usize> = tasks
        .iter()
        .enumerate()
        .map(|(i, t)| ((t.path.as_path(), t.line), i))
        .collect();
    for (i, task) in tasks.iter().enumerate() {
        if let Some(parent) = task
            .parent_line
            .and_then(|line| lines.get(&(task.path.as_path(), line)))
        {
            graph.edges.push(Edge {
                from: *parent,
                to: i,
                kind: EdgeKind::Subtask,
            });
        }
        graph.edges.extend(deps[i].iter().map(|&to| Edge {
            from: i,
            to,
            kind: EdgeKind::DependsOn,
        }));
        graph.dangling.extend(
            task.fields
                .depends_on
                .iter()
                .filter(|id| !ids.contains_key(id.as_str()))
                .map(|id| Dangling {
                    task: i,
                    id: id.clone(),
                }),
        );
        // Depender de si mesma é um ciclo, mas não trava a tarefa para sempre.
        graph.blocked.push(
            task.status.is_open() && deps[i].iter().any(|&d| d != i && tasks[d].status.is_open()),
        );
    }

    graph.duplicate_ids = ids
        .iter()
        .filter(|(_, holders)| holders.len() > 1)
        .map(|(id, holders)| DuplicateId {
            id: (*id).to_owned(),
            tasks: holders.clone(),
        })
        .collect();
    graph.duplicate_ids.sort_by(|a, b| a.id.cmp(&b.id));
    graph.cycles = cycles(&deps);
    graph
}

/// Componentes fortemente conexos (Tarjan), sem recursão para não estourar a
/// pilha em cadeias longas.
fn cycles(deps: &[Vec<usize>]) -> Vec<Vec<usize>> {
    const UNSEEN: usize = usize::MAX;
    let mut order = vec![UNSEEN; deps.len()];
    let mut low = vec![0; deps.len()];
    let mut on_stack = vec![false; deps.len()];
    let mut stack = Vec::new();
    let mut counter = 0;
    let mut found = Vec::new();

    for root in 0..deps.len() {
        if order[root] != UNSEEN {
            continue;
        }
        let mut work = vec![(root, 0)];
        while let Some(&mut (node, ref mut next)) = work.last_mut() {
            if *next == 0 && order[node] == UNSEEN {
                order[node] = counter;
                low[node] = counter;
                counter += 1;
                stack.push(node);
                on_stack[node] = true;
            }
            if let Some(&child) = deps[node].get(*next) {
                *next += 1;
                if order[child] == UNSEEN {
                    work.push((child, 0));
                } else if on_stack[child] {
                    low[node] = low[node].min(order[child]);
                }
                continue;
            }
            work.pop();
            if let Some(&(parent, _)) = work.last() {
                low[parent] = low[parent].min(low[node]);
            }
            if low[node] != order[node] {
                continue;
            }
            let mut component = Vec::new();
            while let Some(member) = stack.pop() {
                on_stack[member] = false;
                component.push(member);
                if member == node {
                    break;
                }
            }
            if component.len() > 1 || deps[node].contains(&node) {
                component.sort_unstable();
                found.push(component);
            }
        }
    }
    found.sort_unstable();
    found
}

fn reaches(deps: &[Vec<usize>], from: usize, target: usize) -> bool {
    let mut seen = vec![false; deps.len()];
    let mut work = vec![from];
    while let Some(node) = work.pop() {
        if node == target {
            return true;
        }
        if !std::mem::replace(&mut seen[node], true) {
            work.extend(&deps[node]);
        }
    }
    false
}

/// Edições que fazem `tasks[from]` depender de `tasks[to]`: dá um `id` a `to`,
/// se preciso, e o acrescenta ao `dependsOn` de `from`. Vazio se já depende.
pub fn add_dependency(tasks: &[Task], from: usize, to: usize) -> Result<Vec<LineEdit>, TaskError> {
    let (Some(source), Some(target)) = (tasks.get(from), tasks.get(to)) else {
        return Err(TaskError::UnknownTask);
    };
    if from == to {
        return Err(TaskError::SelfDependency);
    }
    let ids = ids_of(tasks);
    let deps = dependencies(tasks, &ids);
    if deps[from].contains(&to) {
        return Ok(Vec::new());
    }
    if reaches(&deps, to, from) {
        return Err(TaskError::WouldCycle);
    }

    let mut edits = Vec::new();
    let id = match &target.fields.id {
        Some(id) => {
            if ids
                .get(id.as_str())
                .is_some_and(|holders| holders.len() > 1)
            {
                return Err(TaskError::AmbiguousId);
            }
            id.clone()
        }
        None => {
            // Evita também os ids citados e ainda sem dono.
            let taken: HashSet<String> = tasks
                .iter()
                .flat_map(|t| t.fields.id.iter().chain(&t.fields.depends_on))
                .cloned()
                .collect();
            let id = new_id(&taken);
            let line = set_fields(&target.raw, &[FieldEdit::Id(Some(id.clone()))])?;
            edits.push(LineEdit::new(target, vec![line]));
            id
        }
    };
    let mut depends_on = source.fields.depends_on.clone();
    if !depends_on.contains(&id) {
        depends_on.push(id);
    }
    let line = set_fields(&source.raw, &[FieldEdit::DependsOn(depends_on)])?;
    edits.push(LineEdit::new(source, vec![line]));
    Ok(edits)
}

/// Edições que fazem `tasks[from]` deixar de depender de `tasks[to]`. O `id` de
/// `to` fica: outras linhas e outros programas podem citá-lo. Vazio se não há o
/// que tirar.
pub fn remove_dependency(
    tasks: &[Task],
    from: usize,
    to: usize,
) -> Result<Vec<LineEdit>, TaskError> {
    let (Some(source), Some(target)) = (tasks.get(from), tasks.get(to)) else {
        return Err(TaskError::UnknownTask);
    };
    let Some(id) = &target.fields.id else {
        return Ok(Vec::new());
    };
    let mut depends_on = source.fields.depends_on.clone();
    depends_on.retain(|dependency| dependency != id);
    if depends_on.len() == source.fields.depends_on.len() {
        return Ok(Vec::new());
    }
    let line = set_fields(&source.raw, &[FieldEdit::DependsOn(depends_on)])?;
    Ok(vec![LineEdit::new(source, vec![line])])
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use crate::tasks::{apply_edits, parse_note, toggle_status};

    fn parse(source: &str) -> Vec<Task> {
        parse_note(Path::new("n.md"), source)
    }

    fn depends(from: usize, to: usize) -> Edge {
        Edge {
            from,
            to,
            kind: EdgeKind::DependsOn,
        }
    }

    #[test]
    fn edges_blocked_and_dangling() {
        let mut tasks = parse(
            "- [ ] a [dependsOn:: b1,nada]\n  - [ ] sub\n- [ ] c [dependsOn:: d1]\n\
             - [x] e [dependsOn:: b1]\n",
        );
        tasks.extend(parse_note(
            Path::new("outra.md"),
            "- [ ] b [id:: b1]\n- [-] d [id:: d1]\n",
        ));
        let graph = build_graph(&tasks);
        assert_eq!(
            graph.edges,
            [
                depends(0, 4),
                Edge {
                    from: 0,
                    to: 1,
                    kind: EdgeKind::Subtask
                },
                depends(2, 5),
                depends(3, 4),
            ]
        );
        assert_eq!(graph.blocked, [true, false, false, false, false, false]);
        assert_eq!(
            graph.dangling,
            [Dangling {
                task: 0,
                id: "nada".into()
            }]
        );
        assert!(graph.cycles.is_empty());
    }

    #[test]
    fn cycles_self_and_duplicates() {
        let tasks = parse(
            "- [ ] a [id:: a] [dependsOn:: b]\n- [ ] b [id:: b] [dependsOn:: c]\n\
             - [ ] c [id:: c] [dependsOn:: a]\n- [ ] s [id:: s] [dependsOn:: s]\n\
             - [ ] x [id:: d]\n- [ ] y [id:: d]\n- [ ] z [dependsOn:: a]\n",
        );
        let graph = build_graph(&tasks);
        assert_eq!(graph.cycles, [vec![0, 1, 2], vec![3]]);
        assert_eq!(
            graph.duplicate_ids,
            [DuplicateId {
                id: "d".into(),
                tasks: vec![4, 5]
            }]
        );
        assert!(graph.blocked[0] && graph.blocked[6] && !graph.blocked[3]);
    }

    #[test]
    fn long_chain_does_not_overflow() {
        let source: String = (0..20_000)
            .map(|i| format!("- [ ] t [id:: i{i}] [dependsOn:: i{}]\n", (i + 1) % 20_000))
            .collect();
        let graph = build_graph(&parse(&source));
        assert_eq!(graph.cycles.len(), 1);
        assert_eq!(graph.cycles[0].len(), 20_000);
    }

    #[test]
    fn add_dependency_in_the_same_note() {
        let source = "texto  \r\n- [ ] a \u{1F4C5} 2026-12-15\r\n- [ ] intocada \u{23EB}\r\n\
                      - [ ] b \u{23EB}";
        let tasks = parse(source);
        let edits = add_dependency(&tasks, 0, 2).expect("pode depender");
        let result = apply_edits(source, &edits).expect("fonte não mudou");
        let id = parse(&result)[2].fields.id.clone().expect("b ganhou id");
        assert_eq!(
            result,
            format!(
                "texto  \r\n- [ ] a [due:: 2026-12-15] [dependsOn:: {id}]\r\n\
                 - [ ] intocada \u{23EB}\r\n- [ ] b [priority:: high] [id:: {id}]"
            )
        );
        let again = parse(&result);
        assert_eq!(add_dependency(&again, 0, 2), Ok(Vec::new()));
        assert_eq!(add_dependency(&again, 2, 0), Err(TaskError::WouldCycle));
    }

    #[test]
    fn add_dependency_extends_and_reuses_ids() {
        let tasks = parse("- [ ] a [dependsOn:: k]\n- [ ] b [id:: z9]\n- [ ] k [id:: k]\n");
        let edits = add_dependency(&tasks, 0, 1).expect("pode depender");
        assert_eq!(edits.len(), 1);
        assert_eq!(edits[0].new, ["- [ ] a [dependsOn:: k,z9]"]);
    }

    #[test]
    fn remove_dependency_takes_one_id_and_leaves_the_rest() {
        let source = "- [ ] a [dependsOn:: b1,c1] [due:: 2026-01-02]\n\
                      - [ ] b [id:: b1]\n- [ ] c [id:: c1]\n- [ ] d\n";
        let tasks = parse(source);
        let remove = |tasks: &[Task], from, to| {
            let edits = remove_dependency(tasks, from, to).unwrap();
            apply_edits(source, &edits).unwrap()
        };
        let text = remove(&tasks, 0, 1);
        assert_eq!(text, source.replace("b1,c1", "c1"));
        // Sem dependência (ou sem `id` no destino) não há o que editar.
        assert!(remove_dependency(&tasks, 1, 2).unwrap().is_empty());
        assert!(remove_dependency(&tasks, 0, 3).unwrap().is_empty());
        assert_eq!(remove_dependency(&tasks, 0, 9), Err(TaskError::UnknownTask));

        // A última dependência leva o campo junto; o `id` do destino fica.
        let tasks = parse(&text);
        let edits = remove_dependency(&tasks, 0, 2).unwrap();
        let after = apply_edits(&text, &edits).unwrap();
        assert!(after.starts_with("- [ ] a [due:: 2026-01-02]\n"), "{after}");
        assert!(after.contains("[id:: c1]"));
    }

    #[test]
    fn add_dependency_errors() {
        let tasks = parse("- [ ] a\n- [ ] b [id:: d]\n- [ ] c [id:: d]\n");
        assert_eq!(add_dependency(&tasks, 0, 0), Err(TaskError::SelfDependency));
        assert_eq!(add_dependency(&tasks, 0, 9), Err(TaskError::UnknownTask));
        assert_eq!(add_dependency(&tasks, 0, 1), Err(TaskError::AmbiguousId));
    }

    #[test]
    fn apply_edits_without_lines_removes_the_line() {
        for (source, line, expected) in [
            ("- [ ] a\r\n- [ ] b\r\n- [ ] c", 1, "- [ ] a\r\n- [ ] c"),
            ("- [ ] a\n- [ ] b", 1, "- [ ] a\n"),
            ("- [ ] a", 0, ""),
        ] {
            let edit = LineEdit::new(&parse(source)[line], Vec::new());
            assert_eq!(apply_edits(source, &[edit]).as_deref(), Ok(expected));
        }
    }

    #[test]
    fn apply_edits_adds_the_next_occurrence_and_detects_changes() {
        let today = date(2026, 12, 9);
        // Última linha sem quebra: a nova usa a quebra do arquivo.
        let source = "- [ ] x\r\n- [ ] r [repeat:: every day]";
        let tasks = parse(source);
        let change = toggle_status(&tasks[1].raw, today).expect("é tarefa");
        let edit = LineEdit::new(&tasks[1], change.into_lines());
        assert_eq!(
            apply_edits(source, std::slice::from_ref(&edit)).as_deref(),
            Ok(
                "- [ ] x\r\n- [x] r [repeat:: every day] [completion:: 2026-12-09]\r\n\
                 - [ ] r [repeat:: every day]"
            )
        );
        assert_eq!(
            apply_edits("outro\n", std::slice::from_ref(&edit)),
            Err(TaskError::Stale)
        );
        let longer = format!("{source} mais");
        assert_eq!(
            apply_edits(&longer, std::slice::from_ref(&edit)),
            Err(TaskError::Stale)
        );
        assert_eq!(
            apply_edits(source, &[edit.clone(), edit]),
            Err(TaskError::Stale)
        );
    }
}
