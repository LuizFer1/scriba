//! Estado de sessão guardado nas preferências: painéis, abas, histórico e janela.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::folds::{self, FoldedNotes};
use super::lenient;
use super::recent::RecentNotes;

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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VaultSession {
    pub panes: Vec<PaneSession>,
    pub active_pane: usize,
    /// Pastas abertas na árvore.
    pub expanded: Vec<String>,
    /// Linhas dobradas por nota (Decisão 6).
    #[serde(deserialize_with = "folds::lenient_folds")]
    pub folds: FoldedNotes,
    /// Barra lateral esquerda aberta; sessões antigas a abrem.
    #[serde(deserialize_with = "super::lenient_true")]
    pub left_open: bool,
    /// Painel direito aberto; `None` até o usuário escolher: abre em janela larga.
    pub right_open: Option<bool>,
    /// Id da vista da barra esquerda.
    pub left_view: String,
    /// Id da vista do painel direito.
    pub right_view: Option<String>,
    /// Notas abertas por último, para o painel sem nota.
    #[serde(deserialize_with = "lenient")]
    pub recent: RecentNotes,
    /// Buscas feitas, da mais recente à mais antiga.
    #[serde(deserialize_with = "lenient")]
    pub searches: Vec<String>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

// À mão: o `Default` derivado daria `left_open = false`.
impl Default for VaultSession {
    fn default() -> Self {
        Self {
            panes: Vec::new(),
            active_pane: 0,
            expanded: Vec::new(),
            folds: FoldedNotes::default(),
            left_open: true,
            right_open: None,
            left_view: "files".into(),
            right_view: None,
            recent: RecentNotes::default(),
            searches: Vec::new(),
            unknown: Map::new(),
        }
    }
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
