//! As linhas da aba da diferença, sem janela.

use std::ops::RangeInclusive;

use crate::{Hunk, Line};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DiffRow {
    /// Linhas iguais puladas.
    Equal(u32),
    Line(Line),
}

pub(crate) fn rows(hunks: &[Hunk]) -> Vec<DiffRow> {
    let mut rows = Vec::new();
    for hunk in hunks {
        if hunk.skipped > 0 {
            rows.push(DiffRow::Equal(hunk.skipped));
        }
        rows.extend(hunk.lines.iter().cloned().map(DiffRow::Line));
    }
    rows
}

/// Fica com as primeiras `max` e diz quantas linhas do texto saíram.
pub(crate) fn cut(rows: &mut Vec<DiffRow>, max: usize) -> usize {
    let left_out = rows.drain(max.min(rows.len())..).map(|row| match row {
        DiffRow::Equal(count) => count as usize,
        DiffRow::Line(_) => 1,
    });
    left_out.sum()
}

/// Quantas linhas entraram e quantas saíram.
pub(crate) fn counts(rows: &[DiffRow]) -> (usize, usize) {
    let lines = rows.iter().filter_map(line);
    lines.fold((0, 0), |(added, removed), line| {
        (
            added + usize::from(line.old.is_none()),
            removed + usize::from(line.new.is_none()),
        )
    })
}

/// A linha da nota de hoje para a linha `at`: a dela ou, se saiu, a seguinte
/// que ficou; no fim do arquivo, a anterior.
pub(crate) fn note_line(rows: &[DiffRow], at: usize) -> Option<usize> {
    let new = |row: &DiffRow| line(row).and_then(|line| line.new);
    let after = rows.iter().skip(at).find_map(new);
    let before = || rows.iter().take(at).rev().find_map(new);
    after.or_else(before).map(|number| number as usize)
}

/// O texto das linhas escolhidas, sem números nem sinais.
pub(crate) fn text_of(rows: &[DiffRow], chosen: RangeInclusive<usize>) -> String {
    let count = chosen.end() - chosen.start() + 1;
    let lines = rows.iter().skip(*chosen.start()).take(count);
    let texts: Vec<&str> = lines.filter_map(line).map(|l| l.text.as_str()).collect();
    texts.join("\n")
}

fn line(row: &DiffRow) -> Option<&Line> {
    match row {
        DiffRow::Line(line) => Some(line),
        DiffRow::Equal(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{DiffRow, counts, cut, note_line, rows, text_of};
    use crate::{Hunk, Line};

    #[test]
    fn a_removed_line_leads_to_the_next_one_that_stayed() {
        let line = |old, new, text: &str| Line {
            old,
            new,
            text: text.to_owned(),
        };
        let hunk = Hunk {
            skipped: 3,
            lines: vec![
                line(Some(4), Some(4), "a"),
                line(Some(5), None, "saiu"),
                line(None, Some(5), "entrou"),
                line(Some(6), None, "fim"),
            ],
        };
        let mut rows = rows(&[hunk]);

        assert_eq!(rows.first(), Some(&DiffRow::Equal(3)));
        assert_eq!(counts(&rows), (1, 2));
        assert_eq!(note_line(&rows, 2), Some(5));
        assert_eq!(note_line(&rows, 4), Some(5));
        assert_eq!(text_of(&rows, 0..=2), "a\nsaiu");
        assert_eq!(cut(&mut rows, 9), 0);
        rows.push(DiffRow::Equal(7));
        assert_eq!(cut(&mut rows, 3), 9);
        assert_eq!(rows.len(), 3);
    }
}
