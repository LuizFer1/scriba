//! Divisão da primeira linha de um callout em unidade própria e marcação do
//! tipo de callout em cada unidade dentro dele.

use super::blocks::clip_segments;
use super::callouts::{CalloutHeader, parse_header};
use super::units::{Unit, UnitKind, line_end};
use super::{Role, Segment};
use std::ops::Range;

/// Separa a linha `> [!tipo]` do resto quando a unidade é um parágrafo de
/// citação que abre um callout.
pub(super) fn split_callout(source: &str, unit: Unit) -> Vec<Unit> {
    if unit.kind != UnitKind::Paragraph || unit.quote_depth == 0 {
        return vec![unit];
    }
    let split = line_end(source, unit.range.start).min(unit.range.end);
    let line = source[unit.range.start..split].trim_end_matches(['\n', '\r']);
    let Some(mut header) = parse_header(line) else {
        return vec![unit];
    };
    header.title = shift(&header.title, unit.range.start);
    header.marker = shift(&header.marker, unit.range.start);
    let hidden = header.marker.start..header.title.start.max(header.marker.end);
    let mut title = part(&unit, unit.range.start..split);
    title.kind = UnitKind::CalloutTitle(header);
    hide(&mut title.segments, hidden);
    if split >= unit.range.end {
        return vec![title];
    }
    vec![title, part(&unit, split..unit.range.end)]
}

fn shift(range: &Range<usize>, by: usize) -> Range<usize> {
    range.start + by..range.end + by
}

/// A fatia de `unit` em `range`, com segmentos, links e imagens cortados.
pub(super) fn part(unit: &Unit, range: Range<usize>) -> Unit {
    let mut segments = unit.segments.clone();
    clip_segments(&mut segments, &range);
    let inside = |at: &Range<usize>| range.start <= at.start && at.end <= range.end;
    let links = unit
        .links
        .iter()
        .filter(|l| inside(&l.range))
        .cloned()
        .collect();
    let images = unit
        .images
        .iter()
        .filter(|i| inside(&i.range))
        .cloned()
        .collect();
    Unit {
        range,
        segments,
        links,
        images,
        ..unit.clone()
    }
}

/// Torna `range` marcador, partindo os segmentos que o cruzam.
pub(super) fn hide(segments: &mut Vec<Segment>, range: Range<usize>) {
    let mut out = Vec::with_capacity(segments.len() + 2);
    for segment in segments.drain(..) {
        let cut = segment.range.start.max(range.start)..segment.range.end.min(range.end);
        if cut.start >= cut.end {
            out.push(segment);
            continue;
        }
        let pieces = [
            (segment.range.start..cut.start, segment.role),
            (cut.clone(), Role::Marker),
            (cut.end..segment.range.end, segment.role),
        ];
        for (range, role) in pieces {
            if range.start < range.end {
                out.push(Segment {
                    range,
                    role,
                    style: segment.style,
                });
            }
        }
    }
    *segments = out;
}

/// Dá a cada unidade o callout em que ela está, pela profundidade de citação.
pub(super) fn mark_callouts(units: &mut [Unit]) {
    let mut open: Vec<(u8, super::CalloutKind)> = Vec::new();
    for unit in units {
        while open
            .last()
            .is_some_and(|(depth, _)| *depth > unit.quote_depth)
        {
            open.pop();
        }
        if let UnitKind::CalloutTitle(CalloutHeader { kind, .. }) = &unit.kind {
            while open
                .last()
                .is_some_and(|(depth, _)| *depth >= unit.quote_depth)
            {
                open.pop();
            }
            open.push((unit.quote_depth, *kind));
        }
        unit.callout = open.last().map(|(_, kind)| *kind);
    }
}
