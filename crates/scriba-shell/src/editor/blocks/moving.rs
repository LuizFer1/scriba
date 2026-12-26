//! Mover itens de lista com os filhos: por Alt+Cima/Baixo e arrastando a alça.

use std::ops::Range;

use super::*;

/// Quantas quebras de linha vêm antes de `offset`; com `offset` no fim de um
/// texto sem quebra final, conta também a última linha.
fn line_index(text: &str, offset: usize) -> usize {
    let lines = text[..offset].matches('\n').count();
    lines + usize::from(offset == text.len() && !text.ends_with('\n') && !text.is_empty())
}

/// O trecho a cortar do item; a última linha sem quebra leva a de antes.
fn cut_range(text: &str, item: &Range<usize>, eol: &str) -> Option<Range<usize>> {
    match text[item.end..].starts_with(eol) {
        true => Some(item.start..item.end + eol.len()),
        false => Some(item.start.checked_sub(eol.len())?..item.end),
    }
}

/// Onde entra o item no texto sem ele, na linha `line`, e com que quebras.
fn insert_point<'a>(text: &str, line: usize, eol: &'a str) -> (usize, &'a str, &'a str) {
    let at = text.split_inclusive('\n').take(line).map(str::len).sum();
    match text.ends_with('\n') || at < text.len() {
        true => (at, "", eol),
        false => (at, eol, ""),
    }
}

/// A lista do item segue a contagem (`n` depois do irmão de cima, antes do de
/// baixo)? Uma lista numerada de outro jeito não é renumerada.
fn in_sequence(buffer: &Buffer, item: &Range<usize>, first: &Level, n: u64) -> bool {
    let near = |up| sibling(buffer, item, first, up).and_then(|s| number(&line(buffer, s.start).1));
    near(false).is_none_or(|next| next == n.saturating_add(1))
        && near(true).is_none_or(|previous| previous.saturating_add(1) == n)
}

/// Leva o item `item` (linhas inteiras, com os filhos) para antes de `dest`,
/// com o recuo `indent`, e renumera as listas atingidas. Devolve onde o item
/// começa no texto novo; `None` se `dest` cai dentro dele.
fn relocate_in(work: &mut Buffer, item: Range<usize>, dest: usize, indent: &str) -> Option<usize> {
    if (item.start..=item.end).contains(&dest) {
        return None;
    }
    let (eol, old) = (work.eol(), indent_of(work, item.start));
    let first = level(work, work.line_at(item.start));
    let n = number(&line(work, item.start).1);
    let sequence = n.filter(|&n| in_sequence(work, &item, &first, n));
    let text = work.text();
    let moved = text[item.clone()]
        .split('\n')
        .map(|line| reindent(line, &old, indent))
        .collect::<Vec<_>>()
        .join("\n");
    let (index, lines) = (
        line_index(text, item.start),
        moved.matches('\n').count() + 1,
    );
    let target = line_index(text, dest);
    let cut = cut_range(text, &item, eol)?;
    if let Some(n) = sequence {
        work.set_selection(item.start, item.start);
        renumber(work, first.indent, first.quote, n.saturating_add(1), false);
    }
    work.replace(cut, "", EditKind::Other);
    let line = target - if target > index { lines } else { 0 };
    let (at, head, tail) = insert_point(work.text(), line, eol);
    work.replace(at..at, &format!("{head}{moved}{tail}"), EditKind::Other);
    let at = at + head.len();
    if sequence.is_some() {
        renumber_moved(work, at);
    }
    Some(at)
}

/// O item numerado que acabou de entrar em `at` segue o irmão de cima, ou
/// toma o número do de baixo; os de baixo são empurrados. Só se a lista de
/// destino segue a contagem; senão o item guarda o número que tinha.
fn renumber_moved(work: &mut Buffer, at: usize) {
    let row = work.line_at(at);
    let me = level(work, row.clone());
    let block = block(work, row);
    let num = |work: &Buffer, found: &Option<Range<usize>>| {
        found.as_ref().and_then(|b| number(&line(work, b.start).1))
    };
    let (up, down) = (
        sibling(work, &block, &me, true),
        sibling(work, &block, &me, false),
    );
    let (above, below) = (num(work, &up), num(work, &down));
    let beyond = |work: &Buffer, found: &Option<Range<usize>>, up| {
        let far = found.as_ref().and_then(|b| sibling(work, b, &me, up));
        num(work, &far)
    };
    let new = match (above, below) {
        (Some(a), Some(b)) => (b == a.saturating_add(1)).then_some(a.saturating_add(1)),
        (Some(a), None) => beyond(work, &up, true)
            .is_none_or(|p| p.saturating_add(1) == a)
            .then_some(a.saturating_add(1)),
        (None, Some(b)) => beyond(work, &down, false)
            .is_none_or(|n| n == b.saturating_add(1))
            .then_some(b),
        (None, None) => None,
    };
    let Some(new) = new else { return };
    let row = work.line_at(at);
    let fixed = with_number(&work.text()[row.clone()], new);
    work.replace(row, &fixed, EditKind::Other);
    work.set_selection(at, at);
    renumber(work, me.indent, me.quote, new, true);
}

/// Troca no buffer só o trecho que difere de `new`, num passo de desfazer.
fn replace_changed(buffer: &mut Buffer, new: &str) {
    let old = buffer.text();
    let size = |(a, b): (char, char)| (a == b).then_some(a.len_utf8());
    let start: usize = old.chars().zip(new.chars()).map_while(size).sum();
    let (tail_old, tail_new) = (old[start..].chars().rev(), new[start..].chars().rev());
    let end: usize = tail_old.zip(tail_new).map_while(size).sum();
    let replacement = new[start..new.len() - end].to_owned();
    buffer.replace(start..old.len() - end, &replacement, EditKind::Other);
}

/// O núcleo de mover itens: faz o trabalho num buffer de rascunho e leva o
/// resultado ao verdadeiro de uma vez só.
fn relocate(buffer: &mut Buffer, item: Range<usize>, dest: usize, indent: &str) -> Option<usize> {
    let mut work = Buffer::new(buffer.text().to_owned());
    let at = relocate_in(&mut work, item, dest, indent)?;
    replace_changed(buffer, work.text());
    Some(at)
}

/// Alt+Cima e Alt+Baixo: troca o item sob o cursor, com os filhos, pelo irmão
/// de cima ou de baixo, e o cursor vai junto. Devolve `false` sem irmão.
pub fn move_item(buffer: &mut Buffer, up: bool) -> bool {
    let Some(starts) = item_lines(buffer) else {
        return false;
    };
    let (Some(&first), Some(&last)) = (starts.first(), starts.last()) else {
        return false;
    };
    let first = buffer.line_at(first);
    let item = first.start..buffer.line_at(last).end;
    let first_level = level(buffer, first);
    let Some(other) = sibling(buffer, &item, &first_level, up) else {
        return false;
    };
    let dest = match up {
        true => other.start,
        false => next_line(buffer, &buffer.line_at(other.end))
            .map_or(buffer.text().len(), |next| next.start),
    };
    let indent = indent_of(buffer, other.start);
    let selection = buffer.selection();
    let Some(start) = relocate(buffer, item.clone(), dest, &indent) else {
        return false;
    };
    let shift = start as isize - item.start as isize;
    let moved = |at: usize| buffer.clip(at.saturating_add_signed(shift));
    let (anchor, head) = (moved(selection.anchor), moved(selection.head));
    buffer.set_selection(anchor, head);
    true
}

/// Arrastar a alça: leva o item que começa em `item_line`, com os filhos, para
/// antes do item que começa em `target_line`, no nível dele. Não faz nada, e
/// devolve `false`, se o destino está dentro do item ou fora de uma lista.
pub fn move_item_to(buffer: &mut Buffer, item_line: usize, target_line: usize) -> bool {
    let (item_line, target_line) = (buffer.clip(item_line), buffer.clip(target_line));
    let (first, target) = (buffer.line_at(item_line), buffer.line_at(target_line));
    let (item_level, target_level) = (level(buffer, first.clone()), level(buffer, target.clone()));
    if !item_level.listed || !target_level.listed || item_level.quote != target_level.quote {
        return false;
    }
    let item = block(buffer, first);
    let indent = indent_of(buffer, target.start);
    let Some(start) = relocate(buffer, item, target.start, &indent) else {
        return false;
    };
    buffer.set_selection(start, start);
    true
}
