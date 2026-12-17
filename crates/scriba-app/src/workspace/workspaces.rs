//! `workspaces.json`: sessões nomeadas do vault, para trocar de uma para outra.

use std::collections::BTreeMap;
use std::rc::Rc;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use gpui_kit::{App, Context, Window};

use super::Workspace;
use super::dialogs::Accept;
use crate::i18n::t;
use crate::settings::{VaultSession, lenient, lenient_map};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct WorkspacesFile {
    #[serde(deserialize_with = "lenient")]
    pub active: Option<String>,
    #[serde(deserialize_with = "lenient_map")]
    pub workspaces: BTreeMap<String, VaultSession>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

/// O que um workspace guarda da sessão: sem o histórico de navegação, sem
/// dobras e sem o uso recente.
pub fn snapshot(session: &VaultSession) -> VaultSession {
    let mut session = session.clone();
    for pane in &mut session.panes {
        pane.history.clear();
        pane.history_at = 0;
    }
    session.folds = Default::default();
    session.recent = Default::default();
    session.searches.clear();
    session
}

impl Workspace {
    /// Workspaces só existem em vaults de verdade, não em arquivos avulsos.
    pub(super) fn has_workspaces(&self, cx: &App) -> bool {
        let vault = self.vault.read(cx);
        vault.fs.is_some() && !vault.mode.is_standalone()
    }

    /// Pede o nome e guarda a arrumação de agora; um nome repetido substitui.
    pub fn prompt_save_workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.has_workspaces(cx) {
            return;
        }
        let initial = self.store.read(cx).active_workspace().unwrap_or_default();
        let accept: Accept = Rc::new(|this, name, _, cx| {
            let name = name.trim();
            if !name.is_empty() {
                let session = this.current_session(cx);
                this.store
                    .update(cx, |store, cx| store.save_workspace(name, &session, cx));
            }
            true
        });
        let title = t("cmd.workspace_save");
        self.prompt_name(
            title,
            initial.to_owned(),
            t("cmd.file_save"),
            None,
            accept,
            window,
            cx,
        );
    }

    /// Troca a janela inteira pela arrumação guardada em `name`.
    pub fn load_workspace(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.store.read(cx).workspaces().get(&name).cloned() else {
            return;
        };
        let ids = self.tab_ids();
        self.with_saved(
            ids,
            window,
            cx,
            Box::new(move |this, window, cx| {
                this.apply_session(&session, window, cx);
                this.store
                    .update(cx, |store, cx| store.set_active_workspace(Some(&name), cx));
                this.remember_session(cx);
                this.after_tab_change(window, cx);
            }),
        );
    }

    pub fn delete_workspace(&mut self, name: &str, cx: &mut Context<Self>) {
        self.store
            .update(cx, |store, cx| store.delete_workspace(name, cx));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{HistoryEntry, PaneSession};

    #[test]
    fn unknown_keys_survive_at_the_top_and_inside_a_workspace() {
        let file: WorkspacesFile = serde_json::from_str(
            r#"{"active": "A", "future": 1, "workspaces": {"A": {"left_view": "x", "later": [2]}}}"#,
        )
        .unwrap();
        assert_eq!(file.active.as_deref(), Some("A"));
        let saved = serde_json::to_value(&file).unwrap();
        assert_eq!(saved["future"], 1);
        assert_eq!(saved["workspaces"]["A"]["later"][0], 2);
        assert_eq!(saved["workspaces"]["A"]["left_view"], "x");
    }

    #[test]
    fn a_wrong_type_resets_only_that_key() {
        let file: WorkspacesFile =
            serde_json::from_str(r#"{"active": 3, "workspaces": {"A": {}}}"#).unwrap();
        assert_eq!(file.active, None);
        assert!(file.workspaces.contains_key("A"));
    }

    #[test]
    fn a_bad_workspace_is_dropped_without_the_others() {
        let file: WorkspacesFile =
            serde_json::from_str(r#"{"workspaces": {"A": {}, "B": {"active_pane": "x"}}}"#)
                .unwrap();
        assert_eq!(file.workspaces.keys().collect::<Vec<_>>(), ["A"]);
    }

    #[test]
    fn a_snapshot_drops_history_and_folds() {
        let mut session = VaultSession {
            panes: vec![PaneSession {
                tabs: vec!["a.md".into()],
                history: vec![HistoryEntry::default()],
                history_at: 1,
                ..Default::default()
            }],
            ..Default::default()
        };
        session.folds.remember("a.md", vec![3]);
        let snap = snapshot(&session);
        assert_eq!(snap.panes[0].tabs, ["a.md"]);
        assert!(snap.panes[0].history.is_empty());
        assert_eq!(snap.panes[0].history_at, 0);
        assert!(snap.folds.get("a.md").is_empty());
    }
}
