//! Blocos ```` ```tasks ````: a consulta roda no segundo plano sobre um
//! instantâneo das tarefas do vault, refeito a cada revisão do scan.

use crate::theme::metrics::TextCaption as _;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, StyledExt as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use jiff::civil::Date;
use scriba_features::tasks::{
    BlockWarning, GroupKey, Status, Task, group, parse_block, select_block,
};

use super::{CACHED, Entry, QueryBlocks, SHOWN, focus};
use crate::editor::CodeBlock;
use crate::i18n::{t, tf};
use crate::ui::notice::notice;
use crate::views::Services;
use crate::views::edit::{self, TaskChange, TaskKey};
use crate::views::task_facts;
use crate::views::task_panel::labels::group_title;
use crate::views::vault_scan::VaultScan;

pub(in crate::workspace) struct Group {
    /// `None` quando o bloco não agrupa.
    pub(in crate::workspace) key: Option<GroupKey>,
    pub(in crate::workspace) tasks: Vec<Task>,
}

pub(in crate::workspace) struct TaskOutcome {
    warnings: Vec<BlockWarning>,
    /// No máximo [`SHOWN`] tarefas, somando os grupos.
    pub(in crate::workspace) groups: Vec<Group>,
    more: usize,
}

pub(super) struct TaskResults {
    scan: Option<Entity<VaultScan>>,
    cache: HashMap<String, Entry<TaskOutcome>>,
    snapshot: Option<(u64, Arc<Vec<Task>>)>,
    seen: u64,
    /// O dia das consultas no cache: "hoje" e "amanhã" mudam à meia-noite.
    day: Option<Date>,
}

pub(in crate::workspace) fn today() -> Date {
    jiff::Zoned::now().date()
}

pub(in crate::workspace) fn run(snapshot: &[Task], body: &str, today: Date) -> TaskOutcome {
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

impl TaskResults {
    pub(super) fn new(
        cx: &mut Context<QueryBlocks>,
        subscriptions: &mut Vec<Subscription>,
    ) -> Self {
        let scan = cx
            .try_global::<Services>()
            .map(|services| services.scan.clone());
        if let Some(scan) = &scan {
            subscriptions.push(cx.observe(scan, |this, scan, cx| {
                let revision = scan.read(cx).revision();
                if revision != this.tasks.seen {
                    this.tasks.seen = revision;
                    cx.notify();
                }
            }));
        }
        Self {
            scan,
            cache: HashMap::new(),
            snapshot: None,
            seen: 0,
            day: None,
        }
    }

    pub(super) fn clear(&mut self) {
        self.cache.clear();
        self.snapshot = None;
    }
}

impl QueryBlocks {
    /// As descrições das tarefas mostradas para `body`, na ordem do desenho.
    pub fn shown_tasks(&self, body: &str) -> Option<Vec<String>> {
        let outcome = self.tasks.cache.get(body)?.outcome.as_ref()?;
        let tasks = outcome.groups.iter().flat_map(|group| &group.tasks);
        Some(tasks.map(|task| task.description.clone()).collect())
    }

    /// O instantâneo da revisão atual do scan, ou `None` antes da primeira leitura.
    fn snapshot(&mut self, cx: &App) -> Option<(u64, Arc<Vec<Task>>)> {
        let scan = self.tasks.scan.as_ref()?.read(cx);
        if !scan.is_ready() {
            return None;
        }
        let revision = scan.revision();
        match &self.tasks.snapshot {
            Some((seen, tasks)) if *seen == revision => Some((revision, tasks.clone())),
            _ => {
                let tasks = Arc::new(task_facts::shown_tasks(scan).cloned().collect::<Vec<_>>());
                self.tasks.snapshot = Some((revision, tasks.clone()));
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
        if self.tasks.day != Some(today) {
            self.tasks.day = Some(today);
            self.tasks.cache.clear();
        }
        if self
            .tasks
            .cache
            .get(body)
            .is_some_and(|e| e.revision == revision)
        {
            return;
        }
        if self.tasks.cache.len() >= CACHED {
            self.tasks.cache.clear();
        }
        let previous = self
            .tasks
            .cache
            .remove(body)
            .and_then(|entry| entry.outcome);
        let key = body.to_owned();
        let owned = key.clone();
        let task = cx.spawn(async move |this, cx| {
            let outcome = cx
                .background_executor()
                .spawn(async move { run(&tasks, &owned, today) })
                .await;
            this.update(cx, |this, cx| {
                if let Some(entry) = this.tasks.cache.get_mut(&key) {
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
        self.tasks.cache.insert(body.to_owned(), entry);
    }

    pub(super) fn tasks_view(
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
        let Some(outcome) = self
            .tasks
            .cache
            .get(&block.body)
            .and_then(|e| e.outcome.clone())
        else {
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
        let focus = self.row_focus(id.clone(), window, cx);
        let actions = focus::Actions {
            open: key.as_ref().map(|key| (key.path.clone(), key.line)),
            toggle: key.clone(),
        };
        let keys = self.row_keys(id, actions, cx);
        let ring = cx.theme().ring;
        let done = task.status == Status::Done;
        let hover = cx.theme().accent;
        let check = Checkbox::new(("query-task-check", index))
            .xsmall()
            .checked(done)
            .when_some(key.clone().filter(|_| interactive), |check, key| {
                check.on_click(cx.listener(move |this, _: &bool, window, cx| {
                    this.toggle_task(&key, window, cx);
                }))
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

    pub(super) fn toggle_task(
        &mut self,
        key: &TaskKey,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let result = self.workspace.update(cx, |workspace, cx| {
            edit::edit_task(workspace, key, &TaskChange::Toggle, window, cx)
        });
        if let Ok(Err(error)) = result {
            notice(window, cx, error.key());
        }
    }
}
