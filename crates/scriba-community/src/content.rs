//! O teto de um conteúdo: o que passa dele é cortado, e quem mostra avisa.

use scriba_plugin_api::{Choice, Content, Part};

pub const MAX_BYTES: usize = 256 * 1024;
pub const MAX_LINES: usize = 2_000;
/// As colunas de uma tabela: cada célula, mesmo vazia, é pintada em toda linha à
/// vista.
pub const MAX_COLUMNS: usize = 50;

/// O que ainda cabe.
struct Room {
    bytes: usize,
    lines: usize,
}

impl Room {
    /// Cabe uma linha com estes textos. Cada um conta um byte a mais: vazio
    /// também ocupa a tela.
    fn line<'a>(&mut self, texts: impl IntoIterator<Item = &'a str>) -> bool {
        let bytes = texts.into_iter().map(|text| text.len() + 1).sum();
        let left = self.lines.checked_sub(1).zip(self.bytes.checked_sub(bytes));
        if let Some((lines, bytes)) = left {
            *self = Self { bytes, lines };
        }
        left.is_some()
    }

    /// O começo de `text` que cabe, de linhas inteiras; de uma linha só que não
    /// cabe, as primeiras letras.
    fn text(&mut self, text: &mut String) -> bool {
        let mut end = 0;
        for line in text.split_inclusive('\n') {
            if self.lines == 0 || self.bytes < line.len() {
                break;
            }
            self.lines -= 1;
            self.bytes -= line.len();
            end += line.len();
        }
        let whole = end == text.len();
        if !whole && end == 0 && self.lines > 0 {
            end = text.floor_char_boundary(self.bytes);
        }
        text.truncate(end);
        if !whole && text.ends_with('\n') {
            text.pop();
        }
        whole
    }

    /// Tira de `lines` as que não cabem.
    fn lines<T>(
        &mut self,
        lines: &mut Vec<T>,
        mut fits: impl FnMut(&mut Self, &T) -> bool,
    ) -> bool {
        let before = lines.len();
        let kept = lines.iter().take_while(|line| fits(self, line)).count();
        lines.truncate(kept);
        kept == before
    }

    /// Se `part` coube inteira. A cortada fica com o que coube, ou vazia.
    fn part(&mut self, part: &mut Part) -> bool {
        match part {
            Part::Text { text, .. } | Part::Markdown { text } => self.text(text),
            Part::List { items } => self.lines(items, |room, item| {
                let more = [&item.detail, &item.note];
                let more = more.into_iter().flatten().map(String::as_str);
                room.line(more.chain([item.text.as_str()]))
            }),
            Part::Table { columns, rows } => {
                let widest = rows.iter().map(Vec::len).max().unwrap_or_default();
                let narrow = widest.max(columns.len()) <= MAX_COLUMNS;
                columns.truncate(MAX_COLUMNS);
                rows.iter_mut().for_each(|row| row.truncate(MAX_COLUMNS));
                let head = columns.is_empty() || self.line(columns.iter().map(String::as_str));
                if !head {
                    columns.clear();
                    rows.clear();
                }
                let fits =
                    |room: &mut Self, row: &Vec<String>| room.line(row.iter().map(String::as_str));
                head && self.lines(rows, fits) && narrow
            }
            Part::Svg { svg, label } => self.line([svg.as_str(), label]),
            Part::Button { id, label, .. } | Part::Checkbox { id, label, .. } => {
                self.line([id.as_str(), label])
            }
            Part::Input {
                id,
                label,
                value,
                placeholder,
            } => self.line([id.as_str(), label, value, placeholder]),
            Part::Select {
                id,
                label,
                value,
                choices,
            } => {
                let each = |choice: &Choice| {
                    let texts = [choice.value.as_str(), &choice.label];
                    self.line(texts)
                };
                choices.iter().all(each) && self.line([id.as_str(), label, value])
            }
            Part::Link { label, target } => self.line([label.as_str(), target]),
            _ => self.line([]),
        }
    }
}

/// Se algo sobrou da parte que não coube: um desenho ou um campo não fica pela
/// metade.
fn has_rest(part: &Part) -> bool {
    match part {
        Part::Text { text, .. } | Part::Markdown { text } => !text.is_empty(),
        Part::List { items } => !items.is_empty(),
        Part::Table { rows, .. } => !rows.is_empty(),
        _ => false,
    }
}

/// O conteúdo dentro do teto, e se algo ficou de fora.
pub fn fit(content: Content) -> (Content, bool) {
    let mut room = Room {
        bytes: MAX_BYTES,
        lines: MAX_LINES,
    };
    let mut parts = Vec::new();
    for mut part in content.parts {
        let whole = room.part(&mut part);
        if whole || has_rest(&part) {
            parts.push(part);
        }
        if !whole {
            return (parts.into(), true);
        }
    }
    (parts.into(), false)
}
