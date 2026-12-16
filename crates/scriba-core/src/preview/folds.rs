//! Intervalos de dobra: o que uma dobra esconde, em índices de unidade.

use super::{Unit, UnitKind};
use std::ops::Range;

/// As unidades que a dobra da unidade `ix` esconde, sem a própria `ix`.
///
/// Um título esconde até o próximo título de nível igual ou menor, ou até o
/// fim; o título de um callout esconde o corpo dele. `None` quando a unidade
/// não abre dobra ou só há linhas em branco a esconder.
pub fn fold_range(_source: &str, units: &[Unit], ix: usize) -> Option<Range<usize>> {
    let unit = units.get(ix)?;
    let rest = units.get(ix + 1..)?;
    let len = match &unit.kind {
        UnitKind::Heading(level) if unit.quote_depth == 0 => rest
            .iter()
            .take_while(|next| !ends_section(next, *level))
            .count(),
        UnitKind::CalloutTitle(_) => rest
            .iter()
            .take_while(|next| in_body(next, unit.quote_depth))
            .count(),
        _ => 0,
    };
    let hidden = &rest[..len];
    let has_content = hidden.iter().any(|u| u.kind != UnitKind::Blank);
    has_content.then(|| ix + 1..ix + 1 + len)
}

/// Se a unidade `ix` pode ser dobrada.
pub fn is_foldable(source: &str, units: &[Unit], ix: usize) -> bool {
    fold_range(source, units, ix).is_some()
}

fn ends_section(unit: &Unit, level: u8) -> bool {
    matches!(unit.kind, UnitKind::Heading(next) if unit.quote_depth == 0 && next <= level)
}

/// Fica no corpo enquanto a citação não é mais rasa e não abre outro callout
/// do mesmo nível ou de nível mais raso.
fn in_body(unit: &Unit, depth: u8) -> bool {
    match unit.kind {
        UnitKind::CalloutTitle(_) => unit.quote_depth > depth,
        _ => unit.quote_depth >= depth,
    }
}
