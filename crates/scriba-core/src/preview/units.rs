use super::blocks::{analyze_marked, clip_segments, push_segment, trim_line_end};
use super::callout_units::{mark_callouts, split_callout};
use super::embed_lines::split_embed_lines;
use super::spans::{InlineSpan, SpanKind, mark_spans};
use super::table::table_in;
use super::{
    BlockKind, CalloutHeader, CalloutKind, Container, Image, InlineStyle, Link, Role, Segment,
};
use std::ops::Range;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UnitKind {
    /// Linha sem conteúdo (em branco ou só com marcadores).
    Blank,
    Paragraph,
    Heading(u8),
    Code {
        language: Option<String>,
    },
    Rule,
    Table,
    Frontmatter,
    /// Primeira linha de um callout (`> [!tipo]- Título`).
    CalloutTitle(CalloutHeader),
    /// Texto mostrado como está (HTML, definição de link, nota de rodapé).
    Raw,
}

/// Marcador que abre um item de lista.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ListMarker {
    Bullet,
    /// O número como foi escrito, com o delimitador (`3.`).
    Ordered(String),
    Task {
        done: bool,
        /// Posição do caractere entre os colchetes.
        state: Range<usize>,
    },
}

/// Pedaço do documento que o editor desenha como uma linha ou bloco próprio.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unit {
    /// Linhas inteiras, com a quebra final. As unidades cobrem o documento.
    pub range: Range<usize>,
    pub kind: UnitKind,
    pub quote_depth: u8,
    pub list_depth: u8,
    /// Presente quando a unidade abre um item de lista.
    pub marker: Option<ListMarker>,
    /// Cobrem `range` sem buracos nem sobreposição.
    pub segments: Vec<Segment>,
    pub links: Vec<Link>,
    pub images: Vec<Image>,
    /// A linha inteira está dentro de um comentário `%%`: a Leitura não a
    /// desenha.
    pub in_comment: bool,
    /// O callout em que a unidade está, inclusive a linha do título.
    pub callout: Option<CalloutKind>,
}

impl Unit {
    fn empty(range: Range<usize>) -> Self {
        Self {
            range,
            kind: UnitKind::Blank,
            quote_depth: 0,
            list_depth: 0,
            marker: None,
            segments: Vec::new(),
            links: Vec::new(),
            images: Vec::new(),
            in_comment: false,
            callout: None,
        }
    }

    /// O intervalo sem a quebra de linha final: onde o cursor pode ficar.
    pub fn body(&self, source: &str) -> Range<usize> {
        let text = &source[self.range.clone()];
        let end = text
            .strip_suffix('\n')
            .map_or(text, |text| text.strip_suffix('\r').unwrap_or(text));
        self.range.start..self.range.start + end.len()
    }

    /// Quantos bytes do começo da unidade são recuo e marcadores de citação,
    /// lista, tarefa e título, com os espaços que os separam do texto.
    pub fn prefix_len(&self, source: &str) -> usize {
        let line = &source[self.body(source)];
        let len = parse_prefix(line, self.range.start).len;
        if !matches!(self.kind, UnitKind::Heading(_)) {
            return len;
        }
        let rest = &line[len..];
        let title = rest.trim_start_matches('#');
        // Um título sublinhado (`===`) pode começar por `#` sem ser marcador.
        let spaced = title.is_empty() || title.starts_with([' ', '\t', '\r', '\n']);
        if title.len() == rest.len() || !spaced {
            return len;
        }
        line.len() - title.trim_start_matches([' ', '\t']).len()
    }

    /// O conteúdo de um bloco de código, sem as cercas nem os marcadores de
    /// citação e de lista em volta.
    pub fn code(&self, source: &str) -> String {
        let content = |segment: &&Segment| segment.role == Role::Content;
        let mut code: String = self
            .segments
            .iter()
            .filter(content)
            .map(|segment| &source[segment.range.clone()])
            .collect();
        // A última quebra é marcador, para o preview não mostrar uma linha vazia.
        if !code.is_empty() {
            code.push('\n');
        }
        code
    }

    /// Só imagens ou embeds, sem texto em volta.
    pub fn is_media_only(&self, source: &str) -> bool {
        !self.images.is_empty()
            && self
                .segments
                .iter()
                .filter(|segment| segment.role == Role::Content)
                .all(|segment| {
                    source[segment.range.clone()].char_indices().all(|(at, c)| {
                        let at = segment.range.start + at;
                        c.is_whitespace()
                            || self.images.iter().any(|image| image.range.contains(&at))
                    })
                })
    }
}

/// Marcadores no começo de uma linha: citações, lista e tarefa.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LinePrefix {
    pub quote_depth: u8,
    /// Bytes até o fim dos marcadores de citação.
    pub quote_len: usize,
    /// Espaços e tabulações entre a citação e o marcador de lista.
    pub indent: usize,
    pub marker: Option<ListMarker>,
    /// Bytes até o começo do texto.
    pub len: usize,
}

/// Os marcadores no começo de `line`, que não traz a quebra. As posições são
/// relativas à linha.
pub fn line_prefix(line: &str) -> LinePrefix {
    parse_prefix(line, 0)
}

/// `at` é a posição de `line` no documento.
fn parse_prefix(line: &str, at: usize) -> LinePrefix {
    let mut prefix = LinePrefix::default();
    let mut rest = line;
    loop {
        let trimmed = rest.trim_start_matches([' ', '\t']);
        prefix.indent = rest.len() - trimmed.len();
        rest = trimmed;
        let Some(after) = rest.strip_prefix('>') else {
            break;
        };
        prefix.quote_depth = prefix.quote_depth.saturating_add(1);
        rest = after.strip_prefix(' ').unwrap_or(after);
        prefix.quote_len = line.len() - rest.len();
    }

    let separated = |text: &str| text.is_empty() || text.starts_with([' ', '\t', '\r', '\n']);
    let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let marker = if let Some(after) = rest.strip_prefix(['-', '*', '+']) {
        separated(after).then_some((ListMarker::Bullet, after))
    } else if (1..=9).contains(&digits) {
        rest[digits..]
            .strip_prefix(['.', ')'])
            .filter(|after| separated(after))
            .map(|after| (ListMarker::Ordered(rest[..=digits].to_owned()), after))
    } else {
        None
    };
    if let Some((mut marker, after)) = marker {
        rest = after.trim_start_matches([' ', '\t']);
        let mut chars = rest.chars();
        if let (Some('['), Some(state @ (' ' | 'x' | 'X')), Some(']')) =
            (chars.next(), chars.next(), chars.next())
            && separated(chars.as_str())
        {
            let state_at = at + (line.len() - rest.len()) + 1;
            marker = ListMarker::Task {
                done: state != ' ',
                state: state_at..state_at + 1,
            };
            rest = chars.as_str().trim_start_matches([' ', '\t']);
        }
        prefix.marker = Some(marker);
    }
    prefix.len = line.len() - rest.len();
    prefix
}

pub(super) fn line_start(source: &str, offset: usize) -> usize {
    source[..offset].rfind('\n').map_or(0, |at| at + 1)
}

/// Fim da linha que contém `offset`, com a quebra.
pub(super) fn line_end(source: &str, offset: usize) -> usize {
    source[offset..]
        .find('\n')
        .map_or(source.len(), |at| offset + at + 1)
}

/// Unidades para um trecho que nenhum bloco cobre, uma por linha.
fn gap_units(source: &str, gap: Range<usize>, units: &mut Vec<Unit>) {
    let mut start = gap.start;
    while start < gap.end {
        let end = line_end(source, start).min(gap.end);
        let mut unit = Unit::empty(start..end);
        let body = unit.body(source);
        let prefix = parse_prefix(&source[body.clone()], start);
        let blank = source[start + prefix.len..body.end].trim().is_empty();
        unit.quote_depth = prefix.quote_depth;
        if prefix.marker.is_some() {
            unit.list_depth = u8::try_from(prefix.indent / 2 + 1).unwrap_or(u8::MAX);
        }
        unit.marker = prefix.marker;
        let style = InlineStyle::default();
        if blank {
            push_segment(&mut unit.segments, start..end, Role::Marker, style);
        } else {
            unit.kind = UnitKind::Raw;
            push_segment(&mut unit.segments, body.clone(), Role::Content, style);
            push_segment(&mut unit.segments, body.end..end, Role::Marker, style);
        }
        units.push(unit);
        start = end;
    }
}

/// Tira do conteúdo de um bloco de código a quebra antes da cerca de
/// fechamento, que senão vira uma linha vazia no preview.
fn hide_last_newline(source: &str, segments: &mut Vec<Segment>) {
    let Some(ix) = segments
        .iter()
        .rposition(|segment| segment.role == Role::Content)
    else {
        return;
    };
    let range = segments[ix].range.clone();
    let trimmed = trim_line_end(source, range.clone());
    if trimmed.end < range.end {
        segments[ix].range.end = trimmed.end;
        segments.insert(
            ix + 1,
            Segment {
                range: trimmed.end..range.end,
                role: Role::Marker,
                style: InlineStyle::default(),
            },
        );
        segments.retain(|segment| segment.range.start < segment.range.end);
    }
}

/// Divide o documento inteiro em unidades contíguas.
///
/// Há sempre pelo menos uma, e um texto terminado em quebra de linha ganha uma
/// unidade vazia no fim, onde o cursor fica.
pub fn units(source: &str) -> Vec<Unit> {
    let marks = mark_spans(source);
    let blocks = analyze_marked(source, &marks);
    let mut units = Vec::with_capacity(blocks.len() * 2 + 1);
    let mut cursor = 0;
    let mut blocks = blocks.into_iter().peekable();
    while let Some(block) = blocks.next() {
        if block.range.end <= cursor {
            continue;
        }
        let start = line_start(source, block.range.start).max(cursor);
        gap_units(source, cursor..start, &mut units);
        let mut end = line_end(source, block.range.end);
        if let Some(next) = blocks.peek()
            && next.range.start < end
        {
            end = next.range.start.max(start);
        }
        if end <= start {
            continue;
        }

        let first_line = &source[start..line_end(source, start).min(end)];
        let prefix = parse_prefix(first_line.trim_end_matches(['\n', '\r']), start);
        let quote_depth = block
            .containers
            .iter()
            .filter(|container| **container == Container::Quote)
            .count();
        let list_depth = block.containers.len() - quote_depth;

        let style = InlineStyle::default();
        let mut segments = Vec::with_capacity(block.segments.len() + 2);
        push_segment(
            &mut segments,
            start..block.range.start.max(start),
            Role::Marker,
            style,
        );
        for segment in block.segments {
            push_segment(&mut segments, segment.range, segment.role, segment.style);
        }
        push_segment(&mut segments, block.range.end..end, Role::Marker, style);
        clip_segments(&mut segments, &(start..end));

        let kind = match block.kind {
            BlockKind::Paragraph => UnitKind::Paragraph,
            BlockKind::Heading(level) => UnitKind::Heading(level),
            BlockKind::CodeBlock { language } => {
                hide_last_newline(source, &mut segments);
                UnitKind::Code { language }
            }
            BlockKind::Rule => UnitKind::Rule,
            BlockKind::Raw if table_in(source, start..end, false).is_some() => UnitKind::Table,
            BlockKind::Raw if start == 0 && source.starts_with("---") => UnitKind::Frontmatter,
            BlockKind::Raw => UnitKind::Raw,
        };
        let unit = Unit {
            range: start..end,
            kind,
            quote_depth: u8::try_from(quote_depth).unwrap_or(u8::MAX),
            list_depth: u8::try_from(list_depth).unwrap_or(u8::MAX),
            marker: prefix.marker.filter(|_| list_depth > 0),
            segments,
            links: block.links,
            images: block.images,
            in_comment: false,
            callout: None,
        };
        let parts = split_callout(source, unit).into_iter();
        units.extend(parts.flat_map(|unit| split_embed_lines(source, unit)));
        cursor = end;
    }
    gap_units(source, cursor..source.len(), &mut units);
    if source.is_empty() || source.ends_with('\n') {
        units.push(Unit::empty(source.len()..source.len()));
    }
    mark_commented(source, &marks, &mut units);
    mark_callouts(&mut units);
    units
}

/// Marca as unidades cujo texto, sem a quebra final, cabe num comentário.
fn mark_commented(source: &str, marks: &[InlineSpan], units: &mut [Unit]) {
    let comments: Vec<_> = marks
        .iter()
        .filter(|mark| mark.kind == SpanKind::Comment)
        .map(|mark| &mark.range)
        .collect();
    for unit in units {
        let body = unit.body(source);
        // Os comentários não se sobrepõem: só um pode conter a unidade.
        let ix = comments.partition_point(|comment| comment.end < body.end);
        // Uma linha em branco só conta se estiver no meio do comentário.
        unit.in_comment = comments.get(ix).is_some_and(|comment| {
            comment.start <= body.start
                && body.end <= comment.end
                && (body.start < body.end || (comment.start < body.start && body.end < comment.end))
        });
    }
}

/// Índice da unidade onde fica o cursor na posição `offset`.
pub fn unit_at(units: &[Unit], offset: usize) -> usize {
    units
        .partition_point(|unit| unit.range.end <= offset)
        .min(units.len().saturating_sub(1))
}
