//! O que outra feature põe na lista de tarefas: botões e o tempo gravado.

use gpui_kit::assets::IconName;
use gpui_kit::*;
use jiff::civil::Date;
use scriba_features::tasks::Task;

use super::{LIST, TaskPanel};
use crate::edit::TaskKey;
use scriba_shell::plugins::{Registrar, enabled, is_on};
use scriba_shell::workspace::Workspace;

/// O que outra feature põe na lista de tarefas.
#[derive(Clone, Copy)]
pub struct TaskAction {
    pub id: &'static str,
    /// Posição na linha; os botões da própria lista vêm depois.
    pub order: u8,
    pub place: Place,
    /// A tecla na lista, mostrada na dica e no rodapé.
    pub key: Option<ActionKey>,
    pub look: fn(&Task, &App) -> Look,
    pub run: fn(&Target, &mut Window, &mut App),
    /// Redesenha a lista quando o estado da ação muda.
    pub watch: Watch,
}

/// Observa o estado de uma ação para a lista.
pub type Watch = fn(&mut Context<TaskPanel>) -> Subscription;

#[derive(Clone, Copy)]
pub struct ActionKey {
    /// Como o atalho se escreve: "s".
    pub press: &'static str,
    /// As teclas desenhadas e o texto delas no rodapé.
    pub hint: (&'static [&'static str], &'static str),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// Na linha.
    Row,
    /// No editor de datas.
    Dates,
}

pub struct Look {
    pub icon: IconName,
    /// Chave da dica em `locales/`.
    pub tooltip: &'static str,
    /// Em curso: a linha fica destacada, com as ações à vista.
    pub running: bool,
}

/// A tarefa sobre a qual a ação age.
pub struct Target {
    pub workspace: WeakEntity<Workspace>,
    pub key: TaskKey,
    pub task: Task,
    /// O dia escolhido no editor de datas.
    pub date: Option<Date>,
}

/// O tempo gravado e o da sessão em curso, em segundos.
pub type TaskTime = fn(&Task, &App) -> (i64, i64);

#[derive(Default)]
struct Registry {
    // Cada um com o dono; quem lê pula os desligados.
    actions: Vec<(&'static str, TaskAction)>,
    time: Option<(&'static str, TaskTime)>,
}

impl Global for Registry {}

/// A tecla de uma ação registrada, apertada na lista.
#[derive(Clone, PartialEq, Default, Debug, gpui_kit::Action)]
#[action(namespace = scriba_tasks, no_json)]
pub(super) struct RunKey {
    pub id: &'static str,
}

pub fn register_task_action(cx: &mut Registrar, action: TaskAction) {
    let owner = cx.owner();
    if let Some(key) = action.key {
        let run = RunKey { id: action.id };
        cx.bind_keys([KeyBinding::new(key.press, run, Some(LIST))]);
    }
    let actions = &mut cx.default_global::<Registry>().actions;
    actions.push((owner, action));
    actions.sort_by_key(|(_, action)| action.order);
}

pub fn register_task_time(cx: &mut Registrar, time: TaskTime) {
    let owner = cx.owner();
    cx.default_global::<Registry>().time = Some((owner, time));
}

/// As ações dos plugins ligados, na ordem da linha.
pub(super) fn registered(cx: &App) -> Vec<TaskAction> {
    cx.try_global::<Registry>()
        .map(|registry| enabled(cx, &registry.actions).collect())
        .unwrap_or_default()
}

/// O que observar, também das ações desligadas: o plugin pode ligar com a
/// lista já aberta.
pub(super) fn watches(cx: &App) -> Vec<Watch> {
    cx.try_global::<Registry>()
        .map(|registry| {
            let actions = registry.actions.iter();
            actions.map(|(_, action)| action.watch).collect()
        })
        .unwrap_or_default()
}

/// `None` sem quem conte o tempo.
pub(super) fn task_time(task: &Task, cx: &App) -> Option<(i64, i64)> {
    let (owner, time) = cx.try_global::<Registry>()?.time?;
    is_on(cx, owner).then(|| time(task, cx))
}
