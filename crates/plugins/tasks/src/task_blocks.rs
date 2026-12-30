//! Blocos ```` ```tasks ````: a consulta roda no segundo plano sobre um
//! instantâneo das tarefas do vault, refeito a cada revisão do scan.

use scriba_shell::theme::metrics::TextCaption as _;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, StyledExt as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use jiff::civil::Date;
use scriba_core::blocks::{BlockResult, TaskLine};
use scriba_core::vault::VaultPath;
use scriba_features::tasks::{
    BlockWarning, GroupKey, Status, Task, group, parse_block, select_block,
};

use crate::edit::{self, TaskChange, TaskKey};
use crate::task_facts;
use crate::task_panel::labels::group_title;
use scriba_shell::editor::{CodeBlock, MarkdownEditor};
use scriba_shell::i18n::{t, tf};
use scriba_shell::plugins::Registrar;
use scriba_shell::ui::notice::notice;
use scriba_shell::views::vault_scan::{self, VaultScan};
use scriba_shell::workspace::Workspace;
use scriba_shell::workspace::block_focus::{BlockFocus, RowActions, Toggle};
use scriba_shell::workspace::blocks::{
    BlockContext, BlockExporter, BlockHost, register_blocks, set_renderer, unavailable,
};

const SHOWN: usize = 50;
/// Corpos guardados; passando disso o cache recomeça.
const CACHED: usize = 100;

struct Group {
    /// `None` quando o bloco não agrupa.
    key: Option<GroupKey>,
    tasks: Vec<Task>,
}

struct TaskOutcome {
    warnings: Vec<BlockWarning>,
    /// No máximo [`SHOWN`] tarefas, somando os grupos.
    groups: Vec<Group>,
    more: usize,
}

struct Entry {
    outcome: Option<Rc<TaskOutcome>>,
    /// A revisão do scan que a consulta (pronta ou em andamento) enxergou.
    revision: u64,
    _task: gpui_kit::Task<()>,
}

/// Um por janela; o desenho de cada bloco `tasks` de cada editor sai daqui.
pub struct TaskBlocks {
    workspace: WeakEntity<Workspace>,
    focus: Entity<BlockFocus>,
    scan: Option<Entity<VaultScan>>,
    cache: HashMap<String, Entry>,
    snapshot: Option<(u64, Arc<Vec<Task>>)>,
    excluded: Vec<String>,
    seen: u64,
    /// O dia das consultas no cache: "hoje" e "amanhã" mudam à meia-noite.
    day: Option<Date>,
    _subscriptions: Vec<Subscription>,
}

fn today() -> Date {
    jiff::Zoned::now().date()
}

fn run(snapshot: &[Task], body: &str, today: Date) -> TaskOutcome {
    let block = parse_block(body, today);
    let mut found = select_block(snapshot, &block);
    let more = found.len().saturating_sub(SHOWN);
    found.truncate(SHOWN);
    let groups = match block.group {
        Some(by) => group(&found, by, today)
            .into_iter()
            .map(|group| Group {
                key: Some(group.key),
                tasks: group.tasks.into_iter().cloned().collect(),
            })
            .collect(),
        None => vec![Group {
            key: None,
            tasks: found.into_iter().cloned().collect(),
        }],
    };
    TaskOutcome {
        warnings: block.warnings,
        groups,
        more,
    }
}

pub fn register(cx: &mut Registrar) {
    register_blocks(cx, |context, cx| {
        Box::new(Host(cx.new(|cx| TaskBlocks::new(context, cx))))
    });
}

/// Alterna a tarefa na nota dela, avisando se não der.
fn toggle(workspace: &WeakEntity<Workspace>, key: &TaskKey, window: &mut Window, cx: &mut App) {
    let result = workspace.update(cx, |workspace, cx| {
        edit::edit_task(workspace, key, &TaskChange::Toggle, window, cx)
    });
    if let Ok(Err(error)) = result {
        notice(window, cx, error.key());
    }
}

impl TaskBlocks {
    fn new(context: &BlockContext, cx: &mut Context<Self>) -> Self {
        let mut subscriptions = vec![
            cx.observe(&context.panel.store, |this, store, cx| {
                let excluded = &store.read(cx).config().excluded_folders;
                if *excluded != this.excluded {
                    this.excluded = excluded.clone();
                    this.cache.clear();
                    this.snapshot = None;
                    this.focus.update(cx, |focus, _| focus.forget("tasks"));
                    cx.notify();
                }
            }),
            // Um pedido de foco só é atendido pelo desenho de um item.
            cx.observe(&context.focus, |_, _, cx| cx.notify()),
        ];
        let store = context.panel.store.read(cx);
        let excluded = store.config().excluded_folders.clone();
        let scan = vault_scan::try_shared(cx);
        if let Some(scan) = &scan {
            subscriptions.push(cx.observe(scan, |this, scan, cx| {
                let revision = scan.read(cx).revision();
                if revision != this.seen {
                    this.seen = revision;
                    cx.notify();
                }
            }));
        }
        Self {
            workspace: context.panel.workspace.clone(),
            focus: context.focus.clone(),
            scan,
            cache: HashMap::new(),
            snapshot: None,
            excluded,
            seen: 0,
            day: None,
            _subscriptions: subscriptions,
        }
    }

    /// As descrições das tarefas mostradas para `body`, na ordem do desenho.
    pub fn shown_tasks(&self, body: &str) -> Option<Vec<String>> {
        let outcome = self.cache.get(body)?.outcome.as_ref()?;
        let tasks = outcome.groups.iter().flat_map(|group| &group.tasks);
        Some(tasks.map(|task| task.description.clone()).collect())
    }

    /// O instantâneo da revisão atual do scan, ou `None` antes da primeira leitura.
    fn snapshot(&mut self, cx: &App) -> Option<(u64, Arc<Vec<Task>>)> {
        let scan = self.scan.as_ref()?.read(cx);
        if !scan.is_ready() {
            return None;
        }
        let revision = scan.revision();
        match &self.snapshot {
            Some((seen, tasks)) if *seen == revision => Some((revision, tasks.clone())),
            _ => {
                let tasks = Arc::new(task_facts::shown_tasks(scan).cloned().collect::<Vec<_>>());
                self.snapshot = Some((revision, tasks.clone()));
                Some((revision, tasks))
            }
        }
    }

    /// Começa a consulta se o cache não a tem para a revisão de agora; o
    /// resultado antigo fica à vista até o novo chegar.
    fn request_tasks(
        &mut self,
        body: &str,
        revision: u64,
        tasks: Arc<Vec<Task>>,
        cx: &mut Context<Self>,
    ) {
        let today = today();
        if self.day != Some(today) {
            self.day = Some(today);
            self.cache.clear();
        }
        if self.cache.get(body).is_some_and(|e| e.revision == revision) {
            return;
        }
        if self.cache.len() >= CACHED {
            self.cache.clear();
            self.focus.update(cx, |focus, _| focus.forget("tasks"));
        }
        let previous = self.cache.remove(body).and_then(|entry| entry.outcome);
        let key = body.to_owned();
        let owned = key.clone();
        let task = cx.spawn(async move |this, cx| {
            let outcome = cx
                .background_executor()
                .spawn(async move { run(&tasks, &owned, today) })
                .await;
            this.update(cx, |this, cx| {
                if let Some(entry) = this.cache.get_mut(&key) {
                    entry.outcome = Some(Rc::new(outcome));
                }
                cx.notify();
            })
            .ok();
        });
        let entry = Entry {
            outcome: previous,
            revision,
            _task: task,
        };
        self.cache.insert(body.to_owned(), entry);
    }

    fn view(
        &mut self,
        block: &CodeBlock,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let status = |key: &str| div().text_color(muted).child(t(key)).into_any_element();
        let Some((revision, tasks)) = self.snapshot(cx) else {
            return status("query.indexing");
        };
        self.request_tasks(&block.body, revision, tasks, cx);
        let Some(outcome) = self.cache.get(&block.body).and_then(|e| e.outcome.clone()) else {
            return status("query.loading");
        };
        let color = cx.theme().warning;
        let warnings = outcome.warnings.iter().enumerate().map(|(index, warning)| {
            let text = tf("query.tasks_warning", &[("line", &warning.text)]);
            div()
                .debug_selector(move || format!("query-warning-{index}"))
                .text_caption()
                .text_color(color)
                .child(text)
                .into_any_element()
        });
        let mut rows = Vec::new();
        let mut index = 0;
        for (at, group) in outcome.groups.iter().enumerate() {
            if let Some(key) = &group.key {
                rows.push(
                    div()
                        .debug_selector(move || format!("query-group-{at}"))
                        .px_2()
                        .pt_1()
                        .font_semibold()
                        .child(group_title(key))
                        .into_any_element(),
                );
            }
            for task in &group.tasks {
                rows.push(self.task_row(index, task, block, window, cx));
                index += 1;
            }
        }
        let tail = if index == 0 {
            Some(status("query.empty"))
        } else {
            (outcome.more > 0).then(|| {
                let count = outcome.more.to_string();
                let text = tf("query.more", &[("count", &count)]);
                div()
                    .text_caption()
                    .text_color(muted)
                    .child(text)
                    .into_any_element()
            })
        };
        div()
            .v_flex()
            .gap_1()
            .children(warnings)
            .children(rows)
            .children(tail)
            .into_any_element()
    }

    fn task_row(
        &mut self,
        index: usize,
        task: &Task,
        block: &CodeBlock,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let interactive = block.interactive;
        let key = TaskKey::of(task);
        let id = ("tasks", block.body.clone(), index);
        let toggle = key.clone().map(|key| {
            let workspace = self.workspace.clone();
            Rc::new(move |window: &mut Window, cx: &mut App| toggle(&workspace, &key, window, cx))
                as Toggle
        });
        let actions = RowActions {
            open: key.as_ref().map(|key| (key.path.clone(), key.line)),
            toggle: toggle.clone(),
        };
        let (focus, keys) = self
            .focus
            .update(cx, |focus, cx| focus.row(id, actions, window, cx));
        let ring = cx.theme().ring;
        let done = task.status == Status::Done;
        let hover = cx.theme().accent;
        let check = Checkbox::new(("query-task-check", index))
            .xsmall()
            .checked(done)
            .when_some(toggle.filter(|_| interactive), |check, toggle| {
                check.on_click(move |_: &bool, window, cx| toggle(window, cx))
            });
        let workspace = self.workspace.clone();
        let text = div()
            .id(("query-task", index))
            .debug_selector(move || format!("query-task-{index}"))
            .flex_1()
            .min_w_0()
            .truncate()
            .when(done, |text| text.line_through())
            .child(task.description.clone())
            .when_some(key.filter(|_| interactive), |text, key| {
                text.cursor_pointer()
                    .hover(move |style| style.bg(hover))
                    .on_click(move |_, window, cx| {
                        workspace
                            .update(cx, |workspace, cx| {
                                workspace.open_line(&key.path, key.line, None, window, cx)
                            })
                            .ok();
                    })
            });
        h_flex()
            .id(("query-task-row", index))
            .gap_2()
            .px_2()
            .py_0p5()
            .items_center()
            .border_1()
            .border_color(cx.theme().transparent)
            .when(interactive, |row| {
                row.track_focus(&focus)
                    .on_key_down(keys)
                    .focus(move |style| style.border_color(ring).bg(hover))
            })
            .child(
                div()
                    .debug_selector(move || format!("query-task-check-{index}"))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(check),
            )
            .child(text)
            .into_any_element()
    }
}

/// Os grupos como o desenho os mostra, para exportar.
fn task_groups(outcome: TaskOutcome) -> Vec<(Option<String>, Vec<TaskLine>)> {
    let line = |task: Task| TaskLine {
        done: task.status == Status::Done,
        text: task.description,
    };
    let groups = outcome.groups.into_iter();
    groups
        .map(|group| {
            let title = group.key.as_ref().map(|key| group_title(key).to_string());
            (title, group.tasks.into_iter().map(line).collect())
        })
        .collect()
}

struct Host(Entity<TaskBlocks>);

impl BlockHost for Host {
    /// O editor se refaz quando um resultado chega.
    fn install(&self, _: u64, editor: &Entity<MarkdownEditor>, cx: &mut App) {
        editor.update(cx, |editor, cx| {
            set_renderer(editor, "tasks", &self.0, TaskBlocks::view);
            cx.observe(&self.0, |editor, _, cx| editor.refresh_code_views(cx))
                .detach();
        });
    }

    fn exporters<'a>(&self, cx: &'a App) -> Vec<(&'static str, BlockExporter<'a>)> {
        let snapshot = task_facts::ready_tasks(cx);
        let tasks = move |body: &str, _: &VaultPath| match &snapshot {
            Some(tasks) => BlockResult::Tasks(task_groups(run(tasks, body, today()))),
            None => unavailable(),
        };
        vec![("tasks", Box::new(tasks))]
    }

    fn entity(&self) -> AnyEntity {
        self.0.clone().into_any()
    }
}
