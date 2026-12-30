//! A sessão do vault: abas, painéis e pastas abertas, guardadas em `.scriba/`.

use std::path::Path;
use std::time::Duration;

use gpui_kit::*;
use scriba_core::vault::VaultPath;

use super::Workspace;
use super::history::History;
use super::note_view::NoteView;
use super::panels::VaultMode;
use super::tabs::{Tab, default_note_mode};
use crate::app;
use crate::guests;
use crate::settings::{PaneSession, VaultSession, WindowRect};

fn session_key(root: &Path) -> String {
    root.display().to_string()
}

impl Workspace {
    /// A sessão guardada em `.scriba/`; vaults de versões anteriores ainda a
    /// têm nas configurações do aplicativo, de onde ela sai ao migrar.
    pub(super) fn session_for(
        &mut self,
        root: &Path,
        mode: VaultMode,
        cx: &mut Context<Self>,
    ) -> VaultSession {
        if mode.is_standalone() {
            return VaultSession::default();
        }
        let key = session_key(root);
        let Some(old) = app::settings(cx).sessions.get(&key).cloned() else {
            return self.store.read(cx).session().clone();
        };
        let migrate = !self.store.read(cx).has_session();
        let session = if migrate {
            old
        } else {
            self.store.read(cx).session().clone()
        };
        if migrate {
            self.store.update(cx, |store, cx| {
                store.set_session(session.clone(), cx);
                store.flush();
            });
        }
        // Só se esquece a antiga depois de a nova estar no disco.
        if self.store.read(cx).has_session() {
            app::update_settings(cx, |settings| {
                settings.sessions.remove(&key);
            });
        }
        session
    }

    /// Aplica `session` ao vault aberto: limpa os painéis e restaura pastas, abas e barras.
    pub(super) fn apply_session(
        &mut self,
        session: &VaultSession,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.panes.clear();
        let expanded = session
            .expanded
            .iter()
            .filter_map(|path| VaultPath::new(path).ok())
            .collect();
        self.vault.update(cx, |vault, cx| {
            vault.expanded = expanded;
            cx.notify();
        });
        self.restore_sidebars(session, cx);
        self.restore_tabs(session, window, cx);
    }

    fn restore_tabs(
        &mut self,
        session: &VaultSession,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut shown = Vec::new();
        for pane in &session.panes {
            if !shown.is_empty() {
                self.panes.add_pane();
            }
            let current = self.panes.active_pane();
            let mut active = None;
            for (index, tab) in pane.tabs.iter().enumerate() {
                let Ok(path) = VaultPath::new(tab) else {
                    continue;
                };
                // Notas que sumiram são esquecidas sem aviso.
                if self
                    .push_note(&path, default_note_mode(cx), window, cx)
                    .is_ok()
                    && index == pane.active
                {
                    active = Some(path.as_str().to_string());
                }
            }
            self.pin_restored(current, &pane.pinned);
            let active = active.and_then(|tab| self.tab_index(current, &tab));
            if let Some(fs) = self.fs(cx) {
                let exists = |path: &VaultPath| fs.absolute(path).is_ok_and(|full| full.is_file());
                *self.panes.history_mut() =
                    History::restored(&pane.history, pane.history_at, exists);
            }
            if !self.panes.panes()[current].items.is_empty() {
                shown.push((current, active.unwrap_or(0)));
            }
        }
        self.panes.prune();
        for (pane, index) in shown {
            self.panes.activate(pane, index);
        }
        self.panes.focus_pane(session.active_pane);
    }

    /// Fixa as abas de `pinned` que existem no painel, na ordem guardada.
    fn pin_restored(&mut self, pane: usize, pinned: &[String]) {
        for path in pinned.iter().filter_map(|path| VaultPath::new(path).ok()) {
            if let Some(index) = self.tab_index(pane, path.as_str())
                && !self.panes.is_pinned(pane, index)
            {
                self.panes.toggle_pin(pane, index);
            }
        }
    }

    fn tab_index(&self, pane: usize, path: &str) -> Option<usize> {
        let tabs = self.panes.panes().get(pane)?;
        let same = |tab: &Tab| tab.note_path_text().as_deref() == Some(path);
        tabs.items.iter().position(same)
    }

    pub(super) fn remember_session(&self, cx: &mut Context<Self>) {
        if self.vault.read(cx).fs.is_none() {
            return;
        }
        let session = self.current_session(cx);
        self.store
            .update(cx, |store, cx| store.set_session(session, cx));
    }

    /// A arrumação da janela agora: painéis, abas, pastas abertas e barras.
    pub(super) fn current_session(&self, cx: &App) -> VaultSession {
        let vault = self.vault.read(cx);
        VaultSession {
            panes: self
                .panes
                .panes()
                .iter()
                .map(|pane| {
                    let (history, history_at) = pane.history.saved();
                    PaneSession {
                        history,
                        history_at,
                        tabs: pane.items.iter().filter_map(Tab::note_path_text).collect(),
                        pinned: pane
                            .items
                            .iter()
                            .take(pane.pinned)
                            .filter_map(Tab::note_path_text)
                            .collect(),
                        // Posição entre as notas: abas de vistas não são guardadas.
                        active: pane
                            .items
                            .iter()
                            .take(pane.active)
                            .filter(|tab| tab.note().is_some())
                            .count(),
                    }
                })
                .collect(),
            active_pane: self.panes.active_pane(),
            expanded: vault
                .expanded
                .iter()
                .map(|path| path.as_str().to_owned())
                .collect(),
            left_open: self.left_open,
            right_open: (!self.right_auto).then_some(self.right_open),
            left_view: self.left_view.to_owned(),
            right_view: self.right_view.map(str::to_owned),
            ..self.store.read(cx).session().clone()
        }
    }

    /// As dobras de `path` mudaram: ficam como as mais recentes da sessão.
    pub(super) fn remember_folds(&self, path: &VaultPath, lines: &[usize], cx: &mut Context<Self>) {
        self.store.update(cx, |store, cx| {
            let mut session = store.session().clone();
            session.folds.remember(path.as_str(), lines.to_vec());
            store.set_session(session, cx);
        });
    }

    pub(crate) fn expanded_changed(&mut self, cx: &mut Context<Self>) {
        self.remember_session(cx);
    }

    pub(super) fn remember_bounds(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (bounds, maximized) = match window.window_bounds() {
            WindowBounds::Windowed(bounds) => (bounds, false),
            WindowBounds::Maximized(bounds) => (bounds, true),
            WindowBounds::Fullscreen(_) => return,
        };
        let rect = WindowRect {
            x: bounds.origin.x.into(),
            y: bounds.origin.y.into(),
            width: bounds.size.width.into(),
            height: bounds.size.height.into(),
            maximized,
        };
        self.bounds_task = Some(cx.spawn(async move |_, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(500))
                .await;
            cx.update(|cx| {
                app::update_settings(cx, |settings| settings.window = Some(rect));
            });
        }));
    }

    pub(super) fn refresh_today(&mut self, cx: &mut Context<Self>) {
        for view in self.note_views() {
            view.update(cx, |view, cx| view.refresh_today(cx));
        }
    }

    pub(super) fn note_views(&self) -> Vec<Entity<NoteView>> {
        self.panes
            .iter()
            .filter_map(Tab::note)
            .map(|note| note.view.clone())
            .collect()
    }

    pub(super) fn settings_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let guests = guests::revision(cx);
        let arrived = std::mem::replace(&mut self.guests, guests) != guests;
        if arrived || self.plugins != app::settings(cx).plugins {
            if arrived {
                self.forget_guests(cx);
            }
            self.plugins = app::settings(cx).plugins.clone();
            self.plugins_changed(window, cx);
        }
        let editor = app::settings(cx).editor.clone();
        for view in self.note_views() {
            view.update(cx, |view, cx| view.set_appearance(editor.clone(), cx));
        }
        if app::settings(cx).autosave {
            for id in self.tab_ids() {
                self.schedule_save(id, window, cx);
            }
        }
        cx.notify();
    }
}
