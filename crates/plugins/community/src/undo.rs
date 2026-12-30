//! O que os plugins mudaram em notas que não estavam abertas, com o aviso que
//! desfaz.

use std::path::PathBuf;
use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::Button;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{Theme, WindowExt as _};
use gpui_kit::{App, Context, SharedString, Styled as _, Task, Window};
use scriba_core::vault::VaultPath;
use scriba_shell::i18n::{t, tf};
use scriba_shell::ui::notice::{card, card_button, done};
use scriba_shell::views::host;
use scriba_shell::workspace::Workspace;
use scriba_shell::workspace::fs::FsError;

use crate::service::{Community, community};

/// Mudanças seguidas viram um aviso só, depois desta pausa.
const PAUSE: Duration = Duration::from_millis(300);
/// Quantas notas o aviso cita pelo nome.
const NAMED: usize = 3;

/// Uma nota antes e depois do plugin; `None` onde ela não existe.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Change {
    pub path: VaultPath,
    pub before: Option<String>,
    pub after: Option<String>,
}

/// O que um plugin mudou desde que o aviso dele foi fechado.
#[derive(Default)]
pub(crate) struct Batch {
    root: PathBuf,
    changes: Vec<Change>,
    /// Muda a cada mudança: fechar um aviso velho não esquece uma nova.
    revision: u64,
    showing: Option<Task<()>>,
}

impl Batch {
    fn add(&mut self, change: Change) {
        self.revision += 1;
        let same = |known: &&mut Change| known.path == change.path;
        match self.changes.iter_mut().find(same) {
            None => self.changes.push(change),
            Some(known) if known.after == change.before => known.after = change.after,
            // Alguém mexeu nela no meio: só a última mudança é do plugin.
            Some(known) => *known = change,
        }
        self.changes.retain(|change| change.before != change.after);
    }

    fn title(&self, name: &str) -> SharedString {
        let all = |is: fn(&Change) -> bool| self.changes.iter().all(is);
        let (one, other) = if all(|change| change.before.is_none()) {
            ("community.changed.created", "community.changed.created_n")
        } else if all(|change| change.after.is_none()) {
            ("community.changed.trashed", "community.changed.trashed_n")
        } else {
            ("community.changed.edited", "community.changed.edited_n")
        };
        let count = self.changes.len();
        let key = if count == 1 { one } else { other };
        tf(key, &[("name", name), ("count", &count.to_string())])
    }
}

/// Os nomes das primeiras notas, e quantas faltam.
fn names<'a>(paths: impl ExactSizeIterator<Item = &'a VaultPath>) -> String {
    let more = paths.len().saturating_sub(NAMED);
    let named: Vec<&str> = paths.take(NAMED).map(VaultPath::stem).collect();
    let named = named.join(", ");
    match more {
        0 => named,
        more => {
            let args = [("names", named.as_str()), ("count", &more.to_string())];
            tf("community.changed.more", &args).to_string()
        }
    }
}

/// O aviso das mudanças de um plugin; um por plugin.
struct Changed;

/// Guarda a mudança e avisa daqui a pouco.
pub(crate) fn record(plugin: &str, root: PathBuf, change: Change, cx: &mut App) {
    let Some(community) = community(cx) else {
        return;
    };
    let plugin = plugin.to_owned();
    community.update(cx, |community, cx| {
        let batch = community.changes.entry(plugin.clone()).or_default();
        if batch.root != root {
            batch.root = root;
            batch.changes.clear();
        }
        batch.add(change);
        batch.showing = Some(cx.spawn(async move |_, cx| {
            cx.background_executor().timer(PAUSE).await;
            cx.update(|cx| {
                host::with_workspace(cx, |_, window, cx| show(&plugin, window, cx));
            });
        }));
    });
}

fn show(plugin: &str, window: &mut Window, cx: &mut Context<Workspace>) {
    let Some(community) = community(cx) else {
        return;
    };
    let community = community.read(cx);
    let Some(batch) = community.changes.get(plugin) else {
        return;
    };
    if batch.changes.is_empty() {
        return;
    }
    let title = batch.title(&community.name(plugin));
    let text = names(batch.changes.iter().map(|change| &change.path));
    let (revision, closed) = (batch.revision, plugin.to_owned());
    let plugin = plugin.to_owned();
    let color = |theme: &Theme| theme.secondary_foreground;
    let icon = IconName::Pencil;
    let notice = card("plugin-changed", icon, color, title, text.into(), cx)
        .id1::<Changed>(SharedString::from(plugin.clone()))
        .on_close(move |_, cx| forget(&closed, revision, cx))
        .pr_0()
        .action(move |_, _, cx| undo_button(plugin.clone(), cx));
    window.push_notification(notice, cx);
}

fn undo_button(plugin: String, cx: &mut Context<Notification>) -> Button {
    let label = t("community.undo");
    card_button("plugin-undo", label, cx).on_click(cx.listener(move |notice, _, window, cx| {
        let batch = take(&plugin, cx);
        notice.dismiss(window, cx);
        // Depois do clique: dentro dele a janela já está em uso.
        cx.defer(move |cx| {
            host::with_workspace(cx, |workspace, window, cx| {
                undo(batch, workspace, window, cx);
            });
        });
    }))
}

fn change_batch<R>(cx: &mut App, change: impl FnOnce(&mut Community) -> R) -> Option<R> {
    let community = community(cx)?;
    Some(community.update(cx, |community, _| change(community)))
}

fn forget(plugin: &str, revision: u64, cx: &mut App) {
    change_batch(cx, |community| {
        let batch = community.changes.get(plugin);
        if batch.is_some_and(|batch| batch.revision == revision) {
            community.changes.remove(plugin);
        }
    });
}

fn take(plugin: &str, cx: &mut App) -> Batch {
    let batch = change_batch(cx, |community| community.changes.remove(plugin));
    batch.flatten().unwrap_or_default()
}

fn undo(batch: Batch, workspace: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    let here = workspace.fs(cx).is_some_and(|fs| fs.root() == batch.root);
    let mut left = Vec::new();
    for change in batch.changes {
        if !here || !revert(&change, workspace, window, cx) {
            left.push(change.path);
        }
    }
    if left.is_empty() {
        return done(window, cx, "community.undone");
    }
    let (title, names) = (t("community.undone.part"), names(left.iter()));
    let text = tf("community.undone.left", &[("names", &names)]);
    let color = |theme: &Theme| theme.warning;
    let icon = IconName::TriangleAlert;
    let notice = card("plugin-undone", icon, color, title, text, cx);
    window.push_notification(notice, cx);
}

/// Volta a nota ao que era, se ela ainda está como o plugin deixou.
fn revert(
    change: &Change,
    workspace: &mut Workspace,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> bool {
    let now = match workspace.read_note(&change.path, cx) {
        Ok(text) => Some(text),
        Err(FsError::NotFound) => None,
        Err(_) => return false,
    };
    if now != change.after {
        return false;
    }
    match (&change.before, &change.after) {
        (None, _) => workspace.delete(&change.path, window, cx),
        (Some(before), None) => workspace.create_note(&change.path, before, cx).is_ok(),
        (Some(before), Some(_)) => {
            let back = |_: &str| before.clone();
            workspace.edit_note(&change.path, back, window, cx).is_ok()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(before: Option<&str>, after: Option<&str>) -> Change {
        Change {
            path: VaultPath::new("a.md").unwrap(),
            before: before.map(str::to_owned),
            after: after.map(str::to_owned),
        }
    }

    #[test]
    fn only_what_the_plugin_did_is_kept() {
        let mut batch = Batch::default();
        batch.add(change(Some("a"), Some("b")));
        batch.add(change(Some("b"), Some("c")));
        assert_eq!(batch.changes, [change(Some("a"), Some("c"))]);
        // A pessoa trocou `c` por `d` entre uma mudança e outra.
        batch.add(change(Some("d"), Some("e")));
        assert_eq!(batch.changes, [change(Some("d"), Some("e"))]);
        batch.add(change(Some("e"), Some("d")));
        assert!(batch.changes.is_empty());
    }
}
