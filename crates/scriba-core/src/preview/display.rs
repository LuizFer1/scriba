use super::units::{ListMarker, Unit};
use super::{Block, Image, InlineStyle, OBJECT, Role, Segment};
use std::ops::Range;

/// Trecho do texto exibido com um único estilo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DisplayRun {
    pub range: Range<usize>,
    pub role: Role,
    pub style: InlineStyle,
    /// O trecho é um [`OBJECT`] no lugar de uma imagem; o valor é o índice
    /// dela em `images`.
    pub image: Option<usize>,
}

/// Correspondência de um trecho da origem com o texto exibido. Trechos
/// escondidos entram com intervalo de exibição vazio.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Mapping {
    source: Range<usize>,
    display: Range<usize>,
    kind: MappingKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MappingKind {
    Text,
    Object,
    /// O `\r` de um `\r\n`: nunca aparece e o cursor não passa depois dele.
    CarriageReturn,
    /// Um campo trocado por uma etiqueta: o cursor só para nas pontas.
    Chip,
}

/// Campo inline do formato Dataview numa tarefa, como `[due:: 2026-12-15]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InlineField {
    /// Com os colchetes ou parênteses.
    pub range: Range<usize>,
    /// O nome como escrito.
    pub name: String,
    pub value: String,
}

/// O campo de um dos `names` que começa em `at`, com as regras do formato de
/// tarefas.
fn inline_field(text: &str, at: usize, names: &[&str]) -> Option<InlineField> {
    // `[[…]]` é wikilink e a barra invertida deixa o colchete literal.
    if text[..at].ends_with(['[', '\\']) {
        return None;
    }
    let open = *text.as_bytes().get(at)?;
    let close = match open {
        b'[' => b']',
        b'(' => b')',
        _ => return None,
    };
    let (name, after) = text[at + 1..].split_once("::")?;
    let name = name.trim();
    if !names.iter().any(|known| known.eq_ignore_ascii_case(name)) {
        return None;
    }
    let value_at = text.len() - after.len();
    let mut depth = 0usize;
    for (ix, byte) in after.bytes().enumerate() {
        if byte == open {
            depth += 1;
        } else if byte == close {
            if depth == 0 {
                return Some(InlineField {
                    range: at..value_at + ix + 1,
                    name: name.to_owned(),
                    value: after[..ix].trim().to_owned(),
                });
            }
            depth -= 1;
        }
    }
    None
}

/// Os campos de uma tarefa, em ordem. Fora de tarefas e dentro de código não
/// há campos. `names`: os campos que alguém sabe mostrar, sem diferenciar
/// maiúsculas.
pub fn inline_fields(source: &str, unit: &Unit, names: &[&str]) -> Vec<InlineField> {
    if !matches!(unit.marker, Some(ListMarker::Task { .. })) {
        return Vec::new();
    }
    let body = unit.body(source);
    let text = &source[..body.end];
    let mut fields = Vec::new();
    let mut at = body.start + unit.prefix_len(source);
    while at < body.end {
        let visible = unit.segments.iter().any(|segment| {
            segment.range.contains(&at)
                && segment.role == Role::Content
                && !segment.style.code
                && !segment.style.comment
        });
        match visible.then(|| inline_field(text, at, names)).flatten() {
            Some(field) => {
                at = field.range.end;
                fields.push(field);
            }
            None => at += text[at..].chars().next().map_or(1, char::len_utf8),
        }
    }
    fields
}

/// Se `date`, no formato `AAAA-MM-DD`, é anterior a `today`.
pub fn is_past(date: &str, today: &str) -> bool {
    let iso = |text: &str| {
        text.len() == 10
            && text.bytes().enumerate().all(|(ix, byte)| match ix {
                4 | 7 => byte == b'-',
                _ => byte.is_ascii_digit(),
            })
    };
    iso(date) && iso(today) && date < today
}

/// Texto exibido de um bloco e a correspondência com o texto de origem.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DisplayText {
    pub text: String,
    pub runs: Vec<DisplayRun>,
    map: Vec<Mapping>,
    source_range: Range<usize>,
    body_end: usize,
}

/// Como os marcadores e comentários aparecem.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Show {
    /// Marcadores à mostra (bloco sob o cursor).
    Revealed,
    /// Marcadores escondidos.
    Hidden,
    /// Marcadores e comentários `%%` escondidos.
    Reading,
}

impl Show {
    fn from_revealed(revealed: bool) -> Self {
        if revealed {
            Self::Revealed
        } else {
            Self::Hidden
        }
    }
}

struct DisplayBuilder<'a> {
    source: &'a str,
    display: DisplayText,
    revealed: bool,
    /// Na Leitura, o texto dos comentários `%%` não aparece.
    hide_comments: bool,
    /// Onde terminou a última etiqueta no texto exibido.
    chip_end: Option<usize>,
}

impl DisplayBuilder<'_> {
    fn hide(&mut self, source: Range<usize>, kind: MappingKind) {
        if source.start < source.end {
            let at = self.display.text.len();
            self.display.map.push(Mapping {
                source,
                display: at..at,
                kind,
            });
        }
    }

    fn show(&mut self, source: Range<usize>, segment: &Segment) {
        if source.start >= source.end {
            return;
        }
        let start = self.display.text.len();
        self.display.text.push_str(&self.source[source.clone()]);
        let end = self.display.text.len();
        self.display.map.push(Mapping {
            source,
            display: start..end,
            kind: MappingKind::Text,
        });
        match self.display.runs.last_mut() {
            Some(run)
                if run.range.end == start
                    && self.chip_end != Some(start)
                    && run.role == segment.role
                    && run.style == segment.style
                    && run.image.is_none() =>
            {
                run.range.end = end;
            }
            _ => self.display.runs.push(DisplayRun {
                range: start..end,
                role: segment.role,
                style: segment.style,
                image: None,
            }),
        }
    }

    fn object(&mut self, source: Range<usize>, segment: &Segment, image: usize) {
        let start = self.display.text.len();
        self.display.text.push(OBJECT);
        let end = self.display.text.len();
        self.display.map.push(Mapping {
            source,
            display: start..end,
            kind: MappingKind::Object,
        });
        self.display.runs.push(DisplayRun {
            range: start..end,
            role: Role::Content,
            style: segment.style,
            image: Some(image),
        });
    }

    fn chip(&mut self, source: Range<usize>, label: &str, segment: &Segment) {
        let start = self.display.text.len();
        self.display.text.push_str(label);
        let end = self.display.text.len();
        self.chip_end = Some(end);
        self.display.map.push(Mapping {
            source,
            display: start..end,
            kind: MappingKind::Chip,
        });
        self.display.runs.push(DisplayRun {
            range: start..end,
            role: Role::Content,
            style: segment.style,
            image: None,
        });
    }

    fn emit(&mut self, range: Range<usize>, segment: &Segment) {
        if range.start >= range.end {
            return;
        }
        let hidden = segment.role == Role::Marker && !self.revealed;
        if hidden || (self.hide_comments && segment.style.comment) {
            self.hide(range, MappingKind::Text);
            return;
        }
        let visible_end = range.end.min(self.display.body_end).max(range.start);
        let mut start = range.start;
        let bytes = self.source.as_bytes();
        for at in range.start..visible_end {
            if bytes[at] == b'\r' && bytes.get(at + 1) == Some(&b'\n') {
                self.show(start..at, segment);
                self.hide(at..at + 1, MappingKind::CarriageReturn);
                start = at + 1;
            }
        }
        self.show(start..visible_end, segment);
        self.hide(visible_end..range.end, MappingKind::Text);
    }
}

impl DisplayText {
    /// Monta o texto exibido. Com `revealed`, os marcadores aparecem (bloco sob
    /// o cursor); sem, só o conteúdo.
    pub fn build(source: &str, block: &Block, revealed: bool) -> Self {
        Self::assemble(
            source,
            block.range.clone(),
            block.range.end,
            &block.segments,
            &block.images,
            &[],
            Show::from_revealed(revealed),
        )
    }

    /// Como [`DisplayText::build`] sem revelar, para a Leitura: o texto dos
    /// comentários `%%` fica escondido.
    pub fn build_reading(source: &str, block: &Block) -> Self {
        Self::assemble(
            source,
            block.range.clone(),
            block.range.end,
            &block.segments,
            &block.images,
            &[],
            Show::Reading,
        )
    }

    /// Como [`DisplayText::build`], para uma unidade. A quebra de linha final
    /// nunca aparece.
    pub fn for_unit(source: &str, unit: &Unit, revealed: bool) -> Self {
        Self::assemble(
            source,
            unit.range.clone(),
            unit.body(source).end,
            &unit.segments,
            &unit.images,
            &[],
            Show::from_revealed(revealed),
        )
    }

    /// O texto revelado a partir de `from`: sem o recuo e o marcador de uma
    /// lista cujo marcador continua desenhado.
    pub fn for_unit_revealed_from(source: &str, unit: &Unit, from: usize) -> Self {
        let segments: Vec<Segment> = unit
            .segments
            .iter()
            .filter(|segment| segment.range.end > from)
            .map(|segment| Segment {
                range: segment.range.start.max(from)..segment.range.end,
                ..segment.clone()
            })
            .collect();
        Self::assemble(
            source,
            from..unit.range.end,
            unit.body(source).end,
            &segments,
            &unit.images,
            &[],
            Show::Revealed,
        )
    }

    /// Como [`DisplayText::for_unit`] sem revelar, para a Leitura: o texto dos
    /// comentários `%%` fica escondido.
    pub fn for_unit_reading(source: &str, unit: &Unit) -> Self {
        Self::assemble(
            source,
            unit.range.clone(),
            unit.body(source).end,
            &unit.segments,
            &unit.images,
            &[],
            Show::Reading,
        )
    }

    /// O texto de uma unidade não revelada com cada trecho de `chips` trocado
    /// pelo rótulo dado. Os trechos vêm em ordem e sem sobreposição.
    pub fn for_unit_with_chips(
        source: &str,
        unit: &Unit,
        chips: &[(Range<usize>, String)],
        reading: bool,
    ) -> Self {
        Self::assemble(
            source,
            unit.range.clone(),
            unit.body(source).end,
            &unit.segments,
            &unit.images,
            chips,
            if reading { Show::Reading } else { Show::Hidden },
        )
    }

    fn assemble(
        source: &str,
        source_range: Range<usize>,
        body_end: usize,
        segments: &[Segment],
        images: &[Image],
        chips: &[(Range<usize>, String)],
        show: Show,
    ) -> Self {
        let revealed = show == Show::Revealed;
        let mut builder = DisplayBuilder {
            source,
            revealed,
            hide_comments: show == Show::Reading,
            chip_end: None,
            display: DisplayText {
                text: String::new(),
                runs: Vec::new(),
                map: Vec::new(),
                source_range,
                body_end,
            },
        };
        // Fim da última imagem ou etiqueta já substituída.
        let mut done = 0;
        // Na Leitura, uma imagem que toca um comentário some com ele.
        let commented = |image: &Image| {
            show == Show::Reading
                && segments.iter().any(|segment| {
                    segment.style.comment
                        && segment.range.start < image.range.end
                        && image.range.start < segment.range.end
                })
        };
        for segment in segments {
            let mut start = segment.range.start.max(done);
            if !revealed {
                for (ix, image) in images.iter().enumerate() {
                    if commented(image) {
                        continue;
                    }
                    if image.range.start >= start && image.range.start < segment.range.end {
                        builder.emit(start..image.range.start, segment);
                        builder.object(image.range.clone(), segment, ix);
                        start = image.range.end;
                        done = image.range.end;
                    }
                }
            }
            for (chip, label) in chips {
                if chip.start >= start && chip.start < segment.range.end {
                    builder.emit(start..chip.start, segment);
                    builder.chip(chip.clone(), label, segment);
                    start = chip.end;
                    done = chip.end;
                }
            }
            builder.emit(start..segment.range.end, segment);
        }
        builder.display
    }

    /// O trecho da origem que este texto representa.
    pub fn source_range(&self) -> Range<usize> {
        self.source_range.clone()
    }

    /// Posição no texto exibido de uma posição da origem. Posições dentro de um
    /// marcador escondido caem na borda onde o marcador estaria.
    pub fn to_display(&self, source_offset: usize) -> usize {
        let offset = source_offset.clamp(self.source_range.start, self.source_range.end);
        for mapping in &self.map {
            if offset < mapping.source.end {
                if matches!(mapping.kind, MappingKind::Object | MappingKind::Chip) {
                    return if offset <= mapping.source.start {
                        mapping.display.start
                    } else {
                        mapping.display.end
                    };
                }
                let within = offset.saturating_sub(mapping.source.start);
                return mapping.display.start + within.min(mapping.display.len());
            }
        }
        self.text.len()
    }

    /// Posição na origem de uma posição do texto exibido. Numa borda com um
    /// marcador escondido, fica do lado do conteúdo.
    pub fn to_source(&self, display_offset: usize) -> usize {
        // Sem nada visível, o cursor vai para depois dos marcadores.
        if self.text.is_empty() {
            return self.body_end;
        }
        let offset = display_offset.min(self.text.len());
        let mut fallback = self.source_range.start;
        let mut carriage_return: Option<&Mapping> = None;
        for mapping in &self.map {
            if mapping.display.is_empty() {
                if mapping.kind == MappingKind::CarriageReturn {
                    carriage_return = Some(mapping);
                }
                continue;
            }
            if offset < mapping.display.end {
                if let Some(cr) = carriage_return
                    && offset == mapping.display.start
                    && cr.source.end == mapping.source.start
                {
                    return cr.source.start;
                }
                return match mapping.kind {
                    MappingKind::Object => mapping.source.start,
                    MappingKind::Chip => {
                        if (offset - mapping.display.start) * 2 < mapping.display.len() {
                            mapping.source.start
                        } else {
                            mapping.source.end
                        }
                    }
                    _ => mapping.source.start + (offset - mapping.display.start),
                };
            }
            fallback = mapping.source.end;
        }
        fallback
    }
}
