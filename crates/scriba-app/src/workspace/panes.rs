//! Abas divididas em painéis lado a lado, sem nada de interface.

use super::history::History;

/// No máximo tantos painéis lado a lado.
pub const MAX_PANES: usize = 3;

pub struct Pane<T> {
    pub items: Vec<T>,
    pub active: usize,
    /// Notas visitadas neste painel; some junto com ele.
    pub history: History,
}

/// Há sempre pelo menos um painel, e `active_pane` aponta para um existente.
pub struct Panes<T> {
    panes: Vec<Pane<T>>,
    active_pane: usize,
}

impl<T> Default for Panes<T> {
    fn default() -> Self {
        Self {
            panes: vec![Pane {
                items: Vec::new(),
                active: 0,
                history: History::default(),
            }],
            active_pane: 0,
        }
    }
}

impl<T> Panes<T> {
    pub fn panes(&self) -> &[Pane<T>] {
        &self.panes
    }

    pub fn active_pane(&self) -> usize {
        self.active_pane
    }

    pub fn is_empty(&self) -> bool {
        self.panes.iter().all(|pane| pane.items.is_empty())
    }

    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.panes.iter().flat_map(|pane| pane.items.iter())
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.panes.iter_mut().flat_map(|pane| pane.items.iter_mut())
    }

    /// A aba visível do painel em foco.
    pub fn active(&self) -> Option<&T> {
        self.get(self.active_pane, self.panes[self.active_pane].active)
    }

    pub fn get(&self, pane: usize, index: usize) -> Option<&T> {
        self.panes.get(pane)?.items.get(index)
    }

    /// Posição `(painel, aba)` do primeiro item que satisfaz `matches`.
    pub fn position(&self, matches: impl Fn(&T) -> bool) -> Option<(usize, usize)> {
        self.panes.iter().enumerate().find_map(|(pane, tabs)| {
            let index = tabs.items.iter().position(&matches)?;
            Some((pane, index))
        })
    }

    /// A pilha de navegação do painel em foco.
    pub fn history_mut(&mut self) -> &mut History {
        &mut self.panes[self.active_pane].history
    }

    pub fn histories_mut(&mut self) -> impl Iterator<Item = &mut History> {
        self.panes.iter_mut().map(|pane| &mut pane.history)
    }

    pub fn focus_pane(&mut self, pane: usize) {
        if pane < self.panes.len() {
            self.active_pane = pane;
        }
    }

    pub fn activate(&mut self, pane: usize, index: usize) {
        if let Some(tabs) = self.panes.get_mut(pane)
            && index < tabs.items.len()
        {
            tabs.active = index;
            self.active_pane = pane;
        }
    }

    /// Acrescenta no painel em foco, depois das outras abas, e ativa.
    pub fn push(&mut self, item: T) {
        let pane = &mut self.panes[self.active_pane];
        pane.items.push(item);
        pane.active = pane.items.len() - 1;
    }

    /// Fecha uma aba; um painel que fica vazio some (menos o último).
    pub fn close(&mut self, pane: usize, index: usize) -> Option<T> {
        self.get(pane, index)?;
        let item = self.take(pane, index);
        self.drop_if_empty(pane);
        Some(item)
    }

    /// Arrasta uma aba para a posição `to_index` do painel `to_pane`.
    pub fn move_tab(&mut self, from: (usize, usize), to_pane: usize, to_index: usize) {
        if self.get(from.0, from.1).is_none() || to_pane >= self.panes.len() {
            return;
        }
        let item = self.take(from.0, from.1);
        let target = &mut self.panes[to_pane];
        let index = to_index.min(target.items.len());
        target.items.insert(index, item);
        target.active = index;
        self.active_pane = to_pane;
        if from.0 != to_pane {
            self.drop_if_empty(from.0);
        }
    }

    /// Ctrl+Tab: a próxima (ou anterior) aba do painel em foco, dando a volta.
    pub fn cycle(&mut self, forward: bool) {
        let pane = &mut self.panes[self.active_pane];
        let count = pane.items.len();
        if count > 1 {
            let step = if forward { 1 } else { count - 1 };
            pane.active = (pane.active + step) % count;
        }
    }

    /// Move a aba ativa para um novo painel à direita.
    pub fn split_right(&mut self) -> bool {
        let pane = self.active_pane;
        if self.panes.len() >= MAX_PANES || self.panes[pane].items.len() < 2 {
            return false;
        }
        let item = self.take(pane, self.panes[pane].active);
        self.active_pane = pane + 1;
        self.panes.insert(
            self.active_pane,
            Pane {
                items: vec![item],
                active: 0,
                history: History::default(),
            },
        );
        true
    }

    /// Abre um painel vazio à direita do que está em foco, para receber abas
    /// ao restaurar uma sessão. Só quando o atual já tem alguma.
    pub fn add_pane(&mut self) -> bool {
        if self.panes.len() >= MAX_PANES || self.panes[self.active_pane].items.is_empty() {
            return false;
        }
        self.active_pane += 1;
        self.panes.insert(
            self.active_pane,
            Pane {
                items: Vec::new(),
                active: 0,
                history: History::default(),
            },
        );
        true
    }

    /// Descarta um painel que ficou vazio.
    pub fn prune(&mut self) {
        for pane in (0..self.panes.len()).rev() {
            self.drop_if_empty(pane);
        }
    }

    /// Remove uma aba mantendo a ativa; o índice precisa existir.
    fn take(&mut self, pane: usize, index: usize) -> T {
        let tabs = &mut self.panes[pane];
        let item = tabs.items.remove(index);
        if index < tabs.active || tabs.active >= tabs.items.len() {
            tabs.active = tabs.active.saturating_sub(1);
        }
        item
    }

    fn drop_if_empty(&mut self, pane: usize) {
        if self.panes.len() > 1 && self.panes[pane].items.is_empty() {
            self.panes.remove(pane);
            if self.active_pane > pane || self.active_pane == self.panes.len() {
                self.active_pane -= 1;
            }
        }
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scriba_core::vault::VaultPath;

    fn tabs(panes: &Panes<char>) -> Vec<(String, usize)> {
        panes
            .panes()
            .iter()
            .map(|pane| (pane.items.iter().collect(), pane.active))
            .collect()
    }

    fn open(items: &str) -> Panes<char> {
        let mut panes = Panes::default();
        for item in items.chars() {
            panes.push(item);
        }
        panes
    }

    fn state(list: &[(&str, usize)]) -> Vec<(String, usize)> {
        list.iter()
            .map(|(items, active)| (items.to_string(), *active))
            .collect()
    }

    #[test]
    fn a_new_workspace_has_one_empty_pane() {
        let panes = Panes::<char>::default();
        assert!(panes.is_empty());
        assert_eq!(panes.active(), None);
        assert_eq!(panes.panes().len(), 1);
        assert_eq!(panes.position(|_| true), None);
    }

    #[test]
    fn pushed_tabs_become_active() {
        let panes = open("abc");
        assert_eq!(panes.active(), Some(&'c'));
        assert_eq!(tabs(&panes), state(&[("abc", 2)]));
        assert_eq!(panes.position(|&item| item == 'b'), Some((0, 1)));
    }

    #[test]
    fn closing_keeps_a_sensible_tab_active() {
        let mut panes = open("abcd");
        panes.activate(0, 1);
        assert_eq!(panes.close(0, 3), Some('d'));
        assert_eq!(panes.active(), Some(&'b'));
        assert_eq!(panes.close(0, 0), Some('a'));
        assert_eq!(panes.active(), Some(&'b'));
        assert_eq!(panes.close(0, 0), Some('b'));
        assert_eq!(panes.active(), Some(&'c'));
        assert_eq!(panes.close(0, 0), Some('c'));
        assert!(panes.is_empty());
        assert_eq!(panes.close(0, 0), None);
        assert_eq!(panes.close(7, 0), None);
    }

    #[test]
    fn closing_the_active_last_tab_selects_the_previous_one() {
        let mut panes = open("abc");
        panes.close(0, 2);
        assert_eq!(panes.active(), Some(&'b'));
    }

    #[test]
    fn ctrl_tab_wraps_around() {
        let mut panes = open("abc");
        panes.cycle(true);
        assert_eq!(panes.active(), Some(&'a'));
        panes.cycle(false);
        assert_eq!(panes.active(), Some(&'c'));
        let mut empty = Panes::<char>::default();
        empty.cycle(true);
        assert_eq!(empty.active(), None);
    }

    #[test]
    fn tabs_can_be_reordered() {
        let mut panes = open("abc");
        panes.move_tab((0, 0), 0, 2);
        assert_eq!(tabs(&panes), state(&[("bca", 2)]));
        panes.move_tab((0, 2), 0, 0);
        assert_eq!(tabs(&panes), state(&[("abc", 0)]));
        panes.move_tab((0, 9), 0, 0);
        panes.move_tab((0, 0), 9, 0);
        assert_eq!(tabs(&panes), state(&[("abc", 0)]));
    }

    #[test]
    fn splitting_moves_the_active_tab_to_the_right() {
        let mut panes = open("abc");
        assert!(panes.split_right());
        assert_eq!(tabs(&panes), state(&[("ab", 1), ("c", 0)]));
        assert_eq!(panes.active_pane(), 1);
        // Um painel com uma aba só não tem o que dividir.
        assert!(!panes.split_right());
        panes.focus_pane(0);
        assert!(panes.split_right());
        assert_eq!(tabs(&panes), state(&[("a", 0), ("b", 0), ("c", 0)]));
        panes.push('d');
        assert!(!panes.split_right(), "limite de {MAX_PANES}");
    }

    #[test]
    fn an_emptied_pane_disappears_and_focus_stays_valid() {
        let mut panes = open("ab");
        panes.split_right();
        assert_eq!(panes.close(1, 0), Some('b'));
        assert_eq!(tabs(&panes), state(&[("a", 0)]));
        assert_eq!(panes.active_pane(), 0);
    }

    #[test]
    fn dragging_the_only_tab_of_a_pane_merges_the_panes() {
        let mut panes = open("abc");
        panes.split_right();
        panes.move_tab((1, 0), 0, 0);
        assert_eq!(tabs(&panes), state(&[("cab", 0)]));
        assert_eq!(panes.active_pane(), 0);
    }

    #[test]
    fn a_drag_between_panes_inserts_at_the_target() {
        let mut panes = open("abcd");
        panes.split_right();
        panes.move_tab((0, 0), 1, 9);
        assert_eq!(tabs(&panes), state(&[("bc", 1), ("da", 1)]));
        assert_eq!(panes.active_pane(), 1);
    }

    #[test]
    fn each_pane_keeps_its_own_history() {
        let note = |name: &str| VaultPath::new(name).expect("caminho válido");
        let mut panes = open("ab");
        panes.panes[0].history.visit(note("a.md"), 0);
        assert!(panes.split_right());
        assert!(panes.panes[1].history.back(0).is_none());
        panes.panes[1].history.visit(note("b.md"), 0);
        panes.panes[1].history.visit(note("c.md"), 0);
        assert!(panes.panes[0].history.back(0).is_none());
        panes.move_tab((1, 0), 0, 0);
        assert_eq!(panes.panes().len(), 1);
        assert!(panes.panes[0].history.back(0).is_none());
        assert!(panes.close(0, 0).is_some());
        assert!(panes.close(0, 0).is_some());
        assert!(panes.panes[0].history.back(0).is_none());
    }
}
