//! Dobras do editor: o estado vale em qualquer modo, mas só aparece no Live e
//! na Leitura. O texto nunca muda; dobrar só esconde unidades.

use std::ops::Range;

use gpui_kit::*;
use scriba_core::preview::{self, CalloutFold, Unit, UnitKind};

use super::{EditorMode, MarkdownEditor, MarkdownEditorEvent};

/// As dobras ativas, guardadas pelo início, em bytes, da unidade que as abre.
#[derive(Default)]
pub(super) struct Folds {
    starts: Vec<usize>,
    /// As linhas dobradas da última vez que se avisou [`MarkdownEditorEvent::FoldsChanged`].
    reported: Vec<usize>,
    /// Callouts cujo estado foi invertido por clique, com o sinal escrito que
    /// o clique inverteu: editar o sinal desfaz o clique. Não vai para a
    /// sessão e é refeito a cada `set_text`.
    flipped: Vec<(usize, CalloutFold)>,
    /// Por unidade: se alguma dobra a esconde.
    hidden: Vec<bool>,
}

impl Folds {
    /// Desloca as dobras e os cliques para o texto novo.
    pub(super) fn shift(&mut self, old: &str, new: &str, units: &[Unit]) {
        shift_starts(&mut self.starts, |start| start, old, new, units);
        shift_starts(&mut self.flipped, |(start, _)| start, old, new, units);
    }

    /// Esquece os cliques nos callouts: vale de novo o que está escrito.
    pub(super) fn reset_callouts(&mut self) {
        self.flipped.clear();
    }

    /// Descarta as dobras cujo cabeçalho deixou de ser dobrável e recalcula as
    /// unidades escondidas. Devolve o intervalo de unidades que mudou.
    pub(super) fn refresh(&mut self, source: &str, units: &[Unit]) -> Option<Range<usize>> {
        let mut hidden = vec![false; units.len()];
        self.starts.retain(|start| {
            let found = units.binary_search_by_key(start, |unit| unit.range.start);
            let range = found
                .ok()
                .and_then(|ix| preview::fold_range(source, units, ix));
            if let Some(slice) = range
                .as_ref()
                .and_then(|range| hidden.get_mut(range.clone()))
            {
                slice.fill(true);
            }
            range.is_some()
        });
        self.flipped.retain(|(start, fold)| {
            units
                .binary_search_by_key(start, |unit| unit.range.start)
                .ok()
                .and_then(|ix| units.get(ix))
                .is_some_and(|unit| {
                    matches!(&unit.kind, UnitKind::CalloutTitle(header) if header.fold == *fold)
                })
        });
        for (ix, unit) in units.iter().enumerate() {
            let range = self
                .callout_folded(unit)
                .then(|| preview::fold_range(source, units, ix))
                .flatten();
            if let Some(slice) = range.and_then(|range| hidden.get_mut(range)) {
                slice.fill(true);
            }
        }
        let old = std::mem::replace(&mut self.hidden, hidden);
        if old.len() != self.hidden.len() {
            return (old.contains(&true) || self.hidden.contains(&true))
                .then_some(0..self.hidden.len());
        }
        let changed = |(_, (a, b)): &(usize, (&bool, &bool))| a != b;
        let pairs = old.iter().zip(&self.hidden).enumerate();
        let first = pairs.clone().find(changed)?.0;
        let last = pairs.rev().find(changed)?.0;
        Some(first..last + 1)
    }

    /// Um callout nasce como está escrito (`-` recolhido); o clique inverte.
    fn callout_folded(&self, unit: &Unit) -> bool {
        let UnitKind::CalloutTitle(header) = &unit.kind else {
            return false;
        };
        let written = header.fold == CalloutFold::Closed;
        written != self.flipped.contains(&(unit.range.start, header.fold))
    }

    /// Inverte o estado escrito do callout `unit`.
    fn flip_callout(&mut self, unit: &Unit) {
        let UnitKind::CalloutTitle(header) = &unit.kind else {
            return;
        };
        let entry = (unit.range.start, header.fold);
        match self.flipped.iter().position(|item| *item == entry) {
            Some(at) => {
                self.flipped.remove(at);
            }
            None => self.flipped.push(entry),
        }
    }

    /// Abre o callout recolhido que esconde a unidade `ix`. Devolve se abriu.
    fn open_callout_over(&mut self, source: &str, units: &[Unit], ix: usize) -> bool {
        let found = units.iter().enumerate().take(ix).rev().find(|(jx, unit)| {
            self.callout_folded(unit)
                && preview::fold_range(source, units, *jx).is_some_and(|r| r.contains(&ix))
        });
        let Some((_, unit)) = found else {
            return false;
        };
        self.flip_callout(unit);
        true
    }

    /// Dobrada: por clique no título, ou por callout que esconde algo.
    pub(super) fn is_folded(&self, ix: usize, unit: &Unit) -> bool {
        self.starts.contains(&unit.range.start)
            || (matches!(unit.kind, UnitKind::CalloutTitle(_))
                && self.hidden.get(ix + 1) == Some(&true))
    }
}

/// Desloca as dobras para o texto novo. O trecho trocado sai do prefixo e
/// do sufixo comuns; uma dobra cujo marcador ou cuja linha entra nele é
/// descartada (o prefixo comum pode emprestar o `#` do título seguinte).
fn shift_starts<T>(
    items: &mut Vec<T>,
    start_of: impl Fn(&mut T) -> &mut usize,
    old: &str,
    new: &str,
    units: &[Unit],
) {
    if items.is_empty() {
        return;
    }
    let (old_bytes, new_bytes) = (old.as_bytes(), new.as_bytes());
    let prefix = old_bytes
        .iter()
        .zip(new_bytes)
        .take_while(|(a, b)| a == b)
        .count();
    let suffix = old_bytes
        .iter()
        .rev()
        .zip(new_bytes.iter().rev())
        .take(old_bytes.len().min(new_bytes.len()) - prefix)
        .take_while(|(a, b)| a == b)
        .count();
    let replaced_end = old_bytes.len() - suffix;
    items.retain_mut(|item| {
        let start = start_of(item);
        if *start >= replaced_end {
            *start = (*start + new_bytes.len()).saturating_sub(old_bytes.len());
            true
        } else {
            let line_end = old_bytes
                .get(*start..)
                .and_then(|rest| rest.iter().position(|byte| *byte == b'\n'))
                .map_or(old_bytes.len(), |end| *start + end);
            let marker = units
                .binary_search_by_key(&*start, |unit| unit.range.start)
                .ok()
                .and_then(|ix| units.get(ix))
                .map_or(usize::MAX, |unit| unit.prefix_len(old));
            prefix >= start.saturating_add(marker)
                && (replaced_end <= line_end || prefix > line_end)
        }
    });
}

impl MarkdownEditor {
    /// Dobra ou desdobra o título (ou callout) da unidade `ix`.
    pub(super) fn toggle_fold(&mut self, ix: usize, cx: &mut Context<Self>) {
        let Some(unit) = self.units.get(ix) else {
            return;
        };
        let start = unit.range.start;
        if matches!(unit.kind, UnitKind::CalloutTitle(_)) {
            if preview::is_foldable(&self.source, &self.units, ix) {
                self.folds.flip_callout(unit);
            }
        } else if self.folds.is_folded(ix, unit) {
            self.folds.starts.retain(|folded| *folded != start);
        } else if preview::is_foldable(&self.source, &self.units, ix) {
            self.folds.starts.push(start);
        }
        self.refresh_folds();
        // O cursor não fica numa unidade escondida.
        if self.is_hidden(preview::unit_at(&self.units, self.cursor())) {
            self.buffer.set_selection(start, start);
            self.after_move(cx);
        }
        self.notify_folds(cx);
        cx.notify();
    }

    /// Dobra todos os títulos que têm o que esconder.
    pub fn fold_all(&mut self, cx: &mut Context<Self>) {
        let (source, units) = (&self.source, &self.units);
        let starts = units
            .iter()
            .enumerate()
            .filter(|(ix, u)| {
                matches!(u.kind, UnitKind::Heading(_)) && preview::is_foldable(source, units, *ix)
            })
            .map(|(_, u)| u.range.start)
            .collect();
        self.folds.starts = starts;
        self.after_fold_change(cx);
    }

    /// Abre todas as dobras de títulos.
    pub fn unfold_all(&mut self, cx: &mut Context<Self>) {
        self.folds.starts.clear();
        self.after_fold_change(cx);
    }

    /// Dobra ou desdobra a seção (ou o callout) mais próxima do cursor.
    pub fn toggle_fold_at_cursor(&mut self, cx: &mut Context<Self>) {
        let at = preview::unit_at(&self.units, self.cursor());
        let (source, units) = (&self.source, &self.units);
        let found = (0..=at).rev().find(|ix| {
            preview::fold_range(source, units, *ix)
                .is_some_and(|range| *ix == at || range.contains(&at))
        });
        if let Some(ix) = found {
            self.toggle_fold(ix, cx);
        }
    }

    /// Quantas unidades as dobras escondem agora.
    pub fn hidden_count(&self) -> usize {
        (0..self.units.len())
            .filter(|ix| self.is_hidden(*ix))
            .count()
    }

    fn after_fold_change(&mut self, cx: &mut Context<Self>) {
        self.refresh_folds();
        if self.cursor_in_fold() {
            // O cursor sobe para a dobra que o esconde.
            let to = self.skip_hidden(self.cursor(), false);
            self.buffer.set_selection(to, to);
            self.after_move(cx);
        }
        self.notify_folds(cx);
        cx.notify();
    }

    /// As linhas (a partir de 0) dos títulos dobrados, em ordem.
    pub fn folded_lines(&self) -> Vec<usize> {
        let mut starts = self.folds.starts.clone();
        starts.sort_unstable();
        let (mut line, mut at) = (0, 0);
        starts
            .into_iter()
            .map(|start| {
                line += self
                    .source
                    .get(at..start)
                    .unwrap_or("")
                    .matches('\n')
                    .count();
                at = start;
                line
            })
            .collect()
    }

    /// Dobra os títulos e itens de lista nas `lines`; as que deixaram de ser dobráveis
    /// são descartadas. Não avisa [`MarkdownEditorEvent::FoldsChanged`].
    pub fn set_folded_lines(&mut self, lines: &[usize], cx: &mut Context<Self>) {
        let (source, units) = (&self.source, &self.units);
        let mut line = 0;
        let mut at = 0;
        let mut starts = Vec::new();
        for (ix, unit) in units.iter().enumerate() {
            let start = unit.range.start;
            line += source.get(at..start).unwrap_or("").matches('\n').count();
            at = start;
            if lines.contains(&line)
                && !matches!(unit.kind, UnitKind::CalloutTitle(_))
                && preview::is_foldable(source, units, ix)
            {
                starts.push(start);
            }
        }
        self.folds.starts = starts;
        self.refresh_folds();
        self.folds.reported = self.folded_lines();
        cx.notify();
    }

    /// Avisa quando as linhas dobradas mudaram desde o último aviso.
    pub(super) fn notify_folds(&mut self, cx: &mut Context<Self>) {
        let lines = self.folded_lines();
        if lines != self.folds.reported {
            self.folds.reported = lines.clone();
            cx.emit(MarkdownEditorEvent::FoldsChanged(lines));
        }
    }

    /// Recalcula o que as dobras escondem e remede o que mudou.
    pub(super) fn refresh_folds(&mut self) {
        if let Some(changed) = self.folds.refresh(&self.source, &self.units) {
            self.list.remeasure_items(changed);
        }
    }

    /// Abre as dobras e os callouts que escondem `offset`: todo movimento
    /// programático (busca, link, desfazer, ir para) deixa o destino visível.
    pub(super) fn reveal(&mut self, offset: usize) {
        let ix = preview::unit_at(&self.units, offset);
        if !self.is_hidden(ix) {
            return;
        }
        let (source, units) = (&self.source, &self.units);
        let covers = |start: &usize| {
            let found = units.binary_search_by_key(start, |unit| unit.range.start);
            found
                .ok()
                .and_then(|jx| preview::fold_range(source, units, jx))
                .is_some_and(|range| range.contains(&ix))
        };
        self.folds.starts.retain(|start| !covers(start));
        while self.folds.open_callout_over(source, units, ix) {}
        self.refresh_folds();
    }

    /// Se o cursor ficou numa unidade escondida (digitar, desfazer,
    /// recarregar), abre a dobra: o cursor nunca escreve às cegas.
    pub(super) fn reveal_cursor(&mut self) {
        self.reveal(self.cursor());
    }

    /// A unidade visível mais próxima de `from`, para baixo ou para cima.
    pub(super) fn next_visible(&self, from: usize, down: bool) -> Option<usize> {
        if down {
            (from + 1..self.units.len()).find(|ix| !self.is_hidden(*ix))
        } else {
            (0..from).rev().find(|ix| !self.is_hidden(*ix))
        }
    }

    /// Tira `offset` de dentro de uma dobra: para a borda de baixo ao descer,
    /// para o fim do título ao subir (ou se não há nada visível abaixo).
    pub(super) fn skip_hidden(&self, offset: usize, down: bool) -> usize {
        let unit = preview::unit_at(&self.units, offset);
        if !self.is_hidden(unit) {
            return offset;
        }
        let text = self.buffer.text();
        let below = self.next_visible(unit, true).filter(|_| down);
        match below.or(self.next_visible(unit, false)) {
            Some(ix) if below.is_some() => {
                let unit = &self.units[ix];
                unit.range.start + unit.prefix_len(text)
            }
            Some(ix) => self.units[ix].body(text).end,
            None => offset,
        }
    }

    /// Se o cursor está numa unidade escondida por uma dobra.
    pub fn cursor_in_fold(&self) -> bool {
        self.is_hidden(preview::unit_at(&self.units, self.cursor()))
    }

    /// Se a unidade está escondida por uma dobra. Na Fonte nada some.
    pub(super) fn is_hidden(&self, ix: usize) -> bool {
        self.mode != EditorMode::Source && self.folds.hidden.get(ix) == Some(&true)
    }
}

#[cfg(test)]
mod tests {
    use super::{CalloutFold, Folds, preview};

    const NOTE: &str = "intro\n\n## A\n\ntexto\n\n## B\n\nfim\n";

    fn folded(note: &str, at: usize) -> Folds {
        let mut folds = Folds {
            starts: vec![at],
            ..Folds::default()
        };
        folds.refresh(note, &preview::units(note));
        folds
    }

    fn edit(folds: &mut Folds, old: &str, at: usize, cut: usize, put: &str) -> String {
        let new = format!("{}{put}{}", &old[..at], &old[at + cut..]);
        folds.shift(old, &new, &preview::units(old));
        folds.refresh(&new, &preview::units(&new));
        new
    }

    #[test]
    fn insertion_before_moves_the_fold() {
        let mut folds = folded(NOTE, 7);
        assert_eq!(folds.starts, [7]);
        edit(&mut folds, NOTE, 0, 0, "xx");
        assert_eq!(folds.starts, [9]);
    }

    #[test]
    fn removal_before_moves_the_fold() {
        let mut folds = folded(NOTE, 7);
        edit(&mut folds, NOTE, 0, 2, "");
        assert_eq!(folds.starts, [5]);
    }

    #[test]
    fn editing_inside_or_after_keeps_the_fold() {
        let mut folds = folded(NOTE, 7);
        let next = edit(&mut folds, NOTE, 14, 0, "mais ");
        assert_eq!(folds.starts, [7]);
        let next = edit(&mut folds, &next, 15, 1, "");
        assert_eq!(folds.starts, [7]);
        edit(&mut folds, &next, next.len() - 1, 0, "!");
        assert_eq!(folds.starts, [7]);
    }

    #[test]
    fn deleting_a_heading_never_hands_the_fold_to_the_next() {
        let note = "# A\n## B\n\nb\n";
        let mut folds = folded(note, 0);
        edit(&mut folds, note, 0, 4, "");
        assert!(folds.starts.is_empty());
        let note = "## A\n\ntexto\n\n## B\n\nb\n";
        let mut folds = folded(note, 0);
        edit(&mut folds, note, 0, 13, "");
        assert!(folds.starts.is_empty());
    }

    #[test]
    fn typing_in_the_title_keeps_the_fold() {
        let mut folds = folded(NOTE, 7);
        edit(&mut folds, NOTE, 11, 0, "x");
        assert_eq!(folds.starts, [7]);
    }

    #[test]
    fn deleting_the_title_drops_the_fold() {
        let mut folds = folded(NOTE, 7);
        edit(&mut folds, NOTE, 7, 5, "");
        assert!(folds.starts.is_empty());
    }

    #[test]
    fn refresh_without_folds_reports_nothing() {
        let mut folds = Folds::default();
        folds.refresh(NOTE, &preview::units(NOTE));
        let shorter = "intro\n";
        assert_eq!(folds.refresh(shorter, &preview::units(shorter)), None);
    }

    #[test]
    fn joining_the_next_line_into_the_title_drops_the_fold() {
        let note = "## A\ntexto\n";
        let mut folds = folded(note, 0);
        edit(&mut folds, note, 4, 1, "");
        assert!(folds.starts.is_empty());
    }

    #[test]
    fn changing_the_level_drops_the_fold() {
        let mut folds = folded(NOTE, 7);
        edit(&mut folds, NOTE, 9, 0, "#");
        assert!(folds.starts.is_empty());
    }

    /// Limite conhecido: o deslocamento compara textos, então ao apagar uma
    /// seção cujo título é idêntico ao seguinte, a dobra passa para o segundo.
    #[test]
    fn identical_titles_hand_the_fold_over() {
        let note = "## A\n\nx\n\n## A\n\ny\n";
        let mut folds = folded(note, 0);
        edit(&mut folds, note, 0, 9, "");
        assert_eq!(folds.starts, [0]);
    }

    #[test]
    fn shifting_compares_texts_not_the_selection() {
        let mut folds = folded(NOTE, 7);
        // A troca é sempre a mesma, estando o cursor onde estiver.
        folds.shift(NOTE, &format!("ab{NOTE}"), &preview::units(NOTE));
        assert_eq!(folds.starts, [9]);
    }

    const CALLOUT: &str = "x\n\n> [!note]- T\n> corpo\n";

    fn flipped(note: &str) -> Folds {
        let mut folds = Folds {
            flipped: vec![(3, CalloutFold::Closed)],
            ..Folds::default()
        };
        folds.refresh(note, &preview::units(note));
        folds
    }

    #[test]
    fn a_click_follows_the_callout_when_text_is_added_before() {
        let mut folds = flipped(CALLOUT);
        assert_eq!(folds.flipped.len(), 1);
        edit(&mut folds, CALLOUT, 0, 0, "yy");
        assert_eq!(folds.flipped, [(5, CalloutFold::Closed)]);
    }

    #[test]
    fn deleting_the_sign_or_the_callout_drops_the_click() {
        let mut folds = flipped(CALLOUT);
        let at = CALLOUT.find("]-").unwrap() + 1;
        edit(&mut folds, CALLOUT, at, 1, "");
        assert!(folds.flipped.is_empty());
        let mut folds = flipped(CALLOUT);
        edit(&mut folds, CALLOUT, 3, 12, "");
        assert!(folds.flipped.is_empty());
    }
}
