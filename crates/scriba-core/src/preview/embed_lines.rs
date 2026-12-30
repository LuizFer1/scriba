//! Um arquivo ou uma nota embutida que ocupa uma linha inteira é uma unidade
//! própria, também com texto na linha de cima ou de baixo.

use std::ops::Range;

use super::callout_units::{hide, part};
use super::units::{Unit, UnitKind, line_end};

/// As imagens já aparecem no meio do texto.
const IMAGES: [&str; 7] = ["png", "jpg", "jpeg", "gif", "webp", "svg", "bmp"];

/// Separa de um parágrafo as linhas que só têm um `![[alvo]]`.
pub(super) fn split_embed_lines(source: &str, unit: Unit) -> Vec<Unit> {
    let lines = embed_lines(source, &unit);
    if lines.is_empty() || lines == [unit.range.clone()] {
        return vec![unit];
    }
    let mut cuts = vec![unit.range.start];
    cuts.extend(lines.iter().flat_map(|line| [line.start, line.end]));
    cuts.push(unit.range.end);
    cuts.dedup();
    let pieces = cuts.windows(2).map(|cut| {
        let mut piece = part(&unit, cut[0]..cut[1]);
        // A quebra entre duas unidades não é uma linha a mais.
        let body = piece.body(source);
        hide(&mut piece.segments, body.end..cut[1]);
        if cut[0] > unit.range.start {
            piece.marker = None;
        }
        piece
    });
    pieces.collect()
}

fn embed_lines(source: &str, unit: &Unit) -> Vec<Range<usize>> {
    if unit.kind != UnitKind::Paragraph {
        return Vec::new();
    }
    let embeds = unit.images.iter().filter(|image| {
        let file = image.target.split('#').next().unwrap_or_default();
        let extension = file.rsplit_once('.').map_or("", |(_, extension)| extension);
        image.embed && !IMAGES.iter().any(|one| extension.eq_ignore_ascii_case(one))
    });
    let lines = embeds.filter_map(|image| {
        let from = source[..image.range.start]
            .rfind('\n')
            .map_or(0, |at| at + 1);
        let from = from.max(unit.range.start);
        let to = line_end(source, image.range.end).min(unit.range.end);
        // O que vem antes na linha só pode ser recuo e marcadores.
        let line = super::line_prefix(source[from..to].trim_end());
        let alone =
            from + line.len == image.range.start && source[image.range.end..to].trim().is_empty();
        alone.then_some(from..to)
    });
    lines.collect()
}
