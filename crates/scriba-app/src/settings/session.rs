//! Estado de sessão guardado nas preferências: painéis, abas, histórico e janela.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::folds::{self, FoldedNotes};

/// Um painel de abas salvo; os caminhos são relativos ao vault, com `/`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PaneSession {
    pub tabs: Vec<String>,
    pub active: usize,
    /// Caminhos das notas fixadas, na ordem das abas.
    pub pinned: Vec<String>,
    /// Pilha de notas visitadas, da mais antiga à mais nova.
    pub history: Vec<HistoryEntry>,
    /// Entrada atual de `history`.
    pub history_at: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HistoryEntry {
    pub path: String,
    pub cursor: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VaultSession {
    pub panes: Vec<PaneSession>,
    pub active_pane: usize,
    /// Pastas abertas na árvore.
    pub expanded: Vec<String>,
    /// Linhas dobradas por nota (Decisão 6).
    #[serde(deserialize_with = "folds::lenient_folds")]
    pub folds: FoldedNotes,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub maximized: bool,
}
